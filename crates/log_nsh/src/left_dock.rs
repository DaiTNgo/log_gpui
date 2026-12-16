//! The left dock: Log Spaces, Devices or Commands, with Open Files on top.
//!
//! Log Spaces is flat: every Log Space (`Ws::spaces`, with a tab or not), one row of its icon and
//! name (no counts: the path and state are in the tooltip). A Log Space with
//! no tab open has its name fainter; a Live one that is connected has a
//! green dot. A one-file space is that one row; a space of several files has
//! a chevron, the only thing that collapses or expands it, and its files one
//! level below, each with its Device in faint text. A click on the space's
//! row opens its tab (or shows the one it has), its files merged; a click on
//! a file opens its File View, a tab of its own. A right-click, or the ⋯ of a
//! hovered row, shows what can be done to it (`actions`). A space's row
//! can be dragged up or down to put the Log Space elsewhere in the list.

use crate::actions::Target;
use crate::kit::*;
use crate::start::tip;
use crate::state::*;
use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};

/// The sidebar's own state: the spaces whose files are hidden.
#[derive(Clone, Copy)]
pub struct Sidebar {
    pub collapsed: Signal<Vec<u64>>,
    /// The row under the pointer (a space, or a file of it): it shows ⋯.
    pub hover: Signal<Option<(u64, Option<usize>)>>,
    /// A space's row being dragged: its id, and how far the pointer went down (up: below 0).
    drag: Signal<Option<(u64, f32)>>,
    drag_from: Signal<f32>,
    /// The last drag moved a row: the press it ends with opens nothing.
    dragged: Signal<bool>,
}

impl Sidebar {
    pub fn new() -> Self {
        Sidebar { collapsed: signal(Vec::new()), hover: signal(None), drag: signal(None), drag_from: signal(0.0), dragged: signal(false) }
    }
}

/// Every row of the sidebar is this tall.
const ROW: f32 = size::ROW_H;
/// How far a pressed row must move before it counts as a drag (a pointer
/// distance, not a length drawn).
const DRAG_SLOP: f32 = 6.0;
/// The widest a row's name gets before the faint text after it takes the
/// rest. One of a kind.
const NAME_MAX_W: f32 = 150.0;
/// How far a file's row is in: past the space row's lead and chevron, and a
/// step more, so its icon sits under the space's name.
const FILE_INDENT: f32 = sp::SM + size::ICON_LG + sp::SM;
/// The line height of the note shown while there is no Log Space (it wraps). One of a kind.
const NOTE_LINE_H: f32 = 18.0;

/// How tall each space's rows are, its files' included, in sidebar order.
fn heights(w: Ws) -> Vec<(u64, f32)> {
    let collapsed = w.sb.collapsed.get_untracked();
    w.spaces.with_untracked(|v| {
        v.iter()
            .map(|e| {
                let files = e.loaded.as_ref().map_or(e.sources.len(), |sp| sp.files.len());
                let shown = if files > 1 && !collapsed.contains(&e.id) { files } else { 0 };
                (e.id, ROW * (1 + shown) as f32)
            })
            .collect()
    })
}

/// Where the space at `from` goes when its row is dropped `dy` lower (up:
/// below 0): the place of the space whose rows its middle is over.
pub(crate) fn drop_index(heights: &[f32], from: usize, dy: f32) -> usize {
    let top: f32 = heights[..from].iter().sum();
    let mid = top + ROW / 2.0 + dy;
    let mut at = 0.0;
    for (i, h) in heights.iter().enumerate() {
        if mid < at + h {
            return i;
        }
        at += h;
    }
    heights.len().saturating_sub(1)
}

/// Where a dragged space would go now (None: no drag, or it stays).
fn drop_target(w: Ws) -> Option<(u64, usize)> {
    let (id, dy) = w.sb.drag.get()?;
    let hs = heights(w);
    let from = hs.iter().position(|(x, _)| *x == id)?;
    let to = drop_index(&hs.iter().map(|h| h.1).collect::<Vec<_>>(), from, dy);
    (to != from).then_some((id, to))
}

