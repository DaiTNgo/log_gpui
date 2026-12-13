//! Filter: narrowing the shown lines by the values of the file's columns.
//!
//! Per column each Filter Value (equality) and Custom Value (contains) is
//! off, shown or hidden. A row passes a column when it meets one of its shown
//! values (or the column shows none) and none of its hidden ones; columns and
//! the Time Range combine with AND. A row with no value in a column never
//! meets any of its values.

use crate::filter_index::{ColumnRef, ParentCursor, RowTable, ViewIndexRead};
use crate::row_set::RowSet;
use crate::rows::Rows;
use crate::unicode_text::{self, Needle};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The rows that pass the Filter, ascending. With no Filter in effect every
/// row passes, and no set of them is kept (lean-view-memory, decision 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterPass {
    /// Every row of the view, `0..rows`.
    All { rows: usize },
    /// The rows that pass.
    Rows(Arc<RowSet>),
}

impl Default for FilterPass {
    fn default() -> Self {
        Self::All { rows: 0 }
    }
}

impl FilterPass {
    fn len(&self) -> usize {
        match self {
            Self::All { rows } => *rows,
            Self::Rows(rows) => rows.len(),
        }
    }

    /// The passing rows, ascending.
    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.iter_from_pos(0)
    }

    /// The passing rows from the `pos`-th on.
    fn iter_from_pos(&self, pos: usize) -> impl Iterator<Item = usize> + '_ {
        let (range, list) = match self {
            Self::All { rows } => (pos.min(*rows)..*rows, None),
            Self::Rows(rows) => (0..0, Some(rows.iter_from_pos(pos))),
        };
        range.chain(list.into_iter().flatten())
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
}

/// A `ColumnCondition` folded once, to test values by their text.
#[derive(Debug, Clone)]
struct ValueTest {
    /// The column, its key read once for every row tested.
    column: ColumnRef,
    values: Vec<Needle>,
    custom: Vec<Needle>,
}

impl ValueTest {
    fn new(condition: &ColumnCondition) -> Self {
        Self {
            column: ColumnRef::new(&condition.column),
            values: condition.values.iter().map(|v| Needle::new(v)).collect(),
            custom: condition.custom.iter().map(|c| Needle::new(c)).collect(),
        }
    }

    /// Whether a row holding `value` in the column meets the condition. A
    /// row with no value never does.
    fn matches(&self, value: Option<&str>) -> bool {
        let Some(v) = value else { return false };
        self.values.iter().any(|n| n.equals(v)) || self.custom.iter().any(|n| n.is_in(v))
    }

    /// Whether the row `row` of `rows` meets it. A Continuation Line is
    /// judged by its Parent Line's value, found by `parents`.
    fn matches_row<R: Rows + ?Sized>(&self, rows: &R, row: usize, parents: &mut ParentCursor) -> bool {
        self.column.with_value(rows, row, parents, |v| self.matches(v))
    }
}

/// A `ColumnCondition` compiled against a view's index: with the column's
/// value ids, a lookup table over its values (whether each meets the
/// condition), so a row is tested by its id instead of its text.
pub(crate) struct CompiledCondition<'a> {
    text: ValueTest,
    /// `None` when the column keeps no value ids for the rows.
    ids: Option<RowTable<'a>>,
}

impl<'a> CompiledCondition<'a> {
    pub(crate) fn new(condition: &ColumnCondition, index: Option<&'a ViewIndexRead<'_>>) -> Self {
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
    fn by_id(&self, row: usize) -> Option<bool> {
        self.ids.as_ref().and_then(|t| t.get(row))
    }

    /// Whether `row` meets it: by its value id when the column keeps them,
    /// else by its text (a Continuation Line's Parent Line found by
    /// `parents`: rows tested in ascending order find it in one step).
    pub(crate) fn matches_row<R: Rows + ?Sized>(&self, rows: &R, row: usize, parents: &mut ParentCursor) -> bool {
        self.by_id(row).unwrap_or_else(|| self.text.matches_row(rows, row, parents))
    }
}

/// What a Filter Value or Custom Value of a column does: nothing, shows the
/// rows that meet it, or hides them. A press steps Off → Show → Hide → Off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueState {
    Off,
    Show,
    Hide,
}

