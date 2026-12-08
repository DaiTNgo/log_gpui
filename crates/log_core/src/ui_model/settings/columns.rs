//! The columns of the Parsed View. Which columns the Focus Pane shows belongs
//! to the Project (its Columns section); the Field Columns laid out are the
//! ones turned on that have a value in the view. The order is fixed by
//! source: built-in, from Log Format, then Detected.
//!
//! Everything here is a function of what the open view looks like
//! (`ColumnsInput`), so it needs no window and no app.

use crate::column::{ColumnLayoutState, PaneColumns, PinnableColumn};
use crate::columns::{BUILT_IN, ColumnSettings, LOG_NAME_KEY, MESSAGE_KEY};
use crate::count::format_count;
use crate::density::TextScale;
use crate::filter_index::FilterIndex;
use crate::model::FieldKey;

/// How many Detected Fields the Columns section lists before the rest are
/// only found by searching.
pub const DETECTED_SHOWN: usize = 50;

/// One column in the Columns section.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnRow {
    pub key: String,
    /// The column's name.
    pub name: String,
    /// Parent Lines with a value in the view.
    pub lines: usize,
    pub shown: bool,
    /// MESSAGE has no switch.
    pub switchable: bool,
}

/// The groups of the Columns section; an empty group is not shown.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ColumnGroups {
    pub built_in: Vec<ColumnRow>,
    /// Fields of the Log Formats the view uses, in template order.
    pub from_format: Vec<ColumnRow>,
    /// Detected Fields (JSON keys): the ones turned on first, then the others
    /// with the most lines first, at most [`DETECTED_SHOWN`] of them unless
    /// searched for.
    pub detected: Vec<ColumnRow>,
    /// Detected Fields left out of `detected`.
    pub detected_more: usize,
}

/// The hint over the Parsed View that Detected Fields are there to turn on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedHint {
    /// The names of the fields with the most lines, at most three.
    pub names: Vec<String>,
    /// How many Detected Fields there are.
    pub total: usize,
}

impl DetectedHint {
    /// "3 fields detected: status, user, region", with "and 4 more" when
    /// there are more than it names.
    pub fn label(&self) -> String {
        let noun = if self.total == 1 { "field" } else { "fields" };
        let mut text = format!("{} {noun} detected: {}", format_count(self.total), self.names.join(", "));
        let more = self.total.saturating_sub(self.names.len());
        if more > 0 {
            text.push_str(&format!(" and {} more", format_count(more)));
        }
        text
    }
}

/// What the columns depend on: the open view's index, the Project's choices
/// and which kind of tab is open.
pub struct ColumnsInput<'a> {
    pub index: &'a FilterIndex,
    /// Fields of the Log Formats the open view uses (template order).
    pub view_fields: &'a [String],
    /// The Project's Columns section.
    pub choices: &'a ColumnSettings,
    /// The open tab is a Log Space (the Source Column applies).
    pub is_log_space: bool,
    /// Files in the open Log Space, when one is open.
    pub space_files: Option<usize>,
    /// The Log Space turned its Log Name Column on.
    pub log_name_on: bool,
    /// The open Log Space has a Remote Command (so a Stream Column).
    pub has_command: bool,
}

