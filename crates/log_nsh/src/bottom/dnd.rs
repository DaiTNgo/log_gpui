//! Bottom View drop placement and the splitters (the Bottom View's top edge,
//! a side part's edge, the docks' inner edges).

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
/// What a splitter leaves: the log view above the Bottom View (with the bars
/// over it), the log view between the docks.
const ABOVE_KEEP_H: f32 = 220.0;
const BETWEEN_DOCKS_W: f32 = 360.0;

const MERGE_INSET: f32 = 24.0;

/// What a held splitter moves, and its size when it was taken (a side
/// part's: which, and whether it is on the left, where the splitter is its right edge).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Grab {
    Bottom(f32),
    Split(FpTab, f32, bool),
    /// The left dock (true) or the right one, and its width.
    Dock(bool, f32),
}

// ----- dragging groups ---------------------------------------------------------------

fn surface() -> (f32, f32) {
    let s = nsh_core::element::window();
    (s.width.0, s.height.0)
}

/// Measures a single element frame in window points.
fn measure_into(w: Ws, r: ElementRef, put: impl FnOnce(Option<Rect>) + 'static) {
    w.root.run(|| {
        spawn(async move {
            let m = r.measure().await;
            put(m.map(|m| Rect { x: m.page.x.0, y: m.page.y.0, w: m.frame.size.width.0, h: m.frame.size.height.0 }));
        })
    });
}

/// Measures a single element for `meas_gen`, updating `meas_ready` when the last
/// pending measurement of that generation completes.
fn measure_gen(w: Ws, r: ElementRef, meas_gen: u32, remaining: std::rc::Rc<std::cell::Cell<usize>>, put: impl FnOnce(Option<Rect>) + 'static) {
    w.root.run(|| {
        spawn(async move {
            let m = r.measure().await;
            if w.bottom.meas_gen.get_untracked() == meas_gen {
                put(m.map(|m| Rect { x: m.page.x.0, y: m.page.y.0, w: m.frame.size.width.0, h: m.frame.size.height.0 }));
                let rem = remaining.get().saturating_sub(1);
                remaining.set(rem);
                if rem == 0 {
                    w.bottom.meas_ready.set(meas_gen);
                }
            }
        })
    });
}

/// Measures where the Bottom View, its side parts, tab column, and tab-rail
/// group boxes are in the window, guarded by `meas_gen`.
pub(super) fn measure_view(w: Ws) {
    let b = w.bottom;
    let meas_gen = b.meas_gen.get_untracked().wrapping_add(1);
    b.meas_gen.set(meas_gen);
    measure_view_gen(w, meas_gen);
}

/// Locks `live_relayout` for one render frame (`16ms`) and then measures the
/// newly mounted elements so multi-step drags can swap/detach/merge repeatedly.
fn schedule_measure(w: Ws) {
    let b = w.bottom;
    let meas_gen = b.meas_gen.get_untracked().wrapping_add(1);
    b.meas_gen.set(meas_gen);
    set_timeout(std::time::Duration::from_millis(16), move || {
        if b.meas_gen.get_untracked() == meas_gen {
            measure_view_gen(w, meas_gen);
        }
    });
}

