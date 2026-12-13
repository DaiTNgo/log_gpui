//! Filter: narrowing the shown lines by the values of the file's columns.
//!
//! Per column the user ticks Filter Values (equality) or adds Custom Values
//! (contains); both combine with OR inside a column, columns and the Time
//! Range combine with AND. Hide Mode flips a column from "show only these" to
//! "hide these". A row with no value in a column never matches it.

use crate::filter_index::{RowTable, ViewIndexRead, with_value_of};
use crate::row_set::RowSet;
use crate::rows::Rows;
use crate::unicode_text::{self, Needle};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;

/// The rows that pass the Filter, ascending. With no Filter in effect every
/// row passes, and no set of them is kept (lean-view-memory, decision 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterPass {
    /// Every row of the view, `0..rows`.
    All { rows: usize },
    /// The rows that pass.
    Rows(Arc<RowSet>),
}

/// The passing rows from some row on, to walk alongside the rows.
#[derive(Debug, Clone)]
pub enum PassFrom<'a> {
    All,
    Rows(crate::row_set::Iter<'a>),
}

impl Default for FilterPass {
    fn default() -> Self {
        Self::All { rows: 0 }
    }
}

impl FilterPass {
    pub fn len(&self) -> usize {
        match self {
            Self::All { rows } => *rows,
            Self::Rows(rows) => rows.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn contains(&self, row: usize) -> bool {
        match self {
            Self::All { rows } => row < *rows,
            Self::Rows(rows) => rows.contains(row),
        }
    }

    /// The passing rows, ascending.
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.iter_from_pos(0)
    }

    /// The passing rows from the `pos`-th on.
    pub fn iter_from_pos(&self, pos: usize) -> impl Iterator<Item = usize> + '_ {
        let (range, list) = match self {
            Self::All { rows } => (pos.min(*rows)..*rows, None),
            Self::Rows(rows) => (0..0, Some(rows.iter_from_pos(pos))),
        };
        range.chain(list.into_iter().flatten())
    }

    /// How many rows before `row` pass: the position `row` has, or would
    /// have, among the passing rows.
    pub fn position_of(&self, row: usize) -> usize {
        match self {
            Self::All { rows } => row.min(*rows),
            Self::Rows(rows) => rows.partition_point(row),
        }
    }

    /// The passing rows from row `row` on.
    pub fn from_row(&self, row: usize) -> PassFrom<'_> {
        match self {
            Self::All { .. } => PassFrom::All,
            Self::Rows(rows) => PassFrom::Rows(rows.iter_from_row(row)),
        }
    }

    /// Rows appended after the last: with every row passing they all pass,
    /// else `passing` (ascending, after the rows before) join the set.
    pub fn append(&mut self, rows_now: usize, passing: impl IntoIterator<Item = usize>) {
        match self {
            Self::All { rows } => *rows = rows_now,
            Self::Rows(rows) => Arc::make_mut(rows).extend(passing),
        }
    }

    /// What tells two results apart cheaply: the set and its length.
    pub fn key(&self) -> (usize, usize) {
        match self {
            Self::All { rows } => (0, *rows),
            Self::Rows(rows) => (Arc::as_ptr(rows) as usize, rows.len()),
        }
    }

    pub fn to_vec(&self) -> Vec<usize> {
        self.iter().collect()
    }

    /// Bytes it holds for the passing rows.
    pub fn memory_bytes(&self) -> usize {
        match self {
            Self::All { .. } => 0,
            Self::Rows(rows) => rows.memory_bytes(),
        }
    }
}

impl From<Vec<usize>> for FilterPass {
    fn from(rows: Vec<usize>) -> Self {
        Self::Rows(Arc::new(rows.into()))
    }
}

impl From<RowSet> for FilterPass {
    fn from(rows: RowSet) -> Self {
        Self::Rows(Arc::new(rows))
    }
}

impl PartialEq<Vec<usize>> for FilterPass {
    fn eq(&self, other: &Vec<usize>) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter().copied())
    }
}

impl PartialEq<RowSet> for FilterPass {
    fn eq(&self, other: &RowSet) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

/// A condition on one column's value: ticked Filter Values (equality) or
/// Custom Values (contains), joined by OR. A Filter column and a Highlight
/// Rule on a column are each one of these, plus Hide or a color.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnCondition {
    /// Column key (`level`, `module`, `request_id`, `message`, a JSON field …).
    pub column: String,
    /// Ticked Filter Values, in folded form.
    #[serde(default)]
    pub values: Vec<String>,
    /// Custom Values: rows whose value contains the text.
    #[serde(default)]
    pub custom: Vec<String>,
}

