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
//! tab in the row, the Left or Right half of the Bottom View (at most one
//! part there), or a window of its own. There is no floating place. A part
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

use crate::kit::*;
use crate::marks::FpTab;
use crate::palette_ui::Command;
use crate::state::*;
use nsh_core::element::desktop::{MenuItem, popup_menu_at, window as app_window};
use nsh_core::prelude::*;
use nsh_core::{Cursor, TouchEvent, TouchPhase};
use std::path::PathBuf;

/// The groups, in the order of the tab row.
pub const KINDS: [FpTab; 4] = [FpTab::Focus, FpTab::Bookmarks, FpTab::Terminal, FpTab::Inspector];

fn idx(k: FpTab) -> usize {
    match k {
        FpTab::Focus => 0,
        FpTab::Bookmarks => 1,
        FpTab::Terminal => 2,
        FpTab::Inspector => 3,
    }
}

/// The start of a part's test ids.
fn id_of(k: FpTab) -> &'static str {
    match k {
        FpTab::Focus => "fp",
        FpTab::Bookmarks => "bm",
        FpTab::Terminal => "term",
        FpTab::Inspector => "insp",
    }
}

fn key_of(k: FpTab) -> &'static str {
    match k {
        FpTab::Focus => "focus",
        FpTab::Bookmarks => "bookmarks",
        FpTab::Terminal => "terminal",
        FpTab::Inspector => "inspector",
    }
}

fn name_of(k: FpTab) -> &'static str {
    match k {
        FpTab::Focus => "Focus Tab",
        FpTab::Bookmarks => "Bookmarks",
        FpTab::Terminal => "Terminal",
        FpTab::Inspector => "Inspector",
    }
}

/// Where a part sits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Its tab in the row (it shows while the tab is open).
    Tab,
    /// The left half of the Bottom View.
    Left,
    /// The right half of the Bottom View.
    Right,
    /// In a window of its own.
    Window,
}

impl Place {
    fn key(self) -> &'static str {
        match self {
            Place::Tab => "tab",
            Place::Left => "left",
            Place::Right => "right",
            Place::Window => "window",
        }
    }

    /// What `key` wrote; an older file's `split` is Right and its `float` a tab.
    fn parse(s: &str) -> Option<Place> {
        match s {
            "split" => Some(Place::Right),
            "float" => Some(Place::Tab),
            _ => [Place::Tab, Place::Left, Place::Right, Place::Window].into_iter().find(|p| p.key() == s),
        }
    }

    /// Left or Right: a half of the Bottom View.
    pub fn is_side(self) -> bool {
        matches!(self, Place::Left | Place::Right)
    }
}

/// A frame in the window's points.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const MIN_BOTTOM_H: f32 = 120.0;
pub const MAX_BOTTOM_H: f32 = 800.0;
pub const MIN_SPLIT_W: f32 = 240.0;
pub const MAX_SPLIT_W: f32 = 1200.0;
const STATUS_H: f32 = 28.0;
const RIGHT_DOCK_W: f32 = 320.0;

/// What `bottom_view.tsv` keeps for the whole app: the places, the open
/// group, and the sizes. Whether the Bottom View shows is not kept: it
/// lives with each Log Space for the session.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub places: [Place; 4],
    pub open: FpTab,
    pub bottom_h: f32,
    /// The width of the part on a side, Left or Right alike.
    pub split_w: f32,
}

impl Default for Layout {
    fn default() -> Self {
        Layout { places: [Place::Tab; 4], open: FpTab::Focus, bottom_h: 300.0, split_w: 460.0 }
    }
}

impl Layout {
    pub fn place(&self, k: FpTab) -> Place {
        self.places[idx(k)]
    }

    /// `k` moved to `place`; at most one part is on a side, so one there
    /// before (Left or Right) goes back to a tab.
    pub fn moved(mut self, k: FpTab, place: Place) -> Self {
        if place.is_side() {
            for p in self.places.iter_mut() {
                if p.is_side() {
                    *p = Place::Tab;
                }
            }
        }
        self.places[idx(k)] = place;
        self
    }

    /// The part on a side, if any, and which side.
    pub fn split(&self) -> Option<(FpTab, Place)> {
        KINDS.into_iter().map(|k| (k, self.place(k))).find(|(_, p)| p.is_side())
    }

    /// One `key<TAB>value` line each.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for k in KINDS {
            s += &format!("place.{}\t{}\n", key_of(k), self.place(k).key());
        }
        s += &format!("open\t{}\nbottom_h\t{}\nsplit_w\t{}\n", key_of(self.open), self.bottom_h, self.split_w);
        s
    }

    /// What `to_text` wrote; a line it cannot read keeps its default. An
    /// older file's `shown` and `float.*` lines are passed over.
    pub fn from_text(text: &str) -> Self {
        let mut l = Layout::default();
        let kind = |s: &str| KINDS.into_iter().find(|&k| key_of(k) == s);
        for line in text.lines() {
            let Some((key, v)) = line.split_once('\t') else { continue };
            if let Some(k) = key.strip_prefix("place.").and_then(kind) {
                if let Some(p) = Place::parse(v) {
                    l.places[idx(k)] = p;
                }
            } else {
                match key {
                    "open" => l.open = kind(v).unwrap_or(l.open),
                    "bottom_h" => l.bottom_h = v.parse::<f32>().map_or(l.bottom_h, |h| h.clamp(MIN_BOTTOM_H, MAX_BOTTOM_H)),
                    "split_w" => l.split_w = v.parse::<f32>().map_or(l.split_w, |w| w.clamp(MIN_SPLIT_W, MAX_SPLIT_W)),
                    _ => {}
                }
            }
        }
        // More than one on a side (a file edited by hand): the first keeps it.
        let mut seen = false;
        for p in l.places.iter_mut() {
            if p.is_side() {
                if seen {
                    *p = Place::Tab;
                }
                seen = true;
            }
        }
        l
    }
}

pub fn layout_file() -> PathBuf {
    crate::picker::config_dir().join("bottom_view.tsv")
}

fn load() -> Layout {
    std::fs::read_to_string(layout_file()).map_or_else(|_| Layout::default(), |t| Layout::from_text(&t))
}

/// What `bottom_tabs.tsv` keeps: the Bookmarks lists, the open one, and
/// the names given to them.
#[derive(Clone, PartialEq, Debug)]
pub struct Tabs {
    pub lists: Vec<u32>,
    pub list: u32,
    pub names: Vec<(u32, String)>,
}

/// The longest name of a Bookmarks list.
pub const LIST_NAME_MAX: usize = 40;

/// A text with no tab or line break in it (`\\`, `\t`, `\n`).
pub(crate) fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}

pub(crate) fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

impl Tabs {
    pub fn to_text(&self) -> String {
        let lists: Vec<String> = self.lists.iter().map(u32::to_string).collect();
        let mut s = format!("lists\t{}\nlist\t{}\n", lists.join(" "), self.list);
        for (n, name) in self.names.iter().filter(|(n, _)| self.lists.contains(n)) {
            s += &format!("name\t{n}\t{}\n", esc(name));
        }
        s
    }

