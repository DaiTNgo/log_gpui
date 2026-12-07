//! Task 3.4: Filter, Search, Highlight, Go To.
//!
//! The state is `crate::ui_model::query::State` (the logic that needs
//! only it and the rows is there). This file is `AppModel`'s side of the
//! group: `QueryPort`, which composes that logic with the other groups'
//! state and reaches their commands only through their ports.
//!
//! Until the join step the GPUI app still runs the same sequences through
//! `AppView` (`app/{filter,search,highlights,go_to}.rs`), because the ports
//! of the other groups are stubs on `AppModel`; every sequence below is the
//! same list of steps as its `AppView` twin.
//!
//! What it cannot do yet, for lack of a port (reported for the join step):
//! the top row of the Parsed View (the scroll position is a GPUI handle, so
//! the Scans start at row 0: it changes which block a Scan reads first, not
//! what it finds), and `apply_bar_color` for the targets that paint a
//! selection or a Marker (`selection_pieces`, `mark_selection`,
//! `recolor_marker_under`, `mark_raw_pieces`, `recolor_raw_marker` are 3.3's
//! and not in `RawPort`).

use super::{AppModel, Cx};
use crate::highlight::HighlightRule;
use crate::palette::HighlightColor;
use crate::text_highlight::TextHighlight;
use crate::workspace::working_set::ViewMode;
use crate::ui_model::ports::*;
use crate::ui_model::query::color::ColorTarget;
use crate::ui_model::query::filter::FilterFound;
use crate::ui_model::query::go_to::{GoToSource, GoToTarget, LineFile, go_to_target};
use crate::ui_model::query::highlight::{PaintFound, Painted};
use crate::ui_model::query::scan::spawn_stream;
use crate::ui_model::query::search::{self as core_search, SEARCH_DEBOUNCE, SearchFound};
use crate::ui_model::{Effect, FieldId};

/// The state of the group: the color bar's position is a window point.
pub type State = crate::ui_model::query::State<crate::ui_model::Point>;

impl AppModel {
    /// The row at the top of the Parsed View, which the Scans read first.
    /// The scroll position is a GPUI handle until the view-model has one.
    fn top_row(&self) -> usize {
        0
    }

    fn clamp_selected_row(&mut self) {
        if let Some(pos) = self.view.selected_row_pos {
            if pos >= self.workspace.view.len() {
                self.view.selected_row_pos = if self.workspace.view.is_empty() { None } else { Some(0) };
            }
        }
    }

    /// Evaluate the Filter on the rows; what needs the rows' text on disk
    /// goes to a Scan whose rows join the pass as it finds them.
    fn evaluate_filter_pass(&mut self, cx: &mut Cx) {
        let Some(plan) = self.query.evaluate_filter_pass(&self.workspace.view, &self.workspace.parsed_files) else { return };
        let top = self.top_row();
        let run = self.query.start_filter_scan(plan, &self.workspace.view, &self.workspace.parsed_files, top);
        let generation = run.generation;
        spawn_stream(
            cx,
            move |send| run.run(send),
            move |m: &mut AppModel, cx, found| {
                m.filter_scan_found(generation, found, cx);
            },
        );
    }

    /// What the Filter's Scan `generation` found so far.
    fn filter_scan_found(&mut self, generation: u64, found: crate::index::scan::Found, cx: &mut Cx) {
        let outcome = self.query.filter_scan_found(generation, found, &self.workspace.view, &self.workspace.parsed_files);
        match outcome {
            FilterFound::Stale => return,
            FilterFound::Failed => {
                self.refresh_focus();
                self.clamp_selected_row();
                cx.notify();
                return;
            }
            FilterFound::Progress | FilterFound::Done => {}
        }
        self.refresh_focus();
        self.clamp_selected_row();
        self.refresh_histogram(cx);
        cx.notify();
    }

    fn recompute_highlight_paints(&mut self) {
        let rules = self.highlight_rules().to_vec();
        let top = self.top_row();
        self.query.recompute_highlight_paints(&rules, &self.workspace.view, &self.workspace.parsed_files, top);
    }

    fn start_paint_scan(&mut self, cx: &mut Cx) {
        let top = self.top_row();
        let epoch = self.workspace.rows_epoch;
        let Some(run) = self.query.start_paint_scan(&self.workspace.view, &self.workspace.parsed_files, top) else { return };
        let generation = run.generation;
        spawn_stream(
            cx,
            move |send| run.run(send),
            move |m: &mut AppModel, cx, painted: Result<Painted, String>| m.paint_scan_found(generation, epoch, painted, cx),
        );
    }

