//! Logic: Filter actions (values, custom values, Hide Mode, Time Range) and the
//! state of the Filter section's inputs. The Filter's evaluation, its Scan and
//! the panel state are `log_core::ui_model::query::filter`; the commands that
//! also refresh other groups' state are here (the same sequence is
//! `AppModel`'s `QueryPort`, `app/model/query.rs`).

use super::AppView;
use gpui::{AppContext as _, Context, Entity, SharedString, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use log_core::ui_model::query::filter::{self as core_filter, FilterFound, Typed};

pub use core_filter::{FilterPanel, longest};

/// UI-only state of the Filter section in the context sidebar: the panel's
/// plain state (`FilterPanel`, reached through `Deref`) and the GPUI inputs
/// that show it.
pub struct FilterUi {
    pub panel: FilterPanel,
    /// Narrows the value list of the expanded column; Enter adds the text
    /// as a Custom Value.
    pub search_input: Entity<InputState>,
    pub from_input: Entity<InputState>,
    pub to_input: Entity<InputState>,
    /// The input of the Go to bar while it is open (see `go_to.rs`).
    pub go_to_input: Option<(Entity<InputState>, Subscription)>,
    _subscriptions: Vec<Subscription>,
}

impl std::ops::Deref for FilterUi {
    type Target = FilterPanel;
    fn deref(&self) -> &FilterPanel {
        &self.panel
    }
}

impl std::ops::DerefMut for FilterUi {
    fn deref_mut(&mut self) -> &mut FilterPanel {
        &mut self.panel
    }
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

        Self { panel: FilterPanel::default(), search_input, from_input, to_input, go_to_input: None, _subscriptions: subscriptions }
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
        let space = self.active_space().cloned();
        let m = &mut self.model;
        m.query.sync_view_index(&m.workspace.view, &m.workspace.parsed_files, space.as_ref(), &m.workspace.no_timestamp_files);
    }

    /// Build the open Log Space's Filter columns again from its files' own,
    /// over the rows it shows now.
    pub(crate) fn rebuild_space_index(&mut self) {
        let space = self.active_space().cloned();
        let m = &mut self.model;
        m.query.rebuild_space_index(&m.workspace.view, &m.workspace.parsed_files, space.as_ref(), &m.workspace.no_timestamp_files);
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
        let m = &mut self.model;
        let pass_before = m.query.append_filter_pass(&m.workspace.view, &m.workspace.parsed_files, from);
        m.workspace.applied_rows = rows;
        // As `find_longest_row` picks it, from the Line Index: no row is read.
        m.view.longest_row = core_filter::extend_longest_row(&m.workspace.view, &m.workspace.parsed_files, m.view.longest_row, from);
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
        let m = &mut self.model;
        let Some(plan) = m.query.evaluate_filter_pass(&m.workspace.view, &m.workspace.parsed_files) else { return };
        let top = self.top_row_anchor().map_or(0, |a| a.row);
        let m = &mut self.model;
        let run = m.query.start_filter_scan(plan, &m.workspace.view, &m.workspace.parsed_files, top);
        let generation = run.generation;
        let (tx, updates) = async_channel::unbounded();
        cx.background_executor()
            .spawn(async move {
                run.run(&|found| {
                    let _ = tx.try_send(found);
                });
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
    fn filter_scan_found(&mut self, generation: u64, found: crate::index::scan::Found, cx: &mut Context<Self>) -> bool {
        let m = &mut self.model;
        let outcome = m.query.filter_scan_found(generation, found, &m.workspace.view, &m.workspace.parsed_files);
        match outcome {
            FilterFound::Stale => return false,
            FilterFound::Failed => {
                self.refresh_focus();
                self.clamp_selected_row();
                cx.notify();
                return false;
            }
            FilterFound::Progress | FilterFound::Done => {}
        }
        self.refresh_focus();
        self.clamp_selected_row();
        self.refresh_histogram(cx);
        cx.notify();
        outcome == FilterFound::Progress
    }

    /// Whether a Scan is checking the Filter.
    pub fn filter_is_scanning(&self) -> bool {
        self.model.query.filter_is_scanning()
    }

    pub(crate) fn clamp_selected_row(&mut self) {
        if let Some(pos) = self.model.view.selected_row_pos {
            if pos >= self.model.workspace.view.len() {
                self.model.view.selected_row_pos = if self.model.workspace.view.is_empty() { None } else { Some(0) };
            }
        }
    }

    pub fn toggle_filter_picker(&mut self, cx: &mut Context<Self>) {
        self.filter_ui.toggle_picker();
        cx.notify();
    }

    /// Open a column for editing (or close it when it is already open).
    pub fn toggle_filter_column(&mut self, key: &str, cx: &mut Context<Self>) {
        self.filter_ui.toggle_column(key);
        cx.notify();
    }

    /// Choose a column from the "Add filter" list. Columns above the distinct
    /// value limit are not available. Message takes only Custom Values.
    pub fn pick_filter_column(&mut self, key: &str, cx: &mut Context<Self>) {
        let available = key == crate::columns::MESSAGE_KEY
            || self.model.query.filter_index.read(&self.model.workspace.view.rows).column(key).is_some_and(|c| c.is_filterable());
        if self.filter_ui.pick_column(key, available) {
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
        self.filter_ui.column_cleared(key);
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
        self.filter_ui.cleared();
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
        let m = &mut self.model;
        let Typed::Changed(generation) = m.query.typed_time_range(&from, &to, &m.workspace.view) else {
            return;
        };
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
        if self.model.query.set_time_inputs(&from, &to) {
            self.apply_filter_change(cx);
        }
    }

    /// Whether a typed time bound can be read; empty text is fine.
    pub fn time_bound_is_valid(&self, text: &str) -> bool {
        self.model.query.time_bound_is_valid(text, &self.model.workspace.view)
    }

    /// A value-search box starts empty for each column it is shown for.
    /// Called from `render`, where a window is available.
    pub fn sync_value_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.filter_ui.value_search_scope_changed() {
            self.filter_ui
                .search_input
                .update(cx, |state, cx| state.set_value(SharedString::from(""), window, cx));
        }
        if self.model.query.rule_search_scope_changed() {
            self.rule_search
                .update(cx, |state, cx| state.set_value(SharedString::from(""), window, cx));
        }
    }

    /// Rewrite the Time Range inputs from the Filter and refresh their hints.
    /// Called from `render`, where a window is available.
    pub fn sync_filter_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.filter_ui.take_inputs_dirty() {
            return;
        }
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

    /// The row with the longest text, which sets how wide the list is: each
    /// file's Line Index gives its longest line.
    pub(crate) fn find_longest_row(&self) -> usize {
        core_filter::find_longest_row(&self.model.workspace.view, &self.model.workspace.parsed_files)
    }
}
