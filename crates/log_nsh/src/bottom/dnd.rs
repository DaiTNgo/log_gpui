//! Dragging a part's ⋮⋮ onto a place of the Bottom View, and the splitters
//! (the Bottom View's top edge, a side part's edge, the docks' inner edges).

use super::layout::*;
use super::*;
use crate::kit::*;
use nsh_core::{Cursor, TouchEvent, TouchPhase};

/// A frame in the window's points.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// The status bar under the Bottom View (hit geometry): the shared token.
const STATUS_H: f32 = size::SMALL_BAR_H;
/// A splitter's strip, wide enough to take, and the line in its middle that
/// shows under the pointer: one of a kind (no visible box of the scale).
const SPLITTER_W: f32 = 6.0;
const SPLITTER_LINE: f32 = 2.0;
/// The bar that says "beside this part" while a ⋮⋮ is dragged: one of a kind.
const BESIDE_BAR_W: f32 = 4.0;
/// What a splitter leaves: the log view above the Bottom View (with the bars
/// over it), the log view between the docks.
const ABOVE_KEEP_H: f32 = 220.0;
const BETWEEN_DOCKS_W: f32 = 360.0;

/// What a held splitter moves, and its size when it was taken (a side
/// part's: which, and whether it is on the left, where the splitter is its right edge).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Grab {
    Bottom(f32),
    Split(FpTab, f32, bool),
    /// The left dock (true) or the right one, and its width.
    Dock(bool, f32),
}

// ----- dragging ⋮⋮ ------------------------------------------------------------------

fn surface() -> (f32, f32) {
    let s = nsh_core::element::window();
    (s.width.0, s.height.0)
}

/// Measures, for the drop places of a drag, a frame in the window into `at`.
fn measure_into(w: Ws, r: ElementRef, put: impl FnOnce(Option<Rect>) + 'static) {
    w.root.run(|| {
        spawn(async move {
            let m = r.measure().await;
            put(m.map(|m| Rect { x: m.page.x.0, y: m.page.y.0, w: m.frame.size.width.0, h: m.frame.size.height.0 }));
        })
    });
}

/// Measures where the Bottom View, its parts on a side and its tab row's column are in the window.
fn measure_view(w: Ws) {
    let b = w.bottom;
    b.part_at.set([None; 4]);
    b.center_at.set(None);
    if !w.focus_open.get_untracked() {
        b.shown_at.set(None);
        return;
    }
    measure_into(w, b.view_ref, move |r| b.shown_at.set(r));
    let (left, right, center) = untracked(|| sides(w));
    for k in left.into_iter().chain(right) {
        measure_into(w, b.part_refs[idx(k)], move |r| b.part_at.update(|a| a[idx(k)] = r));
    }
    if center {
        measure_into(w, b.center_ref, move |r| b.center_at.set(r));
    }
}

/// Where a held ⋮⋮ would put its part: a place, or next to another part on
/// a side (just left of it, or right of it when `true`).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    To(Place),
    Beside(FpTab, bool),
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

/// The Bottom View in the window: where it was measured, if it shows; else
/// where it would open (above the status bar, left of the right dock).
fn view_rect(w: Ws) -> Rect {
    match w.bottom.shown_at.get().filter(|_| w.focus_open.get()) {
        Some(b) => b,
        None => {
            let (ww, wh) = surface();
            let h = w.bottom.layout.with(|l| l.bottom_h);
            let right = ww - if w.side.get() { w.bottom.layout.with(|l| l.right_w) } else { 0.0 };
            Rect { x: 0.0, y: wh - STATUS_H - h, w: right, h }
        }
    }
}

