//! Task 3.6: Focus Pane, Floating Panel, context sidebar.
//!
//! `State` and the commands that need nothing from another group are in
//! `crate::ui_model::focus`. What needs the rows of the open view (the
//! lines the pane lists, the line the view and the pane agree on, Focus Find's
//! hits) is here, on `AppModel`, because `AppModel` stays in `log_gpui` until
//! the join step. Nothing in this file names GPUI.
//!
//! Two layers, so the legacy `AppView` and the model share one source:
//!
//! * the *steps* (`refresh_focus_with`, `move_current_line`,
//!   `toggle_find_filter_step`, ...) change the focus state and read the rows;
//!   what they need from another group (the Raw View's sections) comes in as
//!   an argument and what they want another group to do (scroll the view,
//!   reveal a Raw line) comes out as a return value. `AppView` calls them
//!   with its own legacy helpers.
//! * the `FocusPort` impl strings the steps together for the model, asking
//!   other groups through their ports and the shell through `Effect`s.

use super::{AppModel, Cx};
use crate::focus::{FocusPaneNotice, FocusRow, LineRef, compute_focus_rows, nearest_row_before};
use crate::search::SearchState;
use crate::workspace::working_set::ViewMode;
use crate::ui_model::focus::{self as fm, Effect as FocusEffect, InspectorField, Origin, pane};
use crate::ui_model::ports::*;
use crate::ui_model::view::RawSection;
use crate::ui_model::{Align, Effect, GroupEffect, ListId};
use std::sync::Arc;

pub use crate::ui_model::focus::State;
pub use crate::ui_model::focus::pane::WINDOW_CHROME_HEIGHT;

/// What moving the current line asks the caller to do next.
#[derive(Debug, Default)]
pub struct CurrentLineMoved {
    /// Parsed View: scroll the view to this row (centered) and flash it.
    pub scroll_view_to: Option<usize>,
    /// Raw View: reveal and flash this line (file id, 0-based line) when
    /// the origin was not the view.
    pub reveal_raw: Option<(Arc<str>, usize)>,
    /// The pane scrolls to the current line.
    pub scroll_pane: bool,
}

/// What switching the Find Filter asks the caller to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindFilterStep {
    /// The current line was dropped: go to this pane row.
    GotoRow(usize),
    /// Switched off: center this pane row, even when in sight.
    CenterRow(usize),
    /// Scroll the pane to the current line.
    ScrollToCurrent,
}

impl AppModel {
    // ── The open tab ────────────────────────────────────────────────────────

    pub fn active_search(&self) -> &SearchState {
        self.focus.focus.search()
    }

    /// Whether Filter limits the Focus Tab (only the Parsed View has Filter).
    fn filter_limits_focus(&self) -> bool {
        self.view.view_mode == ViewMode::Parsed && self.query.filter_state.is_applied()
    }

    /// The sections of the Raw View, empty in the Parsed View.
    fn sections_if_raw(&self) -> Vec<RawSection> {
        if self.view.view_mode == ViewMode::Raw { RawPort::raw_sections(self) } else { Vec::new() }
    }

    // ── Lines ───────────────────────────────────────────────────────────────

    /// The row of the open view a line is: an entry of the Parsed View or a
    /// line of a File Section of the Raw View.
    pub fn focus_row_of_line(&self, line: &LineRef, sections: &[RawSection]) -> Option<FocusRow> {
        match self.view.view_mode {
            ViewMode::Parsed => FocusPort::entry_of_line_ref(self, line).map(FocusRow::Entry),
            ViewMode::Raw => {
                let section = sections.iter().position(|s| *s.file_id == *line.file_id)?;
                let raw_line = line.line.checked_sub(1)?;
                (raw_line < sections[section].lines.len()).then_some(FocusRow::Raw { section, line: raw_line })
            }
        }
    }

    /// The line a row of the pane is.
    pub fn line_of_focus_row(&self, row: FocusRow, sections: &[RawSection]) -> Option<LineRef> {
        match row {
            FocusRow::Entry(ix) => FocusPort::line_ref_of_entry(self, ix),
            FocusRow::Raw { section, line } => {
                sections.get(section).map(|s| LineRef::new(s.file_id.as_str(), line + 1))
            }
        }
    }

    /// The stored text of one row of the open tab.
    fn focus_row_text(entries: &crate::view_data::BoundRows<'_>, sections: &[RawSection], row: FocusRow) -> crate::text::Text {
        match row {
            FocusRow::Entry(ix) => entries.get(ix).map(|e| e.raw_line.clone()).unwrap_or_default(),
            FocusRow::Raw { section, line } => sections.get(section).and_then(|s| s.lines.get(line)).unwrap_or_default(),
        }
    }

