//! Selecting text with the mouse across cells and rows of the Parsed View,
//! scrolling by itself when the pointer leaves the canvas, and copying the
//! stored text of the selection. The pointer position arrives already turned
//! into a row and a byte (the view hit-tests; it knows the pixels).

use super::ViewState;
use crate::text_selection::{TextPos, TextSelection};
use crate::ui_model::viewport::{Point, Rect};
use std::time::Duration;

/// Distance the canvas scrolls sideways each step while dragging past an edge.
pub const AUTOSCROLL_STEP_X: f32 = 24.0;
/// Time between two steps of the automatic scroll.
pub const AUTOSCROLL_INTERVAL: Duration = Duration::from_millis(40);

/// The row a vertical offset `y` (from the top of the content) is on, kept
/// inside the `total` rows shown. `None` when there are none.
pub fn row_at_y(y: f32, row_height: f32, total: usize) -> Option<usize> {
    if total == 0 || row_height <= 0.0 {
        return None;
    }
    Some(((y / row_height).floor().max(0.0) as usize).min(total - 1))
}

/// Which way the canvas should scroll by itself for a pointer at `at`:
/// `(horizontal, vertical)` each -1, 0 or 1. `sticky_width` is the width of
/// the anchored columns, past which sideways scrolling starts.
pub fn autoscroll_toward(at: Point, canvas: Rect, sticky_width: f32) -> (i32, i32) {
    let dx = if at.x < canvas.x + sticky_width {
        -1
    } else if at.x > canvas.right() {
        1
    } else {
        0
    };
    let dy = if at.y < canvas.y {
        -1
    } else if at.y > canvas.bottom() {
        1
    } else {
        0
    };
    (dx, dy)
}

/// The sideways offset after one autoscroll step: `offset_x` (zero or
/// negative) moved by `dx` steps, kept within `0 ..= -max_x`.
pub fn autoscroll_offset_x(offset_x: f32, max_x: f32, dx: i32) -> f32 {
    (offset_x - dx as f32 * AUTOSCROLL_STEP_X).clamp(-max_x.abs(), 0.0)
}

/// The row an autoscroll step brings into view: one past the pointer's row.
pub fn autoscroll_next_row(pointer_row: usize, dy: i32, total: usize) -> usize {
    if dy < 0 { pointer_row.saturating_sub(1) } else { (pointer_row + 1).min(total.saturating_sub(1)) }
}

impl<X, T> ViewState<X, T> {
    /// The button went down at `pos` (`None` when there are no rows).
    pub fn start_text_selection(&mut self, pos: Option<TextPos>) {
        match pos {
            Some(pos) => {
                self.text_selection = Some(TextSelection::new(pos, pos));
                self.selecting = true;
            }
            None => self.text_selection = None,
        }
    }

    /// The pointer moved to `pos` (if over a row) with the button down.
    pub fn drag_text_selection(&mut self, pos: Option<TextPos>) {
        if !self.selecting {
            return;
        }
        if let (Some(pos), Some(sel)) = (pos, self.text_selection.as_mut()) {
            sel.move_head(pos);
        }
    }

    /// The pointer is past an edge (or not): which way to scroll by itself.
    /// Returns whether a loop must start (a drag is past an edge and none is
    /// running).
    pub fn set_autoscroll(&mut self, dir: (i32, i32)) -> bool {
        self.autoscroll_dir = dir;
        if self.autoscroll_running || dir == (0, 0) {
            return false;
        }
        self.autoscroll_running = true;
        true
    }

    /// One tick of the autoscroll loop: `false` ends it.
    pub fn autoscroll_tick(&mut self) -> bool {
        if !self.selecting || self.autoscroll_dir == (0, 0) {
            self.autoscroll_running = false;
            return false;
        }
        true
    }

    /// The mouse button was released: a drag leaves a selection, a plain
    /// click leaves none. No color bar opens: the Selection Menu offers it.
    /// `false` when nothing was being selected.
    pub fn finish_text_selection(&mut self) -> bool {
        if !self.selecting {
            return false;
        }
        self.selecting = false;
        self.autoscroll_dir = (0, 0);
        match self.text_selection {
            Some(sel) if !sel.is_empty() => {}
            _ => self.text_selection = None,
        }
        true
    }

    /// The stored text of the selection, one line per row shown. A row a
    /// Filter hides is not among the rows shown, so it is not copied.
    /// `line_at` gives the stored line of a position shown.
    pub fn selected_text(&self, total: usize, line_at: impl Fn(usize) -> Option<String>) -> Option<String> {
        let sel = self.text_selection.filter(|s| !s.is_empty())?;
        // Only the rows the selection covers are read.
        let (start, end) = sel.ordered();
        let rows: Vec<(usize, String)> =
            (start.row..=end.row.min(total.saturating_sub(1))).filter_map(|pos| line_at(pos).map(|t| (pos, t))).collect();
        Some(sel.copy_text(rows.iter().map(|(pos, t)| (*pos, t.as_str()))))
    }
}
