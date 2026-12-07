//! Logic: reading the Detected Fields of the open view's lines. A `key=value`
//! field is read only while its switch in the Columns section is on; when
//! that changes, the open view's lines are read again in the background and
//! its Filter columns detected again. New live lines are read as they come.
//!
//! What is read and why a column is not is `log_core::ui_model::settings::line_config`.

use super::AppView;
use crate::extract::LineConfig;
use gpui::Context;
use log_core::ui_model::ports::SettingsPort as _;
use std::sync::Arc;

pub use log_core::ui_model::settings::line_config::{LineCache, UnreadReason};

impl AppView {
    /// Why the column `key` is not read, when the view has no such column.
    pub fn unread_column(&self, key: &str) -> Option<UnreadReason> {
        self.model.unread_column(key)
    }

    /// The Focus Pane's notice when a Filter condition on a column no longer
    /// read is why no line passes.
    pub(crate) fn unread_filter_notice(&self) -> Option<crate::focus::FocusPaneNotice> {
        self.model.unread_filter_notice()
    }

    /// "Turn column back on": switch a Detected Field back on.
    pub fn turn_column_back_on(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(UnreadReason::DetectedOff) = self.unread_column(key) {
            self.set_column_shown(key, true, cx);
        }
    }

    /// How lines are read beyond Auto-detect: the `key=value` Detected Fields
    /// whose switch is on.
    pub(crate) fn line_config(&mut self) -> Arc<LineConfig> {
        self.model.line_config()
    }

    /// Read the view's lines again if the fields read beyond Auto-detect
    /// changed (a Detected Field turned on or off).
    pub(crate) fn reread_if_config_changed(&mut self, cx: &mut Context<Self>) {
        let before = self.model.settings.line_cache.current();
        if !Arc::ptr_eq(&before, &self.line_config()) {
            self.detected_fields_changed(cx);
        }
    }

    /// The Detected Fields of the rows just put in the view: a file whose
    /// Line Index was built with other fields is indexed again.
    pub(crate) fn read_detected_fields(&mut self) {
        self.read_indexed_again_if_stale();
    }

    /// The Detected Fields changed: the open view's files are indexed again
    /// with them, in the background; the view stays usable meanwhile.
    pub(crate) fn detected_fields_changed(&mut self, cx: &mut Context<Self>) {
        self.schedule_session_save(cx);
        self.model.settings.line_cache.bump();
        if self.read_indexed_again_if_stale() {
            self.start_queued_loads(cx);
            self.rebuild_open_view_keeping_position(cx);
        }
        self.apply_filters_and_refresh(cx);
        cx.notify();
    }
}
