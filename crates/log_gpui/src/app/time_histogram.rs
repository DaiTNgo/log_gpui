//! The GPUI side of the Time Histogram of the open view (openspec change
//! `add-time-histogram`). The state and the decisions are the view-model
//! `log_core::ui_model::histogram::HistogramModel`; what is left here is
//! reading the open view for it, running its counts on GPUI's executors, and
//! handing the strip what to draw.
//!
//! Every path that changes what the histogram counts (rows, Filter, the
//! Matches, the Focus Tab's lines, the axis) ends in `refresh_histogram`.

use super::AppView;
use super::focus::Origin;
use crate::time_histogram::{self as th};
use crate::workspace::working_set::ViewMode;
use gpui::Context;
use log_core::ui_model::histogram as hm;
use log_core::ui_model::histogram::{AppendStep, HistogramModel, Refresh};
use std::cell::Cell;
use std::ops::{Deref, DerefMut, Range};
use std::rc::Rc;
use std::time::Instant;

pub use log_core::ui_model::histogram::HistogramDrag;

/// The Time Histogram of the open view: the view-model, and where the strip
/// was drawn (written while painting; the shell's pixels never enter the
/// model, which only gets the width and fractions).
#[derive(Default)]
pub struct HistogramState {
    pub model: HistogramModel,
    pub bounds: Rc<Cell<gpui::Bounds<gpui::Pixels>>>,
}

impl Deref for HistogramState {
    type Target = HistogramModel;
    fn deref(&self) -> &HistogramModel {
        &self.model
    }
}

impl DerefMut for HistogramState {
    fn deref_mut(&mut self) -> &mut HistogramModel {
        &mut self.model
    }
}

impl AppView {
    /// Whether the open view has a Time Histogram (decision 8): it is on,
    /// the view is a Parsed View of log lines, and a line has a time.
    pub fn histogram_shown(&self) -> bool {
        self.model.workspace.workspace_state.show_histogram
            && self.model.view.view_mode != ViewMode::Raw
            && self.active_tab_is_log_file()
            && self.empty_canvas().is_none()
            && self.model.histogram_has_timed_lines()
    }

    /// Bring the histogram up to date with the view: grow the axis to the
    /// rows' times, add rows appended at the end, or count again on a
    /// worker thread. Cheap when nothing changed.
    pub fn refresh_histogram(&mut self, cx: &mut Context<Self>) {
        if !self.histogram_shown() {
            return;
        }
        let facts = self.model.histogram_facts(self.active_target());
        let epoch = facts.rows_epoch;
        match self.model.histogram.histogram.refresh(&facts) {
            Refresh::Idle => {}
            Refresh::Recount(key) => self.schedule_histogram_recount(key, cx),
            Refresh::Append { counted, key } => self.histogram_append(counted, key, epoch, cx),
        }
    }

