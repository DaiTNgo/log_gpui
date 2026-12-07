//! Task 3.7: Live, Remote, Remote Picker, Server dialog, Quick Connect, SSH import. The group owns this whole directory.
//!
//! Its `State` is `app::sources::State`. Variants the group needs are added to the
//! enums below, never to the shared ones in `cx.rs` / `text_field.rs`.

pub mod full_read;
pub mod globs;
pub mod live;
pub mod remote_ui;

pub use remote_ui::{DownloadOptions, DownloadState, RemoteUi, ShellDialogs};

/// Text inputs of this group (`FieldId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {}

/// Lists of this group (`ListId::Group`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {}

/// Events out of this group (`Effect::Group`).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// The Parsed View's list scrolls to its last row (Follow on).
    ScrollToNewest,
    /// Clear these Remote Files now (nothing to ask about).
    ClearFiles(Vec<String>),
    /// The Pause of a Log Space changed: the shell lists its Live Globs and
    /// goes on indexing what waited.
    PauseChanged,
    /// Open the dialog of the Servers.
    OpenServersDialog,
    /// The shell reads the live sources of the open Log Space (the tab was
    /// restored up to there), then `restore_session_finish` goes on.
    SyncLive,
}

/// What the UI says about the lines a Remote File holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldInfo {
    pub lines: usize,
    /// A Remote Command.
    pub command: bool,
}

impl HoldInfo {
    /// "120,000 lines held".
    pub fn tooltip(&self) -> String {
        format!("{} lines held", crate::count::format_count(self.lines))
    }
}
