//! The Focus Pane: collapsed to its tab strip by default. One tab shows at a
//! time: a Focus Tab, or Bookmarks (`bookmarks`); a click on another tab
//! switches, a click on the one shown (or ⌄) collapses the pane.
//!
//! A Focus Tab lists the lines that pass both Search (the view bar's field)
//! and Filter (the right dock), worked out off the UI thread; a stack trace
//! follows its parent line, with "_" in the other columns. The Parsed View
//! above keeps every line, and no line is counted anywhere. A click on a
//! line makes the view and the Inspector go there. Each Focus Tab keeps its
//! own Search: opening a tab puts its Search in the view bar's field.
//!
//! The Find field at the top of the tab looks among the tab's lines like
//! Search does (&& || " ", `.*` for a regex). Its hits are painted yellow in
//! the pane only, ↑↓ go from one to the next, and the funnel (Find Filter)
//! keeps only the lines with a hit. The pen (Search Highlight) paints what
//! Search finds in the pane, or not.
//!
//! The rows have the view's gutter: + on hover, a click or a drag selects,
//! B bookmarks. A Bookmark made here gets the tab's Search and Filter as
//! its note ("timeout && payment · ERROR, WARN").

use crate::file::{DEFAULT_COLOR, ParsedRow, spans_of};
use crate::grid::{COL_GUTTER, COL_LEVEL, COL_MODULE, COL_SOURCE, COL_TIME, cell};
use crate::kit::*;
use crate::marks::{Bookmark, FpTab};
use crate::search::{Compiled, hit_bg};
use crate::state::*;
use log_core::filter::FilterPass;
use log_core::focus::{FocusPaneNotice, FocusTab};
use log_core::rows::Rows;
use nsh_core::element::ElementRef;
use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::element::input;
use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};
use std::ops::Range;
use std::sync::Arc;

/// The yellow of a Find hit, and of the hit Find is on.
pub const FIND_BG: u32 = 0xFFE27A;
pub const FIND_CURRENT_BG: u32 = 0xFFC233;
/// The most lines of a stack trace that follow their parent line.
const MAX_TRACE: usize = 500;

/// A Focus Tab: its number, its Search, and its Find. The open tab's Search
/// is the view bar's field (`Ws::query`, `Ws::regex`) and its Find the
/// signals of [`Fp`]; what is kept here is written when another tab opens.
#[derive(Clone, PartialEq, Debug)]
pub struct FTab {
    pub number: u32,
    pub query: String,
    pub regex: bool,
    pub find: String,
    pub find_regex: bool,
    pub find_filter: bool,
    pub pen: bool,
}

impl FTab {
    fn new(number: u32, pen: bool) -> Self {
        FTab { number, query: String::new(), regex: false, find: String::new(), find_regex: false, find_filter: false, pen }
    }

    /// "1 payment": the number and the start of its Search (log_core's label).
    pub fn label(&self) -> String {
        let mut t = FocusTab::new(self.number);
        t.search.query = self.query.clone();
        t.label()
    }
}

/// The lines the open Focus Tab lists before Find: rows of the shown view,
/// ascending; `cont` are those that continue the line above (a stack trace).
#[derive(Clone, Default, Debug)]
pub struct Listed {
    pub space: u64,
    seq: u64,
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
    /// The open tab's Find: the field, Regex, Find Filter, the pen (Search Highlight).
    pub find: Signal<String>,
    pub find_regex: Signal<bool>,
    pub find_filter: Signal<bool>,
    pub pen: Signal<bool>,
    /// The Find field holds no valid Find (the hits of the last valid one stay).
    pub find_bad: Signal<bool>,
    pub hits: Signal<Hits>,
    /// The hit ↑↓ went to last (a row).
    pub find_at: Signal<Option<usize>>,
    /// Lines selected in this pane's gutter: B gives their Bookmark the tab's note.
    pub sel: Signal<Vec<usize>>,
    /// Where a Shift-click range starts, and a gutter drag (place in the list, y), in the pane.
    anchor: Signal<Option<usize>>,
    drag: Signal<Option<(usize, f32)>>,
    pub hover: Signal<Option<usize>>,
    /// A click in the pane selected the line: the pane does not scroll to it.
    from_pane: Signal<bool>,
    /// Counts the works started (the lines, Find's hits), so an older result never replaces a newer one.
    seq: Signal<u64>,
    find_seq: Signal<u64>,
    pub list: ElementRef,
    pub find_field: ElementRef,
}

impl Fp {
    pub fn new() -> Self {
        Fp {
            tabs: signal(vec![FTab::new(1, true)]),
            active: signal(0),
            listed: signal(Listed::default()),
            shown: signal(Arc::new(Vec::new())),
            find: signal(String::new()),
            find_regex: signal(false),
            find_filter: signal(false),
            pen: signal(true),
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
            list: element_ref(),
            find_field: element_ref(),
        }
    }

