//! The size of the context sidebar (its width, the Inspector's height under
//! the splitter), its sections and the Inspector's fields. The state and the
//! rules are `log_core::ui_model::focus::context` and `AppModel` (the
//! Inspector's fields read the rows); this is the GPUI glue.

use super::AppView;
use super::panels::rect;
use crate::workspace::state::{ContextSection, InspectorMode};
use gpui::{Context, Pixels};

pub use log_core::ui_model::focus::InspectorField;

impl AppView {
    /// The splitter above the Inspector was dragged to window height `y`.
    pub fn drag_inspector_split(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let body = rect(self.context_body_bounds.get());
        log_core::ui_model::focus::context::drag_inspector_split(
            &mut self.model.workspace.workspace_state.context_layout,
            body,
            f32::from(y),
        );
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// The sidebar's left edge was dragged to window position `x`.
    pub fn drag_context_width(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let body = rect(self.context_body_bounds.get());
        if log_core::ui_model::focus::context::drag_context_width(
            &mut self.model.workspace.workspace_state.context_layout,
            body,
            f32::from(x),
        ) {
            self.schedule_session_save(cx);
            cx.notify();
        }
    }

    pub fn reset_context_width(&mut self, cx: &mut Context<Self>) {
        log_core::ui_model::focus::context::reset_context_width(&mut self.model.workspace.workspace_state.context_layout);
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn set_inspector_mode(&mut self, mode: InspectorMode, cx: &mut Context<Self>) {
        self.model.workspace.workspace_state.context_layout.inspector_mode = mode;
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// The columns with a value of the current line's Parent Line, in the
    /// Parsed View: TIMESTAMP, the columns the view detected, MESSAGE.
    /// Empty when no column could be read from it.
    pub fn inspector_fields(&self) -> Vec<InspectorField> {
        self.model.inspector_fields()
    }

    /// Copy what the Inspector shows: the stored text, or the fields as `name: value` lines.
    pub fn copy_inspector(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.model.inspector_copy_text() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
    }

    pub fn toggle_context_section(&mut self, section: ContextSection, cx: &mut Context<Self>) {
        self.model.focus.toggle_context_section(section);
        cx.notify();
    }

    /// Shortcut behaviour: collapse `section` when it is showing, otherwise
    /// open the sidebar with it expanded.
    pub fn toggle_or_reveal_context_section(&mut self, section: ContextSection, cx: &mut Context<Self>) {
        let has_tab = self.active_tab_is_log_file();
        self.model.focus.toggle_or_reveal_context_section(section, has_tab);
        cx.notify();
    }

    /// Toolbar shortcut: open the sidebar with `section` expanded.
    pub fn reveal_context_section(&mut self, section: ContextSection, cx: &mut Context<Self>) {
        self.model.focus.reveal_context_section(section);
        cx.notify();
    }
}
