//! Highlight Rules: the paint of each row of the open view, the Scan that
//! paints the rows a rule needs the text of, and the "+ Add rule" form.
//! Moved from `log_gpui::app::highlights`. The rules belong to the active
//! Project, so the commands that read them take them as an argument.

use super::State;
use crate::filter_index::column_value;
use crate::highlight::{
    HighlightRule, RuleError, TextRule, count_matches_from, count_matches_with, paint_rows_split, paint_rows_with,
};
use crate::index::file::IndexedFile;
use crate::index::scan::block_order;
use crate::index::view_rows::unpack;
use crate::palette::{HighlightColor, next_rule_color};
use crate::space_view::ParsedFile;
use crate::view_data::ViewData;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Rows around the top row painted at once: more than a screen.
const PAINTED_AT_ONCE: usize = 400;

/// A Scan painting the rows a rule needs the text of (task 7.2); dropping
/// it stops it.
pub struct PaintScan {
    pub generation: u64,
    cancel: Arc<AtomicBool>,
}

impl Drop for PaintScan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// What a Scan read of some rows: the byte of each, and how many of them
/// (not Continuation Lines) each rule that needs the text meets.
pub struct Painted {
    pub rows: Vec<(usize, u8)>,
    pub counts: Vec<(u64, usize)>,
    pub done: bool,
}

/// Paint Scans started: each one's number.
static PAINT_SCANS: AtomicU64 = AtomicU64::new(0);

type PaintFiles = Vec<Option<(Arc<IndexedFile>, Option<Arc<str>>)>>;

/// What a paint Scan reads on its worker.
pub struct PaintScanRun {
    pub generation: u64,
    cancel: Arc<AtomicBool>,
    unread: Vec<(usize, u8)>,
    packed: Vec<u64>,
    files: PaintFiles,
    text: Vec<TextRule>,
    around: usize,
}

impl PaintScanRun {
    /// Read the rows block by block, the ones around the top row first,
    /// handing each result to `send`.
    pub fn run(self, send: &dyn Fn(Result<Painted, String>)) {
        let order = block_order(0..self.unread.len(), self.around);
        let last = order.len().saturating_sub(1);
        for (n, block) in order.into_iter().enumerate() {
            if self.cancel.load(Ordering::Acquire) {
                return;
            }
            let painted = paint_block(&block, &self.unread, &self.packed, &self.files, &self.text).map(|mut p| {
                p.done = n == last;
                p
            });
            let failed = painted.is_err();
            send(painted);
            if failed {
                return;
            }
        }
    }
}

/// What `State::paint_scan_found` tells its caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaintFound {
    /// A Scan of another generation (or none): nothing changed.
    Stale,
    /// The rows moved or could not be read: paint everything again
    /// (`recompute_highlight_paints`, `start_paint_scan`).
    Again,
    /// Rows were painted; more come.
    Progress,
    /// Rows were painted and the Scan is over.
    Done,
}

/// The "+ Add rule" form while it is open.
#[derive(Debug, Clone)]
pub struct RuleForm {
    /// Column key chosen, if any.
    pub column: Option<String>,
    /// Ticked Filter Values, as shown (case folded when the rule is made).
    pub values: Vec<String>,
    pub custom: Vec<String>,
    pub color: HighlightColor,
    pub error: Option<&'static str>,
}

impl<P> State<P> {
    /// Work out the paint of every row of the open view. Only the Parsed
    /// View shows it.
    ///
    /// A rule that needs the text of the rows' values (a Custom Value on
    /// `message`, a column with too many values) paints at once the rows
    /// held in memory and those around the top row (`top`); the rows of
    /// files read from disk are painted by a Scan (`start_paint_scan`).
    pub fn recompute_highlight_paints(&mut self, rules: &[HighlightRule], view: &ViewData, parsed: &HashMap<String, ParsedFile>, top: usize) {
        self.paint_scan = None;
        self.paint_scan_wanted = None;
        let rows = view.bind(parsed);
        let index = self.filter_index.read(&view.rows);
        let columns = Some(&index);
        let around = top.saturating_sub(PAINTED_AT_ONCE / 4)..top + PAINTED_AT_ONCE;
        let read = |row: usize| around.contains(&row);
        let split = paint_rows_split(rules, &rows, columns, 0, read);
        let text_ids: Vec<u64> = split.text.iter().map(|t| t.id).collect();
        let read_rows: Vec<usize> = if split.unread.is_empty() {
            Vec::new()
        } else {
            let mut unread = split.unread.iter().map(|&(r, _)| r).peekable();
            (0..rows.len())
                .filter(|&r| {
                    while unread.peek().is_some_and(|&u| u < r) {
                        unread.next();
                    }
                    unread.peek() != Some(&r)
                })
                .collect()
        };
        self.rule_counts = rules
            .iter()
            .map(|r| {
                // A rule that needs the text counts the rows read here; the
                // Scan adds the others.
                let count = if text_ids.contains(&r.id) && !split.unread.is_empty() {
                    count_matches_with(r, &rows, columns, &read_rows)
                } else {
                    count_matches_from(r, &rows, columns, 0)
                };
                (r.id, count)
            })
            .collect();
        drop(rows);
        self.highlight_paints = Arc::new(split.paints);
        if !split.unread.is_empty() {
            self.paint_scan_wanted = Some((split.text, split.unread));
        }
    }

