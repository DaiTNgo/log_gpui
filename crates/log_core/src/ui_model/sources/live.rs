//! Live state of the app (`LiveRuntime`): sources, Follow, Pause, the
//! Live Window and what each file has read. Moved from `log_gpui::app::live`
//! (task 3.7a); the commands that drive it stay with the model.

use crate::live::{SourceEvent, SourceHandle, SourceStatus};
use crate::focus::LineRef;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// How long the app gathers new lines before applying them.
pub const LIVE_BATCH_INTERVAL: Duration = Duration::from_millis(100);

/// How long one pump spends applying lines before it leaves the rest for the
/// next one, so a burst of lines never holds up a frame.
pub const PUMP_BUDGET: Duration = Duration::from_millis(8);

/// The most lines of one file one pump takes: a bigger `Append` is cut.
pub const LINES_PER_FILE_PER_PUMP: usize = 8_000;


/// Default Live Window: the newest lines kept for each Remote File.
pub const DEFAULT_LIVE_WINDOW: usize = 1_000_000;

/// The most lines one Open in full reads by default (the Full Read Limit, a
/// setting).
pub const FULL_READ_LIMIT: usize = 2_000_000;

/// A running source and what it last said.
pub struct LiveSourceState {
    pub handle: SourceHandle,
    /// Which source this is: a file whose source was replaced (edited, read
    /// again) has a new number. `pump_live` drains only the sources it holds,
    /// each through its own channel, so a late event of a closed source never
    /// reaches the file's new lines.
    pub seq: u64,
    pub status: SourceStatus,
    /// Name shown for the file in the status bar list.
    pub name: String,
    /// Whether the file is on a Server (Live Window applies).
    pub remote: bool,
    /// Whether it is a Remote Command (its output cannot be read again).
    pub command: bool,
    /// Where a remote source's real line numbers could not be counted.
    pub numbers_unavailable: bool,
    /// Reconnects or Runs, last error and last line: shown in Connection
    /// Details only, and not remembered.
    pub health: crate::live::SourceHealth,
}

/// Live state of the app: not remembered when the app closes.
pub struct LiveRuntime {
    pub sources: HashMap<String, LiveSourceState>,
    /// Log Spaces whose files are not read for now.
    pub paused_spaces: HashSet<String>,
    /// The view scrolls to the newest line.
    pub follow: bool,
    /// Lines that arrived while Follow was off.
    pub unseen: usize,
    /// Live Window: newest lines kept per Remote File.
    pub window: usize,
    /// Most lines one Open in full reads.
    pub full_read_limit: usize,
    /// Most files one Live Glob reads at once.
    pub glob_limit: usize,
    /// Seconds between two checks of a Live Glob's folder.
    pub glob_interval: u64,
    /// The number the next source gets (`LiveSourceState::seq`).
    pub next_source_seq: u64,
    /// A Remote Command that was edited onto another Server: the Server it
    /// left, whose connection closes when its old Run has ended.
    pub release_after_replace: HashMap<String, String>,
    /// The next Rotated File each file could load above its lines.
    pub earlier: HashMap<String, crate::live::source::EarlierFile>,
    /// Long reads under way, by file.
    pub progress: HashMap<String, crate::live::source::ReadProgress>,
    /// Remote Copies being read, by file.
    pub copy_reads: HashMap<String, super::full_read::CopyRead>,
    /// The Live Globs' watchers and what they found.
    pub globs: super::globs::GlobRuntime,
    pub pump_started: bool,
    /// Events taken from a source that did not fit one pump, per file, in
    /// order, to be applied before what the source sends next.
    pub backlog: HashMap<String, std::collections::VecDeque<SourceEvent>>,
    /// Where the next pump starts among the files, so every file gets turns.
    pub pump_cursor: usize,
    /// When the files of an open Static Log Space were last looked at.
    pub static_watched: Option<std::time::Instant>,
    /// Files of the open Static Log Space that are no longer on disk: their
    /// lines stay, read through the handle still open, until a file is at
    /// the path again.
    pub static_gone: HashSet<String>,
    /// Local files of a Live Log Space deleted from disk: when a file is at
    /// the path again, its lines are a new Generation below a Break
    /// "replaced".
    pub local_deleted: HashSet<String>,
    /// Where a Remote File restored from its cache reads on from, until its
    /// source starts.
    pub resume_from: HashMap<String, crate::live::remote::ResumeFrom>,
    /// Remote Files and Remote Commands read through their Remote Cache.
    pub cached: HashMap<String, crate::live::cached::CachedFile>,
    /// Files whose Remote Cache could not be written: read no further while
    /// their cache is open (what their source still sends is dropped).
    pub cache_failed: HashSet<String>,
    /// The last lines a Remote Command's cache kept, until its source
    /// starts and runs it again below them.
    pub previous_run: HashMap<String, Vec<(crate::model::Stream, String)>>,
    /// Local files that grew by more than one batch: indexed on soon
    /// (task 9.1), and whether that is scheduled.
    pub index_more: HashSet<String>,
    pub index_more_scheduled: bool,
    /// The Break above the first line of a local file read again from its
    /// start (it was cut, or written over), until it is read.
    pub first_marks: HashMap<String, std::sync::Arc<crate::live::BreakMark>>,
    /// The handles the local files read through their Line Index may hold
    /// open: each Generation of a file kept readable holds one.
    pub handle_budget: std::sync::Arc<crate::index::HandleBudget>,
    /// Batches applied since the allocator's cache was last given back.
    pub batches_since_release: usize,
}

