//! A single-line text input as plain state. Replaces `Entity<InputState>`:
//! the model owns value and selection, the shell mirrors them into the native
//! control and sends what the user typed back as commands.

use super::{focus, histogram, query, settings, sources, view, workspace};
use crate::text::Text;
use std::ops::Range;

/// Names a text input so a command can say "focus this" or "write this
/// there" (`Effect::Focus`, `Effect::SetText`) and the shell can find the
/// control. A group needing a field the list lacks adds a variant to its own
/// `Field` enum, not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldId {
    /// The Search field of the toolbar.
    Search,
    /// Focus Find, in the Focus Pane or in the Focus Window.
    FocusFind,
    SettingsSearch,
    ColumnsQuery,
    /// Narrows the value list of the New rule form.
    RuleSearch,
    GoTo,
    CommandPalette,
    /// Search inside the Filter value list.
    FilterValueSearch,
    TimeFrom,
    TimeTo,
    /// Inline rename of a sidebar row.
    Rename,
    Group(GroupField),
}

/// Fields owned by one group (`ui_model/<dir>/mod.rs`, `Field`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GroupField {
    Workspace(workspace::Field),
    View(view::Field),
    Query(query::Field),
    Histogram(histogram::Field),
    Focus(focus::Field),
    Sources(sources::Field),
    Settings(settings::Field),
}

/// What an input reports (`InputEvent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldEvent {
    Change,
    PressEnter { shift: bool },
    Blur,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextField {
    value: Text,
    /// Byte range; empty is a caret.
    selection: Range<usize>,
    pub placeholder: Text,
    /// Bumped by every write the model makes: the shell rewrites its control
    /// when this differs from the one it last showed.
    revision: u64,
}

impl TextField {
    pub fn new(placeholder: impl Into<Text>) -> Self {
        Self { placeholder: placeholder.into(), ..Self::default() }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_empty(&self) -> bool {
        self.value.is_empty()
    }

    /// The model writes the text (`set_value`); the caret goes to its end.
    pub fn set_value(&mut self, text: impl Into<Text>) {
        let text = text.into();
        if text == self.value {
            return;
        }
        self.selection = text.len()..text.len();
        self.value = text;
        self.revision += 1;
    }

    /// The user edited the control: its new text and selection. Does not
    /// bump the revision (the control already shows it). `true` if the text
    /// changed, i.e. the caller should handle `FieldEvent::Change`.
    pub fn edited(&mut self, text: &str, selection: Range<usize>) -> bool {
        let changed = self.value != text;
        if changed {
            self.value = Text::new(text);
        }
        self.selection = clamp(selection, self.value.len());
        changed
    }

    pub fn set_selection(&mut self, selection: Range<usize>) {
        self.selection = clamp(selection, self.value.len());
    }

    pub fn selected_text(&self) -> &str {
        self.value.get(self.selection.clone()).unwrap_or("")
    }
}

fn clamp(r: Range<usize>, len: usize) -> Range<usize> {
    r.start.min(len)..r.end.min(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_a_value_moves_the_caret_and_bumps_the_revision() {
        let mut f = TextField::new("Search…");
        assert_eq!(f.placeholder, "Search…");
        f.set_value("timeout");
        assert_eq!(f.value(), "timeout");
        assert_eq!(f.selection(), 7..7);
        assert_eq!(f.revision(), 1);
        f.set_value("timeout");
        assert_eq!(f.revision(), 1, "the same text is not a write");
    }

    #[test]
    fn an_edit_from_the_control_changes_the_text_but_not_the_revision() {
        let mut f = TextField::new("");
        assert!(f.edited("abc", 1..3));
        assert_eq!((f.value(), f.selection(), f.revision()), ("abc", 1..3, 0));
        assert_eq!(f.selected_text(), "bc");
        assert!(!f.edited("abc", 0..99), "only the selection moved");
        assert_eq!(f.selection(), 0..3, "selection is clamped to the text");
    }

    #[test]
    fn field_ids_compare() {
        assert_eq!(FieldId::Search, FieldId::Search);
        assert_ne!(FieldId::Search, FieldId::FocusFind);
    }
}