/// Where part `k`, held by its ⋮⋮, can be dropped, the first that holds the
/// pointer winning: Left and Right (a strip at the edge, a fifth of the
/// Bottom View, while no other part is on that side), each half of every
/// other part on a side (left of it, right of it), and the tab row's column
/// (Tab). Not measured yet: the three strips Left, Tab, Right.
fn targets(w: Ws, k: FpTab) -> Vec<(Target, Rect)> {
    let b = view_rect(w);
    let strip = SPLIT_W.min(b.w / 5.0).max(0.0);
    let left = Rect { w: strip, ..b };
    let right = Rect { x: b.x + b.w - strip, w: strip, ..b };
    let parts = w.bottom.part_at.get();
    let center = w.bottom.center_at.get();
    if parts.iter().all(Option::is_none) && center.is_none() {
        return vec![(Target::To(Place::Left), left), (Target::To(Place::Tab), Rect { x: b.x + strip, w: (b.w - 2.0 * strip).max(0.0), ..b }), (Target::To(Place::Right), right)];
    }
    let (on_left, on_right, _) = sides(w);
    let mut v = Vec::new();
    if on_left.iter().all(|&o| o == k) {
        v.push((Target::To(Place::Left), left));
    }
    if on_right.iter().all(|&o| o == k) {
        v.push((Target::To(Place::Right), right));
    }
    for o in on_left.into_iter().chain(on_right).filter(|&o| o != k) {
        if let Some(r) = parts[idx(o)] {
            let half = r.w / 2.0;
            v.push((Target::Beside(o, false), Rect { w: half, ..r }));
            v.push((Target::Beside(o, true), Rect { x: r.x + half, w: r.w - half, ..r }));
        }
    }
    if let Some(r) = center {
        v.push((Target::To(Place::Tab), r));
    }
    v
}

fn target_at(w: Ws, k: FpTab, x: f32, y: f32) -> Option<Target> {
    targets(w, k).into_iter().find(|&(_, r)| inside(r, x, y)).map(|t| t.0)
}

/// Every part on a side and the tab row's column get an equal share of the
/// Bottom View's width (a part arriving on a side; a double click on a
/// splitter). Measured, else where it would open.
pub fn share_widths(w: Ws) {
    let guess = untracked(|| view_rect(w)).w;
    measure_into(w, w.bottom.view_ref, move |r| {
        let total = r.map_or(guess, |r| r.w);
        let (left, right, center) = untracked(|| sides(w));
        let all: Vec<FpTab> = left.into_iter().chain(right).collect();
        w.bottom.layout.update(|l| *l = l.shared(total, &all, center));
    });
}

/// Part `k` dropped on `t`.
fn drop_on(w: Ws, k: FpTab, t: Target) {
    match t {
        Target::To(p) => move_to(w, k, p),
        Target::Beside(o, after) => {
            let was_side = place(w, k).is_side();
            w.bottom.layout.update(|l| *l = l.beside(k, o, after));
            w.focus_open.set(true);
            focus_part(w, k);
            if !was_side {
                share_widths(w);
            }
            if k == FpTab::Terminal {
                crate::terminal::show(w);
            }
        }
    }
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
            if let Some(t) = untracked(|| target_at(w, k, x, y)) {
                drop_on(w, k, t);
            }
        }
        TouchPhase::Cancel => d.set(None),
    }
}

/// ⋮⋮ of a part on a side: drag it onto another place of the Bottom View,
/// or beside another part on a side to put it there.
pub(super) fn grip(w: Ws, k: FpTab) -> View {
    view()
        .w(px(size::ICON))
        .h(px(size::BTN_SM))
        .items_center()
        .justify_center()
        .cursor(Cursor::Grab)
        .label("Drag to move it")
        .test_id(&format!("{}-grip", id_of(k)))
        .on_touch(move |e: &TouchEvent| grip_touch(w, k, e))
        .child(icon(ic::GRIP, size::ICON_SM).text_color(rgb(pal::GHOST.get())))
}

