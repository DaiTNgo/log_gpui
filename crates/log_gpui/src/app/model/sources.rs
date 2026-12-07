//! Task 3.7: Live, Remote, Remote Picker, Server dialog, Quick Connect, SSH import.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `log_core::ui_model::sources` with the
//! group's task); the group moves this struct with them.

use super::super::*;

pub struct State {
    /// Live reading: sources, Follow and Pause.
    pub live: live::LiveRuntime,
    /// Servers, the SSH hub and their dialogs.
    pub remote: remote::RemoteUi,
    pub server_dialog: Option<server_dialog::ServerDialog>,
}