    /// The stored text of every row of the open tab, in order.
    fn focus_row_texts<'a>(
        entries: crate::view_data::BoundRows<'a>,
        sections: &'a [RawSection],
        rows: &'a [FocusRow],
    ) -> impl Iterator<Item = crate::text::Text> + 'a {
        rows.iter().map(move |row| match *row {
            FocusRow::Entry(ix) => entries.get(ix).map(|e| e.raw_line.clone()).unwrap_or_default(),
            FocusRow::Raw { section, line } => sections.get(section).and_then(|s| s.lines.get(line)).unwrap_or_default(),
        })
    }

    // ── Rows of the open tab ────────────────────────────────────────────────

    /// Work out the lines the open tab lists and the Focus Find hits among
    /// them. The tab's current line stays whatever it was. `sections` are
    /// those of the Raw View (empty in the Parsed View).
    pub fn refresh_focus_with(&mut self, sections: &[RawSection]) {
        let rows: Vec<FocusRow> = match self.view.view_mode {
            ViewMode::Parsed => {
                let search = self.focus.focus.search();
                if search.matcher.is_some() {
                    // The Matches are every line of the view; the pane lists
                    // those that also pass Filter.
                    match (&self.query.filter_pass, self.filter_limits_focus()) {
                        (crate::filter::FilterPass::Rows(pass), true) => {
                            search.matched_rows.intersect(pass).iter().map(FocusRow::Entry).collect()
                        }
                        (crate::filter::FilterPass::All { rows }, true) => {
                            search.matched_rows.iter().take_while(|&ix| ix < *rows).map(FocusRow::Entry).collect()
                        }
                        (_, false) => search.matched_rows.iter().map(FocusRow::Entry).collect(),
                    }
                } else {
                    compute_focus_rows(&self.rows(), &self.query.filter_pass, self.filter_limits_focus(), None)
                }
            }
            ViewMode::Raw => {
                self.view.raw.matches.iter().map(|m| FocusRow::Raw { section: m.section, line: m.line }).collect()
            }
        };
        let rows = self.apply_find_filter(rows, sections);
        self.focus.focus_rows = Arc::new(rows);
        if self.focus.focus.find().is_active() {
            let rows = self.focus.focus_rows.clone();
            let entries = self.workspace.view.bind(&self.workspace.parsed_files);
            let text = |i: usize| Self::focus_row_text(&entries, sections, rows[i]);
            self.focus.focus_longest = crate::ui_model::query::filter::longest((0..rows.len()).map(|i| text(i).len()));
            self.focus.focus.find_mut().compute_hits_with(rows.len(), text, false);
        } else {
            // Nothing to find: the longest row from the Line Index, no line
            // read.
            let entries = self.workspace.view.bind(&self.workspace.parsed_files);
            self.focus.focus_longest = crate::ui_model::query::filter::longest(self.focus.focus_rows.iter().map(|row| match *row {
                FocusRow::Entry(ix) => entries.line_len(ix).unwrap_or(0),
                FocusRow::Raw { section, line } => sections.get(section).and_then(|s| s.lines.line_len(line)).unwrap_or(0),
            }));
            self.focus.focus.find_mut().compute_hits(std::iter::empty(), false);
        }
        self.focus.pane_selection = None;
    }

    /// Keep the rows Focus Find finds when the Find Filter narrows the open
    /// tab, and remember how many there were before.
    fn apply_find_filter(&mut self, rows: Vec<FocusRow>, sections: &[RawSection]) -> Vec<FocusRow> {
        self.focus.focus.find_mut().rows_before_find_filter = rows.len();
        self.keep_found_rows(rows, sections)
    }

    /// `apply_find_filter` for rows appended after the tab's rows (Parsed View).
    fn apply_find_filter_appended(&mut self, new_rows: Vec<FocusRow>) -> Vec<FocusRow> {
        self.focus.focus.find_mut().rows_before_find_filter += new_rows.len();
        self.keep_found_rows(new_rows, &[])
    }

    /// The `rows` Focus Find finds while the Find Filter narrows the open
    /// tab; all of them otherwise.
    fn keep_found_rows(&self, rows: Vec<FocusRow>, sections: &[RawSection]) -> Vec<FocusRow> {
        let find = self.focus.focus.find();
        if !find.find_filter_narrows() {
            return rows;
        }
        let texts = Self::focus_row_texts(self.workspace.view.bind(&self.workspace.parsed_files), sections, &rows);
        rows.iter().zip(texts).filter(|(_, text)| find.matches(text)).map(|(row, _)| *row).collect()
    }

    /// Switch the open tab's Find Filter on or off, keeping the user's place:
    /// switched on, a current line it drops moves to the nearest kept row
    /// (above, else below); switched off, the current line stays and the pane
    /// centers it among the restored rows.
    pub fn toggle_find_filter_step(&mut self, sections: &[RawSection]) -> FindFilterStep {
        let find = self.focus.focus.find_mut();
        find.find_filter = !find.find_filter;
        self.refresh_focus_with(sections);
        let narrowing = self.focus.focus.find().find_filter_narrows();
        if narrowing && self.pane_selected_index(sections).is_none() {
            if let Some(index) = self.nearest_kept_row(sections) {
                return FindFilterStep::GotoRow(index);
            }
        }
        match self.pane_selected_index(sections) {
            // Switched off: centered even when already in sight, as the rows
            // around it changed. Switched on, the selection stays.
            Some(index) if !self.focus.focus.find().find_filter => FindFilterStep::CenterRow(index),
            _ => FindFilterStep::ScrollToCurrent,
        }
    }

    /// The pane row closest to the current line: the nearest one above it,
    /// else the nearest one below.
    fn nearest_kept_row(&self, sections: &[RawSection]) -> Option<usize> {
        let current = self.current_line_of_tab()?;
        let row = self.focus_row_of_line(&current, sections)?;
        nearest_row_before(&self.focus.focus_rows, row).or((!self.focus.focus_rows.is_empty()).then_some(0))
    }

    /// `refresh_focus` after rows were appended to the view (Parsed View): the
    /// pane lists the new Matches (or, with no Search Expression, the new
    /// rows that pass Filter), after the rows it had. `matches_before` and
    /// `pass_before` are how many Matches and rows passing Filter there were
    /// before.
    pub fn extend_focus_parsed(&mut self, matches_before: usize, pass_before: usize) {
        let limited = self.filter_limits_focus();
        let first_new = self.focus.focus_rows.len();
        let search = self.focus.focus.search();
        let new_rows: Vec<FocusRow> = if search.matcher.is_some() {
            search
                .matched_rows
                .iter_from_pos(matches_before)
                .filter(|&ix| !limited || self.query.filter_pass.contains(ix))
                .map(FocusRow::Entry)
                .collect()
        } else if limited {
            self.query.filter_pass.iter_from_pos(pass_before).map(FocusRow::Entry).collect()
        } else {
            Vec::new()
        };
        let new_rows = self.apply_find_filter_appended(new_rows);
        let rows = self.workspace.view.bind(&self.workspace.parsed_files);
        let text = |row: &FocusRow| match *row {
            FocusRow::Entry(ix) => rows.get(ix).map(|e| e.raw_line.clone()).unwrap_or_default(),
            FocusRow::Raw { .. } => crate::text::Text::default(),
        };
        let mut longest_len = match self.focus.focus_rows.get(self.focus.focus_longest) {
            Some(row) if first_new > 0 => text(row).len(),
            _ => 0,
        };
        let mut longest_pos = if first_new > 0 { self.focus.focus_longest } else { 0 };
        for (i, row) in new_rows.iter().enumerate() {
            if text(row).len() > longest_len {
                longest_len = text(row).len();
                longest_pos = first_new + i;
            }
        }
        let texts: Vec<crate::text::Text> = new_rows.iter().map(text).collect();
        drop(rows);
        self.focus.focus.find_mut().extend_hits(texts.iter().map(|t| t.as_str()), first_new);
        self.focus.focus_longest = longest_pos;
        Arc::make_mut(&mut self.focus.focus_rows).extend(new_rows);
        self.focus.pane_selection = None;
    }

    // ── Current line ────────────────────────────────────────────────────────

    /// The line the open tab considers current.
    fn current_line_of_tab(&self) -> Option<LineRef> {
        self.focus.focus.active_tab().current.clone()
    }

    /// Make `line` the current line of the open tab: the tab remembers it, the
    /// view selects it. What else must scroll is in the result; whichever side
    /// did not originate the change scrolls to it.
    pub fn move_current_line(&mut self, line: LineRef, origin: Origin) -> CurrentLineMoved {
        self.focus.focus.active_tab_mut().current = Some(line.clone());
        let mut moved = CurrentLineMoved::default();
        match self.view.view_mode {
            ViewMode::Parsed => {
                if let Some(ix) = FocusPort::entry_of_line_ref(self, &line) {
                    self.view.selected_row_pos = Some(ix);
                    if origin != Origin::View {
                        self.flash_row(ix, std::time::Instant::now());
                        moved.scroll_view_to = Some(ix);
                    }
                }
            }
            ViewMode::Raw => {
                if let Some(raw_line) = line.line.checked_sub(1) {
                    self.view.raw.selected = Some((line.file_id.to_string(), raw_line));
                    if origin != Origin::View {
                        moved.reveal_raw = Some((line.file_id.clone(), raw_line));
                    }
                }
            }
        }
        moved.scroll_pane = origin != Origin::Pane;
        moved
    }

    /// Select an entry of the Parsed View that has no line of its own as the
    /// current line. Whether the view must scroll to it.
    pub fn select_entry_without_line(&mut self, entry_ix: usize, origin: Origin, now: std::time::Instant) -> bool {
        self.view.selected_row_pos = Some(entry_ix);
        if origin != Origin::View {
            self.flash_row(entry_ix, now);
            return true;
        }
        false
    }

    /// Flash the view row at `pos` so the eye finds the line a jump landed on.
    fn flash_row(&mut self, pos: usize, now: std::time::Instant) {
        let count = self.view.row_flash.map_or(0, |(_, n, _)| n + 1);
        self.view.row_flash = Some((pos, count, now));
    }

    /// Select a row of the pane as the current line: the line it is.
    pub fn select_pane_row(&mut self, index: usize, sections: &[RawSection]) -> Option<LineRef> {
        let row = self.focus.focus_rows.get(index).copied()?;
        self.focus.focus.find_mut().select_row(index);
        self.line_of_focus_row(row, sections)
    }

    /// Index in the pane of the row the current line is, when the pane lists it.
    pub fn pane_selected_index(&self, sections: &[RawSection]) -> Option<usize> {
        let current = self.current_line_of_tab()?;
        let row = self.focus_row_of_line(&current, sections)?;
        self.focus.focus_rows.binary_search(&row).ok()
    }

    /// The pane row to scroll to for the current line: its own, or the
    /// nearest listed line before it when the tab does not list it.
    pub fn pane_scroll_target(&self, sections: &[RawSection]) -> Option<usize> {
        let current = self.current_line_of_tab()?;
        let row = self.focus_row_of_line(&current, sections)?;
        match self.focus.focus_rows.binary_search(&row) {
            Ok(i) => Some(i),
            Err(_) => nearest_row_before(&self.focus.focus_rows, row),
        }
    }

    /// The current line when the open tab lists it (after a view or tab
    /// change): the view then selects it and brings it into sight. `None`:
    /// the view keeps its own selection and the tab follows it.
    pub fn listed_current_line(&self, sections: &[RawSection]) -> Option<LineRef> {
        let line = self.current_line_of_tab()?;
        let row = self.focus_row_of_line(&line, sections)?;
        self.focus.focus_rows.binary_search(&row).ok().map(|_| line)
    }

    // ── Focus Tabs ──────────────────────────────────────────────────────────

    /// Mark what the open tab shows as changed after another tab opened: the
    /// fields are rewritten from the tab.
    pub fn mark_focus_tab_changed(&mut self) {
        self.query.search_input_dirty = true;
        self.focus.focus_find_dirty = true;
    }

    /// Switch to tab `index`, keeping the Search bar's state. False when
    /// nothing changed.
    pub fn switch_focus_tab_state(&mut self, index: usize) -> bool {
        if index == self.focus.focus.active || index >= self.focus.focus.tabs.len() {
            return false;
        }
        let open = self.focus.focus.search().is_open;
        self.focus.focus.set_active(index);
        self.focus.focus.search_mut().is_open = open;
        true
    }

    /// "+": a new tab opens with the Search Expression now in the toolbar, so
    /// the field keeps its text.
    pub fn add_focus_tab_state(&mut self) {
        let open = self.focus.focus.search().is_open;
        let query = self.focus.focus.search().query.clone();
        self.focus.focus.add();
        let search = self.focus.focus.search_mut();
        search.is_open = open;
        search.query = query;
        search.reparse();
    }

    /// Close tab `index`. `None` when it stays; otherwise whether the open
    /// tab changed (what it shows must be worked out again).
    pub fn close_focus_tab_state(&mut self, index: usize) -> Option<bool> {
        let open_number = self.focus.focus.active_tab().number;
        let open = self.focus.focus.search().is_open;
        if !self.focus.focus.close(index) {
            return None;
        }
        self.focus.focus.search_mut().is_open = open;
        Some(self.focus.focus.active_tab().number != open_number)
    }

    // ── Focus Find ──────────────────────────────────────────────────────────

    /// Find the hits of the typed text among the rows the open tab lists.
    /// Whether the rows the tab lists change with the text (Find Filter on).
    pub fn find_hits_now(&mut self, reset: bool, sections: &[RawSection]) -> bool {
        let rows = self.focus.focus_rows.clone();
        let entries = self.workspace.view.bind(&self.workspace.parsed_files);
        self.focus.focus.find_mut().compute_hits_with(rows.len(), |i| Self::focus_row_text(&entries, sections, rows[i]), reset);
        self.focus.focus.find().find_filter
    }

    /// The Recent Find expressions of the active Project, newest first.
    pub fn find_history(&self) -> Vec<String> {
        self.active_project().map(|p| p.find_history.items.clone()).unwrap_or_default()
    }

    /// Remember the Focus Find expression in the Project when it should be
    /// (`State::find_history_to_record`). Whether the Project changed (the
    /// caller saves the session).
    pub fn record_find_history_step(&mut self) -> bool {
        let Some((query, streak)) = self.focus.find_history_to_record() else { return false };
        if let Some(project) = self.active_project_mut() {
            project.find_history.record(&query, streak);
        }
        true
    }

    /// Up or Down in Focus Find: the text to show when the key was taken.
    pub fn step_find_history_step(&mut self, older: bool) -> Option<String> {
        let history = self.active_project().map(|p| p.find_history.clone()).unwrap_or_default();
        self.focus.step_find_history(&history, older)
    }

    pub fn remove_find_history_step(&mut self, expression: &str) {
        if let Some(project) = self.active_project_mut() {
            project.find_history.remove(expression);
        }
    }

    // ── Notices and layout ──────────────────────────────────────────────────

    /// What the Focus Pane says while it lists no lines; `None` when it lists
    /// some. `unread_filter_notice` is asked only when Filter leaves no row.
    pub fn focus_pane_notice_with(&self, unread_filter_notice: impl FnOnce() -> Option<FocusPaneNotice>) -> Option<FocusPaneNotice> {
        if !self.focus.focus_rows.is_empty() {
            return None;
        }
        let filtering = self.view.view_mode == ViewMode::Parsed && self.query.filter_state.is_applied();
        if filtering && self.query.filter_pass.is_empty() {
            if let Some(notice) = unread_filter_notice() {
                return Some(notice);
            }
        }
        let search = self.focus.focus.search();
        let expression = search.matcher.is_some().then_some(search.query.as_str());
        Some(FocusPaneNotice::for_empty_pane(expression, filtering, self.query.filter_pass.is_empty()))
    }

    /// The Match counter beside the Search field.
    pub fn match_counter_label(&self) -> String {
        let display = if self.view.view_mode == ViewMode::Raw {
            self.view.raw.match_display()
        } else {
            self.focus.focus.search().current_match_display()
        };
        let search = self.focus.focus.search();
        pane::match_counter_label(
            search.matcher.is_some(),
            display,
            search.scanning.filter(|_| self.view.view_mode == ViewMode::Parsed),
        )
    }

    pub fn focus_pane_has_content(&self) -> bool {
        let filtering = self.view.view_mode == ViewMode::Parsed && self.query.filter_state.is_applied();
        self.focus.pane_has_something_to_list(filtering)
    }

    /// Expand the pane when a Filter or Search Expression appears (the caller
    /// saves the session when this returns true).
    pub fn sync_focus_pane_visibility(&mut self) -> bool {
        let active = self.focus_pane_has_content();
        self.focus.note_pane_content(active, &mut self.workspace.workspace_state.focus_pane)
    }

    /// Whether the pane names the Source File of each line (the Raw View;
    /// the Parsed View has the Source Column when it is turned on).
    pub fn pane_shows_source(&self) -> bool {
        self.active_space().is_some_and(|s| s.files.len() > 1)
            && matches!(self.active_target(), Some(crate::workspace::working_set::TabTarget::LogSpace { .. }))
    }

    /// The view's columns when the pane shows them (the Parsed View), read
    /// in place. What the pane draws does not depend on which are pinned.
    pub fn pane_layout(&self) -> Option<&crate::column::ColumnLayoutState> {
        (self.view.view_mode == ViewMode::Parsed).then_some(&self.settings.column_layout)
    }

    /// The columns the pane shows in the Parsed View: the view's, with none
    /// pinned (the pane scrolls as one). `None` in the Raw View. A copy: for
    /// hit-testing a click, not for a frame.
    pub fn pane_columns(&self) -> Option<crate::column::ColumnLayoutState> {
        self.pane_layout().map(crate::column::ColumnLayoutState::as_pane)
    }

    /// The stored text of the rows the pane lists (for a pointer position in
    /// the Raw View) from `row` to `row`.
    pub fn pane_row_text(&self, row: usize, sections: &[RawSection]) -> crate::text::Text {
        Self::focus_row_texts(self.workspace.view.bind(&self.workspace.parsed_files), sections, &self.focus.focus_rows[row..=row])
            .next()
            .unwrap_or_default()
    }

    /// The stored text of the pane's selection, one line per row listed.
    pub fn pane_selected_text(&self, sections: &[RawSection]) -> Option<String> {
        self.focus.pane_selection.filter(|s| !s.is_empty())?;
        self.focus.pane_selected_text(Self::focus_row_texts(
            self.workspace.view.bind(&self.workspace.parsed_files),
            sections,
            &self.focus.focus_rows,
        ))
    }

    /// The lines the open Focus Tab lists, as text to take out, and how many
    /// lines the text holds (`crate::ui_model::focus::focus_pane_export`).
    /// `sections` are those of the Raw View, needed only when the pane lists
    /// Raw rows (`pane_lists_raw_rows`).
    pub fn focus_pane_export_with(&self, sections: &[RawSection], source_column_shown: bool) -> (String, usize) {
        let named = self.active_space().is_some_and(|s| s.files.len() > 1) && source_column_shown;
        fm::focus_pane_export(&self.rows(), &self.focus.focus_rows, sections, named)
    }

    /// Whether the rows the pane lists are lines of the Raw View.
    pub fn pane_lists_raw_rows(&self) -> bool {
        self.focus.focus_rows.iter().any(|r| matches!(r, FocusRow::Raw { .. }))
    }

    // ── Inspector ───────────────────────────────────────────────────────────

    /// The columns with a value of the current line's Parent Line, in the
    /// Parsed View: TIMESTAMP, the columns the view detected, MESSAGE.
    /// Empty when no column could be read from it.
    pub fn inspector_fields(&self) -> Vec<InspectorField> {
        if self.view.view_mode != ViewMode::Parsed {
            return Vec::new();
        }
        let Some(mut ix) = self.current_line_of_tab().and_then(|l| FocusPort::entry_of_line_ref(self, &l)) else {
            return Vec::new();
        };
        let rows = self.rows();
        // A Continuation Line shows the fields of its Parent Line.
        while ix > 0 && rows.get(ix).is_some_and(|e| e.is_continuation()) {
            ix -= 1;
        }
        let Some(entry) = rows.get(ix) else { return Vec::new() };
        if entry.is_continuation() {
            return Vec::new();
        }
        let mut fields = Vec::new();
        let time = entry.time_str();
        if !time.is_empty() {
            fields.push(InspectorField { key: "timestamp".into(), label: "Timestamp".into(), value: time.to_string() });
        }
        for col in self.query.filter_index.read(&self.workspace.view.rows).columns_in_use() {
            if let Some(v) = crate::filter_index::column_value(&entry, &col.key) {
                fields.push(InspectorField { key: col.key.clone(), label: col.label.clone(), value: v.to_string() });
            }
        }
        if fields.is_empty() {
            return fields;
        }
        if let Some(v) = crate::filter_index::column_value(&entry, crate::columns::MESSAGE_KEY) {
            fields.push(InspectorField { key: crate::columns::MESSAGE_KEY.into(), label: "Message".into(), value: v.to_string() });
        }
        fields
    }

    /// The Search field of the Focus Window changed to `text`: the open tab's
    /// Search takes it. Whether it changed (the caller then runs
    /// `QueryPort::search_text_changed`).
    pub fn set_search_text_from_window_step(&mut self, text: &str) -> bool {
        if self.focus.focus.search().query == text {
            return false;
        }
        let search = self.focus.focus.search_mut();
        search.query = text.to_string();
        if !search.query.trim().is_empty() {
            search.is_open = true;
        }
        self.query.search_input_dirty = true;
        true
    }

    /// The Focus Find field of the Focus Window changed to `text`. Whether it
    /// changed (the caller then runs `FocusPort::on_focus_find_changed`).
    pub fn set_focus_find_text_from_window_step(&mut self, text: &str) -> bool {
        if self.focus.focus.find().query == text {
            return false;
        }
        self.focus.focus_find_dirty = true;
        true
    }

    /// What copying the Inspector puts on the clipboard.
    pub fn inspector_copy_text(&self) -> Option<String> {
        let fields = self.inspector_fields();
        fm::context::inspector_copy_text(
            self.workspace.workspace_state.context_layout.inspector_mode,
            &fields,
            self.focus.inspector_text.as_deref(),
        )
    }
}

