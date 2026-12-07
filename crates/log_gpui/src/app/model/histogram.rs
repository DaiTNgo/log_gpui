//! Task 3.5: Time Histogram.
//!
//! The state is `log_core::ui_model::histogram::HistogramModel` (wrapped in
//! `time_histogram::HistogramState` with the strip's pixel bounds, which only
//! the GPUI shell has; the join step drops the wrapper). What is here is the
//! model's side: reading the open view for the histogram, the
//! `HistogramHost` that lets core run its refresh on a `Cx`, and its
//! commands. Calls into other groups go through their ports.

use super::super::*;
use super::{AppModel, Cx};
use crate::time_histogram as th;
use crate::view_data::BoundRows;
use crate::workspace::working_set::TabTarget;
use log_core::ui_model::histogram as hm;
use log_core::ui_model::histogram::{CountKey, CountSource, HistogramHost, HistogramModel, IndexTimes, ViewFacts};
use log_core::ui_model::ports::*;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

pub struct State {
    /// The Time Histogram of the open view: its axis and counts.
    pub histogram: time_histogram::HistogramState,
}

impl AppModel {
    /// Whether a line of the open view has a time.
    pub fn histogram_has_timed_lines(&self) -> bool {
        self.query.filter_index.read(&self.workspace.view.rows).timed_lines() > 0
    }

    /// Whether the open view has a Time Histogram (decision 8): it is on,
    /// the view is a Parsed View of log lines, and a line has a time.
    pub fn histogram_shown(&self) -> bool {
        self.workspace.workspace_state.show_histogram
            && self.view.view_mode != crate::workspace::working_set::ViewMode::Raw
            && self.active_tab_is_log_file()
            && self.empty_canvas().is_none()
            && self.histogram_has_timed_lines()
    }

    /// What a refresh needs to know of the open view (the caller checked
    /// that it has a histogram). `target` is the active tab's.
    pub fn histogram_facts(&self, target: Option<TabTarget>) -> ViewFacts {
        let view = &self.workspace.view;
        let span = self.query.filter_index.read(&view.rows).time_span().map(|(first, last)| {
            // A file still read: the axis reaches as far as the part read so
            // far suggests the whole will.
            let reading: Vec<u8> = view.files.iter().filter_map(|f| self.workspace.loads.get(&*f.file_id)).map(|l| l.percent()).collect();
            hm::view_span(first, last, &reading)
        });
        ViewFacts {
            span,
            target,
            rows_epoch: self.workspace.rows_epoch,
            rows: view.len(),
            pass: (!self.query.filter_state.is_empty()).then(|| self.query.filter_pass.key()),
            matches: {
                let list = &self.focus.focus.search().matched_rows;
                (Arc::as_ptr(list) as usize, list.len())
            },
        }
    }

    /// What a count of everything reads.
    pub fn histogram_count_source(&self, rebuild: bool) -> CountSource {
        let view = &self.workspace.view;
        let rebuild_classes: Box<dyn FnOnce() -> Vec<u8> + Send> = if rebuild {
            let files: Vec<Option<Arc<crate::index::file::IndexedFile>>> =
                view.files.iter().map(|f| self.workspace.parsed_files.get(&*f.file_id).and_then(|p| p.indexed.clone())).collect();
            let rows = view.rows.clone();
            Box::new(move || hm::build_classes(&rows, &files))
        } else {
            Box::new(Vec::new)
        };
        CountSource {
            times: Box::new(IndexTimes { index: self.query.filter_index.clone(), rows: view.rows.clone() }),
            rebuild_classes,
            pass: (!self.query.filter_state.is_empty()).then(|| self.query.filter_pass.clone()),
            matches: self.focus.focus.search().matched_rows.clone(),
        }
    }

    /// The class of each row of `range`.
    pub fn histogram_classes_of(rows: &BoundRows<'_>, range: Range<usize>) -> Vec<u8> {
        range.map(|r| th::class_of(rows.level(r), rows.continues(r))).collect()
    }

    /// Add the rows `from..key.rows` to the columns.
    pub fn histogram_append_counts(&mut self, key: CountKey, from: usize, added: Vec<u8>, now: Instant) -> Result<(), th::NeedsRecount> {
        let pass = key.pass.map(|_| self.query.filter_pass.from_row(from));
        let matches = &self.focus.focus.search().matched_rows;
        let matches = &matches[matches.partition_point(|&r| r < from)..];
        let index = self.query.filter_index.read(&self.workspace.view.rows);
        self.histogram.histogram.add_rows(key, from, added, &index, pass, matches, now)
    }

    /// The Time Range as times, when one is set.
    pub fn histogram_time_range(&self) -> hm::TimeRange {
        let range = &self.query.filter_state.time_range;
        range.is_active().then(|| range.bounds(self.query.filter_index.read(&self.workspace.view.rows).anchor_day()))
    }

    // ---- commands (the map's `HistogramModel` commands, on a `Cx`)

