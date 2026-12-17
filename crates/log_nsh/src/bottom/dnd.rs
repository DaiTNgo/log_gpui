//! Bottom View drop placement and the splitters (the Bottom View's top edge,
//! a side part's edge, the docks' inner edges).
//!
//! A group's place icon is dragged with Native Shell's drag and drop. Native
//! Shell ends a drag when its source is taken out of the tree, and the Bottom
//! View builds its parts again whenever the layout changes, so nothing in the
//! layout changes while dragging: `decide` (one pure solver) weighs where the
//! pointer is, `drag_over` shows its plan (the tab row's boxes slid, or the
//! "Move here" overlay) and `drop_group` weighs the drop point again and
//! applies that plan.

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

/// Measures the Bottom View again one render frame (`16ms`) after a layout
/// change, once the newly mounted elements are laid out.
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

// ----- dropping a group ---------------------------------------------------------------

/// How far into the tab row's column, from its left or right edge, a group
/// of the tab row is dropped to go to that side: the rest of the column's
/// body is a dead zone (a drop there changes nothing, nothing is shown).
pub fn edge_band(column_w: f32) -> f32 {
    EDGE_MIN.max(column_w * EDGE_SHARE)
}
const EDGE_MIN: f32 = 80.0;
const EDGE_SHARE: f32 = 0.25;
/// The gap between two boxes of the tab row (`strip`'s).
const RAIL_GAP: f32 = sp::MD;

/// What a drop is weighed against: the Bottom View's measured frames (in
/// window points) and its layout, taken when the drag moves or drops.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DropGeom {
    pub shown: Rect,
    pub center: Option<Rect>,
    pub parts: [Option<Rect>; 4],
    pub groups: [Option<Rect>; 4],
    pub layout: Layout,
    pub present: [bool; 4],
}

/// What a drop at a point does: the layout it leaves, the group it opens
/// and the part it focuses, whether the widths are shared again, the frame
/// the overlay covers while the drag is there (None on the tab row, where
/// the boxes slide instead), and for a tab row reorder the slot the dragged
/// group takes among the tab row's groups.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DropPlan {
    pub layout: Layout,
    pub open: Option<FpTab>,
    pub focus: Option<FpTab>,
    pub share: bool,
    pub zone: Option<Rect>,
    pub slot: Option<usize>,
}

/// A plan that shares the widths again and shows `zone`.
fn made(layout: Layout, open: Option<FpTab>, focus: Option<FpTab>, zone: Rect) -> Option<DropPlan> {
    Some(DropPlan { layout, open, focus, share: true, zone: Some(zone), slot: None })
}

/// What dropping group `k` at (`x`, `y`) in the window does, or None when
/// it changes nothing: the same solver for the preview while dragging and
/// for the drop, so what is shown is what is done.
pub fn decide(k: FpTab, x: f32, y: f32, g: &DropGeom) -> Option<DropPlan> {
    weigh(k, x, y, g).filter(|p| p.layout != g.layout)
}