/// A press, move or lift on a space's row: dragging it moves the Log Space.
fn row_touch(w: Ws, id: u64, e: &TouchEvent) {
    let Some(p) = e.points.iter().find(|p| p.changed).or(e.points.first()) else { return };
    let y = p.page.y.0;
    let sb = w.sb;
    match e.phase {
        TouchPhase::Start => {
            sb.dragged.set(false);
            sb.drag_from.set(y);
            sb.drag.set(Some((id, 0.0)));
        }
        TouchPhase::Move => {
            if sb.drag.get_untracked().is_some_and(|d| d.0 == id) {
                sb.drag.set(Some((id, y - sb.drag_from.get_untracked())));
            }
        }
        TouchPhase::End => {
            let moved = (y - sb.drag_from.get_untracked()).abs() >= DRAG_SLOP;
            if moved && sb.drag.get_untracked().is_some_and(|d| d.0 == id) {
                sb.drag.set(Some((id, y - sb.drag_from.get_untracked())));
                if let Some((id, to)) = untracked(|| drop_target(w)) {
                    move_space(w, id, to);
                }
            }
            sb.dragged.set(moved);
            sb.drag.set(None);
        }
        TouchPhase::Cancel => sb.drag.set(None),
    }
}

/// Puts the Log Space `id` at place `to` of the sidebar (kept in `spaces.json`).
pub(crate) fn move_space(w: Ws, id: u64, to: usize) {
    w.spaces.update(|v| {
        if let Some(from) = v.iter().position(|e| e.id == id) {
            let e = v.remove(from);
            v.insert(to.min(v.len()), e);
        }
    });
}

/// The end of a row: the green dot of a connected Live Log Space (`dot`, its
/// test id), and on hover ⋯ in its place, the same menu as a right-click.
/// One slot of one size either way, so nothing in the row moves on hover
/// (ticket 16, row 1).
fn more(w: Ws, key: (u64, Option<usize>), t: Target, dot_id: Option<String>) -> impl IntoElement {
    let hover = w.sb.hover;
    dynamic(move || {
        let slot = || box_btn(size::BTN_XS, size::BTN_XS, radius::MD).flex_none().mr(px(sp::XS));
        if hover.get() != Some(key) {
            let mut v = view().w(px(size::BTN_XS)).h(px(size::BTN_XS)).flex_none().mr(px(sp::XS)).items_center().justify_center();
            if let Some(id) = &dot_id {
                v = v.child(view().test_id(id).child(dot(pal::OK_DOT.get(), size::DOT)));
            }
            return v;
        }
        slot()
            .label("Log Space actions")
            .test_id(&format!("row-more-{}-{}", key.0, key.1.map_or("space".to_string(), |i| i.to_string())))
            .on_press(move || w.popup_actions(t))
            .child(icon(ic::DOTS, size::ICON_SM).text_color(rgb(pal::MUTED.get())))
    })
}

/// A sidebar row's ground: soft accent while it shows (hover keeps it), the
/// HOVER ground under the pointer otherwise. The whole row, its chevron and
/// ⋯ included, inset and rounded.
fn row_ground(row: View, on: bool) -> View {
    let row = row.mx(px(sp::XS)).rounded(px(radius::MD));
    if on {
        row.bg(rgb(pal::ACCENT_SOFT.get()))
    } else {
        row.hover_bg()
    }
}

/// A row that shows ⋯ while the pointer is on it.
fn hovered(w: Ws, row: View, key: (u64, Option<usize>)) -> View {
    let hover = w.sb.hover;
    row.on_mouse_enter(move |_: &MouseEvent| hover.set(Some(key))).on_mouse_leave(move |_: &MouseEvent| {
        if hover.get_untracked() == Some(key) {
            hover.set(None);
        }
    })
}

