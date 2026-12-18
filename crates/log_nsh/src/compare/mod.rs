//! Compare (spec `log-compare`, ADR-0036): a tab of its own that sets two
//! Runs of a log side by side like git diff. A Run is cut from a Log Space
//! at the lines a Start Keyword matches; the matching and the differences
//! are `log_core::compare`.
//!
//! - [`build`]: reads a Log Space (off the UI thread): its Runs, and the
//!   lines of one Run that pass the Filter.
//! - [`picker`]: the card that chooses the two sides ("Compare…").
//! - [`view`]: the tab (`Page::Compare`), its top line, rows and keys.
//!
//! The tab is a page with no row on the sidebar. What it keeps (its two
//! sides) is in `spaces.json` (`SpacesFile::compares`); what it has worked
//! out is for the run of the app. A Log Space it uses that is removed closes
//! it, and Undo opens it again. A side that is a Live Log Space is a
//! snapshot: "New lines · Update" reads it again.

pub mod build;
pub mod cmds;
pub mod picker;
pub mod view;

use crate::saved::{CompareSide, CompareSpec, SpaceKind, StartKeyword};
use crate::space::Space;
use crate::state::*;
use build::RunRow;
use log_core::compare::{Comparison, Side, Summary};
use log_core::filter::FilterState;
use nsh_core::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Which half of a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pane {
    Left,
    Right,
}

impl Pane {
    pub fn other(self) -> Pane {
        match self {
            Pane::Left => Pane::Right,
            Pane::Right => Pane::Left,
        }
    }
}

/// One side as worked out.
#[derive(Clone)]
pub struct Built {
    pub side: Side,
    /// The Log Space row of each line of `side`, in step with its lines.
    pub rows: Vec<usize>,
    pub space: u64,
    /// The Log Space's name, and the Run's number in its list (from 1).
    pub name: String,
    pub run_no: usize,
    pub run: RunRow,
    /// The Log Space is Live: its lines are the ones it had when this was made.
    pub live: bool,
    pub snapshot: usize,
    /// The Run is the last one: the only one that can grow.
    pub last_run: bool,
}

/// What a Compare tab has worked out. Two are equal only when they are the same one,
/// so a view that follows it is made again only for a new result.
pub struct Outcome {
    pub left: Built,
    pub right: Built,
    pub cmp: Comparison,
    pub summary: Option<Summary>,
}

impl PartialEq for Outcome {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Outcome {
    pub fn built(&self, pane: Pane) -> &Built {
        match pane {
            Pane::Left => &self.left,
            Pane::Right => &self.right,
        }
    }
}

/// Where a tab is in working its two sides out.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub enum Phase {
    #[default]
    Reading,
    Failed(String),
    Ready,
}

/// A Compare tab at run time: its result and how it is looked at.
#[derive(Clone, Default, PartialEq)]
pub struct Tab {
    pub phase: Phase,
    /// A reading is under way.
    pub working: bool,
    pub outcome: Option<Arc<Outcome>>,
    /// "Only differences": the equal rows are left out.
    pub only_differences: bool,
    /// The folds the user opened, by the row they start at.
    pub open: BTreeSet<usize>,
    /// The difference chosen by N / ⇧N (its place in `Comparison::differences`).
    pub difference: Option<usize>,
    /// The row chosen, and which half of it (what ⏎ opens).
    pub at: Option<(usize, Pane)>,
}

/// The signals of Compare (one field of [`Ws`]).
#[derive(Clone, Copy)]
pub struct Compares {
    /// The tabs open, kept in `spaces.json`.
    pub specs: Signal<Vec<CompareSpec>>,
    /// What each has worked out, by id.
    pub tabs: Signal<BTreeMap<u64, Tab>>,
    pub picker: picker::Picker,
    /// The list of the tab shown, to scroll it.
    pub list: ElementRef,
}

impl Compares {
    pub fn new() -> Self {
        Compares { specs: signal(Vec::new()), tabs: signal(BTreeMap::new()), picker: picker::Picker::new(), list: element_ref() }
    }

    pub fn tab(self, id: u64) -> Tab {
        self.tabs.with(|m| m.get(&id).cloned()).unwrap_or_default()
    }

    pub fn update(self, id: u64, f: impl FnOnce(&mut Tab)) {
        self.tabs.update(|m| f(m.entry(id).or_default()));
    }

    pub fn spec(self, id: u64) -> Option<CompareSpec> {
        self.specs.with(|v| v.iter().find(|s| s.id == id).cloned())
    }
}

impl Default for Compares {
    fn default() -> Self {
        Self::new()
    }
}

/// The picker's effects: called once, by the root component.
pub fn install(w: Ws) {
    picker::install(w);
}

// ----- the tab's name ------------------------------------------------------------------

