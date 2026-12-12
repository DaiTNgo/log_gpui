//! Task 3.8: Settings, Log Format editor, columns, Command Palette, keymap.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now:
//! the Log Format editor in it still holds GPUI inputs (it wraps the plain
//! `FormatEditorModel` of `crate::ui_model::settings`). Everything it
//! computes is in `crate::ui_model::settings` or in the `impl AppModel`
//! below; `SettingsPort` is implemented for real.

use super::{AppModel, Cx};
use crate::density::{Density, TextScale};
use crate::extract::LineConfig;
use crate::focus::FocusPaneNotice;
use crate::keymap::Command;
use crate::workspace::log_space::LogSpace;
use crate::workspace::working_set::TabTarget;
use crate::ui_model::cx::{Effect, GroupEffect};
use crate::ui_model::ports::*;
use crate::ui_model::settings::columns::{ColumnGroups, ColumnsInput, DetectedHint};
use crate::ui_model::settings::{self as core, Effect as SettingsEffect};
use std::sync::Arc;

pub struct State {
    /// The page of the Settings dialog that is open, and its search field.
    pub settings_section: core::settings::SettingsSection,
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
    pub column_layout: crate::column::ColumnLayoutState,
    /// The Log Format editor, when open.
    pub format_editor: Option<core::format_editor::FormatEditorModel>,
    /// The Log Format library (app config) and its compiled templates.
    pub formats: core::formats::FormatLibrary,
    /// The compiled line reading (Detected Fields) and its background reading.
    pub line_cache: core::line_config::LineCache,
}

// ---- What the group computes from the state (plain methods, no window).

impl AppModel {
    /// Whether the focused tab is a Log Space (the Source Column applies).
    pub fn active_is_log_space(&self) -> bool {
        matches!(self.active_target(), Some(TabTarget::LogSpace { .. }))
    }

    /// Whether the open Log Space has a Remote Command (so its lines have a
    /// Stream and the Stream Column can be shown).
    pub fn space_has_command(&self) -> bool {
        self.active_space().is_some_and(|s| s.files.iter().any(|f| f.is_remote_command()))
    }

    /// Whether the Log Name Column is laid out in the open view: a Log
    /// Space's view whose Log Space turned it on.
    pub fn log_name_column_visible(&self) -> bool {
        self.active_is_log_space() && self.active_space().is_some_and(|s| s.log_name_column)
    }

    /// The Columns section of the active Project.
    pub fn column_settings(&self) -> crate::columns::ColumnSettings {
        self.active_project().map(|p| p.columns.clone()).unwrap_or_default()
    }

