//! Task 3.6: Focus Pane, Floating Panel, context sidebar.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `log_core::ui_model::focus` with the
//! group's task); the group moves this struct with them.

use super::super::*;

pub struct State {
    /// The Focus Tabs of the open view; the open tab holds the Search.
    pub focus: FocusTabs,
    /// The lines the open Focus Tab lists.
    pub focus_rows: Arc<Vec<FocusRow>>,
    /// The row of `focus_rows` with the longest text (sets the pane's width).
    pub focus_longest: usize,
    /// Focus Find's field must be rewritten from the open tab.
    pub focus_find_dirty: bool,
    /// Bumped by each edit of Focus Find's text; a pause in the typing only
    /// finds the hits of the last one.
    pub focus_find_generation: u64,
    /// The typed text replaced the matcher since the hits were last found.
    pub focus_find_reset: bool,
    /// Focus Find's hits are not those of the typed text yet.
    pub focus_find_pending: bool,
    /// Text selected with the mouse in the Focus Pane (rows are pane rows).
    pub pane_selection: Option<crate::text_selection::TextSelection>,
    pub pane_selecting: bool,
    /// Whether a Filter or Search Expression was in effect at the last render.
    pub pane_has_content: bool,
    /// The Recent Find expression ↑/↓ shows in the Focus Find field, and the
    /// text typed before stepping into them.
    pub find_history_at: Option<(usize, String)>,
    /// The Find expression being typed was already recorded once (a pause).
    pub find_history_streak: bool,
    /// What `inspector_editor` currently holds (`None`: no line selected).
    pub inspector_text: Option<String>,
    pub floating_panels: HashMap<PanelKind, FloatingPanelState>,
    pub panel_gesture: Option<PanelGesture>,
    pub context_sidebar: ContextSidebarState,
}
