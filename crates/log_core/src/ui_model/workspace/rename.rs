//! The inline rename of a Project, a Log Space or a scratch file in the
//! sidebar. Only one row is renamed at a time. Enter (or losing focus)
//! commits, Escape cancels.

use crate::text::Text;
use crate::ui_model::text_field::{FieldEvent, TextField};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameTarget {
    Project { id: String },
    LogSpace { project_id: String, space_id: String },
    /// A scratch file of a Log Space (Imported files are never renamed).
    File { project_id: String, space_id: String, file_id: String },
}

/// What a row asks of the model once the user is done typing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameOutcome {
    /// Nothing to do yet.
    Pending,
    /// Rename `target` to `name` (the caller trims and ignores blanks).
    Commit { target: RenameTarget, name: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenameState {
    pub target: RenameTarget,
    pub field: TextField,
    /// Blur only commits once the field actually received focus.
    has_focused: bool,
}

impl RenameState {
    /// Start renaming `target`, its name in a field with all of it selected.
    pub fn begin(target: RenameTarget, current_name: impl Into<Text>) -> Self {
        let mut field = TextField::default();
        field.set_value(current_name);
        field.set_selection(0..field.value().len());
        Self { target, field, has_focused: false }
    }

    /// The field reported `event` (its text and selection are stored already,
    /// with `TextField::edited`). The state goes on if it is `Some`.
    pub fn field_event(self, event: FieldEvent) -> (Option<Self>, RenameOutcome) {
        match event {
            FieldEvent::PressEnter { .. } => (None, self.commit()),
            FieldEvent::Blur if self.has_focused => (None, self.commit()),
            _ => (Some(self), RenameOutcome::Pending),
        }
    }

    /// The field took the focus.
    pub fn focused(&mut self) {
        self.has_focused = true;
    }

    pub fn commit(self) -> RenameOutcome {
        RenameOutcome::Commit { name: self.field.value().to_string(), target: self.target }
    }
}
