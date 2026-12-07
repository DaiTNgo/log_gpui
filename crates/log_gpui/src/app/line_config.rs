//! Logic: reading the Detected Fields of the open view's lines. A `key=value`
//! field is read only while its switch in the Columns section is on; when
//! that changes, the open view's lines are read again in the background and
//! its Filter columns detected again. New live lines are read as they come.

use super::AppView;
use crate::extract::LineConfig;
use gpui::Context;
use std::sync::Arc;

/// The `LineConfig` in use and the fields it was compiled from, to compile
/// again only when they change.
#[derive(Default)]
pub struct LineCache {
    /// The `key=value` Detected Fields turned on it was compiled with.
    kv: Vec<String>,
    config: Arc<LineConfig>,
    /// Bumped by every change; a background read of an older one is dropped.
    pub generation: u64,
}

/// Why a column a Filter condition is on is not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnreadReason {
    /// It is a `key=value` Detected Field turned off.
    DetectedOff,
    /// No line of the view has it.
    NotRead,
}

impl UnreadReason {
    pub fn text(&self) -> &'static str {
        match self {
            UnreadReason::DetectedOff => "column turned off",
            UnreadReason::NotRead => "no line has it",
        }
    }

    pub fn can_turn_on(&self) -> bool {
        !matches!(self, UnreadReason::NotRead)
    }
}

impl AppView {
    /// Why the column `key` is not read, when the view has no such column.
    pub fn unread_column(&self, key: &str) -> Option<UnreadReason> {
        // The message is read on every line, but has no values to list.
        if self.model.query.filter_index.read(&self.model.workspace.view.rows).column(key).is_some() || key == crate::columns::MESSAGE_KEY {
            return None;
        }
        if self.model.query.filter_index.read(&self.model.workspace.view.rows).kv_counts().contains_key(&crate::model::FieldKey::new(key)) {
            return Some(UnreadReason::DetectedOff);
        }
        Some(UnreadReason::NotRead)
    }

    /// The Focus Pane's notice when a Filter condition on a column no longer
    /// read is why no line passes.
    pub(crate) fn unread_filter_notice(&self) -> Option<crate::focus::FocusPaneNotice> {
        self.model.query.filter_state.columns.iter().filter(|c| c.is_active() && !c.hide).find_map(|c| {
            let reason = self.unread_column(&c.column)?;
            (reason != UnreadReason::NotRead).then(|| crate::focus::FocusPaneNotice::UnreadColumn {
                key: c.column.clone(),
                name: crate::columns::default_name(&c.column).to_string(),
                reason: reason.text().to_string(),
                can_turn_on: reason.can_turn_on(),
            })
        })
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
        // Every Field Column turned on may be a `key=value` Detected Field;
        // one the line has already (a JSON key, a Log Format's) is not read
        // again.
        let settings = self.column_settings();
        let kv = crate::columns::pane_fields(settings.pane.into_iter().filter(|(_, on)| *on).map(|(k, _)| k));
        if self.model.settings.line_cache.kv != kv {
            self.model.settings.line_cache.config = Arc::new(LineConfig::new(&kv));
            self.model.settings.line_cache.kv = kv;
        }
        self.model.settings.line_cache.config.clone()
    }

    /// Read the view's lines again if the fields read beyond Auto-detect
    /// changed (a Detected Field turned on or off).
    pub(crate) fn reread_if_config_changed(&mut self, cx: &mut Context<Self>) {
        let before = self.model.settings.line_cache.config.clone();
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
        self.model.settings.line_cache.generation += 1;
        if self.read_indexed_again_if_stale() {
            self.start_queued_loads(cx);
            self.rebuild_open_view_keeping_position(cx);
        }
        self.apply_filters_and_refresh(cx);
        cx.notify();
    }
}
