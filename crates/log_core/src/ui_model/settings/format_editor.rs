//! The Log Format editor. The template is compiled at every keystroke and
//! previewed on real lines of the open view, each field in its own color;
//! while the template is not usable the preview keeps the last usable one and
//! Save is off, and the error shows only once the user stops typing (rule 40).
//!
//! The model keeps no text: the shell owns the three inputs and passes what
//! they hold to the commands.

use crate::log_format::{FormatPreview, LogFormat, PREVIEW_LINES, TemplateError, compile_template, preview_format};
use crate::pattern_field::PatternField;
use crate::rows::Rows;

#[derive(Debug, Clone, Default)]
pub struct FormatEditorModel {
    /// The format being edited, or `None` for a new one.
    pub id: Option<String>,
    /// The Log Space to read with the format once saved (opened from its
    /// picker with "New Log Format…").
    pub apply_to_space: Option<String>,
    /// The Source File to read with the format once saved (opened from its
    /// "Log Format…" with no format applying).
    pub apply_to_file: Option<String>,
    pub template: PatternField<TemplateError>,
    pub name: PatternField<String>,
    /// The preview of the last usable template.
    pub preview: Option<FormatPreview>,
    /// The template typed is not usable: the preview is of an earlier one.
    pub stale: bool,
}

/// What Save was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatToSave {
    pub id: Option<String>,
    pub name: String,
    pub template: String,
    pub globs: Vec<String>,
    pub apply_to_space: Option<String>,
    pub apply_to_file: Option<String>,
}

impl FormatEditorModel {
    pub fn new(id: Option<String>, apply_to_space: Option<String>) -> Self {
        Self { id, apply_to_space, ..Self::default() }
    }

    pub fn can_save(&self) -> bool {
        self.template.is_valid() && self.name.is_valid()
    }

    /// The name changed to `name`. Returns the edit to settle after
    /// `pattern_field::SETTLE`.
    pub fn name_changed(&mut self, name: &str, library: &[LogFormat]) -> u64 {
        let name = name.trim();
        let taken = library.iter().any(|f| Some(&f.id) != self.id.as_ref() && f.name.eq_ignore_ascii_case(name));
        let result = if name.is_empty() {
            Err("Give the format a name".to_string())
        } else if taken {
            Err(format!("\"{name}\" is already a Log Format — pick another name"))
        } else {
            Ok(())
        };
        self.name.edit(result)
    }

    /// The template changed to `text`; previewed on `rows` around `start`.
    /// Returns the edit to settle after `pattern_field::SETTLE`.
    pub fn template_changed<R: Rows + ?Sized>(&mut self, text: &str, rows: &R, start: usize) -> u64 {
        let compiled = compile_template(text);
        let preview = compiled.as_ref().ok().map(|format| {
            let shown_rows = preview_rows(rows, start);
            let shown: Vec<(usize, crate::text::Text)> =
                shown_rows.iter().filter_map(|&i| Some((i, rows.get(i)?.raw_line.clone()))).collect();
            let shown: Vec<(usize, &str)> = shown.iter().map(|(i, t)| (*i, t.as_str())).collect();
            // Read only as far as the first line the format does not match.
            let all = (0..rows.len()).filter(|&i| !rows.continues(i)).filter_map(|i| Some((i, rows.get(i)?.raw_line.clone())));
            preview_format(format, &shown, all)
        });
        let edit = self.template.edit(compiled.map(|_| ()));
        match preview {
            Some(p) => {
                self.preview = Some(p);
                self.stale = false;
            }
            None => self.stale = self.preview.is_some(),
        }
        edit
    }

    /// The user stopped typing in the name after `edit`: `true` when an error shows now.
    pub fn settle_name(&mut self, edit: u64) -> bool {
        self.name.settle(edit)
    }

    pub fn settle_template(&mut self, edit: u64) -> bool {
        self.template.settle(edit)
    }

    /// The user left both fields, or pressed Save while one is not usable:
    /// show their errors now.
    pub fn leave_all(&mut self) {
        self.name.leave();
        self.template.leave();
    }

    /// The line the view goes to for "first line the template does not match".
    pub fn first_unmatched(&self) -> Option<usize> {
        self.preview.as_ref().and_then(|p| p.first_unmatched)
    }

    /// Save: only with a usable name and template; `None` shows the errors.
    pub fn save(&mut self, name: &str, template: &str, globs: &str) -> Option<FormatToSave> {
        if !self.can_save() {
            self.leave_all();
            return None;
        }
        Some(FormatToSave {
            id: self.id.clone(),
            name: name.trim().to_string(),
            template: template.to_string(),
            globs: glob_list(globs),
            apply_to_space: self.apply_to_space.clone(),
            apply_to_file: self.apply_to_file.clone(),
        })
    }
}

