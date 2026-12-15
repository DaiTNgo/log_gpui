//! The Column Resize Handle: the strip at the right edge of a Column Header
//! (Main View and Bottom View, every column but MESSAGE), and what a drag of it
//! shows. A drag moves only a guide line over the dragged view, with the width
//! it would set; the header and the rows stand still. Letting go sets the
//! width once (`grid::set_width`); Esc cancels. A double click on the handle,
//! "Columns: Auto-fit All" and the header's "Auto-fit all columns" give the
//! width back to Auto-fit (`grid::auto_fit`). Spec `column-resize`.

use crate::grid::{self, COL_GUTTER, FLOOR};
use crate::kit::*;
use crate::state::*;
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use nsh_core::{TouchEvent, TouchPhase};
use std::cell::Cell;
use std::time::Duration;

/// A handle's strip, wide enough to take, and the line in its middle that
/// shows under the pointer and while held (like a splitter's, `bottom::dnd`).
const HANDLE_W: f32 = 6.0;
const HANDLE_LINE: f32 = 2.0;
/// The guide line that follows the pointer while a handle is held.
const GUIDE_W: f32 = 2.0;
/// A width less than this away from the one shown is not a change (a click).
const MOVED: f32 = 0.5;

/// The view a Column Header belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pane {
    Main,
    Bottom,
}

impl Pane {
    /// The pane of the Column Header with test id `id` ("columns" or "fp-columns").
    pub(crate) fn of_header(id: &str) -> Pane {
        if id == "fp-columns" { Pane::Bottom } else { Pane::Main }
    }

    fn at(self) -> usize {
        match self {
            Pane::Main => 0,
            Pane::Bottom => 1,
        }
    }

    fn guide_id(self) -> &'static str {
        match self {
            Pane::Main => "col-resize-guide",
            Pane::Bottom => "fp-col-resize-guide",
        }
    }
}

/// A handle held: the column, its width and where the pointer was when it was
/// taken, and where the column starts in the content of its view.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Resize {
    pub key: String,
    pub start_w: f32,
    pub x0: f32,
    pub left: f32,
    pub pane: Pane,
}

#[derive(Clone, Copy)]
struct State {
    /// The handle held, if one is.
    resize: Signal<Option<Resize>>,
    /// The width the guide line stands for (never under `FLOOR`): the only
    /// thing a move changes.
    guide_w: Signal<f32>,
}

/// How far a view's sideways scroll is and what scrolls it (for `settled`).
#[derive(Clone, Copy)]
struct Scrolled {
    x: f32,
    view_w: Option<Signal<f32>>,
    el: Option<ElementRef>,
}

impl Scrolled {
    const NONE: Scrolled = Scrolled { x: 0.0, view_w: None, el: None };
}

thread_local! {
    static STATE: Cell<Option<State>> = const { Cell::new(None) };
    /// The Main View's and the Bottom View's sideways scroll, by `Pane::at`.
    static SCROLLS: Cell<[Scrolled; 2]> = const { Cell::new([Scrolled::NONE; 2]) };
}

fn state() -> State {
    STATE.with(|s| match s.get() {
        Some(st) => st,
        None => {
            let st = State { resize: signal(None), guide_w: signal(0.0) };
            s.set(Some(st));
            st
        }
    })
}

/// The window's resize state, made with the window; the Main View's sideways
/// scroll is known to `settled` from the start.
pub(crate) fn install(w: Ws) {
    STATE.with(|s| s.set(Some(State { resize: signal(None), guide_w: signal(0.0) })));
    track_scroll(Pane::Main, w.hscroll, w.hscroll_w);
}

/// The sideways scroll view of `pane` (and how wide it is), so that `settled`
/// can bring it back when its content gets narrower.
pub(crate) fn track_scroll(pane: Pane, el: ElementRef, view_w: Signal<f32>) {
    SCROLLS.with(|s| {
        let mut all = s.get();
        all[pane.at()].el = Some(el);
        all[pane.at()].view_w = Some(view_w);
        s.set(all);
    });
}

/// `pane` scrolled sideways to `x`.
pub(crate) fn scrolled(pane: Pane, x: f32) {
    SCROLLS.with(|s| {
        let mut all = s.get();
        all[pane.at()].x = x;
        s.set(all);
    });
}

/// A width changed (a drag let go, an Auto-fit): a view scrolled sideways
/// further than its content now goes is brought back to the content's end;
/// one that is not stays where it is. The widths apply on the next frame, so
/// this looks a little later.
pub(crate) fn settled(w: Ws) {
    set_timeout(Duration::from_millis(32), move || {
        let content = grid::content_width(w);
        SCROLLS.with(|s| {
            let mut all = s.get();
            for sc in all.iter_mut() {
                let (Some(el), Some(vw)) = (sc.el, sc.view_w) else { continue };
                let max = (content - vw.get_untracked()).max(0.0);
                if sc.x > max + MOVED {
                    el.scroll_to(nsh_core::geometry::point(Points(max), Points(0.0)), false);
                    sc.x = max;
                }
            }
            s.set(all);
        });
    });
}

/// Every column of the shown Log Space back to Auto-fit: "Columns: Auto-fit
/// All" and the header's "Auto-fit all columns".
pub(crate) fn auto_fit_all(w: Ws) {
    cancel();
    grid::auto_fit(w, None);
    settled(w);
}