    /// Prepare the Scan painting the rows `recompute_highlight_paints` left
    /// for it, if it left any; the rows around the top row (`top`) are read
    /// first. Run it on a worker and feed its results to `paint_scan_found`.
    pub fn start_paint_scan(&mut self, view: &ViewData, parsed: &HashMap<String, ParsedFile>, top: usize) -> Option<PaintScanRun> {
        let (text, unread) = self.paint_scan_wanted.take()?;
        let packed: Vec<u64> = unread.iter().map(|&(r, _)| view.rows.packed(r).unwrap_or(u64::MAX)).collect();
        let files: PaintFiles = view
            .files
            .iter()
            .map(|f| parsed.get(&*f.file_id).and_then(|p| p.indexed.clone()).map(|i| (i, f.source.clone())))
            .collect();
        let around = unread.partition_point(|&(r, _)| r < top).min(unread.len().saturating_sub(1));
        let cancel = Arc::new(AtomicBool::new(false));
        let generation = PAINT_SCANS.fetch_add(1, Ordering::Relaxed);
        self.paint_scan = Some(PaintScan { generation, cancel: cancel.clone() });
        Some(PaintScanRun { generation, cancel, unread, packed, files, text, around })
    }

    /// What the paint Scan `generation` read, started on rows epoch `epoch`
    /// (`current_epoch` is the one now).
    pub fn paint_scan_found(&mut self, generation: u64, epoch: u64, current_epoch: u64, painted: Result<Painted, String>) -> PaintFound {
        if self.paint_scan.as_ref().is_none_or(|s| s.generation != generation) {
            return PaintFound::Stale;
        }
        let painted = match painted {
            Ok(painted) if epoch == current_epoch => painted,
            // Rows moved meanwhile, or could not be read: paint again.
            _ => return PaintFound::Again,
        };
        let paints = Arc::make_mut(&mut self.highlight_paints).rows_mut();
        for (row, byte) in painted.rows {
            if let Some(at) = paints.get_mut(row) {
                *at = byte;
            }
        }
        for (id, n) in painted.counts {
            *self.rule_counts.entry(id).or_insert(0) += n;
        }
        if painted.done {
            self.paint_scan = None;
            PaintFound::Done
        } else {
            PaintFound::Progress
        }
    }

    /// Whether a Scan is painting rows.
    pub fn paint_is_scanning(&self) -> bool {
        self.paint_scan.is_some()
    }

    /// Paint the rows from `from` on, appended after the rows painted, and
    /// count them in the rules' counts. False when the paints did not cover
    /// the rows before `from` (the caller paints everything again).
    pub fn extend_highlight_paints(&mut self, rules: &[HighlightRule], view: &ViewData, parsed: &HashMap<String, ParsedFile>, from: usize) -> bool {
        if self.highlight_paints.len() != from {
            return false;
        }
        let rows = view.bind(parsed);
        let index = self.filter_index.read(&view.rows);
        let columns = Some(&index);
        let new = paint_rows_with(rules, &rows, columns, from);
        let counts: Vec<(u64, usize)> = rules.iter().map(|r| (r.id, count_matches_from(r, &rows, columns, from))).collect();
        drop(rows);
        Arc::make_mut(&mut self.highlight_paints).extend(new);
        for (id, n) in counts {
            *self.rule_counts.entry(id).or_insert(0) += n;
        }
        true
    }

    // ── The "+ Add rule" form ───────────────────────────────────────────

    /// "+" on the Highlights header: the New rule form. One already open
    /// keeps what was entered. `rule_count` is how many rules there are (the
    /// next color of the palette follows it).
    pub fn open_rule_form(&mut self, rule_count: usize) {
        if self.rule_form.is_some() {
            return;
        }
        let color = next_rule_color(rule_count);
        self.rule_form = Some(RuleForm { column: None, values: Vec::new(), custom: Vec::new(), color, error: None });
    }

    pub fn cancel_rule_form(&mut self) {
        self.rule_form = None;
    }

    pub fn rule_form_pick_column(&mut self, key: &str) {
        if let Some(form) = &mut self.rule_form {
            form.column = Some(key.to_string());
            form.values.clear();
            form.custom.clear();
            form.error = None;
        }
    }