    fn next_seq(self) -> u64 {
        let s = self.seq.get_untracked() + 1;
        self.seq.set(s);
        s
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
    let Ws { file, search, fh, fp, root, .. } = w;
    fp.pen.set(w.set.prefs.with_untracked(|p| p.switch("searchHighlight")));
    fp.tabs.update(|v| v[0].pen = fp.pen.get_untracked());

    // The lines: Search ∩ Filter, with the stack traces after their lines.
    effect(move || {
        let sp = file.get();
        let m = search.found.get();
        let pass = fh.passing.get();
        let seq = fp.next_seq();
        let Some(sp) = sp else {
            fp.listed.set(Listed { seq, ..Listed::default() });
            return;
        };
        let key = sp.key();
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
            let notice = FocusPaneNotice::Hint.title();
            fp.listed.set(Listed { space: key, seq, notice: Some(notice), ..Listed::default() });
            return;
        }
        let expression = untracked(|| w.query.get());
        root.run(|| {
            spawn(async move {
                let space = sp.space.clone();
                let filtering = f_rows.is_some();
                let none_pass = f_rows.as_ref().is_some_and(|r| r.is_empty());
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
                if fp.seq.get_untracked() != seq {
                    return;
                }
                let notice = (rows.is_empty() && !search.pending.get_untracked()).then(|| FocusPaneNotice::for_empty_pane(searching.then_some(expression.as_str()), filtering, none_pass).title());
                fp.listed.set(Listed { space: key, seq, rows: Arc::new(rows), cont: Arc::new(cont), notice });
            });
        });
    });

    // Find's hits among the listed lines.
    effect(move || {
        let l = fp.listed.get();
        let text = fp.find.get();
        let rx = fp.find_regex.get();
        let sp = file.get_untracked();
        let seq = fp.find_seq.get_untracked() + 1;
        fp.find_seq.set(seq);
        match Compiled::compile(&text, rx) {
            // Wrong text leaves the hits of the last valid Find.
            Err(_) => fp.find_bad.set(true),
            Ok(None) => {
                fp.find_bad.set(false);
                fp.hits.set(Hits { seq, ..Hits::default() });
            }
            Ok(Some(c)) => {
                fp.find_bad.set(false);
                let Some(sp) = sp else { return };
                let c = Arc::new(c);
                root.run(|| {
                    spawn(async move {
                        let (space, c2, rows) = (sp.space.clone(), c.clone(), l.rows.clone());
                        let Ok(hits) = blocking(move || {
                            let at = log_core::par::filter_range(0..rows.len(), |i| space.line_text(rows[i]).is_some_and(|t| c2.is_match(&t)));
                            at.into_iter().map(|i| rows[i]).collect::<Vec<_>>()
                        })
                        .await
                        else {
                            return;
                        };
                        if fp.hits.with_untracked(|h| h.seq < seq) {
                            fp.hits.set(Hits { seq, compiled: Some(c), rows: Arc::new(hits) });
                        }
                    });
                });
            }
        }
    });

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
        if !untracked(|| w.focus_open.get() && w.marks.tab.get() == FpTab::Focus) {
            return;
        }
        let at = untracked(|| fp.shown.with(|v| v.partition_point(|&r| r <= n).checked_sub(1)));
        if let Some(at) = at {
            fp.list.scroll_to_index(at as u32, percentage(0.3), px(0.0), false);
        }
    });

    commands(w);
}

/// The pane's commands in the Command Palette's registry (which binds their keys).
fn commands(w: Ws) {
    use crate::palette_ui::Command;
    use log_core::keymap::Command as K;
    let c = |id, title, key, keymap: Option<K>, on: Option<fn(Ws) -> bool>, run: fn(Ws)| Command { id, group: "Focus Pane", title, key, keymap, log_only: true, on, run };
    for cmd in [
        c("focus_pane.new_tab", "New Focus Tab", "mod+shift+f", None, None, new_tab),
        c("focus_pane.toggle", "Show / Hide", "", Some(K::ToggleFocusPane), Some(|w| w.focus_open.get()), |w| w.focus_open.set(!w.focus_open.get())),
        c("focus_pane.bookmarks", "Bookmarks", "", None, None, |w| {
            w.marks.tab.set(FpTab::Bookmarks);
            w.focus_open.set(true);
        }),
        c("focus_pane.toggle_find_filter", "Find Filter", "", Some(K::ToggleFindFilter), Some(|w| w.fp.find_filter.get()), |w| w.fp.find_filter.set(!w.fp.find_filter.get())),
        c("focus_pane.toggle_search_highlight", "Search Highlight", "", Some(K::ToggleSearchHighlight), Some(|w| w.fp.pen.get()), |w| w.fp.pen.set(!w.fp.pen.get())),
        c("focus_pane.copy_lines", "Copy All Lines", "", Some(K::CopyFocusLines), None, copy_lines),
        c("focus_pane.save_lines", "Export Lines…", "", Some(K::SaveFocusLines), None, export_lines),
        c("focus_pane.bookmark_all", "Bookmark All Lines", "", None, None, bookmark_all),
    ] {
        w.palette.add(cmd);
    }
}

