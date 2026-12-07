//! Task 3.3: Parsed View and Raw View.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `log_core::ui_model::view` with the
//! group's task); the group moves this struct with them.

use super::super::*;

pub struct State {
    /// The row with the longest message, which sets the view's width. Found
    /// when the rows change, never while drawing.
    pub longest_row: usize,
    pub selected_row_pos: Option<usize>,
    /// The row the view last jumped to, flashed briefly so it can be found:
    /// (row position, jump count, when).
    pub row_flash: Option<(usize, u64, std::time::Instant)>,
    /// Text selected with the mouse in the Parsed View.
    pub text_selection: Option<crate::text_selection::TextSelection>,
    /// The mouse button is down and the selection follows the pointer.
    pub selecting: bool,
    /// Which way a drag past an edge scrolls: (horizontal, vertical).
    pub autoscroll_dir: (i32, i32),
    pub autoscroll_running: bool,
    /// The custom color of the Phrase menu; its hue becomes the Phrase's hue.
    /// What the last right-click landed on, for the Selection Menu.
    pub selection_menu: Option<selection_menu::SelectionTarget>,
    /// Raw View or Parsed View of the focused tab.
    pub view_mode: ViewMode,
    pub raw: raw::RawViewState,
}
