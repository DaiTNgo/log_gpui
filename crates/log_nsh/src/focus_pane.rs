//! Focus Tabs, a group of the Bottom View (`bottom`, which lays out its tabs
//! and where each part sits).
//!
//! A Focus Tab lists the lines that pass both Search (the view bar's field)
//! and Filter (the right dock), worked out off the UI thread; a stack trace
//! follows its parent line, with "_" in the other columns. The Parsed View
//! above keeps every line, and no line is counted anywhere. A click on a
//! line makes the view and the Inspector go there. Search is the Log
//! Space's (one for the whole group of Focus Tabs): every tab lists the same
//! lines, and opening another tab changes neither the view bar's field nor
//! the Matches. Each tab keeps its own Find and Find Filter.
//!
//! The Find field at the top of the tab looks among the tab's lines like
//! Search does (&& || " ", `.*` for a regex). Its hits are painted yellow in
//! the pane only, ↑↓ go from one to the next, and the funnel (Find Filter)
//! keeps only the lines with a hit (the tab's name then has a funnel). The
//! bar always says a number: the lines listed, the find ↑↓ is on, or the
//! lines the Find Filter kept. Whether Search's Matches are painted here is
//! the Setting Search Highlight (Settings › Log view), not a switch of the bar.
//! ⌘F with the keyboard in the Bottom View goes to the Find field.
//!
//! In a Live Log Space the tab keeps up with new lines while its last row
//! shows, and stays put once scrolled up.
//!
//! The rows have the view's gutter: + on hover, a click or a drag selects,
//! B bookmarks. A Bookmark made here gets the Search, the tab's Find (while
//! its Find Filter is on) and the Filter as its note ("timeout && payment ·
//! ERROR, WARN").
//!
//! The group lives in the Log Space's view for the session only
//! (`saved::ViewState`): nothing of it is kept over a restart or a closed tab.

use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::{Ctx, NO_LOG};
use crate::file::{Cell, ParsedRow};
use crate::grid::{CellText, Gutter, GutterState, RowId, at_or, cell, cell_paint, gutter, message_cell, text_cell};
use crate::marks::CellAt;
use crate::kit::*;
use crate::layers::{Paint, Span, hit_spans, render_layers};
use crate::marks::{Bookmark, FpTab};
use crate::search::{Compiled, hit_bg};
use crate::state::*;
use log_core::filter::FilterPass;
use log_core::rows::Rows;
use nsh_core::element::ElementRef;
use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::element::input;
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::ops::Range;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The most lines of a stack trace that follow their parent line.
const MAX_TRACE: usize = 500;
/// How long Find waits after the last key before it scans: typing a word
/// scans once, not once per letter.
const FIND_PAUSE: Duration = Duration::from_millis(100);

/// A Focus Tab: its number and its Find (Search is the Log Space's,
/// `Ws::query`). The open tab's Find is the signals of [`Fp`]; what is kept
/// here is written when another tab opens.
#[derive(Clone, PartialEq, Debug)]
pub struct FTab {
    pub number: u32,
    pub find: String,
    pub find_regex: bool,
    pub find_filter: bool,
}

impl FTab {
    pub fn new(number: u32) -> Self {
        FTab { number, find: String::new(), find_regex: false, find_filter: false }
    }

    /// The tab's Find Filter narrows it: on, with something to find. Its
    /// name then has a funnel.
    pub fn narrows(&self) -> bool {
        self.find_filter && !self.find.trim().is_empty()
    }
}

/// The lines every Focus Tab lists before Find (Filter ∩ the Log Space's
/// Search; not the tab's): rows of the shown view,
/// ascending; `cont` are those that continue the line above (a stack trace).
#[derive(Clone, Default, Debug)]
pub struct Listed {
    pub space: u64,
    seq: u64,
    /// The [`Space::lineage`](crate::space::Space::lineage) it was worked out from.
    lineage: u64,
    pub rows: Arc<Vec<usize>>,
    pub cont: Arc<Vec<usize>>,
    /// What the tab says when it lists no line.
    pub notice: Option<String>,
}

impl PartialEq for Listed {
    fn eq(&self, o: &Self) -> bool {
        self.space == o.space && self.seq == o.seq
    }
}

impl Listed {
    /// Whether `o` lists the same lines of the same rows: the same Log Space
    /// and lineage (a Live batch only added rows at the end, so every row
    /// listed is the text it was), the same rows, continuations and notice.
    /// Not `seq`, which says only when it was worked out.
    fn lists_as(&self, o: &Self) -> bool {
        self.space == o.space && self.lineage == o.lineage && self.rows == o.rows && self.cont == o.cont && self.notice == o.notice
    }
}

/// What Find found among the listed lines: the rows with a hit, ascending.
#[derive(Clone, Default)]
pub struct Hits {
    seq: u64,
    pub compiled: Option<Arc<Compiled>>,
    pub rows: Arc<Vec<usize>>,
}

impl PartialEq for Hits {
    fn eq(&self, o: &Self) -> bool {
        self.seq == o.seq
    }
}

/// The Focus Pane's signals (one field of `Ws`).
#[derive(Clone, Copy)]
pub struct Fp {
    pub tabs: Signal<Vec<FTab>>,
    /// The place in `tabs` of the open Focus Tab.
    pub active: Signal<usize>,
    pub listed: Signal<Listed>,
    /// The lines shown: the listed ones, or only Find's hits while the Find Filter is on.
    pub shown: Signal<Arc<Vec<usize>>>,
    /// The open tab's Find: the field, Regex, Find Filter.
    pub find: Signal<String>,
    pub find_regex: Signal<bool>,
    pub find_filter: Signal<bool>,
    /// The keyboard is in the Bottom View (a row or the Find field was the
    /// last thing used): ⌘F goes to the Find field, not to Search.
    pub keys_here: Signal<bool>,
    /// The Find field has the keyboard: ⌘F selects what it holds.
    pub find_focused: Signal<bool>,
    /// The Find field holds no valid Find (the hits of the last valid one stay).
    pub find_bad: Signal<bool>,
    pub hits: Signal<Hits>,
    /// The hit ↑↓ went to last (a row).
    pub find_at: Signal<Option<usize>>,
    /// Lines selected in this pane's gutter: B gives their Bookmark the tab's note.
    pub sel: Signal<Vec<usize>>,
    /// Where a Shift-click range starts, and a gutter drag (place in the list, y), in the pane.
    pub(crate) anchor: Signal<Option<usize>>,
    pub(crate) drag: Signal<Option<(usize, f32)>>,
    pub hover: Signal<Option<usize>>,
    /// A click in the pane selected the line: the pane does not scroll to it.
    pub(crate) from_pane: Signal<bool>,
    /// The work of the lines counted last (`filter_hl::next_work`; the
    /// window's View's, `Ws::user_view`), and Find's: an older result never
    /// replaces a newer one.
    pub(crate) seq: Signal<u64>,
    find_seq: Signal<u64>,
    /// Find's scan under way: a newer Find stops it.
    find_run: crate::filter_hl::Latest,
    pub list: ElementRef,
    pub find_field: ElementRef,
}

impl Fp {
    pub fn new() -> Self {
        Fp {
            tabs: signal(vec![FTab::new(1)]),
            active: signal(0),
            listed: signal(Listed::default()),
            shown: signal(Arc::new(Vec::new())),
            find: signal(String::new()),
            find_regex: signal(false),
            find_filter: signal(false),
            keys_here: signal(false),
            find_focused: signal(false),
            find_bad: signal(false),
            hits: signal(Hits::default()),
            find_at: signal(None),
            sel: signal(Vec::new()),
            anchor: signal(None),
            drag: signal(None),
            hover: signal(None),
            from_pane: signal(false),
            seq: signal(0),
            find_seq: signal(0),
            find_run: crate::filter_hl::Latest::new(),
            list: element_ref(),
            find_field: element_ref(),
        }
    }
}

impl Default for Fp {
    fn default() -> Self {
        Self::new()
    }
}

// ----- what a Focus Tab lists ---------------------------------------------

/// The rows of `base` (ascending) with the stack trace lines that follow
/// each, and which of them continue the line above. Blocking: reads the rows.
pub fn with_traces<R: Rows + ?Sized>(rows: &R, base: &[usize]) -> (Vec<usize>, Vec<usize>) {
    let mut out = Vec::with_capacity(base.len());
    let mut cont = Vec::new();
    let n = rows.len();
    let mut i = 0;
    while i < base.len() {
        let r = base[i];
        i += 1;
        if out.last().is_some_and(|&l| l >= r) {
            continue;
        }
        out.push(r);
        if rows.continues(r) {
            cont.push(r);
        }
        // The lines of its stack trace, up to the next listed line.
        let mut k = r + 1;
        while k < n && k - r <= MAX_TRACE && rows.continues(k) {
            out.push(k);
            cont.push(k);
            if base.get(i) == Some(&k) {
                i += 1;
            }
            k += 1;
        }
    }
    (out, cont)
}