// ----- tabs ----------------------------------------------------------------

/// The open tab as it is now (its Search is the view bar's field).
fn current(w: Ws) -> FTab {
    let fp = w.fp;
    let number = fp.tabs.with_untracked(|v| v.get(fp.active.get_untracked()).map_or(1, |t| t.number));
    FTab {
        number,
        query: w.query.get_untracked(),
        regex: w.regex.get_untracked(),
        find: fp.find.get_untracked(),
        find_regex: fp.find_regex.get_untracked(),
        find_filter: fp.find_filter.get_untracked(),
        pen: fp.pen.get_untracked(),
    }
}

/// Keeps the open tab, then opens tab `i`: its Search goes into the view bar's field.
pub fn open_tab(w: Ws, i: usize) {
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
    w.query.set(t.query);
    w.regex.set(t.regex);
    fp.find.set(t.find);
    fp.find_regex.set(t.find_regex);
    fp.find_filter.set(t.find_filter);
    fp.pen.set(t.pen);
    fp.find_at.set(None);
    w.marks.tab.set(FpTab::Focus);
    w.focus_open.set(true);
}

/// + (⌘⇧F): a new, empty Focus Tab, numbered one more than the largest.
pub fn new_tab(w: Ws) {
    add_tab(w, |n| FTab::new(n, w.set.prefs.with_untracked(|p| p.switch("searchHighlight"))));
}

/// Duplicate tab: a new tab with the open one's Search and Find.
pub fn duplicate_tab(w: Ws) {
    let now = current(w);
    add_tab(w, move |n| FTab { number: n, ..now.clone() });
}

fn add_tab(w: Ws, make: impl FnOnce(u32) -> FTab) {
    let fp = w.fp;
    let number = fp.tabs.with_untracked(|v| v.iter().map(|t| t.number).max().unwrap_or(0)) + 1;
    fp.tabs.update(|v| v.push(make(number)));
    let i = fp.tabs.with_untracked(|v| v.len() - 1);
    open_tab(w, i);
}

/// Close tab: the last Focus Tab stays. The tab after it (or before) opens.
pub fn close_tab(w: Ws, i: usize) {
    let fp = w.fp;
    if fp.tabs.with_untracked(|v| v.len() <= 1) {
        return;
    }
    let at = fp.active.get_untracked();
    if i == at {
        let mut v = fp.tabs.get_untracked();
        v.remove(i);
        let next = i.min(v.len() - 1);
        // The tab closed is not kept: open the next one as it was kept.
        fp.tabs.set(v);
        fp.active.set(next);
        let t = fp.tabs.with_untracked(|v| v[next].clone());
        w.query.set(t.query);
        w.regex.set(t.regex);
        fp.find.set(t.find);
        fp.find_regex.set(t.find_regex);
        fp.find_filter.set(t.find_filter);
        fp.pen.set(t.pen);
    } else {
        fp.tabs.update(|v| {
            v.remove(i);
        });
        if i < at {
            fp.active.set(at - 1);
        }
    }
}