    /// What `to_text` wrote; `None` when it holds no list (keep the
    /// defaults). The `tab` and `active` lines of an older file (its Focus
    /// Tabs) are passed over.
    pub fn from_text(text: &str) -> Option<Self> {
        let mut t = Tabs { lists: Vec::new(), list: 1, names: Vec::new() };
        let mut any = false;
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["lists", v] => {
                    any = true;
                    t.lists = v.split(' ').filter_map(|x| x.parse().ok()).filter(|&n| n > 0).collect();
                }
                ["list", n] => t.list = n.parse().unwrap_or(1),
                ["name", n, name] => {
                    let name = unesc(name);
                    if let (Ok(n), false) = (n.parse::<u32>(), name.trim().is_empty()) {
                        t.names.retain(|(m, _)| *m != n);
                        t.names.push((n, name));
                    }
                }
                _ => {}
            }
        }
        if !any {
            return None;
        }
        t.lists.sort_unstable();
        t.lists.dedup();
        if t.lists.is_empty() {
            t.lists.push(1);
        }
        if !t.lists.contains(&t.list) {
            t.list = t.lists[0];
        }
        let lists = t.lists.clone();
        t.names.retain(|(n, _)| lists.contains(n));
        Some(t)
    }
}

pub fn tabs_file() -> PathBuf {
    crate::picker::config_dir().join("bottom_tabs.tsv")
}

/// The Bookmarks lists as they are now.
fn tabs_now(w: Ws) -> Tabs {
    Tabs { lists: w.bottom.lists.get(), list: w.bottom.list.get(), names: w.bottom.names.get() }
}

/// Puts back what `bottom_tabs.tsv` kept.
fn load_tabs(w: Ws) {
    let Some(t) = std::fs::read_to_string(tabs_file()).ok().and_then(|s| Tabs::from_text(&s)) else { return };
    w.bottom.lists.set(t.lists);
    w.bottom.list.set(t.list);
    w.bottom.names.set(t.names);
}

/// What a held splitter moves, and its size when it was taken (a side
/// part's: and whether it is on the left, where the splitter is its right edge).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Grab {
    Bottom(f32),
    Split(f32, bool),
}

/// The Bottom View's signals (one field of `Ws`). The open group is
/// `marks.tab` and whether it shows is `focus_open`; these are the rest.
#[derive(Clone, Copy)]
pub struct Bottom {
    pub layout: Signal<Layout>,
    /// The Bookmarks lists (their numbers, the first is 1) and the open one.
    pub lists: Signal<Vec<u32>>,
    pub list: Signal<u32>,
    /// The names given to lists (a list not here has its default name).
    pub names: Signal<Vec<(u32, String)>>,
    /// The list whose tab name is being edited in place, and the text typed.
    pub renaming: Signal<Option<u32>>,
    pub rename_text: Signal<String>,
    /// A ⋮⋮ held: the part, and where the pointer is (in the window).
    pub drag: Signal<Option<(FpTab, f32, f32)>>,
    /// The Bottom View in the window, measured when a ⋮⋮ is taken (None while hidden).
    shown_at: Signal<Option<Rect>>,
    view_ref: ElementRef,
    drag_from: Signal<(f32, f32)>,
    grab: Signal<Option<(Grab, f32, f32)>>,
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
        Bottom { layout: signal(load()), lists: signal(vec![1]), list: signal(1), names: signal(Vec::new()), renaming: signal(None), rename_text: signal(String::new()), drag: signal(None), shown_at: signal(None), view_ref: element_ref(), drag_from: signal((0.0, 0.0)), grab: signal(None), auto_done: signal(false), seen: signal((false, 0)), restoring: signal(false) }
    }
}

// ----- what shows where --------------------------------------------------------------

/// The Terminal group is there only on a Live Log Space that follows a Device; the others always.
pub fn present(w: Ws, k: FpTab) -> bool {
    k != FpTab::Terminal || crate::terminal::has_terminal(w)
}

pub fn place(w: Ws, k: FpTab) -> Place {
    w.bottom.layout.with(|l| l.place(k))
}

/// Whether part `k` is in sight now, wherever it sits.
pub fn in_sight(w: Ws, k: FpTab) -> bool {
    present(w, k)
        && match place(w, k) {
            Place::Tab => w.focus_open.get() && w.marks.tab.get() == k,
            Place::Left | Place::Right => w.focus_open.get(),
            Place::Window => true,
        }
}