// ---- FocusPort (frozen in P0.4)

impl FocusPort for AppModel {
    fn refresh_focus(&mut self) {
        let sections = self.sections_if_raw();
        self.refresh_focus_with(&sections);
    }

    fn extend_focus(&mut self, matches_before: usize, pass_before: usize) {
        if self.view.view_mode != ViewMode::Parsed {
            return FocusPort::refresh_focus(self);
        }
        self.extend_focus_parsed(matches_before, pass_before);
    }

    fn goto_entry(&mut self, entry_ix: usize, origin: Origin, cx: &mut Cx) {
        match FocusPort::line_ref_of_entry(self, entry_ix) {
            Some(line) => FocusPort::set_current_line(self, line, origin, cx),
            None => {
                if self.select_entry_without_line(entry_ix, origin, cx.now()) {
                    cx.emit(Effect::ScrollRows { list: ListId::ParsedRows, row: entry_ix, align: Align::Center });
                }
                cx.notify();
            }
        }
    }

    fn current_line(&self) -> Option<LineRef> {
        self.current_line_of_tab()
    }

    fn set_current_line(&mut self, line: LineRef, origin: Origin, cx: &mut Cx) {
        QueryPort::drop_go_to_notice(self);
        let file_id = line.file_id.clone();
        let moved = self.move_current_line(line, origin);
        if let Some(ix) = moved.scroll_view_to {
            cx.emit(Effect::ScrollRows { list: ListId::ParsedRows, row: ix, align: Align::Center });
        }
        if let Some((_, raw_line)) = moved.reveal_raw {
            let sections = RawPort::raw_sections(self);
            if let Some(section) = sections.iter().position(|s| *s.file_id == *file_id) {
                cx.emit(Effect::Group(GroupEffect::Focus(FocusEffect::RevealRawLine { section, line: raw_line })));
                cx.emit(Effect::Group(GroupEffect::Focus(FocusEffect::FlashRawLine {
                    file_id: file_id.to_string(),
                    line: raw_line,
                })));
            }
        }
        if moved.scroll_pane {
            self.scroll_pane_to_current(cx);
        }
        OpenViewPort::schedule_session_save(self, cx);
        cx.notify();
    }