/// What the Log Spaces tree shows, and nothing more: the tree's region
/// reads it through a memo, so a Live batch that only adds lines (it sets
/// `spaces`, `file` and `live.info` again) does not make the rows again,
/// nor their ⋯ slots and drop lines (reactive-overlay-close 03).
#[derive(Clone, PartialEq)]
enum Tree {
    /// No Log Space: the note shown in its place.
    Empty(String),
    /// Every Log Space's row, and the key of the view the log tab shows.
    Rows(Vec<SpaceRow>, Option<(u64, Option<usize>)>),
}

/// One Log Space's row in the tree.
#[derive(Clone, PartialEq)]
struct SpaceRow {
    id: u64,
    name: String,
    /// Its files are shown (not collapsed).
    open: bool,
    /// It has a tab of the user's open (none: its name is fainter; an Agent Tab does not count).
    open_tab: bool,
    /// A Live one connected: a green dot.
    connected: bool,
    /// Live: `paused`, `3/4` files live, or nothing.
    state: String,
    tooltip: String,
    /// The agent that made it (a mark on its row), if one did.
    made_by: Option<String>,
    /// A space of one file whose lines have no time of their own (the "Arrival time" flag on its row).
    arrival: bool,
    files: Vec<FileRow>,
}

/// One file's row under its Log Space.
#[derive(Clone, PartialEq)]
struct FileRow {
    name: String,
    /// Its Device (a Live file) or `This Mac`.
    device: String,
    tooltip: String,
    /// Not found when read.
    missing: bool,
    /// It starts with a UTF-16 byte order mark: no lines (`This file is UTF-16`).
    utf16: bool,
    /// Most of its lines do not match the Log Space's Log Format.
    mismatch: bool,
    /// Its lines have no time of their own: each shows the time the app read it (the "Arrival time" flag).
    arrival: bool,
}

/// What the tree shows now (tracked).
fn tree_of(w: Ws) -> Tree {
    let Ws { spaces, status, sb, .. } = w;
    if spaces.with(|v| v.is_empty()) {
        let msg = status.get();
        let msg = if msg.is_empty() || msg == "No Log Space" { "No Log Spaces yet. Open files or drop them on the window; each open shows up here.".to_string() } else { msg };
        return Tree::Empty(msg);
    }
    let shown = w.view_key_tracked();
    let collapsed = sb.collapsed.get();
    // The user's tabs only: a Log Space with Agent Tabs alone has no tab of the user's.
    let tabbed: Vec<u64> = w.tabs.with(|v| v.iter().filter(|t| t.is_user()).map(|t| t.space).collect());
    let rows = spaces.with(|all| {
        all.iter()
            .map(|e| {
                let id = e.id;
                let connected = w.live.info.with(|m| m.get(&id).is_some_and(|i| i.files.iter().any(|f| f.live && f.lost.is_none())));
                // Its files as read, or (no tab reads it) as kept: name, where it is,
                // whether it was not found when read, and whether most of its lines
                // do not match the Log Space's Log Format.
                let files: Vec<(String, String, bool, bool, bool)> = match &e.loaded {
                    Some(sp) => sp.files.iter().map(|f| (f.name.clone(), crate::os_words::shown_source_here(&f.path.display().to_string()), f.missing, f.mismatch, f.utf16())).collect(),
                    None => e.sources.iter().enumerate().map(|(i, s)| (e.names.get(i).cloned().unwrap_or_default(), crate::os_words::shown_source_here(&s.label()), false, false, false)).collect(),
                };
                let live = crate::live::sidebar(w, id);
                let tooltip = match (files.as_slice(), &live) {
                    (_, Some(l)) => l.tooltip.clone(),
                    (fs, None) if e.kind == crate::saved::SpaceKind::Live => format!("Live Log Space · {}", plural(fs.len(), "file")),
                    ([one], None) if one.4 => format!("{} · {}", one.1, log_core::index::encoding::utf16_message()),
                    ([one], None) => format!("{} · Static", one.1),
                    (fs, None) => format!("Static Log Space · {} files · {}", fs.len(), common_dir(fs.iter().map(|f| std::path::Path::new(&f.1)))),
                };
                let files: Vec<FileRow> = files
                    .into_iter()
                    .enumerate()
                    .map(|(i, (name, path, missing, mismatch, utf16))| FileRow {
                        name,
                        // A Live file is on its Device.
                        device: live.as_ref().and_then(|l| l.devices.get(i).cloned()).map(|d| crate::os_words::shown_device_here(&d)).unwrap_or_else(|| crate::os_words::this_computer_here().to_string()),
                        tooltip: match &live {
                            Some(_) => path,
                            None if utf16 => format!("{path} · {}", log_core::index::encoding::utf16_message()),
                            None => format!("{path} · {}", crate::os_words::this_computer_here()),
                        },
                        missing,
                        utf16,
                        mismatch,
                        arrival: live.as_ref().and_then(|l| l.arrival.get(i).copied()).unwrap_or(false),
                    })
                    .collect();
                let arrival = matches!(files.as_slice(), [one] if one.arrival);
                SpaceRow {
                    id,
                    name: e.name.clone(),
                    open: !collapsed.contains(&id),
                    open_tab: tabbed.contains(&id),
                    connected,
                    state: live.map(|l| l.state).unwrap_or_default(),
                    tooltip,
                    made_by: e.made_by.clone(),
                    arrival,
                    files,
                }
            })
            .collect()
    });
    Tree::Rows(rows, shown)
}

