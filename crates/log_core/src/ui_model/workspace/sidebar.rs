//! The sidebar and its drawer, and which Projects and Log Spaces are open.

use crate::workspace::WorkspaceState;
use std::collections::HashSet;
use std::ops::{Deref, DerefMut};

/// Ids of the rows opened in the sidebar. Reads and writes like the
/// `HashSet` it holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expanded(HashSet<String>);

impl Deref for Expanded {
    type Target = HashSet<String>;
    fn deref(&self) -> &HashSet<String> {
        &self.0
    }
}

impl DerefMut for Expanded {
    fn deref_mut(&mut self) -> &mut HashSet<String> {
        &mut self.0
    }
}

impl Expanded {
    /// Open `id` if it is closed, close it if it is open.
    pub fn toggle(&mut self, id: &str) {
        if !self.0.remove(id) {
            self.0.insert(id.to_string());
        }
    }

    /// Header action: collapse every Project, or open all when none is open.
    pub fn toggle_all_projects(&mut self, state: &WorkspaceState) {
        if self.0.is_empty() {
            self.expand_all_projects(state);
        } else {
            self.0.clear();
        }
    }

    pub fn expand_all_projects(&mut self, state: &WorkspaceState) {
        for project in &state.projects {
            self.0.insert(project.id.clone());
        }
    }
}

impl FromIterator<String> for Expanded {
    fn from_iter<I: IntoIterator<Item = String>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}
