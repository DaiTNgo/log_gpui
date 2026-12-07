//! Task 3.7: Live, Remote, Remote Picker, Server dialog, Quick Connect, SSH import.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `crate::ui_model::sources` with the
//! group's task); the group moves this struct with them.

use super::{AppModel, Cx};
use crate::ui_model::sources::live::LiveRuntime;
use crate::ui_model::sources::{RemoteUi, ShellDialogs};
use crate::ui_model::sources::HoldInfo;
use crate::workspace::log_space::LogFile;
use std::collections::HashSet;
use crate::workspace::log_space::LogSpaceKind;
use crate::workspace::working_set::TabTarget;
use crate::ui_model::{Effect, GroupEffect};
use crate::ui_model::sources::Effect as SourcesEffect;
use std::path::{Path, PathBuf};
use crate::ui_model::ports::*;

pub struct State {
    /// Live reading: sources, Follow and Pause.
    pub live: LiveRuntime,
    /// Servers, the SSH hub and the data of their dialogs.
    pub remote: RemoteUi,
    /// Which dialogs with native inputs the shell has open (3.7b moves them in).
    pub shell_dialogs: ShellDialogs,
}

impl AppModel {
    /// Follow on or off. On, the view goes to the newest line: Raw View is
    /// told here, the Parsed View's list through `ScrollToNewest`.
    pub fn set_follow(&mut self, on: bool, cx: &mut Cx) {
        self.sources.live.set_follow(on);
        if on {
            match self.view.view_mode {
                crate::workspace::working_set::ViewMode::Parsed => {
                    cx.emit(Effect::Group(GroupEffect::Sources(SourcesEffect::ScrollToNewest)));
                }
                crate::workspace::working_set::ViewMode::Raw => self.view.raw.scroll_to_end = true,
            }
        }
        cx.notify();
    }
}

// ---- SourcesPort (frozen in P0.4; task 3.7 fills in the stubs)

#[allow(unused_variables)]
impl SourcesPort for AppModel {
    type TopAnchor = crate::ui_model::sources::live::TopAnchor;

    fn active_space_is_live(&self) -> bool {
        self.active_space().is_some_and(|s| s.kind == LogSpaceKind::Live)
    }

    fn is_dormant_tab(&self, index: usize) -> bool {
        let Some(project) = self.active_project() else { return false };
        let working_set = &project.working_set;
        let Some(tab) = working_set.tabs().get(index) else { return false };
        if working_set.active_tab_index() == Some(index) || !tab.target.is_log_view() {
            return false;
        }
        let (space_id, only) = match &tab.target {
            TabTarget::LogSpace { space_id } => (space_id, None),
            TabTarget::FileView { space_id, file_id } => (space_id, Some(file_id)),
            TabTarget::InvestigationBoard { .. } => return false,
        };
        let Some(space) = project.log_space(space_id) else { return true };
        let mut files = space.files.iter().filter(|f| only.is_none_or(|id| *id == f.file_id)).peekable();
        files.peek().is_none() || !files.all(|f| self.workspace.warm.contains(&f.file_id))
    }

    fn drop_unused_remote_caches(&mut self)  {
        unimplemented!("owned by task 3.7: SourcesPort::drop_unused_remote_caches")
    }

    fn delete_copy_of(&mut self, file: &LogFile) {
        if let (Some(archive), Some(entry)) = (file.path.as_deref(), file.entry.as_deref()) {
            // `file` left its Log Space already: another one may still hold it.
            let held_elsewhere = self
                .workspace
                .workspace_state
                .projects
                .iter()
                .flat_map(|p| &p.log_spaces)
                .any(|s| s.files.iter().any(|f| f.file_id == file.file_id));
            if !held_elsewhere {
                crate::archive_cache::remove_entry(&self.archive_cache_root(), Path::new(archive), entry);
            }
        }
        if let Some(read) = self.sources.live.copy_reads.remove(&file.file_id) {
            read.ctl.cancel();
        }
        if let Some(dir) = &file.copy {
            let _ = crate::remote::copy::remove(Path::new(dir));
        }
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
        self.sources.live.hold_info(file_id)
    }

    fn toggle_follow(&mut self, cx: &mut Cx) {
        if !self.active_space_is_live() {
            return;
        }
        let on = !self.sources.live.follow;
        self.set_follow(on, cx);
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
        let base = self.sources.remote.picker_state_path.parent().map(Path::to_path_buf).unwrap_or_default();
        crate::remote::copy::root_in(&base)
    }

    fn archive_cache_root(&self) -> PathBuf {
        let base = self.sources.remote.picker_state_path.parent().map(Path::to_path_buf).unwrap_or_default();
        crate::archive_cache::root_in(&base)
    }

    fn copy_dirs_in_use(&self) -> HashSet<PathBuf> {
        let mut dirs = HashSet::new();
        for project in &self.workspace.workspace_state.projects {
            for space in &project.log_spaces {
                for file in &space.files {
                    if let Some(dir) = &file.copy {
                        dirs.insert(PathBuf::from(dir));
                    }
                }
            }
        }
        dirs
    }

    fn archive_dirs_in_use(&self) -> HashSet<PathBuf> {
        let root = self.archive_cache_root();
        let mut dirs = HashSet::new();
        for project in &self.workspace.workspace_state.projects {
            for space in &project.log_spaces {
                for file in space.files.iter().filter(|f| f.entry.is_some()) {
                    if let Some(dir) = file.path.as_deref().and_then(|a| crate::archive_cache::dir_of(&root, Path::new(a)).ok()) {
                        dirs.insert(dir);
                    }
                }
            }
        }
        dirs
    }
}