    fn line_ref_of_entry(&self, entry_ix: usize) -> Option<LineRef> {
        let rows = self.rows();
        let (line, generation) = rows.line_number(entry_ix)?;
        Some(LineRef { file_id: Arc::from(rows.file_id(entry_ix).unwrap_or("")), line, generation })
    }

    fn entry_of_line_ref(&self, line: &LineRef) -> Option<usize> {
        let rows = self.rows();
        let is_line = |ix: usize| {
            rows.line_number(ix) == Some((line.line, line.generation)) && rows.file_id(ix).unwrap_or("") == &*line.file_id
        };
        // Called on every render (Inspector) and click: the selected row, or
        // the row a single file puts the line at, is almost always it.
        // The row the last scan found is checked too: when rows moved under
        // a stale position, only the first call walks them.
        let likely = [self.view.selected_row_pos, line.line.checked_sub(1), self.workspace.entry_found.get()];
        if let Some(ix) = likely.into_iter().flatten().find(|&ix| is_line(ix)) {
            return Some(ix);
        }
        self.workspace.entry_scans.set(self.workspace.entry_scans.get() + 1);
        let found = (0..rows.len()).find(|&ix| is_line(ix));
        self.workspace.entry_found.set(found);
        found
    }

    fn active_search_mut(&mut self) -> &mut SearchState {
        self.focus.focus.search_mut()
    }

