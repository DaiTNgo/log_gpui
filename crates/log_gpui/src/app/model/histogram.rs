//! Task 3.5: Time Histogram.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `log_core::ui_model::histogram` with the
//! group's task); the group moves this struct with them.

use super::super::*;
use super::{AppModel, Cx};
use log_core::ui_model::ports::*;

pub struct State {
    /// The Time Histogram of the open view: its axis and counts.
    pub histogram: time_histogram::HistogramState,
}

// ---- HistogramPort (frozen in P0.4; task 3.5 fills in the stubs)

#[allow(unused_variables)]
impl HistogramPort for AppModel {
    fn refresh_histogram(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.5: HistogramPort::refresh_histogram")
    }
}
