//! Logic: the Focus Pane. Focus Tabs, the lines the open tab lists, Focus
//! Find, the line the view and the pane agree on, and the pane's height.

use super::AppView;
use crate::app::raw::RawSection;
use crate::focus::{FocusPaneNotice, FocusRow, LineRef, compute_focus_rows, nearest_row_before};
use crate::search::SearchState;
use crate::workspace::state::FocusPaneState;
use crate::workspace::working_set::ViewMode;
use crate::text_selection::{TextPos, TextSelection};
use gpui::{Context, Pixels, Point, ScrollStrategy, Window};
use std::sync::Arc;

/// Window height taken by everything outside the view and the Focus Pane
/// (title bar, tabs, toolbar, status bar).
pub const WINDOW_CHROME_HEIGHT: f32 = 170.0;

/// Where a change of the current line came from, which decides what scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// A click in the view: the view already shows the line, the pane follows.
    View,
    /// A click in the pane: the pane already shows the line, the view follows.
    Pane,
    /// Next/previous Match or Find result: both scroll to the line.
    Jump,
}

impl AppView {
    // ── The open tab ────────────────────────────────────────────────────────

    pub fn active_search(&self) -> &SearchState {
        self.model.focus.focus.search()
    }

    pub fn active_search_mut(&mut self) -> &mut SearchState {
        self.model.focus.focus.search_mut()
    }

    /// Whether Filter limits the Focus Tab (only the Parsed View has Filter).
    fn filter_limits_focus(&self) -> bool {
        self.model.view.view_mode == ViewMode::Parsed && self.model.query.filter_state.is_applied()
    }

    // ── Lines ───────────────────────────────────────────────────────────────

    /// The line an entry of the Parsed View is.
    pub fn line_ref_of_entry(&self, entry_ix: usize) -> Option<LineRef> {
        let rows = self.rows();
        let (line, generation) = rows.line_number(entry_ix)?;
        Some(LineRef { file_id: Arc::from(rows.file_id(entry_ix).unwrap_or("")), line, generation })
    }

    /// The entry of the Parsed View a line is, if the view has it.
    pub fn entry_of_line_ref(&self, line: &LineRef) -> Option<usize> {
        let rows = self.rows();
        let is_line = |ix: usize| {
            rows.line_number(ix) == Some((line.line, line.generation)) && rows.file_id(ix).unwrap_or("") == &*line.file_id
        };
        // Called on every render (Inspector) and click: the selected row, or
        // the row a single file puts the line at, is almost always it.
        // The row the last scan found is checked too: when rows moved under
        // a stale position, only the first call walks them.
        let likely = [self.model.view.selected_row_pos, line.line.checked_sub(1), self.model.workspace.entry_found.get()];
        if let Some(ix) = likely.into_iter().flatten().find(|&ix| is_line(ix)) {
            return Some(ix);
        }
        self.model.workspace.entry_scans.set(self.model.workspace.entry_scans.get() + 1);
        let found = (0..rows.len()).find(|&ix| is_line(ix));
        self.model.workspace.entry_found.set(found);
        found
    }

    /// The row of the open view a line is: an entry of the Parsed View or a
    /// line of a File Section of the Raw View.
    pub fn focus_row_of_line(&self, line: &LineRef, sections: &[RawSection]) -> Option<FocusRow> {
        match self.model.view.view_mode {
            ViewMode::Parsed => self.entry_of_line_ref(line).map(FocusRow::Entry),
            ViewMode::Raw => {
                let section = sections.iter().position(|s| *s.file_id == *line.file_id)?;
                let raw_line = line.line.checked_sub(1)?;
                (raw_line < sections[section].lines.len())
                    .then_some(FocusRow::Raw { section, line: raw_line })
            }
        }
    }

    /// The line a row of the pane is.
    pub fn line_of_focus_row(&self, row: FocusRow, sections: &[RawSection]) -> Option<LineRef> {
        match row {
            FocusRow::Entry(ix) => self.line_ref_of_entry(ix),
            FocusRow::Raw { section, line } => {
                sections.get(section).map(|s| LineRef::new(s.file_id.as_str(), line + 1))
            }
        }
    }

    /// The sections of the Raw View, empty in the Parsed View.
    fn sections_if_raw(&self) -> Vec<RawSection> {
        if self.model.view.view_mode == ViewMode::Raw { self.raw_sections() } else { Vec::new() }
    }

    /// The stored text of one row of the open tab.
    fn focus_row_text(
        entries: &crate::view_data::BoundRows<'_>,
        sections: &[RawSection],
        row: FocusRow,
    ) -> crate::Text {
        match row {
            FocusRow::Entry(ix) => entries.get(ix).map(|e| e.raw_line.clone()).unwrap_or_default(),
            FocusRow::Raw { section, line } => {
                sections.get(section).and_then(|s| s.lines.get(line)).unwrap_or_default()
            }
        }
    }