/// Works out the listed lines whenever Search's Matches, the rows that pass
/// the Filter or the view change; Find's hits whenever those lines or the
/// Find change; and registers the pane's commands. Called once.
pub fn install(w: Ws) {
    let fp = w.fp;
    list_lines(w.user_view(), w);
    find_hits(w);

    // The lines shown: only the hits while the Find Filter is on.
    effect(move || {
        let l = fp.listed.get();
        let h = fp.hits.get();
        let rows = if fp.find_filter.get() && h.compiled.is_some() { h.rows.clone() } else { l.rows.clone() };
        fp.shown.set(rows);
    });

    // A line selected in the view: the pane scrolls to it, or to the nearest listed line before it.
    effect(move || {
        let sel = w.selected.get();
        if untracked(|| fp.from_pane.get()) {
            fp.from_pane.set(false);
            return;
        }
        let Some(n) = sel else { return };
        if !untracked(|| crate::bottom::in_sight(w, FpTab::Focus)) {
            return;
        }
        let at = untracked(|| fp.shown.with(|v| v.partition_point(|&r| r <= n).checked_sub(1)));
        if let Some(at) = at {
            fp.list.scroll_to_index(at as u32, percentage(0.3), px(0.0), false);
        }
    });

    commands(w);
}

/// The lines of View `v`'s Focus Tabs: Search ∩ Filter, with the stack
/// traces after their lines; the window's View (`install`) and each Agent
/// Tab's (`TabView::new`), under the View's owner.
pub(crate) fn list_lines(v: TabView, w: Ws) {
    let TabView { file, found, passing, pending, listed, runs, owner, .. } = v;
    // What this View last published: a Live batch that lists the same lines
    // of the same rows does not publish again, so Find does not scan again.
    let last: std::rc::Rc<std::cell::RefCell<Option<Listed>>> = Default::default();
    effect(move || {
        let seq = crate::filter_hl::next_work();
        runs.list_seq.set(seq);
        // An Agent Tab shows: its own are worked out, and mirrored in.
        if v.mirrored(w) {
            return;
        }
        let sp = file.get();
        let m = found.get();
        let pass = passing.get();
        let Some(sp) = sp else {
            listed.set(Listed { seq, ..Listed::default() });
            return;
        };
        let key = sp.key();
        let lineage = sp.space.lineage();
        let searching = m.compiled.is_some();
        let s_rows = if m.space == key { m.rows.clone() } else { Arc::new(log_core::row_set::RowSet::new()) };
        let f_rows = match pass {
            Some(p) if p.space == key => match p.rows {
                FilterPass::Rows(r) => Some(r),
                FilterPass::All { .. } => None,
            },
            _ => None,
        };
        if !searching && f_rows.is_none() {
            publish_listed(listed, &last, Listed { space: key, seq, lineage, notice: Some(NO_CONDITION.to_string()), ..Listed::default() });
            return;
        }
        let last = last.clone();
        owner.run(|| {
            spawn(async move {
                let space = sp.space.clone();
                let Ok((rows, cont)) = blocking(move || {
                    let base: Vec<usize> = match (&f_rows, searching) {
                        (Some(f), true) => s_rows.intersect(f).to_vec(),
                        (Some(f), false) => f.to_vec(),
                        (None, _) => s_rows.to_vec(),
                    };
                    space.with_rows(|rows, _| with_traces(rows, &base))
                })
                .await
                else {
                    return;
                };
                if runs.list_seq.get_untracked() != seq {
                    return;
                }
                let notice = (rows.is_empty() && !pending.get_untracked()).then(|| NONE_PASSES.to_string());
                publish_listed(listed, &last, Listed { space: key, seq, lineage, rows: Arc::new(rows), cont: Arc::new(cont), notice });
            });
        });
    });
}

/// Sets `listed` to `next`, unless `listed` still holds what `last` (the
/// one this View published before) says and `next` lists the same lines of
/// the same rows ([`Listed::lists_as`]): no row moved, so Find's hits stand.
/// A Live trim or any other new build has another lineage and always sets.
fn publish_listed(listed: Signal<Listed>, last: &std::cell::RefCell<Option<Listed>>, next: Listed) {
    let same = last.borrow().as_ref().is_some_and(|p| listed.with_untracked(|l| l.seq == p.seq) && p.lists_as(&next));
    if same {
        return;
    }
    *last.borrow_mut() = Some(next.clone());
    listed.set(next);
}

/// The rows of `rows` (the listed ones) that `hit` holds for, in order;
/// `None` once `cancel` is set (a newer Find). Scanned in parts across the
/// cores, `cancel` looked at before each part.
pub(crate) fn find_in(rows: &[usize], cancel: &AtomicBool, hit: impl Fn(usize) -> bool + Sync) -> Option<Vec<usize>> {
    log_core::par::filter_parts(0..rows.len(), cancel, |part, out| out.extend(part.map(|i| rows[i]).filter(|&r| hit(r))))
}

/// What Find does when its text or the listed lines change.
#[derive(Debug, PartialEq)]
enum FindStep<C> {
    /// Nothing: the hits and any scan under way stay.
    Keep,
    /// No Find: no hits.
    Clear,
    /// Scan the listed lines for `C`.
    Scan(C),
}

/// The step for what is typed (`Err`: not a valid Find). Wrong text keeps
/// the last valid Find, its hits and its pending scan, while the lines stay
/// (`same_lines`); new lines (another Log Space, a Filter) are scanned for
/// the last valid Find (`last_valid`, `None` before any).
fn next_find_step<C: Clone>(typed: Result<Option<C>, ()>, same_lines: bool, last_valid: Option<&Option<C>>) -> FindStep<C> {
    match typed {
        Ok(None) => FindStep::Clear,
        Ok(Some(c)) => FindStep::Scan(c),
        Err(()) if same_lines => FindStep::Keep,
        Err(()) => match last_valid {
            None => FindStep::Keep,
            Some(None) => FindStep::Clear,
            Some(Some(c)) => FindStep::Scan(c.clone()),
        },
    }
}

/// Find's hits among the listed lines. Typing waits for a pause
/// ([`FIND_PAUSE`]) before it scans, and a new Find stops the scan of the
/// one before: keys typed fast never queue full scans behind each other.
/// Text that is not a valid Find starts nothing and stops nothing.
fn find_hits(w: Ws) {
    let Ws { file, fp, root, .. } = w;
    // The lines Find last ran on, and the last valid Find.
    let seen: std::rc::Rc<std::cell::RefCell<(Option<Listed>, Option<Option<Arc<Compiled>>>)>> = Default::default();
    effect(move || {
        let l = fp.listed.get();
        let text = fp.find.get();
        let rx = fp.find_regex.get();
        let sp = file.get_untracked();
        let typed = Compiled::compile(&text, rx).map(|c| c.map(Arc::new)).map_err(|_| ());
        fp.find_bad.set(typed.is_err());
        let step = {
            let mut seen = seen.borrow_mut();
            let same_lines = seen.0.as_ref() == Some(&l);
            seen.0 = Some(l.clone());
            if let Ok(c) = &typed {
                seen.1 = Some(c.clone());
            }
            next_find_step(typed, same_lines, seen.1.as_ref())
        };
        let c = match step {
            FindStep::Keep => return,
            FindStep::Clear => None,
            FindStep::Scan(c) => Some(c),
        };
        let seq = fp.find_seq.get_untracked() + 1;
        fp.find_seq.set(seq);
        let Some(c) = c else {
            fp.find_run.stop();
            fp.hits.set(Hits { seq, ..Hits::default() });
            return;
        };
        let cancel = fp.find_run.start();
        let Some(sp) = sp else { return };
        root.run(|| {
            set_timeout(FIND_PAUSE, move || {
                // Typed again since: that Find scans instead.
                if fp.find_seq.get_untracked() != seq {
                    return;
                }
                spawn(async move {
                    let (space, c2, rows, stop) = (sp.space.clone(), c.clone(), l.rows.clone(), cancel.clone());
                    let Ok(Some(hits)) = blocking(move || find_in(&rows, &stop, |r| space.line_text(r).is_some_and(|t| c2.is_match(&t)))).await else {
                        return;
                    };
                    // Stopped or superseded since (a newer Find, other lines): never written.
                    if crate::filter_hl::run_commits(&cancel, fp.find_seq.get_untracked(), seq) {
                        fp.hits.set(Hits { seq, compiled: Some(c), rows: Arc::new(hits) });
                    }
                });
            });
        });
    });
}

/// What Find in Log takes instead of its field: the Search Expression.
const SEARCH_ARGS: &[Arg] = &[
    Arg::required("text", ArgKind::Text, "The Search Expression (&& and || combine, ( ) group, \"quotes\" keep a phrase; \"\" clears the Search)."),
    Arg::optional("regex", ArgKind::Bool, "true: the text is one regex over the whole line; left out: the Regex switch as it is."),
];

/// What Focus the Find Field takes instead of its field: the open Focus Tab's Find.
const FIND_ARGS: &[Arg] = &[
    Arg::required("text", ArgKind::Text, "The Find of the open Focus Tab (\"\" clears it)."),
    Arg::optional("regex", ArgKind::Bool, "true: the Find is a regex; left out: as it is."),
];

/// What Export Lines takes instead of the save dialog.
const EXPORT_ARGS: &[Arg] = &[Arg::required("path", ArgKind::Path, "The file the lines are written to (made, or replaced).")];