    fn on_focus_find_changed(&mut self, text: &str, cx: &mut Cx) {
        let edit = self.focus.focus_find_typed(text);
        self.after_focus_find_edit(edit, cx);
    }

    fn flush_focus_find(&mut self, cx: &mut Cx) {
        let Some(reset) = self.focus.take_pending_find() else { return };
        self.record_find_history(cx);
        let sections = self.sections_if_raw();
        if self.find_hits_now(reset, &sections) {
            // The rows the tab lists change with the text.
            FocusPort::refresh_focus(self);
        }
        if let Some(row) = self.focus.focus.find().current_row() {
            self.goto_pane_row(row, Origin::Jump, cx);
        }
        OpenViewPort::schedule_session_save(self, cx);
        cx.notify();
    }

    fn focus_find_next(&mut self, cx: &mut Cx) {
        if let Some(row) = self.focus.focus.find_mut().next_hit() {
            self.goto_pane_row(row, Origin::Jump, cx);
        }
    }

    fn focus_find_prev(&mut self, cx: &mut Cx) {
        if let Some(row) = self.focus.focus.find_mut().prev_hit() {
            self.goto_pane_row(row, Origin::Jump, cx);
        }
    }

    fn toggle_find_filter(&mut self, cx: &mut Cx) {
        let sections = self.sections_if_raw();
        match self.toggle_find_filter_step(&sections) {
            FindFilterStep::GotoRow(index) => {
                self.goto_pane_row(index, Origin::Jump, cx);
                return;
            }
            FindFilterStep::CenterRow(index) => {
                cx.emit(Effect::ScrollRows { list: ListId::FocusPane, row: index, align: Align::Center })
            }
            FindFilterStep::ScrollToCurrent => self.scroll_pane_to_current(cx),
        }
        cx.notify();
    }

