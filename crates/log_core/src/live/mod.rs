//! Live reading: a `LineSource` per file sends the lines of a file that is
//! still being written to the app, in the same way for local and remote files.

pub mod backward;
pub mod browser_console;
pub mod buffer;
pub mod command;
pub mod health;
pub mod line_time;
pub mod local;
pub mod remote;
pub mod resume;
pub mod source;
pub mod splitter;
pub(crate) mod supervisor;

pub(crate) use buffer::BreakMark;
pub use browser_console::{BrowserConsoleSource, BrowserFollow, LatestUrl, TabClaims};
pub use command::RemoteCommandSource;
pub use local::LocalFileSource;
pub use remote::RemoteFileSource;
pub use source::{
    BreakKind, LineSource, LOCAL_POLL_INTERVAL, RestartKind, SourceCommand, SourceEvent, SourceHandle,
    SourceStatus, StatusTone, StreamMask, clock_text,
};