    /// Run `f` on what the columns depend on. The open view's index is read
    /// (its files stay locked) only while `f` runs.
    pub fn with_columns<R>(&self, f: impl FnOnce(&ColumnsInput<'_>) -> R) -> R {
        let index = self.query.filter_index.read(&self.workspace.view.rows);
        let none = crate::columns::ColumnSettings::default();
        let input = ColumnsInput {
            index: &index,
            view_fields: &self.settings.formats.view_fields,
            choices: self.active_project().map_or(&none, |p| &p.columns),
            is_log_space: self.active_is_log_space(),
            space_files: self.active_space().map(|s| s.files.len()),
            log_name_on: self.active_space().is_some_and(|s| s.log_name_column),
            has_command: self.space_has_command(),
        };
        f(&input)
    }

    /// The rows of the Columns section, with Detected Fields narrowed to
    /// those whose name contains `query`.
    pub fn column_groups(&self, query: &str) -> ColumnGroups {
        self.with_columns(|c| c.groups(query))
    }

    /// The hint that Detected Fields are there: in the Parsed View of a Log
    /// Space whose lines have some, while none is turned on and the user has
    /// not closed it for that Log Space.
    pub fn detected_fields_hint(&self) -> Option<DetectedHint> {
        if self.view.view_mode != crate::workspace::working_set::ViewMode::Parsed || !self.active_tab_is_log_file() {
            return None;
        }
        let open = !self.active_space()?.detected_hint_dismissed;
        self.with_columns(|c| c.detected_hint(open))
    }

    /// Whether the Parsed View draws a Column Header for `key`.
    pub fn has_column_header(&self, key: &str) -> bool {
        core::columns::has_column_header(&self.settings.column_layout, key)
    }

    /// Show or hide the Stream Column to match the open view.
    pub fn sync_stream_column(&mut self) {
        let (visible, scale) = (self.space_has_command(), self.text_scale());
        core::columns::sync_stream_column(&mut self.settings.column_layout, visible, scale);
    }

    /// Show or hide the Log Name Column to match the open view.
    pub fn sync_log_name_column(&mut self) {
        let (visible, scale) = (self.log_name_column_visible(), self.text_scale());
        core::columns::sync_log_name_column(&mut self.settings.column_layout, visible, scale);
    }

    /// The Log Formats the open view's files are read with, in file order.
    pub fn formats_in_view(&mut self) -> Vec<(String, Arc<crate::log_format::CompiledFormat>)> {
        let Some(space) = self.active_space().cloned() else { return Vec::new() };
        let mut out: Vec<(String, Arc<crate::log_format::CompiledFormat>)> = Vec::new();
        for f in &space.files {
            let Some(id) = self.workspace.parsed_files.get(&f.file_id).and_then(|p| p.format_id.clone()) else { continue };
            if out.iter().any(|(i, _)| *i == id) {
                continue;
            }
            if let Some(c) = self.settings.formats.compiled(&id) {
                out.push((id, c));
            }
        }
        out
    }

    /// The fields of the formats in use that become Field Columns, in
    /// template order.
    pub fn format_fields_in_view(&mut self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (_, c) in self.formats_in_view() {
            for f in c.column_fields() {
                if !out.iter().any(|o| o == f) {
                    out.push(f.to_string());
                }
            }
        }
        out
    }

    /// Why the column `key` is not read, when the view has no such column.
    pub fn unread_column(&self, key: &str) -> Option<core::line_config::UnreadReason> {
        let index = self.query.filter_index.read(&self.workspace.view.rows);
        core::line_config::unread_column(&index, key)
    }

    // ---- display settings: the state change, without the save and redraw

    /// Set the zoom; `false` when it is the one in use.
    pub fn apply_text_zoom(&mut self, zoom: i8) -> bool {
        let Some(zoom) = core::settings::zoom_change(self.settings.density, self.settings.text_zoom, zoom) else { return false };
        self.settings.text_zoom = zoom;
        self.workspace.workspace_state.text_zoom = zoom;
        let scale = self.text_scale();
        self.settings.column_layout.update_density(scale);
        true
    }

    pub fn apply_density(&mut self, density: Density) {
        self.settings.density = density;
        let scale = self.text_scale();
        self.settings.column_layout.update_density(scale);
        self.workspace.workspace_state.density = density;
    }

    pub fn apply_show_minimap(&mut self, show: bool) {
        self.settings.show_minimap = show;
        self.workspace.workspace_state.show_minimap = show;
    }

    /// Make the log text larger (`steps` > 0) or smaller, within bounds.
    pub fn zoom_text(&mut self, steps: i8, cx: &mut Cx) {
        self.set_text_zoom(core::settings::zoom_steps(self.settings.text_zoom, steps), cx);
    }

    pub fn set_text_zoom(&mut self, zoom: i8, cx: &mut Cx) {
        if self.apply_text_zoom(zoom) {
            self.schedule_session_save(cx);
            cx.notify();
        }
    }

    pub fn set_show_minimap(&mut self, show: bool, cx: &mut Cx) {
        self.apply_show_minimap(show);
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn set_show_histogram(&mut self, show: bool, cx: &mut Cx) {
        self.workspace.workspace_state.show_histogram = show;
        self.schedule_session_save(cx);
        self.refresh_histogram(cx);
        cx.notify();
    }

    pub fn toggle_search_highlight(&mut self, cx: &mut Cx) {
        let state = &mut self.workspace.workspace_state;
        state.show_search_highlight = !state.show_search_highlight;
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn toggle_value_colors(&mut self, cx: &mut Cx) {
        let state = &mut self.workspace.workspace_state;
        state.show_value_colors = !state.show_value_colors;
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn toggle_syntax_color(&mut self, cx: &mut Cx) {
        let state = &mut self.workspace.workspace_state;
        state.show_syntax_color = !state.show_syntax_color;
        self.update_raw_highlights(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Which dialogs are open (3.2 and 3.7 hold them).
    pub fn dialog_flags(&self) -> core::keyboard::DialogFlags {
        let shell = self.sources.shell_dialogs;
        core::keyboard::DialogFlags {
            confirm: self.workspace.confirm.is_some(),
            sign_in: shell.sign_in,
            host_prompt: !self.sources.remote.host_prompts.is_empty(),
            secret_prompt: shell.secret_prompt,
            servers_dialog: shell.servers_dialog,
            ssh_import: shell.ssh_import,
            server_form: shell.server_form,
            remote_picker: shell.remote_picker,
            new_space: self.workspace.new_space.is_some(),
            start_edit: self.workspace.new_space.as_ref().is_some_and(|d| d.start_edit.is_some()),
        }
    }
}

// ---- SettingsPort (frozen in P0.4; implemented by task 3.8)

impl SettingsPort for AppModel {
    fn text_scale(&self) -> TextScale {
        crate::density::TextScale::new(self.settings.density, self.settings.text_zoom)
    }

    /// Lay out the columns of the Canvas, which shows every column of the
    /// lines and the Log Space: the fixed ones, Source and Stream where the
    /// open view has them, and a Field Column for every Detected Field.
    fn sync_view_columns(&mut self) {
        self.settings.formats.view_fields = self.format_fields_in_view();
        let fields = self.with_columns(|c| c.canvas_field_keys());
        let scale = self.text_scale();
        self.settings.column_layout.set_view_columns(Default::default(), fields, scale);
        self.sync_pane_columns();
    }

    /// Lay out the columns of the Focus Pane, which has its own switches in
    /// the Columns section.
    fn sync_pane_columns(&mut self) {
        let pane = self.with_columns(|c| c.pane_columns());
        let scale = self.text_scale();
        self.settings.column_layout.set_pane_columns(pane, scale);
    }

    /// Whether the Focus Pane shows the column `key` (its switch in the
    /// Columns section).
    fn column_shown(&self, key: &str) -> bool {
        self.with_columns(|c| c.shown(key))
    }

    /// The Detected Fields of the rows just put in the view: a file whose
    /// Line Index was built with other fields is indexed again.
    fn read_detected_fields(&mut self) {
        self.read_indexed_again_if_stale();
    }

    /// Read again, now, the cached files of `space` read with another format
    /// than theirs (a file loaded for the first time, a glob that matches).
    fn apply_log_formats(&mut self, _space: &LogSpace) {
        self.read_indexed_again_if_stale();
    }

    /// The files of `space` and the format each should be read with.
    fn wanted_formats(&self, space: &LogSpace) -> Vec<(String, Option<String>)> {
        self.settings.formats.wanted_formats(self.active_project(), space)
    }

    /// How lines are read beyond Auto-detect: the `key=value` Detected Fields
    /// whose switch is on.
    fn line_config(&mut self) -> Arc<LineConfig> {
        let settings = self.column_settings();
        self.settings.line_cache.config(&settings)
    }

    /// The Focus Pane's notice when a Filter condition on a column no longer
    /// read is why no line passes.
    fn unread_filter_notice(&self) -> Option<FocusPaneNotice> {
        self.query.filter_state.columns.iter().filter(|c| c.is_active() && !c.hide).find_map(|c| {
            let reason = self.unread_column(&c.column)?;
            (reason != core::line_config::UnreadReason::NotRead).then(|| FocusPaneNotice::UnreadColumn {
                key: c.column.clone(),
                name: crate::columns::default_name(&c.column).to_string(),
                reason: reason.text().to_string(),
                can_turn_on: reason.can_turn_on(),
            })
        })
    }

    /// Run a Command, from the Command Palette or a Shortcut. What belongs to
    /// this group is done here; the rest goes through the owner's port, or
    /// (where the owner has none) out as `Effect::Run` for the shell.
    fn execute_command(&mut self, command: Command, cx: &mut Cx) {
        let palette_was_open = self.settings.is_palette_open;
        self.settings.is_palette_open = false;
        let settings_effect = |cx: &mut Cx, e: SettingsEffect| cx.emit(Effect::Group(GroupEffect::Settings(e)));
        match command {
            Command::NextMatch => self.jump_next_match(cx),
            Command::PrevMatch => self.jump_prev_match(cx),
            Command::CommandPalette => {
                self.settings.is_palette_open = core::palette::is_open_after(command, palette_was_open);
                cx.notify();
            }
            Command::OpenSettings => settings_effect(cx, SettingsEffect::OpenSettings),
            Command::OpenKeymap => {
                self.settings.settings_section = core::settings::SettingsSection::Keymap;
                settings_effect(cx, SettingsEffect::OpenSettings);
            }
            Command::ToggleSearch => self.activate_search(cx),
            Command::ToggleFocusPane => self.toggle_focus_pane(cx),
            Command::MoveFocusToWindow => self.move_focus_to_window(cx),
            Command::ToggleFindFilter => self.toggle_find_filter(cx),
            Command::ToggleSearchHighlight => self.toggle_search_highlight(cx),
            Command::ColorSelection => settings_effect(cx, SettingsEffect::ColorSelection),
            Command::ToggleValueColors => self.toggle_value_colors(cx),
            Command::ToggleSyntaxColor => self.toggle_syntax_color(cx),
            Command::ToggleHistogram => {
                let show = !self.workspace.workspace_state.show_histogram;
                self.set_show_histogram(show, cx);
            }
            Command::ToggleMinimap => {
                let show = !self.settings.show_minimap;
                self.set_show_minimap(show, cx);
            }
            Command::ToggleFilter => self.toggle_filter_builder(cx),
            Command::CopyFocusLines => self.copy_focus_pane_lines(cx),
            Command::SaveFocusLines => self.save_focus_pane_lines(cx),
            Command::ZoomIn => self.zoom_text(1, cx),
            Command::ZoomOut => self.zoom_text(-1, cx),
            Command::ResetZoom => self.set_text_zoom(0, cx),
            Command::GoToLine => self.open_go_to_line(cx),
            Command::SetComfortable | Command::SetCompact | Command::SetUltraCompact => {
                // Not saved with the session, as before.
                self.settings.density = match command {
                    Command::SetComfortable => Density::Comfortable,
                    Command::SetCompact => Density::Compact,
                    _ => Density::UltraCompact,
                };
                let scale = self.text_scale();
                self.settings.column_layout.update_density(scale);
                cx.notify();
            }
            Command::ManageServers => self.open_servers_dialog(cx),
            Command::ToggleFollow => self.toggle_follow(cx),
            Command::TogglePause => self.toggle_pause(cx),
            Command::ClearFile => self.request_clear_current_file(cx),
            Command::ToggleRawParsed => self.toggle_view_mode(cx),
            Command::UnpinAllColumns => {
                self.settings.column_layout.unpin_all();
                cx.notify();
            }
            // Owned by 3.2 (tabs, sidebars, Log Spaces, scratch), 3.3 (Markers),
            // 3.4 (errors), 3.6 (panels, Inspector) and 3.7 (Open in Full):
            // none has a port, so the shell calls their command.
            Command::ToggleSidebar
            | Command::ToggleContextSidebar
            | Command::CloseTab
            | Command::CloseOtherTabs
            | Command::ShowHighlights
            | Command::GoNextError
            | Command::GoPrevError
            | Command::GoNextMarker
            | Command::GoPrevMarker
            | Command::GoNextBookmark
            | Command::GoPrevBookmark
            | Command::GoNextBreak
            | Command::GoPrevBreak
            | Command::OpenInFull
            | Command::ToggleInspector
            | Command::ToggleInspectorPretty
            | Command::ShowSearchHistory
            | Command::ShowFindHistory
            | Command::LoadDemo
            | Command::FocusFind
            | Command::NewLogSpace
            | Command::SaveScratch
            | Command::ToggleProjectSwitcher => settings_effect(cx, SettingsEffect::Run(command)),
        }
    }

    /// Close the topmost open dialog as its Cancel would, innermost first.
    /// Returns whether one was open; the Cancel itself is the owner's
    /// (`Effect::CloseDialog`).
    fn close_top_dialog(&mut self, cx: &mut Cx) -> bool {
        let open = self.dialog_flags();
        match core::keyboard::top_dialog(&open) {
            Some(dialog) => {
                cx.emit(Effect::Group(GroupEffect::Settings(SettingsEffect::CloseDialog(dialog))));
                true
            }
            None => false,
        }
    }
}