impl ColumnsInput<'_> {
    /// Whether the Log Name Column is laid out in the open view: a Log
    /// Space's view whose Log Space turned it on.
    pub fn log_name_visible(&self) -> bool {
        self.is_log_space && self.log_name_on
    }

    /// Whether the Focus Pane shows the column `key` when the user made no
    /// choice: the fixed columns, a Log Format's fields, and Source and
    /// Stream where the open Log Space has them.
    pub fn pane_default(&self, key: &str) -> bool {
        match key {
            "timestamp" | "level" | "module" | MESSAGE_KEY => true,
            "source" => self.space_files.is_some_and(|n| n > 1),
            LOG_NAME_KEY => self.log_name_visible(),
            "stream" => self.has_command,
            _ => self.view_fields.iter().any(|f| f == key),
        }
    }

    /// Whether the Focus Pane shows the column `key` (its switch in the
    /// Columns section).
    pub fn shown(&self, key: &str) -> bool {
        if key == MESSAGE_KEY {
            return true;
        }
        if key == LOG_NAME_KEY {
            return self.log_name_visible();
        }
        self.choices.pane_choice(key).unwrap_or_else(|| self.pane_default(key))
    }

    /// The Field Columns of a layout, in a fixed order by source: a Log
    /// Format's fields, then the Detected Fields in the order they were
    /// found, then `extra` (fields read only while on). Only fields with a
    /// value in a row that pass `keep`.
    pub fn field_keys(&self, extra: Vec<String>, keep: impl Fn(&str) -> bool) -> Vec<FieldKey> {
        let mut keys: Vec<String> = self.view_fields.to_vec();
        keys.extend(self.index.field_columns().map(|c| c.key.clone()));
        keys.extend(extra);
        crate::columns::pane_fields(keys)
            .into_iter()
            .filter(|k| keep(k) && self.index.coverage(k).0 > 0)
            .map(|k| FieldKey::new(&k))
            .collect()
    }

    /// The Field Columns of the Canvas, which shows every one.
    pub fn canvas_field_keys(&self) -> Vec<FieldKey> {
        self.field_keys(Vec::new(), |_| true)
    }

    /// The Field Columns the Focus Pane lays out: the ones switched on (a
    /// `key=value` field read only while on comes last).
    pub fn pane_field_keys(&self) -> Vec<FieldKey> {
        let on = self.choices.pane.iter().filter(|(_, on)| **on).map(|(k, _)| k.clone()).collect();
        self.field_keys(on, |k| self.shown(k))
    }

    /// The columns of the Focus Pane.
    pub fn pane_columns(&self) -> PaneColumns {
        let mut pane = PaneColumns::default();
        for col in [PinnableColumn::Timestamp, PinnableColumn::Level, PinnableColumn::Module] {
            if !self.shown(col.key()) {
                pane.hidden.insert(col);
            }
        }
        pane.source = self.shown("source") && self.is_log_space;
        pane.log_name = self.log_name_visible();
        pane.stream = self.shown("stream") && self.has_command;
        pane.fields = self.pane_field_keys();
        pane
    }

    /// The rows of the Columns section, with Detected Fields narrowed to
    /// those whose name contains `query`.
    pub fn groups(&self, query: &str) -> ColumnGroups {
        let index = self.index;
        let parents = index.parent_lines();
        let row = |key: &str, lines: usize, shown: bool, switchable: bool| ColumnRow {
            key: key.to_string(),
            name: crate::columns::default_name(key).to_string(),
            lines,
            shown,
            switchable,
        };
        let mut groups = ColumnGroups::default();
        for (key, _) in BUILT_IN {
            let lines = match key {
                "timestamp" => index.timed_lines(),
                MESSAGE_KEY => parents,
                other => index.coverage(other).0,
            };
            let listed = match key {
                "source" | LOG_NAME_KEY => self.is_log_space,
                "stream" => self.has_command,
                _ => true,
            };
            if listed {
                groups.built_in.push(row(key, lines, self.shown(key), key != MESSAGE_KEY));
            }
        }
        for key in self.view_fields {
            groups.from_format.push(row(key, index.coverage(key).0, self.shown(key), true));
        }
        let format_fields = self.view_fields;
        let query = query.trim().to_lowercase();
        let mut detected: Vec<ColumnRow> = index
            .field_columns()
            .filter(|c| !format_fields.contains(&c.key))
            .map(|c| row(&c.key, c.covered(), self.shown(&c.key), true))
            .filter(|r| query.is_empty() || r.key.to_lowercase().contains(&query) || r.name.to_lowercase().contains(&query))
            .collect();
        for (key, n) in index.kv_counts() {
            let key = key.as_str();
            let listed = format_fields.iter().any(|f| f == key) || detected.iter().any(|r| r.key == key);
            if !listed && (query.is_empty() || key.to_lowercase().contains(&query)) {
                detected.push(row(key, *n, self.shown(key), true));
            }
        }
        detected.sort_by(|a, b| b.shown.cmp(&a.shown).then(b.lines.cmp(&a.lines)).then_with(|| a.key.cmp(&b.key)));
        groups.detected_more = detected.len().saturating_sub(DETECTED_SHOWN);
        detected.truncate(DETECTED_SHOWN);
        groups.detected.extend(detected);
        groups
    }

    /// The hint that Detected Fields are there, while none is turned on.
    /// `open` is whether the view may show one at all: the Parsed View of a
    /// Log Space the user has not closed it for.
    pub fn detected_hint(&self, open: bool) -> Option<DetectedHint> {
        if !open {
            return None;
        }
        let groups = self.groups("");
        if groups.detected.is_empty() || groups.detected.iter().any(|r| r.shown) {
            return None;
        }
        Some(DetectedHint {
            names: groups.detected.iter().take(3).map(|r| r.name.clone()).collect(),
            total: groups.detected.len() + groups.detected_more,
        })
    }
}

