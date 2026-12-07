//! Logic: the Log Format editor. The template is compiled at every keystroke
//! and previewed on real lines of the open view, each field in its own color;
//! while the template is not usable the preview keeps the last usable one and
//! Save is off, and the error shows only once the user stops typing (rule 40).

use super::AppView;
use crate::log_format::BUILT_IN;
use crate::pattern_field::SETTLE;
use gpui::{AppContext as _, Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use log_core::ui_model::settings::format_editor::FormatEditorModel;

/// The editor: the plain model (`log_core::ui_model::settings::format_editor`)
/// and the three GPUI inputs that hold what the user types. Reads like the
/// model (`editor.preview`, `editor.can_save()`).
pub struct FormatEditor {
    pub model: FormatEditorModel,
    pub name_input: Entity<InputState>,
    pub template_input: Entity<InputState>,
    /// File name globs, separated by commas.
    pub globs_input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl std::ops::Deref for FormatEditor {
    type Target = FormatEditorModel;

    fn deref(&self) -> &FormatEditorModel {
        &self.model
    }
}

impl std::ops::DerefMut for FormatEditor {
    fn deref_mut(&mut self) -> &mut FormatEditorModel {
        &mut self.model
    }
}

impl AppView {
    /// Open the editor on the format `id`, or on a new one.
    pub fn open_format_editor(
        &mut self,
        id: Option<&str>,
        apply_to_space: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let existing = id.and_then(|id| self.model.settings.formats.store.get(id)).cloned();
        let (name, template, globs) = match &existing {
            Some(f) => (f.name.clone(), f.template.clone(), f.globs.join(", ")),
            None => (String::new(), String::new(), String::new()),
        };
        let name_input = cx.new(|cx| InputState::new(window, cx).placeholder("Format name").default_value(name));
        let template_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("%{TIMESTAMP:timestamp} [%{LEVEL:level}] %{GREEDY:message}")
                .default_value(template)
        });
        let globs_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("File names it reads on its own, e.g. access*.log").default_value(globs));
        let subscriptions = vec![
            cx.subscribe(&name_input, |this: &mut Self, _, event: &InputEvent, cx| match event {
                InputEvent::Change => this.format_name_changed(cx),
                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    if let Some(e) = this.model.settings.format_editor.as_mut() {
                        e.name.leave();
                        cx.notify();
                    }
                }
                _ => {}
            }),
            cx.subscribe(&template_input, |this: &mut Self, _, event: &InputEvent, cx| match event {
                InputEvent::Change => this.format_template_changed(cx),
                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    if let Some(e) = this.model.settings.format_editor.as_mut() {
                        e.template.leave();
                        cx.notify();
                    }
                }
                _ => {}
            }),
        ];
        let focus = if existing.is_some() { template_input.clone() } else { name_input.clone() };
        focus.update(cx, |s, cx| s.focus(window, cx));
        self.model.settings.format_editor = Some(FormatEditor {
            model: FormatEditorModel::new(existing.map(|f| f.id), apply_to_space),
            name_input,
            template_input,
            globs_input,
            _subscriptions: subscriptions,
        });
        self.format_name_changed(cx);
        self.format_template_changed(cx);
    }

    /// "Log Format…" of a Log Space (`file_id` `None`) or of a Source File:
    /// the editor opens on the Log Format that applies; with none, on a new
    /// one whose template is a sample line of the file, read by the format
    /// once saved (by the file, or by the Log Space).
    pub fn edit_log_format(&mut self, space_id: &str, file_id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.applied_format_id(space_id, file_id) {
            self.open_format_editor(Some(&id), None, window, cx);
            return;
        }
        let sample = self.sample_line(space_id, file_id);
        let apply_to_space = file_id.is_none().then(|| space_id.to_string());
        self.open_format_editor(None, apply_to_space, window, cx);
        if let Some(editor) = self.model.settings.format_editor.as_mut() {
            editor.apply_to_file = file_id.map(str::to_string);
        }
        if let Some(line) = sample {
            if let Some(input) = self.model.settings.format_editor.as_ref().map(|e| e.template_input.clone()) {
                input.update(cx, |s, cx| s.set_value(line, window, cx));
            }
            self.format_template_changed(cx);
        }
    }

    /// The Log Space and Source File of the line at `row` of the open view,
    /// when it is a Log Space's.
    pub fn log_format_target_of_row(&self, row: usize) -> Option<(String, String)> {
        let file = self.rows().file_id(self.row_at(row)?)?;
        let space = self.active_space()?;
        space.file(file)?;
        Some((space.id.clone(), file.to_string()))
    }

    /// "Log Format…" on a cell of the row `row` of the open view: the editor
    /// on the Log Format of that line's file, with the line as the sample.
    pub fn edit_log_format_of_row(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((space, file)) = self.log_format_target_of_row(row) else { return };
        self.edit_log_format(&space, Some(&file), window, cx);
    }

    /// The Log Format a Source File is read with (a Log Space: the one chosen
    /// for it, else the one of its first file that has one).
    fn applied_format_id(&self, space_id: &str, file_id: Option<&str>) -> Option<String> {
        let project = self.active_project()?;
        log_core::ui_model::settings::formats::applied_format_id(&self.model.settings.formats.store, project, space_id, file_id)
    }

    /// The first line of the file that is not a Continuation Line (of a
    /// Log Space: of its first file that has one).
    fn sample_line(&self, space_id: &str, file_id: Option<&str>) -> Option<String> {
        let space = self.active_project()?.log_spaces.iter().find(|s| s.id == space_id)?;
        let first = |id: &str| {
            let lines = self.model.workspace.parsed_files.get(id)?.file_entries();
            let at = (0..lines.len()).find(|&i| !lines.continues(i))?;
            lines.get(at).map(|e| e.raw_line.to_string())
        };
        match file_id {
            Some(id) => first(id),
            None => space.files.iter().find_map(|f| first(&f.file_id)),
        }
    }

    /// A line of the preview was clicked: the view goes to it, the editor
    /// stays open.
    pub fn jump_to_preview_line(&mut self, entry_ix: usize, cx: &mut Context<Self>) {
        if let Some(pos) = self.row_at(entry_ix) {
            self.jump_to_row(pos, cx);
        }
    }

    pub fn close_format_editor(&mut self, cx: &mut Context<Self>) {
        if self.model.settings.format_editor.take().is_some() {
            cx.notify();
        }
    }

    fn format_name_changed(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.model.settings.format_editor.as_mut() else { return };
        let name = editor.name_input.read(cx).value().to_string();
        let edit = editor.model.name_changed(&name, &self.model.settings.formats.store.formats);
        self.settle_format_field(edit, false, cx);
        cx.notify();
    }

    /// Where the preview starts: the selected row (else the top).
    fn format_preview_start(&self) -> usize {
        let len = self.model.workspace.view.len();
        self.model.view.selected_row_pos.filter(|&p| p < len).unwrap_or(0)
    }

    fn format_template_changed(&mut self, cx: &mut Context<Self>) {
        let start = self.format_preview_start();
        let Some(editor) = self.model.settings.format_editor.as_mut() else { return };
        let text = editor.template_input.read(cx).value().to_string();
        let rows = self.model.workspace.view.bind(&self.model.workspace.parsed_files);
        let edit = editor.model.template_changed(&text, &rows, start);
        self.settle_format_field(edit, true, cx);
        cx.notify();
    }

    fn settle_format_field(&mut self, edit: u64, template: bool, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            this.update(cx, |this, cx| {
                let Some(e) = this.model.settings.format_editor.as_mut() else { return };
                let shown = if template { e.settle_template(edit) } else { e.settle_name(edit) };
                if shown {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Copy a built-in template into the editor (it stays the user's own).
    pub fn use_built_in_format(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, template, globs)) = BUILT_IN.get(ix).copied() else { return };
        let Some(editor) = self.model.settings.format_editor.as_ref() else { return };
        let (name_input, template_input, globs_input) =
            (editor.name_input.clone(), editor.template_input.clone(), editor.globs_input.clone());
        if name_input.read(cx).value().trim().is_empty() {
            name_input.update(cx, |s, cx| s.set_value(name.to_string(), window, cx));
            self.format_name_changed(cx);
        }
        if globs_input.read(cx).value().trim().is_empty() {
            globs_input.update(cx, |s, cx| s.set_value(globs.to_string(), window, cx));
        }
        template_input.update(cx, |s, cx| s.set_value(template.to_string(), window, cx));
        self.format_template_changed(cx);
    }

    /// The view goes to the first line the template does not match.
    pub fn jump_to_first_unmatched(&mut self, cx: &mut Context<Self>) {
        let target = self.model.settings.format_editor.as_ref().and_then(|e| e.first_unmatched());
        if let Some(entry) = target {
            self.jump_to_preview_line(entry, cx);
        }
    }

    /// Save: only with a usable name and template.
    pub fn save_format_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.model.settings.format_editor.as_mut() else { return };
        let name = editor.name_input.read(cx).value().to_string();
        let template = editor.template_input.read(cx).value().to_string();
        let globs = editor.globs_input.read(cx).value().to_string();
        let Some(save) = editor.model.save(&name, &template, &globs) else {
            cx.notify();
            return;
        };
        self.model.settings.format_editor = None;
        let id = self.save_log_format(save.id.as_deref(), &save.name, &save.template, save.globs, cx);
        if let Some(space) = save.apply_to_space {
            self.set_space_format(&space, Some(crate::log_format::FormatChoice::Format(id.clone())), cx);
        }
        if let Some(file) = save.apply_to_file {
            self.set_file_format(&file, Some(crate::log_format::FormatChoice::Format(id)), cx);
        }
        cx.notify();
    }
}