/// The open group, made right: a group in its tabs and there. The first one that is, else Focus.
fn fix_open(w: Ws) {
    let t = w.marks.tab.get();
    if present(w, t) && place(w, t) == Place::Tab {
        return;
    }
    let to = KINDS.into_iter().find(|&k| present(w, k) && place(w, k) == Place::Tab).unwrap_or(FpTab::Focus);
    if to != t {
        untracked(|| w.marks.tab.set(to));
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
        w.marks.tab.set(k);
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
    w.bottom.layout.update(|l| *l = l.moved(k, to));
    match to {
        Place::Tab => open_on(w, k),
        Place::Left | Place::Right => w.focus_open.set(true),
        Place::Window => {}
    }
    if k == FpTab::Terminal {
        crate::terminal::show(w);
    }
}

/// Every part back in its tab, at the first sizes; the Bottom View keeps showing or not.
pub fn reset(w: Ws) {
    w.bottom.layout.set(Layout::default());
    w.toast.set("Panel layout reset".to_string());
}

/// The Bookmarks list `n` opens (in its place).
pub fn open_list(w: Ws, n: u32) {
    w.bottom.list.set(n);
    open_on(w, FpTab::Bookmarks);
}

/// + in Bookmarks: a new, empty list at the end of the group.
pub fn new_list(w: Ws) {
    let n = w.bottom.lists.with_untracked(|v| v.iter().max().copied().unwrap_or(0)) + 1;
    w.bottom.lists.update(|v| v.push(n));
    open_list(w, n);
}

/// Close list (× of a list, while there are two or more): its Bookmarks
/// move, in their order, to the end of the first list left; none is
/// removed and nothing is asked. ⌘Z opens the list again with its name and
/// its Bookmarks.
pub fn close_list(w: Ws, n: u32) {
    let lists = w.bottom.lists.get_untracked();
    if lists.len() < 2 || !lists.contains(&n) {
        return;
    }
    let rest: Vec<u32> = lists.iter().copied().filter(|&x| x != n).collect();
    let to = rest[0];
    let undo = Undo::Lists { kept: w.marks.kept.get_untracked(), lists, list: w.bottom.list.get_untracked(), names: w.bottom.names.get_untracked() };
    let to_name = list_name(w, to);
    let mut moved = 0;
    w.marks.kept.update(|k| {
        let (mut theirs, others): (Vec<_>, Vec<_>) = std::mem::take(&mut k.bookmarks).into_iter().partition(|b| b.list == n);
        moved = theirs.len();
        for b in &mut theirs {
            b.list = to;
        }
        k.bookmarks = others;
        k.bookmarks.extend(theirs);
    });
    if w.bottom.list.get_untracked() == n {
        w.bottom.list.set(to);
    }
    w.bottom.lists.set(rest);
    w.bottom.names.update(|v| v.retain(|(m, _)| *m != n));
    if w.bottom.renaming.get_untracked() == Some(n) {
        w.bottom.renaming.set(None);
    }
    let text = match moved {
        0 => "Bookmarks list closed".to_string(),
        1 => format!("Moved 1 bookmark to {to_name}"),
        m => format!("Moved {m} bookmarks to {to_name}"),
    };
    w.did(text, undo);
}

/// Undo of Close list: the lists, their names and the Bookmarks as they were.
pub fn put_lists_back(w: Ws, kept: crate::marks::Kept, lists: Vec<u32>, list: u32, names: Vec<(u32, String)>) {
    w.marks.kept.set(kept);
    w.bottom.lists.set(lists);
    w.bottom.names.set(names);
    w.bottom.list.set(list);
}

/// The name of Bookmarks list `n`: the one given to it, else "Bookmarks"
/// (the first) or "Bookmarks N".
pub fn list_name(w: Ws, n: u32) -> String {
    w.bottom.names.with_untracked(|v| v.iter().find(|(m, _)| *m == n).map(|(_, s)| s.clone())).unwrap_or_else(|| default_list_name(n))
}

pub fn default_list_name(n: u32) -> String {
    if n == 1 { "Bookmarks".to_string() } else { format!("Bookmarks {n}") }
}

/// A name as typed, kept: trimmed, at most [`LIST_NAME_MAX`] characters;
/// None when empty (the default name comes back).
pub fn clean_list_name(typed: &str) -> Option<String> {
    let t: String = typed.trim().chars().take(LIST_NAME_MAX).collect();
    let t = t.trim_end().to_string();
    (!t.is_empty()).then_some(t)
}

/// Double click on a list's tab name, or "Rename…": its name becomes a field.
pub fn start_rename(w: Ws, n: u32) {
    w.bottom.rename_text.set(list_name(w, n));
    w.bottom.renaming.set(Some(n));
}

/// Enter: the name typed is kept (empty: the default name).
pub fn commit_rename(w: Ws) {
    let Some(n) = w.bottom.renaming.get_untracked() else { return };
    w.bottom.renaming.set(None);
    let name = clean_list_name(&w.bottom.rename_text.get_untracked());
    w.bottom.names.update(|v| {
        v.retain(|(m, _)| *m != n);
        if let Some(name) = name {
            v.push((n, name));
        }
    });
}

/// Esc: the name stays as it was.
pub fn cancel_rename(w: Ws) {
    w.bottom.renaming.set(None);
}

/// The name on list `n`'s tab: its name, or the field while it is renamed.
fn list_label(w: Ws, n: u32, open: bool) -> View {
    let id = if n == 1 { "fp-bookmarks".to_string() } else { format!("fp-bookmarks-{n}") };
    view().flex_row().items_center().min_w(px(0.0)).child(dynamic(move || {
        if w.bottom.renaming.get() != Some(n) {
            w.bottom.names.with(|_| ());
            return view().min_w(px(0.0)).child(tab_text(ui(list_name(w, n)), open).test_id(&format!("{id}-name")));
        }
        let always = KeyOptions { when: nsh_core::keymap::When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| cancel_rename(w));
        let field = element_ref();
        set_timeout(std::time::Duration::from_millis(30), move || field.focus());
        let t = w.bottom.rename_text;
        view().child(
            nsh_core::element::input()
                .w(px(140.0))
                .h(px(20.0))
                .px(px(4.0))
                .rounded(px(3.0))
                .border_1()
                .border_color(rgb(pal::ACCENT_BORDER.get()))
                .text_size(px(12.0))
                .label("List name")
                .value(t)
                .on_change(move |s: &str| t.set(s.chars().take(LIST_NAME_MAX).collect()))
                .on_submit(move |_: &str| commit_rename(w))
                .element_ref(&field)
                .test_id(&format!("{id}-rename")),
        )
    }))
}

/// A press on list `n`'s tab: opens it; a double click edits its name.
fn press_list(w: Ws, n: u32, e: &PressEvent, open: impl Fn()) {
    if e.clicks == 2 {
        start_rename(w, n);
    } else if e.clicks < 2 {
        open();
    }
}

/// Loads the open group; keeps the layout whenever it changes; keeps the
/// open group right; shows the Bottom View on the first Search or Filter;
/// adds the commands. Whether it shows is the Log Space's (hidden at first).
pub fn install(w: Ws) {
    let l = w.bottom.layout.get_untracked();
    w.marks.tab.set(l.open);
    effect(move || {
        let mut l = w.bottom.layout.get();
        l.open = w.marks.tab.get();
        let _ = std::fs::create_dir_all(crate::picker::config_dir());
        let _ = log_core::fs_util::write_atomic(&layout_file(), l.to_text().as_bytes());
    });
    load_tabs(w);
    effect(move || {
        let text = tabs_now(w).to_text();
        let _ = std::fs::create_dir_all(crate::picker::config_dir());
        let _ = log_core::fs_util::write_atomic(&tabs_file(), text.as_bytes());
    });
    effect(move || fix_open(w));
    auto_show(w);
    for c in COMMANDS {
        w.palette.add(Command { id: c.0, group: "Bottom View", title: c.1, key: "", keymap: None, log_only: true, on: None, run: run_command });
    }
    // ⌘I and ⌃` hide what they show (the same ids as the commands they replace).
    w.palette.add(Command { id: "inspector.toggle", group: "Inspector", title: "Show / Hide", key: "", keymap: Some(log_core::keymap::Command::ToggleInspector), log_only: true, on: Some(|w| in_sight(w, FpTab::Inspector)), run: |w| toggle_part(w, FpTab::Inspector) });
    w.palette.add(Command { id: "terminal.toggle", group: "Terminal", title: "Show / Hide", key: "ctrl+`", keymap: None, log_only: true, on: Some(|w| in_sight(w, FpTab::Terminal)), run: |w| toggle_part(w, FpTab::Terminal) });
    w.palette.add(Command { id: "bottom_view.reset", group: "Bottom View", title: "Reset Panel Layout", key: "", keymap: None, log_only: true, on: None, run: reset });
    w.palette.add(Command { id: "bottom_view.new_bookmarks", group: "Bottom View", title: "New Bookmarks", key: "", keymap: None, log_only: true, on: None, run: new_list });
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

fn run_command(w: Ws) {
    let id = crate::palette_ui::running();
    if let Some(c) = COMMANDS.iter().find(|c| c.0 == id) {
        if !present(w, c.2) {
            w.say(crate::terminal::NO_DEVICE.to_string());
            return;
        }
        move_to(w, c.2, c.3);
    }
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

/// The place icon pressed: the places menu. It resizes and moves nothing by
/// itself. Made under the root, so the tab row drawn anew (a Live Log Space
/// that reconnects) does not drop what its items do.
fn place_menu(w: Ws, k: FpTab, at: Point<Points>) {
    w.root.run(|| {
        let _ = popup_menu_at(place_items(w, k, || {}), at);
    });
}

fn hide_label(k: FpTab) -> &'static str {
    if k == FpTab::Terminal { "Close Terminal" } else { "Hide Inspector" }
}

/// Hide Inspector, Close Terminal: the part goes out of sight; it comes back
/// as a tab (⌘I, ⌃`). Another group's tab shows, or the Bottom View hides
/// when none is left.
pub fn hide(w: Ws, k: FpTab) {
    if place(w, k) != Place::Tab {
        w.bottom.layout.update(|l| *l = l.moved(k, Place::Tab));
    }
    if w.marks.tab.get_untracked() == k {
        match KINDS.into_iter().find(|&o| o != k && present(w, o) && place(w, o) == Place::Tab) {
            Some(o) => w.marks.tab.set(o),
            None => w.focus_open.set(false),
        }
    }
}

/// ⌘I and ⌃`: the part shows, or hides when it is in sight.
fn toggle_part(w: Ws, k: FpTab) {
    if in_sight(w, k) { hide(w, k) } else { open_on(w, k) }
}


fn list_menu(w: Ws, n: u32, at: Point<Points>) {
    let one = w.bottom.lists.with_untracked(|v| v.len() < 2);
    let mut items = vec![MenuItem::new("Rename…").on_select(move || start_rename(w, n)), MenuItem::separator()];
    items.extend(place_items(w, FpTab::Bookmarks, move || w.bottom.list.set(n)));
    items.push(MenuItem::separator());
    items.push(MenuItem::new("Close list").disabled(one).on_select(move || close_list(w, n)));
    let _ = popup_menu_at(items, at);
}

// ----- dragging ⋮⋮ ------------------------------------------------------------------

fn surface() -> (f32, f32) {
    let s = nsh_core::element::window();
    (s.width.0, s.height.0)
}

/// Measures where the Bottom View is in the window, for the drop zones of a drag.
fn measure_view(w: Ws) {
    let r = w.bottom.view_ref;
    let at = w.bottom.shown_at;
    if !w.focus_open.get_untracked() {
        at.set(None);
        return;
    }
    w.root.run(|| {
        spawn(async move {
            let m = r.measure().await;
            at.set(m.map(|m| Rect { x: m.page.x.0, y: m.page.y.0, w: m.frame.size.width.0, h: m.frame.size.height.0 }));
        })
    });
}

/// The Bottom View's three places, as (place, x, y, w, h) in the window:
/// Left, its tab area, Right. Each side is as wide as a side part (at most a
/// third of the Bottom View). Where the Bottom View was measured, if it
/// shows; else where it would open (above the status bar, left of the right dock).
fn zones(w: Ws) -> [(Place, f32, f32, f32, f32); 3] {
    let l = w.bottom.layout.get();
    let (x, y, bw, bh) = match w.bottom.shown_at.get().filter(|_| w.focus_open.get()) {
        Some(b) => (b.x, b.y, b.w, b.h),
        None => {
            let (ww, wh) = surface();
            let right = ww - if w.side.get() { RIGHT_DOCK_W } else { 0.0 };
            (0.0, wh - STATUS_H - l.bottom_h, right, l.bottom_h)
        }
    };
    let side = l.split_w.min(bw / 3.0).max(0.0);
    [(Place::Left, x, y, side, bh), (Place::Tab, x + side, y, bw - 2.0 * side, bh), (Place::Right, x + bw - side, y, side, bh)]
}

fn zone_at(w: Ws, x: f32, y: f32) -> Option<Place> {
    zones(w).into_iter().find(|&(_, zx, zy, zw, zh)| x >= zx && x < zx + zw && y >= zy && y < zy + zh).map(|z| z.0)
}

fn grip_touch(w: Ws, k: FpTab, e: &TouchEvent) {
    let Some(p) = e.points.first() else { return };
    let (x, y) = (p.page.x.0, p.page.y.0);
    let d = w.bottom.drag;
    match e.phase {
        TouchPhase::Start => {
            measure_view(w);
            w.bottom.drag_from.set((x, y));
            d.set(Some((k, x, y)));
        }
        TouchPhase::Move => d.set(Some((k, x, y))),
        TouchPhase::End => {
            d.set(None);
            let (x0, y0) = w.bottom.drag_from.get_untracked();
            if (x - x0).abs() + (y - y0).abs() < 6.0 {
                return;
            }
            // Anywhere but the lit places: it stays where it was.
            if let Some(p) = untracked(|| zone_at(w, x, y)) {
                move_to(w, k, p);
            }
        }
        TouchPhase::Cancel => d.set(None),
    }
}

/// ⋮⋮ of a part on a side: drag it onto another place of the Bottom View.
fn grip(w: Ws, k: FpTab) -> View {
    view()
        .w(px(14.0))
        .h(px(22.0))
        .items_center()
        .justify_center()
        .cursor(Cursor::Grab)
        .label("Drag to move it")
        .test_id(&format!("{}-grip", id_of(k)))
        .on_touch(move |e: &TouchEvent| grip_touch(w, k, e))
        .child(icon(ic::GRIP, 12.0).text_color(rgb(pal::GHOST.get())))
}

/// While a ⋮⋮ is held: the Bottom View's three places light up (the one
/// under the pointer more), and the words say what a drop there does.
pub fn drop_hint(w: Ws) -> impl IntoElement {
    when(move || w.bottom.drag.get().is_some(), move || {
        let mut v = view().absolute().left(px(0.0)).top(px(0.0)).right(px(0.0)).bottom(px(0.0)).test_id("panel-drop");
        for (p, x, y, zw, zh) in zones(w) {
            let over = move || w.bottom.drag.get().is_some_and(|(_, px_, py)| zone_at(w, px_, py) == Some(p));
            let label = match p {
                Place::Left => "Left",
                Place::Right => "Right",
                _ => "Tab in the Bottom View",
            };
            v = v.child(
                view()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(zw))
                    .h(px(zh))
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .border(px(2.0))
                    .border_color(move || rgb(if over() { pal::ACCENT.get() } else { pal::ACCENT_RING.get() }))
                    .bg(move || if over() { rgba(pal::accent_a(0x29)) } else { rgba(pal::accent_a(0x0F)) })
                    .test_id(&format!("panel-drop-{}", p.key()))
                    .child(ui(label).text_color(rgb(pal::ACCENT.get())).font_weight(FontWeight(600))),
            );
        }
        v.child(
            ui(move || {
                SharedString::from(match w.bottom.drag.get() {
                    Some((k, x, y)) if zone_at(w, x, y).is_none() => format!("Drop on a lit place to move the {}", name_of(k)),
                    Some((k, ..)) => format!("Moving the {}", name_of(k)),
                    None => String::new(),
                })
            })
            .absolute()
            .left(move || px(w.bottom.drag.get().map_or(0.0, |d| d.1 + 14.0)))
            .top(move || px(w.bottom.drag.get().map_or(0.0, |d| d.2 + 10.0)))
            .px(px(8.0))
            .py(px(3.0))
            .rounded(px(4.0))
            .bg(rgb(pal::FG.get()))
            .text_color(rgb(pal::BG.get()))
            .text_size(px(11.5)),
        )
    })
}

// ----- splitters ----------------------------------------------------------------------

fn grab_touch(w: Ws, start: Grab, e: &TouchEvent) {
    let Some(p) = e.points.first() else { return };
    let (x, y) = (p.page.x.0, p.page.y.0);
    let g = w.bottom.grab;
    match e.phase {
        TouchPhase::Start => g.set(Some((start, x, y))),
        TouchPhase::Move => {
            let Some((what, x0, y0)) = g.get_untracked() else { return };
            let (dx, dy) = (x - x0, y - y0);
            w.bottom.layout.update(|l| match what {
                Grab::Bottom(h) => l.bottom_h = (h - dy).clamp(MIN_BOTTOM_H, MAX_BOTTOM_H),
                Grab::Split(sw, left) => l.split_w = (if left { sw + dx } else { sw - dx }).clamp(MIN_SPLIT_W, MAX_SPLIT_W),
            });
        }
        TouchPhase::End | TouchPhase::Cancel => g.set(None),
    }
}

// ----- the parts -------------------------------------------------------------------------

/// What part `k` shows, in whatever place.
fn body(w: Ws, k: FpTab) -> View {
    match k {
        FpTab::Focus => crate::focus_pane::focus_tab(w),
        FpTab::Bookmarks => crate::bookmarks::bookmarks_tab(w),
        FpTab::Terminal => crate::terminal::body(w),
        FpTab::Inspector => crate::inspector::body(w),
    }
}

fn btn(w: Ws, path: &'static str, label: &'static str, id: String, press: impl Fn(Ws, Point<Points>) + 'static) -> View {
    view()
        .w(px(22.0))
        .h(px(22.0))
        .rounded(px(4.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(pal::HOVER.get())))
        .label(label)
        .test_id(&id)
        .on_press(move |e: &PressEvent| press(w, e.page_position))
        .child(icon(path, 12.0).text_color(rgb(pal::MUTED.get())))
}

const SPLIT_ICON: &str = "M2 3h12v10H2z M8 3v10";
const DOCK_ICON: &str = "M2.5 4.5h8v8h-8z M5.5 4.5V2.5h8v8h-3";
/// The place icon: a maximize sign (it opens the places menu, it resizes nothing).
const PLACE_ICON: &str = "M2.5 6V2.5H6 M10 2.5h3.5V6 M13.5 10v3.5H10 M6 13.5H2.5V10";
const PLACE_TIP: &str = "Move: left, right, new window";
const MORE_ICON: &str = "M3.5 8h.01 M8 8h.01 M12.5 8h.01";

/// The one set of buttons of the open group, after its last tab, filling the
/// rest of the row: what the Inspector shows, then [+][place][copy][⋯].
fn actions(w: Ws, k: FpTab) -> View {
    let id = id_of(k);
    let mut v = view().flex_1().min_w(px(0.0)).flex_row().items_center().gap(px(2.0)).pl(px(8.0)).pr(px(6.0)).my(px(4.0)).bg(rgb(pal::BG.get())).rounded(px(5.0)).test_id("bv-actions");
    if k == FpTab::Inspector {
        // Only the Inspector says more: the file and the line it shows, and the file's path.
        v = v.child(crate::inspector::where_text(w).flex_none().text_size(px(11.5)).text_color(rgb(pal::MUTED.get())));
        // The path takes the rest of the row and is cut short there, before the buttons.
        v = v.child(crate::inspector::path_text(w).ml(px(8.0)).flex_1().min_w(px(0.0)).text_size(px(11.5)).text_color(rgb(pal::FAINT.get())).truncate());
        // Pretty: how the JSON of a line shows, before the buttons of its place.
        v = v.child(crate::inspector::pretty_switch(w));
    } else if k == FpTab::Terminal {
        v = v.child(terminal_note(w)).child(spacer());
    } else {
        v = v.child(spacer());
    }
    match k {
        FpTab::Focus => v = v.child(btn(w, ic::PLUS, "New Focus Tab  ⌘⇧F", "new-focus-tab".into(), |w, _| crate::focus_pane::new_tab(w))),
        FpTab::Bookmarks => v = v.child(btn(w, ic::PLUS, "New Bookmarks", "new-bookmarks".into(), |w, _| new_list(w))),
        _ => {}
    }
    v = v.child(btn(w, PLACE_ICON, PLACE_TIP, format!("{id}-place"), move |w, at| place_menu(w, k, at)));
    match k {
        // Its other actions are in the tab's right-click menu.
        FpTab::Focus => v.child(btn(w, ic::COPY, "Copy the lines of this Focus Tab  ⇧⌘C", "fp-copy".into(), |w, _| crate::focus_pane::copy_lines(w))),
        FpTab::Bookmarks => v.child(when(move || !w.bookmarks().is_empty(), move || {
            view()
                .flex_row()
                .gap(px(2.0))
                .child(btn(w, ic::COPY, "Copy the bookmarked lines  ⇧⌘C", "bm-copy".into(), |w, _| w.copy_bookmarked()))
                .child(btn(w, MORE_ICON, "More actions on these lines", "bm-more".into(), |w, at| w.bookmarks_menu(at)))
        })),
        _ => v,
    }
}

/// A tab of the row: its name, × after it when it is open and its group has two tabs or more.
fn tab(label: Text, id: String, open: bool, in_group: bool, close: Option<(String, Box<dyn Fn()>)>) -> View {
    tab_of(tab_text(label, open), id, open, in_group, close)
}

/// A tab's name as it shows: darker and heavier on the open tab.
fn tab_text(label: Text, open: bool) -> Text {
    label.truncate().text_color(rgb(if open { pal::FG.get() } else { pal::MUTED.get() })).font_weight(FontWeight(if open { 500 } else { 400 }))
}

/// A tab of the row around `label` (its name, or a field for it).
fn tab_of(label: impl IntoElement + 'static, id: String, open: bool, in_group: bool, close: Option<(String, Box<dyn Fn()>)>) -> View {
    let mut t = view()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .pl(px(10.0))
        .pr(px(if close.is_some() { 4.0 } else { 10.0 }))
        .my(px(4.0))
        .max_w(px(200.0))
        .flex_shrink_0()
        .rounded(px(5.0))
        .cursor_pointer()
        .bg(rgb(if in_group { pal::BG.get() } else { pal::DOCK.get() }))
        .relative()
        .test_id(&id)
        .child(label)
        .child(when(move || open, || view().absolute().left(px(10.0)).right(px(10.0)).bottom(px(-4.0)).h(px(2.0)).rounded(px(1.0)).bg(rgb(pal::ACCENT.get()))));
    if let Some((cid, f)) = close {
        t = t.child(
            view()
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(3.0))
                .items_center()
                .justify_center()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .label("Close tab  ⌘W")
                .test_id(&cid)
                .on_press(move || f())
                .child(icon(ic::CLOSE, 9.0).text_color(rgb(pal::MUTED.get()))),
        );
    }
    t
}

