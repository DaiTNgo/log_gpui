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
use crate::workspace::working_set::{TabTarget, ViewMode};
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
    /// A shell reads the live sources itself while a tab is restored
    /// (`Effect::SyncLive`); without one the restore runs through.
    pub shell_syncs_live: bool,
}

impl AppModel {
    /// The Remote Files of a Log Space.
    fn remote_files_of_space(&self, space_id: &str) -> Vec<String> {
        let Some(space) = self.active_project().and_then(|p| p.log_space(space_id)) else {
            return Vec::new();
        };
        space.files.iter().filter(|f| self.sources.live.is_live_remote_file(&f.file_id)).map(|f| f.file_id.clone()).collect()
    }

    /// The file of the selected line, or of the only Remote File of the open
    /// Log Space.
    pub fn current_remote_file(&self) -> Option<String> {
        let selected = match self.view.view_mode {
            ViewMode::Parsed => {
                self.view.selected_row_pos.and_then(|ix| self.rows().file_id(ix).map(str::to_string))
            }
            ViewMode::Raw => self.view.raw.selected.as_ref().map(|(f, _)| f.clone()),
        };
        if let Some(file_id) = selected.filter(|f| self.sources.live.is_live_remote_file(f)) {
            return Some(file_id);
        }
        let space_id = self.active_space()?.id.clone();
        let mut files = self.remote_files_of_space(&space_id);
        (files.len() == 1).then(|| files.remove(0))
    }

    /// How many Markers of a file would go with a Clear.
    fn markers_in_file(&self, file_id: &str) -> usize {
        self.active_project()
            .map(|p| p.log_spaces.iter().filter_map(|s| s.file(file_id)).map(|f| f.markers.len()).max().unwrap_or(0))
            .unwrap_or(0)
    }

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
        AppModel::drop_unused_remote_caches(self)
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
        AppModel::release_servers_without_open_tabs(self)
    }

    /// The row at the top of the Parsed View, as the shell reported it
    /// (`view.top_row_hint`), as a line that survives rows being inserted
    /// above it.
    fn top_row_anchor(&self) -> Option<Self::TopAnchor> {
        if self.view.view_mode != ViewMode::Parsed {
            return None;
        }
        let (row, within, row_height) = self.view.top_row_hint?;
        let line = FocusPort::line_ref_of_entry(self, row)?;
        Some(Self::TopAnchor { line, row, within, row_height })
    }

    /// Scroll so the anchor's line is at the top again, wherever the rows
    /// around it moved. Does nothing while Follow is on or when the line is
    /// gone. There is no `cx` here: the offset waits in `view.top_row_restore`
    /// for the shell to take it.
    fn restore_top_anchor(&mut self, anchor: Option<Self::TopAnchor>)  {
        let Some(anchor) = anchor else { return };
        if self.sources.live.follow {
            return;
        }
        let Some(ix) = FocusPort::entry_of_line_ref(self, &anchor.line) else { return };
        self.view.top_row_restore = Some(anchor.offset_for(ix));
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

    /// Pause or resume every file of the open Log Space together.
    fn toggle_pause(&mut self, cx: &mut Cx)  {
        if !self.active_space_is_live() {
            return;
        }
        let Some(space) = self.active_space().cloned() else { return };
        let pause = !self.sources.live.paused_spaces.contains(&space.id);
        if pause {
            self.sources.live.paused_spaces.insert(space.id.clone());
        } else {
            self.sources.live.paused_spaces.remove(&space.id);
        }
        for file in &space.files {
            if let Some(source) = self.sources.live.sources.get(&file.file_id) {
                source.handle.send(if pause {
                    crate::live::SourceCommand::Pause
                } else {
                    crate::live::SourceCommand::Resume
                });
            }
        }
        for read in self.sources.live.copy_reads.values().filter(|r| r.space_id == space.id) {
            read.ctl.set_paused(pause);
        }
        // Resumed, what waited is indexed; paused or resumed, a Live Glob is
        // matched again: the shell does both.
        cx.emit(Effect::Group(GroupEffect::Sources(SourcesEffect::PauseChanged)));
        cx.notify();
    }

    /// Clear the file of the selected line, or the only one; asks first when
    /// Markers would go.
    fn request_clear_current_file(&mut self, cx: &mut Cx)  {
        let Some(file_id) = self.current_remote_file() else { return };
        let file_ids: Vec<String> = vec![file_id].into_iter().filter(|f| self.sources.live.is_live_remote_file(f)).collect();
        if file_ids.is_empty() {
            return;
        }
        let markers: usize = file_ids.iter().map(|f| self.markers_in_file(f)).sum();
        if markers > 0 {
            self.workspace.confirm = Some(crate::ui_model::ConfirmAction::ClearFiles { file_ids, markers });
            cx.notify();
        } else {
            cx.emit(Effect::Group(GroupEffect::Sources(SourcesEffect::ClearFiles(file_ids))));
        }
    }

    fn open_servers_dialog(&mut self, cx: &mut Cx)  {
        self.settings.is_palette_open = false;
        cx.emit(Effect::Group(GroupEffect::Sources(SourcesEffect::OpenServersDialog)));
        cx.notify();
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