    fn paint_scan_found(&mut self, generation: u64, epoch: u64, painted: Result<Painted, String>, cx: &mut Cx) {
        let current_epoch = self.workspace.rows_epoch;
        match self.query.paint_scan_found(generation, epoch, current_epoch, painted) {
            PaintFound::Stale => {}
            PaintFound::Again => {
                self.recompute_highlight_paints();
                self.start_paint_scan(cx);
                cx.notify();
            }
            PaintFound::Progress | PaintFound::Done => cx.notify(),
        }
    }

    fn extend_highlight_paints(&mut self, from: usize) -> bool {
        let rules = self.highlight_rules().to_vec();
        self.query.extend_highlight_paints(&rules, &self.workspace.view, &self.workspace.parsed_files, from)
    }

    fn find_matches_now(&mut self) {
        core_search::find_matches_now(self.focus.focus.search_mut(), &self.workspace.view, &self.workspace.parsed_files);
    }

    /// Look for the Matches among every row with a Scan, the rows around the
    /// one shown first; the Matches found so far show as they come.
    fn start_search_scan(&mut self, generation: u64, jump: bool, cx: &mut Cx) {
        let around = self.top_row();
        let epoch = self.workspace.rows_epoch;
        let Some(run) = self.query.start_search_scan(
            self.focus.focus.search_mut(),
            &self.workspace.view,
            &self.workspace.parsed_files,
            generation,
            jump,
            around,
        ) else {
            return;
        };
        let rows = run.rows();
        self.workspace.refreshes.scans += 1;
        spawn_stream(
            cx,
            move |send| run.run(send),
            move |m: &mut AppModel, cx, found| m.search_scan_found(generation, epoch, rows, found, cx),
        );
    }

    fn search_scan_found(&mut self, generation: u64, epoch: u64, rows: usize, found: crate::index::scan::Found, cx: &mut Cx) {
        let current_epoch = self.workspace.rows_epoch;
        let outcome = self.query.search_scan_found(
            self.focus.focus.search_mut(),
            &self.workspace.view,
            &self.workspace.parsed_files,
            generation,
            epoch,
            current_epoch,
            rows,
            found,
        );
        match outcome {
            SearchFound::Stale => {}
            SearchFound::Again { jump } => self.start_search_scan(generation, jump, cx),
            SearchFound::Progress => cx.notify(),
            SearchFound::Fallback { jump } => {
                if jump && let Some(entry_ix) = self.focus.focus.search().current_match_pos() {
                    self.goto_entry(entry_ix, Origin::Jump, cx);
                }
                self.refresh_focus();
                cx.notify();
            }
            SearchFound::Done { jump } => {
                self.refresh_focus();
                if jump && let Some(entry_ix) = self.focus.focus.search().current_match_pos() {
                    self.goto_entry(entry_ix, Origin::Jump, cx);
                }
                self.schedule_session_save(cx);
                cx.notify();
            }
        }
    }

