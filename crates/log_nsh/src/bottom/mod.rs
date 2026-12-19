//! The Bottom View (design 01b, ADR-0034): the pane under the Main View (the
//! log) that was the Focus Pane. Its groups are Focus Tabs | Bookmarks |
//! Terminal | Inspector | OpenTelemetry. A tab shows its name only. The
//! Terminal group is there only on a Live Log Space that follows a Device
//! (`terminal::has_terminal`), the OpenTelemetry group only on a Log Space
//! with telemetry (`otel::has_telemetry`): elsewhere it is not drawn and its
//! own window says why, its place kept for when such a Log Space shows again.
//!
//! The Bottom View is a row of one to four equal columns (spec
//! `bottom-view-layout`). Each column is a tab row of its own holding one or
//! more groups, and shows its open group under it; with two columns or more
//! each is an island. By default one column holds every group. A group sits
//! in one column, or in a window of its own that leaves a chip in the first
//! column's tab row to bring it back. Nothing floats. A group moves whole.
//! The open group of each column has one set of buttons after its last tab:
//! + (Focus Tabs and Bookmarks), the place icon, Copy, and ⋯ for Bookmarks.
//! The place icon (a maximize sign, which resizes nothing) and a right click
//! on a tab offer Split Left, Split Right, Move to ▸ another column, and Open
//! in new window. Any tab of a group drags the whole group (a long press holds
//! it up at once: its name at the pointer, the edge bands faint). A drag
//! changes nothing until the drop, but
//! shows where a drop would put the group: on its own column's tab row the
//! boxes slide to the new order; on another column's tab row an overlay says
//! "Join tabs" with an insertion line; in the edge band of a column's body it
//! says "Split left" or "Split right" over the half it would take; the middle
//! of a body is a dead zone. The drop does what was shown; Esc leaves the
//! layout unchanged.
//!
//! The Bottom View starts hidden on every opening of a Log Space; whether it
//! shows lives with the Log Space for the session (`saved::ViewState`), not
//! in a file. It shows by itself once per opening, on the first Search or
//! the first Filter condition added by hand; never again once it did or once
//! ⌘J or the log status bar's button showed or hid it. Hidden, it keeps its
//! columns. ⌘⇧F, ⇧⌘B, ⌃` and ⌘I open it on their group. The columns, open
//! groups and sizes are kept in `bottom_view.tsv` in the config folder;
//! "Reset Panel Layout" puts the first ones back. The Bookmarks lists (and
//! the names given to them: a double click on a list's tab, or "Rename…",
//! edits its name in place) are kept in `bottom_tabs.tsv` next to it; the
//! Focus Tabs are not kept over a restart (`focus_pane`).
//!
//! Split in three: `layout` (the columns, their groups and sizes, and
//! `bottom_view.tsv`), `dnd` (dropping a group, its preview, and the
//! splitters) and `view` (what is drawn). The Bookmarks lists themselves
//! (open, new, close, rename, `bottom_tabs.tsv`) are the Bookmarks
//! feature's (`bookmarks`).

mod dnd;
mod layout;
mod view;

pub use dnd::{dock_splitter, dock_w, grab_cursor, share_widths};
pub use layout::{FpTab, Layout, Slot};
pub use view::{bottom_view, windows};

use crate::palette_ui::Command;
use crate::state::*;
use dnd::{DropPlan, Grab, Rect};
use layout::{KINDS, MAX_COLS, N_GROUPS, idx, layout_file, load, name_of};
use nsh_core::element::desktop::MenuItem;
use nsh_core::prelude::*;