/// A Filter column: the values it shows (`condition`) and those it hides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "SavedColumnFilter")]
pub struct ColumnFilter {
    /// The shown values: a row must meet one of them, while there are any.
    #[serde(flatten)]
    pub condition: ColumnCondition,
    /// Hidden Filter Values, in folded form: a row that equals one is hidden.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    /// Hidden Custom Values: a row whose value contains one is hidden.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_custom: Vec<String>,
}

/// A Filter column as saved, also the form before values were hidden one by
/// one: `hide` hid every value of the column.
#[derive(Deserialize)]
struct SavedColumnFilter {
    #[serde(flatten)]
    condition: ColumnCondition,
    #[serde(default)]
    hidden: Vec<String>,
    #[serde(default)]
    hidden_custom: Vec<String>,
    #[serde(default)]
    hide: bool,
}

impl From<SavedColumnFilter> for ColumnFilter {
    fn from(s: SavedColumnFilter) -> Self {
        let mut c = ColumnFilter { condition: s.condition, hidden: s.hidden, hidden_custom: s.hidden_custom };
        if s.hide {
            c.hidden.append(&mut c.condition.values);
            c.hidden_custom.append(&mut c.condition.custom);
        }
        c
    }
}

impl ColumnFilter {
    fn new(column: &str) -> Self {
        Self { condition: ColumnCondition { column: column.to_string(), ..ColumnCondition::default() }, ..Self::default() }
    }

    /// Whether this column has any value shown or hidden.
    pub fn is_active(&self) -> bool {
        self.condition.is_active() || !self.hidden.is_empty() || !self.hidden_custom.is_empty()
    }

    /// The hidden values as a condition: the rows that meet it are hidden.
    fn hidden_condition(&self) -> ColumnCondition {
        ColumnCondition { column: self.condition.column.clone(), values: self.hidden.clone(), custom: self.hidden_custom.clone() }
    }

    /// What Filter Value `folded` does in this column.
    pub fn value_state(&self, folded: &str) -> ValueState {
        if self.condition.values.iter().any(|v| v == folded) {
            ValueState::Show
        } else if self.hidden.iter().any(|v| v == folded) {
            ValueState::Hide
        } else {
            ValueState::Off
        }
    }

    /// The Custom Values, shown ones first, each with what it does.
    pub fn customs(&self) -> Vec<(String, ValueState)> {
        let shown = self.condition.custom.iter().map(|t| (t.clone(), ValueState::Show));
        shown.chain(self.hidden_custom.iter().map(|t| (t.clone(), ValueState::Hide))).collect()
    }

    /// The shown and the hidden values as they read (Filter Values through
    /// `display`, Custom Values quoted).
    pub fn items(&self, display: impl Fn(&str) -> String) -> (Vec<String>, Vec<String>) {
        let quote = |t: &String| format!("“{t}”");
        let mut shown: Vec<String> = self.condition.values.iter().map(|v| display(v)).collect();
        shown.extend(self.condition.custom.iter().map(quote));
        let mut hidden: Vec<String> = self.hidden.iter().map(|v| display(v)).collect();
        hidden.extend(self.hidden_custom.iter().map(quote));
        (shown, hidden)
    }