fn weigh(k: FpTab, x: f32, y: f32, g: &DropGeom) -> Option<DropPlan> {
    let bv = g.shown;
    if y < bv.y - 24.0 || y > bv.y + bv.h + 24.0 || x < bv.x - 24.0 || x > bv.x + bv.w + 24.0 {
        return None;
    }
    let l = g.layout;
    let here = |o: FpTab| g.present[idx(o)];
    let part = |o: FpTab| g.parts[idx(o)];
    let rail_bottom = bv.y + size::BOTTOM_ROW_H + 16.0;
    let in_rail = y <= rail_bottom && g.center.is_some_and(|c| x >= c.x - 24.0 && x <= c.x + c.w + 24.0);
    let on_left: Vec<FpTab> = l.on(Place::Left).into_iter().filter(|&o| here(o)).collect();
    let on_right: Vec<FpTab> = l.on(Place::Right).into_iter().filter(|&o| here(o)).collect();
    let tab_groups: Vec<FpTab> = l.order.into_iter().filter(|&o| here(o) && l.place(o) == Place::Tab).collect();
    let k_place = l.place(k);

    if k_place == Place::Tab {
        // Onto a side column's tab bar: that column merges into the tab row beside `k`.
        if y <= rail_bottom {
            for &o in on_left.iter().chain(on_right.iter()) {
                if let Some(r) = part(o) {
                    if x >= r.x + 16.0 && x <= r.x + r.w - 16.0 {
                        let after = x < r.x + r.w * 0.5;
                        return made(l.merge_to_tab(o, Some((k, after))), Some(k), Some(k), r);
                    }
                }
            }
        }
        if tab_groups.len() >= 2 && y > rail_bottom {
            // In the body, only the bands along the tab row column's edges split it off;
            // its middle is a dead zone.
            let c = g.center.unwrap_or(bv);
            let band = edge_band(c.w);
            if x < c.x + band {
                let target = on_left
                    .iter()
                    .find_map(|&o| part(o).filter(|r| x < r.x + r.w * 0.5).map(|_| (o, false)))
                    .or_else(|| on_left.last().map(|&last| (last, true)));
                return made(l.detach_to_side(k, Place::Left, target), None, Some(k), Rect { w: c.w * 0.5, ..c });
            }
            if x > c.x + c.w - band {
                let target = on_right
                    .iter()
                    .rev()
                    .find_map(|&o| part(o).filter(|r| x >= r.x + r.w * 0.5).map(|_| (o, true)))
                    .or_else(|| on_right.first().map(|&first| (first, false)));
                return made(l.detach_to_side(k, Place::Right, target), None, Some(k), Rect { x: c.x + c.w * 0.5, w: c.w * 0.5, ..c });
            }
            return None;
        } else if tab_groups.len() == 1 {
            // Tab Anchor Invariant: the sole Tab group stays a tab; the side column crossed flips over.
            for &o in on_left.iter().rev() {
                if let Some(r) = part(o) {
                    if x < r.x + r.w * 0.5 {
                        return made(l.flip_side_for_anchor(o), None, None, r);
                    }
                }
            }
            for &o in &on_right {
                if let Some(r) = part(o) {
                    if x > r.x + r.w * 0.5 {
                        return made(l.flip_side_for_anchor(o), None, None, r);
                    }
                }
            }
        }
        // Along the tab row: `k` goes after every other box whose middle the pointer passed.
        if in_rail && tab_groups.contains(&k) {
            let others: Vec<FpTab> = tab_groups.iter().copied().filter(|&o| o != k).collect();
            let mut slot: usize = 0;
            for &o in &others {
                let r = g.groups[idx(o)]?;
                if x > r.x + r.w * 0.5 {
                    slot += 1;
                }
            }
            // Right after the box before its slot (else before the first), so a
            // group that is not a tab between them keeps its place in `order`.
            let layout = match slot.checked_sub(1).and_then(|i| others.get(i)) {
                Some(&o) => l.move_in_order(k, o, true),
                None => l.move_in_order(k, *others.first()?, false),
            };
            return Some(DropPlan { layout, open: None, focus: None, share: false, zone: None, slot: Some(slot) });
        }
        return None;
    }

    if k_place.is_side() {
        // Into the tab row, or deep in the tab row column's body: back to a tab.
        if in_rail {
            let target = tab_groups
                .iter()
                .find_map(|&o| g.groups[idx(o)].filter(|r| x < r.x + r.w * 0.5).map(|_| (o, false)))
                .or_else(|| tab_groups.last().map(|&last| (last, true)));
            return made(l.merge_to_tab(k, target), Some(k), Some(k), g.center.unwrap_or(bv));
        }
        if y > rail_bottom {
            if let Some(c) = g.center {
                if x >= c.x + MERGE_INSET && x <= c.x + c.w - MERGE_INSET {
                    let target = if k_place == Place::Left { tab_groups.first().map(|&first| (first, false)) } else { tab_groups.last().map(|&last| (last, true)) };
                    return made(l.merge_to_tab(k, target), Some(k), Some(k), c);
                }
            }
        }
        // No tab row column: onto another side column's bar, both become tabs (never a swap in the bar).
        if g.center.is_none() && y <= bv.y + size::BOTTOM_ROW_H + 10.0 {
            for o in on_left.iter().chain(on_right.iter()).copied().filter(|&o| o != k) {
                if let Some(r) = part(o) {
                    if x >= r.x + 8.0 && x <= r.x + r.w - 32.0 {
                        let after = x >= r.x + r.w * 0.5;
                        return made(l.merge_to_tab(o, None).merge_to_tab(k, Some((o, after))), Some(k), Some(k), r);
                    }
                }
            }
            return None;
        }
        // In the body, past the middle of another side column: beside it.
        if y > bv.y + size::BOTTOM_ROW_H + 10.0 {
            let all_sides: Vec<FpTab> = on_left.into_iter().chain(on_right).collect();
            if let Some(k_pos) = all_sides.iter().position(|&o| o == k) {
                for &o in all_sides[k_pos + 1..].iter().rev() {
                    if let Some(r) = part(o) {
                        if x > r.x + r.w * 0.5 {
                            return made(l.beside(k, o, true), None, Some(k), r);
                        }
                    }
                }
                for &o in &all_sides[..k_pos] {
                    if let Some(r) = part(o) {
                        if x < r.x + r.w * 0.5 {
                            return made(l.beside(k, o, false), None, Some(k), r);
                        }
                    }
                }
            }
        }
    }
    None
}