/// File name globs typed separated by commas.
pub fn glob_list(text: &str) -> Vec<String> {
    text.split(',').map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).collect()
}

/// The lines the preview shows: up to 20 lines that are not Continuation
/// Lines, from `start` on (else from the top).
pub fn preview_rows<R: Rows + ?Sized>(rows: &R, start: usize) -> Vec<usize> {
    let parents = |range: std::ops::Range<usize>| range.filter(|&i| rows.get(i).is_some_and(|e| !e.is_continuation())).collect::<Vec<_>>();
    let mut out: Vec<usize> = parents(start..rows.len()).into_iter().take(PREVIEW_LINES).collect();
    if out.len() < PREVIEW_LINES {
        let before = parents(0..start);
        let need = PREVIEW_LINES - out.len();
        out.splice(0..0, before[before.len().saturating_sub(need)..].iter().copied());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log_format::LogFormatStore;
    use crate::model::{LogEntry, LogLevel};

    fn entries(lines: &[&str]) -> Vec<LogEntry> {
        lines
            .iter()
            .enumerate()
            .map(|(i, l)| LogEntry::new(i, 0.0, String::new(), String::new(), LogLevel::Unknown, l.to_string(), l.to_string()))
            .collect()
    }

    fn library() -> Vec<LogFormat> {
        let mut store = LogFormatStore::default();
        store.add("Access", "%{GREEDY:message}", vec![]);
        store.formats
    }

    #[test]
    fn a_name_is_required_and_unique_ignoring_case() {
        let lib = library();
        let mut e = FormatEditorModel::new(None, None);
        e.name_changed("", &lib);
        assert!(!e.name.is_valid());
        e.name_changed("access", &lib);
        assert!(!e.name.is_valid(), "taken");
        e.name_changed("Other", &lib);
        assert!(e.name.is_valid());
        let mut own = FormatEditorModel::new(Some(lib[0].id.clone()), None);
        own.name_changed("ACCESS", &lib);
        assert!(own.name.is_valid(), "a format keeps its own name");
    }

    #[test]
    fn the_preview_keeps_the_last_usable_template() {
        let rows = entries(&["INFO first", "WARN second"]);
        let mut e = FormatEditorModel::new(None, None);
        e.template_changed("%{LEVEL:level} %{GREEDY:message}", rows.as_slice(), 0);
        assert!(e.template.is_valid() && !e.stale);
        assert_eq!(e.preview.as_ref().unwrap().lines.len(), 2);
        e.template_changed("%{NOPE", rows.as_slice(), 0);
        assert!(!e.template.is_valid());
        assert!(e.stale, "the preview is of an earlier template");
        assert_eq!(e.preview.as_ref().unwrap().lines.len(), 2);
    }

    #[test]
    fn save_is_off_until_name_and_template_are_usable() {
        let rows = entries(&["INFO first"]);
        let mut e = FormatEditorModel::new(None, Some("space".into()));
        e.name_changed("Mine", &[]);
        e.template_changed("%{NOPE", rows.as_slice(), 0);
        assert_eq!(e.save("Mine", "%{NOPE", ""), None);
        e.template_changed("%{LEVEL:level} %{GREEDY:message}", rows.as_slice(), 0);
        let saved = e.save("  Mine ", "%{LEVEL:level} %{GREEDY:message}", "a*.log, ,b*.log").unwrap();
        assert_eq!(saved.name, "Mine");
        assert_eq!(saved.globs, ["a*.log", "b*.log"]);
        assert_eq!(saved.apply_to_space.as_deref(), Some("space"));
    }

    #[test]
    fn the_preview_rows_start_at_the_selection_and_fill_from_before() {
        let lines: Vec<String> = (0..30).map(|i| format!("INFO {i}")).collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let rows = entries(&refs);
        assert_eq!(preview_rows(rows.as_slice(), 0), (0..20).collect::<Vec<_>>());
        assert_eq!(preview_rows(rows.as_slice(), 25), (10..30).collect::<Vec<_>>(), "short at the end: earlier lines fill in");
    }

    #[test]
    fn the_error_shows_only_once_typing_stops() {
        let mut e = FormatEditorModel::new(None, None);
        let first = e.name_changed("", &[]);
        let second = e.name_changed("", &[]);
        assert!(!e.settle_name(first), "typed again since");
        assert!(e.settle_name(second));
    }
}