/// "#11 ↔ #12", with the Log Spaces' names when the two sides are in
/// different ones. Tracked.
pub fn label(w: Ws, id: u64) -> String {
    let Some(s) = w.cmp.spec(id) else { return "Compare".to_string() };
    let (l, r) = (s.left.run + 1, s.right.run + 1);
    if s.left.space == s.right.space {
        format!("#{l} \u{2194} #{r}")
    } else {
        let name = |id: u64| w.spaces.with(|v| v.iter().find(|e| e.id == id).map(|e| e.name.clone())).unwrap_or_default();
        format!("{} #{l} \u{2194} {} #{r}", name(s.left.space), name(s.right.space))
    }
}

// ----- opening, closing, keeping -----------------------------------------------------

/// A new tab for `spec` (its `id` not taken yet) shows and starts working.
pub fn open(w: Ws, spec: CompareSpec) {
    let id = spec.id;
    w.cmp.specs.update(|v| v.push(spec));
    w.show_page(Page::Compare(id));
}

/// The page of Compare tab `id` shows: a tab put back from the last run or
/// from Undo has nothing yet, and reads its two Log Spaces now.
pub fn shown(w: Ws, id: u64) {
    if w.cmp.spec(id).is_none() || w.cmp.tabs.with_untracked(|m| m.get(&id).is_some_and(|t| t.outcome.is_some() || t.working)) {
        return;
    }
    compute(w, id, false);
}

/// A new id for a Compare tab (they share the counter of the Log Spaces).
pub fn next_id(w: Ws) -> u64 {
    let id = w.next_id.get_untracked();
    w.next_id.set(id + 1);
    id
}

/// The tabs kept at quit come back, each read when shown.
pub fn restore(w: Ws, specs: Vec<CompareSpec>) {
    let next = specs.iter().map(|s| s.id + 1).max().unwrap_or(0);
    w.next_id.set(next.max(w.next_id.get_untracked()));
    let known: Vec<u64> = w.spaces.with_untracked(|v| v.iter().map(|e| e.id).collect());
    // A Log Space that is no longer kept leaves nothing to compare.
    let specs: Vec<CompareSpec> = specs.into_iter().filter(|s| known.contains(&s.left.space) && known.contains(&s.right.space)).collect();
    w.pages.update(|v| v.extend(specs.iter().map(|s| Page::Compare(s.id))));
    w.cmp.specs.set(specs);
}

/// Compare tab `id` is closed (× on its tab).
pub fn closed(w: Ws, id: u64) {
    w.cmp.specs.update(|v| v.retain(|s| s.id != id));
    w.cmp.tabs.update(|m| {
        m.remove(&id);
    });
}

/// The Log Space `space` is removed: the Compare tabs that use it close.
/// Returns them, to open again if the removal is undone.
pub fn close_using(w: Ws, space: u64) -> Vec<CompareSpec> {
    let gone: Vec<CompareSpec> = w.cmp.specs.with_untracked(|v| v.iter().filter(|s| s.uses(space)).cloned().collect());
    for s in &gone {
        let p = Page::Compare(s.id);
        w.pages.update(|v| v.retain(|x| *x != p));
        if w.page.with_untracked(|x| x.as_ref() == Some(&p)) {
            w.page.set(None);
        }
        closed(w, s.id);
    }
    gone
}

/// The removal of a Log Space is undone: the Compare tabs it closed are
/// back (not shown; each reads when it is).
pub fn reopen(w: Ws, specs: Vec<CompareSpec>) {
    for s in specs {
        if w.cmp.spec(s.id).is_some() {
            continue;
        }
        w.pages.update(|v| v.push(Page::Compare(s.id)));
        w.cmp.specs.update(|v| v.push(s));
    }
}

// ----- reading the Log Spaces ------------------------------------------------------------

/// How long a Live Log Space is waited for while it follows its sources again.
const LIVE_WAIT: std::time::Duration = std::time::Duration::from_secs(30);
const LIVE_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// The Log Space `id` as read: at once when it is, else read quietly first
/// (no tab shows it). `then` runs on the UI thread.
pub fn with_space(w: Ws, id: u64, then: impl FnOnce(Ws, Result<Arc<Space>, String>) + 'static) {
    if let Some(sp) = w.loaded_space_untracked(id) {
        return then(w, Ok(sp.space));
    }
    let Some(kind) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.kind)) else {
        return then(w, Err("That Log Space is not there any more".to_string()));
    };
    let read = move |w: Ws| w.loaded_space_untracked(id).map(|s| s.space).ok_or_else(|| "The Log Space could not be read".to_string());
    match kind {
        SpaceKind::Static => w.read_quietly(
            Some(id),
            Vec::new(),
            None,
            Box::new(move |w: Ws, r: Result<u64, String>| match r {
                Ok(_) => then(w, read(w)),
                Err(e) => then(w, Err(e)),
            }),
        ),
        SpaceKind::Live => {
            crate::state::quietly(|| crate::live::reopen(w, id));
            w.root.run(|| {
                spawn(async move {
                    let mut waited = std::time::Duration::ZERO;
                    while w.loaded_space_untracked(id).is_none() && waited < LIVE_WAIT {
                        timer(LIVE_POLL).await;
                        waited += LIVE_POLL;
                    }
                    then(w, read(w));
                });
            });
        }
    }
}

