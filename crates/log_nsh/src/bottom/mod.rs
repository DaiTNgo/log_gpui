//! The Bottom View (design 01b, 9/12): the pane under the Main View (the log)
//! that was the Focus Pane. One row of tabs in four groups, always there and
//! split by thin rules: Focus Tabs | Bookmarks | Terminal | Inspector. A tab
//! shows its name only. The group of the open tab sits on white; after its
//! last tab one set of buttons acts on the open tab and fills the rest of the
//! row: + (Focus Tabs and Bookmarks only: New Focus Tab, New Bookmarks),
//! the place icon, Copy, and ⋯ for Bookmarks (a Focus Tab's other actions are
//! in its right-click menu). × sits after the open Bookmarks list's name when
//! there are two or more, and on a hovered Focus Tab while there are two or
//! more (with a funnel while its Find Filter narrows it); the Terminal and
//! the Inspector have none. The Terminal group is there only on a Live Log Space
//! that follows a Device (`terminal::has_terminal`): elsewhere its split
//! half is not drawn and its own window says why, its place kept for when
//! such a Log Space shows again.
//!
//! Any part (the open Focus Tab, the open Bookmarks list, the Terminal, the
//! Inspector) sits in one of three places (spec `bottom-view-layout`): its
//! tab in the row, the Left or Right of the Bottom View (any number of
//! parts there, side by side in the row's order, each as tall as the Bottom
//! View and as wide as its own width), or a window of its own. There is no floating place. A part
//! on a side leaves the tab row and gets a small bar with ⋮⋮, its tabs and
//! the place icon. A part away in its own window leaves a chip in the tab
//! row that brings it back. The place icon (a maximize sign, which resizes
//! nothing) and a right click on a tab offer Left, Right, Open in new window,
//! and Back to tab when the part is not a tab; ✓ on the one it is in. A ⋮⋮
//! can be dragged onto the Bottom View's three places, which light up;
//! dropped anywhere else the part stays where it was.
//!
//! The Bottom View starts hidden on every opening of a Log Space; whether it
//! shows lives with the Log Space for the session (`saved::ViewState`), not
//! in a file. It shows by itself once per opening, on the first Search or
//! the first Filter condition added by hand; never again once it did or once
//! ⌘J or the log status bar's button showed or hid it. Hidden, it keeps its
//! tabs and split. ⌘⇧F, ⇧⌘B, ⌃` and ⌘I open it on their group. The open tab,
//! the places and the sizes are kept in `bottom_view.tsv` in the config
//! folder; "Reset Panel Layout" puts the first ones back. The Bookmarks lists
//! (and the names given to them: a double click on a list's tab, or
//! "Rename…", edits its name in place) are kept in `bottom_tabs.tsv` next to it; the Focus Tabs are not kept over
//! a restart (`focus_pane`): the `tab` lines an older version wrote there are
//! passed over.
//!
//! Split in three: `layout` (the parts, their places and sizes, and
//! `bottom_view.tsv`), `dnd` (dragging a ⋮⋮ and the splitters) and `view`
//! (what is drawn). The Bookmarks lists themselves (open, new, close,
//! rename, `bottom_tabs.tsv`) are the Bookmarks feature's (`bookmarks`).

mod dnd;
mod layout;
mod view;

pub use dnd::{dock_splitter, dock_w, grab_cursor, share_widths};
pub use layout::{FpTab, Layout, Place};
pub use view::{bottom_view, windows};

use crate::palette_ui::Command;
use crate::state::*;
use dnd::{DragState, Grab, Rect};
use layout::{idx, layout_file, load};
use nsh_core::element::desktop::MenuItem;
use nsh_core::prelude::*;