    pub fn rule_form_toggle_value(&mut self, value: &str) {
        if let Some(form) = &mut self.rule_form {
            match form.values.iter().position(|v| v == value) {
                Some(pos) => {
                    form.values.remove(pos);
                }
                None => form.values.push(value.to_string()),
            }
            form.error = None;
        }
    }

    /// Add a Custom Value to the form. Blank or repeated text is ignored.
    pub fn rule_form_add_custom(&mut self, text: &str) -> bool {
        let text = text.trim();
        let Some(form) = &mut self.rule_form else { return false };
        if text.is_empty() || form.custom.iter().any(|c| c == text) {
            return false;
        }
        form.custom.push(text.to_string());
        form.error = None;
        true
    }

    pub fn rule_form_remove_custom(&mut self, text: &str) {
        if let Some(form) = &mut self.rule_form {
            form.custom.retain(|c| c != text);
        }
    }

    pub fn rule_form_set_color(&mut self, color: HighlightColor) {
        if let Some(form) = &mut self.rule_form {
            form.color = color;
        }
    }

    /// Submit the form: what the rule is made of, or `None` (with the form's
    /// error set) when no column was chosen. Report the result of making
    /// the rule with `rule_form_submitted`.
    pub fn rule_form_submit(&mut self) -> Option<(String, Vec<String>, Vec<String>, HighlightColor)> {
        let form = self.rule_form.clone()?;
        let Some(column) = form.column.clone() else {
            if let Some(f) = &mut self.rule_form {
                f.error = Some("Choose a column");
            }
            return None;
        };
        Some((column, form.values, form.custom, form.color))
    }

    /// The rule of `rule_form_submit` was made (the form closes) or refused.
    pub fn rule_form_submitted(&mut self, result: Result<(), RuleError>) {
        match result {
            Ok(()) => self.rule_form = None,
            Err(e) => {
                if let Some(f) = &mut self.rule_form {
                    f.error = Some(match e {
                        RuleError::TimestampColumn => "Timestamp cannot be highlighted",
                        RuleError::MessageNeedsCustomValue => "Message takes added values only",
                        RuleError::NoCondition => "Tick a value or add one",
                    });
                }
            }
        }
    }

    /// The value search of the form starts empty for each column it is
    /// shown for: true when the column changed since the last call.
    pub fn rule_search_scope_changed(&mut self) -> bool {
        let scope = self.rule_form.as_ref().and_then(|f| f.column.clone());
        if scope != self.rule_search_scope {
            self.rule_search_scope = scope;
            return true;
        }
        false
    }
}

/// Read the rows `block` (positions in `unread` and `packed`) from their
/// files and paint them: the first rule of `text` a row's value meets,
/// unless the rule told by value ids comes first.
pub fn paint_block(
    block: &Range<usize>,
    unread: &[(usize, u8)],
    packed: &[u64],
    files: &[Option<(Arc<IndexedFile>, Option<Arc<str>>)>],
    text: &[TextRule],
) -> Result<Painted, String> {
    let mut by_file: BTreeMap<usize, Vec<(usize, usize)>> = Default::default();
    for i in block.clone() {
        let (file, pos) = unpack(packed[i]);
        by_file.entry(file).or_default().push((pos, i));
    }
    let mut rows = Vec::with_capacity(block.len());
    let mut counts = vec![0usize; text.len()];
    for (file, mut lines) in by_file {
        let Some((indexed, source)) = files.get(file).and_then(|f| f.as_ref()) else {
            return Err("the file is no longer read".into());
        };
        lines.sort_unstable();
        let positions: Vec<usize> = lines.iter().map(|&(pos, _)| pos).collect();
        let mut next = 0;
        indexed
            .each_entry_at(&positions, |line, entry, parent| {
                while lines[next].0 != line {
                    next += 1;
                }
                let (row, by_ids) = unread[lines[next].1];
                let value = |key: &str| match key {
                    "source" => source.as_deref().filter(|s| !s.is_empty()),
                    "stream" => column_value(entry, "stream"),
                    key => column_value(parent, key),
                };
                let mut byte = by_ids;
                let mut won = false;
                for (i, rule) in text.iter().enumerate() {
                    if !rule.matches(value(&rule.column)) {
                        continue;
                    }
                    if !entry.is_continuation() {
                        counts[i] += 1;
                    }
                    if !won && (by_ids == 0 || rule.at < by_ids) {
                        byte = rule.at;
                        won = true;
                    }
                }
                rows.push((row, byte));
            })
            .map_err(|e| e.to_string())?;
    }
    let counts = text.iter().zip(counts).map(|(rule, n)| (rule.id, n)).collect();
    Ok(Painted { rows, counts, done: false })
}