/// The Bottom View's signals (one field of `Ws`). Whether it shows is
/// `focus_open`; these are the rest.
#[derive(Clone, Copy)]
pub struct Bottom {
    pub layout: Signal<Layout>,
    /// The columns and order of the layout, without its sizes and open
    /// groups: what is built from them is not built again while a splitter
    /// is dragged or another tab opens.
    arrangement: Memo<([Slot; N_GROUPS], [FpTab; N_GROUPS])>,
    /// Each column's open group.
    opens: Memo<[FpTab; MAX_COLS]>,
    /// The Bookmarks lists (their numbers, the first is 1) and the open one.
    pub lists: Signal<Vec<u32>>,
    pub list: Signal<u32>,
    /// The names given to lists (a list not here has its default name).
    pub names: Signal<Vec<(u32, String)>>,
    /// The list whose tab name is being edited in place, and the text typed.
    pub renaming: Signal<Option<u32>>,
    pub rename_text: Signal<String>,
    /// The Bottom View in the window, measured when layout settles (None while hidden).
    shown_at: Signal<Option<Rect>>,
    view_ref: ElementRef,
    /// Each column, and its tab row, measured with the Bottom View (by column).
    col_at: Signal<[Option<Rect>; MAX_COLS]>,
    col_refs: [ElementRef; MAX_COLS],
    bar_at: Signal<[Option<Rect>; MAX_COLS]>,
    bar_refs: [ElementRef; MAX_COLS],
    /// The `group_box` frames in the tab rows (by `idx`), measured with the Bottom View.
    pub(super) group_at: Signal<[Option<Rect>; N_GROUPS]>,
    pub(super) group_refs: [ElementRef; N_GROUPS],
    /// What a drop where the drag is now would do (shown, not done), the
    /// tab row's boxes slid to show a reorder (by `idx`), and the group dragged.
    pub(super) plan: Signal<Option<DropPlan>>,
    pub(super) rail_dx: Signal<[f32; N_GROUPS]>,
    pub(super) dragged: Signal<Option<FpTab>>,
    /// The group held up by a long press on one of its tabs, and where (in
    /// window points), until the pointer moves (Native Shell's drag then
    /// shows its own preview there) or is let go.
    pub(super) lifted: Signal<Option<(FpTab, f32, f32)>>,
    /// Measurement generation counter and settled generation to guard against stale rects.
    pub(super) meas_gen: Signal<u32>,
    pub(super) meas_ready: Signal<u32>,
    /// The group last pressed in or opened: its column is the one the user works in (see `active`).
    focused: Signal<FpTab>,
    grab: Signal<Option<(Grab, f32, f32)>>,
    /// How small and how big the held splitter may make what it moves.
    room: Signal<(f32, f32)>,
    /// The Log Space shown showed the Bottom View by itself already, or the
    /// user showed or hid it with ⌘J or the status bar: it does not show by
    /// itself again (kept with the Log Space for the session).
    pub auto_done: Signal<bool>,
    /// Whether Search was set and how many Filter conditions there were, when last looked at.
    seen: Signal<(bool, usize)>,
    /// A Log Space's view is being put back: its Search and Filter are not the user's doing.
    restoring: Signal<bool>,
    /// The Log Space shown has telemetry (`otel::has_telemetry`): the
    /// OpenTelemetry group is there. Set when another Log Space shows or
    /// its lineage changes, not at every Live batch.
    pub otel_here: Signal<bool>,
    /// The widths of the Traces tab's parts, as dragged (`otel_tab.tsv`, for the whole app).
    pub otel_widths: Signal<crate::otel_tab::Widths>,
}

impl Bottom {
    pub fn new() -> Self {
        let layout = signal(load());
        let arrangement = computed(move || layout.with(|l| (l.slot, l.order)));
        let opens = computed(move || layout.with(|l| l.open));
        fn refs<const N: usize>() -> [ElementRef; N] {
            std::array::from_fn(|_| element_ref())
        }
        Bottom {
            layout,
            arrangement,
            opens,
            lists: signal(vec![1]),
            list: signal(1),
            names: signal(Vec::new()),
            renaming: signal(None),
            rename_text: signal(String::new()),
            shown_at: signal(None),
            view_ref: element_ref(),
            col_at: signal([None; MAX_COLS]),
            col_refs: refs(),
            bar_at: signal([None; MAX_COLS]),
            bar_refs: refs(),
            group_at: signal([None; N_GROUPS]),
            group_refs: refs(),
            plan: signal(None),
            rail_dx: signal([0.0; N_GROUPS]),
            dragged: signal(None),
            lifted: signal(None),
            meas_gen: signal(0),
            meas_ready: signal(0),
            focused: signal(FpTab::Focus),
            grab: signal(None),
            room: signal((0.0, f32::MAX)),
            auto_done: signal(false),
            seen: signal((false, 0)),
            restoring: signal(false),
            otel_here: signal(false),
            otel_widths: signal(crate::otel_tab::load_widths()),
        }
    }
}