    pub fn histogram_set_width(&mut self, width: f32, cx: &mut Cx) {
        if self.histogram.histogram.set_width(width) {
            self.refresh_histogram(cx);
        }
    }

    pub fn histogram_set_visible(&mut self, visible: Range<f64>, cx: &mut Cx) {
        self.histogram.histogram.set_visible(visible);
        self.refresh_histogram(cx);
        cx.notify();
    }

    pub fn histogram_zoom(&mut self, at: f64, factor: f64, cx: &mut Cx) {
        self.histogram.histogram.zoom(at, factor);
        self.refresh_histogram(cx);
        cx.notify();
    }

    pub fn histogram_show_all(&mut self, cx: &mut Cx) {
        if let Some(full) = self.histogram.histogram.axis.as_ref().map(|a| a.full.clone()) {
            self.histogram_set_visible(full, cx);
        }
    }

    pub fn toggle_histogram_collapsed(&mut self, cx: &mut Cx) {
        self.histogram.histogram.toggle_collapsed();
        cx.notify();
    }

    /// Jump to the first row at or after `time` (a column was clicked).
    pub fn histogram_jump_to(&mut self, time: f64, cx: &mut Cx) {
        let ascend = matches!(self.active_target(), Some(TabTarget::LogSpace { .. }));
        let Some(row) = th::first_row_at(&self.query.filter_index.read(&self.workspace.view.rows), time, ascend) else { return };
        self.histogram_jump_to_row(row, cx);
    }

    pub fn histogram_jump_to_untimed(&mut self, cx: &mut Cx) {
        if let Some(row) = self.histogram.histogram.first_untimed() {
            self.histogram_jump_to_row(row, cx);
        }
    }

    fn histogram_jump_to_row(&mut self, row: usize, cx: &mut Cx) {
        if let Some(line) = self.line_ref_of_entry(row) {
            self.set_current_line(line, super::super::focus::Origin::Jump, cx);
        }
    }

    /// Set the Time Range to `from`..`to`, written as the user would type it
    /// and applied as typing it would be (through `QueryPort`).
    pub fn histogram_set_time_range(&mut self, from: f64, to: f64, cx: &mut Cx) {
        let anchor = self.query.filter_index.read(&self.workspace.view.rows).anchor_day();
        let (from, to) = self.histogram.histogram.time_range_texts(from, to, anchor);
        self.histogram_set_time_range_text(&from, &to, cx);
    }

    pub fn histogram_clear_time_range(&mut self, cx: &mut Cx) {
        self.histogram_set_time_range_text("", "", cx);
    }

    fn histogram_set_time_range_text(&mut self, from: &str, to: &str, cx: &mut Cx) {
        // A typed edit waiting for its pause is replaced.
        self.query.time_range_generation += 1;
        self.query.filter_state.set_time_range(from, to);
        // The From/To fields are rewritten by the Filter group (3.4) when it
        // applies the change; `AppView` still sets `filter_ui.inputs_dirty`.
        self.apply_filter_change(cx);
    }

    pub fn histogram_mouse_down(&mut self, at: f64, x: f32, edge_px: f64, cx: &mut Cx) {
        let range = self.histogram_time_range();
        self.histogram.histogram.mouse_down(at, x, edge_px, range);
        cx.notify();
    }

    pub fn histogram_mouse_drag(&mut self, at: f64, x: f32, cx: &mut Cx) {
        let range = self.histogram_time_range();
        self.histogram.histogram.mouse_drag(at, x, range);
        cx.notify();
    }

    pub fn histogram_mouse_up(&mut self, cx: &mut Cx) {
        let active = self.histogram_time_range().is_some();
        match self.histogram.histogram.mouse_up(active) {
            hm::Release::Nothing => {}
            hm::Release::SetRange(from, to) => self.histogram_set_time_range(from, to, cx),
            hm::Release::ClearRange => self.histogram_clear_time_range(cx),
            hm::Release::Jump(start) => self.histogram_jump_to(start, cx),
        }
        cx.notify();
    }
}

// ---- the host core's refresh runs on

impl HistogramHost for AppModel {
    fn histogram_mut(&mut self) -> &mut HistogramModel {
        &mut self.histogram.histogram.model
    }

    fn histogram_view(&self) -> Option<ViewFacts> {
        self.histogram_shown().then(|| self.histogram_facts(self.active_target()))
    }

    fn rows_epoch(&self) -> u64 {
        self.workspace.rows_epoch
    }

    fn count_source(&self, rebuild: bool) -> CountSource {
        self.histogram_count_source(rebuild)
    }

    fn added_classes(&self, rows: Range<usize>) -> Vec<u8> {
        Self::histogram_classes_of(&self.rows(), rows)
    }

    fn append_counts(&mut self, key: CountKey, from: usize, added: Vec<u8>, now: Instant) -> Result<(), th::NeedsRecount> {
        self.histogram_append_counts(key, from, added, now)
    }
}

// ---- HistogramPort

impl HistogramPort for AppModel {
    fn refresh_histogram(&mut self, cx: &mut Cx) {
        hm::refresh(self, cx)
    }
}
