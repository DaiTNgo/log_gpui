//! The Log Terminal of a Terminal Log Space (openspec change
//! `terminal-log-space`): a shell on this computer in a pty, whose commands'
//! output is the log.

pub mod filter;
pub mod integration;
pub mod pty;
pub mod session;

pub use filter::{FilterEvent, StreamFilter};
pub use integration::{Launch, ShellKind};
pub use session::{Control, Phase, Terminal, TerminalConfig, TerminalEvent, TerminalState};
