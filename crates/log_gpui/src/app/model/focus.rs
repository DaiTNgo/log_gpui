//! Task 3.6: Focus Pane, Floating Panel, context sidebar.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `log_core::ui_model::focus` with the
//! group's task); the group moves this struct with them.

use super::super::*;
use super::{AppModel, Cx};
use log_core::ui_model::focus::Origin;
use crate::focus::LineRef;
use crate::search::SearchState;
use std::sync::Arc;
use log_core::ui_model::ports::*;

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

// ---- FocusPort (frozen in P0.4; task 3.6 fills in the stubs)

#[allow(unused_variables)]
impl FocusPort for AppModel {
    fn refresh_focus(&mut self)  {
        unimplemented!("owned by task 3.6: FocusPort::refresh_focus")
    }

    fn extend_focus(&mut self, matches_before: usize, pass_before: usize)  {
        unimplemented!("owned by task 3.6: FocusPort::extend_focus")
    }

    fn goto_entry(&mut self, entry_ix: usize, origin: Origin, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::goto_entry")
    }

    fn current_line(&self) -> Option<LineRef> {
        unimplemented!("owned by task 3.6: FocusPort::current_line")
    }

    fn set_current_line(&mut self, line: LineRef, origin: Origin, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::set_current_line")
    }

    fn line_ref_of_entry(&self, entry_ix: usize) -> Option<LineRef> {
        unimplemented!("owned by task 3.6: FocusPort::line_ref_of_entry")
    }

    fn entry_of_line_ref(&self, line: &LineRef) -> Option<usize> {
        unimplemented!("owned by task 3.6: FocusPort::entry_of_line_ref")
    }

    fn active_search_mut(&mut self) -> &mut SearchState {
        unimplemented!("owned by task 3.6: FocusPort::active_search_mut")
    }

    fn on_focus_find_changed(&mut self, text: &str, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::on_focus_find_changed")
    }

    fn flush_focus_find(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::flush_focus_find")
    }

    fn focus_find_next(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::focus_find_next")
    }

    fn focus_find_prev(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::focus_find_prev")
    }

    fn toggle_find_filter(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::toggle_find_filter")
    }

    fn toggle_focus_pane(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::toggle_focus_pane")
    }

    fn toggle_filter_builder(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::toggle_filter_builder")
    }

    fn adopt_view_selection(&mut self)  {
        unimplemented!("owned by task 3.6: FocusPort::adopt_view_selection")
    }

    fn apply_current_line(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::apply_current_line")
    }

    fn copy_focus_pane_lines(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::copy_focus_pane_lines")
    }

    fn save_focus_pane_lines(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::save_focus_pane_lines")
    }

    fn move_focus_to_window(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::move_focus_to_window")
    }

    fn sync_search_input(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.6: FocusPort::sync_search_input")
    }
}
