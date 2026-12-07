//! Filter: evaluating it on the rows, the Scan for the conditions that need
//! the rows' text, and the state of the Filter section of the context
//! sidebar. Moved from `log_gpui::app::filter`.

use super::State;
use crate::filter::{FilterPass, TextCondition};
use crate::filter_index::{ViewIndex, column_value};
use crate::index::file::IndexedFile;
use crate::index::scan::{Found, scan_blocks};
use crate::index::view_rows::unpack;
use crate::space_view::ParsedFile;
use crate::view_data::{FileEntries, ViewData};
use crate::workspace::log_space::LogSpace;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// UI-only state of the Filter section in the context sidebar (what the
/// GPUI `FilterUi` keeps besides its input entities).
#[derive(Debug, Clone)]
pub struct FilterPanel {
    /// The "Add filter" column list is open.
    pub picker_open: bool,
    /// Column whose values are being edited (at most one at a time).
    pub expanded: Option<String>,
    /// Column the value search was last reset for; a different column clears it.
    pub search_scope: Option<String>,
    /// The Time Range inputs must be rewritten from the Filter (set when the
    /// Filter is replaced, e.g. after switching file).
    pub inputs_dirty: bool,
}

impl Default for FilterPanel {
    fn default() -> Self {
        Self { picker_open: false, expanded: None, search_scope: None, inputs_dirty: true }
    }
}

impl FilterPanel {
    pub fn toggle_picker(&mut self) {
        self.picker_open = !self.picker_open;
    }

    /// Open a column for editing (or close it when it is already open).
    pub fn toggle_column(&mut self, key: &str) {
        let open = self.expanded.as_deref() == Some(key);
        self.expanded = if open { None } else { Some(key.to_string()) };
        self.picker_open = false;
    }

    /// Choose a column from the "Add filter" list; false when it is not
    /// available (nothing changes).
    pub fn pick_column(&mut self, key: &str, available: bool) -> bool {
        if available {
            self.expanded = Some(key.to_string());
            self.picker_open = false;
        }
        available
    }

    /// The Filter of `key` was cleared.
    pub fn column_cleared(&mut self, key: &str) {
        if self.expanded.as_deref() == Some(key) {
            self.expanded = None;
        }
    }

    /// The whole Filter was cleared.
    pub fn cleared(&mut self) {
        self.expanded = None;
        self.inputs_dirty = true;
    }

    /// The value search starts empty for each column it is shown for: true
    /// when the column changed since the last call (the field must be cleared).
    pub fn value_search_scope_changed(&mut self) -> bool {
        if self.expanded != self.search_scope {
            self.search_scope = self.expanded.clone();
            return true;
        }
        false
    }

    /// Take the "inputs must be rewritten" flag.
    pub fn take_inputs_dirty(&mut self) -> bool {
        std::mem::take(&mut self.inputs_dirty)
    }
}

/// Filter Scans started: each one's number.
static SCANS: AtomicU64 = AtomicU64::new(0);

/// A Scan checking the Filter conditions that need the rows' text; dropping
/// it stops the Scan.
pub struct FilterScan {
    pub generation: u64,
    cancel: Arc<AtomicBool>,
    /// The rows that passed without it (of files held in memory).
    held: Vec<usize>,
    /// The rows it checks, ascending.
    rows: Arc<Vec<usize>>,
    /// Rows the view had when it started.
    scanned_rows: usize,
}

impl Drop for FilterScan {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

pub type ScanFiles = Vec<Option<(Arc<IndexedFile>, Option<Arc<str>>)>>;

/// What a Filter Scan reads on its worker.
pub struct FilterScanRun {
    pub generation: u64,
    cancel: Arc<AtomicBool>,
    packed: Vec<u64>,
    files: ScanFiles,
    text: Vec<TextCondition>,
    around: usize,
    total: usize,
}

impl FilterScanRun {
    /// Read the rows block by block, handing each result to `send`.
    pub fn run(self, send: &dyn Fn(Found)) {
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
        let look = |block: &Range<usize>| passing_in(block, &self.packed, &self.files, &self.text);
        let end = scan_blocks(0..self.total, self.around, workers, &self.cancel, look, |f| send(f));
        if !self.cancel.load(Ordering::Acquire) {
            send(end);
        }
    }
}

/// The rows a Filter's text conditions still have to check.
pub struct TextPlan {
    pub held: Vec<usize>,
    pub on_disk: Vec<usize>,
    pub text: Vec<TextCondition>,
}

/// What `State::filter_scan_found` tells its caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterFound {
    /// A Scan of another generation (or none): nothing changed.
    Stale,
    /// The lines could not be read: the Filter was evaluated here, in full.
    Failed,
    /// Rows joined the pass; more may come.
    Progress,
    /// Rows joined the pass and the Scan is over.
    Done,
}

