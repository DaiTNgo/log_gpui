//! Logic: Filter actions (values, custom values, Hide Mode, Time Range) and the
//! state of the Filter section's inputs.

use super::AppView;
use crate::filter::{FilterPass, TextCondition, parse_time_bound};
use crate::filter_index::ViewIndex;
use crate::filter_index::column_value;
use crate::index::file::IndexedFile;
use crate::index::scan::{Found, scan_blocks};
use crate::index::view_rows::unpack;
use crate::view_data::FileEntries;
use gpui::{AppContext as _, Context, Entity, SharedString, Subscription, Window};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use gpui_component::input::{InputEvent, InputState};

/// UI-only state of the Filter section in the context sidebar.
pub struct FilterUi {
    /// The "Add filter" column list is open.
    pub picker_open: bool,
    /// Column whose values are being edited (at most one at a time).
    pub expanded: Option<String>,
    /// Narrows the value list of the expanded column; Enter adds the text
    /// as a Custom Value.
    pub search_input: Entity<InputState>,
    /// Column `search_input` was last reset for; a different column clears it.
    pub search_scope: Option<String>,
    pub from_input: Entity<InputState>,
    pub to_input: Entity<InputState>,
    /// The Time Range inputs must be rewritten from the Filter (set when the
    /// Filter is replaced, e.g. after switching file); done at render time.
    pub inputs_dirty: bool,
    _subscriptions: Vec<Subscription>,
}

impl FilterUi {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search or add a value…"));
        let from_input = cx.new(|cx| InputState::new(window, cx).placeholder("From"));
        let to_input = cx.new(|cx| InputState::new(window, cx).placeholder("To"));

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &search_input,
            window,
            |this: &mut AppView, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => {
                    let text = input.read(cx).value().to_string();
                    if this.filter_add_expanded_custom(&text, cx) {
                        input.update(cx, |state, cx| state.set_value(SharedString::from(""), window, cx));
                    }
                }
                _ => {}
            },
        ));
        for input in [&from_input, &to_input] {
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                |this: &mut AppView, _, event: &InputEvent, _window, cx| {
                    match event {
                        InputEvent::Change => this.on_time_inputs_typed(cx),
                        InputEvent::PressEnter { .. } => this.on_time_inputs_changed(cx),
                        _ => {}
                    }
                },
            ));
        }

        Self {
            picker_open: false,
            expanded: None,
            search_input,
            search_scope: None,
            from_input,
            to_input,
            inputs_dirty: true,
            _subscriptions: subscriptions,
        }
    }
}

