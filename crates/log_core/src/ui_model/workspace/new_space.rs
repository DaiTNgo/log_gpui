//! The New Log Space dialog: its kind switch, the lists of the Static and the
//! Live step, the name (suggested from the first item listed, until the user
//! types one) and the Starting Time of a chosen Remote File.
//!
//! The remote items of the Live step belong to the sources group; what this
//! needs of them (the first one, for the suggested name) is passed in.

use crate::workspace::new_space::{self, LiveCounts, NewLogSpaceForm, NewSpaceKind, PendingSource};
use crate::workspace::project::Project;

/// Changing the Starting Time of a Remote File chosen for the New Log Space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartEdit {
    /// `(server id, path)` of the file.
    pub key: (String, String),
    /// `server:path`, for the title.
    pub label: String,
    /// What the field holds.
    pub text: String,
}

impl StartEdit {
    /// Why Save is off, if it is.
    pub fn error(&self) -> Option<String> {
        let text = self.text.trim();
        (!text.is_empty() && !crate::remote::starting_time::is_readable(text))
            .then(|| crate::remote::starting_time::StartError::Invalid.to_string())
    }
}

/// What saving the Starting Time asks of the remote list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartSaved {
    /// The file keeps this Starting Time.
    Set { key: (String, String), text: String },
    /// An empty field: the file reads its last lines again.
    Cleared { key: (String, String) },
}

/// State of the New Log Space dialog.
#[derive(Debug, Clone)]
pub struct NewSpaceModel {
    /// The name, and the list of the Static step.
    pub form: NewLogSpaceForm,
    /// The local files of the Live step (only its list is used); its remote
    /// ones are in the sources group's state.
    pub live_form: NewLogSpaceForm,
    /// The kind of Log Space Create makes; the other kinds keep their lists.
    pub kind: NewSpaceKind,
    /// The path the Local name is suggested from: the first one added while
    /// the list was empty (a folder gives its own name).
    pub local_first: Option<String>,
    /// The name last put in the field by the dialog itself.
    suggested: Option<String>,
    /// A name to put in the field at the next render: suggested from the
    /// first file added while the field was empty.
    pending_name: Option<String>,
    /// The Starting Time of one chosen Remote File, being changed.
    pub start_edit: Option<StartEdit>,
}

impl NewSpaceModel {
    /// A dialog on `kind`, with `form` as its list of local files.
    pub fn new(form: NewLogSpaceForm, kind: NewSpaceKind) -> Self {
        let local_first = form.files.first().map(|f| match &f.source {
            PendingSource::Disk(path) => path.clone(),
            PendingSource::Entry { archive, .. } => archive.clone(),
        });
        Self {
            form,
            live_form: NewLogSpaceForm::new(),
            kind,
            local_first,
            suggested: None,
            pending_name: None,
            start_edit: None,
        }
    }

    /// Switch the kind of Log Space to create. Only the kind changes: no
    /// list is emptied. `true` if it changed.
    pub fn set_kind(&mut self, kind: NewSpaceKind) -> bool {
        if self.kind == kind {
            return false;
        }
        self.kind = kind;
        true
    }

    /// The kind `delta` steps from the current one, stopping at the ends of
    /// the switch (`None` there).
    pub fn stepped_kind(&self, delta: isize) -> Option<NewSpaceKind> {
        NewSpaceKind::from_index(self.kind.index().saturating_add_signed(delta))
    }

    /// The first item of the list the dialog shows, for the suggested name.
    /// `first_remote` is the first Remote File or Glob chosen, if any.
    fn first_item_of_shown_list(&self, first_remote: Option<String>) -> Option<String> {
        match self.kind {
            NewSpaceKind::Scratch => None,
            NewSpaceKind::Static => self.local_first.clone(),
            // A local file first: it is listed above the remote ones.
            NewSpaceKind::Live => self
                .live_form
                .files
                .first()
                .and_then(|f| match &f.source {
                    PendingSource::Disk(path) => Some(path.clone()),
                    PendingSource::Entry { .. } => None,
                })
                .or(first_remote),
        }
    }

    /// Put the suggested name for the kind showing in the field, unless the
    /// user typed one: the field is empty or still holds the last suggestion.
    pub fn refresh_suggested_name(&mut self, project: &Project, first_remote: Option<String>) {
        let first = self.first_item_of_shown_list(first_remote);
        let name = self.form.name.trim();
        let untouched = name.is_empty() || self.suggested.as_deref() == Some(name);
        if !untouched {
            return;
        }
        let suggestion = new_space::suggested_name(self.kind, first.as_deref(), project);
        let text = suggestion.clone().unwrap_or_default();
        self.form.set_name(&text);
        self.pending_name = Some(text);
        self.suggested = suggestion;
    }

    /// A name for the field to show at the next render, once.
    pub fn take_pending_name(&mut self) -> Option<String> {
        self.pending_name.take()
    }

    /// The user typed `name` in the name field.
    pub fn name_typed(&mut self, name: &str) {
        self.form.set_name(name);
    }

    /// Dropped or picked paths go to the Static list (whatever list was
    /// showing). The Archives among them, to list in the background.
    pub fn add_paths(&mut self, paths: &[String]) -> Vec<(String, crate::archive::ArchiveKind)> {
        self.kind = NewSpaceKind::Static;
        if self.form.files.is_empty() {
            self.local_first = paths.first().cloned();
        }
        self.form.begin_paths(paths)
    }

    /// Add dropped or picked paths to the local files of the Live step.
    pub fn add_live_paths(&mut self, paths: &[String]) {
        self.live_form.add_live_paths(paths);
    }

    pub fn remove_live_file(&mut self, index: usize) {
        self.live_form.remove_file(index);
    }

    pub fn remove_file(&mut self, index: usize) {
        self.form.remove_file(index);
        if self.form.files.is_empty() {
            self.local_first = None;
        }
    }

    /// What the Live step lists locally, counted for Create (the remote
    /// counts are added by the caller).
    pub fn live_counts(&self, files: usize, globs: usize, commands: usize) -> LiveCounts {
        LiveCounts { local: self.live_form.importable_sources().len(), files, globs, commands }
    }

    /// Change the Starting Time of a chosen Remote File (`text` is the one
    /// it has now, or empty).
    pub fn edit_start(&mut self, key: (String, String), label: String, text: String) {
        self.start_edit = Some(StartEdit { key, label, text });
    }

    /// The Starting Time field changed.
    pub fn start_typed(&mut self, text: &str) {
        if let Some(edit) = self.start_edit.as_mut() {
            edit.text = text.to_string();
        }
    }

    /// Save: the file keeps the Starting Time typed; an empty field reads
    /// its last lines again. `None` if nothing is edited or the text is not
    /// a Starting Time (Save is off).
    pub fn save_start(&mut self) -> Option<StartSaved> {
        let edit = self.start_edit.as_ref()?;
        if edit.error().is_some() {
            return None;
        }
        let text = edit.text.trim().to_string();
        let key = edit.key.clone();
        self.start_edit = None;
        Some(if text.is_empty() { StartSaved::Cleared { key } } else { StartSaved::Set { key, text } })
    }

    pub fn cancel_start(&mut self) {
        self.start_edit = None;
    }
}