/// What typing in the Time Range inputs means for the Filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed {
    /// A bound cannot be read yet: wait.
    Unreadable,
    /// The bounds in use, maybe written another way.
    Same,
    /// New bounds: apply them once the typing pauses, if this is still the
    /// newest edit (the number).
    Changed(u64),
}

impl<P> State<P> {
    /// The view's index reads its files' index as it is now: a file read
    /// again into a new Line Index (its Remote Cache rebuilt) is taken in.
    pub fn sync_view_index(
        &mut self,
        view: &ViewData,
        parsed: &HashMap<String, ParsedFile>,
        space: Option<&LogSpace>,
        no_timestamp_files: &HashSet<String>,
    ) {
        let now: Vec<Option<Arc<crate::index::indexing::Indexed>>> = view
            .files
            .iter()
            .map(|f| parsed.get(&*f.file_id).and_then(|p| p.indexed.as_ref()).map(|i| i.indexed.clone()))
            .collect();
        match &self.filter_index {
            ViewIndex::File(indexed) => {
                if let Some(Some(now)) = now.first().filter(|n| n.as_ref().is_some_and(|n| !Arc::ptr_eq(n, indexed))) {
                    self.filter_index = ViewIndex::File(now.clone());
                }
            }
            ViewIndex::Space(index) if !index.reads(&now) => self.rebuild_space_index(view, parsed, space, no_timestamp_files),
            _ => {}
        }
    }

    /// Build the open Log Space's Filter columns again from its files' own,
    /// over the rows it shows now.
    pub fn rebuild_space_index(
        &mut self,
        view: &ViewData,
        parsed: &HashMap<String, ParsedFile>,
        space: Option<&LogSpace>,
        no_timestamp_files: &HashSet<String>,
    ) {
        let Some(space) = space else { return };
        let untimed: Vec<usize> =
            (0..view.files.len()).filter(|&i| no_timestamp_files.contains(&*view.files[i].file_id)).collect();
        self.filter_index = crate::space_view::space_index(space, parsed, &view.rows, &untimed);
    }

    /// Evaluate the Filter on the rows. The conditions read from the value
    /// ids apply at once; one that needs the text of a row's value is
    /// checked here on the rows of files held in memory; the rest is
    /// returned for a Scan (`start_filter_scan`).
    pub fn evaluate_filter_pass(&mut self, view: &ViewData, parsed: &HashMap<String, ParsedFile>) -> Option<TextPlan> {
        // A Scan of the Filter before is stale.
        self.filter_scan = None;
        self.filter_scanning = None;
        let rows = view.bind(parsed);
        if !self.filter_state.is_applied() {
            self.filter_pass = FilterPass::All { rows: rows.len() };
            return None;
        }
        let (pass, text) = self.filter_state.evaluate_split(&self.filter_index.read(&view.rows), rows.len(), 0);
        if text.is_empty() {
            self.filter_pass = FilterPass::Rows(Arc::new(pass));
            return None;
        }
        let mut held = Vec::new();
        let mut on_disk = Vec::new();
        for row in pass {
            let file = view.rows.packed(row).map(|p| unpack(p).0).and_then(|f| rows.file(f));
            if matches!(file, Some(FileEntries::Indexed(_))) {
                on_disk.push(row);
            } else if text.iter().all(|c| c.passes_row(&rows, row)) {
                held.push(row);
            }
        }
        self.filter_pass = FilterPass::Rows(Arc::new(held.clone()));
        if on_disk.is_empty() { None } else { Some(TextPlan { held, on_disk, text }) }
    }