/// The pane's commands in the Command Palette's registry (which binds their keys).
fn commands(w: Ws) {
    use crate::palette_ui::{Command, Scope};
    use log_core::keymap::Command as K;
    // The Bottom View is the window's: these run where it shows.
    let c = |id: &'static str, title: &'static str, key: &'static str, keymap: Option<K>, on: Option<fn(Ws) -> bool>, run: fn(Ws)| Command { key: key.into(), keymap, log_only: true, on, ..Command::window(id, "Bottom View", title, run) };
    // On the View of the run, shown or not.
    let v = |id: &'static str, group: &'static str, title: &'static str, keymap: Option<K>, run: fn(&Ctx) -> Result<Value, String>| Command { keymap, log_only: true, ..Command::view(id, group, title, run) };
    for cmd in [
        c("focus_pane.new_tab", "New Focus Tab", "mod+shift+f", None, None, new_tab),
        c("focus_pane.toggle", "Show / Hide", "", Some(K::ToggleFocusPane), Some(|w| w.focus_open.get()), crate::bottom::toggle),
        c("focus_pane.bookmarks", "Bookmarks", "mod+shift+b", None, None, |w| crate::bottom::open_on(w, FpTab::Bookmarks)),
        Command { on: Some(|w| w.fp.find_filter.get()), args: FIND_FILTER_ARGS, ..v("focus_pane.toggle_find_filter", "Bottom View", "Find Filter", Some(K::ToggleFindFilter), toggle_find_filter) },
        Command { asks: true, args: FIND_ARGS, ..v("focus_pane.find", "Focus Find", "Focus the Find Field", Some(K::FocusFind), set_find) },
        // ⌘F: the Find field while the keyboard is in the Bottom View, else Search.
        Command { asks: true, args: SEARCH_ARGS, ..v("search.find", "Search", "Find in Log", Some(K::ToggleSearch), set_search) },
        // A setting: whatever the View.
        Command { keymap: Some(K::ToggleSearchHighlight), log_only: true, on: Some(search_highlight), ..Command::shared("focus_pane.toggle_search_highlight", "Bottom View", "Search Highlight", |w| {
            crate::settings::set_value(w, "searchHighlight", (!search_highlight(w)).to_string())
        }) },
        c("focus_pane.copy_lines", "Copy All Lines", "", Some(K::CopyFocusLines), None, copy_lines),
        // The lines the pane shows (worked out for the View shown only): on the window.
        Command { keymap: Some(K::SaveFocusLines), log_only: true, asks: true, args: EXPORT_ARGS, scope: Scope::Window, ..Command::view("focus_pane.save_lines", "Bottom View", "Export Lines…", export_lines) },
        c("focus_pane.bookmark_all", "Bookmark All Lines", "", None, None, bookmark_all),
    ] {
        w.palette.add(cmd);
    }
}

/// Find in Log with `text`: the Search of the View of `cx` (and its Regex
/// switch, when `regex` is given). Without (⌘F): [`find_here`].
fn set_search(cx: &Ctx) -> Result<Value, String> {
    let Some(text) = cx.text("text") else {
        find_here(cx.window()?);
        return Ok(Value::Null);
    };
    let v = cx.tab_view()?;
    if let Some(regex) = cx.flag("regex") {
        v.regex.set(regex);
    }
    v.query.set(text.to_string());
    Ok(Value::Null)
}

/// The open Focus Tab of a View in the background: `f` changes it.
pub(crate) fn change_open_tab(v: TabView, f: impl FnOnce(&mut FTab)) {
    let at = v.focus_active.get_untracked();
    v.focus_tabs.update(|tabs| {
        if let Some(t) = tabs.get_mut(at) {
            f(t);
        }
    });
}

/// Focus the Find Field with `text`: the Find of the open Focus Tab of the
/// View of `cx` (and its Regex, when `regex` is given). Without:
/// [`focus_find`]. On screen the pane's Find holds the open tab's (the
/// View follows it); in the background, the View's tab.
fn set_find(cx: &Ctx) -> Result<Value, String> {
    let Some(text) = cx.text("text") else {
        focus_find(cx.window()?);
        return Ok(Value::Null);
    };
    let regex = cx.flag("regex");
    if cx.on_screen() {
        let fp = cx.w.fp;
        if let Some(r) = regex {
            fp.find_regex.set(r);
        }
        fp.find.set(text.to_string());
        return Ok(Value::Null);
    }
    change_open_tab(cx.tab_view()?, |t| {
        t.find = text.to_string();
        if let Some(r) = regex {
            t.find_regex = r;
        }
    });
    Ok(Value::Null)
}

/// What Find Filter takes: on or off at once instead of switching.
const FIND_FILTER_ARGS: &[Arg] = &[Arg::optional("on", ArgKind::Bool, "true: on, false: off; left out: switched.")];

/// Find Filter of the open Focus Tab of the View of `cx`: switched, or as
/// `on` says.
fn toggle_find_filter(cx: &Ctx) -> Result<Value, String> {
    let to = cx.flag("on");
    if cx.on_screen() {
        let fp = cx.w.fp;
        fp.find_filter.set(to.unwrap_or(!fp.find_filter.get_untracked()));
        return Ok(json!({ "on": fp.find_filter.get_untracked() }));
    }
    let mut on = false;
    change_open_tab(cx.tab_view()?, |t| {
        t.find_filter = to.unwrap_or(!t.find_filter);
        on = t.find_filter;
    });
    Ok(json!({ "on": on }))
}

/// The Setting Search Highlight: Search's Matches are painted in the Bottom View.
pub fn search_highlight(w: Ws) -> bool {
    w.set.prefs.with(|p| p.switch("searchHighlight"))
}

/// Selects the whole text `text` of input `f` (an input's own selection:
/// `select_all` is for selectable views).
fn select_text(f: ElementRef, text: &str) {
    f.set_selection(0, text.encode_utf16().count() as u32);
}

/// Focus Find: Focus the Find Field. The keyboard goes to the open Focus
/// Tab's Find field (the Bottom View shows on it first); already there, what
/// it holds is selected.
pub fn focus_find(w: Ws) {
    let fp = w.fp;
    fp.keys_here.set(true);
    let f = fp.find_field;
    if fp.find_focused.get_untracked() && crate::bottom::in_sight(w, FpTab::Focus) {
        return select_text(f, &fp.find.get_untracked());
    }
    if !crate::bottom::in_sight(w, FpTab::Focus) {
        crate::bottom::open_on(w, FpTab::Focus);
    }
    set_timeout(std::time::Duration::from_millis(30), move || {
        f.focus();
        select_text(f, &fp.find.get_untracked());
    });
}

/// ⌘F where the keyboard is: in the Bottom View, the Focus Tab's Find field;
/// elsewhere the Search field (what it holds selected).
pub fn find_here(w: Ws) {
    if w.fp.keys_here.get_untracked() && w.focus_open.get_untracked() && !w.search.focused.get_untracked() {
        return focus_find(w);
    }
    let (f, q) = (w.search.field, w.query);
    if w.search.focused.get_untracked() {
        return select_text(f, &q.get_untracked());
    }
    set_timeout(std::time::Duration::from_millis(30), move || {
        f.focus();
        select_text(f, &q.get_untracked());
    });
}

// ----- tabs ----------------------------------------------------------------

/// The open tab as it is now (its Find is the pane's signals).
fn current(w: Ws) -> FTab {
    let fp = w.fp;
    let number = fp.tabs.with_untracked(|v| v.get(fp.active.get_untracked()).map_or(1, |t| t.number));
    FTab {
        number,
        find: fp.find.get_untracked(),
        find_regex: fp.find_regex.get_untracked(),
        find_filter: fp.find_filter.get_untracked(),
    }
}

/// Every Focus Tab as it is now (the open one with the pane's Find),
/// and the place of the open one: what a Log Space keeps when its tab is left.
pub fn kept_tabs(w: Ws) -> (Vec<FTab>, usize) {
    let fp = w.fp;
    let at = fp.active.get_untracked();
    let mut v = fp.tabs.get_untracked();
    if let Some(t) = v.get_mut(at) {
        *t = current(w);
    }
    (v, at)
}

/// Puts back the Focus Tabs a Log Space kept: the open one's Find goes into
/// the pane (none kept: one tab, empty).
pub fn put_tabs(w: Ws, mut tabs: Vec<FTab>, at: usize) {
    let fp = w.fp;
    if tabs.is_empty() {
        tabs.push(FTab::new(1));
    }
    let at = at.min(tabs.len() - 1);
    let t = tabs[at].clone();
    fp.tabs.set(tabs);
    fp.active.set(at);
    show_find(w, &t);
    fp.sel.set(Vec::new());
}

/// The pane shows tab `t`'s Find (Search stays: it is the Log Space's).
fn show_find(w: Ws, t: &FTab) {
    let fp = w.fp;
    fp.find.set(t.find.clone());
    fp.find_regex.set(t.find_regex);
    fp.find_filter.set(t.find_filter);
    fp.find_at.set(None);
}

/// Keeps the open tab, then opens tab `i` and shows the Bottom View on it.
pub fn open_tab(w: Ws, i: usize) {
    switch_tab(w, i);
    w.bottom.tab.set(FpTab::Focus);
    w.focus_open.set(true);
}

/// Keeps the open tab, then makes tab `i` the open one: its Find goes into
/// the pane; Search and its Matches stay, so the listed lines are not worked
/// out again (only the shown ones, by the tab's Find Filter). Where the group sits does not change (a tab pressed
/// in the part on a side or its window).
pub fn switch_tab(w: Ws, i: usize) {
    let fp = w.fp;
    let now = current(w);
    let mut v = fp.tabs.get_untracked();
    let at = fp.active.get_untracked();
    if let Some(t) = v.get_mut(at) {
        *t = now;
    }
    let Some(t) = v.get(i).cloned() else { return };
    fp.tabs.set(v);
    fp.active.set(i);
    show_find(w, &t);
}