    fn toggle_focus_pane(&mut self, cx: &mut Cx) {
        // In the Focus Window the pane cannot be hidden: the shell brings
        // the window up instead of calling this (the model has no flag for an
        // open Focus Window until `State` gets one at the join step).
        self.workspace.workspace_state.focus_pane.toggle();
        OpenViewPort::schedule_session_save(self, cx);
        cx.notify();
    }

    fn toggle_filter_builder(&mut self, cx: &mut Cx) {
        self.focus.toggle_panel(fm::PanelKind::Filter);
        cx.notify();
    }

    fn adopt_view_selection(&mut self) {
        let line = match self.view.view_mode {
            ViewMode::Parsed => self.view.selected_row_pos.and_then(|p| FocusPort::line_ref_of_entry(self, p)),
            ViewMode::Raw => self.view.raw.selected.as_ref().map(|(f, l)| LineRef::new(f.as_str(), l + 1)),
        };
        if line.is_some() {
            self.focus.focus.active_tab_mut().current = line;
        }
    }

    fn apply_current_line(&mut self, cx: &mut Cx) {
        let sections = self.sections_if_raw();
        match self.listed_current_line(&sections) {
            Some(line) => FocusPort::set_current_line(self, line, Origin::Jump, cx),
            None => FocusPort::adopt_view_selection(self),
        }
    }