/// Focus Tab `i` (number `number`) of a row of `count`: its name, a funnel
/// while its Find Filter narrows it, and × on hover while there are two or
/// more (no key closes a Focus Tab: ⌘W is the Log Space's tab).
fn focus_tab(w: Ws, i: usize, number: u32, count: usize, open: bool, in_group: bool) -> View {
    let hover = signal(false);
    let funnel = when(move || crate::focus_pane::narrows(w, i), move || {
        view().label("Find Filter is on").test_id(&format!("focus-tab-{number}-funnel")).child(icon(ic::FILTER, 10.0).text_color(rgb(pal::ACCENT.get())))
    });
    let mut t = tab(ui(crate::focus_pane::tab_name(number, count)), format!("focus-tab-{number}"), open, in_group, None)
        .child(funnel)
        .on_mouse_enter(move |_: &MouseEvent| hover.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hover.set(false));
    if count > 1 {
        t = t.child(when(move || hover.get(), move || {
            view()
                .w(px(16.0))
                .h(px(16.0))
                .ml(px(-6.0))
                .mr(px(-6.0))
                .rounded(px(3.0))
                .items_center()
                .justify_center()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .label("Close tab")
                .test_id(&format!("focus-tab-{number}-close"))
                .on_press(move || crate::focus_pane::close_tab(w, i))
                .child(icon(ic::CLOSE, 9.0).text_color(rgb(pal::MUTED.get())))
        }));
    }
    t
}