/// The Log Spaces tree, made from `tree` (read untracked by the caller's
/// region, through its memo).
fn spaces_tree(w: Ws, tree: Tree) -> View {
    let sb = w.sb;
    let v = view().py(px(sp::XS)).test_id("sidebar");
    let (rows, shown) = match tree {
        Tree::Empty(msg) => {
            return v.child(text(msg).font_family(SANS).text_size(px(font::MONO)).line_height(px(NOTE_LINE_H)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL2)).pt(px(sp::LG)).test_id("spaces-empty"));
        }
        Tree::Rows(rows, shown) => (rows, shown),
    };
    let mut v = v;
    for (place, e) in rows.into_iter().enumerate() {
        let id = e.id;
        let files = e.files;
        let many = files.len() > 1;
        let open = e.open;
        let arrival_here = e.arrival;
        let on = shown == Some((id, None));
        // The chevron is its own target: only it collapses or expands.
        let chevron = if many {
            box_btn(size::ICON_LG, size::ICON_LG, radius::SM)
                .flex_none()
                .label(if open { "Collapse" } else { "Expand" })
                .test_id(&format!("chevron-{id}"))
                .on_press(move || {
                    let mut c = sb.collapsed.get();
                    match c.iter().position(|x| *x == id) {
                        Some(i) => {
                            c.remove(i);
                        }
                        None => c.push(id),
                    }
                    sb.collapsed.set(c);
                })
                .child(icon(if open { ic::CHEV_DOWN } else { ic::CHEV_RIGHT }, size::ICON_XS).text_color(rgb(pal::MUTED.get())))
        } else {
            view().w(px(size::ICON_LG)).flex_none()
        };
        let one_missing = !many && files.first().is_some_and(|f| f.missing);
        let one_utf16 = !many && files.first().is_some_and(|f| f.utf16);
        let mut row = row_of(if many { ic::STATIC } else { ic::FILE }, e.name, e.state, on, one_missing.then_some(id_missing(id, None)), one_utf16.then_some(id_utf16(id, None)));
        // No tab open: its name is fainter.
        if !e.open_tab {
            row = row.opacity(alpha::DISABLED);
        }
        // A Live one connected: its green dot, at the row's end (in the ⋯'s slot).
        let dot_id = e.connected.then(|| format!("space-{id}-connected"));
        let row = row
            .flex_1()
            .min_w(px(0.0))
            .cursor_pointer()
            .test_id(&format!("space-{id}"))
            .tooltip(tip(e.tooltip))
            .on_press(move || {
                // The press a drag ends with opens nothing.
                if sb.dragged.get_untracked() {
                    sb.dragged.set(false);
                    return;
                }
                // The user's tab of it shows (opened if it has Agent Tabs only); no group leads the window now.
                w.follow_off();
                w.open_entry(id, None)
            })
            .on_touch(move |e: &TouchEvent| row_touch(w, id, e))
            .on_context_menu(move |_: &ContextMenuEvent| w.popup_actions(Target::Space(id)));
        // While a row is dragged, the place it would go shows: a line above (or below) that space.
        let line_at = move |below: bool| {
            view().absolute().left(px(sp::XS)).right(px(sp::XS)).h(px(sp::XXS)).bg(rgb(pal::ACCENT.get())).top(px(if below { ROW - sp::XXS } else { 0.0 })).test_id(&format!("space-drop-{id}"))
        };
        // Some(true): the dragged space comes from above, so it goes below this one.
        let target = move || drop_target(w).filter(|t| t.1 == place).map(|t| heights(w).iter().position(|h| h.0 == t.0).is_some_and(|from| from < place));
        let dragging = move || sb.drag.get().is_some_and(|d| d.0 == id && d.1.abs() >= DRAG_SLOP);
        let mut outer = view().h(px(ROW)).relative().flex_row().items_center().pl(px(sp::SM - sp::XS));
        outer = if on { row_ground(outer, true) } else { row_ground(outer, false).bg(move || if dragging() { rgb(pal::HOVER.get()) } else { no_ground() }) };
        outer = outer.child(chevron).child(row);
        // Made by an agent: its mark, always there (hover moves nothing).
        if let Some(agent) = &e.made_by {
            outer = outer.child(agent_mark(id, agent));
        }
        // A one-file space whose lines have no time of their own: its flag.
        if arrival_here {
            outer = outer.child(arrival_flag(id, None));
        }
        v = v.child(hovered(
            w,
            outer
                .child(more(w, (id, None), Target::Space(id), dot_id))
                .child(when(move || target().is_some(), move || line_at(target().unwrap_or(false)))),
            (id, None),
        ));
        if many && open {
            for (i, f) in files.into_iter().enumerate() {
                let on = shown == Some((id, Some(i)));
                let file_row = row_ground(view().h(px(size::ROW_H)).flex_row().items_center().pl(px(FILE_INDENT - sp::XS)), on).child(
                    row_of(ic::FILE, f.name, f.device, on, f.missing.then(|| id_missing(id, Some(i))), f.utf16.then(|| id_utf16(id, Some(i))))
                        .flex_1()
                        .min_w(px(0.0))
                        .cursor_pointer()
                        .test_id(&format!("space-{id}-file-{i}"))
                        .tooltip(tip(f.tooltip))
                        .on_press(move || {
                            w.follow_off();
                            w.open_entry(id, Some(i))
                        })
                        .on_context_menu(move |_: &ContextMenuEvent| w.popup_actions(Target::File(id, i))),
                );
                // Most of its lines do not match the Log Space's Log Format (ADR-0022).
                let file_row = if f.mismatch {
                    file_row.child(
                        view()
                            .flex_none()
                            .pr(px(sp::XS))
                            .label("Most lines of this file do not match the Log Space's Log Format")
                            .tooltip(tip("Most lines of this file do not match the Log Space's Log Format".to_string()))
                            .test_id(&format!("mismatch-{id}-{i}"))
                            .child(ui("⚠").text_size(px(font::CAP)).text_color(rgb(pal::WARN_TEXT.get()))),
                    )
                } else {
                    file_row
                };
                let file_row = if f.arrival { file_row.child(arrival_flag(id, Some(i))) } else { file_row };
                v = v.child(hovered(w, file_row.child(more(w, (id, Some(i)), Target::File(id, i), None)), (id, Some(i))));
            }
        }
    }
    v
}