/// The Bottom View's signals (one field of `Ws`). Whether it shows is
/// `focus_open`; these are the rest.
#[derive(Clone, Copy)]
pub struct Bottom {
    pub layout: Signal<Layout>,
    /// The tab shown in the tab group.
    pub tab: Signal<FpTab>,
    /// The places and order of the layout, without its sizes: what is built
    /// from them is not built again while a splitter is dragged.
    arrangement: Memo<([Place; 4], [FpTab; 4])>,
    /// The Bookmarks lists (their numbers, the first is 1) and the open one.
    pub lists: Signal<Vec<u32>>,
    pub list: Signal<u32>,
    /// The names given to lists (a list not here has its default name).
    pub names: Signal<Vec<(u32, String)>>,
    /// The list whose tab name is being edited in place, and the text typed.
    pub renaming: Signal<Option<u32>>,
    pub rename_text: Signal<String>,
    /// Group drag state: `Idle`, `Pending` (waiting for 200ms or 8pt slop), or `Dragging` with initial snapshot.
    drag: Signal<DragState>,
    /// Monotonic token to invalidate stale long-press timers.
    pub(super) drag_token: Signal<u64>,
    /// Set when entering `Dragging` so the releasing `on_press` does not switch tabs.
    pub(super) dragged: Signal<bool>,
    /// The `tab_strip` frames (tab row and side bars, by `idx`), measured with the Bottom View.
    pub(super) strip_at: Signal<[Option<Rect>; 4]>,
    pub(super) strip_refs: [ElementRef; 4],
    /// The Bottom View in the window, measured when a drag starts (None while hidden).
    shown_at: Signal<Option<Rect>>,
    view_ref: ElementRef,
    /// The parts on a side and the tab row's column, measured with the Bottom View (by `idx`).
    part_at: Signal<[Option<Rect>; 4]>,
    part_refs: [ElementRef; 4],
    /// The `group_box` frames in the tab row (by `idx`), measured with the Bottom View.
    pub(super) group_at: Signal<[Option<Rect>; 4]>,
    pub(super) group_refs: [ElementRef; 4],
    /// Measurement generation counter and settled generation to guard live relayout against stale rects.
    pub(super) meas_gen: Signal<u32>,
    pub(super) meas_ready: Signal<u32>,
    center_at: Signal<Option<Rect>>,
    center_ref: ElementRef,
    /// The part last pressed in or opened: the one the user works in (see `active`).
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
}

impl Bottom {
    pub fn new() -> Self {
        let layout = signal(load());
        let arrangement = computed(move || layout.with(|l| (l.places, l.order)));
        Bottom {
            layout,
            tab: signal(FpTab::Focus),
            arrangement,
            lists: signal(vec![1]),
            list: signal(1),
            names: signal(Vec::new()),
            renaming: signal(None),
            rename_text: signal(String::new()),
            drag: signal(DragState::Idle),
            drag_token: signal(0),
            dragged: signal(false),
            strip_at: signal([None; 4]),
            strip_refs: [element_ref(), element_ref(), element_ref(), element_ref()],
            shown_at: signal(None),
            view_ref: element_ref(),
            part_at: signal([None; 4]),
            part_refs: [element_ref(), element_ref(), element_ref(), element_ref()],
            group_at: signal([None; 4]),
            group_refs: [element_ref(), element_ref(), element_ref(), element_ref()],
            meas_gen: signal(0),
            meas_ready: signal(0),
            center_at: signal(None),
            center_ref: element_ref(),
            focused: signal(FpTab::Focus),
            grab: signal(None),
            room: signal((0.0, f32::MAX)),
            auto_done: signal(false),
            seen: signal((false, 0)),
            restoring: signal(false),
        }
    }
}

// ----- what shows where --------------------------------------------------------------

/// The Terminal group is there only on a Live Log Space that follows a Device; the others always.
/// It reads the Device's name memo, not the shown space: a Live batch does
/// not run again what reads it (`sides`, `active`, the open tab's body).
pub fn present(w: Ws, k: FpTab) -> bool {
    k != FpTab::Terminal || crate::terminal::has_terminal(w)
}

pub fn place(w: Ws, k: FpTab) -> Place {
    w.bottom.arrangement.with(|a| a.0[idx(k)])
}

/// Whether part `k` is in sight now, wherever it sits.
pub fn in_sight(w: Ws, k: FpTab) -> bool {
    present(w, k)
        && match place(w, k) {
            Place::Tab => w.focus_open.get() && w.bottom.tab.get() == k,
            Place::Left | Place::Right => w.focus_open.get(),
            Place::Window => true,
        }
}

/// The part the user works in, the one whose header is lit (tracked): the
/// part last pressed in or opened when it is on a side; else the open group
/// of the tab row; else the first part on a side. None while nothing shows.
pub fn active(w: Ws) -> Option<FpTab> {
    let f = w.bottom.focused.get();
    if present(w, f) && place(w, f).is_side() {
        return Some(f);
    }
    let t = w.bottom.tab.get();
    if present(w, t) && place(w, t) == Place::Tab {
        return Some(t);
    }
    w.bottom.layout.with(|l| l.order.into_iter().find(|&k| present(w, k) && l.place(k).is_side()))
}