/// While a ⋮⋮ is held: the places light up (the one under the pointer
/// more); over another part on a side, a bar on the edge it would go to;
/// the words say what a drop there does.
pub fn drop_hint(w: Ws) -> impl IntoElement {
    when(move || w.bottom.drag.get().is_some(), move || {
        let mut v = view().absolute().left(px(0.0)).top(px(0.0)).right(px(0.0)).bottom(px(0.0)).test_id("panel-drop");
        // Memos: the pointer moves many times a second, but the part held and the
        // place under it change rarely; the regions below run on those changes
        // and `target_at` runs once per move instead of once per reader.
        let now = computed(move || w.bottom.drag.get().and_then(|(k, x, y)| target_at(w, k, x, y)));
        let held = computed(move || w.bottom.drag.get().map(|(k, ..)| k));
        // The places, drawn anew as they are measured.
        v = v.child(dynamic(move || {
            let Some(k) = held.get() else { return view() };
            let ts = targets(w, k);
            untracked(|| {
                let mut z = view().absolute().left(px(0.0)).top(px(0.0)).right(px(0.0)).bottom(px(0.0));
                for (t, r) in ts {
                    let Target::To(p) = t else { continue };
                    let over = move || now.get() == Some(t);
                    let label = match p {
                        Place::Left => "Left",
                        Place::Right => "Right",
                        _ => "Tab in the Bottom View",
                    };
                    z = z.child(
                        view()
                            .absolute()
                            .left(px(r.x))
                            .top(px(r.y))
                            .w(px(r.w))
                            .h(px(r.h))
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::MD))
                            .border(px(sp::XXS))
                            .border_color(move || rgb(if over() { pal::ACCENT.get() } else { pal::ACCENT_RING.get() }))
                            .bg(move || if over() { rgba(pal::accent_a(0x29)) } else { rgba(pal::accent_a(0x0F)) })
                            .test_id(&format!("panel-drop-{}", p.key()))
                            .child(ui(label).text_color(rgb(pal::ACCENT.get())).font_weight(font::weight::semibold())),
                    );
                }
                z
            })
        }));
        // Over another part on a side: a bar on the edge the part would go to.
        v = v.child(dynamic(move || {
            let bar = match now.get() {
                Some(Target::Beside(o, after)) => w.bottom.part_at.get()[idx(o)].map(|r| (r, after)),
                _ => None,
            };
            untracked(|| match bar {
                Some((r, after)) => view()
                    .absolute()
                    .left(px(if after { r.x + r.w - BESIDE_BAR_W / 2.0 } else { r.x - BESIDE_BAR_W / 2.0 }))
                    .top(px(r.y))
                    .w(px(BESIDE_BAR_W))
                    .h(px(r.h))
                    .rounded(px(radius::XS))
                    .bg(rgb(pal::ACCENT.get()))
                    .test_id("panel-drop-beside"),
                None => view(),
            })
        }));
        v.child(
            ui(move || {
                SharedString::from(match w.bottom.drag.get() {
                    Some((k, ..)) => match now.get() {
                        None => format!("Drop on a lit place to move the {}", name_of(k)),
                        Some(Target::Beside(o, after)) => format!("Put the {} {} of {}", name_of(k), if after { "right" } else { "left" }, name_of(o)),
                        Some(Target::To(_)) => format!("Moving the {}", name_of(k)),
                    },
                    None => String::new(),
                })
            })
            .absolute()
            .left(move || px(w.bottom.drag.get().map_or(0.0, |d| d.1 + 14.0)))
            .top(move || px(w.bottom.drag.get().map_or(0.0, |d| d.2 + 10.0)))
            .px(px(sp::MD))
            .py(px(sp::TINY))
            .rounded(px(radius::MD))
            .bg(rgb(pal::FG.get()))
            .text_color(rgb(pal::BG.get()))
            .text_size(px(font::SM)),
        )
    })
}

// ----- splitters ----------------------------------------------------------------------