/// What the "Arrival time" flag says of its accuracy.
pub(crate) const ARRIVAL_TIP: &str = "These lines have no time of their own: each shows the time the app read it. That is accurate to about 250 ms, because the file is checked that often, and a whole batch read together gets one time.";

/// The "Arrival time" flag of a file (`i`) or a one-file space whose lines have no time of their own.
fn arrival_flag(id: u64, i: Option<usize>) -> View {
    let test_id = match i {
        Some(i) => format!("arrival-{id}-{i}"),
        None => format!("arrival-{id}"),
    };
    view()
        .flex_none()
        .pr(px(sp::XS))
        .label("Arrival time")
        .tooltip(tip(ARRIVAL_TIP.to_string()))
        .test_id(&test_id)
        .child(ui("Arrival time").text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())).italic())
}

/// The mark of a Log Space an agent made, its name in the tooltip.
fn agent_mark(id: u64, agent: &str) -> View {
    let says = format!("Made by {agent}");
    view()
        .flex_none()
        .pr(px(sp::XS))
        .label(says.clone())
        .tooltip(tip(says))
        .test_id(&format!("space-{id}-agent"))
        .child(icon(ic::AGENT, size::ICON_XS).text_color(rgb(pal::FAINT.get())))
}

/// Marks the Log Space `id` made by the agent `agent` (None: the user; kept
/// in `spaces.json`). For the MCP Server's `open_tab` (agent-group-mcp).
pub(crate) fn set_made_by(w: Ws, id: u64, agent: Option<String>) {
    w.spaces.update(|v| {
        if let Some(e) = v.iter_mut().find(|e| e.id == id) {
            e.made_by = agent;
        }
    });
}