// ----- what shows where --------------------------------------------------------------

/// The Terminal group is there only on a Live Log Space that follows a
/// Device, the OpenTelemetry group only on one with telemetry; the others
/// always. They read signals set apart, not the shown space: a Live batch
/// does not run again what reads it (`cols`, `active`, the open tab's body).
pub fn present(w: Ws, k: FpTab) -> bool {
    match k {
        FpTab::Terminal => crate::terminal::has_terminal(w),
        FpTab::Otel => w.bottom.otel_here.get(),
        _ => true,
    }
}

/// What the status bar says when group `k` is asked for where it is not there.
fn absent_text(k: FpTab) -> &'static str {
    if k == FpTab::Otel { crate::otel_tab::NO_TELEMETRY } else { crate::terminal::NO_DEVICE }
}

/// Keeps `otel_here` right: looked at again only when another Log Space
/// shows, its lineage changes, or its first line comes (a Live one starts empty).
fn watch_telemetry(w: Ws) {
    let seen = std::cell::Cell::new(None::<Option<(u64, u64, bool)>>);
    effect(move || {
        let key = w.file.with(|f| f.as_ref().map(|f| (f.id, f.space.lineage(), f.space.len() > 0)));
        if seen.replace(Some(key)) == Some(key) {
            return;
        }
        untracked(|| {
            let here = w.file.with(|f| f.as_ref().is_some_and(|f| crate::otel::has_telemetry(&f.space)));
            if w.bottom.otel_here.get() != here {
                w.bottom.otel_here.set(here);
            }
        });
    });
}

/// Which groups are there, by `idx`.
fn presence(w: Ws) -> [bool; N_GROUPS] {
    KINDS.map(|k| present(w, k))
}

/// Where group `k` sits (tracked: the arrangement only).
pub fn slot(w: Ws, k: FpTab) -> Slot {
    w.bottom.arrangement.with(|a| a.0[idx(k)])
}

/// The open group of column `c` (tracked).
pub fn open_in(w: Ws, c: usize) -> FpTab {
    w.bottom.opens.with(|o| o[c.min(MAX_COLS - 1)])
}

/// Group `k` is the open one of its column.
pub fn is_open(w: Ws, k: FpTab) -> bool {
    slot(w, k).col().is_some_and(|c| open_in(w, c) == k)
}

/// The open group of the column the user works in (the MCP state reads it).
pub fn open_group(w: Ws) -> Option<FpTab> {
    active(w)
}

/// Whether group `k` is in sight now, wherever it sits.
pub fn in_sight(w: Ws, k: FpTab) -> bool {
    present(w, k)
        && match slot(w, k) {
            Slot::Col(_) => w.focus_open.get() && is_open(w, k),
            Slot::Window => true,
        }
}

/// The columns drawn, left to right: each one's index in the layout and
/// its groups there (a column of absent groups only is not drawn).
fn cols(w: Ws) -> Vec<(usize, Vec<FpTab>)> {
    let _ = w.bottom.arrangement.get();
    let l = w.bottom.layout.get_untracked();
    (0..l.n_cols())
        .map(|c| (c, l.column(c).into_iter().filter(|&k| present(w, k)).collect::<Vec<_>>()))
        .filter(|(_, g)| !g.is_empty())
        .collect()
}

/// The open group of the column the user works in, the one whose open tab
/// is lit (tracked): the column of the group last pressed in or opened,
/// else the first column drawn. None while nothing shows.
pub fn active(w: Ws) -> Option<FpTab> {
    let f = w.bottom.focused.get();
    let drawn = cols(w);
    let c = slot(w, f).col().filter(|&c| present(w, f) && drawn.iter().any(|d| d.0 == c)).or_else(|| drawn.first().map(|d| d.0))?;
    let o = open_in(w, c);
    present(w, o).then_some(o)
}