/// New Focus Tab (+, ⌘⇧F): numbered one more than the largest, with an
/// empty Find and the Find Filter off (it lists what the others list); the
/// keyboard goes to its Find field.
pub fn new_tab(w: Ws) {
    add_tab(w, FTab::new);
    let f = w.fp.find_field;
    set_timeout(std::time::Duration::from_millis(30), move || f.focus());
}

/// Duplicate tab: a new tab with the open one's Find, its Regex and Find Filter.
pub fn duplicate_tab(w: Ws) {
    let now = current(w);
    add_tab(w, move |n| FTab { number: n, ..now.clone() });
}

/// The number a new tab gets after `numbers` (the tabs there): one more
/// than the largest; after a lone tab (shown without number), 2.
pub fn next_number(numbers: &[u32]) -> u32 {
    numbers.iter().copied().max().unwrap_or(0) + 1
}

pub(crate) fn add_tab(w: Ws, make: impl FnOnce(u32) -> FTab) {
    let fp = w.fp;
    let number = fp.tabs.with_untracked(|v| next_number(&v.iter().map(|t| t.number).collect::<Vec<_>>()));
    fp.tabs.update(|v| v.push(make(number)));
    let i = fp.tabs.with_untracked(|v| v.len() - 1);
    let place = crate::bottom::place(w, FpTab::Focus);
    if place == crate::bottom::Place::Tab {
        open_tab(w, i);
    } else {
        switch_tab(w, i);
        // On a side, the Bottom View shows it.
        if place.is_side() {
            w.focus_open.set(true);
        }
    }
}

/// Focus Tab `i`'s Find Filter narrows it now (the open one's Find is the
/// pane's signals; tracked): its name has a funnel.
pub fn narrows(w: Ws, i: usize) -> bool {
    let fp = w.fp;
    if fp.active.get() == i {
        fp.find_filter.get() && fp.find.with(|f| !f.trim().is_empty())
    } else {
        fp.tabs.with(|v| v.get(i).is_some_and(FTab::narrows))
    }
}

/// The name of a Focus Tab: always numbered ("Focus Tab 1" alone too), so a
/// second tab made or closed never changes the first tab's width.
pub fn tab_name(number: u32) -> String {
    format!("Focus Tab {number}")
}

/// The title of the window a Focus Tab has of its own: the Search, with
/// " · " and the tab's Find while its Find Filter is on; the Log Space's
/// name in place of the Search when there is none.
pub fn window_title(search: &str, find: &str, find_filter: bool, space: &str) -> String {
    let (search, find) = (search.trim(), find.trim());
    let head = if search.is_empty() { space } else { search };
    if find_filter && !find.is_empty() { format!("{head} · {find}") } else { head.to_string() }
}

/// [`window_title`] of the open Focus Tab now (tracked: the title follows).
pub fn open_window_title(w: Ws) -> String {
    window_title(&w.query.get(), &w.fp.find.get(), w.fp.find_filter.get(), &w.space_name())
}

/// Close tab: the last Focus Tab stays. The tab after it (or before) opens.
/// The one left alone shows no number and is number 1 again.
pub fn close_tab(w: Ws, i: usize) {
    let fp = w.fp;
    let at = fp.active.get_untracked();
    let mut v = fp.tabs.get_untracked();
    let Some(next) = close_among(&mut v, at, i) else { return };
    fp.tabs.set(v);
    fp.active.set(next);
    if i == at {
        // The tab closed is not kept: open the next one as it was kept.
        let t = fp.tabs.with_untracked(|v| v[next].clone());
        show_find(w, &t);
    }
}

/// Focus Tab `i` closed among `tabs`, whose open one is `at`: the open one
/// after it (the tab after the one closed, or before). None, and nothing
/// closed: the last tab stays, or there is no tab `i`.
pub fn close_among(tabs: &mut Vec<FTab>, at: usize, i: usize) -> Option<usize> {
    if tabs.len() <= 1 || i >= tabs.len() {
        return None;
    }
    tabs.remove(i);
    renumber_lone(tabs);
    Some(match i {
        i if i == at => i.min(tabs.len() - 1),
        i if i < at => at - 1,
        _ => at,
    })
}

/// A Focus Tab made by `make` (with its number) added to View `v` not on
/// screen, and opened there (on screen: [`add_tab`]). Its number.
pub fn add_view_tab(v: TabView, make: impl FnOnce(u32) -> FTab) -> u32 {
    let number = v.focus_tabs.with_untracked(|t| next_number(&t.iter().map(|t| t.number).collect::<Vec<_>>()));
    v.focus_tabs.update(|t| t.push(make(number)));
    v.focus_active.set(v.focus_tabs.with_untracked(|t| t.len() - 1));
    number
}

/// Focus Tab `i` of View `v` not on screen closed (on screen:
/// [`close_tab`]). False: the last tab stays, or there is no tab `i`.
pub fn close_view_tab(v: TabView, i: usize) -> bool {
    let mut tabs = v.focus_tabs.get_untracked();
    let Some(next) = close_among(&mut tabs, v.focus_active.get_untracked(), i) else { return false };
    v.focus_tabs.set(tabs);
    v.focus_active.set(next);
    true
}

/// A lone Focus Tab is number 1, so the next one made is 2.
pub fn renumber_lone(tabs: &mut [FTab]) {
    if let [t] = tabs {
        t.number = 1;
    }
}

/// The menu of a right click on Focus Tab `i`: what it picks acts on that tab.
/// (Opening the tab first would draw the tabs anew and drop the menu.)
pub(crate) fn tab_menu(w: Ws, i: usize, at: Point<Points>) {
    let one = w.fp.tabs.with_untracked(|v| v.len() <= 1);
    let open = move || {
        if w.fp.active.get_untracked() != i || !w.focus_open.get_untracked() || w.bottom.tab.get_untracked() != FpTab::Focus {
            open_tab(w, i);
        }
    };
    let items = vec![
        MenuItem::new("Bookmark all lines").on_select(move || {
            open();
            // The lines of a tab just opened are worked out first.
            if w.fp.listed.with_untracked(|l| l.notice.is_none() && l.rows.is_empty()) {
                set_timeout(std::time::Duration::from_millis(300), move || bookmark_all(w));
            } else {
                bookmark_all(w);
            }
        }),
        MenuItem::new("Export lines…").on_select(move || {
            open();
            let _ = export_lines(&Ctx::shown(w));
        }),
        MenuItem::separator(),
    ];
    // Left, Right, Open in new window: this tab becomes the Focus part there.
    let mut items = items;
    items.extend(crate::bottom::place_items(w, FpTab::Focus, move || {
        if w.fp.active.get_untracked() != i {
            open_tab(w, i);
        }
    }));
    items.extend([
        MenuItem::separator(),
        MenuItem::new("Duplicate tab").on_select(move || {
            open();
            duplicate_tab(w);
        }),
        MenuItem::new("Close tab").disabled(one).on_select(move || close_tab(w, i)),
    ]);
    let _ = popup_menu_at(items, at);
}

// ----- the lines' actions ------------------------------------------------------

/// The Log Space's Search, the tab's Find (while its Find Filter is on) and
/// the Filter in words, the note of a Bookmark made here: "timeout && payment
/// · user=42 · ERROR, WARN". An empty part is left out with its " · ".
pub fn note(w: Ws) -> String {
    let mut parts = Vec::new();
    let q = w.query.get_untracked();
    if !q.trim().is_empty() {
        parts.push(q.trim().to_string());
    }
    let find = w.fp.find.get_untracked();
    if w.fp.find_filter.get_untracked() && !find.trim().is_empty() {
        parts.push(find.trim().to_string());
    }
    let cols = w.fh.columns.get_untracked();
    w.fh.filter.with_untracked(|f| {
        for c in f.columns.iter().filter(|c| c.is_active()) {
            let info = cols.iter().find(|i| i.key == c.condition.column);
            parts.push(c.summary(|v| info.map_or_else(|| v.to_string(), |i| i.display(v))));
        }
    });
    let (from, to) = (w.time_from.get_untracked(), w.time_to.get_untracked());
    match (from.trim(), to.trim()) {
        ("", "") => {}
        (a, "") => parts.push(format!("from {a}")),
        ("", b) => parts.push(format!("to {b}")),
        (a, b) => parts.push(format!("{a}–{b}")),
    }
    parts.join(" · ")
}

/// The note B gives the Bookmark of `rows`: the tab's, when they were selected in this pane.
pub fn note_for(w: Ws, rows: &[usize]) -> String {
    if !rows.is_empty() && w.fp.sel.with_untracked(|s| s.as_slice() == rows) { note(w) } else { String::new() }
}

/// Bookmark all lines: every line the tab shows, in one Bookmark with the tab's note.
pub fn bookmark_all(w: Ws) {
    let rows = w.fp.shown.get_untracked().to_vec();
    let Some(space) = w.file.with_untracked(|f| f.as_ref().map(|f| f.key())) else { return };
    if rows.is_empty() {
        return w.say("This Focus Tab lists no line".into());
    }
    let note = note(w);
    let list = w.bottom.list.get_untracked();
    w.change_kept("Bookmarked all lines", |k| {
        let id = k.next_id;
        k.next_id += 1;
        k.bookmarks.push(Bookmark { id, space, rows: rows.into(), note, list, gone: Default::default(), by: None });
        k.last = Some(id);
    });
}

