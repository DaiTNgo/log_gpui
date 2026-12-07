//! Task 3.7: Live, Remote, Remote Picker, Server dialog, Quick Connect, SSH import.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `log_core::ui_model::sources` with the
//! group's task); the group moves this struct with them.

use super::super::*;
use super::{AppModel, Cx};
use log_core::ui_model::sources::HoldInfo;
use crate::workspace::log_space::LogFile;
use std::collections::HashSet;
use std::path::PathBuf;
use log_core::ui_model::ports::*;

pub struct State {
    /// Live reading: sources, Follow and Pause.
    pub live: live::LiveRuntime,
    /// Servers, the SSH hub and their dialogs.
    pub remote: remote::RemoteUi,
    pub server_dialog: Option<server_dialog::ServerDialog>,
}

// ---- SourcesPort (frozen in P0.4; task 3.7 fills in the stubs)

#[allow(unused_variables)]
impl SourcesPort for AppModel {
    /// Task 3.7 replaces this with plain numbers (the GPUI `TopAnchor` holds pixels).
    type TopAnchor = ();

    fn active_space_is_live(&self) -> bool {
        unimplemented!("owned by task 3.7: SourcesPort::active_space_is_live")
    }

    fn is_dormant_tab(&self, index: usize) -> bool {
        unimplemented!("owned by task 3.7: SourcesPort::is_dormant_tab")
    }

    fn drop_unused_remote_caches(&mut self)  {
        unimplemented!("owned by task 3.7: SourcesPort::drop_unused_remote_caches")
    }

    fn delete_copy_of(&mut self, file: &LogFile)  {
        unimplemented!("owned by task 3.7: SourcesPort::delete_copy_of")
    }

    fn release_servers_without_open_tabs(&mut self)  {
        unimplemented!("owned by task 3.7: SourcesPort::release_servers_without_open_tabs")
    }

    fn top_row_anchor(&self) -> Option<Self::TopAnchor> {
        unimplemented!("owned by task 3.7: SourcesPort::top_row_anchor")
    }

    fn restore_top_anchor(&mut self, anchor: Option<Self::TopAnchor>)  {
        unimplemented!("owned by task 3.7: SourcesPort::restore_top_anchor")
    }

    fn hold_info(&self, file_id: &str) -> Option<HoldInfo> {
        unimplemented!("owned by task 3.7: SourcesPort::hold_info")
    }

    fn toggle_follow(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.7: SourcesPort::toggle_follow")
    }

    fn toggle_pause(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.7: SourcesPort::toggle_pause")
    }

    fn request_clear_current_file(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.7: SourcesPort::request_clear_current_file")
    }

    fn open_servers_dialog(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.7: SourcesPort::open_servers_dialog")
    }

    fn copies_root(&self) -> PathBuf {
        unimplemented!("owned by task 3.7: SourcesPort::copies_root")
    }

    fn archive_cache_root(&self) -> PathBuf {
        unimplemented!("owned by task 3.7: SourcesPort::archive_cache_root")
    }

    fn copy_dirs_in_use(&self) -> HashSet<PathBuf> {
        unimplemented!("owned by task 3.7: SourcesPort::copy_dirs_in_use")
    }

    fn archive_dirs_in_use(&self) -> HashSet<PathBuf> {
        unimplemented!("owned by task 3.7: SourcesPort::archive_dirs_in_use")
    }
}