impl ColumnCondition {
    /// Whether it has any value or Custom Value.
    pub fn is_active(&self) -> bool {
        !self.values.is_empty() || !self.custom.is_empty()
    }

    pub fn has_value(&self, folded: &str) -> bool {
        self.values.iter().any(|v| v == folded)
    }
}

/// A `ColumnCondition` folded once, to test values by their text.
#[derive(Debug, Clone)]
pub struct ValueTest {
    pub column: String,
    values: Vec<Needle>,
    custom: Vec<Needle>,
}

impl ValueTest {
    pub fn new(condition: &ColumnCondition) -> Self {
        Self {
            column: condition.column.clone(),
            values: condition.values.iter().map(|v| Needle::new(v)).collect(),
            custom: condition.custom.iter().map(|c| Needle::new(c)).collect(),
        }
    }

    /// Whether a row holding `value` in the column meets the condition. A
    /// row with no value never does.
    pub fn matches(&self, value: Option<&str>) -> bool {
        let Some(v) = value else { return false };
        self.values.iter().any(|n| n.equals(v)) || self.custom.iter().any(|n| n.is_in(v))
    }

    /// Whether the row `row` of `rows` meets it. A Continuation Line is
    /// judged by its Parent Line's value.
    pub fn matches_row<R: Rows + ?Sized>(&self, rows: &R, row: usize) -> bool {
        with_value_of(rows, row, &self.column, |v| self.matches(v))
    }
}

/// A `ColumnCondition` compiled against a view's index: with the column's
/// value ids, a lookup table over its values (whether each meets the
/// condition), so a row is tested by its id instead of its text.
pub(crate) struct CompiledCondition<'a> {
    pub text: ValueTest,
    /// `None` when the column keeps no value ids for the rows.
    pub ids: Option<RowTable<'a>>,
}

impl<'a> CompiledCondition<'a> {
    pub fn new(condition: &ColumnCondition, index: Option<&'a ViewIndexRead<'_>>) -> Self {
        let text = ValueTest::new(condition);
        let col = index.and_then(|i| i.column(&condition.column).zip(i.ids(&condition.column)));
        let ids = col.map(|(col, ids)| {
            let ticked: HashSet<&str> = condition.values.iter().map(String::as_str).collect();
            let table = col
                .values
                .iter()
                .map(|v| ticked.contains(v.folded.as_str()) || text.custom.iter().any(|n| n.is_in(&v.display)))
                .collect();
            ids.with_table(table)
        });
        Self { text, ids }
    }

    /// Whether `row` meets it by its value id; `None` when no id is kept.
    pub fn by_id(&self, row: usize) -> Option<bool> {
        self.ids.as_ref().and_then(|t| t.get(row))
    }

    /// Whether `row` meets it: by its value id when the column keeps them,
    /// else by its text.
    pub fn matches_row<R: Rows + ?Sized>(&self, rows: &R, row: usize) -> bool {
        self.by_id(row).unwrap_or_else(|| self.text.matches_row(rows, row))
    }
}

/// A Filter column: its condition, and whether it hides the rows that meet
/// it instead of showing only them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnFilter {
    #[serde(flatten)]
    pub condition: ColumnCondition,
    /// Hide the matching rows instead of showing only them.
    #[serde(default)]
    pub hide: bool,
}

impl ColumnFilter {
    fn new(column: &str) -> Self {
        Self { condition: ColumnCondition { column: column.to_string(), ..ColumnCondition::default() }, hide: false }
    }

    /// Whether this column has any condition to apply.
    pub fn is_active(&self) -> bool {
        self.condition.is_active()
    }

    pub fn has_value(&self, folded: &str) -> bool {
        self.condition.has_value(folded)
    }

    /// A one-line summary of the column's condition, as its Filter card
    /// shows it: `level: error, warn`, `not module: DB`, `message: contains “timeout”`;
    /// past two values, `+N`.
    /// `display` gives a Filter Value as the column shows it.
    pub fn chip_text(&self, label: &str, display: impl Fn(&str) -> String) -> String {
        const SHOWN: usize = 2;
        let mut values: Vec<String> = self.condition.values.iter().map(|v| display(v)).collect();
        values.extend(self.condition.custom.iter().map(|c| format!("contains “{c}”")));
        let extra = values.len().saturating_sub(SHOWN);
        values.truncate(SHOWN);
        let mut text = format!("{}{label}: {}", if self.hide { "not " } else { "" }, values.join(", "));
        if extra > 0 {
            text.push_str(&format!(" +{extra}"));
        }
        text
    }
}