    fn copy_focus_pane_lines(&mut self, cx: &mut Cx) {
        let sections = if self.pane_lists_raw_rows() { RawPort::raw_sections(self) } else { Vec::new() };
        let (text, count) = self.focus_pane_export_with(&sections, SettingsPort::column_shown(self, "source"));
        self.workspace.notice = Some(pane::copied_notice(count));
        if count > 0 {
            cx.emit(Effect::Clipboard(text));
        }
        cx.notify();
    }

    fn save_focus_pane_lines(&mut self, cx: &mut Cx) {
        let sections = if self.pane_lists_raw_rows() { RawPort::raw_sections(self) } else { Vec::new() };
        let (text, count) = self.focus_pane_export_with(&sections, SettingsPort::column_shown(self, "source"));
        if count == 0 {
            self.workspace.notice = Some(pane::copied_notice(0));
            cx.notify();
            return;
        }
        let file_name = format!("{}-focus.log", self.active_space().map_or("lines", |s| s.name.as_str()));
        cx.emit(Effect::Group(GroupEffect::Focus(FocusEffect::SaveLines { file_name, text, count })));
    }

    fn move_focus_to_window(&mut self, cx: &mut Cx) {
        cx.emit(Effect::OpenFocusWindow);
    }

    fn sync_search_input(&mut self, cx: &mut Cx) {
        if !std::mem::take(&mut self.query.search_input_dirty) {
            return;
        }
        let text = self.focus.focus.search().query.clone();
        cx.emit(Effect::SetText { field: crate::ui_model::FieldId::Search, text: text.into() });
    }
}

// ---- Commands the port impl and the shell share

impl AppModel {
    fn scroll_pane_to_current(&mut self, cx: &mut Cx) {
        let sections = self.sections_if_raw();
        if let Some(i) = self.pane_scroll_target(&sections) {
            cx.emit(Effect::ScrollRows { list: ListId::FocusPane, row: i, align: Align::Center });
        }
    }

    /// Select a row of the pane as the current line.
    pub fn goto_pane_row(&mut self, index: usize, origin: Origin, cx: &mut Cx) {
        let sections = self.sections_if_raw();
        if let Some(line) = self.select_pane_row(index, &sections) {
            FocusPort::set_current_line(self, line, origin, cx);
        }
    }