/// Part `k` is the one the user works in now.
pub fn focus_part(w: Ws, k: FpTab) {
    if w.bottom.focused.get_untracked() != k {
        w.bottom.focused.set(k);
    }
}

/// The group currently being dragged, if any.
pub(super) fn dragging_group(w: Ws) -> Option<FpTab> {
    match w.bottom.drag.get() {
        DragState::Dragging { group, .. } => Some(group),
        _ => None,
    }
}

/// Whether a group drag is currently active (`Dragging`).
pub(super) fn is_dragging(w: Ws) -> bool {
    dragging_group(w).is_some()
}

/// The open group, made right: a group in its tabs and there. The first one in `order` that is, else Focus.
fn fix_open(w: Ws) {
    let t = w.bottom.tab.get();
    if present(w, t) && place(w, t) == Place::Tab {
        return;
    }
    let to = w.bottom.layout.with_untracked(|l| l.order).into_iter().find(|&k| present(w, k) && place(w, k) == Place::Tab).unwrap_or(FpTab::Focus);
    if to != t {
        untracked(|| w.bottom.tab.set(to));
    }
}

/// Shows the Bottom View on group `k` (⌘⇧F, ⇧⌘B, ⌃`, ⌘I, a tab's press).
pub fn open_on(w: Ws, k: FpTab) {
    if !present(w, k) {
        if k == FpTab::Terminal {
            w.say(crate::terminal::NO_DEVICE.to_string());
        }
        return;
    }
    w.focus_open.set(true);
    if place(w, k) == Place::Tab {
        w.bottom.tab.set(k);
    }
    if place(w, k) != Place::Window {
        focus_part(w, k);
    }
    if k == FpTab::Terminal {
        crate::terminal::show(w);
        crate::terminal::focus(w);
    }
}

/// ⌘J and the status bar's button: hides or shows the Bottom View, at any
/// time; hidden, it keeps its tabs and split. It does not show by itself
/// after that in this opening of the Log Space.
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

/// Moves part `k` to `to` and shows it there.
pub fn move_to(w: Ws, k: FpTab, to: Place) {
    let was_side = place(w, k).is_side();
    w.bottom.layout.update(|l| *l = l.moved(k, to));
    match to {
        Place::Tab => open_on(w, k),
        Place::Left | Place::Right => {
            w.focus_open.set(true);
            focus_part(w, k);
            if !was_side {
                share_widths(w);
            }
        }
        Place::Window => {}
    }
    if k == FpTab::Terminal {
        crate::terminal::show(w);
    }
}

/// Every part back in its tab, at the first sizes; the Bottom View keeps showing or not.
pub fn reset(w: Ws) {
    w.bottom.layout.set(Layout::default());
    w.say("Panel layout reset".to_string());
}


/// Loads the open group; keeps the layout whenever it changes; keeps the
/// open group right; shows the Bottom View on the first Search or Filter;
/// adds the commands. Whether it shows is the Log Space's (hidden at first).
pub fn install(w: Ws) {
    let l = w.bottom.layout.get_untracked();
    w.bottom.tab.set(l.open);
    effect(move || {
        let mut l = w.bottom.layout.get();
        l.open = w.bottom.tab.get();
        // Kept once a splitter or group drag is let go, not at every move of it.
        if w.bottom.grab.with(|g| g.is_some()) || is_dragging(w) {
            return;
        }
        crate::config_file::write_to(&layout_file(), &l.to_text());
    });
    crate::bookmarks::keep_lists(w);
    effect(move || fix_open(w));
    effect(move || {
        let _ = w.focus_open.get();
        let _ = w.bottom.layout.get();
        let _ = w.bottom.tab.get();
        let _ = w.fp.tabs.get();
        let _ = w.bottom.lists.get();
        set_timeout(std::time::Duration::from_millis(16), move || {
            if matches!(w.bottom.drag.get_untracked(), DragState::Idle) {
                dnd::measure_view(w);
            }
        });
    });
    auto_show(w);
    // The Bottom View is the window's: its Commands run where it shows.
    for (id, title, k, to) in COMMANDS {
        w.palette.add(Command { log_only: true, ..Command::window(id, "Bottom View", title, move |w| move_command(w, k, to)) });
    }
    // ⌘I and ⌃` hide what they show (the same ids as the commands they replace).
    w.palette.add(Command { keymap: Some(log_core::keymap::Command::ToggleInspector), log_only: true, on: Some(|w| in_sight(w, FpTab::Inspector)), ..Command::window("inspector.toggle", "Inspector", "Show / Hide", |w| toggle_part(w, FpTab::Inspector)) });
    w.palette.add(Command { key: "ctrl+`".into(), log_only: true, on: Some(|w| in_sight(w, FpTab::Terminal)), ..Command::window("terminal.toggle", "Terminal", "Show / Hide", |w| toggle_part(w, FpTab::Terminal)) });
    w.palette.add(Command { log_only: true, ..Command::window("bottom_view.reset", "Bottom View", "Reset Panel Layout", reset) });
    w.palette.add(Command { log_only: true, ..Command::window("bottom_view.new_bookmarks", "Bottom View", "New Bookmarks", crate::bookmarks::new_list) });
}