    /// The column in a few words: `a, b · not c`.
    pub fn summary(&self, display: impl Fn(&str) -> String) -> String {
        let (shown, hidden) = self.items(display);
        let mut parts = Vec::new();
        if !shown.is_empty() {
            parts.push(shown.join(", "));
        }
        if !hidden.is_empty() {
            parts.push(format!("not {}", hidden.join(", ")));
        }
        parts.join(" · ")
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
    fn is_active(&self) -> bool {
        !self.from.trim().is_empty() || !self.to.trim().is_empty()
    }

    /// Resolve both bounds; a bound that does not parse is treated as unbounded.
    fn bounds(&self, anchor_day: f64) -> (Option<f64>, Option<f64>) {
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
    #[cfg(test)]
    fn new() -> Self {
        Self::default()
    }

    fn is_empty(&self) -> bool {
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
        self.columns.retain(ColumnFilter::is_active);
    }

    /// Show a Filter Value, or turn it off if it shows or hides (given in
    /// any case; stored folded).
    pub fn toggle_value(&mut self, key: &str, value: &str) {
        let to = if self.value_state(key, value) == ValueState::Off { ValueState::Show } else { ValueState::Off };
        self.set_value(key, value, to);
    }

    /// What Filter Value `value` (any case) of column `key` does.
    pub fn value_state(&self, key: &str, value: &str) -> ValueState {
        self.column(key).map_or(ValueState::Off, |c| c.value_state(&unicode_text::fold(value)))
    }

    /// The press on a Filter Value: Off → Show → Hide → Off.
    pub fn cycle_value(&mut self, key: &str, value: &str) {
        let to = match self.value_state(key, value) {
            ValueState::Off => ValueState::Show,
            ValueState::Show => ValueState::Hide,
            ValueState::Hide => ValueState::Off,
        };
        self.set_value(key, value, to);
    }

    /// Make Filter Value `value` (any case) of column `key` do `to`.
    pub fn set_value(&mut self, key: &str, value: &str, to: ValueState) {
        let folded = unicode_text::fold(value);
        let col = self.column_mut(key);
        col.condition.values.retain(|v| *v != folded);
        col.hidden.retain(|v| *v != folded);
        match to {
            ValueState::Show => col.condition.values.push(folded),
            ValueState::Hide => col.hidden.push(folded),
            ValueState::Off => {}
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
        if col.condition.custom.iter().chain(&col.hidden_custom).any(|c| unicode_text::fold(c) == folded) {
            return false;
        }
        col.condition.custom.push(text.to_string());
        true
    }

    pub fn remove_custom(&mut self, key: &str, text: &str) {
        self.paused = false;
        if let Some(col) = self.columns.iter_mut().find(|c| c.condition.column == key) {
            col.condition.custom.retain(|c| c != text);
            col.hidden_custom.retain(|c| c != text);
        }
        self.prune();
    }

    /// The press on a Custom Value: Show → Hide → gone.
    pub fn cycle_custom(&mut self, key: &str, text: &str) {
        self.paused = false;
        let Some(col) = self.columns.iter_mut().find(|c| c.condition.column == key) else { return };
        if let Some(pos) = col.condition.custom.iter().position(|c| c == text) {
            let t = col.condition.custom.remove(pos);
            col.hidden_custom.push(t);
        } else {
            col.hidden_custom.retain(|c| c != text);
        }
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

    /// The indices of the rows that pass the Filter.
    pub fn evaluate<R: Rows + ?Sized>(&self, index: &ViewIndexRead, rows: &R) -> RowSet {
        self.evaluate_from(index, rows, 0, &AtomicBool::new(false)).unwrap_or_else(RowSet::new)
    }

    /// [`evaluate`](Self::evaluate), giving up with `None` soon after
    /// `cancel` is set: a Filter changed again since makes this one's rows
    /// of no use.
    pub fn evaluate_cancellable<R: Rows + ?Sized>(
        &self,
        index: &ViewIndexRead,
        rows: &R,
        cancel: &AtomicBool,
    ) -> Option<RowSet> {
        self.evaluate_from(index, rows, 0, cancel)
    }

    /// The indices of the rows from `start` on that pass the Filter. Values
    /// come from `index`; `rows` reads the text of a value the index does
    /// not keep (a column with too many values, rows it does not cover).
    /// The rows are tested in parts across the cores; each part walks its
    /// rows in order, so a stack trace's lines find their Parent Line in one
    /// step each.
    fn evaluate_from<R: Rows + ?Sized>(
        &self,
        index: &ViewIndexRead,
        rows: &R,
        start: usize,
        cancel: &AtomicBool,
    ) -> Option<RowSet> {
        let len = rows.len();
        if self.paused {
            return Some(RowSet::from_range(start..len.max(start)));
        }
        let plan = self.plan(index, len);
        let kept = crate::par::filter_parts(start..len.max(start), cancel, |part, out| {
            let mut parents = ParentCursor::new();
            out.extend(part.filter(|&row| {
                plan.by_index(index, row) && plan.text.iter().all(|c| c.passes_row(rows, row, &mut parents))
            }));
        })?;
        let mut visible = RowSet::from(kept);
        visible.optimize();
        Some(visible)
    }

    /// The Filter compiled for a view of `len` rows (task 5.3): the
    /// conditions read from `index` alone (value ids, the Time Range), and
    /// those that need the text of a row's value, tested only on the rows
    /// that pass the first.
    fn plan<'a>(&self, index: &'a ViewIndexRead<'a>, len: usize) -> Plan<'a> {
        let stale = index.rows() != len;
        // Value ids of rows other than these say nothing of them.
        let ids_index = (!stale).then_some(index);
        let mut by_ids: Vec<(bool, CompiledCondition)> = Vec::new();
        let mut text = Vec::new();
        // A column is two conditions: one of its shown values, none of its hidden ones.
        for cf in self.columns.iter() {
            let hidden = cf.hidden_condition();
            let parts = [(false, &cf.condition), (true, &hidden)];
            for (hide, condition) in parts.into_iter().filter(|(_, c)| c.is_active()) {
                let compiled = CompiledCondition::new(condition, ids_index);
                if compiled.ids.is_some() {
                    by_ids.push((hide, compiled));
                } else {
                    text.push(TextCondition { test: compiled.text, hide });
                }
            }
        }
        let (from, to) = self.time_range.bounds(index.anchor_day());
        let time_active = (from.is_some() || to.is_some()) && !stale;
        Plan { by_ids, text, time: time_active.then_some((from, to)) }
    }
}

/// A Filter compiled for one view.
struct Plan<'a> {
    /// Columns tested by value id, and whether each hides.
    by_ids: Vec<(bool, CompiledCondition<'a>)>,
    /// Columns tested by the text of the row's value.
    text: Vec<TextCondition>,
    /// The Time Range's bounds, when it applies.
    time: Option<(Option<f64>, Option<f64>)>,
}

impl Plan<'_> {
    /// Whether `row` passes the conditions read from the index alone.
    fn by_index(&self, index: &ViewIndexRead, row: usize) -> bool {
        let columns_ok = self.by_ids.iter().all(|(hide, compiled)| compiled.by_id(row).unwrap_or(false) != *hide);
        columns_ok
            && self.time.is_none_or(|(from, to)| match index.effective_timestamp(row) {
                None => true,
                Some(ts) => from.is_none_or(|f| ts >= f) && to.is_none_or(|t| ts <= t),
            })
    }
}

/// A column's condition that needs the text of a row's value: the Filter
/// has no value ids for the column (too many values, or rows it does not
/// cover).
#[derive(Debug, Clone)]
struct TextCondition {
    test: ValueTest,
    hide: bool,
}

impl TextCondition {
    /// Whether the row `row` of `rows` passes.
    fn passes_row<R: Rows + ?Sized>(&self, rows: &R, row: usize, parents: &mut ParentCursor) -> bool {
        self.test.matches_row(rows, row, parents) != self.hide
    }
}

#[cfg(test)]
mod time_bound_tests {
    use super::{InvalidTime, parse_time_bound};

    #[test]
    fn reads_times_of_day() {
        const DAY: f64 = 86_400.0 * 20_000.0;
        assert_eq!(parse_time_bound("9:42", DAY), Ok(Some(DAY + 34_920.0)));
        assert_eq!(parse_time_bound("10:42:03.25", DAY), Ok(Some(DAY + 38_523.25)));
        assert_eq!(parse_time_bound("10:42:03,25", DAY), Ok(Some(DAY + 38_523.25)));
        for text in ["10:4", "25:00", "10:42:03,"] {
            assert_eq!(parse_time_bound(text, DAY), Err(InvalidTime), "{text}");
        }
    }
}

#[cfg(test)]
mod column_condition_tests {
    use super::{ColumnFilter, FilterState, ValueState};
    use crate::filter_index::FilterIndex;
    use crate::highlight::{HighlightRule, paint_rows, paint_rows_with};
    use crate::model::{LogEntry, LogLevel};
    use crate::palette::HighlightColor;

    /// A Filter saved with Hide Mode (every value of the column hidden)
    /// loads with each of its values hidden; Highlight Rules load and save
    /// byte for byte as before.
    #[test]
    fn old_json_round_trips() {
        let filter = r#"{"columns":[{"column":"module","values":["db"],"custom":["time out"],"hide":true}],"time_range":{"from":"","to":"10:00"}}"#;
        let state: FilterState = serde_json::from_str(filter).unwrap();
        let c = &state.columns[0];
        assert_eq!(c.condition.column, "module");
        assert!(c.condition.values.is_empty() && c.condition.custom.is_empty());
        assert_eq!((c.hidden.clone(), c.hidden_custom.clone()), (vec!["db".to_string()], vec!["time out".to_string()]));
        let saved = r#"{"columns":[{"column":"module","values":[],"custom":[],"hidden":["db"],"hidden_custom":["time out"]}],"time_range":{"from":"","to":"10:00"}}"#;
        assert_eq!(serde_json::to_string(&state).unwrap(), saved);
        assert_eq!(serde_json::from_str::<FilterState>(saved).unwrap(), state);

        let shown = r#"{"columns":[{"column":"module","values":["db"],"custom":[],"hide":false}]}"#;
        let state: FilterState = serde_json::from_str(shown).unwrap();
        assert_eq!(state.columns[0].condition.values, vec!["db".to_string()]);
        assert!(state.columns[0].hidden.is_empty());

        let bare: ColumnFilter = serde_json::from_str(r#"{"column":"level"}"#).unwrap();
        assert_eq!(serde_json::to_string(&bare).unwrap(), r#"{"column":"level","values":[],"custom":[]}"#);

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

        // Hidden instead of shown: the others.
        filter.cycle_value("module", "DB");
        filter.cycle_custom("module", "cach");
        let hidden: Vec<usize> = filter.evaluate(&index.read(), &entries).iter().collect();
        assert_eq!(hidden, vec![3, 5]);
    }

    /// One column showing some values and hiding others: a row must meet
    /// a shown one and none of the hidden; a row with no value in it is
    /// hidden while the column shows values, kept while it only hides.
    #[test]
    fn a_column_shows_some_values_and_hides_others() {
        let paths = ["/api/orders", "/api/health", "/web/home", "/api/users"];
        let entries: Vec<LogEntry> = paths
            .iter()
            .enumerate()
            .map(|(i, m)| LogEntry::new(i + 1, i as f64, String::new(), m.to_string(), LogLevel::Info, m.to_string(), m.to_string()))
            .collect();
        let index = FilterIndex::build(&entries);
        let mut f = FilterState::new();
        f.add_custom("module", "/api/");
        f.cycle_value("module", "/api/health");
        f.cycle_value("module", "/api/health");
        assert_eq!(f.value_state("module", "/API/HEALTH"), ValueState::Hide);
        let by_ids: Vec<usize> = f.evaluate(&index.read(), &entries).iter().collect();
        assert_eq!(by_ids, vec![0, 3]);
        let by_text: Vec<usize> = f.evaluate(&FilterIndex::build(&Vec::<LogEntry>::new()).read(), &entries).iter().collect();
        assert_eq!(by_text, vec![0, 3]);
        assert_eq!(f.columns[0].summary(|v| v.to_string()), "“/api/” · not /api/health");

        // Only hidden: every other row.
        f.cycle_custom("module", "/api/");
        f.cycle_custom("module", "/api/");
        assert!(f.columns[0].condition.custom.is_empty() && f.columns[0].hidden_custom.is_empty());
        let rows: Vec<usize> = f.evaluate(&index.read(), &entries).iter().collect();
        assert_eq!(rows, vec![0, 2, 3]);
        // The third press turns it off: no condition left, the column goes.
        f.cycle_value("module", "/api/health");
        assert!(f.columns.is_empty());
    }
}

#[cfg(test)]
mod continuation_tests {
    //! A Filter or Highlight Rule over long stack traces: every line of a
    //! trace takes its Parent Line's value, found in linear time, across
    //! parts run in parallel, and a cancelled run gives up.
    use super::FilterState;
    use crate::filter_index::{FilterIndex, ParentCursor};
    use crate::highlight::{HighlightRule, paint_rows_cancellable, paint_rows_with};
    use crate::marker::TextMarker;
    use crate::model::{LogEntry, LogLevel};
    use crate::palette::HighlightColor;
    use crate::rows::{RowRef, Rows};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// Rows that count how often a row is looked at.
    struct Counted {
        entries: Vec<LogEntry>,
        looks: AtomicUsize,
    }

    impl Counted {
        fn new(entries: Vec<LogEntry>) -> Self {
            Self { entries, looks: AtomicUsize::new(0) }
        }

        fn looks(&self) -> usize {
            self.looks.swap(0, Ordering::Relaxed)
        }
    }

    impl Rows for Counted {
        fn len(&self) -> usize {
            self.entries.len()
        }

        fn get(&self, row: usize) -> Option<RowRef<'_>> {
            self.looks.fetch_add(1, Ordering::Relaxed);
            <[LogEntry]>::get(&self.entries, row).map(RowRef::Borrowed)
        }

        fn file_id(&self, _: usize) -> Option<&str> {
            None
        }

        fn source(&self, _: usize) -> Option<&str> {
            None
        }

        fn markers(&self, _: usize) -> &[TextMarker] {
            &[]
        }
    }

    /// `parents` lines, each followed by `trace` Continuation Lines; every
    /// third parent is in module `pay` and says `boom`, the others `db`.
    /// A trace line's own module and text are another's (`trace`).
    fn traced(parents: usize, trace: usize) -> Vec<LogEntry> {
        let mut out = Vec::with_capacity(parents * (trace + 1));
        for p in 0..parents {
            let (module, text) = if p % 3 == 0 { ("pay", "boom") } else { ("db", "fine") };
            let parent = out.len();
            let line = format!("{module} {text} {p}");
            out.push(LogEntry::new(parent + 1, p as f64, String::new(), module.into(), LogLevel::Error, line.clone(), line));
            for t in 0..trace {
                let line = format!("    at trace.Frame{t}");
                let mut e = LogEntry::new(out.len() + 1, p as f64, String::new(), "trace".into(), LogLevel::Error, line.clone(), line);
                e.parent = Some(parent + 1);
                out.push(e);
            }
        }
        out
    }

    /// The rows whose parent (or own line) is a `pay` line, walked naively.
    fn expected(entries: &[LogEntry]) -> Vec<usize> {
        let mut out = Vec::new();
        let mut pay = false;
        for (i, e) in entries.iter().enumerate() {
            if e.parent.is_none() {
                pay = e.tag() == "pay";
            }
            if pay {
                out.push(i);
            }
        }
        out
    }

    /// An index of no rows: every condition is tested by the text of the
    /// rows' values (the path that walks to a Parent Line).
    fn text_only() -> FilterIndex {
        FilterIndex::build(&Vec::<LogEntry>::new())
    }

    #[test]
    fn the_cursor_finds_the_parent_a_walk_does() {
        let entries = traced(7, 5);
        let walk = |row: usize| {
            let mut r = row;
            while r > 0 && entries[r].parent.is_some() {
                r -= 1;
            }
            r
        };
        // In order, every other row, and backwards: the same as a walk.
        let mut c = ParentCursor::new();
        assert!((0..entries.len()).all(|r| c.parent_of(&entries, r) == walk(r)));
        let mut c = ParentCursor::new();
        assert!((0..entries.len()).step_by(2).all(|r| c.parent_of(&entries, r) == walk(r)));
        let mut c = ParentCursor::new();
        assert!((0..entries.len()).rev().all(|r| c.parent_of(&entries, r) == walk(r)));
    }

    /// Regression: a 500-line stack trace made a text Filter walk back up
    /// the trace for each of its lines (125,000 looks per trace).
    #[test]
    fn a_long_trace_is_filtered_in_linear_time() {
        let rows = Counted::new(traced(4, 500));
        let n = rows.len();
        let index = text_only();
        let mut f = FilterState::new();
        f.toggle_value("module", "pay");
        let got: Vec<usize> = f.evaluate(&index.read(), &rows).iter().collect();
        assert_eq!(got, expected(&rows.entries));
        // Each row: one look to know it continues, one at its parent's value.
        let looks = rows.looks();
        assert!(looks <= 3 * n, "{looks} looks at {n} rows");

        let rule = HighlightRule::new(1, "module", &["pay".to_string()], &[], HighlightColor::Custom("#AABBCC".into())).unwrap();
        let paints = paint_rows_with(&[rule], &rows, None, 0);
        let painted: Vec<usize> = (0..n).filter(|&r| paints.get(r).is_some()).collect();
        assert_eq!(painted, got);
        let looks = rows.looks();
        assert!(looks <= 3 * n, "{looks} looks at {n} rows");
    }

    /// Enough rows to be split across threads, traces crossing the parts'
    /// edges: the same rows as one walk in order.
    #[test]
    fn parallel_parts_give_the_rows_in_order() {
        let entries = traced(60, 499);
        assert!(entries.len() > 20_000 && entries.len() % crate::par::PART_ROWS != 0);
        let index = text_only();
        let mut f = FilterState::new();
        f.add_custom("message", "boom");
        f.toggle_value("module", "pay");
        let want = expected(&entries);
        let got: Vec<usize> = f.evaluate(&index.read(), &entries).iter().collect();
        assert_eq!(got, want);
        f.cycle_value("module", "pay");
        let hidden: Vec<usize> = f.evaluate(&index.read(), &entries).iter().collect();
        assert!(hidden.is_empty(), "no `pay` row also is not `pay`");

        let rule = HighlightRule::new(1, "message", &[], &["boom".to_string()], HighlightColor::Custom("#AABBCC".into())).unwrap();
        let paints = paint_rows_with(&[rule], &entries, None, 0);
        let painted: Vec<usize> = (0..entries.len()).filter(|&r| paints.get(r).is_some()).collect();
        assert_eq!(painted, want);
    }

    #[test]
    fn a_cancelled_run_gives_up() {
        let entries = traced(60, 499);
        let index = text_only();
        let mut f = FilterState::new();
        f.toggle_value("module", "pay");
        let cancel = AtomicBool::new(true);
        assert!(f.evaluate_cancellable(&index.read(), &entries, &cancel).is_none());
        let rule = HighlightRule::new(1, "module", &["pay".to_string()], &[], HighlightColor::Custom("#AABBCC".into())).unwrap();
        assert!(paint_rows_cancellable(&[rule.clone()], &entries, None, 0, &cancel).is_none());
        // Not cancelled: the rows.
        let go = AtomicBool::new(false);
        assert_eq!(f.evaluate_cancellable(&index.read(), &entries, &go).map(|s| s.len()), Some(expected(&entries).len()));
        assert!(paint_rows_cancellable(&[rule], &entries, None, 0, &go).is_some());
    }
}
