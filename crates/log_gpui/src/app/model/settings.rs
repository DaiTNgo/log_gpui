//! Task 3.8: Settings, Log Format editor, columns, Command Palette, keymap.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `log_core::ui_model::settings` with the
//! group's task); the group moves this struct with them.

use super::super::*;
use super::{AppModel, Cx};
use crate::density::TextScale;
use crate::extract::LineConfig;
use crate::focus::FocusPaneNotice;
use crate::keymap::Command;
use crate::workspace::log_space::LogSpace;
use std::sync::Arc;
use log_core::ui_model::ports::*;

pub struct State {
    /// The page of the Settings dialog that is open, and its search field.
    pub settings_section: crate::ui::settings::SettingsSection,
    /// Which Shortcut runs which Command, and where it is saved.
    pub keymap: crate::keymap::Keymap,
    pub keymap_path: std::path::PathBuf,
    /// The Command the Keymap settings wait for a key press for.
    pub keymap_recording: Option<crate::keymap::Command>,
    /// What the last change in the Keymap settings did, or why it did not.
    pub keymap_message: Option<String>,
    pub is_palette_open: bool,
    pub density: Density,
    /// Zoom steps of the log text (`⌘+` / `⌘−`), kept as an app setting.
    pub text_zoom: i8,
    /// Whether the minimap shows beside the log table.
    pub show_minimap: bool,
    pub column_layout: ColumnLayoutState,
    /// The Log Format editor, when open.
    pub format_editor: Option<format_editor::FormatEditor>,
    /// The Log Format library (app config) and its compiled templates.
    pub formats: formats::FormatLibrary,
    /// The compiled line reading (Detected Fields) and its background reading.
    pub line_cache: line_config::LineCache,
}

// ---- SettingsPort (frozen in P0.4; task 3.8 fills in the stubs)

#[allow(unused_variables)]
impl SettingsPort for AppModel {
    fn text_scale(&self) -> TextScale {
        crate::density::TextScale::new(self.settings.density, self.settings.text_zoom)
    }

    fn sync_view_columns(&mut self)  {
        unimplemented!("owned by task 3.8: SettingsPort::sync_view_columns")
    }

    fn sync_pane_columns(&mut self)  {
        unimplemented!("owned by task 3.8: SettingsPort::sync_pane_columns")
    }

    fn column_shown(&self, key: &str) -> bool {
        unimplemented!("owned by task 3.8: SettingsPort::column_shown")
    }

    fn read_detected_fields(&mut self)  {
        unimplemented!("owned by task 3.8: SettingsPort::read_detected_fields")
    }

    fn apply_log_formats(&mut self, space: &LogSpace)  {
        unimplemented!("owned by task 3.8: SettingsPort::apply_log_formats")
    }

    fn wanted_formats(&self, space: &LogSpace) -> Vec<(String, Option<String>)> {
        unimplemented!("owned by task 3.8: SettingsPort::wanted_formats")
    }

    fn line_config(&mut self) -> Arc<LineConfig> {
        unimplemented!("owned by task 3.8: SettingsPort::line_config")
    }

    fn unread_filter_notice(&self) -> Option<FocusPaneNotice> {
        unimplemented!("owned by task 3.8: SettingsPort::unread_filter_notice")
    }

    fn execute_command(&mut self, command: Command, cx: &mut Cx)  {
        unimplemented!("owned by task 3.8: SettingsPort::execute_command")
    }

    fn close_top_dialog(&mut self, cx: &mut Cx) -> bool {
        unimplemented!("owned by task 3.8: SettingsPort::close_top_dialog")
    }
}