    /// Prepare the Scan checking `plan.text` on `plan.on_disk` (rows of
    /// files read from disk), the rows around the one shown first
    /// (`top`). Run the result on a worker (`spawn_stream`) and feed what it
    /// finds to `filter_scan_found`.
    pub fn start_filter_scan(&mut self, plan: TextPlan, view: &ViewData, parsed: &HashMap<String, ParsedFile>, top: usize) -> FilterScanRun {
        let TextPlan { held, on_disk: rows, text } = plan;
        let packed: Vec<u64> = rows.iter().map(|&r| view.rows.packed(r).unwrap_or(u64::MAX)).collect();
        let files: ScanFiles = view
            .files
            .iter()
            .map(|f| parsed.get(&*f.file_id).and_then(|p| p.indexed.clone()).map(|i| (i, f.source.clone())))
            .collect();
        let around = rows.partition_point(|&r| r < top).min(rows.len().saturating_sub(1));
        let cancel = Arc::new(AtomicBool::new(false));
        let generation = SCANS.fetch_add(1, Ordering::Relaxed);
        let total = rows.len();
        self.filter_scan = Some(FilterScan { generation, cancel: cancel.clone(), held, rows: Arc::new(rows), scanned_rows: view.len() });
        self.filter_scanning = Some((0, total));
        FilterScanRun { generation, cancel, packed, files, text, around, total }
    }

    /// What the Filter's Scan `generation` found so far. The caller
    /// refreshes what reads the pass (Focus Pane, histogram) unless `Stale`.
    pub fn filter_scan_found(&mut self, generation: u64, found: Found, view: &ViewData, parsed: &HashMap<String, ParsedFile>) -> FilterFound {
        let Some(scan) = self.filter_scan.as_ref().filter(|s| s.generation == generation) else {
            return FilterFound::Stale;
        };
        if found.error.is_some() {
            // The lines could not be read: the Filter reads them here.
            self.filter_scan = None;
            self.filter_scanning = None;
            self.filter_pass = FilterPass::Rows(Arc::new(self.filter_state.evaluate(&self.filter_index.read(&view.rows), &view.bind(parsed))));
            return FilterFound::Failed;
        }
        let found_rows: Vec<usize> = found.lines.iter().map(|&i| scan.rows[i as usize]).collect();
        let mut pass = merge_sorted(&scan.held, &found_rows);
        // Rows appended since passed the Filter as they came.
        let after = scan.scanned_rows;
        pass.extend(self.filter_pass.iter().filter(|&r| r >= after));
        self.filter_pass = FilterPass::Rows(Arc::new(pass));
        if found.done {
            self.filter_scan = None;
            self.filter_scanning = None;
            FilterFound::Done
        } else {
            self.filter_scanning = Some((found.scanned, found.total));
            FilterFound::Progress
        }
    }

    /// Whether a Scan is checking the Filter.
    pub fn filter_is_scanning(&self) -> bool {
        self.filter_scan.is_some()
    }

    /// Rows from `from` on were appended and the rows before them did not
    /// change: the Filter pass continues where it stopped. Returns how many
    /// rows passed before.
    pub fn append_filter_pass(&mut self, view: &ViewData, parsed: &HashMap<String, ParsedFile>, from: usize) -> usize {
        let rows = view.len();
        let before = self.filter_pass.len();
        let passing = match self.filter_pass {
            FilterPass::All { .. } => Vec::new(),
            FilterPass::Rows(_) => self.filter_state.evaluate_from(&self.filter_index.read(&view.rows), &view.bind(parsed), from),
        };
        self.filter_pass.append(rows, passing);
        before
    }

    /// Whether a typed time bound can be read; empty text is fine.
    pub fn time_bound_is_valid(&self, text: &str, view: &ViewData) -> bool {
        crate::filter::parse_time_bound(text, self.filter_index.read(&view.rows).anchor_day()).is_ok()
    }

    /// The From/To inputs changed as the user types: what it means for the
    /// Filter. Bounds in use written another way are remembered as typed.
    pub fn typed_time_range(&mut self, from: &str, to: &str, view: &ViewData) -> Typed {
        let anchor = self.filter_index.read(&view.rows).anchor_day();
        let (Ok(new_from), Ok(new_to)) = (crate::filter::parse_time_bound(from, anchor), crate::filter::parse_time_bound(to, anchor)) else {
            return Typed::Unreadable;
        };
        if (new_from, new_to) == self.filter_state.time_range.bounds(anchor) {
            self.filter_state.set_time_range(from, to);
            return Typed::Same;
        }
        self.time_range_generation += 1;
        Typed::Changed(self.time_range_generation)
    }

