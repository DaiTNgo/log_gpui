//! The Live Globs' runtime state: a watcher per (Server, folder) and what
//! each listing found. Moved from `log_gpui::app::globs` (task 3.7a).

use crate::live::remote::GlobInodes;
use crate::remote::browse::DirEntry;
use crate::remote::glob_watcher::{GlobEvent, WatcherHandle};
use async_channel::{Receiver, Sender};
use std::collections::{HashMap, HashSet};

/// A folder as the watcher last listed it.
#[derive(Clone)]
pub struct StoredListing {
    pub entries: Vec<DirEntry>,
    pub inodes: HashMap<String, u64>,
    pub archives: HashSet<String>,
}

/// Live state of the Live Globs: not remembered when the app closes.
pub struct GlobRuntime {
    pub events: Sender<GlobEvent>,
    pub inbox: Receiver<GlobEvent>,
    /// A watcher per `(server id, folder)`, with the patterns it was given.
    pub watchers: HashMap<(String, String), (WatcherHandle, Vec<String>)>,
    pub pump_started: bool,
    /// The inodes each Live Glob has read, shared with its sources.
    pub inodes: HashMap<String, GlobInodes>,
    /// Live Globs matched against their folder since their space was opened.
    pub reconciled: HashSet<String>,
    /// Matching files each Live Glob did not add because of the limit.
    pub pending: HashMap<String, usize>,
    /// Folders that do not exist (yet).
    pub waiting_folder: HashSet<(String, String)>,
    pub last: HashMap<(String, String), StoredListing>,
    /// Live Globs whose group is collapsed in the sidebar.
    pub collapsed: HashSet<String>,
}

impl GlobRuntime {
    pub fn new() -> Self {
        let (events, inbox) = async_channel::unbounded();
        Self {
            events,
            inbox,
            watchers: HashMap::new(),
            pump_started: false,
            inodes: HashMap::new(),
            reconciled: HashSet::new(),
            pending: HashMap::new(),
            waiting_folder: HashSet::new(),
            last: HashMap::new(),
            collapsed: HashSet::new(),
        }
    }

    /// The inodes of a Live Glob, created on first use.
    pub fn inodes_of(&mut self, glob_id: &str) -> GlobInodes {
        self.inodes.entry(glob_id.to_string()).or_default().clone()
    }
}

impl Default for GlobRuntime {
    fn default() -> Self {
        Self::new()
    }
}