/// The tab row: the four groups (each there with a tab in the row), split by
/// thin rules; the open group's buttons after its last tab; then a chip for
/// each part away in a window of its own.
fn tab_row(w: Ws) -> View {
    let row = dynamic(move || {
        let l = w.bottom.layout.get();
        let open = w.marks.tab.get();
        let shows = w.focus_open.get();
        let tabs = w.fp.tabs.get();
        let active = w.fp.active.get();
        let lists = w.bottom.lists.get();
        let list = w.bottom.list.get();
        let live = present(w, FpTab::Terminal);
        untracked(|| {
            let mut v = view().flex_1().min_w(px(0.0)).flex_row().items_stretch();
            let mut first = true;
            for k in KINDS {
                if k == FpTab::Terminal && !live {
                    continue;
                }
                let tab_place = l.place(k) == Place::Tab;
                let in_group = shows && k == open && tab_place;
                let mut group: Vec<View> = Vec::new();
                match k {
                    FpTab::Focus => {
                        // On a side or in a window, the whole group went there.
                        for (i, t) in tabs.iter().enumerate().filter(|_| tab_place) {
                            let is_open = in_group && i == active;
                            group.push(
                                focus_tab(w, i, t.number, tabs.len(), is_open, in_group)
                                    .label("Focus Tab — the lines passing Filter and Search, looked through with its own Find")
                                    .on_press(move || crate::focus_pane::open_tab(w, i))
                                    .on_context_menu(move |e: &ContextMenuEvent| crate::focus_pane::tab_menu(w, i, e.page_position)),
                            );
                        }
                    }
                    FpTab::Bookmarks => {
                        let many = lists.len() > 1;
                        for &n in lists.iter().filter(|_| tab_place) {
                            let is_open = in_group && n == list;
                            let id = if n == 1 { "fp-bookmarks".to_string() } else { format!("fp-bookmarks-{n}") };
                            let close: Option<(String, Box<dyn Fn()>)> = (is_open && many).then(|| (format!("bm-list-{n}-close"), Box::new(move || close_list(w, n)) as Box<dyn Fn()>));
                            group.push(
                                tab_of(list_label(w, n, is_open), id, is_open, in_group, close)
                                    .label("Bookmarks — lines kept by hand, with a note")
                                    .on_press(move |e: &PressEvent| press_list(w, n, e, || open_list(w, n)))
                                    .on_context_menu(move |e: &ContextMenuEvent| list_menu(w, n, e.page_position)),
                            );
                        }
                    }
                    FpTab::Terminal | FpTab::Inspector => {
                        if tab_place {
                            let tip = if k == FpTab::Terminal { "Terminal  ⌃` — / commands and ! on the Device" } else { "Inspector  ⌘I — the current line exactly as stored" };
                            group.push(
                                tab(ui(name_of(k)), format!("bv-tab-{}", id_of(k)), in_group, in_group, None)
                                    .label(tip)
                                    .on_press(move || open_on(w, k))
                                    .on_context_menu(move |e: &ContextMenuEvent| place_menu(w, k, e.page_position)),
                            );
                        }
                    }
                }
                if group.is_empty() {
                    continue;
                }
                if !first {
                    v = v.child(view().w(px(1.0)).h(px(14.0)).mx(px(4.0)).self_center().bg(rgb(pal::LINE.get())));
                }
                first = false;
                for t in group {
                    v = v.child(t);
                }
                if in_group {
                    v = v.child(actions(w, k));
                }
            }
            for k in KINDS {
                if l.place(k) == Place::Window && (k != FpTab::Terminal || live) {
                    v = v.child(
                        view()
                            .flex_row()
                            .items_center()
                            .flex_shrink_0()
                            .my(px(6.0))
                            .ml(px(6.0))
                            .px(px(8.0))
                            .gap(px(6.0))
                            .rounded(px(4.0))
                            .border(px(1.0))
                            .border_color(rgb(pal::LINE.get()))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(pal::HOVER.get())))
                            .label("In a window of its own — click to bring it back as a tab")
                            .test_id(&format!("bv-chip-{}", id_of(k)))
                            .on_press(move || move_to(w, k, Place::Tab))
                            .child(icon(DOCK_ICON, 12.0).text_color(rgb(pal::MUTED.get())))
                            .child(ui(format!("{} · own window", name_of(k))).text_size(px(12.0)).text_color(rgb(pal::MUTED.get()))),
                    );
                }
            }
            v
        })
    });
    view().h(px(34.0)).flex_none().flex_row().items_stretch().gap(px(2.0)).pl(px(8.0)).pr(px(6.0)).bg(rgb(pal::DOCK.get())).border_b(px(1.0)).border_color(rgb(pal::CELL_LINE.get())).test_id("bv-tabs").child(row)
}