fn grab_touch(w: Ws, start: Grab, e: &TouchEvent) {
    let Some(p) = e.points.first() else { return };
    let (x, y) = (p.page.x.0, p.page.y.0);
    let g = w.bottom.grab;
    match e.phase {
        TouchPhase::Start => {
            g.set(Some((start, x, y)));
            w.bottom.room.set(untracked(|| room(w, start)));
            if let Grab::Split(k, ..) = start {
                fit_split(w, k);
            }
        }
        TouchPhase::Move => {
            let Some((what, x0, y0)) = g.get_untracked() else { return };
            let (dx, dy) = (x - x0, y - y0);
            let (lo, hi) = w.bottom.room.get_untracked();
            w.bottom.layout.update(|l| match what {
                Grab::Bottom(h) => l.bottom_h = (h - dy).clamp(lo, hi),
                Grab::Split(k, sw, left) => l.widths[idx(k)] = (if left { sw + dx } else { sw - dx }).clamp(lo, hi),
                Grab::Dock(true, dw) => l.left_w = (dw + dx).clamp(lo, hi),
                Grab::Dock(false, dw) => l.right_w = (dw - dx).clamp(lo, hi),
            });
        }
        TouchPhase::End | TouchPhase::Cancel => g.set(None),
    }
}

/// How small and how big what `g` moves may be, from the window: the log
/// view keeps some room above the Bottom View and between the docks. A
/// part on a side gets its room once measured (`fit_split`).
fn room(w: Ws, g: Grab) -> (f32, f32) {
    let (ww, wh) = surface();
    let l = w.bottom.layout.get_untracked();
    let (lo, hi) = match g {
        Grab::Bottom(_) => (MIN_BOTTOM_H, (wh - STATUS_H - ABOVE_KEEP_H).min(MAX_BOTTOM_H)),
        Grab::Split(k, ..) => (min_width(k), MAX_SPLIT_W),
        Grab::Dock(true, _) => (MIN_LEFT_DOCK_W, (ww - BETWEEN_DOCKS_W - if w.side.get_untracked() { l.right_w } else { 0.0 }).min(MAX_LEFT_DOCK_W)),
        Grab::Dock(false, _) => (MIN_RIGHT_DOCK_W, (ww - BETWEEN_DOCKS_W - if w.left.get_untracked().is_some() { l.left_w } else { 0.0 }).min(MAX_RIGHT_DOCK_W)),
    };
    (lo, hi.max(lo))
}

/// The widest a part on a side may be: the Bottom View less the other parts
/// (as wide as they show) and what must stay beside them.
pub fn split_max(view_w: f32, others: f32, keep: f32, min: f32) -> f32 {
    (view_w - others - keep).max(min)
}

/// Part `k` on a side is taken by its splitter: every part on a side is
/// measured and kept as wide as it shows (none is squeezed by the row, so
/// the edge stays under the pointer), and `k` gets the room the others and
/// the tab row's column leave.
fn fit_split(w: Ws, k: FpTab) {
    let b = w.bottom;
    let (left, right, center) = untracked(|| sides(w));
    let parts: Vec<FpTab> = left.into_iter().chain(right).collect();
    // With no tab row, the last part fills the rest: it keeps its least width.
    let fill = if center { None } else { parts.last().copied() };
    // What stays beside them: the tab row's column, as wide as its open tab needs, or that last part.
    let keep = min_width(fill.unwrap_or_else(|| w.bottom.tab.get_untracked()));
    w.root.run(|| {
        spawn(async move {
            let Some(v) = b.view_ref.measure().await else { return };
            let mut got = Vec::new();
            for &o in &parts {
                let Some(m) = b.part_refs[idx(o)].measure().await else { return };
                got.push((o, m.frame.size.width.0));
            }
            let Some((Grab::Split(_, _, left), x0, y0)) = b.grab.get_untracked() else { return };
            let others: f32 = got.iter().filter(|&&(o, _)| o != k && Some(o) != fill).map(|x| x.1).sum();
            let lo = min_width(k);
            let hi = split_max(v.frame.size.width.0, others, keep, lo);
            let now = got.iter().find(|x| x.0 == k).map_or(lo, |x| x.1).clamp(lo, hi);
            b.layout.update(|l| {
                for &(o, ow) in &got {
                    if Some(o) != fill {
                        l.widths[idx(o)] = ow.max(min_width(o));
                    }
                }
                l.widths[idx(k)] = now;
            });
            b.room.set((lo, hi));
            b.grab.set(Some((Grab::Split(k, now, left), x0, y0)));
        })
    });
}

