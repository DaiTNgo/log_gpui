//! Floating panel visibility and drag/resize gestures. The state and the
//! gestures are `log_core::ui_model::focus::panels`; this is the GPUI glue
//! that turns pixels into plain numbers.

use super::AppView;
use crate::ui::floating_panel::{FloatingPanelState, PanelEdge, PanelKind};
use gpui::{Context, Pixels};
use log_core::ui_model::{Point, Rect};

/// A GPUI point as the view-model's plain numbers.
pub(super) fn point(p: gpui::Point<Pixels>) -> Point {
    Point::new(p.x.as_f32(), p.y.as_f32())
}

/// GPUI bounds as the view-model's plain numbers.
pub(super) fn rect(b: gpui::Bounds<Pixels>) -> Rect {
    Rect::new(b.origin.x.as_f32(), b.origin.y.as_f32(), b.size.width.as_f32(), b.size.height.as_f32())
}

impl AppView {
    pub fn toggle_panel(&mut self, kind: PanelKind, cx: &mut Context<Self>) {
        self.model.focus.toggle_panel(kind);
        cx.notify();
    }

    pub fn panel(&self, kind: PanelKind) -> FloatingPanelState {
        self.model.focus.panel(kind)
    }

    pub fn panel_mut(&mut self, kind: PanelKind) -> &mut FloatingPanelState {
        self.model.focus.panel_mut(kind)
    }

    pub fn toggle_filter_builder(&mut self, cx: &mut Context<Self>) {
        self.toggle_panel(PanelKind::Filter, cx);
    }

    pub fn panel_begin_move(&mut self, kind: PanelKind, pos: gpui::Point<Pixels>, _cx: &mut Context<Self>) {
        self.model.focus.panel_begin_move(kind, point(pos));
    }

    pub fn panel_begin_resize(
        &mut self,
        kind: PanelKind,
        edge: PanelEdge,
        pos: gpui::Point<Pixels>,
        _cx: &mut Context<Self>,
    ) {
        self.model.focus.panel_begin_resize(kind, edge, point(pos));
    }

    pub fn panel_gesture_move(&mut self, kind: PanelKind, pos: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        if self.model.focus.panel_gesture_move(kind, point(pos)) {
            cx.notify();
        }
    }

    pub fn panel_gesture_end(&mut self, _cx: &mut Context<Self>) {
        self.model.focus.panel_gesture_end();
    }

    pub fn close_all_panels(&mut self) {
        self.model.focus.close_all_panels();
    }
}