/// The tabs of group `k` where it was moved (a side, its own window):
/// a press opens one there; × on the open one while there are two or more;
/// + adds one. The Terminal and the Inspector have one tab: their name.
fn group_tabs(w: Ws, k: FpTab) -> View {
    let name = || ui(name_of(k)).text_size(px(12.0)).text_color(rgb(pal::FG2.get())).font_weight(FontWeight(500));
    if !matches!(k, FpTab::Focus | FpTab::Bookmarks) {
        return view().flex_row().items_center().child(name());
    }
    view().flex_1().min_w(px(0.0)).flex_row().items_stretch().child(dynamic(move || {
        let mut v = view().flex_row().items_stretch().gap(px(2.0));
        if k == FpTab::Focus {
            let tabs = w.fp.tabs.get();
            let active = w.fp.active.get();
            for (i, t) in tabs.iter().enumerate() {
                let open = i == active;
                v = v.child(focus_tab(w, i, t.number, tabs.len(), open, true).on_press(move || crate::focus_pane::switch_tab(w, i)));
            }
            v = v.child(btn(w, ic::PLUS, "New Focus Tab  ⌘⇧F", "new-focus-tab".into(), |w, _| crate::focus_pane::new_tab(w)).self_center());
        } else {
            let lists = w.bottom.lists.get();
            let list = w.bottom.list.get();
            let many = lists.len() > 1;
            for &n in &lists {
                let open = n == list;
                let id = if n == 1 { "fp-bookmarks".to_string() } else { format!("fp-bookmarks-{n}") };
                let close: Option<(String, Box<dyn Fn()>)> = (open && many).then(|| (format!("bm-list-{n}-close"), Box::new(move || close_list(w, n)) as Box<dyn Fn()>));
                v = v.child(tab_of(list_label(w, n, open), id, open, true, close).on_press(move |e: &PressEvent| press_list(w, n, e, || w.bottom.list.set(n))).on_context_menu(move |e: &ContextMenuEvent| list_menu(w, n, e.page_position)));
            }
            v = v.child(btn(w, ic::PLUS, "New Bookmarks", "new-bookmarks".into(), |w, _| new_list(w)).self_center());
        }
        v
    }))
}