/// The menu of a right click on Focus Tab `i`: what it picks acts on that tab.
/// (Opening the tab first would draw the tabs anew and drop the menu.)
fn tab_menu(w: Ws, i: usize, at: Point<Points>) {
    let one = w.fp.tabs.with_untracked(|v| v.len() <= 1);
    let open = move || {
        if w.fp.active.get_untracked() != i || !w.focus_open.get_untracked() || w.marks.tab.get_untracked() != FpTab::Focus {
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
        MenuItem::separator(),
        MenuItem::new("Duplicate tab").on_select(move || {
            open();
            duplicate_tab(w);
        }),
        MenuItem::new("Close tab").disabled(one).on_select(move || close_tab(w, i)),
    ];
    let _ = popup_menu_at(items, at);
}

// ----- the lines' actions ------------------------------------------------------

/// The tab's Search and Filter in words, the note of a Bookmark made here:
/// "timeout && payment · ERROR, WARN".
pub fn note(w: Ws) -> String {
    let mut parts = Vec::new();
    let q = w.query.get_untracked();
    if !q.trim().is_empty() {
        parts.push(q.trim().to_string());
    }
    let cols = w.fh.columns.get_untracked();
    w.fh.filter.with_untracked(|f| {
        for c in f.columns.iter().filter(|c| c.is_active()) {
            let info = cols.iter().find(|i| i.key == c.column);
            let mut items: Vec<String> = c.values.iter().map(|v| info.map_or_else(|| v.clone(), |i| i.display(v))).collect();
            items.extend(c.custom.iter().map(|t| format!("“{t}”")));
            let items = items.join(", ");
            parts.push(if c.hide { format!("not {items}") } else { items });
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
    w.change_kept("Bookmarked all lines", |k| {
        let id = k.next_id;
        k.next_id += 1;
        k.bookmarks.push(Bookmark { id, space, rows, note });
        k.last = Some(id);
    });
}

/// The text of the lines the tab shows, one per line.
fn lines_text(w: Ws) -> String {
    let rows = w.fp.shown.get_untracked();
    w.lines_text(&rows)
}

pub fn copy_lines(w: Ws) {
    let _ = set_clipboard(lines_text(w));
    w.say("Copied the lines of this Focus Tab".into());
}

/// Export lines…: the lines the tab shows, saved to a file the user picks.
pub fn export_lines(w: Ws) {
    let name = format!("{}-focus.log", w.space_name());
    w.root.run(|| {
        spawn(async move {
            let dialog = nsh_core::file_dialog::SaveDialog::new().file_name(name).title("Export the lines of this Focus Tab");
            if let Ok(Some(path)) = pick_save_path(dialog).await {
                match std::fs::write(&path, lines_text(w) + "\n") {
                    Ok(()) => w.say(format!("Saved the lines to {}", path.display())),
                    Err(e) => w.say(format!("Could not save: {e}")),
                }
            }
        })
    });
}

/// ⋯ of a Focus Tab: Export lines…, Open in new tab.
fn more_menu(w: Ws, at: Point<Points>) {
    let items = vec![
        MenuItem::new("Export lines…").on_select(move || export_lines(w)),
        // A second tab of one Log Space, with this Search as its Filter, is not there yet.
        MenuItem::new("Open in new tab").disabled(true),
    ];
    let _ = popup_menu_at(items, at);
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

// ----- the gutter's selection, in the pane's order -----------------------------

/// A click on the gutter of the line at `at` in the list (row `n`): with
/// Shift the lines of the list from the last click, with ⌘ one more.
fn gutter_press(w: Ws, at: usize, n: usize, shift: bool, add: bool) {
    let fp = w.fp;
    let lines = w.marks.lines;
    if shift {
        let from = fp.anchor.get_untracked().unwrap_or(at);
        let rows = fp.shown.with_untracked(|v| v[from.min(at).min(v.len())..=from.max(at).min(v.len().saturating_sub(1))].to_vec());
        lines.set(rows);
    } else if add {
        let mut v = lines.get_untracked();
        match v.binary_search(&n) {
            Ok(i) => {
                v.remove(i);
            }
            Err(i) => v.insert(i, n),
        }
        lines.set(v);
        fp.anchor.set(Some(at));
    } else {
        lines.set(vec![n]);
        fp.anchor.set(Some(at));
    }
    fp.sel.set(lines.get_untracked());
    fp.from_pane.set(true);
    w.selected.set(Some(n));
    w.list.scroll_to_index(n as u32, percentage(0.3), px(0.0), false);
}

/// The mouse, held down since the gutter of line `from` (at `y0`), is at `y`.
fn gutter_drag_to(w: Ws, y: f32, row_h: f32) {
    let fp = w.fp;
    let Some((from, y0)) = fp.drag.get_untracked() else { return };
    let len = fp.shown.with_untracked(|v| v.len());
    if len == 0 {
        return;
    }
    let to = (from as i64 + ((y - y0) / row_h).round() as i64).clamp(0, len as i64 - 1) as usize;
    if to == from && w.marks.lines.with_untracked(|v| v.len() <= 1) {
        return;
    }
    let rows = fp.shown.with_untracked(|v| v[from.min(to)..=from.max(to)].to_vec());
    w.marks.lines.set(rows.clone());
    fp.sel.set(rows);
    fp.anchor.set(Some(from));
}

/// The gutter's +: bookmarks the line (or the lines selected, when it is one of them).
fn bookmark_here(w: Ws, n: usize) {
    let lines = w.marks.lines.get_untracked();
    let rows = if lines.contains(&n) { lines } else { vec![n] };
    w.marks.lines.set(rows.clone());
    w.fp.sel.set(rows);
    w.bookmark_lines(None);
}

// ----- drawing -------------------------------------------------------------------

/// `s` with Syntax Color (`syntax`), what Search finds (`search`, its own
/// colors), Find's hits (`find`, yellow, over Search's) and Markers behind.
/// The painted stretches are `<id>-hit-k` and `<id>-find-k`, for tests.
#[allow(clippy::too_many_arguments)]
fn painted(s: &str, color: u32, syntax: bool, search: Option<&Compiled>, find: Option<&Compiled>, find_here: bool, marks: &[(Range<usize>, u32)], id: &str) -> Text {
    let syn: Vec<(usize, usize, u32)> = if syntax { spans_of(s).into_iter().map(|sp| (sp.start, sp.end, sp.color)).collect() } else { Vec::new() };
    let hits = search.map(|c| c.ranges(s)).unwrap_or_default();
    let finds = find.map(|c| c.ranges(s)).unwrap_or_default();
    let mut cuts: Vec<usize> = vec![0, s.len()];
    cuts.extend(syn.iter().flat_map(|&(a, b, _)| [a, b]));
    cuts.extend(hits.iter().chain(finds.iter()).flat_map(|&(a, b, _)| [a, b]));
    cuts.extend(marks.iter().flat_map(|(r, _)| [r.start.min(s.len()), r.end.min(s.len())]));
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = mono("").text_color(rgb(color));
    let (mut kh, mut kf) = (0usize, 0usize);
    for win in cuts.windows(2) {
        let (a, b) = (win[0], win[1]);
        if a >= b || !s.is_char_boundary(a) || !s.is_char_boundary(b) {
            continue;
        }
        let inside = |v: &[(usize, usize, usize)]| v.iter().find(|&&(x, y, _)| x <= a && b <= y).map(|t| t.2);
        let fg = syn.iter().find(|&&(x, y, _)| x <= a && b <= y).map(|t| t.2);
        let mark = marks.iter().find(|(r, _)| r.start <= a && b <= r.end).map(|t| t.1);
        let (hit, found) = (inside(&hits), inside(&finds));
        let piece = SharedString::from(s[a..b].to_string());
        if fg.is_none() && hit.is_none() && found.is_none() && mark.is_none() {
            out = out.child(piece);
            continue;
        }
        let mut t = text(piece);
        if let Some(c) = fg {
            t = t.text_color(rgb(c));
        }
        if found.is_some() {
            t = t.bg(rgb(if find_here { FIND_CURRENT_BG } else { FIND_BG })).rounded(px(2.0)).test_id(&format!("{id}-find-{kf}"));
            kf += 1;
        } else if let Some(h) = hit {
            let c = search.and_then(|c| c.colors.get(h).or(c.colors.first()).copied()).unwrap_or(FIND_BG);
            t = t.bg(rgb(hit_bg(c, false))).rounded(px(2.0)).test_id(&format!("{id}-hit-{kh}"));
            kh += 1;
        } else if let Some(m) = mark {
            t = t.bg(rgb(m));
        }
        out = out.child(t);
    }
    out
}

/// The gutter of the line at `at` in the list (row `n`): the view's, in the pane's order.
fn gutter(w: Ws, at: usize, n: usize, marker: Option<u32>, current: bool, kept: bool, row_h: f32) -> View {
    let fp = w.fp;
    let lines = w.marks.lines;
    let picked = move || lines.with(|v| v.binary_search(&n).is_ok());
    let tri = match marker {
        Some(c) => text("▲").text_size(px(7.0)).text_color(rgb(c)),
        None => text("").text_size(px(7.0)),
    };
    let ln = w.file.with_untracked(|f| f.as_ref().and_then(|f| f.space.place(n)).map_or(n + 1, |(_, l)| l + 1));
    view()
        .w(px(COL_GUTTER))
        .h_full()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .pl(px(6.0))
        .pr(px(8.0))
        .relative()
        .bg(move || rgb(if picked() { pal::ACCENT_SOFT } else if current { pal::SELECTED } else { pal::BG }))
        .border_r(px(1.0))
        .border_color(rgb(0xEEF0F3))
        .cursor_pointer()
        .label("Click, drag or Shift-click to select lines")
        .test_id(&format!("fp-gutter-{}", n + 1))
        .on_press(move |e: &PressEvent| gutter_press(w, at, n, e.modifiers.shift, e.modifiers.cmd || e.modifiers.ctrl))
        .on_touch(move |e: &TouchEvent| {
            let Some(p) = e.points.iter().find(|p| p.changed).or(e.points.first()) else { return };
            let plain = !(e.modifiers.shift || e.modifiers.cmd || e.modifiers.ctrl);
            match e.phase {
                TouchPhase::Start if plain => fp.drag.set(Some((at, p.page.y.0))),
                TouchPhase::Move => gutter_drag_to(w, p.page.y.0, row_h),
                TouchPhase::End | TouchPhase::Cancel => fp.drag.set(None),
                _ => {}
            }
        })
        .on_mouse_enter(move |_: &MouseEvent| fp.hover.set(Some(n)))
        .on_mouse_leave(move |_: &MouseEvent| {
            if fp.hover.get() == Some(n) {
                fp.hover.set(None);
            }
        })
        .child(when(move || kept, || view().absolute().left(px(0.0)).top(px(0.0)).bottom(px(0.0)).w(px(3.0)).bg(rgb(0x6F95E6))))
        .child(view().w(px(8.0)).items_center().child(tri))
        .child(when(move || fp.hover.get() == Some(n) && (!kept || w.target().is_some()), move || {
            view()
                .absolute()
                .left(px(3.0))
                .top(px(3.0))
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(4.0))
                .items_center()
                .justify_center()
                .bg(rgb(pal::ACCENT))
                .cursor_pointer()
                .label("Bookmark this line  B")
                .test_id(&format!("fp-add-{}", n + 1))
                .on_press(move || bookmark_here(w, n))
                .child(icon(ic::PLUS, 11.0).text_color(rgb(pal::BG)))
        }))
        .child(mono(format!("{ln}")).flex_1().text_right().text_size(px(11.0)).text_color(move || rgb(if current || picked() { pal::ACCENT } else { pal::GHOST })))
}

/// A line of the tab: the view's columns; a stack trace line has "_" in all but MESSAGE.
#[allow(clippy::too_many_arguments)]
fn row(w: Ws, at: usize, n: usize, r: &ParsedRow, cont: bool, raw: &str, cols: Cols, merged: bool, search: Option<&Compiled>, find: Option<&Compiled>, find_here: bool, row_h: f32, syntax: bool) -> View {
    let current = w.selected.get() == Some(n);
    let kept = w.marks.kept.with(|_| w.in_bookmark(n));
    let id = format!("fp-{}", n + 1);
    let under = |s: &str, color: u32, part: &str| {
        if cont { mono("_").text_color(rgb(pal::GHOST)) } else { painted(s, color, false, search, find, find_here, &[], &format!("{id}-{part}")).truncate() }
    };
    let mut v = view()
        .h(px(row_h))
        .flex_row()
        .items_center()
        .bg(rgb(if current { pal::SELECTED } else { pal::BG }))
        .hover(|s| s.bg(rgb(pal::ROW_HOVER)))
        .child(gutter(w, at, n, if cont { None } else { r.marker }, current, kept, row_h))
        .child(cell(COL_TIME).border_r(px(1.0)).border_color(rgb(pal::LINE)).child(under(&r.time, pal::MUTED, "time")));
    if merged && cols.source {
        v = v.child(cell(COL_SOURCE).child(under(&r.source, 0x7A3EB1, "source")));
    }
    if cols.level {
        v = v.child(cell(COL_LEVEL).child(under(&r.level, r.level_color, "level")));
    }
    if cols.module {
        v = v.child(cell(COL_MODULE).child(under(&r.tag, 0x1D4FB0, "module")));
    }
    if cols.message {
        // A stack trace line shows its whole text.
        let msg = if cont { raw } else { r.message.as_str() };
        // Markers and Text Highlights, in bytes of the message.
        let marks: Vec<_> = if w.has_paint() {
            let off = raw.rfind(msg).unwrap_or(0);
            w.paint_of(n, raw)
                .into_iter()
                .filter(|(rg, _)| rg.end > off && rg.start < off + msg.len())
                .map(|(rg, c)| (rg.start.max(off) - off..rg.end.min(off + msg.len()) - off, c))
                .collect()
        } else {
            Vec::new()
        };
        v = v.child(
            view()
                .flex_1()
                .px(px(8.0))
                .overflow_hidden()
                .test_id(&format!("fp-msg-{}", n + 1))
                .child(painted(msg, DEFAULT_COLOR, syntax, search, find, find_here, &marks, &id).text_size(px(12.0))),
        );
    }
    v
}

/// The open Focus Tab: the Find bar, the column headers and its lines.
fn focus_tab(w: Ws) -> View {
    let Ws { fp, file, cols, search, fh, .. } = w;
    let row_h = w.set.prefs.with_untracked(|p| p.row_h());
    let syntax = w.set.prefs.with_untracked(|p| p.switch("syntaxColor"));
    let arrow = move |label: &'static str, tip: &'static str, id: &'static str, forward: bool| {
        view()
            .w(px(22.0))
            .h(px(22.0))
            .rounded(px(5.0))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal::HOVER)))
            .label(tip)
            .test_id(id)
            .on_press(move || find_step(w, forward))
            .child(ui(label).text_size(px(12.0)).text_color(rgb(pal::MUTED)))
    };
    let find_bar = view()
        .h(px(36.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .px(px(10.0))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT))
        .child(
            view()
                .w(px(360.0))
                .h(px(26.0))
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .pl(px(8.0))
                .pr(px(2.0))
                .rounded(px(5.0))
                .border(px(1.0))
                .border_color(move || rgb(if fp.find_bad.get() { pal::ERROR } else { pal::LINE }))
                .child(icon(ic::SEARCH, 12.0).text_color(rgb(pal::FAINT)))
                .child(
                    input()
                        .flex_1()
                        .min_w(px(0.0))
                        .font_family(MONO)
                        .text_size(px(12.0))
                        .placeholder(move || if fp.find_regex.get() { "Find (regex) in these lines".to_string() } else { "Find in these lines — && || \" \"".to_string() })
                        .label("Find in Focus Tab")
                        .value(fp.find)
                        .on_change(move |s: &str| {
                            fp.find.set(s.to_string());
                            fp.find_at.set(None);
                        })
                        .submit_behavior(nsh_core::SubmitBehavior::Submit)
                        .on_submit(move |_: &str| find_step(w, true))
                        // ↑↓ in the field go from one hit to the next (keys of the field, not of
                        // the window: the window's ↑↓ belong to Search's field).
                        .on_key_press(move |k: &str| match k {
                            "ArrowDown" => find_step(w, true),
                            "ArrowUp" => find_step(w, false),
                            _ => {}
                        })
                        .element_ref(&fp.find_field)
                        .test_id("fp-find"),
                )
                .child(arrow("↑", "Previous find  ↑", "fp-find-prev", false))
                .child(arrow("↓", "Next find  ↓", "fp-find-next", true))
                .child(
                    view()
                        .w(px(24.0))
                        .h(px(22.0))
                        .rounded(px(4.0))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(move || if fp.find_regex.get() { rgb(pal::ACCENT_SOFT) } else { rgba(0) })
                        .label("Regex: the whole find is one regex")
                        .test_id("fp-find-regex")
                        .on_press(move || fp.find_regex.set(!fp.find_regex.get()))
                        .child(mono(".*").text_size(px(11.5)).text_color(move || rgb(if fp.find_regex.get() { pal::ACCENT } else { pal::MUTED }))),
                ),
        )
        .child(icon_btn(ic::HIGHLIGHTS, "Search Highlight: paint what the Search above finds in this pane", "fp-pen", move || fp.pen.get(), move || fp.pen.set(!fp.pen.get())))
        .child(icon_btn(ic::FILTER, "Show only lines with a find (Find Filter)", "fp-find-filter", move || fp.find_filter.get(), move || fp.find_filter.set(!fp.find_filter.get())));

    let list = virtual_list(move || fp.shown.with(|v| v.len()), move |at| {
        view().h(px(row_h)).child(dynamic(move || {
            let i = at.index();
            let Some(n) = fp.shown.with(|v| v.get(i).copied()) else { return view().h(px(row_h)) };
            let Some(sp) = file.get() else { return view().h(px(row_h)) };
            let cont = fp.listed.with(|l| l.cont.binary_search(&n).is_ok());
            let r = sp.space.parsed(n, 1).pop().unwrap_or_default();
            let raw = sp.space.raw(n).map(|(t, _)| t).unwrap_or_default();
            let hl = if fp.pen.get() { search.found.with(|f| f.compiled.clone()) } else { None };
            let find = fp.hits.with(|h| h.compiled.clone());
            let find_here = fp.find_at.get() == Some(n);
            let paint = fh.paints.with(|p| p.as_ref().and_then(|p| p.color(sp.key(), n)));
            let v = row(w, i, n, &r, cont, &raw, cols.get(), sp.space.is_merged(), hl.as_deref(), find.as_deref(), find_here, row_h, syntax)
                .on_press(move || {
                    fp.from_pane.set(true);
                    w.show_line(n);
                })
                .on_context_menu(move |e: &ContextMenuEvent| {
                    if !w.marks.lines.with_untracked(|v| v.contains(&n)) {
                        fp.sel.set(vec![n]);
                    }
                    w.lines_menu(n, e.page_position)
                })
                .test_id(&format!("fp-row-{}", n + 1));
            match paint {
                Some(c) if w.selected.get() != Some(n) => v.bg(rgb(c)),
                _ => v,
            }
        }))
    })
    .estimated_item_size(px(row_h))
    .size_full()
    .element_ref(&fp.list)
    .test_id("fp-list");

    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .child(crate::bookmarks::target_strip(w, "fp-target-strip"))
        .child(find_bar)
        .child(dynamic(move || crate::grid::column_header(cols.get(), w.merged()).test_id("fp-columns")))
        .child(view().flex_1().min_h(px(0.0)).child(list))
        .child(when(move || fp.listed.with(|l| l.notice.is_some()), move || {
            view().absolute().top(px(70.0)).left(px(0.0)).right(px(0.0)).items_center().child(
                text(move || SharedString::from(fp.listed.with(|l| l.notice.clone().unwrap_or_default())))
                    .font_family(SANS)
                    .text_size(px(12.5))
                    .text_color(rgb(pal::FAINT))
                    .test_id("fp-notice"),
            )
        }))
}