/// Show or hide the Stream Column to match the open view.
pub fn sync_stream_column(layout: &mut ColumnLayoutState, visible: bool, scale: TextScale) {
    if layout.stream_visible != visible {
        layout.set_stream_visible(visible);
        if visible {
            layout.max_chars.stream = layout.max_chars.stream.max(6);
            layout.auto_fit(PinnableColumn::Stream, scale);
        }
    }
}

/// Show or hide the Log Name Column to match the open view.
pub fn sync_log_name_column(layout: &mut ColumnLayoutState, visible: bool, scale: TextScale) {
    if layout.log_name_visible != visible {
        layout.set_log_name_visible(visible);
        if visible {
            layout.auto_fit(PinnableColumn::LogName, scale);
        }
    }
}

/// Whether the Parsed View draws a Column Header for `key`.
pub fn has_column_header(layout: &ColumnLayoutState, key: &str) -> bool {
    PinnableColumn::from_key(key).is_none_or(|c| layout.columns().contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(index: &'a FilterIndex, choices: &'a ColumnSettings, view_fields: &'a [String]) -> ColumnsInput<'a> {
        ColumnsInput { index, view_fields, choices, is_log_space: true, space_files: Some(1), log_name_on: false, has_command: false }
    }

    #[test]
    fn the_hint_names_at_most_three_fields_and_counts_the_rest() {
        let hint = DetectedHint { names: vec!["a".into(), "b".into(), "c".into()], total: 1234 };
        assert_eq!(hint.label(), "1,234 fields detected: a, b, c and 1,231 more");
        let one = DetectedHint { names: vec!["a".into()], total: 1 };
        assert_eq!(one.label(), "1 field detected: a");
    }

    #[test]
    fn fixed_columns_follow_their_defaults_until_the_user_chooses() {
        let index = FilterIndex::default();
        let mut choices = ColumnSettings::default();
        let fields = vec!["status".to_string()];
        let i = input(&index, &choices, &fields);
        assert!(i.shown("level") && i.shown("message"));
        assert!(i.shown("status"), "a Log Format's field is on by default");
        assert!(!i.shown("source"), "one file has no Source");
        assert!(!i.shown("user"), "Detected Fields start off");
        choices.set_pane_shown("level", false);
        choices.set_pane_shown("user", true);
        choices.set_pane_shown("message", false);
        let i = input(&index, &choices, &fields);
        assert!(!i.shown("level") && i.shown("user"));
        assert!(i.shown("message"), "MESSAGE has no switch");
    }

    #[test]
    fn source_defaults_on_for_a_space_with_several_files() {
        let index = FilterIndex::default();
        let choices = ColumnSettings::default();
        let mut i = input(&index, &choices, &[]);
        i.space_files = Some(3);
        assert!(i.shown("source"));
        assert!(i.pane_columns().source);
        i.is_log_space = false;
        assert!(!i.pane_columns().source, "a File View has no Source");
    }

    #[test]
    fn stream_and_log_name_follow_the_open_view() {
        let mut layout = ColumnLayoutState::new();
        let scale = TextScale::default();
        sync_stream_column(&mut layout, true, scale);
        assert!(layout.stream_visible);
        sync_stream_column(&mut layout, false, scale);
        assert!(!layout.stream_visible);
        sync_log_name_column(&mut layout, true, scale);
        assert!(layout.log_name_visible);
        assert!(layout.columns().contains(&PinnableColumn::LogName));
        sync_log_name_column(&mut layout, false, scale);
        assert!(!layout.columns().contains(&PinnableColumn::LogName));
    }
}
