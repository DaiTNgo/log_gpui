//! Logic: the columns of the Parsed View. Which columns the Focus Pane shows
//! belongs to the Project (its Columns section); the Field Columns laid out
//! are the ones turned on that have a value in the view. The order is fixed
//! by source: built-in, from Log Format, then Detected.
//!
//! The decisions are `log_core::ui_model::settings::columns` and the
//! `impl AppModel` of `app/model/settings.rs`; what is left here is the
//! commands that also save the session and redraw.

use super::AppView;
use crate::columns::{ColumnSettings, LOG_NAME_KEY, MESSAGE_KEY};
use gpui::Context;
use log_core::ui_model::ports::SettingsPort as _;

pub use log_core::ui_model::settings::columns::{ColumnGroups, ColumnRow, DETECTED_SHOWN, DetectedHint};

impl AppView {
    /// The hint that Detected Fields are there: in the Parsed View of a Log
    /// Space whose lines have some, while none is turned on and the user has
    /// not closed it for that Log Space.
    pub fn detected_fields_hint(&self) -> Option<DetectedHint> {
        self.model.detected_fields_hint()
    }

    /// Close the Detected Fields hint of the open Log Space for good.
    pub fn dismiss_detected_fields_hint(&mut self, cx: &mut Context<Self>) {
        let Some(space_id) = self.active_space().map(|s| s.id.clone()) else { return };
        if let Some(space) = self.active_project_mut().and_then(|p| p.log_spaces.iter_mut().find(|s| s.id == space_id)) {
            space.detected_hint_dismissed = true;
        }
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// The Columns section of the active Project.
    pub fn column_settings(&self) -> ColumnSettings {
        self.model.column_settings()
    }

    /// Lay out the columns of the Canvas, which shows every column of the
    /// lines and the Log Space: the fixed ones, Source and Stream where the
    /// open view has them, and a Field Column for every Detected Field.
    pub(crate) fn sync_view_columns(&mut self) {
        self.model.sync_view_columns();
    }

    /// Lay out the columns of the Focus Pane, which has its own switches in
    /// the Columns section.
    pub(crate) fn sync_pane_columns(&mut self) {
        self.model.sync_pane_columns();
    }

    fn columns_changed(&mut self, cx: &mut Context<Self>) {
        self.sync_view_columns();
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// The switch of a column in the Columns section: the Focus Pane only.
    pub fn set_column_shown(&mut self, key: &str, shown: bool, cx: &mut Context<Self>) {
        if key == MESSAGE_KEY {
            return;
        }
        if key == LOG_NAME_KEY {
            // Kept by the Log Space, and shown in the Canvas too.
            let space_id = self.active_space().map(|s| s.id.clone());
            if let Some(space) = space_id.and_then(|id| self.active_project_mut()?.log_space_mut(&id)) {
                space.log_name_column = shown;
            }
            self.sync_log_name_column();
            self.columns_changed(cx);
            return;
        }
        if let Some(project) = self.active_project_mut() {
            project.columns.set_pane_shown(key, shown);
        }
        self.columns_changed(cx);
        // A `key=value` field is read only while it is on.
        self.reread_if_config_changed(cx);
    }

    /// Whether the Focus Pane shows the column `key` (its switch in the
    /// Columns section).
    pub fn column_shown(&self, key: &str) -> bool {
        self.model.column_shown(key)
    }

    /// Whether the Parsed View draws a Column Header for `key`.
    pub fn has_column_header(&self, key: &str) -> bool {
        self.model.has_column_header(key)
    }

    /// The rows of the Columns section, with Detected Fields narrowed to
    /// those whose name contains `query`.
    pub fn column_groups(&self, query: &str) -> ColumnGroups {
        self.model.column_groups(query)
    }

    /// Whether the Stream Column is laid out in the open view: the Canvas
    /// has it whenever the open Log Space has a Remote Command.
    pub fn stream_column_visible(&self) -> bool {
        self.model.space_has_command()
    }

    /// Show or hide the Stream Column to match the open view.
    pub(crate) fn sync_stream_column(&mut self) {
        self.model.sync_stream_column();
    }

    /// Whether the Log Name Column is laid out in the open view: a Log
    /// Space's view whose Log Space turned it on.
    pub fn log_name_column_visible(&self) -> bool {
        self.model.log_name_column_visible()
    }

    /// Show or hide the Log Name Column to match the open view.
    pub(crate) fn sync_log_name_column(&mut self) {
        self.model.sync_log_name_column();
    }
}