/// From/To bounds on `timestamp`, as typed. An empty bound is unbounded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeRange {
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
}

impl TimeRange {
    pub fn is_active(&self) -> bool {
        !self.from.trim().is_empty() || !self.to.trim().is_empty()
    }

    /// Resolve both bounds; a bound that does not parse is treated as unbounded.
    pub fn bounds(&self, anchor_day: f64) -> (Option<f64>, Option<f64>) {
        (
            parse_time_bound(&self.from, anchor_day).ok().flatten(),
            parse_time_bound(&self.to, anchor_day).ok().flatten(),
        )
    }
}

/// A typed time bound that could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidTime;

/// Parse a typed time bound in the form the Timestamp column shows.
///
/// Accepts a full date and time (`2026-10-17 10:42:03.250`, `T` or `/`
/// separators), a time of day (`10:42:03`, `9:42`, `10:42:03,250`; see
/// `parse_time_of_day`; read as on `anchor_day`),
/// or a plain number of seconds. Times are taken on the file's own clock, with
/// no timezone conversion. Empty text is `Ok(None)`.
pub fn parse_time_bound(text: &str, anchor_day: f64) -> Result<Option<f64>, InvalidTime> {
    use chrono::NaiveDateTime;
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if let Ok(n) = t.parse::<f64>() {
        return if n.is_finite() { Ok(Some(n)) } else { Err(InvalidTime) };
    }
    if let Some(secs) = crate::parser::text::read_timestamp(t) {
        return Ok(Some(secs));
    }
    let t = t.trim_end_matches('Z');
    for fmt in ["%Y-%m-%d %H:%M", "%Y-%m-%dT%H:%M"] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(t, fmt) {
            let utc = dt.and_utc();
            return Ok(Some(utc.timestamp() as f64 + f64::from(utc.timestamp_subsec_millis()) / 1000.0));
        }
    }
    crate::time_of_day::parse_time_of_day(t).map(|secs| Some(anchor_day + secs)).ok_or(InvalidTime)
}

/// The Filter of one log file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterState {
    #[serde(default)]
    pub columns: Vec<ColumnFilter>,
    #[serde(default)]
    pub time_range: TimeRange,
    /// The conditions are kept but not applied: the Focus Pane lists every
    /// line. Any change to a condition applies them again. Not saved.
    #[serde(skip)]
    pub paused: bool,
}