fn measure_view_gen(w: Ws, meas_gen: u32) {
    let b = w.bottom;
    if !w.focus_open.get_untracked() {
        b.part_at.set([None; 4]);
        b.group_at.set([None; 4]);
        b.center_at.set(None);
        b.shown_at.set(None);
        b.meas_ready.set(meas_gen);
        return;
    }
    let (left, right, center, tab_groups) = untracked(|| {
        let (left, right, center) = sides(w);
        let l = b.layout.get_untracked();
        let tab_groups: Vec<FpTab> = l.order.into_iter().filter(|&k| present(w, k) && l.place(k) == Place::Tab).collect();
        (left, right, center, tab_groups)
    });
    let side_groups: Vec<FpTab> = left.iter().copied().chain(right.iter().copied()).collect();
    if !center {
        b.center_at.set(None);
    }
    for k in KINDS {
        if !side_groups.contains(&k) {
            b.part_at.update(|a| a[idx(k)] = None);
        }
        if !tab_groups.contains(&k) {
            b.group_at.update(|a| a[idx(k)] = None);
        }
    }
    let total = 1 + left.len() + right.len() + usize::from(center) + tab_groups.len();
    let remaining = std::rc::Rc::new(std::cell::Cell::new(total));
    measure_gen(w, b.view_ref, meas_gen, remaining.clone(), move |r| b.shown_at.set(r));
    for k in left.into_iter().chain(right) {
        measure_gen(w, b.part_refs[idx(k)], meas_gen, remaining.clone(), move |r| b.part_at.update(|a| a[idx(k)] = r));
    }
    if center {
        measure_gen(w, b.center_ref, meas_gen, remaining.clone(), move |r| b.center_at.set(r));
    }
    for k in tab_groups {
        measure_gen(w, b.group_refs[idx(k)], meas_gen, remaining.clone(), move |r| b.group_at.update(|a| a[idx(k)] = r));
    }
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
        schedule_measure(w);
    });
}

fn bump_meas_gen_and_share(w: Ws) {
    let meas_gen = w.bottom.meas_gen.get_untracked().wrapping_add(1);
    w.bottom.meas_gen.set(meas_gen);
    share_widths(w);
}