    /// Search by what is typed: here and now, or by a Scan.
    pub fn run_search(&mut self, cx: &mut Cx) {
        self.supersede_search_scan();
        if self.view.view_mode == ViewMode::Raw {
            // Raw View ignores Filter: look at every line of every section.
            self.run_raw_search(cx);
            return;
        }
        self.find_matches(true, cx);
        self.refresh_focus();
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Type `text` in the Search field, as the user would.
    pub fn type_search_query(&mut self, text: &str, cx: &mut Cx) {
        let search = self.focus.focus.search_mut();
        search.query = text.to_string();
        search.is_open = true;
        self.search_text_changed(cx);
    }

    /// Whether a Scan is looking for the Matches.
    pub fn search_scanning(&self) -> bool {
        self.query.search_scanning()
    }

    /// Whether a Scan is checking the Filter.
    pub fn filter_is_scanning(&self) -> bool {
        self.query.filter_is_scanning()
    }

    /// Whether a Scan is painting rows.
    pub fn paint_is_scanning(&self) -> bool {
        self.query.paint_is_scanning()
    }

    /// The Filter changed (a Value, Hide Mode, a Custom Value, the Time
    /// Range): `mutate` changes it, then only the Focus Pane follows.
    pub fn change_filter(&mut self, mutate: impl FnOnce(&mut crate::filter::FilterState), cx: &mut Cx) {
        mutate(&mut self.query.filter_state);
        self.apply_filter_change(cx);
    }

    /// Jump to the typed line, `file:line`, or the first row at or after a
    /// typed time (`text` is the bar's text). The bar stays open with an
    /// error when the text is none of them.
    pub fn commit_go_to(&mut self, text: &str, cx: &mut Cx) {
        if self.query.go_to.is_none() {
            return;
        }
        match go_to_target(&ModelSource(self), text) {
            Ok(GoToTarget::Line(file, target)) => {
                self.query.close_go_to();
                cx.emit(Effect::Focus(FieldId::Search));
                let line = crate::focus::LineRef {
                    file_id: std::sync::Arc::from(file.file_id.as_str()),
                    line: target.line,
                    generation: file.generation,
                };
                // Moving the current line drops the note of an earlier Go to.
                self.set_current_line(line, Origin::Jump, cx);
                if target.past_end {
                    self.query.go_to_past_end(&file, &mut self.workspace.notice);
                }
            }
            Ok(GoToTarget::Row(line)) => {
                self.query.close_go_to();
                self.set_current_line(line, Origin::Jump, cx);
            }
            Err(error) => {
                self.query.go_to_failed(error, text.to_string());
                cx.notify();
            }
        }
    }

    /// The file a typed line number is read in: the current line's file,
    /// else the first file of the view.
    fn go_to_line_file(&self) -> Option<LineFile> {
        let sections = self.raw_sections();
        let current = self.current_line();
        let section = match &current {
            Some(c) => sections.iter().find(|s| *s.file_id == *c.file_id).or(sections.first())?,
            None => sections.first()?,
        };
        self.line_file_of(section.file_id.clone(), section.display_name.clone(), section.lines.len(), current)
    }

    fn line_file_of(&self, file_id: String, name: String, raw_lines: usize, current: Option<crate::focus::LineRef>) -> Option<LineFile> {
        let rows = self.rows();
        // The numbers and Generations of the file's lines in the view.
        let lines = || {
            let file = self.workspace.view.file_index(&file_id).and_then(|f| rows.file(f));
            let len = file.map_or(0, |f| f.len());
            (0..len).filter_map(move |pos| file?.line_number(pos))
        };
        let generation = current
            .as_ref()
            .filter(|c| *c.file_id == *file_id)
            .map(|c| c.generation)
            .unwrap_or_else(|| lines().map(|(_, g)| g).max().unwrap_or(0));
        let line_count = match self.view.view_mode {
            ViewMode::Raw => raw_lines,
            ViewMode::Parsed => lines().filter(|(_, g)| *g == generation).map(|(n, _)| n).max().unwrap_or(0),
        };
        Some(LineFile { file_id, name, generation, line_count })
    }

    /// The rows of the first and the last time in the view.
    fn timed_span(&self) -> Option<(usize, usize)> {
        let rows = self.rows();
        let timed = |r: &usize| rows.has_time(*r);
        let first = (0..rows.len()).find(timed)?;
        let last = (0..rows.len()).rev().find(timed)?;
        Some((first, last))
    }

    /// Whether the rows' times ascend (no time last).
    fn view_times_ascend(&self) -> bool {
        matches!(self.active_target(), Some(crate::workspace::working_set::TabTarget::LogSpace { .. }))
    }

    /// The text beside the Go to field.
    pub fn go_to_hint(&self) -> String {
        self.query.go_to_hint(|| {
            let (first, last) = self.timed_span()?;
            let time = |row: usize| self.rows().get(row).map_or(String::new(), |e| e.time_str().to_string());
            Some((time(first), time(last)))
        })
    }

    /// Close the Go to bar without moving.
    pub fn close_go_to(&mut self, cx: &mut Cx) {
        if self.query.close_go_to() {
            cx.emit(Effect::Focus(FieldId::Search));
            cx.notify();
        }
    }
}

/// What Go to reads of the open view, over the model's state.
struct ModelSource<'a>(&'a AppModel);