    /// What typing in Focus Find asks for next: the hits now, or once the
    /// typing pauses.
    fn after_focus_find_edit(&mut self, edit: fm::FindEdit, cx: &mut Cx) {
        match edit {
            fm::FindEdit::FindNow => FocusPort::flush_focus_find(self, cx),
            fm::FindEdit::FindAfterPause { generation } => {
                cx.after(crate::ui_model::query::search::SEARCH_DEBOUNCE, move |m, cx| {
                    if m.focus.find_debounce_due(generation) {
                        FocusPort::flush_focus_find(m, cx);
                    }
                })
                .detach();
                cx.notify();
            }
        }
    }

    /// Remember the Focus Find expression in the Project.
    pub fn record_find_history(&mut self, cx: &mut Cx) {
        if self.record_find_history_step() {
            OpenViewPort::schedule_session_save(self, cx);
        }
    }

    /// Put `text` in the Focus Find field (written from the open tab at the
    /// next render) and find it now, as typing and pausing would.
    fn show_find_text(&mut self, text: &str, cx: &mut Cx) {
        self.focus.focus_find_dirty = true;
        let edit = self.focus.apply_focus_find_text(text);
        self.after_focus_find_edit(edit, cx);
        FocusPort::flush_focus_find(self, cx);
    }

    /// Up (`older`) or Down in the Focus Find field. Whether the key was taken.
    pub fn step_find_history(&mut self, older: bool, cx: &mut Cx) -> bool {
        let Some(text) = self.step_find_history_step(older) else { return false };
        self.show_find_text(&text, cx);
        true
    }

    /// Escape while stepping through Recent Find expressions. Whether it was
    /// stepping.
    pub fn leave_find_history(&mut self, cx: &mut Cx) -> bool {
        let Some(typed) = self.focus.leave_find_history() else { return false };
        self.show_find_text(&typed, cx);
        true
    }

    /// Find a Recent Find expression picked from the list.
    pub fn pick_find_history(&mut self, expression: &str, cx: &mut Cx) {
        self.focus.pick_find_history();
        self.show_find_text(expression, cx);
    }

    pub fn remove_find_history(&mut self, expression: &str, cx: &mut Cx) {
        self.remove_find_history_step(expression);
        OpenViewPort::schedule_session_save(self, cx);
        cx.notify();
    }

    /// The pane's own tab strip, "+": see `add_focus_tab_state`.
    pub fn add_focus_tab(&mut self, cx: &mut Cx) {
        self.add_focus_tab_state();
        self.after_focus_tab_changed(cx);
        FocusPort::sync_search_input(self, cx);
        cx.emit(Effect::Focus(crate::ui_model::FieldId::Search));
    }

    pub fn switch_focus_tab(&mut self, index: usize, cx: &mut Cx) {
        if self.switch_focus_tab_state(index) {
            self.after_focus_tab_changed(cx);
        }
    }

    pub fn close_focus_tab(&mut self, index: usize, cx: &mut Cx) {
        match self.close_focus_tab_state(index) {
            None => {}
            Some(true) => self.after_focus_tab_changed(cx),
            Some(false) => {
                OpenViewPort::schedule_session_save(self, cx);
                cx.notify();
            }
        }
    }

    /// Work out again what the open tab shows after another tab opened.
    fn after_focus_tab_changed(&mut self, cx: &mut Cx) {
        self.mark_focus_tab_changed();
        match self.view.view_mode {
            ViewMode::Parsed => {
                QueryPort::supersede_search_scan(self);
                FocusPort::active_search_mut(self).reparse();
                QueryPort::find_matches(self, false, cx);
            }
            ViewMode::Raw => RawPort::run_raw_search(self, cx),
        }
        FocusPort::refresh_focus(self);
        FocusPort::apply_current_line(self, cx);
        OpenViewPort::schedule_session_save(self, cx);
        cx.notify();
    }

    // ── Floating panels and the context sidebar ─────────────────────────────

    pub fn toggle_panel(&mut self, kind: fm::PanelKind, cx: &mut Cx) {
        self.focus.toggle_panel(kind);
        cx.notify();
    }

    pub fn panel_gesture_move(&mut self, kind: fm::PanelKind, pos: crate::ui_model::Point, cx: &mut Cx) {
        if self.focus.panel_gesture_move(kind, pos) {
            cx.notify();
        }
    }

    pub fn drag_inspector_split(&mut self, body: crate::ui_model::Rect, y: f32, cx: &mut Cx) {
        fm::context::drag_inspector_split(&mut self.workspace.workspace_state.context_layout, body, y);
        OpenViewPort::schedule_session_save(self, cx);
        cx.notify();
    }

    pub fn drag_context_width(&mut self, body: crate::ui_model::Rect, x: f32, cx: &mut Cx) {
        if fm::context::drag_context_width(&mut self.workspace.workspace_state.context_layout, body, x) {
            OpenViewPort::schedule_session_save(self, cx);
            cx.notify();
        }
    }

    pub fn reset_context_width(&mut self, cx: &mut Cx) {
        fm::context::reset_context_width(&mut self.workspace.workspace_state.context_layout);
        OpenViewPort::schedule_session_save(self, cx);
        cx.notify();
    }

    pub fn set_inspector_mode(&mut self, mode: crate::workspace::state::InspectorMode, cx: &mut Cx) {
        self.workspace.workspace_state.context_layout.inspector_mode = mode;
        OpenViewPort::schedule_session_save(self, cx);
        cx.notify();
    }
}