    /// Rows were added after those counted (`counted`): add them to the
    /// columns, at most twice a second; count again when one falls outside
    /// the axis.
    fn histogram_append(&mut self, counted: hm::CountKey, key: hm::CountKey, epoch: u64, cx: &mut Context<Self>) {
        let now = Instant::now();
        match self.model.histogram.histogram.append_step(&counted, epoch, now) {
            AppendStep::Pending => {}
            AppendStep::Wait(wait) => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    this.update(cx, |this, cx| {
                        this.model.histogram.histogram.waited();
                        this.refresh_histogram(cx);
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
            AppendStep::Recount => self.schedule_histogram_recount(key, cx),
            AppendStep::Add { from } => {
                let added = {
                    let rows = self.rows();
                    (from..key.rows).map(|r| th::class_of(rows.level(r), rows.continues(r))).collect()
                };
                if self.model.histogram_append_counts(key.clone(), from, added, now).is_err() {
                    return self.schedule_histogram_recount(key, cx);
                }
                cx.notify();
            }
        }
    }

    /// Count everything again on a worker thread, for `key`. A count asked
    /// for after it makes its result stale.
    fn schedule_histogram_recount(&mut self, key: hm::CountKey, cx: &mut Context<Self>) {
        let epoch = self.model.workspace.rows_epoch;
        let rebuild = self.model.histogram.histogram.needs_classes(&key, epoch);
        let source = self.model.histogram_count_source(rebuild);
        let Some(job) = self.model.histogram.histogram.begin_recount(key, epoch, source) else { return };
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { job.run() }).await;
            this.update(cx, |this, cx| this.histogram_counted(done, cx)).ok();
        })
        .detach();
    }

    /// A count is done.
    fn histogram_counted(&mut self, done: hm::Counted, cx: &mut Context<Self>) {
        match self.model.histogram.histogram.counted(done, self.model.workspace.rows_epoch) {
            hm::Counting::Dropped => {}
            hm::Counting::Shown { refresh } => {
                if refresh {
                    self.refresh_histogram(cx);
                }
                cx.notify();
            }
        }
    }

    /// What the strip draws on: the axis, the counts and what lies over
    /// them; `sink` receives where its axis is drawn.
    fn strip_props(
        &self,
        colors: crate::ui::canvas::CanvasColors,
        sink: Rc<Cell<gpui::Bounds<gpui::Pixels>>>,
        cx: &mut Context<Self>,
    ) -> Option<crate::ui::time_histogram::StripProps> {
        let h = &self.model.histogram.histogram;
        Some(crate::ui::time_histogram::StripProps {
            view: cx.entity(),
            axis: h.axis.clone()?,
            buckets: h.shown.clone(),
            time_range: self.histogram_time_range(),
            drag_range: h.drag_preview(),
            indexed_to: h.indexed_to,
            colors,
            bounds_sink: sink,
        })
    }

    /// The histogram strip of the view, when it has one.
    pub fn render_time_histogram(
        &self,
        colors: crate::ui::canvas::CanvasColors,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.histogram_shown() {
            return None;
        }
        let props = crate::ui::time_histogram::HistogramProps {
            strip: self.strip_props(colors, self.model.histogram.histogram.bounds.clone(), cx)?,
            collapsed: self.model.histogram.histogram.collapsed,
        };
        Some(crate::ui::time_histogram::render(props, cx))
    }

    /// The rows in sight in the list, as the span of their times: the frame
    /// of the part shown. Their times may go back (a File View): the
    /// earliest and latest of them.
    pub fn histogram_in_sight(&self) -> Option<Range<f64>> {
        let row_height = self.text_scale().row_height();
        let height = f32::from(self.canvas_bounds.get().size.height);
        let in_sight = if height > 0.0 { (height / row_height).ceil() as usize } else { 0 };
        let top = self.scroll_handle.0.borrow().base_handle.logical_scroll_top().0;
        let index = self.model.query.filter_index.read(&self.model.workspace.view.rows);
        let end = (top + in_sight.max(1)).min(index.len());
        if top > end {
            return None;
        }
        th::span_of((top..end).map(|row| index.ts(row)))
    }

    /// The strip was drawn `width` pixels wide: the step follows the width.
    pub fn histogram_set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.model.histogram.histogram.set_width(width) {
            self.refresh_histogram(cx);
        }
    }

    /// Show the part of the axis from `visible` (zoom); nothing else changes.
    pub fn histogram_set_visible(&mut self, visible: Range<f64>, cx: &mut Context<Self>) {
        self.model.histogram.histogram.set_visible(visible);
        self.refresh_histogram(cx);
        cx.notify();
    }

    /// Zoom by `factor` around the time `at` (⌘ + scroll).
    pub fn histogram_zoom(&mut self, at: f64, factor: f64, cx: &mut Context<Self>) {
        self.model.histogram.histogram.zoom(at, factor);
        self.refresh_histogram(cx);
        cx.notify();
    }

    /// "Show all": the whole axis.
    pub fn histogram_show_all(&mut self, cx: &mut Context<Self>) {
        if let Some(full) = self.model.histogram.histogram.axis.as_ref().map(|a| a.full.clone()) {
            self.histogram_set_visible(full, cx);
        }
    }

    /// Fold the strip, or open it again.
    pub fn toggle_histogram_collapsed(&mut self, cx: &mut Context<Self>) {
        self.model.histogram.histogram.toggle_collapsed();
        cx.notify();
    }

    /// The Time Range as times, when one is set.
    pub fn histogram_time_range(&self) -> hm::TimeRange {
        self.model.histogram_time_range()
    }

    /// Jump to the first row at or after `time`: a column was clicked. The
    /// Filter and the Focus Pane stay as they are.
    pub fn histogram_jump_to(&mut self, time: f64, cx: &mut Context<Self>) {
        let Some(row) = th::first_row_at(&self.model.query.filter_index.read(&self.model.workspace.view.rows), time, self.view_times_ascend()) else { return };
        self.histogram_jump_to_row(row, cx);
    }

    /// Jump to the first line with no time (the label in the corner).
    pub fn histogram_jump_to_untimed(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.model.histogram.histogram.first_untimed() {
            self.histogram_jump_to_row(row, cx);
        }
    }

    fn histogram_jump_to_row(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(line) = self.line_ref_of_entry(row) {
            self.set_current_line(line, Origin::Jump, cx);
        }
    }

    /// Set the Time Range to `from`..`to` from the histogram: written in the
    /// From and To fields as the user would type it, then applied as typing
    /// it would be.
    pub fn histogram_set_time_range(&mut self, from: f64, to: f64, cx: &mut Context<Self>) {
        let anchor = self.model.query.filter_index.read(&self.model.workspace.view.rows).anchor_day();
        let (from, to) = self.model.histogram.histogram.time_range_texts(from, to, anchor);
        self.set_time_range_text(&from, &to, cx);
    }

    /// Clear the Time Range (a click outside it on the histogram).
    pub fn histogram_clear_time_range(&mut self, cx: &mut Context<Self>) {
        self.set_time_range_text("", "", cx);
    }

    fn set_time_range_text(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        // A typed edit waiting for its pause is replaced.
        self.model.query.time_range_generation += 1;
        self.model.query.filter_state.set_time_range(from, to);
        self.filter_ui.inputs_dirty = true;
        self.apply_filter_change(cx);
    }

    /// The mouse went down on the histogram at time `at`, `x` pixels from
    /// its left.
    pub fn histogram_mouse_down(&mut self, at: f64, x: f32, edge_px: f64, cx: &mut Context<Self>) {
        let range = self.histogram_time_range();
        self.model.histogram.histogram.mouse_down(at, x, edge_px, range);
        cx.notify();
    }

    /// The mouse moved to time `at` (`x` pixels from the left) while down.
    pub fn histogram_mouse_drag(&mut self, at: f64, x: f32, cx: &mut Context<Self>) {
        let range = self.histogram_time_range();
        self.model.histogram.histogram.mouse_drag(at, x, range);
        cx.notify();
    }

    /// The mouse went up: a drag sets the Time Range once; a click jumps to
    /// its column, or clears the Time Range when outside it.
    pub fn histogram_mouse_up(&mut self, cx: &mut Context<Self>) {
        let active = self.histogram_time_range().is_some();
        match self.model.histogram.histogram.mouse_up(active) {
            hm::Release::Nothing => {}
            hm::Release::SetRange(from, to) => self.histogram_set_time_range(from, to, cx),
            hm::Release::ClearRange => self.histogram_clear_time_range(cx),
            hm::Release::Jump(start) => self.histogram_jump_to(start, cx),
        }
        cx.notify();
    }

    /// The Time Range a drag makes, on whole columns: none for a click.
    pub fn histogram_drag_range(&self, drag: HistogramDrag) -> Option<(f64, f64)> {
        self.model.histogram.histogram.drag_range(drag)
    }
}
