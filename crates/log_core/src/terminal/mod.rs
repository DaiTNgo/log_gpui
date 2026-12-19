//! The Log Terminal of a Terminal Log Space (openspec change
//! `terminal-log-space`): a shell on this computer in a pty, whose commands'
//! output is the log.

pub mod filter;
pub mod history;
pub mod integration;
pub mod keys;
pub mod pty;
pub mod session;
pub mod source;

pub use filter::{FilterEvent, StreamFilter};
pub use integration::{Launch, ShellKind};
pub use session::{Control, DisplayBuf, DisplayCursor, Phase, Terminal, TerminalConfig, TerminalEvent, TerminalState, DISPLAY_CLEAR};
pub use history::{History, Pins};
pub use source::{TerminalLink, TerminalSource};