/// How far each box of the tab row slides to show `k` at `slot` among the
/// tab row's groups: the boxes laid out again in the new order from where
/// the first one starts, each as wide as it is now.
pub fn rail_offsets(g: &DropGeom, k: FpTab, slot: usize) -> [f32; 4] {
    let l = g.layout;
    let row: Vec<(FpTab, Rect)> = l
        .order
        .into_iter()
        .filter(|&o| g.present[idx(o)] && l.place(o) == Place::Tab)
        .filter_map(|o| g.groups[idx(o)].map(|r| (o, r)))
        .collect();
    let mut dx = [0.0; 4];
    let Some(&(_, kr)) = row.iter().find(|(o, _)| *o == k) else { return dx };
    let Some(mut x) = row.iter().map(|(_, r)| r.x).reduce(f32::min) else { return dx };
    let mut next: Vec<(FpTab, Rect)> = row.iter().copied().filter(|(o, _)| *o != k).collect();
    next.insert(slot.min(next.len()), (k, kr));
    for (o, r) in next {
        dx[idx(o)] = x - r.x;
        x += r.w + RAIL_GAP;
    }
    dx
}

/// The Bottom View as a drop is weighed against it, None while it is not measured.
fn geom(w: Ws) -> Option<DropGeom> {
    let b = w.bottom;
    let shown = b.shown_at.get_untracked()?;
    Some(DropGeom {
        shown,
        center: b.center_at.get_untracked(),
        parts: b.part_at.get_untracked(),
        groups: b.group_at.get_untracked(),
        layout: b.layout.get_untracked(),
        present: untracked(|| KINDS.map(|k| present(w, k))),
    })
}

/// Does what `p` says.
fn apply(w: Ws, p: DropPlan) {
    let b = w.bottom;
    b.layout.set(p.layout);
    if let Some(t) = p.open {
        b.tab.set(t);
    }
    if let Some(f) = p.focus {
        focus_part(w, f);
    }
    if p.share { bump_meas_gen_and_share(w) } else { schedule_measure(w) }
}

/// Nothing previewed: no overlay, the tab row's boxes where they are, no group dimmed.
fn clear_preview(w: Ws) {
    let b = w.bottom;
    if b.plan.get_untracked().is_some() {
        b.plan.set(None);
    }
    if b.rail_dx.get_untracked() != [0.0; 4] {
        b.rail_dx.set([0.0; 4]);
    }
    if b.dragged.get_untracked().is_some() {
        b.dragged.set(None);
    }
}

/// The drag of group `k` is over the Bottom View at (`x`, `y`), relative to
/// it: shows where a drop there would put it (the overlay, or the tab row's
/// boxes slid), and changes nothing else. Signals are set only when what
/// they hold changes, as this runs at every move and every frame's tick.
pub(super) fn drag_over(w: Ws, k: FpTab, x: f32, y: f32) {
    let b = w.bottom;
    if b.dragged.get_untracked() != Some(k) {
        b.dragged.set(Some(k));
    }
    let Some(g) = geom(w) else { return };
    let plan = decide(k, g.shown.x + x, g.shown.y + y, &g);
    if b.plan.get_untracked() == plan {
        return;
    }
    b.plan.set(plan);
    let dx = match plan {
        Some(DropPlan { slot: Some(s), .. }) => rail_offsets(&g, k, s),
        _ => [0.0; 4],
    };
    if b.rail_dx.get_untracked() != dx {
        b.rail_dx.set(dx);
    }
}

/// The drag left the Bottom View, or ended without a drop (Escape, the
/// system cancelling it): the preview goes, the layout stays.
pub(super) fn drag_left(w: Ws) {
    clear_preview(w);
}