impl LiveRuntime {
    pub fn new() -> Self {
        Self {
            sources: HashMap::new(),
            paused_spaces: HashSet::new(),
            follow: true,
            unseen: 0,
            window: DEFAULT_LIVE_WINDOW,
            full_read_limit: FULL_READ_LIMIT,
            glob_limit: 50,
            glob_interval: 5,
            next_source_seq: 0,
            release_after_replace: HashMap::new(),
            earlier: HashMap::new(),
            progress: HashMap::new(),
            copy_reads: HashMap::new(),
            globs: super::globs::GlobRuntime::new(),
            pump_started: false,
            backlog: HashMap::new(),
            pump_cursor: 0,
            static_watched: None,
            static_gone: HashSet::new(),
            local_deleted: HashSet::new(),
            resume_from: HashMap::new(),
            cached: HashMap::new(),
            cache_failed: HashSet::new(),
            previous_run: HashMap::new(),
            index_more: HashSet::new(),
            index_more_scheduled: false,
            first_marks: HashMap::new(),
            handle_budget: crate::index::HandleBudget::shared(),
            batches_since_release: 0,
        }
    }
}

impl Default for LiveRuntime {
    fn default() -> Self {
        Self::new()
    }
}


/// The row at the top of the view before rows moved, in plain numbers (the
/// GPUI app measured it in pixels).
#[derive(Debug, Clone, PartialEq)]
pub struct TopAnchor {
    pub line: LineRef,
    /// Its position in the rows.
    pub row: usize,
    /// How far the view is scrolled into the row.
    pub within: f32,
    pub row_height: f32,
}

impl TopAnchor {
    /// The scroll offset from the top that puts the anchor's line, now at
    /// row `row`, where it was.
    pub fn offset_for(&self, row: usize) -> f32 {
        self.row_height * row as f32 + self.within
    }
}

impl LiveRuntime {
    /// Start tracking a source for `file_id` (the file's old source, and the
    /// events it left behind, are dropped). Its number is returned.
    pub fn attach_source(&mut self, file_id: &str, name: &str, handle: SourceHandle, remote: bool, command: bool) -> u64 {
        self.next_source_seq += 1;
        let seq = self.next_source_seq;
        self.backlog.remove(file_id);
        self.sources.insert(
            file_id.to_string(),
            LiveSourceState {
                handle,
                seq,
                status: SourceStatus::Connecting,
                name: name.to_string(),
                remote,
                command,
                numbers_unavailable: false,
                health: Default::default(),
            },
        );
        seq
    }

    /// Whether the file has a source on a Server.
    pub fn is_live_remote_file(&self, file_id: &str) -> bool {
        self.sources.get(file_id).is_some_and(|s| s.remote)
    }

    /// What the file holds, for tooltips and the buttons: `None` for a local
    /// file (read whole from disk: no Live Window, no Clear) and for a
    /// remote one not read through its Remote Cache.
    pub fn hold_info(&self, file_id: &str) -> Option<super::HoldInfo> {
        if !self.is_live_remote_file(file_id) {
            return None;
        }
        let cached = self.cached.get(file_id)?;
        let command = self.sources.get(file_id).is_some_and(|s| s.command);
        Some(super::HoldInfo { lines: cached.len(), command })
    }

    /// The words on the Follow and Pause controls: "Following" or "Follow",
    /// "Resume" while the open Log Space is paused or "Pause".
    pub fn control_labels(&self, paused: bool) -> (String, String) {
        let follow = if self.follow { "Following" } else { "Follow" };
        let pause = if paused { "Resume" } else { "Pause" };
        (follow.into(), pause.into())
    }

    /// Follow on or off; on forgets the lines that arrived unseen. The view
    /// then scrolls to the newest line (the caller's part).
    pub fn set_follow(&mut self, on: bool) {
        self.follow = on;
        if on {
            self.unseen = 0;
        }
    }
}