impl GoToSource for ModelSource<'_> {
    fn file_names(&self) -> Vec<(String, String)> {
        self.0.raw_sections().iter().map(|s| (s.file_id.clone(), s.display_name.clone())).collect()
    }

    fn line_file(&self, file_id: Option<&str>) -> Option<LineFile> {
        let sections = self.0.raw_sections();
        let current = self.0.current_line();
        let section = match file_id {
            Some(id) => sections.iter().find(|s| s.file_id == id)?,
            None => current
                .as_ref()
                .and_then(|c| sections.iter().find(|s| *s.file_id == *c.file_id))
                .or(sections.first())?,
        };
        self.0.line_file_of(section.file_id.clone(), section.display_name.clone(), section.lines.len(), current)
    }

    fn timed_span(&self) -> Option<(usize, usize)> {
        self.0.timed_span()
    }

    fn own_time(&self, row: usize) -> Option<f64> {
        self.0.rows().own_time(row)
    }

    fn selected_row(&self) -> Option<usize> {
        // The model has the selected position; its row is the same entry
        // (the view shows every entry).
        self.0.view.selected_row_pos
    }

    fn first_row_at(&self, at: f64) -> Option<usize> {
        crate::time_histogram::first_row_at(&self.0.query.filter_index.read(&self.0.workspace.view.rows), at, self.0.view_times_ascend())
    }

    fn line_ref_of_entry(&self, row: usize) -> Option<crate::focus::LineRef> {
        self.0.line_ref_of_entry(row)
    }
}

// ---- QueryPort

use crate::ui_model::focus::Origin;

