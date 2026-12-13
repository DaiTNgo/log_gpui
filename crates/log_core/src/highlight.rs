//! Highlight Rules: a color for every row whose value in one column meets a
//! condition. A rule is written like a Filter condition (ticked values,
//! Custom Values containing text, joined by OR) but never hides a row.

use crate::filter::{ColumnCondition, CompiledCondition};
use crate::filter_index::{ParentCursor, ViewIndexRead};
use crate::palette::HighlightColor;
use crate::rows::Rows;
use crate::unicode_text;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Column key of the message text. Highlight Rules may use it, with Custom
/// Values only; it is not a Filter column.
pub const MESSAGE_COLUMN: &str = "message";
/// Column key of the timestamp, which Highlight Rules cannot use.
const TIMESTAMP_COLUMN: &str = "timestamp";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightRule {
    pub id: u64,
    /// The column's condition, as a Filter column's.
    #[serde(flatten)]
    pub condition: ColumnCondition,
    pub color: HighlightColor,
    #[serde(default = "enabled_by_default")]
    pub(crate) enabled: bool,
}

fn enabled_by_default() -> bool {
    true
}

/// Why a Highlight Rule could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleError {
    /// TIMESTAMP is not a column of Highlight Rules.
    TimestampColumn,
    /// MESSAGE takes Custom Values only.
    MessageNeedsCustomValue,
    /// No value and no Custom Value.
    NoCondition,
}

impl HighlightRule {
    /// Make a rule. Values are given in any case and stored folded; blank
    /// Custom Values are dropped.
    pub fn new(
        id: u64,
        column: &str,
        values: &[String],
        custom: &[String],
        color: HighlightColor,
    ) -> Result<Self, RuleError> {
        if column == TIMESTAMP_COLUMN {
            return Err(RuleError::TimestampColumn);
        }
        let mut folded: Vec<String> = Vec::new();
        for v in values {
            let f = unicode_text::fold(v);
            if !folded.contains(&f) {
                folded.push(f);
            }
        }
        let mut customs: Vec<String> = Vec::new();
        for c in custom {
            let c = c.trim();
            if !c.is_empty() && !customs.iter().any(|x| unicode_text::fold(x) == unicode_text::fold(c)) {
                customs.push(c.to_string());
            }
        }
        if column == MESSAGE_COLUMN && !folded.is_empty() {
            return Err(RuleError::MessageNeedsCustomValue);
        }
        if folded.is_empty() && customs.is_empty() {
            return Err(RuleError::NoCondition);
        }
        let condition = ColumnCondition { column: column.to_string(), values: folded, custom: customs };
        Ok(Self { id, condition, color, enabled: true })
    }
}

/// The paint of one row: the rule that won and whether it is the winning
/// rule's cell condition that this row meets (always, by construction: a rule
/// has one column, so the cell is that column's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowPaint {
    /// Position of the winning rule in the list.
    pub rule: usize,
    color: HighlightColor,
    /// Column key of the cell that meets the condition.
    column: String,
}

/// Most rules that paint: a row keeps its rule in one byte.
const MAX_PAINTING_RULES: usize = u8::MAX as usize;

/// The paint of each row: one byte per row, the rule that won (0: none),
/// and the paints of the rules (task 7.1). With no rule that paints, no
/// byte is kept: every row is unpainted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowPaints {
    paints: Vec<Arc<RowPaint>>,
    rows: Vec<u8>,
    /// The rows painted, `rows.len()` unless no rule paints.
    covered: usize,
}

impl RowPaints {
    /// Paints of `covered` rows; `rows` is empty when no rule paints.
    fn new(paints: Vec<Arc<RowPaint>>, rows: Vec<u8>, covered: usize) -> Self {
        debug_assert!(rows.is_empty() || rows.len() == covered);
        Self { paints, rows, covered }
    }

