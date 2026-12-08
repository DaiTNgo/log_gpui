//! Reading local files in the background. The logic lives on `AppModel`
//! (`log_core::ui_model::app::loading`); these are the calls the GPUI app
//! makes of it.

use super::AppView;
use crate::index::indexing::IndexOptions;
use crate::model::LogEntry;
use crate::workspace::log_space::{LogFile, StoredMarker};
use gpui::Context;
use log_core::ui_model::workspace::loading as core_loading;
pub use log_core::ui_model::workspace::loading::{FileLoad, Progress, QueuedLoad, TAIL_ROWS};

impl AppView {
    /// Read `file` (a local file read live) in the background, unless it is
    /// read or being read already.
    pub(crate) fn queue_file_load(&mut self, file: &LogFile) {
        self.model.queue_file_load(file);
    }

    /// Whether `file_id` is being read, or waits to be read or unpacked.
    pub(crate) fn is_queued_or_read(&self, file_id: &str) -> bool {
        self.model.is_queued_or_read(file_id)
    }

    /// The Log Format and the Index Options a file is read with.
    pub(crate) fn index_options_for(&mut self, file: &LogFile) -> (Option<String>, IndexOptions) {
        self.model.index_options_for(file)
    }

    /// Read again the files of the open view held through their Line Index
    /// with another Log Format or Detected Fields than they are to be read
    /// with now. Whether there were any.
    pub(crate) fn read_indexed_again_if_stale(&mut self) -> bool {
        self.model.read_indexed_again_if_stale()
    }

    /// Read `file` again from disk, keeping its rows on screen meanwhile.
    pub(crate) fn queue_read_again(&mut self, file: &LogFile) {
        self.model.queue_read_again(file);
    }

    /// Whether a file the open tab shows is still being read.
    pub fn is_reading(&self) -> bool {
        self.model.is_reading()
    }

    /// The files the open tab shows that are being read, with how far.
    pub fn reading(&self) -> Vec<(String, u8)> {
        self.model.reading()
    }

    /// Start reading the files queued.
    pub(crate) fn start_queued_loads(&mut self, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.start_queued_loads(mcx));
    }

    /// The last lines of the open tab's files while they are indexed, by
    /// time, oldest first; their line numbers are not known yet.
    pub fn reading_tail(&self) -> Vec<LogEntry> {
        core_loading::reading_tail(&self.model.workspace.loads, self.model.workspace.view.is_empty(), &self.active_file_ids())
    }

    /// While the open tab shows no rows because its files are being read,
    /// its Filter offers the values of the lines read so far.
    pub fn show_values_read_so_far(&mut self) {
        self.model.show_values_read_so_far();
    }

    /// How far the open tab's files are read while its Filter shows the
    /// values read so far: `None` once they are read.
    pub fn filter_read_so_far(&self) -> Option<u8> {
        core_loading::filter_read_so_far(&self.model.workspace.loads, self.model.workspace.view.is_empty(), &self.active_file_ids())
    }

    /// Keep the Markers of a file that `matches`, drop the others.
    pub(crate) fn keep_markers_that_match(&mut self, file_id: &str, matches: impl Fn(&StoredMarker) -> bool) {
        self.model.keep_markers_that_match(file_id, matches);
    }

    /// Stop reading the files the open tab does not show.
    pub(crate) fn drop_dormant_loads(&mut self) {
        self.model.drop_dormant_loads();
    }
}