/// Resolves one dropped group: reorders tab-rail groups, detaches to
/// Left/Right, swaps side columns, flips side columns around a sole Tab anchor,
/// and merges side columns back into Tab.
fn apply_drop_layout(w: Ws, k: FpTab, x: f32, y: f32) {
    let b = w.bottom;
    let Some(bv) = b.shown_at.get_untracked() else { return };
    if y < bv.y - 24.0 || y > bv.y + bv.h + 24.0 {
        return;
    }

    let rail_bottom = bv.y + size::BOTTOM_ROW_H + 16.0;
    let center_at = b.center_at.get_untracked();
    let part_at = b.part_at.get_untracked();
    let group_at = b.group_at.get_untracked();
    let in_rail = y <= rail_bottom && center_at.is_some_and(|c| x >= c.x - 24.0 && x <= c.x + c.w + 24.0);

    let l = b.layout.get_untracked();
    let k_place = l.place(k);
    let on_left: Vec<FpTab> = l.on(Place::Left).into_iter().filter(|&g| present(w, g)).collect();
    let on_right: Vec<FpTab> = l.on(Place::Right).into_iter().filter(|&g| present(w, g)).collect();
    let tab_groups: Vec<FpTab> = l.order.into_iter().filter(|&g| present(w, g) && l.place(g) == Place::Tab).collect();

    if k_place == Place::Tab {
        // Dragging a Tab group onto a side column's tab bar (`y <= rail_bottom`) merges that side column into Tab.
        if y <= rail_bottom {
            for &o in on_left.iter().chain(on_right.iter()) {
                if let Some(r) = part_at[idx(o)] {
                    if x >= r.x + 16.0 && x <= r.x + r.w - 16.0 {
                        let after = x < r.x + r.w * 0.5;
                        b.layout.update(|l| *l = l.merge_to_tab(o, Some((k, after))));
                        b.tab.set(k);
                        focus_part(w, k);
                        bump_meas_gen_and_share(w);
                        return;
                    }
                }
            }
        }
        if tab_groups.len() >= 2 && y > rail_bottom {
            // In the body (`y > rail_bottom`), dragging any Tab group splits Left or Right
            // based on which half of `center_at` (or `bv`) the pointer is in — no dead zone.
            let mid_split = center_at.map_or(bv.x + bv.w * 0.5, |c| c.x + c.w * 0.5);
            if x < mid_split {
                let target = on_left
                    .iter()
                    .find_map(|&o| part_at[idx(o)].filter(|r| x < r.x + r.w * 0.5).map(|_| (o, false)))
                    .or_else(|| on_left.last().map(|&last| (last, true)));
                b.layout.update(|l| *l = l.detach_to_side(k, Place::Left, target));
                focus_part(w, k);
                bump_meas_gen_and_share(w);
                return;
            } else {
                let target = on_right
                    .iter()
                    .rev()
                    .find_map(|&o| part_at[idx(o)].filter(|r| x >= r.x + r.w * 0.5).map(|_| (o, true)))
                    .or_else(|| on_right.first().map(|&first| (first, false)));
                b.layout.update(|l| *l = l.detach_to_side(k, Place::Right, target));
                focus_part(w, k);
                bump_meas_gen_and_share(w);
                return;
            }
        } else if tab_groups.len() == 1 {
            // Tab Anchor Invariant (in body): keep the sole Tab group in Place::Tab and flip the crossed side column.
            for &o in on_left.iter().rev() {
                if let Some(r) = part_at[idx(o)] {
                    if x < r.x + r.w * 0.5 {
                        b.layout.update(|l| *l = l.flip_side_for_anchor(o));
                        bump_meas_gen_and_share(w);
                        return;
                    }
                }
            }
            for &o in &on_right {
                if let Some(r) = part_at[idx(o)] {
                    if x > r.x + r.w * 0.5 {
                        b.layout.update(|l| *l = l.flip_side_for_anchor(o));
                        bump_meas_gen_and_share(w);
                        return;
                    }
                }
            }
        }

        // Swap order on the tab rail.
        if in_rail {
            if let Some(k_pos) = tab_groups.iter().position(|&g| g == k) {
                for (o_pos, &o) in tab_groups.iter().enumerate() {
                    if o == k {
                        continue;
                    }
                    let Some(r) = group_at[idx(o)] else { continue };
                    let o_mid_x = r.x + r.w * 0.5;
                    if (k_pos < o_pos && x > o_mid_x) || (k_pos > o_pos && x < o_mid_x) {
                        b.layout.update(|l| *l = l.swap_order(k, o));
                        if let Some(rk) = group_at[idx(k)] {
                            // Update `group_at` analytically so rapid multi-tab sorting stays instant without waiting for async measure.
                            let left_x = rk.x.min(r.x);
                            let (new_k_x, new_o_x) = if k_pos < o_pos {
                                (left_x + r.w + sp::MD, left_x)
                            } else {
                                (left_x, left_x + rk.w + sp::MD)
                            };
                            b.group_at.update(|a| {
                                a[idx(k)] = Some(Rect { x: new_k_x, ..rk });
                                a[idx(o)] = Some(Rect { x: new_o_x, ..r });
                            });
                        }
                        schedule_measure(w);
                        return;
                    }
                }
            }
        }
        return;
    }

    if k_place.is_side() {
        // Merge back to Tab via rail or deep inside the center column.
        if in_rail {
            let target = tab_groups
                .iter()
                .find_map(|&o| group_at[idx(o)].filter(|r| x < r.x + r.w * 0.5).map(|_| (o, false)))
                .or_else(|| tab_groups.last().map(|&last| (last, true)));
            b.layout.update(|l| *l = l.merge_to_tab(k, target));
            b.tab.set(k);
            focus_part(w, k);
            bump_meas_gen_and_share(w);
            return;
        }
        if y > rail_bottom {
            if let Some(c) = center_at {
                if x >= c.x + MERGE_INSET && x <= c.x + c.w - MERGE_INSET {
                    let target = if k_place == Place::Left {
                        tab_groups.first().map(|&first| (first, false))
                    } else {
                        tab_groups.last().map(|&last| (last, true))
                    };
                    b.layout.update(|l| *l = l.merge_to_tab(k, target));
                    b.tab.set(k);
                    focus_part(w, k);
                    bump_meas_gen_and_share(w);
                    return;
                }
            }
        }

        // When no Tab/Window center column exists and `k` is dragged onto another side column's header (`y <= bv.y + size::BOTTOM_ROW_H + 10.0`),
        // merge BOTH `o` and `k` into Place::Tab so the two split regions combine into one (never swap in the tab bar).
        if center_at.is_none() && y <= bv.y + size::BOTTOM_ROW_H + 10.0 {
            for o in on_left.iter().chain(on_right.iter()).copied().filter(|&o| o != k) {
                if let Some(r) = part_at[idx(o)] {
                    if x >= r.x + 8.0 && x <= r.x + r.w - 32.0 {
                        let after = x >= r.x + r.w * 0.5;
                        b.layout.update(|l| *l = l.merge_to_tab(o, None).merge_to_tab(k, Some((o, after))));
                        b.tab.set(k);
                        focus_part(w, k);
                        bump_meas_gen_and_share(w);
                        return;
                    }
                }
            }
            return;
        }

        // Swap with another side column when crossing its mid_x in the body.
        if y > bv.y + size::BOTTOM_ROW_H + 10.0 {
            let all_sides: Vec<FpTab> = on_left.into_iter().chain(on_right).collect();
            if let Some(k_pos) = all_sides.iter().position(|&g| g == k) {
                for &o in all_sides[k_pos + 1..].iter().rev() {
                    if let Some(r) = part_at[idx(o)] {
                        let o_mid_x = r.x + r.w * 0.5;
                        if x > o_mid_x {
                            b.layout.update(|l| *l = l.beside(k, o, true));
                            focus_part(w, k);
                            bump_meas_gen_and_share(w);
                            return;
                        }
                    }
                }
                for &o in &all_sides[..k_pos] {
                    if let Some(r) = part_at[idx(o)] {
                        let o_mid_x = r.x + r.w * 0.5;
                        if x < o_mid_x {
                            b.layout.update(|l| *l = l.beside(k, o, false));
                            focus_part(w, k);
                            bump_meas_gen_and_share(w);
                            return;
                        }
                    }
                }
            }
        }
    }
}