    /// The paint of `row`, if a rule paints it.
    pub fn get(&self, row: usize) -> Option<&RowPaint> {
        let at = *self.rows.get(row)?;
        at.checked_sub(1).and_then(|i| self.paints.get(i as usize)).map(|p| &**p)
    }

    /// The paint of each row in order.
    #[cfg(test)]
    pub(crate) fn iter(&self) -> impl Iterator<Item = Option<&RowPaint>> + '_ {
        (0..self.covered).map(|row| self.get(row))
    }
}

/// A rule compiled to test a whole log against it.
struct CompiledRule<'a> {
    condition: CompiledCondition<'a>,
    paint: Arc<RowPaint>,
}

impl<'a> CompiledRule<'a> {
    fn new(index: usize, rule: &HighlightRule, columns: Option<&'a ViewIndexRead<'a>>) -> Self {
        let column = rule.condition.column.clone();
        Self {
            condition: CompiledCondition::new(&rule.condition, columns),
            paint: Arc::new(RowPaint { rule: index, color: rule.color.clone(), column }),
        }
    }

    fn matches_row<R: Rows + ?Sized>(&self, entries: &R, row: usize, parents: &mut ParentCursor) -> bool {
        self.condition.matches_row(entries, row, parents)
    }
}

fn compile<'a>(rules: &'a [HighlightRule], columns: Option<&'a ViewIndexRead<'a>>) -> Vec<CompiledRule<'a>> {
    rules
        .iter()
        .enumerate()
        .filter(|(_, r)| r.enabled)
        .take(MAX_PAINTING_RULES)
        .map(|(i, r)| CompiledRule::new(i, r, columns))
        .collect()
}

/// The paint of every row of `entries`, for the rows' own order.
#[cfg(test)]
pub(crate) fn paint_rows<R: Rows + ?Sized>(rules: &[HighlightRule], entries: &R) -> RowPaints {
    paint_rows_from(rules, entries, 0)
}

/// The paint of the rows from `from` on, to go after the paints of the rows
/// before it.
#[cfg(test)]
fn paint_rows_from<R: Rows + ?Sized>(rules: &[HighlightRule], entries: &R, from: usize) -> RowPaints {
    paint_rows_with(rules, entries, None, from)
}

/// `paint_rows_from`, testing rows by the value ids of `columns` (the
/// rows' Filter columns) where it keeps them, without reading the rows.
pub fn paint_rows_with<R: Rows + ?Sized>(
    rules: &[HighlightRule],
    entries: &R,
    columns: Option<&ViewIndexRead>,
    from: usize,
) -> RowPaints {
    paint_rows_cancellable(rules, entries, columns, from, &AtomicBool::new(false)).unwrap_or_default()
}

/// [`paint_rows_with`], giving up with `None` soon after `cancel` is set
/// (the rules changed again). The rows are painted in parts across the
/// cores; each part walks its rows in order, so a stack trace's lines find
/// their Parent Line in one step each.
pub fn paint_rows_cancellable<R: Rows + ?Sized>(
    rules: &[HighlightRule],
    entries: &R,
    columns: Option<&ViewIndexRead>,
    from: usize,
    cancel: &AtomicBool,
) -> Option<RowPaints> {
    // Value ids of rows other than these say nothing of them.
    let columns = columns.filter(|c| c.rows() == entries.len());
    let compiled = compile(rules, columns);
    let count = entries.len().saturating_sub(from);
    let paints = compiled.iter().map(|rule| rule.paint.clone()).collect();
    if compiled.is_empty() {
        return Some(RowPaints::new(paints, Vec::new(), count));
    }
    let parts = crate::par::map_parts(from..from + count, cancel, |part| {
        let mut parents = ParentCursor::new();
        part.map(|row| {
            compiled.iter().position(|rule| rule.matches_row(entries, row, &mut parents)).map_or(0, |at| at as u8 + 1)
        })
        .collect::<Vec<u8>>()
    })?;
    Some(RowPaints::new(paints, parts.concat(), count))
}