/// The text of the lines the tab shows, one per line.
fn lines_text(w: Ws) -> String {
    let rows = w.fp.shown.get_untracked();
    w.lines_text(&rows)
}

pub fn copy_lines(w: Ws) {
    let _ = set_clipboard_text(lines_text(w));
    w.say("Copied the lines of this Focus Tab".into());
}

/// Export lines…: the lines the tab shows, saved to `path`; without it, to
/// a file the user picks (the dialog, once a file is picked, calls this
/// again with it). Read and written off the UI thread (`marks::write_off_ui`).
pub fn export_lines(cx: &Ctx) -> Result<Value, String> {
    let w = cx.window()?;
    let Some(path) = cx.text("path") else {
        let name = format!("{}-focus.log", w.space_name());
        let cx = cx.clone();
        w.root.run(|| {
            spawn(async move {
                let dialog = nsh_core::file_dialog::SaveDialog::new().file_name(name).title("Export the lines of this Focus Tab");
                if let Ok(Some(path)) = pick_save_path(dialog).await {
                    let _ = export_lines(&cx.with_args(json!({ "path": path.to_string_lossy().into_owned() })));
                }
            })
        });
        return Ok(Value::Null);
    };
    let path = crate::picker::expand(path);
    let sp = w.file.get_untracked().ok_or(NO_LOG)?;
    let rows = w.fp.shown.get_untracked();
    let out = json!({ "path": path.to_string_lossy().into_owned(), "lines": rows.len() });
    w.root.run(|| {
        spawn(async move {
            let to = path.clone();
            let r = crate::marks::write_off_ui(move || std::fs::write(&to, crate::marks::lines_text_in(&sp, &rows) + "\n")).await;
            match r {
                Ok(()) => w.say(format!("Saved the lines to {}", path.display())),
                Err(e) => {
                    log::warn!("export lines failed: Focus Tab ({}): {}", path.display(), log_core::fail::describe(&e));
                    w.say(format!("Could not save: {e}"));
                }
            }
        })
    });
    Ok(out)
}

/// What the Find bar says, always a number: with no Find the lines listed
/// ("1 204 lines", "1 line"); with a Find and the Find Filter off, the find
/// ↑↓ is on among all of them ("3 of 41", or "41 finds" before ↑↓); with the
/// Find Filter on, the lines it kept among those listed ("41 of 1 204 lines").
pub fn count_text(finding: bool, find_filter: bool, at: Option<usize>, hits: usize, shown: usize, listed: usize) -> String {
    let lines = |n: usize| if n == 1 { "1 line".to_string() } else { format!("{} lines", spaced(n)) };
    match (finding, find_filter) {
        (false, _) => lines(shown),
        (true, true) => format!("{} of {}", spaced(shown), lines(listed)),
        (true, false) => match at {
            Some(i) => format!("{} of {}", spaced(i + 1), spaced(hits)),
            None if hits == 1 => "1 find".to_string(),
            None => format!("{} finds", spaced(hits)),
        },
    }
}

/// [`count_text`] of the open tab now (tracked).
fn count_now(w: Ws) -> String {
    let fp = w.fp;
    let (finding, hits) = fp.hits.with(|h| (h.compiled.is_some(), h.rows.clone()));
    let at = fp.find_at.get().or(w.selected.get()).and_then(|r| hits.binary_search(&r).ok());
    count_text(finding, fp.find_filter.get(), at, hits.len(), fp.shown.with(|v| v.len()), fp.listed.with(|l| l.rows.len()))
}

/// The tab lists no line: Search and Filter set nothing.
pub const NO_CONDITION: &str = "Search above or add a Filter to list lines here";
/// The tab lists no line: no line passes Search and Filter.
pub const NONE_PASSES: &str = "No line passes the Filter and Search";

/// What an empty tab says: the listed lines' notice, or that the Find
/// Filter kept none of them (`None` while it lists lines).
fn empty_text(w: Ws) -> Option<String> {
    let fp = w.fp;
    if let Some(n) = fp.listed.with(|l| l.notice.clone()) {
        return Some(n);
    }
    let listed = fp.listed.with(|l| l.rows.len());
    (listed > 0 && fp.shown.with(|v| v.is_empty())).then(|| format!("Find matches none of the {} lines", spaced(listed)))
}

/// ↑↓: the next (or previous) Find hit after the line selected, wrapping
/// around; the pane, the view and the Inspector go there.
pub fn find_step(w: Ws, forward: bool) {
    let fp = w.fp;
    let hits = fp.hits.get_untracked().rows;
    if hits.is_empty() {
        return;
    }
    let from = fp.find_at.get_untracked().or(w.selected.get_untracked());
    let i = match from {
        Some(s) if forward => {
            let p = hits.partition_point(|&r| r <= s);
            if p >= hits.len() { 0 } else { p }
        }
        Some(s) => {
            let p = hits.partition_point(|&r| r < s);
            if p == 0 { hits.len() - 1 } else { p - 1 }
        }
        None if forward => 0,
        None => hits.len() - 1,
    };
    let row = hits[i];
    fp.find_at.set(Some(row));
    go(w, row);
}

/// The pane, the view and the Inspector go to row `n`.
fn go(w: Ws, n: usize) {
    let fp = w.fp;
    if let Some(at) = fp.shown.with_untracked(|v| v.binary_search(&n).ok()) {
        fp.list.scroll_to_index(at as u32, percentage(0.3), px(0.0), false);
    }
    fp.from_pane.set(true);
    w.show_line(n);
}

/// The pane's gutter: its list is `fp.shown`, with its own anchor, drag and hover.
fn pane_gutter(w: Ws, row_h: f32) -> Gutter {
    let fp = w.fp;
    Gutter { shown: Some(fp.shown), anchor: fp.anchor, drag: fp.drag, hover: fp.hover, row_h, pane: true }
}

// ----- the rows read ------------------------------------------------------------

/// How many lines of the pane are kept read: as many as the Main View's
/// blocks (4 of 64).
const KEPT: usize = 4 * 64;
/// The lines read together, by their place in the list: a screen of rows is
/// a read or two, not two reads per row.
const BLOCK: usize = 64;

/// The lines of one space the pane read last, parsed and as stored, so
/// drawing the rows on screen again (another line chosen, the next Find
/// hit, a Search typed that keeps them) reads nothing. By line, not by
/// place in the list: the list changes with Search, Filter and Find, its
/// lines do not. The lines listed are seldom side by side (they pass a
/// Search), so it keeps lines, not blocks of the space's rows: a block
/// around each would read 64 rows to show one.
#[derive(Default)]
pub(crate) struct LinesRead {
    /// The build read: a Live batch keeps it (its lines are the same at the same rows).
    build: Build,
    /// Each line kept and its rows, the one last used at the end.
    lines: Vec<(usize, ParsedRow)>,
}

impl LinesRead {
    fn find(&self, n: usize) -> Option<usize> {
        self.lines.iter().rposition(|(m, ..)| *m == n)
    }
}

/// Line `n` of `sp` (at place `i` of `shown`), parsed and as stored. Not
/// kept: read with the lines of its block of the list not kept either, a
/// run of lines side by side in one read.
fn with_line<T>(cache: &Mutex<LinesRead>, sp: &SharedSpace, shown: &[usize], i: usize, n: usize, f: impl FnOnce(&ParsedRow, &str) -> T) -> T {
    let mut c = cache.lock().unwrap();
    if c.build != sp.build() {
        c.build = sp.build();
        c.lines.clear();
    }
    match c.find(n) {
        Some(k) => {
            let e = c.lines.remove(k);
            c.lines.push(e);
        }
        None => {
            let start = i / BLOCK * BLOCK;
            let mut want: Vec<usize> = shown.get(start..(start + BLOCK).min(shown.len())).unwrap_or_default().iter().copied().filter(|&m| m != n && c.find(m).is_none()).collect();
            // `n` last, so it is the one last used.
            want.push(n);
            let mut read = Vec::with_capacity(want.len());
            let mut sorted = want.clone();
            sorted.sort_unstable();
            let mut k = 0;
            while k < sorted.len() {
                let mut e = k + 1;
                while e < sorted.len() && sorted[e] == sorted[e - 1] + 1 {
                    e += 1;
                }
                let rows = sp.space.parsed(sorted[k], e - k);
                for (j, r) in rows.into_iter().enumerate() {
                    read.push((sorted[k] + j, r));
                }
                k = e;
            }
            for m in want {
                let r = read.iter().position(|(l, _)| *l == m).map(|p| read.swap_remove(p).1).unwrap_or_default();
                // Its stored text came with it (`ParsedRow::raw`): not read again.
                c.lines.push((m, r));
            }
            let over = c.lines.len().saturating_sub(KEPT);
            c.lines.drain(..over);
        }
    }
    let (_, r) = c.lines.last().expect("line just kept");
    f(r, &r.raw)
}

// ----- drawing -------------------------------------------------------------------