/// Commits the drop of group `k` at (`x`, `y`), relative to the Bottom View:
/// weighed again where it is let go (never a stale preview), then the preview goes.
pub(super) fn drop_group(w: Ws, k: FpTab, x: f32, y: f32) {
    let plan = geom(w).and_then(|g| decide(k, g.shown.x + x, g.shown.y + y, &g));
    clear_preview(w);
    if let Some(p) = plan {
        apply(w, p);
    }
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

    const fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    const VIEW: Rect = r(0.0, 500.0, 1000.0, 300.0);
    const FP_BOX: Rect = r(10.0, 505.0, 200.0, 30.0);
    const BM_BOX: Rect = r(218.0, 505.0, 150.0, 30.0);
    const INSP_BOX: Rect = r(376.0, 505.0, 120.0, 30.0);

    /// Every group a tab (no Terminal on a static file), the tab row column the whole Bottom View.
    fn all_tabs() -> DropGeom {
        DropGeom {
            shown: VIEW,
            center: Some(VIEW),
            parts: [None; 4],
            groups: [Some(FP_BOX), Some(BM_BOX), None, Some(INSP_BOX)],
            layout: Layout::default(),
            present: [true, true, false, true],
        }
    }

    /// The Inspector on the Right beside the tab row column.
    fn insp_right() -> DropGeom {
        let mut g = all_tabs();
        g.layout = g.layout.moved(FpTab::Inspector, Place::Right);
        g.center = Some(r(0.0, 500.0, 600.0, 300.0));
        g.parts[idx(FpTab::Inspector)] = Some(r(608.0, 500.0, 392.0, 300.0));
        g.groups[idx(FpTab::Inspector)] = None;
        g
    }

    #[test]
    fn the_edge_bands_grow_with_the_column() {
        assert_eq!(edge_band(1000.0), 250.0);
        assert_eq!(edge_band(200.0), 80.0);
    }

    #[test]
    fn along_the_tab_row_a_group_goes_before_the_box_it_passed() {
        let g = all_tabs();
        let p = decide(FpTab::Bookmarks, 50.0, 520.0, &g).expect("a reorder");
        assert_eq!(p.layout.order, [FpTab::Bookmarks, FpTab::Focus, FpTab::Terminal, FpTab::Inspector]);
        assert_eq!((p.zone, p.slot, p.share), (None, Some(0), false));
        // The boxes slide to the new order: Bookmarks where Focus starts, Focus after it, the Inspector stays.
        assert_eq!(rail_offsets(&g, FpTab::Bookmarks, 0), [158.0, -208.0, 0.0, 0.0]);
    }

    #[test]
    fn a_drop_on_its_own_place_in_the_tab_row_changes_nothing() {
        assert_eq!(decide(FpTab::Bookmarks, 290.0, 520.0, &all_tabs()), None);
    }

    #[test]
    fn only_the_edge_bands_of_the_body_split_a_tab_off() {
        let g = all_tabs();
        let right = decide(FpTab::Inspector, 980.0, 700.0, &g).expect("to the Right");
        assert_eq!(right.layout.place(FpTab::Inspector), Place::Right);
        assert_eq!(right.zone, Some(r(500.0, 500.0, 500.0, 300.0)));
        let left = decide(FpTab::Inspector, 20.0, 700.0, &g).expect("to the Left");
        assert_eq!(left.layout.place(FpTab::Inspector), Place::Left);
        assert_eq!(left.zone, Some(r(0.0, 500.0, 500.0, 300.0)));
        // The middle of the body is a dead zone, and outside the Bottom View nothing happens.
        assert_eq!(decide(FpTab::Inspector, 500.0, 700.0, &g), None);
        assert_eq!(decide(FpTab::Inspector, 980.0, 100.0, &g), None);
    }

    #[test]
    fn a_side_part_dropped_in_the_tab_row_merges_back() {
        let g = insp_right();
        let p = decide(FpTab::Inspector, 300.0, 520.0, &g).expect("a merge");
        assert_eq!(p.layout.place(FpTab::Inspector), Place::Tab);
        assert_eq!((p.open, p.zone), (Some(FpTab::Inspector), g.center));
    }

    #[test]
    fn the_sole_tab_flips_the_side_part_it_crosses() {
        let mut g = insp_right();
        g.layout = g.layout.moved(FpTab::Bookmarks, Place::Window);
        g.groups[idx(FpTab::Bookmarks)] = None;
        let p = decide(FpTab::Focus, 900.0, 700.0, &g).expect("a flip");
        assert_eq!((p.layout.place(FpTab::Focus), p.layout.place(FpTab::Inspector)), (Place::Tab, Place::Left));
        assert_eq!(p.zone, g.parts[idx(FpTab::Inspector)]);
    }
}