impl FilterState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        !self.time_range.is_active() && self.columns.iter().all(|c| !c.is_active())
    }

    /// Whether the Filter narrows the rows: it has a condition and is not paused.
    pub fn is_applied(&self) -> bool {
        !self.paused && !self.is_empty()
    }

    /// Number of active conditions: columns with a condition, plus the Time Range.
    pub fn active_count(&self) -> usize {
        self.columns.iter().filter(|c| c.is_active()).count()
            + usize::from(self.time_range.is_active())
    }

    pub fn column(&self, key: &str) -> Option<&ColumnFilter> {
        self.columns.iter().find(|c| c.condition.column == key)
    }

    fn column_mut(&mut self, key: &str) -> &mut ColumnFilter {
        // Changing a condition applies the Filter again.
        self.paused = false;
        if let Some(pos) = self.columns.iter().position(|c| c.condition.column == key) {
            return &mut self.columns[pos];
        }
        self.columns.push(ColumnFilter::new(key));
        self.columns.last_mut().unwrap()
    }

    fn prune(&mut self) {
        self.columns.retain(|c| c.is_active() || c.hide);
    }

    /// Whether the Filter Value `folded` of `key` is ticked.
    pub fn is_value_ticked(&self, key: &str, folded: &str) -> bool {
        self.column(key).is_some_and(|c| c.has_value(folded))
    }

    /// Tick or untick a Filter Value (given in any case; stored folded).
    pub fn toggle_value(&mut self, key: &str, value: &str) {
        let folded = unicode_text::fold(value);
        let col = self.column_mut(key);
        if let Some(pos) = col.condition.values.iter().position(|v| *v == folded) {
            col.condition.values.remove(pos);
        } else {
            col.condition.values.push(folded);
        }
        self.prune();
    }

    /// Add a Custom Value (contains). Blank or duplicate text is ignored.
    pub fn add_custom(&mut self, key: &str, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        let folded = unicode_text::fold(text);
        let col = self.column_mut(key);
        if col.condition.custom.iter().any(|c| unicode_text::fold(c) == folded) {
            return false;
        }
        col.condition.custom.push(text.to_string());
        true
    }

    pub fn remove_custom(&mut self, key: &str, text: &str) {
        self.paused = false;
        if let Some(col) = self.columns.iter_mut().find(|c| c.condition.column == key) {
            col.condition.custom.retain(|c| c != text);
        }
        self.prune();
    }

    pub fn set_hide(&mut self, key: &str, hide: bool) {
        self.column_mut(key).hide = hide;
        self.prune();
    }

    /// Remove every condition of one column.
    pub fn clear_column(&mut self, key: &str) {
        self.paused = false;
        self.columns.retain(|c| c.condition.column != key);
    }

    pub fn set_time_range(&mut self, from: &str, to: &str) {
        self.paused = false;
        self.time_range = TimeRange { from: from.trim().to_string(), to: to.trim().to_string() };
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Show only (or with `hide`, hide) the rows whose `key` is `value`, from
    /// a selection: a Custom Value (contains) when `custom`, else a Filter
    /// Value. A condition of the same mode gets the value added; one of the
    /// other mode is replaced.
    pub fn apply_from_selection(&mut self, key: &str, value: &str, custom: bool, hide: bool) {
        let col = self.column_mut(key);
        if col.hide != hide {
            col.condition.values.clear();
            col.condition.custom.clear();
            col.hide = hide;
        }
        if custom {
            self.add_custom(key, value);
        } else {
            let folded = unicode_text::fold(value);
            if !self.is_value_ticked(key, &folded) {
                self.toggle_value(key, value);
            }
        }
    }

    /// The indices of the rows that pass the Filter.
    pub fn evaluate<R: Rows + ?Sized>(&self, index: &ViewIndexRead, rows: &R) -> RowSet {
        self.evaluate_from(index, rows, 0)
    }

    /// The indices of the rows from `start` on that pass the Filter. Values
    /// come from `index`; `rows` reads the text of a value the index does
    /// not keep (a column with too many values, rows it does not cover).
    pub fn evaluate_from<R: Rows + ?Sized>(&self, index: &ViewIndexRead, rows: &R, start: usize) -> RowSet {
        let (visible, text) = self.evaluate_split(index, rows.len(), start);
        if text.is_empty() {
            return visible;
        }
        visible.iter().filter(|&row| text.iter().all(|c| c.passes_row(rows, row))).collect()
    }

    /// The Filter in two steps (task 5.3). The rows from `start` on (of
    /// `len`) that pass the conditions read from `index` alone (value ids,
    /// the Time Range), and the conditions that need the text of a row's
    /// value, for those rows to pass as well: a Scan reads it for lines
    /// read from disk.
    pub fn evaluate_split(&self, index: &ViewIndexRead, len: usize, start: usize) -> (RowSet, Vec<TextCondition>) {
        if self.paused {
            return (RowSet::from_range(start..len), Vec::new());
        }
        let mut visible = RowSet::new();
        let stale = index.rows() != len;
        // Value ids of rows other than these say nothing of them.
        let ids_index = (!stale).then_some(index);
        let mut by_ids: Vec<(bool, CompiledCondition)> = Vec::new();
        let mut text = Vec::new();
        for cf in self.columns.iter().filter(|c| c.is_active()) {
            let compiled = CompiledCondition::new(&cf.condition, ids_index);
            if compiled.ids.is_some() {
                by_ids.push((cf.hide, compiled));
            } else {
                text.push(TextCondition { test: compiled.text, hide: cf.hide });
            }
        }
        let (from, to) = self.time_range.bounds(index.anchor_day());
        let time_active = (from.is_some() || to.is_some()) && !stale;

        for row in start..len {
            let columns_ok = by_ids.iter().all(|(hide, compiled)| compiled.by_id(row).unwrap_or(false) != *hide);
            let time_ok = !time_active
                || match index.effective_timestamp(row) {
                    None => true,
                    Some(ts) => from.is_none_or(|f| ts >= f) && to.is_none_or(|t| ts <= t),
                };
            if columns_ok && time_ok {
                visible.push(row);
            }
        }
        visible.optimize();
        (visible, text)
    }
}

/// A column's condition that needs the text of a row's value: the Filter
/// has no value ids for the column (too many values, or rows it does not
/// cover).
#[derive(Debug, Clone)]
pub struct TextCondition {
    pub test: ValueTest,
    hide: bool,
}

impl TextCondition {
    /// Whether a row whose value in the column is `value` passes.
    pub fn passes(&self, value: Option<&str>) -> bool {
        self.test.matches(value) != self.hide
    }