/// `s` with Syntax Color (`syn`: the row's kept spans, or none), what
/// Search finds (`search`, its own colors), Find's hits (`find`, yellow,
/// over Search's) and Markers behind. The painted stretches are
/// `<id>-hit-k` and `<id>-find-k`, for tests: named only in a build for
/// tests, and only when there is a hit.
#[allow(clippy::too_many_arguments)]
fn painted(s: &str, color: u32, syn: &[Span], search: Option<&Compiled>, find: Option<&Compiled>, find_here: bool, marks: &[(Range<usize>, u32)], id: impl FnOnce() -> String) -> Text {
    let hits = search.map(|c| hit_spans(&c.ranges(s), |i| c.color(i))).unwrap_or_default();
    let finds = find.map(|c| hit_spans(&c.ranges(s), |_| 0)).unwrap_or_default();
    let id = (!(hits.is_empty() && finds.is_empty()) && crate::probe::row_ids()).then(id);
    let (mut kh, mut kf) = (0usize, 0usize);
    render_layers(s, mono("").text_color(rgb(color)), 0..s.len(), &[syn, &hits, &finds, marks], |on| {
        let (fg, hit, found, mark) = (on[0], on[1], on[2], on[3]);
        let (bg, name) = if found.is_some() {
            kf += 1;
            (Some(if find_here { pal::FIND_CURRENT.get() } else { pal::FIND.get() }), Some(("find", kf - 1)))
        } else if let Some(c) = hit {
            kh += 1;
            (Some(hit_bg(c, false)), Some(("hit", kh - 1)))
        } else {
            (mark, None)
        };
        let id = name.and_then(|(what, k)| id.as_ref().map(|id| format!("{id}-{what}-{k}")));
        Paint { fg, bg, hit: name.is_some(), id }
    })
}

/// What a cell of the pane is called in a selection (`grid::text_cell`):
/// made only for a field, the fixed cells' names are not copied.
fn fp_name(part: &str) -> std::borrow::Cow<'static, str> {
    match part {
        "time" => "fp-time".into(),
        "source" => "fp-source".into(),
        "level" => "fp-level".into(),
        "module" => "fp-module".into(),
        key => format!("fp-{key}").into(),
    }
}

/// A line of the tab: the Main View's columns, in its order (Detected Fields
/// switched on included); a stack trace line has "_" in all
/// but MESSAGE. Each cell is one view, its text (`grid::cell`): no view
/// around it, and no rule of its own (the Gutter's and TIMESTAMP's are drawn
/// once for the tab, `grid::col_rules`). Each cell's text can be selected as
/// in the Parsed View (`grid::text_cell`), but not a "_".
#[allow(clippy::too_many_arguments)]
fn row(w: Ws, at: usize, n: usize, r: &ParsedRow, current: bool, cont: bool, raw: &str, layout: &[ViewCol], search: Option<&Compiled>, find: Option<&Compiled>, find_here: bool, row_h: f32, syntax: bool) -> View {
    // Untracked: the row is drawn again when it changes (`line_list`'s
    // memo), not whenever anything of the Bookmarks does (a note typed).
    let kept = untracked(|| w.in_bookmark(n));
    // The gutter shows the line's number in its file.
    let ln = w.file.with_untracked(|f| f.as_ref().and_then(|f| f.space.place(n)).map_or(n + 1, |(_, l)| l + 1));
    // Markers and Text Highlights, in bytes of the stored line.
    let paint = if w.has_paint() { w.paint_of(n, raw) } else { Vec::new() };
    let marks = |place: CellAt, s: &str| cell_paint(&paint, place.resolve(raw, s), s.len());
    let under = |width: f32, text: CellText, place: CellAt, color: u32, part: &str| {
        if cont {
            return cell(mono("_").text_color(rgb(pal::GHOST.get())), width);
        }
        let s = text.text();
        let body = painted(s, color, &[], search, find, find_here, &marks(place, s), || format!("fp-{}-{part}", n + 1)).row_id(|| format!("fp-{part}-{}", n + 1));
        cell(text_cell(body, w, n, fp_name(part), text, place), width)
    };
    let wd = w.widths.get();
    let mut v = view()
        .h(px(row_h))
        .flex_row()
        .items_center()
        .bg(rgb(if current { pal::SELECTED.get() } else { pal::BG.get() }))
        .hover(move |s| s.bg(rgb(pal::hovered(if current { pal::SELECTED.get() } else { pal::BG.get() }))))
        .child(gutter(w, pane_gutter(w, row_h), at, n, ln, if cont { None } else { r.marker }, GutterState { current, kept }));
    let vc = w.set.prefs.with_untracked(|p| p.switch("valueColors"));
    // The Main View's columns, in its order (ADR-0022).
    for c in layout {
        v = v.child(match c {
            ViewCol::Time => under(wd.time, CellText::of(r, &r.time), at_or(r.time.at(), false), pal::MUTED.get(), "time"),
            ViewCol::Source => under(wd.source, CellText::Name(r.source.clone()), CellAt::Outside, if vc { crate::grid::value_color(&r.source) } else { pal::SOURCE.get() }, "source"),
            ViewCol::Level => under(wd.level, CellText::of(r, &r.level), at_or(r.level.at(), false), r.level_color, "level"),
            ViewCol::Module => under(wd.module, CellText::of(r, &r.tag), at_or(r.tag.at(), false), if vc { crate::grid::value_color(r.tag()) } else { pal::SYN_MODULE.get() }, "module"),
            ViewCol::Field(key) | ViewCol::Detected(key) => {
                let (val, at) = r.field(key);
                let color = if vc { crate::grid::value_color(val) } else { pal::FG2.get() };
                let text = r.fields.iter().find(|(k, _)| k == key).map_or_else(|| CellText::Of(r.raw.clone(), Cell::default()), |(_, c)| CellText::of(r, c));
                under(wd.det(key), text, at_or(at, false), color, key)
            }
        });
    }
    {
        // A stack trace line shows its whole text.
        let (text, place) = if cont { (CellText::line(r), CellAt::At(0)) } else { (CellText::of(r, &r.message), at_or(r.message.at(), true)) };
        let msg = text.text();
        // Syntax Color: worked out the first time the row is drawn, kept with it.
        let syn = match (syntax, cont) {
            (false, _) => Vec::new(),
            (true, true) => r.line_syntax(),
            (true, false) => r.message_syntax(),
        };
        let body = painted(msg, pal::SYN_TEXT.get(), &syn, search, find, find_here, &marks(place, msg), || format!("fp-{}", n + 1)).text_size(px(font::MONO));
        v = v.child(message_cell(text_cell(body.row_id(|| format!("fp-msg-{}", n + 1)), w, n, "fp-msg".into(), text, place)));
    }
    v
}

/// The open Focus Tab: the Find bar, the column headers and its lines.
pub(crate) fn focus_tab(w: Ws) -> View {
    let row_h = w.set.prefs.with_untracked(|p| p.row_h());
    let syntax = w.set.prefs.with_untracked(|p| p.switch("syntaxColor"));
    let find_bar = find_bar(w);
    let hscroll = element_ref();
    let hscroll_w = signal(0.0_f32);
    // The sideways scroll is kept inside the content when a column gets narrower.
    crate::col_resize::track_scroll(crate::col_resize::Pane::Bottom, hscroll, hscroll_w);
    let list = line_list(w, row_h, syntax, hscroll_w);
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .child(crate::bookmarks::target_strip(w, "fp-target-strip"))
        .child(find_bar)
        // The header and the rows scroll sideways together, as wide as the
        // Main View's (the same columns, as wide); the bar shows while scrolling.
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .relative()
                .child(
                    scroll()
                        .horizontal()
                        .scrollbar(false)
                        .element_ref(&hscroll)
                        .size_full()
                        .on_layout(move |b: &Bounds<Points>| hscroll_w.set(b.size.width.0))
                        .on_scroll(move |e: &ScrollEvent| crate::col_resize::scrolled(crate::col_resize::Pane::Bottom, e.offset.x.0))
                        .test_id("fp-hscroll")
                        .child(
                            view()
                                .w(move || Length::from(px(crate::grid::content_width(w))))
                                .min_w(relative(1.0))
                                .h_full()
                                .relative()
                                .child({
                                    // The layout as a memo: a Live batch (it reads `file`) leaves the header as it is.
                                    let head = computed(move || (w.view_cols(), w.cols_hidden()));
                                    dynamic(move || {
                                        let (cols, hidden) = head.get();
                                        crate::grid::column_header(w, &cols, hidden, "fp-columns")
                                    })
                                })
                                // The Gutter's and TIMESTAMP's rules: drawn once over
                                // the rows (after them), sideways with them.
                                .child(view().flex_1().min_h(px(0.0)).relative().child(list).child(crate::grid::col_rules(w, move || w.fp.shown.with(|v| v.len()) as f32 * w.set.prefs.with(|p| p.row_h()))))
                                // The guide line of a Column Resize Handle held in this view.
                                .child(crate::col_resize::guide(crate::col_resize::Pane::Bottom)),
                        ),
                )
                .child(crate::grid::bar(hscroll, nsh_core::geometry::Axis::Horizontal, "fp-hbar", "Scroll the pane sideways")),
        )
        .child(when(move || empty_text(w).is_some(), move || empty_notice(w)))
}

/// The Find bar's height: one of a kind (the field, `size::ROW_H`, and its
/// inset above and below).
const FIND_BAR_H: f32 = 36.0;
/// The Find field's widest (when there is room) and narrowest: one of a kind.
const FIND_FIELD_MAX_W: f32 = 360.0;
const FIND_FIELD_MIN_W: f32 = 120.0;
/// Where the empty tab's notice sits below the Find bar: one of a kind.
const NOTICE_TOP: f32 = 70.0;