/// Group `k`'s column is the one the user works in now.
pub fn focus_part(w: Ws, k: FpTab) {
    if w.bottom.focused.get_untracked() != k {
        w.bottom.focused.set(k);
    }
}

/// Each column's open group made right: one of its own that is there.
fn fix_open(w: Ws) {
    let _ = w.bottom.arrangement.get();
    let l = w.bottom.layout.get_untracked();
    let opens = w.bottom.opens.get();
    let mut fixed = opens;
    for c in 0..l.n_cols() {
        let col = l.column(c);
        if !(col.contains(&opens[c]) && present(w, opens[c])) {
            if let Some(&k) = col.iter().find(|&&k| present(w, k)) {
                fixed[c] = k;
            }
        }
    }
    if fixed != opens {
        untracked(|| w.bottom.layout.update(|l| l.open = fixed));
    }
}

/// Group `k` becomes the open one of its column (a press on its tab).
fn show(w: Ws, k: FpTab) {
    if !is_open(w, k) && slot(w, k).col().is_some() {
        w.bottom.layout.update(|l| *l = l.opened(k));
    }
}

/// Shows the Bottom View on group `k` (⌘⇧F, ⇧⌘B, ⌃`, ⌘I, a tab's press).
pub fn open_on(w: Ws, k: FpTab) {
    if !present(w, k) {
        match k {
            // Why, and "Choose a Reader Plugin…" (spec `otel-viewer`).
            FpTab::Otel => crate::otel_tab::say_no_telemetry(w),
            FpTab::Terminal => w.say(absent_text(k).to_string()),
            _ => {}
        }
        return;
    }
    w.focus_open.set(true);
    if slot(w, k).col().is_some() {
        show(w, k);
        focus_part(w, k);
    }
    if k == FpTab::Terminal {
        crate::terminal::show(w);
        crate::terminal::focus(w);
    }
}

/// ⌘J and the status bar's button: hides or shows the Bottom View, at any
/// time; hidden, it keeps its columns. It does not show by itself after
/// that in this opening of the Log Space.
pub fn toggle(w: Ws) {
    w.bottom.auto_done.set(true);
    w.focus_open.set(!w.focus_open.get_untracked());
}

/// What Search and the Filter are now: whether Search is set, and how many Filter conditions there are.
fn search_and_filter(w: Ws) -> (bool, usize) {
    (w.query.with(|q| !q.trim().is_empty()), w.fh.filter.with(|f| f.active_count()))
}

/// Puts back a Log Space's view (`put`, which sets its Search and Filter),
/// then whether its Bottom View shows and showed by itself: what `put` sets
/// does not count as the user's first Search or Filter.
pub fn restore(w: Ws, shown: bool, auto_done: bool, put: impl FnOnce()) {
    w.bottom.restoring.set(true);
    put();
    w.focus_open.set(shown);
    w.bottom.auto_done.set(auto_done);
    w.bottom.seen.set(untracked(|| search_and_filter(w)));
    w.bottom.restoring.set(false);
}

/// The first Search (empty to set) or Filter condition added in this
/// opening of the Log Space shows the Bottom View on the Focus Tab, once.
fn auto_show(w: Ws) {
    effect(move || {
        let now = search_and_filter(w);
        untracked(|| {
            let before = w.bottom.seen.get();
            w.bottom.seen.set(now);
            if w.bottom.restoring.get() || w.bottom.auto_done.get() || w.file.with(|f| f.is_none()) {
                return;
            }
            if (now.0 && !before.0) || now.1 > before.1 {
                w.bottom.auto_done.set(true);
                if !w.focus_open.get() {
                    open_on(w, FpTab::Focus);
                }
            }
        });
    });
}

/// Where a "Move" sends a group.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MoveTo {
    /// A new column just left of its own (right when true).
    Split(bool),
    /// Column `c`, at its end.
    Join(usize),
    /// The end of the first column.
    First,
    Window,
}

