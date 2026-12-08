//! Logic: Log Formats. The library lives beside the Servers and is shared by
//! every Project; which format a Log Space or Source File uses belongs to the
//! Project. Each cached file remembers the format it was read with; a file
//! whose format changed is read again from its stored lines (in the
//! background when the user changes it), keeping line numbers and Markers.

use super::AppView;
use crate::log_format::{CompiledFormat, FormatChoice, LogFormat};
use crate::workspace::log_space::LogSpace;
use gpui::Context;
use log_core::ui_model::ports::SettingsPort as _;
use std::sync::Arc;

pub use log_core::ui_model::settings::formats::{FormatLibrary, FormatUse};

impl AppView {
    pub fn log_formats(&self) -> &[LogFormat] {
        &self.model.settings.formats.store.formats
    }

    /// The files of `space` and the format each should be read with.
    pub(crate) fn wanted_formats(&self, space: &LogSpace) -> Vec<(String, Option<String>)> {
        self.model.wanted_formats(space)
    }

    /// Read again, now, the cached files of `space` read with another format
    /// than theirs (a file loaded for the first time, a glob that matches):
    /// a file read through its Line Index is read again from the file.
    pub(crate) fn apply_log_formats(&mut self, _space: &LogSpace) {
        self.read_indexed_again_if_stale();
    }

    /// Read the open Log Space's files whose format changed again, in the
    /// background (Indexing), then rebuild the view (time order, Filter
    /// columns).
    pub(crate) fn reread_formats(&mut self, cx: &mut Context<Self>) {
        if self.read_indexed_again_if_stale() {
            self.start_queued_loads(cx);
        }
        self.model.settings.formats.finish_reading();
        self.rebuild_open_view_keeping_position(cx);
    }

    /// The format chosen by hand for a Log Space (`None`: not chosen).
    pub fn space_format_choice(&self, space_id: &str) -> Option<FormatChoice> {
        self.active_project()?.format_choices.spaces.get(space_id).cloned()
    }

    pub fn file_format_choice(&self, file_id: &str) -> Option<FormatChoice> {
        self.active_project()?.format_choices.files.get(file_id).cloned()
    }

    /// Choose the Log Format of a Log Space (`None`: leave it to the globs).
    pub fn set_space_format(&mut self, space_id: &str, choice: Option<FormatChoice>, cx: &mut Context<Self>) {
        let Some(project) = self.active_project_mut() else { return };
        match choice {
            Some(c) => project.format_choices.spaces.insert(space_id.to_string(), c),
            None => project.format_choices.spaces.remove(space_id),
        };
        self.schedule_session_save(cx);
        self.reread_formats(cx);
    }

    /// Choose the Log Format of one Source File (`None`: as its Log Space).
    pub fn set_file_format(&mut self, file_id: &str, choice: Option<FormatChoice>, cx: &mut Context<Self>) {
        let Some(project) = self.active_project_mut() else { return };
        match choice {
            Some(c) => project.format_choices.files.insert(file_id.to_string(), c),
            None => project.format_choices.files.remove(file_id),
        };
        self.schedule_session_save(cx);
        self.reread_formats(cx);
    }

    /// The Log Formats the open view's files are read with, in file order.
    pub fn formats_in_view(&mut self) -> Vec<(String, Arc<CompiledFormat>)> {
        self.model.formats_in_view()
    }

    /// The fields of the formats in use that become Field Columns, in
    /// template order.
    pub fn format_fields_in_view(&mut self) -> Vec<String> {
        self.model.format_fields_in_view()
    }

    // ── The library ─────────────────────────────────────────────────────────

    /// Save a format (a new one when `id` is `None`); returns its id. Files
    /// read with it are read again.
    pub fn save_log_format(
        &mut self,
        id: Option<&str>,
        name: &str,
        template: &str,
        globs: Vec<String>,
        cx: &mut Context<Self>,
    ) -> String {
        let id = match id {
            Some(id) => {
                self.model.settings.formats.store.update(id, name, template, globs);
                id.to_string()
            }
            None => self.model.settings.formats.store.add(name, template, globs),
        };
        self.model.settings.formats.save();
        self.forget_format_reads(&id);
        self.reread_formats(cx);
        id
    }

    /// Files read with format `id` must be read again: its template changed.
    fn forget_format_reads(&mut self, id: &str) {
        for parsed in self.model.workspace.parsed_files.values_mut() {
            if parsed.format_id.as_deref() == Some(id) {
                parsed.format_id = Some(String::new());
            }
        }
    }

    pub fn duplicate_log_format(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.model.settings.formats.store.duplicate(id).is_some() {
            self.model.settings.formats.save();
            cx.notify();
        }
    }

    /// Where the format `id` is chosen, in every Project.
    pub fn log_format_uses(&self, id: &str) -> Vec<FormatUse> {
        log_core::ui_model::settings::formats::log_format_uses(&self.model.workspace.workspace_state.projects, id)
    }

    /// Delete a format, asking first when a Log Space or file uses it.
    pub fn request_delete_log_format(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.log_format_uses(id).is_empty() {
            self.delete_log_format(id, cx);
        } else {
            self.model.workspace.confirm = Some(super::ConfirmAction::DeleteLogFormat { format_id: id.to_string() });
            cx.notify();
        }
    }

    /// Delete a format; the places that chose it go back to Auto-detect.
    pub fn delete_log_format(&mut self, id: &str, cx: &mut Context<Self>) {
        self.model.settings.formats.store.remove(id);
        self.model.settings.formats.save();
        for p in &mut self.model.workspace.workspace_state.projects {
            p.format_choices.forget(id);
        }
        self.schedule_session_save(cx);
        self.reread_formats(cx);
    }
}