/// What a side reads with: its Log Space as read, its Filter and Time Range
/// (the window's own while that Log Space is the one shown), and its Run.
struct Input {
    space: Arc<Space>,
    kind: SpaceKind,
    name: String,
    filter: FilterState,
    from: String,
    to: String,
    keyword: StartKeyword,
    run: usize,
    id: u64,
}

/// The Filter and Time Range of Log Space `id` as they are now.
pub fn filter_of(w: Ws, id: u64) -> (FilterState, String, String) {
    let shown = w.shown.get_untracked().is_user() && w.view_key() == Some((id, None));
    if shown {
        return (w.fh.filter.get_untracked(), w.time_from.get_untracked(), w.time_to.get_untracked());
    }
    let v = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.view_of(None))).unwrap_or_default();
    (v.filter, v.time_from, v.time_to)
}

fn input(w: Ws, side: &CompareSide, space: Arc<Space>) -> Input {
    let (filter, from, to) = filter_of(w, side.space);
    let (kind, name) = w.spaces.with_untracked(|v| v.iter().find(|e| e.id == side.space).map(|e| (e.kind, e.name.clone()))).unwrap_or((SpaceKind::Static, String::new()));
    Input { space, kind, name, filter, from, to, keyword: side.keyword.clone(), run: side.run, id: side.space }
}

/// Works a side out: its Runs, the one chosen, its lines that pass the Filter.
fn work(i: &Input, stop: &AtomicBool) -> Result<Option<Built>, String> {
    let compiled = match build::compile(&i.keyword) {
        Ok(Some(c)) => c,
        Ok(None) => return Err("The Start Keyword is empty".to_string()),
        Err(bad) => return Err(bad.message),
    };
    let Some(runs) = build::list_runs(&i.space, &compiled, stop) else { return Ok(None) };
    let Some(run) = runs.get(i.run).cloned() else {
        return Err(format!("{} has no Run #{} for \"{}\": it has {}", i.name, i.run + 1, i.keyword.text, crate::kit::plural(runs.len(), "Run")));
    };
    let Some(pass) = build::passing(&i.space, &i.filter, &i.from, &i.to, stop) else { return Ok(None) };
    let (side, rows) = build::side_of(&i.space, &run.info, pass.as_ref());
    Ok(Some(Built {
        side,
        rows,
        space: i.id,
        name: i.name.clone(),
        run_no: i.run + 1,
        run,
        live: i.kind == SpaceKind::Live,
        snapshot: i.space.len(),
        last_run: i.run + 1 == runs.len(),
    }))
}

/// Reads the two Log Spaces of Compare tab `id` (the Dormant one first, as
/// choosing its tab would) and works the comparison out. `keep`: it is a
/// new reading of a tab already shown ("Update"): the difference chosen
/// stays if it is still there.
pub fn compute(w: Ws, id: u64, keep: bool) {
    let Some(spec) = w.cmp.spec(id) else { return };
    w.cmp.update(id, |t| {
        t.working = true;
        if !keep {
            t.phase = Phase::Reading;
        }
    });
    let fail = move |why: String| {
        w.cmp.update(id, |t| {
            t.working = false;
            t.phase = Phase::Failed(why);
        });
    };
    with_space(w, spec.left.space, move |w, left| {
        let left = match left {
            Ok(s) => s,
            Err(e) => return fail(e),
        };
        with_space(w, spec.right.space, move |w, right| {
            let right = match right {
                Ok(s) => s,
                Err(e) => return fail(e),
            };
            // The window's own signals are read here, on the UI thread.
            let (l, r) = (input(w, &spec.left, left), input(w, &spec.right, right));
            w.root.run(|| {
                spawn(async move {
                    let stop = Arc::new(AtomicBool::new(false));
                    let s = stop.clone();
                    let done = blocking(move || -> Result<Option<(Built, Built)>, String> {
                        let Some(a) = work(&l, &s)? else { return Ok(None) };
                        let Some(b) = work(&r, &s)? else { return Ok(None) };
                        Ok(Some((a, b)))
                    })
                    .await;
                    // The tab may have been closed meanwhile.
                    if w.cmp.spec(id).is_none() {
                        return;
                    }
                    match done {
                        Ok(Ok(Some((left, right)))) => {
                            let cmp = log_core::compare::compare(&left.side, &right.side);
                            let summary = cmp.summary(&left.side, &right.side);
                            let outcome = Arc::new(Outcome { left, right, cmp, summary });
                            w.cmp.update(id, |t| {
                                t.working = false;
                                t.phase = Phase::Ready;
                                // The difference chosen stays when it is still there.
                                let kept = keep.then(|| t.outcome.as_ref().and_then(|old| same_difference(old, t.difference, &outcome))).flatten();
                                t.difference = kept;
                                t.at = kept.and_then(|d| outcome.cmp.differences.get(d)).map(|d| (d.start, pane_of(&outcome, d.start)));
                                t.open.clear();
                                t.outcome = Some(outcome);
                            });
                        }
                        Ok(Ok(None)) => w.cmp.update(id, |t| t.working = false),
                        Ok(Err(why)) => fail(why),
                        Err(_) => fail("Compare could not read the Log Spaces".to_string()),
                    }
                });
            });
        });
    });
}