/// The small bar of the part on a side: ⋮⋮, its tabs, the place icon (Back to tab is in its menu).
fn split_bar(w: Ws, k: FpTab) -> View {
    let id = id_of(k);
    view()
        .h(px(26.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .pl(px(4.0))
        .pr(px(4.0))
        .bg(rgb(pal::DOCK.get()))
        .border_b(px(1.0))
        .border_color(rgb(pal::CELL_LINE.get()))
        .child(grip(w, k))
        .child(group_tabs(w, k))
        .child(spacer())
        .child(btn(w, PLACE_ICON, PLACE_TIP, format!("{id}-place"), move |w, at| place_menu(w, k, at)))
}

/// The head of a part's own window: its tabs, then the place icon and ×
/// (Inspector, Terminal) or Back to a tab.
fn head(w: Ws, k: FpTab) -> View {
    let mut h = view().h(px(30.0)).flex_none().flex_row().items_center().gap(px(6.0)).pl(px(10.0)).pr(px(4.0)).bg(rgb(pal::CHROME.get())).border_b(px(1.0)).border_color(rgb(pal::LINE.get()));
    h = h.child(group_tabs(w, k));
    if k == FpTab::Terminal {
        h = h.child(terminal_note(w));
    }
    h = h.child(spacer());
    if matches!(k, FpTab::Inspector | FpTab::Terminal) {
        // The places menu, and × that hides the part.
        let id = id_of(k);
        h.child(btn(w, PLACE_ICON, PLACE_TIP, format!("{id}-head-place"), move |w, at| place_menu(w, k, at)))
            .child(btn(w, ic::CLOSE, hide_label(k), format!("{id}-head-close"), move |w, _| hide(w, k)))
    } else {
        h.child(btn(w, SPLIT_ICON, "Back to a tab of the Bottom View", format!("{}-to-tab", id_of(k)), move |w, _| move_to(w, k, Place::Tab)))
    }
}

/// "Lines it causes in api-prod show in the view above": what the Terminal's head says.
fn terminal_note(w: Ws) -> View {
    view()
        .flex_row()
        .min_w(px(0.0))
        .overflow_hidden()
        .ml(px(6.0))
        .test_id("term-note")
        .child(ui("Lines it causes in ").text_size(px(11.5)).text_color(rgb(pal::FAINT.get())))
        .child(ui(move || SharedString::from(w.space_name())).text_size(px(11.5)).font_weight(FontWeight(600)).text_color(rgb(pal::FG2.get())))
        .child(ui(" show in the view above").truncate().text_size(px(11.5)).text_color(rgb(pal::FAINT.get())))
}

/// The Bottom View: its top edge resizes it; the tab row; the open tab and the part on its left or right.
pub fn bottom_view(w: Ws) -> impl IntoElement {
    let split = move || w.bottom.layout.with(|l| l.split()).filter(|&(k, _)| present(w, k));
    when(move || w.focus_open.get(), move || {
        view()
            .flex_none()
            .relative()
            .h(move || px(w.bottom.layout.with(|l| l.bottom_h)))
            .bg(rgb(pal::BG.get()))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE.get()))
            .test_id("focus")
            .element_ref(&w.bottom.view_ref)
            .child(
                view()
                    .absolute()
                    .left(px(0.0))
                    .right(px(0.0))
                    .top(px(-3.0))
                    .h(px(6.0))
                    .cursor(Cursor::RowResize)
                    .label("Drag to resize the Bottom View")
                    .test_id("bv-splitter")
                    .on_touch(move |e: &TouchEvent| grab_touch(w, Grab::Bottom(w.bottom.layout.get_untracked().bottom_h), e)),
            )
            .child(tab_row(w))
            .child(view().flex_1().min_h(px(0.0)).flex_row().child(dynamic(move || {
                let side = split();
                untracked(|| {
                    let open = view().flex_1().min_w(px(0.0)).child(dynamic(move || {
                        let k = w.marks.tab.get();
                        let ok = present(w, k) && place(w, k) == Place::Tab;
                        untracked(|| if ok { body(w, k) } else { view() })
                    }));
                    match side {
                        Some((k, Place::Left)) => view().flex_1().min_w(px(0.0)).flex_row().child(side_part(w, k, true)).child(open),
                        Some((k, _)) => view().flex_1().min_w(px(0.0)).flex_row().child(open).child(side_part(w, k, false)),
                        None => view().flex_1().min_w(px(0.0)).flex_row().child(open),
                    }
                })
            })))
    })
}

/// Part `k` on a side of the Bottom View, as wide as the side width; its
/// splitter is the edge toward the open tab.
fn side_part(w: Ws, k: FpTab, left: bool) -> View {
    let side = if left { "left" } else { "right" };
    let mut v = view().flex_none().relative().w(move || px(w.bottom.layout.with(|l| l.split_w))).bg(rgb(pal::BG.get())).border_color(rgb(pal::LINE.get())).test_id(&format!("split-{}", id_of(k)));
    v = if left { v.border_r(px(1.0)) } else { v.border_l(px(1.0)) };
    let splitter = view().absolute().top(px(0.0)).bottom(px(0.0)).w(px(6.0)).cursor(Cursor::ColResize).label("Drag to resize the part on the side").test_id("split-splitter").on_touch(move |e: &TouchEvent| grab_touch(w, Grab::Split(w.bottom.layout.get_untracked().split_w, left), e));
    let splitter = if left { splitter.right(px(-3.0)) } else { splitter.left(px(-3.0)) };
    v.child(split_bar(w, k).test_id(&format!("{side}-{}", id_of(k)))).child(body(w, k)).child(splitter)
}