/// The test id of the "Missing" label of a space's row (`file` None) or a file's.
fn id_missing(id: u64, file: Option<usize>) -> String {
    match file {
        Some(i) => format!("missing-{id}-{i}"),
        None => format!("missing-{id}"),
    }
}

/// The test id of the "This file is UTF-16" label of a space's row (`file` None) or a file's.
fn id_utf16(id: u64, file: Option<usize>) -> String {
    match file {
        Some(i) => format!("utf16-{id}-{i}"),
        None => format!("utf16-{id}"),
    }
}

/// A row's icon, name and the faint text after it; blue while it shows, in
/// one weight whether it shows or not (ticket 25).
/// `missing` (its test id): the file was not found, "Missing" stands in
/// place of the faint text. `utf16` (its test id): the file starts with a
/// UTF-16 byte order mark and has no lines, "This file is UTF-16" stands
/// there (the row's tooltip says how to write it as UTF-8).
fn row_of(glyph: &'static str, name: String, sub: String, on: bool, missing: Option<String>, utf16: Option<String>) -> View {
    let sub = match (missing, utf16) {
        (Some(tid), _) => ui("Missing").flex_1().truncate().text_size(px(font::CAP)).text_color(rgb(pal::ERROR.get())).test_id(&tid),
        (None, Some(tid)) => ui(log_core::index::encoding::UTF16_NOTICE).flex_1().truncate().text_size(px(font::CAP)).text_color(rgb(pal::WARN_TEXT.get())).test_id(&tid),
        (None, None) => ui(sub).flex_1().truncate().text_size(px(font::CAP)).text_color(rgb(pal::GHOST.get())),
    };
    view()
        .h(px(size::ROW_H))
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .pl(px(sp::XS))
        .pr(px(sp::MD))
        .child(icon(glyph, size::ICON).text_color(rgb(if on { pal::ACCENT.get() } else { pal::MUTED.get() })))
        .child(ui(name).max_w(px(NAME_MAX_W)).truncate().text_color(rgb(if on { pal::ACCENT.get() } else { pal::FG.get() })))
        .child(sub)
}

/// The folder the paths share (`~/logs/payments`), or `several folders`.
fn common_dir<'a>(mut paths: impl Iterator<Item = &'a std::path::Path>) -> String {
    let Some(first) = paths.next().and_then(|p| p.parent()) else { return String::new() };
    if paths.all(|p| p.parent() == Some(first)) { crate::picker::tilde(first) } else { "several folders".to_string() }
}

