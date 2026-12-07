//! The plain labels on the left of the status bar.

use crate::count::format_count;

/// What the labels are made of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusBarInput {
    /// The current line number, and the display name of its file when the
    /// open Log Space has several files (the label names the file then).
    pub current_line: Option<(usize, Option<String>)>,
    /// The lines of the open view.
    pub line_count: usize,
    /// The display names of the Static files of the open Log Space that were
    /// deleted from disk (their lines stay until they are back).
    pub deleted_files: Vec<String>,
    /// Whether the open Log Space has more than one file.
    pub several_files: bool,
    /// How many lines the open Focus Tab lists, while the Focus Pane shows them.
    pub focus_lines: Option<usize>,
    /// Archives dropped on the window are being read.
    pub reading_archive: bool,
}

/// The labels, in order: the current line (named by its file in a Log Space
/// of several files) when there is one, the line count, the files deleted,
/// how many lines the open Focus Tab lists, and "Reading archive…".
pub fn labels(input: &StatusBarInput) -> Vec<String> {
    let mut labels = Vec::new();
    if let Some((line, file)) = &input.current_line {
        let number = format!("Ln {}", format_count(*line));
        labels.push(match file {
            Some(name) => format!("{name} · {number}"),
            None => number,
        });
    }
    labels.push(format!("{} lines", format_count(input.line_count)));
    for name in &input.deleted_files {
        labels.push(if input.several_files { format!("{name} deleted") } else { "File deleted".to_string() });
    }
    if let Some(n) = input.focus_lines {
        labels.push(format!("{} {} in Focus", format_count(n), if n == 1 { "line" } else { "lines" }));
    }
    if input.reading_archive {
        labels.push("Reading archive…".to_string());
    }
    labels
}
