use crate::highlight::HighlightRule;
use crate::palette::RecentColors;
pub use crate::workspace::log_space::{
    ImportOutcome, LogFile, LogSpace, LogSpaceKind, RemoveFileError, SpaceNameError, StoredMarker,
    WrongKind, validate_space_name,
};
use serde::{Deserialize, Serialize};

/// Identifiable color accent badge assigned to a Project for at-a-glance
/// environment recognition across triage contexts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProjectColorAccent {
    Blue,
    Green,
    Amber,
    Purple,
    Red,
    Cyan,
}

impl ProjectColorAccent {
    pub const ALL: [ProjectColorAccent; 6] = [
        ProjectColorAccent::Blue,
        ProjectColorAccent::Green,
        ProjectColorAccent::Amber,
        ProjectColorAccent::Purple,
        ProjectColorAccent::Red,
        ProjectColorAccent::Cyan,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            ProjectColorAccent::Blue => "Blue",
            ProjectColorAccent::Green => "Green",
            ProjectColorAccent::Amber => "Amber",
            ProjectColorAccent::Purple => "Purple",
            ProjectColorAccent::Red => "Red",
            ProjectColorAccent::Cyan => "Cyan",
        }
    }

    /// HTML/CSS-style hex color used for the badge swatch.
    pub fn hex(&self) -> &'static str {
        match self {
            ProjectColorAccent::Blue => "#3B82F6",
            ProjectColorAccent::Green => "#22C55E",
            ProjectColorAccent::Amber => "#F59E0B",
            ProjectColorAccent::Purple => "#A855F7",
            ProjectColorAccent::Red => "#EF4444",
            ProjectColorAccent::Cyan => "#06B6D4",
        }
    }
}

/// A Project is the root unit of persistence and isolation: it owns Log
/// Spaces. Projects never share state with each other.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    /// Stable unique project identifier.
    pub id: String,
    /// Display name (e.g. "Payment Service").
    pub name: String,
    /// Color accent badge for environment recognition.
    pub color: ProjectColorAccent,
    /// Log Spaces owned by this project.
    pub log_spaces: Vec<LogSpace>,
    /// Highlight Rules shared by every Log Space of the project, in priority
    /// order (the first rule that matches a row paints it).
    #[serde(default)]
    pub highlight_rules: Vec<HighlightRule>,
    /// Text Highlights shared by every Log Space of the project.
    #[serde(default)]
    pub text_highlights: Vec<crate::text_highlight::TextHighlight>,
    /// The colors used most recently for Markers, Text Highlights and
    /// Highlight Rules.
    #[serde(default)]
    pub recent_colors: RecentColors,
    /// The Columns section: the columns the Focus Pane shows.
    #[serde(default)]
    pub columns: crate::columns::ColumnSettings,
    /// Log Formats chosen by hand for Log Spaces and Source Files.
    #[serde(default)]
    pub format_choices: crate::log_format::FormatChoices,
    /// Recent Search Expressions, newest first.
    #[serde(default)]
    pub search_history: crate::search_history::SearchHistory,
    /// Recent Focus Find expressions, newest first.
    #[serde(default)]
    pub find_history: crate::search_history::SearchHistory,
}

impl Project {
    pub fn new(id: String, name: String, color: ProjectColorAccent) -> Self {
        Self {
            id,
            name,
            color,
            log_spaces: Vec::new(),
            highlight_rules: Vec::new(),
            text_highlights: Vec::new(),
            recent_colors: RecentColors::new(),
            columns: Default::default(),
            format_choices: Default::default(),
            search_history: Default::default(),
            find_history: Default::default(),
        }
    }

    pub fn log_space(&self, space_id: &str) -> Option<&LogSpace> {
        self.log_spaces.iter().find(|s| s.id == space_id)
    }

    fn log_space_mut(&mut self, space_id: &str) -> Option<&mut LogSpace> {
        self.log_spaces.iter_mut().find(|s| s.id == space_id)
    }

    /// Find a file of any Log Space of this project.
    pub fn file(&self, space_id: &str, file_id: &str) -> Option<&LogFile> {
        self.log_space(space_id).and_then(|s| s.file(file_id))
    }

    /// Create a Log Space. The name is trimmed; it must be non-blank and not
    /// used by another Log Space of this project.
    #[cfg(test)]
    pub(crate) fn create_log_space(
        &mut self,
        name: &str,
        kind: LogSpaceKind,
    ) -> Result<&mut LogSpace, SpaceNameError> {
        let name = validate_space_name(name, self.log_spaces.iter().map(|s| s.name.as_str()))?;
        let base = format!("{}--{}", self.id, slug_project_id(&name));
        let mut id = base.clone();
        let mut n = 2;
        while self.log_spaces.iter().any(|s| s.id == id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        self.log_spaces.push(LogSpace::new(id, name, kind));
        Ok(self.log_spaces.last_mut().expect("just pushed"))
    }

    /// Remove a Log Space. Its files on disk are untouched.
    pub fn remove_log_space(&mut self, space_id: &str) -> Option<LogSpace> {
        let pos = self.log_spaces.iter().position(|s| s.id == space_id)?;
        Some(self.log_spaces.remove(pos))
    }

    /// Remove a file from a Log Space.
    pub fn remove_file(
        &mut self,
        space_id: &str,
        file_id: &str,
    ) -> Result<LogFile, RemoveFileError> {
        self.log_space_mut(space_id).ok_or(RemoveFileError::NotFound)?.remove_file(file_id)
    }
}

/// Generates a stable unique project id from a name.
pub fn slug_project_id(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('-');
        }
    }
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "project".to_string()
    } else {
        trimmed.to_string()
    }
}