pub fn focus_pane(w: Ws) -> View {
    let Ws { focus_open, marks, fp, .. } = w;
    let tab = marks.tab;
    let shows = move |t: FpTab| focus_open.get() && tab.get() == t;
    let more = move |id: &'static str, label: &'static str, press: fn(Ws, Point<Points>)| {
        view()
            .w(px(24.0))
            .h(px(24.0))
            .rounded(px(5.0))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal::HOVER)))
            .label(label)
            .test_id(id)
            .on_press(move |e: &PressEvent| press(w, e.page_position))
            .child(ui("⋯").text_size(px(14.0)).text_color(rgb(pal::MUTED)))
    };
    view()
        .flex_none()
        .h(move || px(if focus_open.get() { 300.0 } else { 33.0 }))
        .bg(rgb(pal::BG))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE))
        .test_id("focus")
        .child(
            view()
                .h(px(32.0))
                .flex_none()
                .flex_row()
                .items_stretch()
                .bg(rgb(pal::CHROME))
                .border_b(px(1.0))
                .border_color(rgb(pal::LINE))
                // The Focus Tabs: a press opens one, or collapses the pane when it shows already.
                .child(dynamic(move || {
                    let tabs = fp.tabs.get();
                    let active = fp.active.get();
                    let mut strip = view().flex_row().items_stretch();
                    for (i, t) in tabs.iter().enumerate() {
                        let open = move || shows(FpTab::Focus) && fp.active.get() == i;
                        let label = if i == active {
                            let number = t.number;
                            mono(move || SharedString::from(FTab { number, query: w.query.get(), ..FTab::new(number, true) }.label()))
                        } else {
                            mono(t.label())
                        };
                        strip = strip.child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(7.0))
                                .px(px(12.0))
                                .max_w(px(200.0))
                                .cursor_pointer()
                                .bg(move || rgb(if open() { pal::BG } else { pal::CHROME }))
                                .border_r(px(1.0))
                                .border_color(rgb(pal::LINE))
                                .label("Focus Tab: the lines passing Filter and its Search")
                                .test_id(&format!("focus-tab-{}", t.number))
                                .on_press(move || {
                                    if open() {
                                        focus_open.set(false);
                                    } else {
                                        open_tab(w, i);
                                    }
                                })
                                .on_context_menu(move |e: &ContextMenuEvent| tab_menu(w, i, e.page_position))
                                .child(icon(ic::SEARCH, 13.0).text_color(rgb(pal::MUTED)))
                                .child(label.truncate().text_size(px(12.5)).text_color(rgb(pal::FG2))),
                        );
                    }
                    strip
                }))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .px(px(12.0))
                        .cursor_pointer()
                        .bg(move || rgb(if shows(FpTab::Bookmarks) { pal::BG } else { pal::CHROME }))
                        .border_r(px(1.0))
                        .border_color(rgb(pal::LINE))
                        .label("Bookmarks: lines kept by hand, with a note")
                        .test_id("fp-bookmarks")
                        .on_press(move || {
                            if shows(FpTab::Bookmarks) {
                                focus_open.set(false);
                            } else {
                                tab.set(FpTab::Bookmarks);
                                focus_open.set(true);
                            }
                        })
                        .child(view().w(px(3.0)).h(px(12.0)).rounded(px(1.0)).bg(rgb(0x6F95E6)))
                        .child(ui("Bookmarks").text_size(px(12.5)).text_color(rgb(pal::FG2))),
                )
                .child(view().justify_center().ml(px(4.0)).child(icon_btn(ic::PLUS, "New Focus Tab ⌘⇧F", "new-focus-tab", || false, move || new_tab(w))))
                .child(spacer())
                // The lines of the open Focus Tab: Copy, and ⋯ with Export lines… and Open in new tab.
                .child(when(move || shows(FpTab::Focus), move || {
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .mr(px(4.0))
                        .child(icon_btn(ic::COPY, "Copy the lines of this Focus Tab", "fp-copy", || false, move || copy_lines(w)))
                        .child(more("fp-more", "More actions on these lines", more_menu))
                        .child(vsep())
                }))
                // The lines of Bookmarks: Copy, and ⋯ with Copy as Markdown and Export…; only on this tab.
                .child(when(move || shows(FpTab::Bookmarks) && !w.bookmarks().is_empty(), move || {
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .mr(px(4.0))
                        .child(icon_btn(ic::COPY, "Copy the bookmarked lines  ⇧⌘C", "bm-copy", || false, move || w.copy_bookmarked()))
                        .child(more("bm-more", "More actions on these lines", |w, at| w.bookmarks_menu(at)))
                        .child(vsep())
                }))
                .child(
                    view().justify_center().mr(px(6.0)).child(
                        view()
                            .w(px(24.0))
                            .h(px(24.0))
                            .rounded(px(5.0))
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(pal::HOVER)))
                            .test_id("toggle-focus")
                            .on_press(move || focus_open.set(!focus_open.get()))
                            .child(dynamic(move || icon(if focus_open.get() { ic::CHEV_DOWN } else { ic::CHEV_UP }, 10.0).text_color(rgb(pal::MUTED)))),
                    ),
                ),
        )
        .child(when(move || shows(FpTab::Bookmarks), move || crate::bookmarks::bookmarks_tab(w)))
        .child(when(move || shows(FpTab::Focus), move || focus_tab(w)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_is_labelled_by_its_number_and_search() {
        let mut t = FTab::new(3, true);
        assert_eq!(t.label(), "3");
        t.query = "payment && timeout".into();
        assert_eq!(t.label(), "3 payment && tim…");
    }
}
