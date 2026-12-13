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
const ROW: f32 = 26.0;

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
            let moved = (y - sb.drag_from.get_untracked()).abs() >= 6.0;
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

/// The ⋯ of a hovered row: the same menu as a right-click.
fn more(w: Ws, key: (u64, Option<usize>), t: Target) -> impl IntoElement {
    let hover = w.sb.hover;
    when(move || hover.get() == Some(key), move || {
        view()
            .w(px(20.0))
            .h(px(18.0))
            .flex_none()
            .mr(px(6.0))
            .rounded(px(4.0))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal::HOVER.get())))
            .label("Log Space actions")
            .test_id(&format!("row-more-{}-{}", key.0, key.1.map_or("space".to_string(), |i| i.to_string())))
            .on_press(move || w.popup_actions(t))
            .child(ui("⋯").text_size(px(13.0)).text_color(rgb(pal::MUTED.get())))
    })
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

/// Where a local file is: this computer.
const THIS_MAC: &str = "This Mac";

/// The dot of a Live Log Space that is connected.

fn spaces_tree(w: Ws) -> View {
    let Ws { spaces, file, status, sb, .. } = w;
    let mut v = view().py(px(4.0)).test_id("sidebar");
    let all = spaces.get();
    let shown = file.with(|f| f.as_ref().map(|f| (f.id, f.part)));
    if all.is_empty() {
        let msg = status.get();
        let msg = if msg.is_empty() || msg == "No Log Space" { "No Log Spaces yet. Open files or drop them on the window; each open shows up here.".to_string() } else { msg };
        return v.child(text(msg).font_family(SANS).text_size(px(12.0)).line_height(px(18.0)).text_color(rgb(pal::FAINT.get())).px(px(14.0)).pt(px(10.0)).test_id("spaces-empty"));
    }
    let collapsed = sb.collapsed.get();
    let tabbed: Vec<u64> = w.tabs.with(|v| v.iter().map(|t| t.space).collect());
    for (place, e) in all.into_iter().enumerate() {
        let id = e.id;
        // No tab open: its name is fainter. A Live one connected: a green dot.
        let open_tab = tabbed.contains(&id);
        let connected = w.live.info.with(|m| m.get(&id).is_some_and(|i| i.files.iter().any(|f| f.live && f.lost.is_none())));
        // Its files as read, or (no tab reads it) as kept: name, where it is,
        // whether it was not found when read, and whether most of its lines
        // do not match the Log Space's Log Format.
        let files: Vec<(String, String, bool, bool)> = match &e.loaded {
            Some(sp) => sp.files.iter().map(|f| (f.name.clone(), f.path.display().to_string(), f.missing, f.mismatch)).collect(),
            None => e.sources.iter().enumerate().map(|(i, s)| (e.names.get(i).cloned().unwrap_or_default(), s.label(), false, false)).collect(),
        };
        let many = files.len() > 1;
        let open = !collapsed.contains(&id);
        let on = shown == Some((id, None));
        let live = crate::live::sidebar(w, id);
        let tooltip = match (files.as_slice(), &live) {
            (_, Some(l)) => l.tooltip.clone(),
            (fs, None) if e.kind == crate::saved::SpaceKind::Live => format!("Live Log Space · {} file{}", fs.len(), if fs.len() == 1 { "" } else { "s" }),
            ([one], None) => format!("{} · Static", one.1),
            (fs, None) => format!("Static Log Space · {} files · {}", fs.len(), common_dir(fs.iter().map(|f| std::path::Path::new(&f.1)))),
        };
        // The chevron is its own target: only it collapses or expands.
        let chevron = if many {
            view()
                .w(px(16.0))
                .h(px(16.0))
                .flex_none()
                .rounded(px(3.0))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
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
                .child(icon(if open { ic::CHEV_DOWN } else { ic::CHEV_RIGHT }, 10.0).text_color(rgb(pal::MUTED.get())))
        } else {
            view().w(px(16.0)).flex_none()
        };
        let one_missing = !many && files.first().is_some_and(|f| f.2);
        let mut row = row_of(if many { ic::STATIC } else { ic::FILE }, e.name.clone(), live.as_ref().map(|l| l.state.clone()).unwrap_or_default(), on, one_missing.then_some(id_missing(id, None)));
        if !open_tab {
            row = row.opacity(0.55);
        }
        if connected {
            row = row.child(view().test_id(&format!("space-{id}-connected")).child(dot(pal::OK_DOT.get(), 7.0)));
        }
        let row = row
            .flex_1()
            .min_w(px(0.0))
            .cursor_pointer()
            .test_id(&format!("space-{id}"))
            .tooltip(tip(tooltip))
            .on_press(move || {
                // The press a drag ends with opens nothing.
                if sb.dragged.get_untracked() {
                    sb.dragged.set(false);
                    return;
                }
                w.open_entry(id, None)
            })
            .on_touch(move |e: &TouchEvent| row_touch(w, id, e))
            .on_context_menu(move |_: &ContextMenuEvent| w.popup_actions(Target::Space(id)));
        // While a row is dragged, the place it would go shows: a line above (or below) that space.
        let line_at = move |below: bool| {
            view().absolute().left(px(6.0)).right(px(6.0)).h(px(2.0)).bg(rgb(pal::ACCENT.get())).top(px(if below { ROW - 2.0 } else { 0.0 })).test_id(&format!("space-drop-{id}"))
        };
        // Some(true): the dragged space comes from above, so it goes below this one.
        let target = move || drop_target(w).filter(|t| t.1 == place).map(|t| heights(w).iter().position(|h| h.0 == t.0).is_some_and(|from| from < place));
        let bg = if on { pal::SELECTED.get() } else { pal::DOCK.get() };
        let dragging = move || sb.drag.get().is_some_and(|d| d.0 == id && d.1.abs() >= 6.0);
        v = v.child(hovered(
            w,
            view()
                .h(px(ROW))
                .relative()
                .flex_row()
                .items_center()
                .pl(px(6.0))
                .bg(move || rgb(if dragging() { pal::HOVER.get() } else { bg }))
                .child(chevron)
                .child(row)
                .child(more(w, (id, None), Target::Space(id)))
                .child(when(move || target().is_some(), move || line_at(target().unwrap_or(false)))),
            (id, None),
        ));
        if many && open {
            for (i, (name, path, missing, mismatch)) in files.iter().enumerate() {
                let on = shown == Some((id, Some(i)));
                let file_row = view().h(px(26.0)).flex_row().items_center().pl(px(28.0)).bg(rgb(if on { pal::SELECTED.get() } else { pal::DOCK.get() })).child(
                        // A Live file is on its Device.
                        row_of(ic::FILE, name.clone(), live.as_ref().and_then(|l| l.devices.get(i).cloned()).unwrap_or_else(|| THIS_MAC.to_string()), on, missing.then(|| id_missing(id, Some(i))))
                            .flex_1()
                            .min_w(px(0.0))
                            .cursor_pointer()
                            .test_id(&format!("space-{id}-file-{i}"))
                            .tooltip(tip(match &live {
                                Some(_) => path.clone(),
                                None => format!("{path} · {THIS_MAC}"),
                            }))
                            .on_press(move || w.open_entry(id, Some(i)))
                            .on_context_menu(move |_: &ContextMenuEvent| w.popup_actions(Target::File(id, i))),
                    );
                // Most of its lines do not match the Log Space's Log Format (ADR-0022).
                let file_row = if *mismatch {
                    file_row.child(
                        view()
                            .flex_none()
                            .pr(px(4.0))
                            .label("Most lines of this file do not match the Log Space's Log Format")
                            .tooltip(tip("Most lines of this file do not match the Log Space's Log Format".to_string()))
                            .test_id(&format!("mismatch-{id}-{i}"))
                            .child(ui("⚠").text_size(px(11.0)).text_color(rgb(pal::WARN_TEXT.get()))),
                    )
                } else {
                    file_row
                };
                v = v.child(hovered(w, file_row.child(more(w, (id, Some(i)), Target::File(id, i))), (id, Some(i))));
            }
        }
    }
    v
}