    /// Apply the typed bounds to the Filter; whether it changed.
    pub fn set_time_inputs(&mut self, from: &str, to: &str) -> bool {
        if from == self.filter_state.time_range.from && to == self.filter_state.time_range.to {
            return false;
        }
        self.filter_state.set_time_range(from, to);
        true
    }
}

/// The row with the longest text, which sets how wide the list is: each
/// file's Line Index gives its longest line.
pub fn find_longest_row(view: &ViewData, parsed: &HashMap<String, ParsedFile>) -> usize {
    let rows = view.bind(parsed);
    let mut best: Option<(usize, usize, usize)> = None; // (length, file, position)
    for file in 0..view.files.len() {
        let found = match rows.file(file) {
            Some(FileEntries::Indexed(indexed)) => indexed.longest_line().map(|(pos, len)| (len as usize, pos)),
            Some(FileEntries::Empty) | None => None,
        };
        if let Some((len, pos)) = found
            && best.is_none_or(|(b, _, _)| len > b)
        {
            best = Some((len, file, pos));
        }
    }
    best.and_then(|(_, file, pos)| view.rows.row_of(file, pos)).unwrap_or(0)
}

/// What `find_longest_row` ranks row `row` by: its line's length in bytes,
/// then the first of equals in file order and line order.
pub fn longest_key(view: &ViewData, parsed: &HashMap<String, ParsedFile>, row: usize) -> Option<(usize, std::cmp::Reverse<(usize, usize)>)> {
    let (file, line) = view.rows.get(row)?;
    let len = match view.bind(parsed).file(file)? {
        FileEntries::Indexed(indexed) => indexed.line_len(line)?,
        FileEntries::Empty => return None,
    };
    Some((len, std::cmp::Reverse((file, line))))
}

/// The longest row after rows `from..` were appended: the row
/// `find_longest_row` picks, from the Line Index, no row read.
pub fn extend_longest_row(view: &ViewData, parsed: &HashMap<String, ParsedFile>, current: usize, from: usize) -> usize {
    let mut best_row = current;
    let mut longest = longest_key(view, parsed, current);
    for row in from..view.len() {
        let key = longest_key(view, parsed, row);
        if key > longest {
            (longest, best_row) = (key, row);
        }
    }
    best_row
}

/// Position of the largest of `lens` (the first one on a tie), 0 when empty.
pub fn longest(lens: impl Iterator<Item = usize>) -> usize {
    let mut best = (0, 0);
    for (pos, len) in lens.enumerate() {
        if len > best.1 {
            best = (pos, len);
        }
    }
    best.0
}

/// Which of the rows `block` (positions in `packed`, the rows checked)
/// pass every condition of `text`, their lines read from their files.
pub fn passing_in(
    block: &Range<usize>,
    packed: &[u64],
    files: &[Option<(Arc<IndexedFile>, Option<Arc<str>>)>],
    text: &[TextCondition],
) -> Result<Vec<u32>, String> {
    let mut by_file: BTreeMap<usize, Vec<(usize, u32)>> = Default::default();
    for i in block.clone() {
        let (file, pos) = unpack(packed[i]);
        by_file.entry(file).or_default().push((pos, i as u32));
    }
    let mut passing = Vec::new();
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
                let passes = text.iter().all(|c| {
                    let value = match c.column.as_str() {
                        "source" => source.as_deref().filter(|s| !s.is_empty()),
                        "stream" => column_value(entry, "stream"),
                        key => column_value(parent, key),
                    };
                    c.passes(value)
                });
                if passes {
                    passing.push(lines[next].1);
                }
            })
            .map_err(|e| e.to_string())?;
    }
    passing.sort_unstable();
    Ok(passing)
}

/// The rows of two ascending lists, ascending.
pub fn merge_sorted(a: &[usize], b: &[usize]) -> Vec<usize> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] <= b[j] {
            out.push(a[i]);
            i += 1;
        } else {
            out.push(b[j]);
            j += 1;
        }
    }
    out.extend_from_slice(&a[i..]);
    out.extend_from_slice(&b[j..]);
    out
}