/// Moves group `k` and shows it there; a new column gives every column an equal share.
pub fn move_to(w: Ws, k: FpTab, to: MoveTo) {
    let before = w.bottom.layout.get_untracked();
    let from = before.col(k);
    let after = match to {
        MoveTo::Split(right) => match from {
            Some(c) => before.split(k, c, right),
            None => before.back(k).normalized(),
        },
        MoveTo::Join(c) => before.join(k, c, None),
        MoveTo::First => before.back(k),
        MoveTo::Window => before.to_window(k),
    };
    if after == before {
        return;
    }
    w.bottom.layout.set(after.opened(k));
    if to != MoveTo::Window {
        w.focus_open.set(true);
        focus_part(w, k);
        if after.n_cols() != before.n_cols() {
            share_widths(w);
        }
    }
    if k == FpTab::Terminal {
        crate::terminal::show(w);
    }
}

/// Every group back in one column, at the first sizes; the Bottom View keeps showing or not.
pub fn reset(w: Ws) {
    w.bottom.layout.set(Layout::default());
    w.say("Panel layout reset".to_string());
}

/// Keeps the layout whenever it changes; keeps each column's open group
/// right; shows the Bottom View on the first Search or Filter; adds the
/// commands. Whether it shows is the Log Space's (hidden at first).
pub fn install(w: Ws) {
    effect(move || {
        let l = w.bottom.layout.get();
        // Kept once a splitter is let go, not at every move of it.
        if w.bottom.grab.with(|g| g.is_some()) {
            return;
        }
        crate::config_file::write_to(&layout_file(), &l.to_text());
    });
    crate::bookmarks::keep_lists(w);
    effect(move || fix_open(w));
    effect(move || {
        let _ = w.focus_open.get();
        let _ = w.bottom.layout.get();
        // The columns drawn change too when a group comes or goes (the
        // Terminal on another Log Space): measured again, a press is
        // never weighed against a column that is not there any more.
        let _ = cols(w);
        let _ = w.fp.tabs.get();
        let _ = w.bottom.lists.get();
        // The part the user works in shows its buttons after its box (the
        // others do not): the box is wider or narrower with no change of
        // layout, and a drop is weighed against the boxes as they are.
        let _ = active(w);
        set_timeout(std::time::Duration::from_millis(16), move || {
            dnd::measure_view(w);
        });
    });
    auto_show(w);
    watch_telemetry(w);
    // The Bottom View is the window's: its Commands run where it shows.
    for (id, title, k, to) in COMMANDS {
        w.palette.add(Command { log_only: true, ..Command::window(id, "Bottom View", title, move |w| move_command(w, k, to)) });
    }
    // ⌘I and ⌃` hide what they show (the same ids as the commands they replace).
    w.palette.add(Command { keymap: Some(log_core::keymap::Command::ToggleInspector), log_only: true, on: Some(|w| in_sight(w, FpTab::Inspector)), ..Command::window("inspector.toggle", "Inspector", "Show / Hide", |w| toggle_part(w, FpTab::Inspector)) });
    w.palette.add(Command { key: "ctrl+`".into(), log_only: true, on: Some(|w| in_sight(w, FpTab::Terminal)), ..Command::window("terminal.toggle", "Terminal", "Show / Hide", |w| {
        // On a Terminal Log Space ⌃` is its Log Terminal's: open, focus, or collapse it.
        if crate::live::terminal_ui::is_here(w) {
            crate::live::terminal_ui::toggle(w);
        } else {
            toggle_part(w, FpTab::Terminal);
        }
    }) });
    // No key of its own (task 6.3).
    w.palette.add(Command { log_only: true, on: Some(|w| in_sight(w, FpTab::Otel)), ..Command::window("otel.show_traces", "OpenTelemetry", "Show Traces", |w| open_on(w, FpTab::Otel)) });
    w.palette.add(Command { log_only: true, ..Command::window("bottom_view.reset", "Bottom View", "Reset Panel Layout", reset) });
    w.palette.add(Command { log_only: true, ..Command::window("bottom_view.new_bookmarks", "Bottom View", "New Bookmarks", crate::bookmarks::new_list) });
}