    /// Whether the row `row` of `rows` passes.
    pub fn passes_row<R: Rows + ?Sized>(&self, rows: &R, row: usize) -> bool {
        self.test.matches_row(rows, row) != self.hide
    }
}

#[cfg(test)]
mod time_bound_tests {
    use super::{InvalidTime, parse_time_bound};

    #[test]
    fn reads_times_of_day_as_go_to_does() {
        const DAY: f64 = 86_400.0 * 20_000.0;
        assert_eq!(parse_time_bound("9:42", DAY), Ok(Some(DAY + 34_920.0)));
        assert_eq!(parse_time_bound("10:42:03.25", DAY), Ok(Some(DAY + 38_523.25)));
        assert_eq!(parse_time_bound("10:42:03,25", DAY), Ok(Some(DAY + 38_523.25)));
        for text in ["10:4", "25:00", "10:42:03,"] {
            assert_eq!(parse_time_bound(text, DAY), Err(InvalidTime), "{text}");
            assert_eq!(crate::go_to::parse_time(text, Some(DAY)), None, "{text}");
        }
    }
}

#[cfg(test)]
mod column_condition_tests {
    use super::{ColumnFilter, FilterState};
    use crate::filter_index::FilterIndex;
    use crate::highlight::{HighlightRule, paint_rows, paint_rows_with};
    use crate::model::{LogEntry, LogLevel};
    use crate::palette::HighlightColor;

    /// Saved Filters and Highlight Rules written before the shared
    /// condition load and save byte for byte as before.
    #[test]
    fn old_json_round_trips() {
        let filter = r#"{"columns":[{"column":"module","values":["db"],"custom":["time out"],"hide":true}],"time_range":{"from":"","to":"10:00"}}"#;
        let state: FilterState = serde_json::from_str(filter).unwrap();
        assert_eq!(state.columns[0].condition.column, "module");
        assert!(state.columns[0].hide);
        assert_eq!(serde_json::to_string(&state).unwrap(), filter);

        let bare: ColumnFilter = serde_json::from_str(r#"{"column":"level"}"#).unwrap();
        assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"column":"level","values":[],"custom":[],"hide":false}"#);

        let rule = r##"{"id":3,"column":"module","values":["db"],"custom":["cach"],"color":{"Custom":"#AABBCC"},"enabled":false}"##;
        let parsed: HighlightRule = serde_json::from_str(rule).unwrap();
        assert_eq!(parsed.condition.values, vec!["db".to_string()]);
        assert!(!parsed.enabled);
        assert_eq!(serde_json::to_string(&parsed).unwrap(), rule);

        let defaulted: HighlightRule =
            serde_json::from_str(r##"{"id":1,"column":"message","custom":["x"],"color":{"Custom":"#AABBCC"}}"##).unwrap();
        assert!(defaulted.enabled && defaulted.condition.values.is_empty());
    }

    /// A Filter column and a Highlight Rule with the same condition meet
    /// the same rows, by value ids and by text.
    #[test]
    fn filter_and_highlight_meet_the_same_rows() {
        let modules = ["DB", "cache", "db", "NET", "Cacher", "dbx"];
        let entries: Vec<LogEntry> = modules
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let line = format!("{m} line {i}");
                LogEntry::new(i + 1, i as f64, String::new(), m.to_string(), LogLevel::Info, line.clone(), line)
            })
            .collect();
        let index = FilterIndex::build(&entries);

        let mut filter = FilterState::new();
        filter.toggle_value("module", "DB");
        filter.add_custom("module", "cach");
        let passing: Vec<usize> = filter.evaluate(&index.read(), &entries).iter().collect();
        assert_eq!(passing, vec![0, 1, 2, 4]);

        let rule = HighlightRule::new(1, "module", &["DB".to_string()], &["cach".to_string()], HighlightColor::Custom("#AABBCC".into())).unwrap();
        assert_eq!(rule.condition, filter.columns[0].condition);
        let rules = [rule];
        let by_text: Vec<usize> = paint_rows(&rules, &entries).iter().enumerate().filter(|(_, p)| p.is_some()).map(|(i, _)| i).collect();
        let read = index.read();
        let by_ids: Vec<usize> =
            paint_rows_with(&rules, &entries, Some(&read), 0).iter().enumerate().filter(|(_, p)| p.is_some()).map(|(i, _)| i).collect();
        assert_eq!(by_text, passing);
        assert_eq!(by_ids, passing);

        // Hide shows the others.
        filter.set_hide("module", true);
        let hidden: Vec<usize> = filter.evaluate(&index.read(), &entries).iter().collect();
        assert_eq!(hidden, vec![3, 5]);
    }
}