impl QueryPort for AppModel {
    /// The rows changed (loaded, appended, rebuilt): evaluate the Filter on
    /// them, then refresh everything that reads the rows.
    fn apply_filters_and_refresh(&mut self, cx: &mut Cx) {
        self.workspace.refreshes.full += 1;
        self.sync_view_index();
        // The Matches are found again below: a scan under way is stale.
        self.workspace.rows_epoch += 1;
        self.supersede_search_scan();
        self.evaluate_filter_pass(cx);
        self.workspace.applied_rows = self.workspace.view.len();
        self.view.longest_row = crate::ui_model::query::filter::find_longest_row(&self.workspace.view, &self.workspace.parsed_files);
        // A Field Column shows once a row has a value in it.
        self.sync_view_columns();
        // Rows may be new: a selection of them no longer means the same.
        self.view.text_selection = None;
        self.view.selecting = false;
        self.recompute_highlight_paints();
        self.start_paint_scan(cx);
        self.find_matches(false, cx);
        self.refresh_focus();
        self.clamp_selected_row();
        self.refresh_histogram(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// The Filter changed and the rows did not: only the Focus Pane follows.
    fn apply_filter_change(&mut self, cx: &mut Cx) {
        self.workspace.refreshes.filter += 1;
        self.evaluate_filter_pass(cx);
        self.view.text_selection = None;
        self.view.selecting = false;
        self.refresh_focus();
        self.clamp_selected_row();
        self.refresh_histogram(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Rows from `from` on were appended after the last row, and the rows
    /// before them did not change: everything continues where the last pass
    /// stopped.
    fn apply_rows_appended(&mut self, from: usize, cx: &mut Cx) {
        let rows = self.workspace.view.len();
        if from > rows || self.workspace.applied_rows != from || self.query.filter_pass.len() > from {
            return self.apply_filters_and_refresh(cx);
        }
        self.workspace.refreshes.appended += 1;
        let pass_before = self.query.append_filter_pass(&self.workspace.view, &self.workspace.parsed_files, from);
        self.workspace.applied_rows = rows;
        self.view.longest_row = crate::ui_model::query::filter::extend_longest_row(
            &self.workspace.view,
            &self.workspace.parsed_files,
            self.view.longest_row,
            from,
        );
        self.sync_view_columns();
        self.view.text_selection = None;
        self.view.selecting = false;
        if !self.extend_highlight_paints(from) {
            self.recompute_highlight_paints();
            self.start_paint_scan(cx);
        }
        // A scan under way takes the new rows in when it is done.
        if !self.focus.focus.search().pending {
            let matches_before = self.focus.focus.search().total_matches();
            let rows = self.workspace.view.bind(&self.workspace.parsed_files);
            self.focus.focus.search_mut().extend_matches(&rows, from);
            drop(rows);
            self.extend_focus(matches_before, pass_before);
        }
        self.clamp_selected_row();
        self.refresh_histogram(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    fn sync_view_index(&mut self) {
        let space = self.active_space().cloned();
        self.query.sync_view_index(&self.workspace.view, &self.workspace.parsed_files, space.as_ref(), &self.workspace.no_timestamp_files);
    }

    fn rebuild_space_index(&mut self) {
        let space = self.active_space().cloned();
        self.query.rebuild_space_index(&self.workspace.view, &self.workspace.parsed_files, space.as_ref(), &self.workspace.no_timestamp_files);
    }

    /// Select a row of the view and scroll to it.
    fn jump_to_row(&mut self, vis_pos: usize, cx: &mut Cx) {
        if vis_pos < self.workspace.view.len() {
            self.goto_entry(vis_pos, Origin::Jump, cx);
        }
    }

    fn jump_next_match(&mut self, cx: &mut Cx) {
        if self.view.view_mode == ViewMode::Raw {
            self.raw_jump_next(cx);
            return;
        }
        if let Some(entry_ix) = self.focus.focus.search_mut().next_match() {
            self.goto_entry(entry_ix, Origin::Jump, cx);
        }
    }

    fn jump_prev_match(&mut self, cx: &mut Cx) {
        if self.view.view_mode == ViewMode::Raw {
            self.raw_jump_prev(cx);
            return;
        }
        if let Some(entry_ix) = self.focus.focus.search_mut().prev_match() {
            self.goto_entry(entry_ix, Origin::Jump, cx);
        }
    }

    /// The text of the Search field changed, as the user types. The Matches
    /// are found on a worker thread once the typing pauses
    /// (`SEARCH_DEBOUNCE`), and only for the last text.
    fn search_text_changed(&mut self, cx: &mut Cx) {
        if self.view.view_mode == ViewMode::Raw {
            return self.run_search(cx);
        }
        let search = self.focus.focus.search_mut();
        if !search.reparse() && search.parse_error.is_some() {
            // Half typed: the expression before it stays in use.
            cx.notify();
            return;
        }
        if search.matcher.is_none() {
            // Nothing to scan for: the Matches go at once.
            return self.run_search(cx);
        }
        search.pending = true;
        self.supersede_search_scan();
        let generation = self.query.search_generation;
        cx.after(SEARCH_DEBOUNCE, move |m: &mut AppModel, cx| {
            // A pause in the typing: what was typed counts as searched.
            if generation == m.query.search_generation {
                m.record_search_history(cx);
            }
            m.start_search_scan(generation, true, cx);
        })
        .detach();
        cx.notify();
    }

    /// Find the Matches again: here and now when every file of the view is
    /// held in memory, else by a Scan. `jump`: go to the current Match once
    /// they are found.
    fn find_matches(&mut self, jump: bool, cx: &mut Cx) {
        let on_disk = core_search::reads_from_disk(&self.workspace.view, &self.workspace.parsed_files);
        let search = self.focus.focus.search_mut();
        if search.reparse() {
            search.current_match_idx = 0;
        }
        search.pending = false;
        if !on_disk || search.matcher.is_none() {
            self.find_matches_now();
            if jump && let Some(entry_ix) = self.focus.focus.search().current_match_pos() {
                self.goto_entry(entry_ix, Origin::Jump, cx);
            }
            return;
        }
        self.supersede_search_scan();
        let generation = self.query.search_generation;
        self.start_search_scan(generation, jump, cx);
    }

    fn supersede_search_scan(&mut self) {
        self.query.supersede_search_scan(self.focus.focus.search_mut());
    }

    fn record_search_history(&mut self, cx: &mut Cx) {
        let search = self.focus.focus.search().clone();
        let mut history = self.active_project().map(|p| p.search_history.clone());
        if !self.query.record_search_history(&search, history.as_mut()) {
            return;
        }
        if let (Some(history), Some(project)) = (history, self.active_project_mut()) {
            project.search_history = history;
        }
        self.schedule_session_save(cx);
    }

    /// Focus the search field and make sure the active query is surfaced.
    fn activate_search(&mut self, cx: &mut Cx) {
        // The field's text is the tab's query (the shell writes it on each
        // change), so only the bar opens and the field takes the focus.
        self.focus.focus.search_mut().is_open = true;
        cx.emit(Effect::Focus(FieldId::Search));
        cx.notify();
    }

    fn text_highlights(&self) -> &[TextHighlight] {
        self.active_project().map_or(&[], |p| p.text_highlights.as_slice())
    }

    fn highlight_rules(&self) -> &[HighlightRule] {
        self.active_project().map_or(&[], |p| p.highlight_rules.as_slice())
    }

    /// Highlight every place of `text` in `color`.
    fn add_text_highlight(&mut self, text: &str, color: HighlightColor, cx: &mut Cx) {
        let Some(project) = self.active_project_mut() else { return };
        if crate::text_highlight::add_text_highlight(&mut project.text_highlights, text, color.clone()) {
            self.note_recent_color(color);
            // The scratch editors hold their paint; the other views paint as they draw.
            self.update_raw_highlights(cx);
            self.schedule_session_save(cx);
            cx.notify();
        }
    }

    /// Apply a chosen color to what the bar is open for, then close it.
    /// Targets that paint a selection or a Marker belong to the view group
    /// and have no port yet.
    fn apply_bar_color(&mut self, color: HighlightColor, everywhere: bool, cx: &mut Cx) {
        let Some(bar) = self.query.color_bar.take() else { return };
        if bar.paints_selection() && (everywhere || bar.scope == crate::ui_model::query::color::MarkScope::Everywhere) {
            // The text "Everywhere" would highlight: a selection of one Raw line.
            if let ColorTarget::RawMark { pieces, .. } = &bar.target
                && let [(_, range, line)] = pieces.as_slice()
                && let Some(text) = line.get(range.clone()).map(str::to_string).filter(|t| crate::text_highlight::can_highlight(t))
            {
                self.add_text_highlight(&text, color, cx);
                self.view.text_selection = None;
                self.view.raw.list_selection = None;
                cx.notify();
                return;
            }
        }
        match bar.target {
            ColorTarget::RecolorTextHighlight { key, .. } => {
                let Some(project) = self.active_project_mut() else { return };
                if crate::text_highlight::recolor_text_highlight(&mut project.text_highlights, &key, color.clone()) {
                    self.note_recent_color(color);
                    self.update_raw_highlights(cx);
                    self.schedule_session_save(cx);
                }
            }
            ColorTarget::Rule(id) => {
                if let Some(project) = self.active_project_mut() {
                    if let Some(rule) = project.highlight_rules.iter_mut().find(|r| r.id == id) {
                        rule.color = color.clone();
                    }
                    project.recent_colors.push(color);
                }
                self.recompute_highlight_paints();
                self.start_paint_scan(cx);
                self.schedule_session_save(cx);
            }
            ColorTarget::RuleForm => self.query.rule_form_set_color(color),
            ColorTarget::MarkSelection => {
                if self.mark_selection_apply(color) {
                    self.schedule_session_save(cx);
                }
            }
            ColorTarget::RecolorMarker { row, byte } => {
                if self.recolor_marker_under_apply(row, byte, color) == Some(true) {
                    self.schedule_session_save(cx);
                }
            }
            ColorTarget::RawMark { file_id, pieces } => {
                let mut painted = false;
                for (line, range, text) in &pieces {
                    let c = color.clone();
                    painted |= self
                        .with_file_mut(&file_id, |file| file.paint_marker(*line, text, range.clone(), c))
                        .unwrap_or(false);
                }
                if painted {
                    self.note_recent_color(color);
                    self.update_raw_highlights(cx);
                    self.schedule_session_save(cx);
                }
                self.view.raw.list_selection = None;
                cx.emit(Effect::Group(crate::ui_model::GroupEffect::View(crate::ui_model::view::Effect::CollapseRawSelections)));
            }
            ColorTarget::RawRecolor { file_id, line, line_text, byte } => {
                let c = color.clone();
                let changed = self
                    .with_file_mut(&file_id, |file| file.recolor_marker_at(line, &line_text, byte, c))
                    .unwrap_or(false);
                if changed {
                    self.note_recent_color(color);
                    self.update_raw_highlights(cx);
                    self.schedule_session_save(cx);
                }
            }
        }
        cx.notify();
    }

    fn drop_go_to_notice(&mut self) {
        self.query.drop_go_to_notice(&mut self.workspace.notice);
    }

    /// Open the Go to bar in Line mode, or focus it again when it is open.
    fn open_go_to_line(&mut self, cx: &mut Cx) {
        if !self.active_tab_is_log_file() || self.empty_canvas().is_some() {
            return;
        }
        let file = self.go_to_line_file();
        self.query.open_go_to(file);
        cx.emit(Effect::Focus(FieldId::GoTo));
        cx.notify();
    }

    /// Add a Custom Value to the New rule form. Blank or repeated text is
    /// ignored.
    fn rule_form_add_custom(&mut self, text: &str, cx: &mut Cx) -> bool {
        let added = self.query.rule_form_add_custom(text);
        if added {
            cx.notify();
        }
        added
    }
}