/// (id, title, group, where) of each Move command. The ids are those of the
/// commands they replace (Tab, Left, Right as `_split`, Window), so a
/// Shortcut bound to one still runs.
const COMMANDS: [(&str, &str, FpTab, MoveTo); 8] = [
    ("bottom_view.inspector_tab", "Move Inspector to the First Column", FpTab::Inspector, MoveTo::First),
    ("bottom_view.inspector_left", "Split Inspector Left", FpTab::Inspector, MoveTo::Split(false)),
    ("bottom_view.inspector_split", "Split Inspector Right", FpTab::Inspector, MoveTo::Split(true)),
    ("bottom_view.inspector_window", "Move Inspector to a New Window", FpTab::Inspector, MoveTo::Window),
    ("bottom_view.terminal_tab", "Move Terminal to the First Column", FpTab::Terminal, MoveTo::First),
    ("bottom_view.terminal_left", "Split Terminal Left", FpTab::Terminal, MoveTo::Split(false)),
    ("bottom_view.terminal_split", "Split Terminal Right", FpTab::Terminal, MoveTo::Split(true)),
    ("bottom_view.terminal_window", "Move Terminal to a New Window", FpTab::Terminal, MoveTo::Window),
];

fn move_command(w: Ws, k: FpTab, to: MoveTo) {
    if !present(w, k) {
        w.say(absent_text(k).to_string());
        return;
    }
    move_to(w, k, to);
}

/// The places menu of group `k` (its place icon, a right click on its tab):
/// Split Left and Split Right (dimmed while it is alone in its column),
/// Move to ▸ each other column (named by its groups), Open in new window.
/// `first` runs before a pick (a right click on a tab that is not open
/// makes it the one the pick moves).
pub fn place_items(w: Ws, k: FpTab, first: impl Fn() + Clone + 'static) -> Vec<MenuItem> {
    let drawn = untracked(|| cols(w));
    let own = untracked(|| slot(w, k).col());
    let alone = own.is_some_and(|c| drawn.iter().find(|d| d.0 == c).is_some_and(|d| d.1.len() <= 1));
    let item = |label: String, to: MoveTo, off: bool| {
        let first = first.clone();
        MenuItem::new(label).disabled(off).on_select(move || {
            first();
            move_to(w, k, to);
        })
    };
    let mut items = vec![item("Split Left".into(), MoveTo::Split(false), alone), item("Split Right".into(), MoveTo::Split(true), alone)];
    let others: Vec<MenuItem> = drawn
        .iter()
        .filter(|d| Some(d.0) != own)
        .map(|(c, groups)| item(groups.iter().map(|&g| name_of(g)).collect::<Vec<_>>().join(" · "), MoveTo::Join(*c), false))
        .collect();
    if !others.is_empty() {
        items.push(MenuItem::submenu("Move to", others));
    }
    items.push(item("Open in new window".into(), MoveTo::Window, false));
    items
}

/// Hide Inspector, Close Terminal: the group goes out of sight, into a
/// column (⌘I, ⌃` bring it back). Another group of its column opens; alone,
/// it joins the first other column without opening there; when no other
/// column is drawn, the Bottom View hides.
pub fn hide(w: Ws, k: FpTab) {
    let l = w.bottom.layout.get_untracked();
    if l.col(k).is_none() {
        w.bottom.layout.set(l.back(k));
    }
    let l = w.bottom.layout.get_untracked();
    let Some(c) = l.col(k) else { return };
    if l.open[c] != k {
        return;
    }
    let drawn = untracked(|| cols(w));
    if let Some(&o) = l.column(c).iter().find(|&&o| o != k && present(w, o)) {
        w.bottom.layout.update(|l| *l = l.opened(o));
    } else if let Some(&(other, _)) = drawn.iter().find(|d| d.0 != c) {
        let open = l.open[other];
        w.bottom.layout.update(|l| *l = l.join(k, other, None));
        // Its column went; the one it joined keeps its open group.
        let keep = w.bottom.layout.get_untracked();
        if let Some(j) = keep.col(open) {
            w.bottom.layout.update(|l| l.open[j] = open);
        }
    } else {
        w.focus_open.set(false);
    }
}

/// ⌘I and ⌃`: the group shows, or hides when it is in sight.
fn toggle_part(w: Ws, k: FpTab) {
    if in_sight(w, k) { hide(w, k) } else { open_on(w, k) }
}