/// A window of its own for each part in that place (titled with its name
/// only). Closing the window brings the part back as a tab. The Terminal's
/// stays while a Log Space without a Device shows, and says so.
pub fn windows(w: Ws) -> impl IntoElement {
    let mut v = view().absolute().w(px(0.0)).h(px(0.0));
    for k in KINDS {
        v = v.child(
            app_window()
                .id(format!("bottom-{}", key_of(k)))
                // A Focus Tab's window says what it lists: Search (and its Find with the Find Filter on).
                .title(move || if k == FpTab::Focus { crate::focus_pane::open_window_title(w) } else { name_of(k).to_string() })
                .default_size(size(px(560.0), px(320.0)))
                .restore_bounds(true)
                .open(move || place(w, k) == Place::Window)
                .on_open_change(move |_| move_to(w, k, Place::Tab))
                .content(move || {
                    // Built again for a new Theme, like the main window.
                    view().flex_1().child(dynamic(move || {
                        w.theme.generation.get();
                        untracked(move || {
                            let v = view().flex_1().bg(rgb(pal::BG.get())).text_color(rgb(pal::FG.get())).test_id(&format!("window-{}", id_of(k)));
                            if k != FpTab::Terminal {
                                return v.child(head(w, k)).child(body(w, k));
                            }
                            v.child(when(move || present(w, k), move || view().flex_1().min_h(px(0.0)).child(head(w, k)).child(body(w, k))))
                                .child(when(move || !present(w, k), move || ui(crate::terminal::NO_DEVICE).p(px(16.0)).text_color(rgb(pal::FAINT.get())).test_id("window-term-none")))
                        })
                    }))
                }),
        );
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_text_round_trip() {
        let t = Tabs { lists: vec![1, 2, 4], list: 4, names: vec![(2, "db\ttimeout".into())] };
        assert_eq!(Tabs::from_text(&t.to_text()), Some(t.clone()));
        // A name of a list not there is not kept.
        let t2 = Tabs { names: vec![(3, "gone".into())], ..t.clone() };
        assert!(Tabs::from_text(&t2.to_text()).unwrap().names.is_empty());
        // No Focus Tab is written.
        assert!(!t.to_text().contains("tab\t") && !t.to_text().contains("active"), "{}", t.to_text());
        // No list kept: the defaults stay.
        assert_eq!(Tabs::from_text(""), None);
        // An older file's Focus Tabs are passed over; a list not there opens the first.
        let t = Tabs::from_text("tab\t2\t0001\tq\t\nactive\t9\nlists\t3 2\nlist\t7\n").unwrap();
        assert_eq!((t.lists, t.list), (vec![2, 3], 2));
    }

    #[test]
    fn a_list_name_is_trimmed_cut_at_40_and_empty_is_the_default() {
        assert_eq!(clean_list_name("  db timeout "), Some("db timeout".to_string()));
        assert_eq!(clean_list_name("   "), None);
        assert_eq!(clean_list_name(&"x".repeat(60)).map(|s| s.chars().count()), Some(LIST_NAME_MAX));
        assert_eq!(default_list_name(1), "Bookmarks");
        assert_eq!(default_list_name(3), "Bookmarks 3");
    }

    #[test]
    fn one_part_is_on_a_side_at_most() {
        let l = Layout::default().moved(FpTab::Inspector, Place::Right);
        assert_eq!(l.split(), Some((FpTab::Inspector, Place::Right)));
        // Left takes the side: the Inspector goes back to a tab.
        let l = l.moved(FpTab::Terminal, Place::Left);
        assert_eq!(l.split(), Some((FpTab::Terminal, Place::Left)));
        assert_eq!(l.place(FpTab::Inspector), Place::Tab);
        let l = l.moved(FpTab::Focus, Place::Right);
        assert_eq!((l.split(), l.place(FpTab::Terminal)), (Some((FpTab::Focus, Place::Right)), Place::Tab));
        // A window is not a side; back to tab leaves none on a side.
        let l = l.moved(FpTab::Bookmarks, Place::Window);
        assert_eq!((l.split(), l.place(FpTab::Bookmarks)), (Some((FpTab::Focus, Place::Right)), Place::Window));
        let l = l.moved(FpTab::Focus, Place::Tab);
        assert_eq!(l.split(), None);
    }

    #[test]
    fn the_layout_reads_back_what_it_wrote() {
        let mut l = Layout::default().moved(FpTab::Terminal, Place::Window).moved(FpTab::Bookmarks, Place::Left);
        l.open = FpTab::Inspector;
        l.bottom_h = 222.0;
        l.split_w = 333.0;
        assert_eq!(Layout::from_text(&l.to_text()), l);
        assert!(l.to_text().contains("place.bookmarks\tleft") && !l.to_text().contains("shown") && !l.to_text().contains("float"), "{}", l.to_text());
        let l = Layout::default().moved(FpTab::Inspector, Place::Right);
        assert_eq!(Layout::from_text(&l.to_text()), l);
    }

    #[test]
    fn an_older_file_reads_split_as_right_and_float_as_a_tab() {
        let l = Layout::from_text("place.focus\ttab\nplace.bookmarks\twindow\nplace.terminal\tsplit\nplace.inspector\tfloat\nopen\tfocus\nshown\ttrue\nbottom_h\t250\nsplit_w\t400\nfloat.inspector\t1 2 300 200\n");
        assert_eq!(l.places, [Place::Tab, Place::Window, Place::Right, Place::Tab]);
        assert_eq!((l.bottom_h, l.split_w), (250.0, 400.0));
        // Written again: the new keys only.
        let t = l.to_text();
        assert!(t.contains("place.terminal\tright") && t.contains("place.inspector\ttab") && !t.contains("split\n") && !t.contains("float") && !t.contains("shown"), "{t}");
    }

    #[test]
    fn a_bad_line_keeps_its_default() {
        let d = Layout::default();
        let l = Layout::from_text("place.inspector\tsideways\nbottom_h\t5\nsplit_w\tx\nopen\tnope\n");
        assert_eq!(l.place(FpTab::Inspector), Place::Tab);
        assert_eq!(l.bottom_h, MIN_BOTTOM_H);
        assert_eq!(l.split_w, d.split_w);
        assert_eq!(l.open, FpTab::Focus);
        let two = Layout::from_text("place.focus\tleft\nplace.terminal\tsplit\n");
        assert_eq!((two.place(FpTab::Focus), two.place(FpTab::Terminal)), (Place::Left, Place::Tab));
    }
}