/// The test id of the "Missing" label of a space's row (`file` None) or a file's.
fn id_missing(id: u64, file: Option<usize>) -> String {
    match file {
        Some(i) => format!("missing-{id}-{i}"),
        None => format!("missing-{id}"),
    }
}

/// A row's icon, name and the faint text after it; blue while it shows.
/// `missing` (its test id): the file was not found, "Missing" stands in
/// place of the faint text.
fn row_of(glyph: &'static str, name: String, sub: String, on: bool, missing: Option<String>) -> View {
    let sub = match missing {
        Some(tid) => ui("Missing").flex_1().truncate().text_size(px(11.0)).text_color(rgb(pal::ERROR.get())).test_id(&tid),
        None => ui(sub).flex_1().truncate().text_size(px(11.0)).text_color(rgb(pal::GHOST.get())),
    };
    view()
        .h(px(26.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .pl(px(4.0))
        .pr(px(8.0))
        .hover(|s| s.bg(rgb(pal::HOVER.get())))
        .child(icon(glyph, 14.0).text_color(rgb(if on { pal::ACCENT.get() } else { pal::MUTED.get() })))
        .child(ui(name).max_w(px(150.0)).truncate().text_color(rgb(if on { pal::ACCENT.get() } else { pal::FG.get() })).font_weight(FontWeight(if on { 600 } else { 400 })))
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
        view().flex_none().px(px(8.0)).pt(px(8.0)).pb(px(6.0)).border_b(px(1.0)).border_color(rgb(pal::LINE_SOFT.get())).child(
        view()
            .h(px(28.0))
            .flex_row()
            .rounded(px(6.0))
            .border_1()
            .border_color(rgb(pal::ACCENT_BORDER.get()))
            .bg(rgb(pal::BG.get()))
            .overflow_hidden()
            .child(
                view()
                    .flex_1()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .px(px(10.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(pal::HOVER.get())))
                    .test_id("open-files")
                    .on_press(move || {
                        if devices() {
                            crate::devices::add_device(w);
                        } else {
                            open_picker();
                        }
                    })
                    .child(ui("+").text_size(px(15.0)).text_color(rgb(pal::ACCENT.get())))
                    .child(ui(move || SharedString::from(if devices() { "Add Device" } else { "Open Files…" })).text_color(rgb(pal::ACCENT.get())).font_weight(FontWeight(500)))
                    .child(spacer())
                    .child(mono(move || SharedString::from(if devices() { "" } else { "⌘O" })).text_size(px(11.0)).text_color(rgb(pal::FAINT.get()))),
            )
            // ▾ only on the Devices dock (Add Device, Import, Quick Connect): Open
            // Files has every way to open in its own dialog.
            .child(when(devices, move || {
                view()
                    .w(px(26.0))
                    .items_center()
                    .justify_center()
                    .border_l(px(1.0))
                    .border_color(rgb(pal::LINE.get()))
                    .cursor_pointer()
                    .bg(move || if open_menu.get() { rgb(pal::ACCENT_SOFT.get()) } else { rgba(0) })
                    .hover(|s| s.bg(rgb(pal::HOVER.get())))
                    .label("More ways to open logs")
                    .element_ref(&more)
                    .test_id("open-more")
                    .on_press(move || {
                        // Quick Connect floats where the menu does: one at a time.
                        w.dev.quick.set(None);
                        open_menu.set(!open_menu.get());
                    })
                    .child(icon(ic::CHEV_DOWN, 10.0).text_color(rgb(pal::ACCENT.get())))
            })),
        )
        .child(when(devices, move || crate::devices::dock::add_menu(w, more)))
    };
    let body = dynamic(move || match left.get() {
        Some(LeftPanel::Devices) => crate::devices::dock::panel(w),
        Some(LeftPanel::Commands) => crate::commands::dock::panel(w),
        _ => spaces_tree(w),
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
