//! Open in full: the request, and a Remote Copy being read. Moved from
//! `log_gpui::app::full_read` (task 3.7a).

use crate::remote::full_read::{GenerationPlan, ReadControl, ReadEvent};
use async_channel::Receiver;
use std::path::PathBuf;
use std::sync::Arc;

/// Where the Remote Copy goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// A new Static Log Space with this name.
    NewSpace(String),
    /// A Static Log Space that exists.
    Existing(String),
}

/// What the Open in full dialog asks for, for one Remote File.
#[derive(Debug, Clone)]
pub struct FullReadRequest {
    pub server_id: String,
    pub server_name: String,
    pub path: String,
    /// Oldest Generation first.
    pub generations: Vec<GenerationPlan>,
    pub start: Option<f64>,
    pub to: Option<f64>,
    pub start_text: Option<String>,
    pub to_text: Option<String>,
    pub destination: Destination,
    /// The Full Read Limit of this read.
    pub limit_lines: usize,
    /// Reload: the file whose copy this read replaces when it ends.
    pub replace: Option<String>,
}

/// A Remote Copy being read.
pub struct CopyRead {
    pub rx: Receiver<ReadEvent>,
    pub ctl: Arc<ReadControl>,
    /// The Static Log Space that holds the file.
    pub space_id: String,
    pub progress: Option<(String, u64, u64)>,
    /// The folder this read writes.
    pub dir: PathBuf,
    /// The Server it reads from.
    pub server_id: String,
    /// Reload: the folder of the copy this read replaces.
    pub replaces: Option<PathBuf>,
    /// The first line numbers could not be counted.
    pub numbers_unavailable: bool,
    /// Where reading the Generation of this file started in.
    pub finished: bool,
    /// The copy as read so far, through its Line Index.
    pub file: Option<crate::live::copy_file::CopyFile>,
}

impl CopyRead {
    /// "Reading web1:/app/app.log.2.gz 45% (17 MB / 38 MB)".
    pub fn progress_text(&self, name: &str) -> String {
        let size = crate::live::buffer::size_text;
        match &self.progress {
            Some((what, done, total)) if *total > 0 => {
                format!("Reading {name} — {what} {}% ({} / {})", done.min(total) * 100 / total, size(*done), size(*total))
            }
            _ => format!("Reading {name}"),
        }
    }
}