/// Whether the splitter that moves what `is` matches is held.
fn held(w: Ws, is: impl Fn(Grab) -> bool) -> bool {
    w.bottom.grab.with(|g| g.is_some_and(|(what, ..)| is(what)))
}

/// A splitter: a strip wide enough to take, with a thin line in its middle
/// that shows under the pointer and while held; `start` is what it moves,
/// taken when it is pressed.
pub(super) fn splitter(w: Ws, rows: bool, label: &'static str, id: &str, start: impl Fn() -> Grab + 'static, is: impl Fn(Grab) -> bool + 'static) -> View {
    let hover = signal(false);
    let v = view().absolute().cursor(if rows { Cursor::RowResize } else { Cursor::ColResize });
    let v = if rows { v.left(px(0.0)).right(px(0.0)).h(px(SPLITTER_W)) } else { v.top(px(0.0)).bottom(px(0.0)).w(px(SPLITTER_W)) };
    let inset = (SPLITTER_W - SPLITTER_LINE) / 2.0;
    let line = view().absolute().bg(move || if hover.get() || held(w, &is) { rgb(pal::ACCENT.get()) } else { rgba(0) });
    let line = if rows { line.left(px(0.0)).right(px(0.0)).top(px(inset)).h(px(SPLITTER_LINE)) } else { line.top(px(0.0)).bottom(px(0.0)).left(px(inset)).w(px(SPLITTER_LINE)) };
    v.label(label)
        .test_id(id)
        .on_mouse_enter(move |_: &MouseEvent| hover.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hover.set(false))
        .on_touch(move |e: &TouchEvent| grab_touch(w, start(), e))
        .child(line)
}

/// While a splitter is held, its resize pointer over the whole window (the
/// pointer runs ahead of the edge, off the splitter).
pub fn grab_cursor(w: Ws) -> impl IntoElement {
    when(move || w.bottom.grab.with(|g| g.is_some()), move || {
        let rows = w.bottom.grab.with_untracked(|g| matches!(g, Some((Grab::Bottom(_), ..))));
        view().absolute().left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0)).cursor(if rows { Cursor::RowResize } else { Cursor::ColResize }).test_id("grab-cursor")
    })
}

/// The splitter on the inner edge of the left dock (`left`) or the right one.
pub fn dock_splitter(w: Ws, left: bool) -> View {
    let (label, id) = if left { ("Drag to resize the left dock", "left-dock-splitter") } else { ("Drag to resize the right dock", "right-dock-splitter") };
    let s = splitter(w, false, label, id, move || Grab::Dock(left, w.bottom.layout.with_untracked(|l| if left { l.left_w } else { l.right_w })), move |g| matches!(g, Grab::Dock(l, _) if l == left));
    if left { s.right(px(-SPLITTER_W / 2.0)) } else { s.left(px(-SPLITTER_W / 2.0)) }
}

/// The width of the left dock (`left`) or the right one.
pub fn dock_w(w: Ws, left: bool) -> f32 {
    w.bottom.layout.with(|l| if left { l.left_w } else { l.right_w })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_on_a_side_grows_only_into_the_room_left() {
        // 1200 wide, another part 400 wide, the tab row keeps the Focus Tab's 360: up to 440.
        assert_eq!(split_max(1200.0, 400.0, min_width(FpTab::Focus), 260.0), 440.0);
        // No room left: it stays at its least width.
        assert_eq!(split_max(700.0, 600.0, min_width(FpTab::Focus), 260.0), 260.0);
    }
}