impl AppView {
    /// The rows changed (loaded, appended, rebuilt): evaluate the Filter on
    /// them, then refresh everything that reads the rows: highlights, Search
    /// and the Focus Pane. The view keeps every line: Filter only narrows the
    /// pane.
    pub fn apply_filters_and_refresh(&mut self, cx: &mut Context<Self>) {
        self.model.workspace.refreshes.full += 1;
        self.sync_view_index();
        // The Matches are found again below: a scan under way is stale.
        self.model.workspace.rows_epoch += 1;
        self.supersede_search_scan();
        self.evaluate_filter_pass(cx);
        self.model.workspace.applied_rows = self.model.workspace.view.len();
        self.model.view.longest_row = self.find_longest_row();
        // A Field Column shows once a row has a value in it.
        self.sync_view_columns();
        // Rows may be new: a selection of them no longer means the same.
        self.model.view.text_selection = None;
        self.model.view.selecting = false;
        self.recompute_highlight_paints();
        self.start_paint_scan(cx);
        self.find_matches(false, cx);
        self.refresh_focus();
        self.clamp_selected_row();
        self.refresh_histogram(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// The view's index reads its files' index as it is now: a file read
    /// again into a new Line Index (its Remote Cache rebuilt) is taken in.
    pub(crate) fn sync_view_index(&mut self) {
        let now: Vec<Option<Arc<crate::index::indexing::Indexed>>> = self
            .model.workspace.view
            .files
            .iter()
            .map(|f| self.model.workspace.parsed_files.get(&*f.file_id).and_then(|p| p.indexed.as_ref()).map(|i| i.indexed.clone()))
            .collect();
        match &self.model.query.filter_index {
            ViewIndex::File(indexed) => {
                if let Some(Some(now)) = now.first().filter(|n| n.as_ref().is_some_and(|n| !Arc::ptr_eq(n, indexed))) {
                    self.model.query.filter_index = ViewIndex::File(now.clone());
                }
            }
            ViewIndex::Space(space) if !space.reads(&now) => self.rebuild_space_index(),
            _ => {}
        }
    }

    /// Build the open Log Space's Filter columns again from its files' own,
    /// over the rows it shows now.
    pub(crate) fn rebuild_space_index(&mut self) {
        let Some(log_space) = self.active_space().cloned() else { return };
        let untimed: Vec<usize> = (0..self.model.workspace.view.files.len())
            .filter(|&i| self.model.workspace.no_timestamp_files.contains(&*self.model.workspace.view.files[i].file_id))
            .collect();
        self.model.query.filter_index = crate::space_view::space_index(&log_space, &self.model.workspace.parsed_files, &self.model.workspace.view.rows, &untimed);
    }

    /// Rows from `from` on were appended after the last row, and the rows
    /// before them did not change: the cost is that of the new rows. Filter,
    /// the longest row, highlight paints and counts, Matches and
    /// the Focus Pane all continue where the last pass stopped, and give what
    /// `apply_filters_and_refresh` would. Call it after `filter_index` took
    /// the new rows in.
    pub fn apply_rows_appended(&mut self, from: usize, cx: &mut Context<Self>) {
        let rows = self.model.workspace.view.len();
        if from > rows || self.model.workspace.applied_rows != from || self.model.query.filter_pass.len() > from {
            return self.apply_filters_and_refresh(cx);
        }
        self.model.workspace.refreshes.appended += 1;
        let pass_before = self.model.query.filter_pass.len();
        let passing = match self.model.query.filter_pass {
            FilterPass::All { .. } => Vec::new(),
            FilterPass::Rows(_) => self.model.query.filter_state.evaluate_from(&self.model.query.filter_index.read(&self.model.workspace.view.rows), &self.model.workspace.view.bind(&self.model.workspace.parsed_files), from),
        };
        self.model.query.filter_pass.append(rows, passing);
        self.model.workspace.applied_rows = rows;

        // As `find_longest_row` picks it, from the Line Index: no row is read.
        let mut longest = self.longest_key(self.model.view.longest_row);
        for row in from..rows {
            let key = self.longest_key(row);
            if key > longest {
                (longest, self.model.view.longest_row) = (key, row);
            }
        }
        // A Field Column shows once a row has a value in it.
        self.sync_view_columns();
        self.model.view.text_selection = None;
        self.model.view.selecting = false;
        if !self.extend_highlight_paints(from) {
            self.recompute_highlight_paints();
            self.start_paint_scan(cx);
        }
        // A scan under way takes the new rows in when it is done.
        if !self.model.focus.focus.search().pending {
            let matches_before = self.model.focus.focus.search().total_matches();
            self.model.focus.focus.search_mut().extend_matches(&self.model.workspace.view.bind(&self.model.workspace.parsed_files), from);
            self.extend_focus(matches_before, pass_before);
        }
        self.clamp_selected_row();
        // The histogram adds the new rows to its columns.
        self.refresh_histogram(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// The Filter changed (a Value, Hide Mode, a Custom Value, the Time
    /// Range) and the rows did not: only the Focus Pane follows. Matches,
    /// highlight paints and rule counts read every row of the view (Search
    /// matches the whole view, ADR 0012), so they stay as they are.
    pub fn apply_filter_change(&mut self, cx: &mut Context<Self>) {
        self.model.workspace.refreshes.filter += 1;
        self.evaluate_filter_pass(cx);
        self.model.view.text_selection = None;
        self.model.view.selecting = false;
        self.refresh_focus();
        self.clamp_selected_row();
        self.refresh_histogram(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Evaluate the Filter on the rows. The conditions read from the value
    /// ids apply at once; one that needs the text of a row's value (task
    /// 5.3) is checked here on the rows of files held in memory, and by a
    /// Scan on those of files read from disk: their rows join the Focus
    /// Pane as it finds them.
    fn evaluate_filter_pass(&mut self, cx: &mut Context<Self>) {
        // A Scan of the Filter before is stale.
        self.model.query.filter_scan = None;
        self.model.query.filter_scanning = None;
        let rows = self.model.workspace.view.bind(&self.model.workspace.parsed_files);
        if !self.model.query.filter_state.is_applied() {
            self.model.query.filter_pass = FilterPass::All { rows: rows.len() };
            return;
        }
        let (pass, text) = self.model.query.filter_state.evaluate_split(&self.model.query.filter_index.read(&self.model.workspace.view.rows), rows.len(), 0);
        if text.is_empty() {
            self.model.query.filter_pass = FilterPass::Rows(Arc::new(pass));
            return;
        }
        let mut held = Vec::new();
        let mut on_disk = Vec::new();
        for row in pass {
            let file = self.model.workspace.view.rows.packed(row).map(|p| unpack(p).0).and_then(|f| rows.file(f));
            if matches!(file, Some(FileEntries::Indexed(_))) {
                on_disk.push(row);
            } else if text.iter().all(|c| c.passes_row(&rows, row)) {
                held.push(row);
            }
        }
        self.model.query.filter_pass = FilterPass::Rows(Arc::new(held.clone()));
        if !on_disk.is_empty() {
            self.start_filter_scan(held, on_disk, text, cx);
        }
    }

    /// Check `text` on the rows `rows` (of files read from disk) with a
    /// Scan, the rows around the one shown first. `held` are the rows that
    /// passed already.
    fn start_filter_scan(&mut self, held: Vec<usize>, rows: Vec<usize>, text: Vec<TextCondition>, cx: &mut Context<Self>) {
        let packed: Vec<u64> = rows.iter().map(|&r| self.model.workspace.view.rows.packed(r).unwrap_or(u64::MAX)).collect();
        let files: Vec<Option<(Arc<IndexedFile>, Option<Arc<str>>)>> = self
            .model.workspace.view
            .files
            .iter()
            .map(|f| {
                let indexed = self.model.workspace.parsed_files.get(&*f.file_id).and_then(|p| p.indexed.clone());
                indexed.map(|i| (i, f.source.clone()))
            })
            .collect();
        let top = self.top_row_anchor().map_or(0, |a| a.row);
        let around = rows.partition_point(|&r| r < top).min(rows.len().saturating_sub(1));
        let cancel = Arc::new(AtomicBool::new(false));
        let generation = SCANS.fetch_add(1, Ordering::Relaxed);
        let scan = FilterScan { generation, cancel: cancel.clone(), held, rows: Arc::new(rows), scanned_rows: self.model.workspace.view.len() };
        let total = scan.rows.len();
        self.model.query.filter_scan = Some(scan);
        self.model.query.filter_scanning = Some((0, total));
        let (tx, updates) = async_channel::unbounded::<Found>();
        cx.background_executor()
            .spawn(async move {
                let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
                let look = |block: &std::ops::Range<usize>| passing_in(block, &packed, &files, &text);
                let end = scan_blocks(0..total, around, workers, &cancel, look, |f| {
                    let _ = tx.try_send(f);
                });
                if !cancel.load(Ordering::Acquire) {
                    let _ = tx.try_send(end);
                }
            })
            .detach();
        cx.spawn(async move |this, cx| {
            while let Ok(found) = updates.recv().await {
                let done = found.done || found.error.is_some();
                let go_on = this.update(cx, |this, cx| this.filter_scan_found(generation, found, cx)).unwrap_or(false);
                if done || !go_on {
                    break;
                }
            }
        })
        .detach();
    }

    /// What the Filter's Scan `generation` found so far; whether to go on
    /// listening.
    fn filter_scan_found(&mut self, generation: u64, found: Found, cx: &mut Context<Self>) -> bool {
        let Some(scan) = self.model.query.filter_scan.as_ref().filter(|s| s.generation == generation) else {
            return false;
        };
        if let Some(_error) = &found.error {
            // The lines could not be read: the Filter reads them here.
            self.model.query.filter_scan = None;
            self.model.query.filter_scanning = None;
            self.model.query.filter_pass = FilterPass::Rows(Arc::new(self.model.query.filter_state.evaluate(&self.model.query.filter_index.read(&self.model.workspace.view.rows), &self.model.workspace.view.bind(&self.model.workspace.parsed_files))));
            self.refresh_focus();
            self.clamp_selected_row();
            cx.notify();
            return false;
        }
        let found_rows: Vec<usize> = found.lines.iter().map(|&i| scan.rows[i as usize]).collect();
        let mut pass = merge_sorted(&scan.held, &found_rows);
        // Rows appended since passed the Filter as they came.
        let after = scan.scanned_rows;
        pass.extend(self.model.query.filter_pass.iter().filter(|&r| r >= after));
        self.model.query.filter_pass = FilterPass::Rows(Arc::new(pass));
        if found.done {
            self.model.query.filter_scan = None;
            self.model.query.filter_scanning = None;
        } else {
            self.model.query.filter_scanning = Some((found.scanned, found.total));
        }
        self.refresh_focus();
        self.clamp_selected_row();
        self.refresh_histogram(cx);
        cx.notify();
        !found.done
    }

    /// Whether a Scan is checking the Filter.
    pub fn filter_is_scanning(&self) -> bool {
        self.model.query.filter_scan.is_some()
    }

    fn clamp_selected_row(&mut self) {
        if let Some(pos) = self.model.view.selected_row_pos {
            if pos >= self.model.workspace.view.len() {
                self.model.view.selected_row_pos = if self.model.workspace.view.is_empty() { None } else { Some(0) };
            }
        }
    }

    pub fn toggle_filter_picker(&mut self, cx: &mut Context<Self>) {
        self.filter_ui.picker_open = !self.filter_ui.picker_open;
        cx.notify();
    }

    /// Open a column for editing (or close it when it is already open).
    pub fn toggle_filter_column(&mut self, key: &str, cx: &mut Context<Self>) {
        let open = self.filter_ui.expanded.as_deref() == Some(key);
        self.filter_ui.expanded = if open { None } else { Some(key.to_string()) };
        self.filter_ui.picker_open = false;
        cx.notify();
    }

    /// Choose a column from the "Add filter" list. Columns above the distinct
    /// value limit are not available. Message takes only Custom Values.
    pub fn pick_filter_column(&mut self, key: &str, cx: &mut Context<Self>) {
        let available = key == crate::columns::MESSAGE_KEY
            || self.model.query.filter_index.read(&self.model.workspace.view.rows).column(key).is_some_and(|c| c.is_filterable());
        if available {
            self.filter_ui.expanded = Some(key.to_string());
            self.filter_ui.picker_open = false;
            cx.notify();
        }
    }

    pub fn filter_toggle_value(&mut self, key: &str, value: &str, cx: &mut Context<Self>) {
        self.model.query.filter_state.toggle_value(key, value);
        self.apply_filter_change(cx);
    }

    /// Add the typed text as a Custom Value of the expanded column.
    pub fn filter_add_expanded_custom(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let Some(key) = self.filter_ui.expanded.clone() else {
            return false;
        };
        let added = self.model.query.filter_state.add_custom(&key, text);
        if added {
            self.apply_filter_change(cx);
        }
        added
    }

    pub fn filter_remove_custom(&mut self, key: &str, text: &str, cx: &mut Context<Self>) {
        self.model.query.filter_state.remove_custom(key, text);
        self.apply_filter_change(cx);
    }

    pub fn filter_set_hide(&mut self, key: &str, hide: bool, cx: &mut Context<Self>) {
        self.model.query.filter_state.set_hide(key, hide);
        self.apply_filter_change(cx);
    }

    pub fn filter_clear_column(&mut self, key: &str, cx: &mut Context<Self>) {
        self.model.query.filter_state.clear_column(key);
        if self.filter_ui.expanded.as_deref() == Some(key) {
            self.filter_ui.expanded = None;
        }
        self.apply_filter_change(cx);
    }

    /// Pause the Filter (the Focus Pane lists every line, the conditions
    /// stay) or apply it again.
    pub fn toggle_filter_paused(&mut self, cx: &mut Context<Self>) {
        self.model.query.filter_state.paused = !self.model.query.filter_state.paused;
        self.apply_filter_change(cx);
    }

    pub fn filter_clear_all(&mut self, cx: &mut Context<Self>) {
        self.model.query.filter_state.clear();
        self.filter_ui.expanded = None;
        self.filter_ui.inputs_dirty = true;
        self.apply_filter_change(cx);
    }

    /// The From/To inputs changed: store the typed bounds and re-filter.
    pub fn on_time_inputs_changed(&mut self, cx: &mut Context<Self>) {
        self.model.query.time_range_generation += 1;
        self.apply_time_inputs(cx);
    }

    /// The From/To inputs changed as the user types: the Filter follows once
    /// the typing pauses, and only when the bounds typed can be read and are
    /// not the bounds already in use. Half-typed text waits.
    pub fn on_time_inputs_typed(&mut self, cx: &mut Context<Self>) {
        let (from, to) = self.typed_time_range(cx);
        let anchor = self.model.query.filter_index.read(&self.model.workspace.view.rows).anchor_day();
        let (Ok(new_from), Ok(new_to)) = (parse_time_bound(&from, anchor), parse_time_bound(&to, anchor)) else {
            return;
        };
        if (new_from, new_to) == self.model.query.filter_state.time_range.bounds(anchor) {
            // The same bounds, maybe written another way: remember the text.
            self.model.query.filter_state.set_time_range(&from, &to);
            return;
        }
        self.model.query.time_range_generation += 1;
        let generation = self.model.query.time_range_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(super::search::SEARCH_DEBOUNCE).await;
            this.update(cx, |this, cx| {
                if this.model.query.time_range_generation == generation {
                    this.apply_time_inputs(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn typed_time_range(&self, cx: &Context<Self>) -> (String, String) {
        let from = self.filter_ui.from_input.read(cx).value().to_string();
        let to = self.filter_ui.to_input.read(cx).value().to_string();
        (from.trim().to_string(), to.trim().to_string())
    }

    fn apply_time_inputs(&mut self, cx: &mut Context<Self>) {
        let (from, to) = self.typed_time_range(cx);
        if from == self.model.query.filter_state.time_range.from && to == self.model.query.filter_state.time_range.to {
            return;
        }
        self.model.query.filter_state.set_time_range(&from, &to);
        self.apply_filter_change(cx);
    }

    /// Whether a typed time bound can be read; empty text is fine.
    pub fn time_bound_is_valid(&self, text: &str) -> bool {
        parse_time_bound(text, self.model.query.filter_index.read(&self.model.workspace.view.rows).anchor_day()).is_ok()
    }

    /// Rewrite the Time Range inputs from the Filter and refresh their hints.
    /// Called from `render`, where a window is available.
    /// A value-search box starts empty for each column it is shown for.
    pub fn sync_value_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scope = self.filter_ui.expanded.clone();
        if scope != self.filter_ui.search_scope {
            self.filter_ui.search_scope = scope;
            self.filter_ui
                .search_input
                .update(cx, |state, cx| state.set_value(SharedString::from(""), window, cx));
        }
        let scope = self.model.query.rule_form.as_ref().and_then(|f| f.column.clone());
        if scope != self.model.query.rule_search_scope {
            self.model.query.rule_search_scope = scope;
            self.rule_search
                .update(cx, |state, cx| state.set_value(SharedString::from(""), window, cx));
        }
    }

    pub fn sync_filter_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.filter_ui.inputs_dirty {
            return;
        }
        self.filter_ui.inputs_dirty = false;
        let (from, to) = (
            self.model.query.filter_state.time_range.from.clone(),
            self.model.query.filter_state.time_range.to.clone(),
        );
        let (from_hint, to_hint) = match self.model.query.filter_index.read(&self.model.workspace.view.rows).time_hint() {
            Some((a, b)) => (a, b),
            None => ("From".to_string(), "To".to_string()),
        };
        self.filter_ui.from_input.update(cx, |state, cx| {
            state.set_placeholder(from_hint, window, cx);
            state.set_value(SharedString::from(from), window, cx);
        });
        self.filter_ui.to_input.update(cx, |state, cx| {
            state.set_placeholder(to_hint, window, cx);
            state.set_value(SharedString::from(to), window, cx);
        });
    }
}

/// Position of the largest of `lens` (the first one on a tie), 0 when empty.
impl AppView {
    /// The row with the longest text, which sets how wide the list is: each
    /// file's Line Index gives its longest line.
    /// What `find_longest_row` ranks row `row` by: its line's length in
    /// bytes, then the first of equals in file order and line order.
    fn longest_key(&self, row: usize) -> Option<(usize, std::cmp::Reverse<(usize, usize)>)> {
        let (file, line) = self.model.workspace.view.rows.get(row)?;
        let len = match self.rows().file(file)? {
            crate::view_data::FileEntries::Indexed(indexed) => indexed.line_len(line)?,
            crate::view_data::FileEntries::Empty => return None,
        };
        Some((len, std::cmp::Reverse((file, line))))
    }

    pub(crate) fn find_longest_row(&self) -> usize {
        let rows = self.rows();
        let mut best: Option<(usize, usize, usize)> = None; // (length, file, position)
        for file in 0..self.model.workspace.view.files.len() {
            let found = match rows.file(file) {
                Some(crate::view_data::FileEntries::Indexed(indexed)) => {
                    indexed.longest_line().map(|(pos, len)| (len as usize, pos))
                }
                Some(crate::view_data::FileEntries::Empty) | None => None,
            };
            if let Some((len, pos)) = found {
                if best.is_none_or(|(b, _, _)| len > b) {
                    best = Some((len, file, pos));
                }
            }
        }
        best.and_then(|(_, file, pos)| self.model.workspace.view.rows.row_of(file, pos)).unwrap_or(0)
    }
}

pub(crate) fn longest(lens: impl Iterator<Item = usize>) -> usize {
    let mut best = (0, 0);
    for (pos, len) in lens.enumerate() {
        if len > best.1 {
            best = (pos, len);
        }
    }
    best.0
}

/// Filter Scans started: each one's number.
static SCANS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A Scan checking the Filter conditions that need the rows' text; dropping
/// it stops the Scan.
pub(crate) struct FilterScan {
    generation: u64,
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

/// Which of the rows `block` (positions in `packed`, the rows checked)
/// pass every condition of `text`, their lines read from their files.
fn passing_in(
    block: &std::ops::Range<usize>,
    packed: &[u64],
    files: &[Option<(Arc<IndexedFile>, Option<Arc<str>>)>],
    text: &[TextCondition],
) -> Result<Vec<u32>, String> {
    let mut by_file: std::collections::BTreeMap<usize, Vec<(usize, u32)>> = Default::default();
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
fn merge_sorted(a: &[usize], b: &[usize]) -> Vec<usize> {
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