/// One column back to Auto-fit (a double click on its handle).
fn auto_fit_one(w: Ws, key: &str) {
    cancel();
    grid::auto_fit(w, Some(key));
    settled(w);
}

/// Esc while a handle is held: it lets go and nothing is set. Whether there was one.
pub(crate) fn cancel() -> bool {
    let s = state();
    if s.resize.with_untracked(|r| r.is_some()) {
        s.resize.set(None);
        true
    } else {
        false
    }
}

/// Where column `key` starts in the content of its view: past the Gutter and the columns before it.
fn left_of(w: Ws, key: &str) -> f32 {
    let mut x = COL_GUTTER;
    for c in w.view_cols() {
        if c.key() == key {
            break;
        }
        x += grid::column_width(w, c.key());
    }
    x
}

fn touch(w: Ws, pane: Pane, key: &str, e: &TouchEvent) {
    let Some(p) = e.points.first() else { return };
    let x = p.page.x.0;
    let s = state();
    match e.phase {
        TouchPhase::Start => {
            let start_w = grid::column_width(w, key);
            s.guide_w.set(start_w);
            s.resize.set(Some(Resize { key: key.to_string(), start_w, x0: x, left: left_of(w, key), pane }));
        }
        // Only the guide moves: no width is set, no row drawn again.
        TouchPhase::Move => {
            let Some((start_w, x0)) = s.resize.with_untracked(|r| r.as_ref().map(|r| (r.start_w, r.x0))) else { return };
            let now = (start_w + x - x0).max(FLOOR);
            if s.guide_w.get_untracked() != now {
                s.guide_w.set(now);
            }
        }
        // Let go: the width, once. (None: Esc cancelled it, or a double click took it.)
        TouchPhase::End => {
            let Some(r) = s.resize.get_untracked() else { return };
            s.resize.set(None);
            let now = s.guide_w.get_untracked();
            if (now - r.start_w).abs() >= MOVED {
                grid::set_width(w, &r.key, now);
                settled(w);
            }
        }
        TouchPhase::Cancel => s.resize.set(None),
    }
}

/// The handle of column `key` in the Column Header `id` ("columns" or
/// "fp-columns"): a strip at the right edge of its cell, test id
/// `<id>-resize-<key>`, with a thin line in its middle that shows under the
/// pointer and while held. A double click fits the column.
pub(crate) fn handle(w: Ws, id: &str, key: &str) -> View {
    let pane = Pane::of_header(id);
    let hover = signal(false);
    let held = {
        let key = key.to_string();
        move || state().resize.with(|r| r.as_ref().is_some_and(|r| r.pane == pane && r.key == key))
    };
    let inset = (HANDLE_W - HANDLE_LINE) / 2.0;
    let line = view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .left(px(inset))
        .w(px(HANDLE_LINE))
        .bg(move || if hover.get() || held() { rgb(pal::ACCENT.get()) } else { rgba(0) });
    let (k_touch, k_press) = (key.to_string(), key.to_string());
    view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .right(px(0.0))
        .w(px(HANDLE_W))
        .cursor(Cursor::ColResize)
        .label("Drag to resize the column; double-click to fit it to its longest value")
        .test_id(&format!("{id}-resize-{key}"))
        .on_mouse_enter(move |_: &MouseEvent| hover.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hover.set(false))
        .on_touch(move |e: &TouchEvent| touch(w, pane, &k_touch, e))
        .on_press(move |e: &PressEvent| {
            if e.clicks == 2 {
                auto_fit_one(w, &k_press);
            }
        })
        .child(line)
}

/// The guide line of a drag in `pane`, over the whole view (header and rows;
/// `pointer_events: None`), with the width it stands for. Put it in the
/// view's content, which must be `relative`, so it scrolls sideways with it.
pub(crate) fn guide(pane: Pane) -> impl IntoElement {
    let s = state();
    let id = pane.guide_id();
    when(move || s.resize.with(|r| r.as_ref().is_some_and(|r| r.pane == pane)), move || {
        let label = view()
            .absolute()
            .left(px(sp::SM))
            .top(px(size::COL_HEADER_H + sp::SM))
            .h(px(size::BADGE_H))
            .px(px(sp::SM))
            .flex_row()
            .items_center()
            .rounded(px(radius::MD))
            .bg(rgb(pal::BG.get()))
            .test_id(&format!("{id}-label"))
            .child(ui(move || SharedString::from(format!("{} px", s.guide_w.get().round() as i64))).text_size(px(font::XS)).text_color(rgb(pal::ACCENT.get())));
        view()
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .left(move || Length::from(px(s.resize.with(|r| r.as_ref().map_or(0.0, |r| r.left)) + s.guide_w.get() - GUIDE_W / 2.0)))
            .w(px(GUIDE_W))
            .bg(rgb(pal::ACCENT.get()))
            .pointer_events(PointerEvents::None)
            .test_id(id)
            .child(label)
    })
}

/// While a handle is held, its col-resize pointer over the whole window (the
/// pointer runs ahead of the guide, off the strip).
pub(crate) fn cursor_overlay() -> impl IntoElement {
    let s = state();
    when(move || s.resize.with(|r| r.is_some()), move || {
        // Esc lets go of the handle even when a field has the focus (the Search's, say).
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| {
            cancel();
        });
        view().absolute().left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0)).cursor(Cursor::ColResize).test_id("col-resize-cursor")
    })
}