    /// The stored text of every row of the open tab, in order.
    fn focus_row_texts<'a>(
        entries: crate::view_data::BoundRows<'a>,
        sections: &'a [RawSection],
        rows: &'a [FocusRow],
    ) -> impl Iterator<Item = crate::Text> + 'a {
        rows.iter().map(move |row| match *row {
            FocusRow::Entry(ix) => entries.get(ix).map(|e| e.raw_line.clone()).unwrap_or_default(),
            FocusRow::Raw { section, line } => {
                sections.get(section).and_then(|s| s.lines.get(line)).unwrap_or_default()
            }
        })
    }

    // ── Rows of the open tab ────────────────────────────────────────────────

    /// Work out the lines the open tab lists and the Focus Find hits among
    /// them. The tab's current line stays whatever it was.
    pub fn refresh_focus(&mut self) {
        let rows: Vec<FocusRow> = match self.model.view.view_mode {
            ViewMode::Parsed => {
                let search = self.model.focus.focus.search();
                if search.matcher.is_some() {
                    // The Matches are every line of the view; the pane lists
                    // those that also pass Filter.
                    let limited = self.filter_limits_focus();
                    search
                        .matched_rows
                        .iter()
                        .filter(|&&ix| !limited || self.model.query.filter_pass.contains(ix))
                        .map(|&ix| FocusRow::Entry(ix))
                        .collect()
                } else {
                    compute_focus_rows(&self.rows(), &self.model.query.filter_pass, self.filter_limits_focus(), None)
                }
            }
            ViewMode::Raw => self
                .model.view.raw
                .matches
                .iter()
                .map(|m| FocusRow::Raw { section: m.section, line: m.line })
                .collect(),
        };
        let sections = self.sections_if_raw();
        let rows = self.apply_find_filter(rows, &sections);
        self.model.focus.focus_rows = Arc::new(rows);
        if self.model.focus.focus.find().is_active() {
            let rows = self.model.focus.focus_rows.clone();
            let entries = self.model.workspace.view.bind(&self.model.workspace.parsed_files);
            let text = |i: usize| Self::focus_row_text(&entries, &sections, rows[i]);
            self.model.focus.focus_longest = super::filter::longest((0..rows.len()).map(|i| text(i).len()));
            self.model.focus.focus.find_mut().compute_hits_with(rows.len(), text, false);
        } else {
            // Nothing to find: the longest row from the Line Index, no line
            // read.
            let entries = self.model.workspace.view.bind(&self.model.workspace.parsed_files);
            self.model.focus.focus_longest = super::filter::longest(self.model.focus.focus_rows.iter().map(|row| match *row {
                FocusRow::Entry(ix) => entries.line_len(ix).unwrap_or(0),
                FocusRow::Raw { section, line } => sections.get(section).and_then(|s| s.lines.line_len(line)).unwrap_or(0),
            }));
            self.model.focus.focus.find_mut().compute_hits(std::iter::empty(), false);
        }
        self.model.focus.pane_selection = None;
    }

    /// Keep the rows Focus Find finds when the Find Filter narrows the open
    /// tab, and remember how many there were before.
    fn apply_find_filter(&mut self, rows: Vec<FocusRow>, sections: &[RawSection]) -> Vec<FocusRow> {
        self.model.focus.focus.find_mut().rows_before_find_filter = rows.len();
        self.keep_found_rows(rows, sections)
    }

    /// `apply_find_filter` for rows appended after the tab's rows (Parsed View).
    fn apply_find_filter_appended(&mut self, new_rows: Vec<FocusRow>) -> Vec<FocusRow> {
        self.model.focus.focus.find_mut().rows_before_find_filter += new_rows.len();
        self.keep_found_rows(new_rows, &[])
    }

    /// The `rows` Focus Find finds while the Find Filter narrows the open
    /// tab; all of them otherwise.
    fn keep_found_rows(&self, rows: Vec<FocusRow>, sections: &[RawSection]) -> Vec<FocusRow> {
        let find = self.model.focus.focus.find();
        if !find.find_filter_narrows() {
            return rows;
        }
        let texts = Self::focus_row_texts(self.model.workspace.view.bind(&self.model.workspace.parsed_files), sections, &rows);
        rows.iter().zip(texts).filter(|(_, text)| find.matches(text)).map(|(row, _)| *row).collect()
    }

    /// Switch the open tab's Find Filter on or off, keeping the user's place:
    /// switched on, a current line it drops moves to the nearest kept row
    /// (above, else below); switched off, the current line stays and the pane
    /// centers it among the restored rows.
    pub fn toggle_find_filter(&mut self, cx: &mut Context<Self>) {
        let find = self.model.focus.focus.find_mut();
        find.find_filter = !find.find_filter;
        self.refresh_focus();
        let narrowing = self.model.focus.focus.find().find_filter_narrows();
        if narrowing && self.pane_selected_index().is_none() {
            if let Some(index) = self.nearest_kept_row() {
                self.goto_pane_row(index, Origin::Jump, cx);
                return;
            }
        }
        match self.pane_selected_index() {
            // Switched off: centered even when already in sight, as the rows
            // around it changed. Switched on, the selection stays.
            Some(index) if !self.model.focus.focus.find().find_filter => {
                self.focus_scroll.scroll_to_item_strict(index, ScrollStrategy::Center)
            }
            _ => self.scroll_pane_to_current(),
        }
        cx.notify();
    }

    /// The pane row closest to the current line: the nearest one above it,
    /// else the nearest one below.
    fn nearest_kept_row(&self) -> Option<usize> {
        let current = self.current_line()?;
        let sections = self.sections_if_raw();
        let row = self.focus_row_of_line(&current, &sections)?;
        nearest_row_before(&self.model.focus.focus_rows, row).or((!self.model.focus.focus_rows.is_empty()).then_some(0))
    }

    /// `refresh_focus` after rows were appended to the view: the pane lists
    /// the new Matches (or, with no Search Expression, the new rows that pass
    /// Filter), after the rows it had. `matches_before` and `pass_before`
    /// are how many Matches and rows passing Filter there were before.
    pub(crate) fn extend_focus(&mut self, matches_before: usize, pass_before: usize) {
        if self.model.view.view_mode != ViewMode::Parsed {
            return self.refresh_focus();
        }
        let limited = self.filter_limits_focus();
        let first_new = self.model.focus.focus_rows.len();
        let search = self.model.focus.focus.search();
        let new_rows: Vec<FocusRow> = if search.matcher.is_some() {
            search.matched_rows[matches_before.min(search.matched_rows.len())..]
                .iter()
                .filter(|&&ix| !limited || self.model.query.filter_pass.contains(ix))
                .map(|&ix| FocusRow::Entry(ix))
                .collect()
        } else if limited {
            self.model.query.filter_pass.iter_from_pos(pass_before).map(FocusRow::Entry).collect()
        } else {
            Vec::new()
        };
        let new_rows = self.apply_find_filter_appended(new_rows);
        let rows = self.model.workspace.view.bind(&self.model.workspace.parsed_files);
        let text = |row: &FocusRow| match *row {
            FocusRow::Entry(ix) => rows.get(ix).map(|e| e.raw_line.clone()).unwrap_or_default(),
            FocusRow::Raw { .. } => crate::Text::default(),
        };
        let mut longest_len = match self.model.focus.focus_rows.get(self.model.focus.focus_longest) {
            Some(row) if first_new > 0 => text(row).len(),
            _ => 0,
        };
        let mut longest_pos = if first_new > 0 { self.model.focus.focus_longest } else { 0 };
        for (i, row) in new_rows.iter().enumerate() {
            if text(row).len() > longest_len {
                longest_len = text(row).len();
                longest_pos = first_new + i;
            }
        }
        let texts: Vec<crate::Text> = new_rows.iter().map(text).collect();
        drop(rows);
        self.model.focus.focus.find_mut().extend_hits(texts.iter().map(|t| t.as_str()), first_new);
        self.model.focus.focus_longest = longest_pos;
        Arc::make_mut(&mut self.model.focus.focus_rows).extend(new_rows);
        self.model.focus.pane_selection = None;
    }

    /// Called when lines are appended to the open view (tail). Filter and
    /// Search are evaluated again over the whole view, and the tab's current
    /// line stays when it is still listed.
    pub fn on_entries_appended(&mut self, cx: &mut Context<Self>) {
        self.apply_filters_and_refresh(cx);
    }

    // ── Current line ────────────────────────────────────────────────────────

    /// The line the open tab considers current.
    pub fn current_line(&self) -> Option<LineRef> {
        self.model.focus.focus.active_tab().current.clone()
    }

    /// Make `line` the current line of the open tab: the view selects it, the
    /// pane selects it when it lists it, and whichever side did not originate
    /// the change scrolls to it.
    pub fn set_current_line(&mut self, line: LineRef, origin: Origin, cx: &mut Context<Self>) {
        self.drop_go_to_notice();
        self.model.focus.focus.active_tab_mut().current = Some(line.clone());
        match self.model.view.view_mode {
            ViewMode::Parsed => {
                if let Some(ix) = self.entry_of_line_ref(&line) {
                    self.model.view.selected_row_pos = Some(ix);
                    if origin != Origin::View {
                        self.scroll_handle.scroll_to_item(ix, ScrollStrategy::Center);
                        self.flash_row(ix);
                    }
                }
            }
            ViewMode::Raw => {
                if let Some(raw_line) = line.line.checked_sub(1) {
                    self.model.view.raw.selected = Some((line.file_id.to_string(), raw_line));
                    if origin != Origin::View {
                        let sections = self.raw_sections();
                        if let Some(section) = sections.iter().position(|s| *s.file_id == *line.file_id) {
                            self.reveal_raw_line(section, raw_line, cx);
                            self.flash_raw_line(&line.file_id, raw_line, cx);
                        }
                    }
                }
            }
        }
        if origin != Origin::Pane {
            self.scroll_pane_to_current();
        }
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Select an entry of the Parsed View as the current line.
    pub fn goto_entry(&mut self, entry_ix: usize, origin: Origin, cx: &mut Context<Self>) {
        match self.line_ref_of_entry(entry_ix) {
            Some(line) => self.set_current_line(line, origin, cx),
            None => {
                self.model.view.selected_row_pos = Some(entry_ix);
                if origin != Origin::View {
                    self.scroll_handle.scroll_to_item(entry_ix, ScrollStrategy::Center);
                    self.flash_row(entry_ix);
                }
                cx.notify();
            }
        }
    }

    /// Flash the view row at `pos` so the eye finds the line a jump landed on.
    fn flash_row(&mut self, pos: usize) {
        let count = self.model.view.row_flash.map_or(0, |(_, n, _)| n + 1);
        self.model.view.row_flash = Some((pos, count, std::time::Instant::now()));
    }

    /// Select a row of the pane as the current line.
    pub fn goto_pane_row(&mut self, index: usize, origin: Origin, cx: &mut Context<Self>) {
        let Some(row) = self.model.focus.focus_rows.get(index).copied() else { return };
        self.model.focus.focus.find_mut().select_row(index);
        let sections = self.sections_if_raw();
        if let Some(line) = self.line_of_focus_row(row, &sections) {
            self.set_current_line(line, origin, cx);
        }
    }

    /// Index in the pane of the row the current line is, when the pane lists it.
    pub fn pane_selected_index(&self) -> Option<usize> {
        let current = self.current_line()?;
        let sections = self.sections_if_raw();
        let row = self.focus_row_of_line(&current, &sections)?;
        self.model.focus.focus_rows.binary_search(&row).ok()
    }

    /// Scroll the pane to the current line, or to the nearest listed line
    /// before it when the tab does not list it.
    pub fn scroll_pane_to_current(&mut self) {
        let Some(current) = self.current_line() else { return };
        let sections = self.sections_if_raw();
        let Some(row) = self.focus_row_of_line(&current, &sections) else { return };
        let index = match self.model.focus.focus_rows.binary_search(&row) {
            Ok(i) => Some(i),
            Err(_) => nearest_row_before(&self.model.focus.focus_rows, row),
        };
        if let Some(i) = index {
            self.focus_scroll.scroll_to_item(i, ScrollStrategy::Center);
        }
    }

    /// Select the current line in the view (after a view or tab change) and
    /// bring it into sight, when the open tab lists it. Otherwise the view
    /// keeps its own selection and the tab follows it.
    pub fn apply_current_line(&mut self, cx: &mut Context<Self>) {
        let sections = self.sections_if_raw();
        let listed = self.current_line().and_then(|line| {
            let row = self.focus_row_of_line(&line, &sections)?;
            self.model.focus.focus_rows.binary_search(&row).ok().map(|_| line)
        });
        match listed {
            Some(line) => self.set_current_line(line, Origin::Jump, cx),
            None => self.adopt_view_selection(),
        }
    }

    /// Make the open tab's current line the one the view has selected.
    pub fn adopt_view_selection(&mut self) {
        let line = match self.model.view.view_mode {
            ViewMode::Parsed => self.model.view.selected_row_pos.and_then(|p| self.line_ref_of_entry(p)),
            ViewMode::Raw => self.model.view.raw.selected.as_ref().map(|(f, l)| LineRef::new(f.as_str(), l + 1)),
        };
        if line.is_some() {
            self.model.focus.focus.active_tab_mut().current = line;
        }
    }

    // ── Focus Tabs ──────────────────────────────────────────────────────────

    /// Work out again what the open tab shows after another tab opened.
    fn after_focus_tab_changed(&mut self, cx: &mut Context<Self>) {
        self.model.query.search_input_dirty = true;
        self.model.focus.focus_find_dirty = true;
        match self.model.view.view_mode {
            ViewMode::Parsed => {
                self.supersede_search_scan();
                self.active_search_mut().reparse();
                self.find_matches(false, cx);
            }
            ViewMode::Raw => {
                self.run_raw_search_keep_position(cx);
            }
        }
        self.refresh_focus();
        self.apply_current_line(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn switch_focus_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if index == self.model.focus.focus.active || index >= self.model.focus.focus.tabs.len() {
            return;
        }
        let open = self.model.focus.focus.search().is_open;
        self.model.focus.focus.set_active(index);
        self.model.focus.focus.search_mut().is_open = open;
        self.after_focus_tab_changed(cx);
    }

    /// "+": a new tab opens with the Search Expression now in the toolbar, so
    /// the field keeps its text; the cursor goes to the Search field to edit it.
    pub fn add_focus_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.model.focus.focus.search().is_open;
        let query = self.model.focus.focus.search().query.clone();
        self.model.focus.focus.add();
        let search = self.model.focus.focus.search_mut();
        search.is_open = open;
        search.query = query;
        search.reparse();
        self.after_focus_tab_changed(cx);
        self.sync_search_input(window, cx);
        self.search_input.update(cx, |state, cx| state.focus(window, cx));
    }

    pub fn close_focus_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        let open_number = self.model.focus.focus.active_tab().number;
        let open = self.model.focus.focus.search().is_open;
        if !self.model.focus.focus.close(index) {
            return;
        }
        self.model.focus.focus.search_mut().is_open = open;
        if self.model.focus.focus.active_tab().number != open_number {
            self.after_focus_tab_changed(cx);
        } else {
            self.schedule_session_save(cx);
            cx.notify();
        }
    }

    // ── Focus Find ──────────────────────────────────────────────────────────

    /// The Focus Find field's text changed. The text is parsed at once; the
    /// hits are found once the typing pauses (`SEARCH_DEBOUNCE`), only for
    /// the last text.
    pub fn on_focus_find_changed(&mut self, text: &str, cx: &mut Context<Self>) {
        self.model.focus.find_history_at = None;
        if text.trim().is_empty() {
            self.model.focus.find_history_streak = false;
        }
        self.apply_focus_find_text(text, cx);
    }

    fn apply_focus_find_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let replaced = self.model.focus.focus.find_mut().set_text(text);
        self.model.focus.focus_find_reset |= replaced;
        self.model.focus.focus_find_generation += 1;
        if text.trim().is_empty() {
            // Nothing to find: the hits go at once.
            return self.flush_focus_find(cx);
        }
        self.model.focus.focus_find_pending = true;
        let generation = self.model.focus.focus_find_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(super::search::SEARCH_DEBOUNCE).await;
            this.update(cx, |this, cx| {
                if generation == this.model.focus.focus_find_generation {
                    this.flush_focus_find(cx);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Find the hits of the typed text now, if they are not found yet.
    pub fn flush_focus_find(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.model.focus.focus_find_pending) && !self.model.focus.focus_find_reset {
            return;
        }
        let reset = std::mem::take(&mut self.model.focus.focus_find_reset);
        self.record_find_history(cx);
        let sections = self.sections_if_raw();
        let rows = self.model.focus.focus_rows.clone();
        let entries = self.model.workspace.view.bind(&self.model.workspace.parsed_files);
        self.model.focus.focus.find_mut().compute_hits_with(rows.len(), |i| Self::focus_row_text(&entries, &sections, rows[i]), reset);
        if self.model.focus.focus.find().find_filter {
            // The rows the tab lists change with the text.
            self.refresh_focus();
        }
        if let Some(row) = self.model.focus.focus.find().current_row() {
            self.goto_pane_row(row, Origin::Jump, cx);
        }
        self.schedule_session_save(cx);
        cx.notify();
    }

    // ── Recent Find expressions ─────────────────────────────────────────────

    /// The Recent Find expressions of the active Project, newest first.
    pub fn find_history(&self) -> Vec<String> {
        self.active_project().map(|p| p.find_history.items.clone()).unwrap_or_default()
    }

    /// Remember the expression in the Focus Find field when it parses; while
    /// the user goes on typing it, it replaces the one recorded at the last
    /// pause. Not while stepping through the history.
    pub fn record_find_history(&mut self, cx: &mut Context<Self>) {
        let find = self.model.focus.focus.find();
        if find.query.trim().is_empty() || !find.is_active() || find.parse_error.is_some() || self.model.focus.find_history_at.is_some() {
            return;
        }
        let query = find.query.clone();
        let streak = self.model.focus.find_history_streak;
        if let Some(project) = self.active_project_mut() {
            project.find_history.record(&query, streak);
        }
        self.model.focus.find_history_streak = true;
        self.schedule_session_save(cx);
    }

    /// ↑ (`older`) or ↓ in the Focus Find field: step through the Recent Find
    /// expressions while the field is empty or already showing one. Returns
    /// whether the key was taken.
    pub fn step_find_history(&mut self, older: bool, cx: &mut Context<Self>) -> bool {
        let stepping = self.model.focus.find_history_at.is_some();
        if !stepping && !self.model.focus.focus.find().query.is_empty() {
            return false;
        }
        let history = self.active_project().map(|p| p.find_history.clone()).unwrap_or_default();
        let at = self.model.focus.find_history_at.as_ref().map(|(i, _)| *i);
        let typed = self.model.focus.find_history_at.as_ref().map_or_else(|| self.model.focus.focus.find().query.clone(), |(_, t)| t.clone());
        let next = history.step(at, older);
        let text = match next {
            Some(i) => history.items[i].clone(),
            None if stepping => typed.clone(),
            None => return false,
        };
        self.model.focus.find_history_at = next.map(|i| (i, typed));
        self.show_find_text(&text, cx);
        true
    }

    /// Escape while stepping through Recent Find expressions: back to what
    /// was typed. Returns whether it was stepping.
    pub fn leave_find_history(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((_, typed)) = self.model.focus.find_history_at.take() else { return false };
        self.show_find_text(&typed, cx);
        true
    }

    /// Find a Recent Find expression picked from the list.
    pub fn pick_find_history(&mut self, expression: &str, cx: &mut Context<Self>) {
        self.model.focus.find_history_at = None;
        self.show_find_text(expression, cx);
    }

    pub fn remove_find_history(&mut self, expression: &str, cx: &mut Context<Self>) {
        if let Some(project) = self.active_project_mut() {
            project.find_history.remove(expression);
        }
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Put `text` in the Focus Find field (written from the open tab at the
    /// next render) and find it now, as typing and pausing would.
    fn show_find_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.model.focus.focus_find_dirty = true;
        self.apply_focus_find_text(text, cx);
        self.flush_focus_find(cx);
    }

    pub fn focus_find_next(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.model.focus.focus.find_mut().next_hit() {
            self.goto_pane_row(row, Origin::Jump, cx);
        }
    }

    pub fn focus_find_prev(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.model.focus.focus.find_mut().prev_hit() {
            self.goto_pane_row(row, Origin::Jump, cx);
        }
    }

    /// Show the open tab's Focus Find text in its field. Called from `render`.
    pub fn sync_focus_find_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.focus.focus_find_dirty {
            return;
        }
        self.model.focus.focus_find_dirty = false;
        let query = self.model.focus.focus.find().query.clone();
        self.focus_find_input.update(cx, |state, cx| {
            state.set_value(gpui::SharedString::from(query), window, cx);
        });
    }

    // ── Pane layout ─────────────────────────────────────────────────────────

    /// Expand the pane when a Filter or Search Expression appears. Called from
    /// `render`; a pane the user collapsed stays collapsed until the next time
    /// there is something to list.
    /// Whether there is anything to list: a Filter (Parsed View) or a Search
    /// Expression in any Focus Tab. The pane is not shown without it.
    /// What the Focus Pane says while it lists no lines; `None` when it
    /// lists some.
    pub fn focus_pane_notice(&self) -> Option<FocusPaneNotice> {
        if !self.model.focus.focus_rows.is_empty() {
            return None;
        }
        let filtering = self.model.view.view_mode == ViewMode::Parsed && self.model.query.filter_state.is_applied();
        if filtering && self.model.query.filter_pass.is_empty() {
            if let Some(notice) = self.unread_filter_notice() {
                return Some(notice);
            }
        }
        let search = self.model.focus.focus.search();
        let expression = search.matcher.is_some().then_some(search.query.as_str());
        Some(FocusPaneNotice::for_empty_pane(expression, filtering, self.model.query.filter_pass.is_empty()))
    }

    /// The Match counter beside the Search field.
    pub fn match_counter_label(&self) -> String {
        let display = if self.model.view.view_mode == ViewMode::Raw {
            self.model.view.raw.match_display()
        } else {
            self.model.focus.focus.search().current_match_display()
        };
        let label = SearchState::counter_label(self.model.focus.focus.search().matcher.is_some(), display);
        match self.model.focus.focus.search().scanning.filter(|_| self.model.view.view_mode == ViewMode::Parsed) {
            // The total so far, and how far the Scan is.
            Some((scanned, total)) if total > 0 => format!("{label} · {}%", scanned * 100 / total),
            _ => label,
        }
    }

    pub fn focus_pane_has_content(&self) -> bool {
        let filtering = self.model.view.view_mode == ViewMode::Parsed && self.model.query.filter_state.is_applied();
        filtering || self.model.focus.focus.tabs.iter().any(|t| t.search.matcher.is_some())
    }

    /// Whether the Focus Pane is in sight listing lines: docked and open, or
    /// in the Focus Window.
    pub fn focus_pane_shows_lines(&self) -> bool {
        self.focus_pane_has_content()
            && (self.focus_window.is_some()
                || (self.model.workspace.workspace_state.focus_pane.visible && self.active_tab_is_log_file()))
    }

    pub fn sync_focus_pane_visibility(&mut self, cx: &mut Context<Self>) {
        let active = self.focus_pane_has_content();
        if active && !self.model.focus.pane_has_content && !self.model.workspace.workspace_state.focus_pane.visible {
            self.model.workspace.workspace_state.focus_pane.visible = true;
            self.schedule_session_save(cx);
        }
        self.model.focus.pane_has_content = active;
    }

    pub fn toggle_focus_pane(&mut self, cx: &mut Context<Self>) {
        // In the Focus Window the pane cannot be hidden; bring the window up.
        if self.activate_focus_window(cx) {
            return;
        }
        self.model.workspace.workspace_state.focus_pane.toggle();
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Height the pane gets in a window `viewport_height` tall, leaving the
    /// view its minimum.
    pub fn focus_pane_height(&self, viewport_height: f32) -> f32 {
        if !self.model.workspace.workspace_state.focus_pane.visible {
            return crate::ui::focus_pane::COLLAPSED_HEIGHT;
        }
        FocusPaneState::clamp_height(
            self.model.workspace.workspace_state.focus_pane.height,
            viewport_height - WINDOW_CHROME_HEIGHT,
        )
    }

    pub fn start_resizing_focus_pane(&mut self, cx: &mut Context<Self>) {
        self.model.workspace.workspace_state.focus_pane.is_resizing = true;
        cx.notify();
    }

    /// The handle was dragged to window y `y`: the pane reaches from there to
    /// the status bar.
    pub fn update_focus_pane_resize(&mut self, y: gpui::Pixels, viewport_height: f32, cx: &mut Context<Self>) {
        const STATUS_BAR_HEIGHT: f32 = 24.0;
        let height = viewport_height - STATUS_BAR_HEIGHT - f32::from(y);
        self.model.workspace.workspace_state
            .focus_pane
            .set_height(height, viewport_height - WINDOW_CHROME_HEIGHT);
        cx.notify();
    }

    pub fn finish_resizing_focus_pane(&mut self, cx: &mut Context<Self>) {
        if self.model.workspace.workspace_state.focus_pane.is_resizing {
            self.model.workspace.workspace_state.focus_pane.is_resizing = false;
            self.schedule_session_save(cx);
            cx.notify();
        }
    }

    pub fn reset_focus_pane_height(&mut self, cx: &mut Context<Self>) {
        self.model.workspace.workspace_state.focus_pane.height = crate::workspace::state::DEFAULT_FOCUS_PANE_HEIGHT;
        self.schedule_session_save(cx);
        cx.notify();
    }

    // ── Selecting text in the pane ──────────────────────────────────────────

    /// Where a pointer at window position `at` is in the pane's rows: the
    /// pane row (kept inside the rows listed) and the byte of its line.
    fn pane_pos_at(&self, at: Point<Pixels>, window: &Window, cx: &gpui::App) -> Option<TextPos> {
        let total = self.model.focus.focus_rows.len();
        if total == 0 {
            return None;
        }
        let bounds = self.pane_bounds.get();
        let offset = self.focus_scroll.0.borrow().base_handle.offset();
        let row_h = self.text_scale().row_height();
        let y = f32::from(at.y - bounds.origin.y) - f32::from(offset.y);
        let row = ((y / row_h).floor().max(0.0) as usize).min(total - 1);
        if let Some(layout) = self.pane_columns() {
            // The same columns as the view, none pinned, scrolled with the pane.
            let entry = match self.model.focus.focus_rows.get(row) {
                Some(crate::focus::FocusRow::Entry(ix)) => self.rows().get(*ix)?,
                _ => return None,
            };
            let hit = crate::ui::cells::hit_cell(&layout, f32::from(at.x - bounds.origin.x), -f32::from(offset.x));
            let font = self.text_scale().font_size();
            let byte = crate::ui::cells::byte_for_hit(&entry, hit, |text, x| {
                crate::ui::mono::index_for_x(text, x, font, window, cx)
            });
            return Some(TextPos::new(row, byte));
        }
        let parsed = self.model.view.view_mode == ViewMode::Parsed;
        let x = f32::from(at.x - bounds.origin.x)
            - f32::from(offset.x)
            - crate::ui::focus_pane::text_offset(parsed, self.pane_shows_source());
        let sections = self.sections_if_raw();
        let text = Self::focus_row_texts(self.model.workspace.view.bind(&self.model.workspace.parsed_files), &sections, &self.model.focus.focus_rows[row..=row])
            .next()
            .unwrap_or_default();
        let byte = crate::ui::mono::index_for_x(&text, x, self.text_scale().font_size(), window, cx);
        Some(TextPos::new(row, byte))
    }

    /// The view's columns when the pane shows them (the Parsed View), read
    /// in place. What the pane draws does not depend on which are pinned.
    pub fn pane_layout(&self) -> Option<&crate::column::ColumnLayoutState> {
        (self.model.view.view_mode == ViewMode::Parsed).then_some(&self.model.settings.column_layout)
    }

    /// The columns the pane shows in the Parsed View: the view's, with none
    /// pinned (the pane scrolls as one). `None` in the Raw View. A copy: for
    /// hit-testing a click, not for a frame.
    pub fn pane_columns(&self) -> Option<crate::column::ColumnLayoutState> {
        self.pane_layout().map(crate::column::ColumnLayoutState::as_pane)
    }

    /// Whether the pane names the Source File of each line (the Raw View;
    /// the Parsed View has the Source Column when it is turned on).
    pub fn pane_shows_source(&self) -> bool {
        self.active_space().is_some_and(|s| s.files.len() > 1)
            && matches!(
                self.active_target(),
                Some(crate::workspace::working_set::TabTarget::LogSpace { .. })
            )
    }

    pub fn start_pane_selection(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        self.model.view.text_selection = None;
        self.model.query.color_bar = None;
        match self.pane_pos_at(at, window, cx) {
            Some(pos) => {
                self.model.focus.pane_selection = Some(TextSelection::new(pos, pos));
                self.model.focus.pane_selecting = true;
            }
            None => self.model.focus.pane_selection = None,
        }
        cx.notify();
    }

    pub fn drag_pane_selection(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if !self.model.focus.pane_selecting {
            return;
        }
        if let (Some(pos), Some(sel)) = (self.pane_pos_at(at, window, cx), self.model.focus.pane_selection.as_mut()) {
            sel.move_head(pos);
        }
        cx.notify();
    }

    /// The button went up: a drag leaves a selection, a plain click makes the
    /// row under the pointer the current line.
    pub fn finish_pane_selection(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if !self.model.focus.pane_selecting {
            return;
        }
        self.model.focus.pane_selecting = false;
        match self.model.focus.pane_selection {
            Some(sel) if !sel.is_empty() => {}
            _ => {
                self.model.focus.pane_selection = None;
                if let Some(pos) = self.pane_pos_at(at, window, cx) {
                    self.goto_pane_row(pos.row, Origin::Pane, cx);
                }
            }
        }
        cx.notify();
    }

    /// The stored text of the pane's selection, one line per row listed.
    pub fn pane_selected_text(&self) -> Option<String> {
        let sel = self.model.focus.pane_selection.filter(|s| !s.is_empty())?;
        let sections = self.sections_if_raw();
        let texts: Vec<crate::Text> =
            Self::focus_row_texts(self.model.workspace.view.bind(&self.model.workspace.parsed_files), &sections, &self.model.focus.focus_rows).collect();
        Some(sel.copy_text(texts.iter().map(|t| t.as_str()).enumerate()))
    }

    /// ⌘C with text selected in the pane.
    pub fn copy_pane_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.pane_selected_text() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
    }
}

impl AppView {
    /// The lines the open Focus Tab lists, as text to take out: each one's
    /// stored text in view order, the Continuation Lines of a listed line
    /// with it, one per line. In a Log Space of several files whose Focus
    /// Pane shows the Source Column, each line starts with its file's name.
    /// Also how many lines the text holds.
    pub fn focus_pane_export(&self) -> (String, usize) {
        let named = self.active_space().is_some_and(|s| s.files.len() > 1) && self.column_shown("source");
        let sections = if self.model.focus.focus_rows.iter().any(|r| matches!(r, FocusRow::Raw { .. })) {
            self.raw_sections()
        } else {
            Vec::new()
        };
        let mut text = String::new();
        let mut count = 0;
        let mut push = |source: Option<&str>, line: &str| {
            if let Some(name) = source.filter(|_| named) {
                text.push_str(name);
                text.push_str(": ");
            }
            text.push_str(line);
            text.push('\n');
            count += 1;
        };
        let mut taken_until = 0usize;
        for row in self.model.focus.focus_rows.iter() {
            match *row {
                FocusRow::Entry(ix) if ix >= taken_until => {
                    let rows = self.rows();
                    let Some(entry) = rows.get(ix) else { continue };
                    push(rows.source(ix), &entry.raw_line);
                    // Its Continuation Lines follow it.
                    let mut next = ix + 1;
                    while let Some(more) = rows.get(next) {
                        if more.has_time || more.parent.is_none() || rows.file_id(next) != rows.file_id(ix) {
                            break;
                        }
                        push(rows.source(next), &more.raw_line);
                        next += 1;
                    }
                    taken_until = next;
                }
                FocusRow::Entry(_) => {}
                FocusRow::Raw { section, line } => {
                    if let Some(s) = sections.get(section) {
                        if let Some(text) = s.lines.get(line) {
                            push(Some(s.display_name.as_str()), &text);
                        }
                    }
                }
            }
        }
        (text, count)
    }

    /// Put the lines the Focus Pane lists on the clipboard.
    pub fn copy_focus_pane_lines(&mut self, cx: &mut Context<Self>) {
        let (text, count) = self.focus_pane_export();
        self.model.workspace.notice = Some(if count == 0 {
            "The Focus Pane lists no lines".to_string()
        } else {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            format!("Copied {} {}", crate::app::format_count(count), if count == 1 { "line" } else { "lines" })
        });
        cx.notify();
    }

    /// Write the lines the Focus Pane lists to a `.log` file the user picks.
    pub fn save_focus_pane_lines(&mut self, cx: &mut Context<Self>) {
        let (text, count) = self.focus_pane_export();
        if count == 0 {
            self.model.workspace.notice = Some("The Focus Pane lists no lines".to_string());
            cx.notify();
            return;
        }
        let name = format!("{}-focus.log", self.active_space().map_or("lines", |s| s.name.as_str()));
        cx.spawn(async move |this, cx| {
            let Some(handle) = rfd::AsyncFileDialog::new().set_file_name(&name).save_file().await else { return };
            let result = std::fs::write(handle.path(), text);
            this.update(cx, |this, cx| {
                this.model.workspace.notice = Some(match result {
                    Ok(()) => format!(
                        "Saved {} {} to {}",
                        crate::app::format_count(count),
                        if count == 1 { "line" } else { "lines" },
                        handle.path().display()
                    ),
                    Err(e) => format!("Could not save: {e}"),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