/// The Find bar: the field, Find Filter, the arrows, then the count. The
/// count is last: it changes width as it ticks ("41 finds", "1 of 41",
/// "10 of 41"), so before the arrows it would move them under the pointer.
fn find_bar(w: Ws) -> View {
    let fp = w.fp;
    let arrow = move |label: &'static str, tip: &'static str, id: &'static str, forward: bool| {
        box_btn(size::BTN_SM, size::BTN_SM, radius::MD)
            .label(tip)
            .test_id(id)
            .on_press(move || find_step(w, forward))
            .child(ui(label).text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get())))
    };
    view()
        .h(px(FIND_BAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .px(px(sp::LG))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(find_field(w))
        .child(icon_btn(ic::FILTER, "Show only lines with a find (Find Filter)", "fp-find-filter", move || fp.find_filter.get(), move || fp.find_filter.set(!fp.find_filter.get())).flex_shrink_0())
        .child(arrow("↑", "Previous find  ↑", "fp-find-prev", false).flex_shrink_0())
        .child(arrow("↓", "Next find  ↓", "fp-find-next", true).flex_shrink_0())
        .child(mono(move || SharedString::from(count_now(w))).ml(px(sp::SM)).flex_shrink(1.0).min_w(px(0.0)).truncate().text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())).test_id("fp-count"))
}

/// The Find field: as wide as 360 when there is room; narrower, the field gives way, not the buttons after it.
fn find_field(w: Ws) -> View {
    use crate::history::{self, Which};
    let fp = w.fp;
    let find_box = element_ref();
    view()
        .flex_1()
        .max_w(px(FIND_FIELD_MAX_W))
        .min_w(px(FIND_FIELD_MIN_W))
        .h(px(size::ROW_H))
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .pl(px(sp::MD))
        .pr(px(sp::XXS))
        .rounded(px(radius::MD))
        .border(px(1.0))
        .border_color(move || rgb(if fp.find_bad.get() { pal::ERROR.get() } else { pal::LINE.get() }))
        .element_ref(&find_box)
        .child(icon(ic::SEARCH, size::ICON_SM).text_color(rgb(pal::FAINT.get())))
        .child(
            input()
                .flex_1()
                .min_w(px(0.0))
                .font_family(MONO)
                .text_size(px(font::MONO))
                .placeholder(move || if fp.find_regex.get() { "Find (regex) in these lines".to_string() } else { "Find in these lines — && || \" \"".to_string() })
                .label("Find in Focus Tab")
                .value(fp.find)
                .on_change(move |s: &str| {
                    fp.find.set(s.to_string());
                    fp.find_at.set(None);
                })
                .submit_behavior(nsh_core::SubmitBehavior::Submit)
                // Enter (and the focus leaving) writes the Focus Find History entry.
                .on_submit(move |_: &str| {
                    find_step(w, true);
                    history::note(w, Which::Find);
                })
                // ↑↓ in the field go from one hit to the next (keys of the field, not of
                // the window: the window's ↑↓ belong to Search's field); while the
                // history is open, its list takes them.
                .on_key_press(move |k: &str| match k {
                    _ if history::is_open(w, Which::Find) => {}
                    "ArrowDown" => find_step(w, true),
                    "ArrowUp" => find_step(w, false),
                    _ => {}
                })
                .on_focus(move || {
                    w.hist.find_focused.set(true);
                    fp.find_focused.set(true);
                    fp.keys_here.set(true);
                })
                .on_blur(move || {
                    w.hist.find_focused.set(false);
                    fp.find_focused.set(false);
                    history::note(w, Which::Find);
                })
                .element_ref(&fp.find_field)
                .test_id("fp-find"),
        )
        .child(history::button(w, Which::Find))
        .child(
            view()
                .w(px(size::BTN))
                .h(px(size::BTN_SM))
                .rounded(px(radius::MD))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(move || if fp.find_regex.get() { rgb(pal::ACCENT_SOFT.get()) } else { rgba(0) })
                .label("Regex: the whole find is one regex")
                .test_id("fp-find-regex")
                .on_press(move || fp.find_regex.set(!fp.find_regex.get()))
                .child(mono(".*").text_size(px(font::SM)).text_color(move || rgb(if fp.find_regex.get() { pal::ACCENT.get() } else { pal::MUTED.get() }))),
        )
        .child(history::list(w, Which::Find, find_box, FIND_FIELD_MAX_W))
}

/// The lines of the tab: a virtual list, a row per line shown.
fn line_list(w: Ws, row_h: f32, syntax: bool, hscroll_w: Signal<f32>) -> impl IntoElement {
    let Ws { fp, file, search, fh, .. } = w;
    let cache = Arc::new(Mutex::new(LinesRead::default()));
    // What every row reads that a Live batch sets again (a new build, the
    // lines listed again, Search and Find compiled again) but does not
    // change: memos, so the batch draws only the rows it changes.
    let build = w.build;
    let layout = computed(move || w.view_cols());
    let hl = computed(move || crate::search::SameSearch(if search_highlight(w) { search.found.with(|f| f.compiled.clone()) } else { None }));
    let find = computed(move || crate::search::SameSearch(fp.hits.with(|h| h.compiled.clone())));
    nsh_core::element::list(move || fp.shown.with(|v| v.len()), move |at| {
        let cache = cache.clone();
        // The row's line, and whether it is the current line or the Find
        // hit stood on: memos, so another line chosen (or the next hit)
        // draws again the two rows it changes, not every row of the pane.
        let line = computed(move || fp.shown.with(|v| v.get(at.index()).copied()));
        let current = computed(move || line.get().is_some_and(|n| w.selected.get() == Some(n)));
        let find_here = computed(move || line.get().is_some_and(|n| fp.find_at.get() == Some(n)));
        let cont = computed(move || line.get().is_some_and(|n| fp.listed.with(|l| l.cont.binary_search(&n).is_ok())));
        let paint = computed(move || line.get().and_then(|n| fh.paints.with(|p| p.as_ref().and_then(|p| build.with(|b| b.and_then(|b| p.color(b.key, n)))))));
        let in_bookmark = computed(move || line.get().is_some_and(|n| w.in_bookmark(n)));
        view().h(px(row_h)).child(dynamic(move || {
            let i = at.index();
            let Some(n) = line.get() else { return view().h(px(row_h)) };
            // Whether the line is in a Bookmark: `row` reads it untracked.
            let _ = in_bookmark.get();
            #[cfg(any(test, feature = "testing"))]
            crate::probe::focus_row(n);
            // The build, tracked through `build` (see the Main View's rows).
            if build.get().is_none() {
                return view().h(px(row_h));
            }
            let Some(sp) = file.get_untracked() else { return view().h(px(row_h)) };
            let cont = cont.get();
            let hl = hl.get().0;
            let find = find.get().0;
            let (current, find_here) = (current.get(), find_here.get());
            let paint = paint.get();
            let layout = layout.get();
            // The rows near it in the list, read with it (not tracked: the row
            // is drawn again when its own line changes, `line`).
            let v = fp.shown.with_untracked(|shown| with_line(&cache, &sp, shown, i, n, |r, raw| row(w, i, n, r, current, cont, raw, &layout, hl.as_deref(), find.as_deref(), find_here, row_h, syntax)))
                .on_press(move || {
                    fp.from_pane.set(true);
                    fp.keys_here.set(true);
                    w.show_line(n);
                })
                .on_context_menu(move |e: &ContextMenuEvent| {
                    if !w.marks.lines.with_untracked(|v| v.contains(&n)) {
                        fp.sel.set(vec![n]);
                    }
                    w.lines_menu(n, e.page_position)
                })
                .row_id(|| format!("fp-row-{}", n + 1));
            match paint {
                Some(c) if !current => {
                    let c = crate::filter_hl::row_ground(c);
                    v.bg(rgb(c)).hover(move |s| s.bg(rgb(pal::hovered(c))))
                }
                _ => v,
            }
        }))
    })
    .estimated_item_size(px(row_h))
    // New lines (Live): while its last row shows, the tab stays at its end
    // (the newest line in sight); scrolled up, what shows stays where it is.
    // Its own, whatever the Main View's Follow; the current line stays.
    .follow_end(px(row_h))
    // Room for the horizontal bar under the last row (`grid::hbar_room`).
    .footer(crate::grid::hbar_room(w, hscroll_w))
    .size_full()
    .element_ref(&fp.list)
    .test_id("fp-list")
}