/// (id, title, part, place) of each "Move … to …" command. Right keeps the
/// `_split` id of the "Split Right" it replaces.
const COMMANDS: [(&str, &str, FpTab, Place); 8] = [
    ("bottom_view.inspector_tab", "Move Inspector to a Tab", FpTab::Inspector, Place::Tab),
    ("bottom_view.inspector_left", "Move Inspector to the Left", FpTab::Inspector, Place::Left),
    ("bottom_view.inspector_split", "Move Inspector to the Right", FpTab::Inspector, Place::Right),
    ("bottom_view.inspector_window", "Move Inspector to a New Window", FpTab::Inspector, Place::Window),
    ("bottom_view.terminal_tab", "Move Terminal to a Tab", FpTab::Terminal, Place::Tab),
    ("bottom_view.terminal_left", "Move Terminal to the Left", FpTab::Terminal, Place::Left),
    ("bottom_view.terminal_split", "Move Terminal to the Right", FpTab::Terminal, Place::Right),
    ("bottom_view.terminal_window", "Move Terminal to a New Window", FpTab::Terminal, Place::Window),
];

fn move_command(w: Ws, k: FpTab, to: Place) {
    if !present(w, k) {
        w.say(crate::terminal::NO_DEVICE.to_string());
        return;
    }
    move_to(w, k, to);
}

/// The places menu of part `k` (its place icon, a right click on its tab):
/// Left, Right, Open in new window, and Back to tab when it is not a tab;
/// ✓ on the place it is in. `first` runs before a pick (a right click on a
/// tab that is not open makes it the one the pick moves).
pub fn place_items(w: Ws, k: FpTab, first: impl Fn() + Clone + 'static) -> Vec<MenuItem> {
    let now = place(w, k);
    let mut items: Vec<(Place, &str)> = vec![(Place::Left, "Left"), (Place::Right, "Right"), (Place::Window, "Open in new window")];
    if now != Place::Tab {
        items.push((Place::Tab, "Back to tab"));
    }
    items
        .into_iter()
        .map(|(p, label)| {
            let first = first.clone();
            MenuItem::new(label).checked(p == now).on_select(move || {
                first();
                move_to(w, k, p);
            })
        })
        .collect()
}

/// Hide Inspector, Close Terminal: the part goes out of sight; it comes back
/// as a tab (⌘I, ⌃`). Another group's tab shows, or the Bottom View hides
/// when none is left.
pub fn hide(w: Ws, k: FpTab) {
    if place(w, k) != Place::Tab {
        w.bottom.layout.update(|l| *l = l.moved(k, Place::Tab));
    }
    if w.bottom.tab.get_untracked() == k {
        let order = w.bottom.layout.with_untracked(|l| l.order);
        match order.into_iter().find(|&o| o != k && present(w, o) && place(w, o) == Place::Tab) {
            Some(o) => w.bottom.tab.set(o),
            None => w.focus_open.set(false),
        }
    }
}

/// ⌘I and ⌃`: the part shows, or hides when it is in sight.
fn toggle_part(w: Ws, k: FpTab) {
    if in_sight(w, k) { hide(w, k) } else { open_on(w, k) }
}

/// The parts on the Left and on the Right (left to right), and whether the
/// tab row has anything (a tab, or a window's chip).
fn sides(w: Ws) -> (Vec<FpTab>, Vec<FpTab>, bool) {
    let _ = w.bottom.arrangement.get();
    let l = w.bottom.layout.get_untracked();
    let there = |side: Place| l.on(side).into_iter().filter(|&k| present(w, k)).collect::<Vec<_>>();
    let center = l.order.into_iter().any(|k| present(w, k) && matches!(l.place(k), Place::Tab | Place::Window));
    (there(Place::Left), there(Place::Right), center)
}