pub fn left_dock(w: Ws) -> View {
    let Ws { open_menu, left, .. } = w;
    let open_picker = move || w.open_picker();
    let devices = move || left.get() == Some(LeftPanel::Devices);
    let head = move || {
        // The ▾: its menu floats under it, over the panel.
        let more = element_ref();
        view().flex_none().px(px(sp::MD)).pt(px(sp::MD)).pb(px(sp::SM)).border_b(px(1.0)).border_color(rgb(pal::LINE_SOFT.get())).child(
        view()
            .h(px(size::SMALL_BAR_H))
            .flex_row()
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(pal::ACCENT_BORDER.get()))
            .bg(rgb(pal::BG.get()))
            .overflow_hidden()
            .child(
                row_btn()
                    .flex_1()
                    .gap(px(sp::SM))
                    .px(px(sp::LG))
                    .test_id("open-files")
                    .on_press(move || {
                        if devices() {
                            crate::devices::add_device(w);
                        } else {
                            open_picker();
                        }
                    })
                    .child(ui("+").text_size(px(font::TITLE)).text_color(rgb(pal::ACCENT.get())))
                    .child(ui(move || SharedString::from(if devices() { "Add Device" } else { "Open Files…" })).text_color(rgb(pal::ACCENT.get())).font_weight(font::weight::medium()))
                    .child(spacer())
                    .child(mono(move || SharedString::from(if devices() { String::new() } else { crate::palette_ui::key_label("mod+o") })).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
            )
            // ▾ only on the Devices dock (Add Device, Import, Quick Connect): Open
            // Files has every way to open in its own dialog.
            .child(when(devices, move || {
                view()
                    .w(px(size::ROW_H))
                    .items_center()
                    .justify_center()
                    .border_l(px(1.0))
                    .border_color(rgb(pal::LINE.get()))
                    .cursor_pointer()
                    .bg(move || if open_menu.get() { rgb(pal::ACCENT_SOFT.get()) } else { no_ground() })
                    .hover_bg()
                    .label("More ways to open logs")
                    .element_ref(&more)
                    .test_id("open-more")
                    .on_press(move || {
                        // Quick Connect floats where the menu does: one at a time.
                        w.dev.quick.set(None);
                        open_menu.set(!open_menu.get());
                    })
                    .child(icon(ic::CHEV_DOWN, size::ICON_XS).text_color(rgb(pal::ACCENT.get())))
            })),
        )
        .child(when(devices, move || crate::devices::dock::add_menu(w, more)))
    };
    // The tree runs again only when what it shows changes, not on every Live batch.
    let tree = computed(move || tree_of(w));
    let body = dynamic(move || match left.get() {
        Some(LeftPanel::Devices) => crate::devices::dock::panel(w),
        Some(LeftPanel::Commands) => crate::commands::dock::panel(w),
        _ => spaces_tree(w, tree.get()),
    });
    view()
        .w(move || px(crate::bottom::dock_w(w, true)))
        .relative()
        .flex_none()
        .bg(rgb(pal::DOCK.get()))
        .border_r(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("left-dock")
        // The Commands dock has its own head (filter, + New command).
        .child(when(move || left.get() != Some(LeftPanel::Commands), head))
        .child(view().flex_1().child(body))
        .child(crate::bottom::dock_splitter(w, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_dropped_goes_where_its_middle_lands() {
        // "payments" with two files shown (78), then two one-file spaces.
        let hs = [78.0, 26.0, 26.0];
        assert_eq!(drop_index(&hs, 1, -60.0), 0, "up over payments");
        assert_eq!(drop_index(&hs, 1, -5.0), 1, "a little: stays");
        assert_eq!(drop_index(&hs, 0, 90.0), 1, "down onto the next");
        assert_eq!(drop_index(&hs, 0, 110.0), 2, "down past the last");
        assert_eq!(drop_index(&hs, 2, 500.0), 2);
        assert_eq!(drop_index(&hs, 2, -500.0), 0);
    }
}
