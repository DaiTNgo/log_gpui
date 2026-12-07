//! Task 3.8: Settings, Log Format editor, columns, Command Palette, keymap.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `log_core::ui_model::settings` with the
//! group's task); the group moves this struct with them.

use super::super::*;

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