/// Commits the layout chosen by Native Shell's in-app drag and drop.  The
/// event position is relative to the Bottom View; the existing placement
/// solver deliberately works in window coordinates, where its measurements
/// live.
pub(super) fn drop_group(w: Ws, k: FpTab, x: f32, y: f32) {
    let Some(view) = w.bottom.shown_at.get_untracked() else { return };
    apply_drop_layout(w, k, view.x + x, view.y + y);
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

/// Touch handler on the Bottom View that records the part pressed in.
pub(super) fn bottom_touch(w: Ws, e: &TouchEvent) {
    let Some(p) = e.points.first() else { return };
    let (x, y) = (p.page.x.0, p.page.y.0);
    let b = w.bottom;
    match e.phase {
        TouchPhase::Start => {
            if let Some(c) = b.center_at.get_untracked() {
                if inside(c, x, y) {
                    focus_part(w, b.tab.get_untracked());
                }
            }
            let part_at = b.part_at.get_untracked();
            for k in KINDS {
                if let Some(r) = part_at[idx(k)] {
                    if inside(r, x, y) {
                        focus_part(w, k);
                    }
                }
            }
        }
        TouchPhase::Move | TouchPhase::End | TouchPhase::Cancel => {}
    }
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

/// While a splitter is held, keep its resize cursor over the whole window.
pub fn grab_cursor(w: Ws) -> impl IntoElement {
    when(move || w.bottom.grab.with(|g| g.is_some()), move || {
        let rows = w.bottom.grab.with_untracked(|g| matches!(g, Some((Grab::Bottom(_), ..))));
        let cursor = if rows { Cursor::RowResize } else { Cursor::ColResize };
        view().absolute().left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0)).cursor(cursor).test_id("grab-cursor")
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
