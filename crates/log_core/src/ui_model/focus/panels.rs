//! Floating tool panels: which are open, where they sit, and the gesture
//! (move or resize by an edge) in flight. All numbers are pixels; the shell
//! turns a pointer into a `Point`.

use super::State;
use crate::ui_model::viewport::Point;

/// Which floating tool panel a given overlay represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelKind {
    Filter,
}

impl PanelKind {
    pub fn id(self) -> &'static str {
        match self {
            PanelKind::Filter => "panel_filter",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            PanelKind::Filter => "Filter",
        }
    }
}

/// Geometry + visibility of a floating panel (all pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatingPanelState {
    pub open: bool,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl FloatingPanelState {
    pub fn default_for(kind: PanelKind) -> Self {
        match kind {
            // Staggered defaults so opened panels don't fully overlap.
            PanelKind::Filter => Self { open: false, x: 348.0, y: 88.0, w: 380.0, h: 428.0 },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelEdge {
    NW,
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
}

pub const MIN_W: f32 = 240.0;
pub const MIN_H: f32 = 160.0;

impl PanelEdge {
    /// Apply a drag delta to a starting rect, returning the new (x, y, w, h).
    pub fn apply(&self, start: &FloatingPanelState, dx: f32, dy: f32) -> (f32, f32, f32, f32) {
        let (mut x, mut y, mut w, mut h) = (start.x, start.y, start.w, start.h);
        let west = matches!(self, PanelEdge::W | PanelEdge::NW | PanelEdge::SW);
        let east = matches!(self, PanelEdge::E | PanelEdge::NE | PanelEdge::SE);
        let north = matches!(self, PanelEdge::N | PanelEdge::NW | PanelEdge::NE);
        let south = matches!(self, PanelEdge::S | PanelEdge::SW | PanelEdge::SE);

        if east {
            w = (start.w + dx).max(MIN_W);
        }
        if west {
            let nw = (start.w - dx).max(MIN_W);
            x = start.x + (start.w - nw);
            w = nw;
        }
        if south {
            h = (start.h + dy).max(MIN_H);
        }
        if north {
            let nh = (start.h - dy).max(MIN_H);
            y = start.y + (start.h - nh);
            h = nh;
        }
        (x, y, w, h)
    }
}

/// Gesture in flight: either moving a panel (edge = None) or resizing it.
#[derive(Debug, Clone, Copy)]
pub struct PanelGesture {
    pub kind: PanelKind,
    pub edge: Option<PanelEdge>,
    pub start: FloatingPanelState,
    pub mouse_x: f32,
    pub mouse_y: f32,
}

impl State {
    /// Open a closed panel, close an open one. Opening the Filter panel
    /// closes the Search bar.
    pub fn toggle_panel(&mut self, kind: PanelKind) {
        let panel = self.floating_panels.entry(kind).or_insert_with(|| FloatingPanelState::default_for(kind));
        panel.open = !panel.open;
        let opened = panel.open;
        self.panel_gesture = None;
        if opened && kind == PanelKind::Filter {
            self.focus.search_mut().is_open = false;
        }
    }

    pub fn panel(&self, kind: PanelKind) -> FloatingPanelState {
        *self.floating_panels.get(&kind).unwrap_or(&FloatingPanelState::default_for(kind))
    }

    pub fn panel_mut(&mut self, kind: PanelKind) -> &mut FloatingPanelState {
        self.floating_panels.entry(kind).or_insert_with(|| FloatingPanelState::default_for(kind))
    }

    pub fn panel_begin_move(&mut self, kind: PanelKind, pos: Point) {
        self.begin_panel_gesture(kind, None, pos);
    }

    pub fn panel_begin_resize(&mut self, kind: PanelKind, edge: PanelEdge, pos: Point) {
        self.begin_panel_gesture(kind, Some(edge), pos);
    }

    fn begin_panel_gesture(&mut self, kind: PanelKind, edge: Option<PanelEdge>, pos: Point) {
        let start = self.panel(kind);
        self.panel_gesture = Some(PanelGesture { kind, edge, start, mouse_x: pos.x, mouse_y: pos.y });
    }

    /// The pointer moved during a gesture on `kind`. Whether the panel changed.
    pub fn panel_gesture_move(&mut self, kind: PanelKind, pos: Point) -> bool {
        let Some(gesture) = self.panel_gesture else { return false };
        if gesture.kind != kind {
            return false;
        }
        let dx = pos.x - gesture.mouse_x;
        let dy = pos.y - gesture.mouse_y;
        let st = self.panel_mut(kind);
        match gesture.edge {
            None => {
                st.x = gesture.start.x + dx;
                st.y = gesture.start.y + dy;
            }
            Some(edge) => {
                let (x, y, w, h) = edge.apply(&gesture.start, dx, dy);
                st.x = x;
                st.y = y;
                st.w = w;
                st.h = h;
            }
        }
        true
    }

    pub fn panel_gesture_end(&mut self) {
        self.panel_gesture = None;
    }

    pub fn close_all_panels(&mut self) {
        for panel in self.floating_panels.values_mut() {
            panel.open = false;
        }
        self.panel_gesture = None;
    }
}