/// Why the tab is empty; when only the Find Filter emptied it, the button that turns it off.
fn empty_notice(w: Ws) -> View {
    let fp = w.fp;
    view()
        .absolute()
        .top(px(NOTICE_TOP))
        .left(px(0.0))
        .right(px(0.0))
        .items_center()
        .gap(px(sp::MD))
        .child(text(move || SharedString::from(empty_text(w).unwrap_or_default())).font_family(SANS).text_size(px(font::MD)).text_color(rgb(pal::FAINT.get())).test_id("fp-notice"))
        // Only the Find Filter emptied the tab: turning it off lists them again.
        .child(when(move || fp.listed.with(|l| l.notice.is_none()), move || {
            pressable()
                .px(px(sp::LG))
                .py(px(sp::XS))
                .rounded(px(radius::MD))
                .border(px(1.0))
                .border_color(rgb(pal::LINE.get()))
                .test_id("fp-find-filter-off")
                .on_press(move || fp.find_filter.set(false))
                .child(ui("Turn off Find Filter").text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())))
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws the rows at places `places` of the list `shown`; how many
    /// times the space was read.
    fn screen(cache: &Mutex<LinesRead>, sp: &SharedSpace, shown: &[usize], places: std::ops::Range<usize>) -> usize {
        crate::probe::take();
        for i in places {
            let n = shown[i];
            let (msg, raw) = with_line(cache, sp, shown, i, n, |r, raw| (r.message().to_string(), raw.to_string()));
            assert_eq!(msg, format!("api line {n}"));
            assert!(raw.ends_with(&msg), "{raw}");
        }
        crate::probe::take().parsed
    }

    #[test]
    fn a_redraw_of_the_pane_reads_nothing() {
        let sp = crate::grid::tests::space_of("fp", 3000);
        let cache = Mutex::new(LinesRead::default());
        // A Search keeps every third line, and a run of lines side by side.
        let mut shown: Vec<usize> = (0..600).map(|k| k * 3).collect();
        shown.extend(2000..2300);
        // A screen of 40 rows: its block of the list read, a line at a time
        // (none side by side).
        assert_eq!(screen(&cache, &sp, &shown, 10..50), 64);
        // Drawn again (another line chosen, the next Find hit): no read.
        assert_eq!(screen(&cache, &sp, &shown, 10..50), 0);
        // Scrolled a little and back: only the block below, then nothing.
        assert_eq!(screen(&cache, &sp, &shown, 40..80), 64);
        assert_eq!(screen(&cache, &sp, &shown, 10..50), 0);
        // A Search typed that keeps the lines on screen: none read again.
        let narrower: Vec<usize> = shown.iter().copied().filter(|n| n % 2 == 0).collect();
        assert_eq!(screen(&cache, &sp, &narrower, 5..25), 0);
        // Lines side by side: a block of the list is one read.
        let at = shown.iter().position(|&n| n == 2000).unwrap();
        assert_eq!(screen(&cache, &sp, &shown, at + 64 - at % 64..at + 64 - at % 64 + 40), 1);
        // The whole list: never more lines kept than 4 blocks of 64.
        for start in (0..shown.len()).step_by(40) {
            screen(&cache, &sp, &shown, start..(start + 40).min(shown.len()));
            assert!(cache.lock().unwrap().lines.len() <= KEPT);
        }
    }

    #[test]
    fn syntax_color_is_worked_out_once_per_line_kept() {
        let sp = crate::grid::tests::space_of("fp_syn", 3000);
        let cache = Mutex::new(LinesRead::default());
        let shown: Vec<usize> = (0..600).map(|k| k * 3).collect();
        let colored = |shown: &[usize], places: std::ops::Range<usize>| {
            crate::probe::take();
            for i in places {
                let n = shown[i];
                with_line(&cache, &sp, shown, i, n, |r, _| assert!(!r.message_syntax().is_empty()));
            }
            crate::probe::take().row_syntax
        };
        assert_eq!(colored(&shown, 10..50), 40);
        // Drawn again (another line chosen, the next Find hit): none tokenized.
        assert_eq!(colored(&shown, 10..50), 0);
        // A Search typed that keeps the lines on screen: none tokenized again.
        let narrower: Vec<usize> = shown.iter().copied().filter(|n| n % 2 == 0).collect();
        assert_eq!(colored(&narrower, 5..25), 0);
        // Scrolled and back: only the lines not drawn yet.
        assert_eq!(colored(&shown, 30..70), 20);
        assert_eq!(colored(&shown, 10..70), 0);
    }

    #[test]
    fn a_lone_tab_is_numbered_and_is_1_again() {
        let names = |v: &[FTab]| v.iter().map(|t| tab_name(t.number)).collect::<Vec<_>>();
        let mut v = vec![FTab::new(1)];
        assert_eq!(names(&v), ["Focus Tab 1"]);
        // A second tab: both numbered.
        v.push(FTab::new(next_number(&[1])));
        assert_eq!(names(&v), ["Focus Tab 1", "Focus Tab 2"]);
        // 1, 2, 3; 2 closed; a new one is 4 (no number is used again).
        v.push(FTab::new(3));
        v.remove(1);
        renumber_lone(&mut v);
        let n: Vec<u32> = v.iter().map(|t| t.number).collect();
        v.push(FTab::new(next_number(&n)));
        assert_eq!(names(&v), ["Focus Tab 1", "Focus Tab 3", "Focus Tab 4"]);
        // 1 and 3; 1 closed: the one left is 1 again.
        let mut v = vec![FTab::new(1), FTab::new(3)];
        v.remove(0);
        renumber_lone(&mut v);
        assert_eq!(names(&v), ["Focus Tab 1"]);
        v.push(FTab::new(next_number(&[v[0].number])));
        assert_eq!(names(&v), ["Focus Tab 1", "Focus Tab 2"]);
    }

    #[test]
    fn the_own_window_is_titled_by_search_and_find() {
        // Only Search (the Find Filter off: its Find is left out).
        assert_eq!(window_title("timeout && payment", "user=42", false, "Payment"), "timeout && payment");
        // The Find Filter on.
        assert_eq!(window_title("timeout", "user=42", true, "Payment"), "timeout · user=42");
        // No Search: the Log Space's name; the Find Filter on with no Find changes nothing.
        assert_eq!(window_title("", "", true, "Payment"), "Payment");
        assert_eq!(window_title("  ", "", false, "Payment"), "Payment");
        // No Search but a Find Filter: the name stands for the Search.
        assert_eq!(window_title("", "user=42", true, "Payment"), "Payment · user=42");
        // Search changed: the title follows.
        assert_eq!(window_title("refused", "", false, "Payment"), "refused");
    }

    #[test]
    fn the_find_bar_always_says_a_number() {
        // No Find: the lines listed.
        assert_eq!(count_text(false, false, None, 0, 1204, 1204), "1 204 lines");
        assert_eq!(count_text(false, true, None, 0, 1, 1), "1 line");
        assert_eq!(count_text(false, false, None, 0, 0, 0), "0 lines");
        // Find, the Find Filter off: the find ↑↓ is on among all of them.
        assert_eq!(count_text(true, false, Some(2), 41, 1204, 1204), "3 of 41");
        assert_eq!(count_text(true, false, None, 41, 1204, 1204), "41 finds");
        assert_eq!(count_text(true, false, None, 1, 1204, 1204), "1 find");
        // Find, the Find Filter on: the lines kept among those listed.
        assert_eq!(count_text(true, true, Some(2), 41, 41, 1204), "41 of 1 204 lines");
        assert_eq!(count_text(true, true, None, 1, 1, 1), "1 of 1 line");
    }

    #[test]
    fn the_funnel_marks_a_tab_its_find_filter_narrows() {
        let mut t = FTab::new(1);
        assert!(!t.narrows());
        t.find_filter = true;
        assert!(!t.narrows(), "the Find Filter on with no Find narrows nothing");
        t.find = "  ".into();
        assert!(!t.narrows());
        t.find = "user=42".into();
        assert!(t.narrows());
        t.find_filter = false;
        assert!(!t.narrows());
    }
}

#[cfg(test)]
mod find_tests {
    use super::{FindStep, find_in, next_find_step as find_step};
    use crate::filter_hl::run_commits;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn wrong_text_keeps_the_pending_find() {
        // Lines unchanged: nothing starts or stops, so the valid Find typed
        // before still scans after its pause.
        assert_eq!(find_step::<&str>(Err(()), true, Some(&Some("timeout"))), FindStep::Keep);
        assert_eq!(find_step::<&str>(Err(()), true, None), FindStep::Keep);
        // New lines (another Log Space): the last valid Find scans them.
        assert_eq!(find_step(Err(()), false, Some(&Some("timeout"))), FindStep::Scan("timeout"));
        assert_eq!(find_step::<&str>(Err(()), false, Some(&None)), FindStep::Clear);
        assert_eq!(find_step::<&str>(Err(()), false, None), FindStep::Keep);
        assert_eq!(find_step(Ok(Some("x")), true, None), FindStep::Scan("x"));
        assert_eq!(find_step::<&str>(Ok(None), true, Some(&Some("x"))), FindStep::Clear);
    }

    #[test]
    fn a_stopped_or_superseded_find_never_writes_its_hits() {
        let run = AtomicBool::new(false);
        assert!(run_commits(&run, 4, 4));
        // A newer Find (or other lines) counted since.
        assert!(!run_commits(&run, 5, 4));
        // Stopped (another Log Space, a newer scan), even as the last counted.
        run.store(true, Ordering::Relaxed);
        assert!(!run_commits(&run, 4, 4));
    }

    #[test]
    fn finds_the_listed_rows_in_order_across_parts() {
        let rows: Vec<usize> = (0..50_000).map(|i| i * 3).collect();
        let go = AtomicBool::new(false);
        let hits = find_in(&rows, &go, |r| r % 7 == 0).unwrap();
        let want: Vec<usize> = rows.iter().copied().filter(|r| r % 7 == 0).collect();
        assert_eq!(hits, want);
    }

    #[test]
    fn a_stopped_find_gives_nothing() {
        let rows: Vec<usize> = (0..50_000).collect();
        let stop = AtomicBool::new(true);
        assert!(find_in(&rows, &stop, |_| true).is_none());
        assert!(find_in(&rows[..10], &stop, |_| true).is_none());
    }
}
