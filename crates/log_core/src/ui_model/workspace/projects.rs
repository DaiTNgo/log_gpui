//! The Project switcher, creating, removing and renaming Projects.

use crate::workspace::WorkspaceState;
use crate::workspace::project::ProjectColorAccent;

/// The Project switcher modal and the rename of one of its rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectsModel {
    pub switcher_open: bool,
    pub switcher_index: usize,
    /// The Project being renamed in the switcher, if any.
    pub renaming: Option<String>,
    pub rename_buffer: String,
}

impl ProjectsModel {
    /// Open the switcher on the active Project, or close it. `true` if it
    /// opened (the caller closes the palette then).
    pub fn toggle_switcher(&mut self, state: &WorkspaceState) -> bool {
        self.switcher_open = !self.switcher_open;
        if self.switcher_open {
            self.switcher_index = state.active_project_id.as_deref().and_then(|id| state.project_index(id)).unwrap_or(0);
            self.renaming = None;
            self.rename_buffer.clear();
        }
        self.switcher_open
    }

    /// The switcher closes, the rename ends.
    pub fn close_switcher(&mut self) {
        self.switcher_open = false;
        self.renaming = None;
        self.rename_buffer.clear();
    }

    /// Switching to the Project that is already open: just close.
    pub fn chose_active(&mut self) {
        self.switcher_open = false;
        self.renaming = None;
    }

    /// The Project `project_id` is open now.
    pub fn switched_to(&mut self, state: &WorkspaceState, project_id: &str) {
        self.switcher_index = state.project_index(project_id).unwrap_or(0);
        self.close_switcher();
    }

    /// A Project was removed: keep the cursor of the switcher inside it.
    pub fn removed(&mut self, state: &WorkspaceState) {
        let count = state.project_count();
        if self.switcher_index >= count {
            self.switcher_index = count.saturating_sub(1);
        }
    }

    pub fn begin_rename(&mut self, project_id: &str) {
        self.renaming = Some(project_id.to_string());
        self.rename_buffer.clear();
    }

    /// Feed a single character into the rename buffer (app-level key
    /// capture). `true` if it was taken.
    pub fn push_char(&mut self, key: &str) -> bool {
        if key.chars().count() == 1 && !self.rename_buffer.contains('\n') {
            self.rename_buffer.push_str(key);
            return true;
        }
        false
    }

    /// Rename the Project being renamed to the buffer (blank names are
    /// ignored); ends the rename.
    pub fn commit_rename(&mut self, state: &mut WorkspaceState) {
        let name = self.rename_buffer.trim().to_string();
        if let Some(id) = self.renaming.take() {
            if !name.is_empty() {
                state.rename_project(&id, &name);
            }
        }
        self.rename_buffer.clear();
    }
}

/// Whether a Project can be removed: never the last one.
pub fn can_remove_project(state: &WorkspaceState) -> bool {
    state.project_count() > 1
}

/// Rename a Project (blank names are ignored).
pub fn rename_project(state: &mut WorkspaceState, project_id: &str, name: &str) {
    let name = name.trim();
    if !name.is_empty() {
        state.rename_project(project_id, name);
    }
}

/// Make a Project named "New Project" (or "New Project N" when that is
/// taken), with the next color of the cycle.
pub fn create_new_project(state: &mut WorkspaceState) {
    let base = "New Project";
    let mut name = base.to_string();
    if state.project_named(&name) {
        let mut suffix = state.project_count() + 1;
        loop {
            name = format!("{base} {suffix}");
            if !state.project_named(&name) {
                break;
            }
            suffix += 1;
        }
    }
    let color = ProjectColorAccent::ALL[state.project_count() % ProjectColorAccent::ALL.len()];
    state.create_project(&name, color);
}