/// The half a row is chosen on: the left when it has a line there.
pub fn pane_of(o: &Outcome, row: usize) -> Pane {
    if o.cmp.rows[row].left.is_some() { Pane::Left } else { Pane::Right }
}

/// The place in `new` of the difference `old_at` of `old`, found by what
/// its first line says; `None` when there is no such difference now.
fn same_difference(old: &Outcome, old_at: Option<usize>, new: &Outcome) -> Option<usize> {
    let first = |o: &Outcome, d: usize| -> Option<(String, log_core::compare::RowKind)> {
        let row = o.cmp.rows[o.cmp.differences.get(d)?.start];
        let line = match (row.left, row.right) {
            (Some(l), _) => &o.left.side.lines[l],
            (None, Some(r)) => &o.right.side.lines[r],
            (None, None) => return None,
        };
        Some((line.message.clone(), row.kind))
    };
    let key = first(old, old_at?)?;
    (0..new.cmp.differences.len()).find(|&d| first(new, d).as_ref() == Some(&key))
}

/// Whether the Log Space of `pane` has lines the snapshot does not: the
/// Run of a Live side has grown (only the last Run can).
pub fn has_new_lines(w: Ws, o: &Outcome, pane: Pane) -> bool {
    let b = o.built(pane);
    b.live && b.last_run && w.spaces.with(|v| v.iter().find(|e| e.id == b.space).and_then(|e| e.loaded.as_ref().map(|s| s.len()))).is_some_and(|now| now > b.snapshot)
}

// ----- moving between differences --------------------------------------------------------

/// N / ⇧N: the next or previous difference is chosen and scrolled to.
pub fn step(w: Ws, id: u64, forward: bool) {
    let tab = w.cmp.tab(id);
    let Some(o) = tab.outcome.clone() else { return };
    let n = o.cmp.differences.len();
    if n == 0 {
        return;
    }
    let to = match (tab.difference, forward) {
        (None, true) => 0,
        (None, false) => n - 1,
        (Some(d), true) => (d + 1) % n,
        (Some(d), false) => (d + n - 1) % n,
    };
    choose_difference(w, id, to);
}

/// Chooses difference `d` and brings it into view.
pub fn choose_difference(w: Ws, id: u64, d: usize) {
    let Some(o) = w.cmp.tab(id).outcome else { return };
    let Some(range) = o.cmp.differences.get(d).cloned() else { return };
    let pane = pane_of(&o, range.start);
    w.cmp.update(id, |t| {
        t.difference = Some(d);
        t.at = Some((range.start, pane));
    });
    view::scroll_to_row(w, id, range.start);
}

/// ⏎: opens the line chosen in its Log Space's tab (the one it has, or a
/// new one), selected, and leaves the Compare tab open.
pub fn open_line(w: Ws, id: u64) {
    let tab = w.cmp.tab(id);
    let (Some(o), Some((row, pane))) = (tab.outcome, tab.at) else { return };
    let Some(line) = (match pane {
        Pane::Left => o.cmp.rows[row].left,
        Pane::Right => o.cmp.rows[row].right,
    }) else {
        w.say("That side has no line here".to_string());
        return;
    };
    let b = o.built(pane);
    let Some(&space_row) = b.rows.get(line) else { return };
    let space = b.space;
    w.open_entry(space, None);
    // The Log Space's tab shows once it is read: the line is chosen then.
    w.root.run(|| {
        spawn(async move {
            let mut waited = std::time::Duration::ZERO;
            while w.view_key() != Some((space, None)) && waited < LIVE_WAIT {
                timer(LIVE_POLL).await;
                waited += LIVE_POLL;
            }
            if w.view_key() == Some((space, None)) {
                w.show_line(space_row);
            }
        });
    });
}
