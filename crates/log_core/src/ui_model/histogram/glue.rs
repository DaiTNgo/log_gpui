//! The Time Histogram's commands on a model that has a `Cx`: the reading
//! and the scheduling around the decisions of `HistogramModel`.
//!
//! A model plugs in by implementing `HistogramHost`; `refresh` is then
//! `HistogramPort::refresh_histogram`.

use super::model::{AppendStep, CountKey, CountSource, Counted, Counting, HistogramModel, Refresh, ViewFacts};
use crate::time_histogram::NeedsRecount;
use crate::ui_model::cx::Cx;
use std::ops::Range;
use std::time::Instant;

/// What the histogram reads from the model it is part of.
pub trait HistogramHost: Sized + 'static {
    fn histogram_mut(&mut self) -> &mut HistogramModel;

    /// What the open view is, or `None` while it has no histogram (turned
    /// off, a Raw View, no line with a time).
    fn histogram_view(&self) -> Option<ViewFacts>;

    /// `rows_epoch` of the open view now.
    fn rows_epoch(&self) -> u64;

    /// What a count of everything reads; `rebuild` when the classes of the
    /// rows have to be built again.
    fn count_source(&self, rebuild: bool) -> CountSource;

    /// The class of each row of `rows`.
    fn added_classes(&self, rows: Range<usize>) -> Vec<u8>;

    /// Add the rows `from..key.rows` to the columns (`HistogramModel::
    /// add_rows` with the view's times, the Filter result and the Matches
    /// from `from` on).
    fn append_counts(&mut self, key: CountKey, from: usize, added: Vec<u8>, now: Instant) -> Result<(), NeedsRecount>;
}

/// Bring the histogram up to date with the view: grow the axis to the
/// rows' times, add rows appended at the end, or count again on a worker
/// thread. Cheap when nothing changed.
pub fn refresh<H: HistogramHost>(host: &mut H, cx: &mut Cx<H>) {
    let Some(view) = host.histogram_view() else { return };
    let epoch = view.rows_epoch;
    match host.histogram_mut().refresh(&view) {
        Refresh::Idle => {}
        Refresh::Recount(key) => recount(host, key, cx),
        Refresh::Append { counted, key } => append(host, counted, key, epoch, cx),
    }
}

/// Rows were added after those counted: add them to the columns, at most
/// twice a second; count again when one falls outside the axis.
fn append<H: HistogramHost>(host: &mut H, counted: CountKey, key: CountKey, epoch: u64, cx: &mut Cx<H>) {
    let now = cx.now();
    match host.histogram_mut().append_step(&counted, epoch, now) {
        AppendStep::Pending => {}
        AppendStep::Wait(wait) => {
            cx.after(wait, |host: &mut H, cx| {
                host.histogram_mut().waited();
                refresh(host, cx);
                cx.notify();
            })
            .detach();
        }
        AppendStep::Recount => recount(host, key, cx),
        AppendStep::Add { from } => {
            let added = host.added_classes(from..key.rows);
            if host.append_counts(key.clone(), from, added, now).is_err() {
                return recount(host, key, cx);
            }
            cx.notify();
        }
    }
}

/// Count everything again on a worker thread, for `key`.
fn recount<H: HistogramHost>(host: &mut H, key: CountKey, cx: &mut Cx<H>) {
    let epoch = host.rows_epoch();
    let rebuild = host.histogram_mut().needs_classes(&key, epoch);
    let source = host.count_source(rebuild);
    let job = host.histogram_mut().begin_recount(key, epoch, source);
    let Some(job) = job else { return };
    cx.spawn_bg(
        move |_| job.run(),
        move |host: &mut H, cx, done: Counted| counted(host, done, cx),
    )
    .detach();
}

fn counted<H: HistogramHost>(host: &mut H, done: Counted, cx: &mut Cx<H>) {
    let epoch = host.rows_epoch();
    match host.histogram_mut().counted(done, epoch) {
        Counting::Dropped => {}
        Counting::Shown { refresh: again } => {
            if again {
                refresh(host, cx);
            }
            cx.notify();
        }
    }
}
