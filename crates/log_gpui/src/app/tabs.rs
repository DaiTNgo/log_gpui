//! Working-set tabs and per-tab session persist/restore. The logic lives on
//! `AppModel` (`log_core::ui_model::app::tabs`); these are the calls the GPUI
//! app makes of it, and what a tab needs of the shell (the live sources of
//! the space, the clipboard, Finder).

use super::AppView;
use crate::space_view::EmptyCanvas;
use crate::workspace::log_space::{LogFile, LogSpace};
use crate::workspace::project::Project;
use crate::workspace::working_set::{CloseScope, TabTarget, WorkingSet};
use gpui::Context;
use log_core::ui_model::ports::OpenViewPort as _;

pub(crate) use log_core::ui_model::app::tabs::OpenView;

impl AppView {
    /// What the canvas shows instead of rows, or `None` when it shows rows:
    /// nothing open, a Log Space with no files, or a view whose every Source
    /// File failed to load.
    pub fn empty_canvas(&self) -> Option<EmptyCanvas> {
        self.model.empty_canvas()
    }

    /// Whether the focused tab shows log lines (gates the context sidebar).
    pub(crate) fn active_tab_is_log_file(&self) -> bool {
        self.model.active_tab_is_log_file()
    }

    pub(crate) fn active_target(&self) -> Option<TabTarget> {
        self.model.active_target()
    }

    pub(crate) fn active_project(&self) -> Option<&Project> {
        self.model.active_project()
    }

    pub(crate) fn active_project_mut(&mut self) -> Option<&mut Project> {
        self.model.active_project_mut()
    }

    /// The Log Space the focused tab views.
    pub(crate) fn active_space(&self) -> Option<&LogSpace> {
        self.model.active_space()
    }

    /// Persist the live editor state into the active tab's session so no
    /// context is lost when switching or closing tabs.
    pub(crate) fn persist_active_session(&mut self) {
        self.model.persist_active_session();
    }

    pub(crate) fn ensure_scratch_loaded(&mut self, file: &LogFile) {
        self.model.ensure_scratch_loaded(file);
    }

    pub(crate) fn ensure_live_file_loaded(&mut self, file: &LogFile) {
        self.model.ensure_live_file_loaded(file);
    }

    pub(crate) fn ensure_remote_file_loaded(&mut self, file_id: &str, name: &str, is_command: bool) {
        self.model.ensure_remote_file_loaded(file_id, name, is_command);
    }

    /// Put freshly built rows into the live fields, keeping the Filter, the
    /// Focus Tabs and every other setting of the open view.
    pub(crate) fn install_live_rows(&mut self, open: OpenView) {
        self.model.install_live_rows(open);
    }

    /// The rows of the open view.
    pub fn rows(&self) -> crate::view_data::BoundRows<'_> {
        self.model.rows()
    }

    /// Rows the canvas drew as placeholders: the lines of their files are
    /// read on a worker thread, a block of `READ_AROUND` at a time, and the
    /// canvas is drawn again once one was read. A block already being read
    /// is not asked for again.
    pub(crate) fn read_rows_soon(&mut self, rows: Vec<usize>, cx: &mut Context<Self>) {
        let wanted = self.model.plan_read_rows(rows);
        if wanted.is_empty() {
            return;
        }
        let read = cx.background_executor().spawn(async move {
            let mut found = false;
            for (file, pos, _) in &wanted {
                found |= file.entry(*pos).is_some();
            }
            (found, wanted.into_iter().map(|(_, _, key)| key).collect::<Vec<_>>())
        });
        cx.spawn(async move |this, cx| {
            let (found, keys) = read.await;
            this.update(cx, |this, cx| {
                this.model.finish_read_rows(keys);
                // Nothing read (the file has fewer lines now): drawing again
                // would only ask again.
                if found {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The rows of the open view with what the view adds to them, copied.
    #[doc(hidden)]
    pub fn rows_snapshot(&self) -> Vec<crate::model::LogEntry> {
        self.model.rows_snapshot()
    }

    /// Load every file of the Log Space into the cache and re-parse the
    /// scratch files edited since they were parsed.
    pub(crate) fn ensure_space_loaded(&mut self, space: &LogSpace) {
        self.model.ensure_space_loaded(space);
    }

    /// `ensure_space_loaded` for the file `only` of the space, or every file.
    pub(crate) fn ensure_files_loaded(&mut self, space: &LogSpace, only: Option<&str>) {
        self.model.ensure_files_loaded(space, only);
    }

    /// Build the rows of a tab's view, with the Filter and Focus Tabs it keeps.
    pub(crate) fn build_view_for(&mut self, target: &TabTarget) -> Option<OpenView> {
        self.model.build_view_for(target)
    }

    /// Restore the active tab's independent session and entries into the live
    /// editor fields and recompute the visible stream. The model restores the
    /// tab, the shell reads the live sources in the middle of it (`SyncLive`).
    pub(crate) fn restore_active_session(&mut self, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.restore_active_session(mcx));
    }

    /// Core switching primitive: persist out, apply a WorkingSet mutation, then
    /// restore the newly focused tab's session + entries.
    pub(crate) fn do_switch<'a>(&'a mut self, op: impl FnOnce(&mut WorkingSet) + 'a, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.do_switch(op, mcx));
    }

    pub fn switch_to_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.switch_to_tab(index, mcx));
    }

    pub fn next_tab(&mut self, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.next_tab(mcx));
    }

    pub fn prev_tab(&mut self, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.prev_tab(mcx));
    }

    pub fn select_tab_number(&mut self, number: usize, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.select_tab_number(number, mcx));
    }

    pub fn close_tab_at(&mut self, index: usize, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.close_tab_at(index, mcx));
    }

    /// Close the active tab, unless it is a Pinned Tab.
    pub fn close_active_tab(&mut self, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.close_active_tab(mcx));
    }

    /// Close the unpinned tabs `scope` reaches from the tab at `index`.
    pub fn close_scope_at(&mut self, scope: CloseScope, index: usize, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.close_scope_at(scope, index, mcx));
    }

    /// Pin or unpin the tab at `index`; the active tab stays the same tab.
    pub fn set_tab_pinned(&mut self, index: usize, pinned: bool, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.set_tab_pinned(index, pinned, mcx));
    }

    /// The file a File View tab shows.
    fn tab_file(&self, index: usize) -> Option<LogFile> {
        let proj = self.active_project()?;
        let TabTarget::FileView { space_id, file_id } = &proj.working_set.tabs().get(index)?.target else {
            return None;
        };
        proj.log_space(space_id)?.file(file_id).cloned()
    }

    /// Where a File View tab's file lives, as text for the clipboard: its path
    /// on disk, or `user@host:path` for a Remote File. `relative` shortens a
    /// path under the home folder to `~/…`.
    pub fn tab_file_path(&self, index: usize, relative: bool) -> Option<String> {
        let file = self.tab_file(index)?;
        if let Some(remote) = &file.remote {
            let path = remote.path()?;
            let server = self.model.sources.remote.servers.get(&remote.server_id)?;
            return Some(format!("{}@{}:{path}", server.user, server.host));
        }
        let path = file.path?;
        if relative {
            if let Some(rest) = crate::workspace::session::home_dir()
                .and_then(|h| std::path::Path::new(&path).strip_prefix(h).ok().map(|r| r.display().to_string()))
            {
                return Some(format!("~/{rest}"));
            }
        }
        Some(path)
    }

    /// Whether the tab's file is on this computer, so Finder can show it.
    pub fn tab_file_is_local(&self, index: usize) -> bool {
        self.tab_file(index).is_some_and(|f| f.remote.is_none() && f.path.is_some())
    }

    pub fn copy_tab_path(&mut self, index: usize, relative: bool, cx: &mut Context<Self>) {
        if let Some(text) = self.tab_file_path(index, relative) {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
    }

    pub fn reveal_tab_file(&mut self, index: usize) {
        if let Some(path) = self.tab_file(index).filter(|f| f.remote.is_none()).and_then(|f| f.path) {
            self.reveal_in_file_manager(&path);
        }
    }

    /// Show the tab's Log Space in the left sidebar, open and expanded.
    pub fn reveal_tab_in_sidebar(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(space_id) = self
            .active_project()
            .and_then(|p| p.working_set.tabs().get(index))
            .and_then(|t| t.target.space_id().map(str::to_string))
        else {
            return;
        };
        self.model.workspace.sidebar_state.visible = true;
        self.model.workspace.expanded_spaces.insert(space_id);
        cx.notify();
    }

    /// Open a Log Space in a tab, or focus its tab when it is already open.
    pub fn open_log_space_tab(&mut self, space_id: &str, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.open_log_space_tab(space_id, mcx));
    }

    /// Open one file of a Log Space on its own, or focus its tab.
    pub fn open_file_view_tab(&mut self, space_id: &str, file_id: &str, cx: &mut Context<Self>) {
        self.run_model(cx, |m, mcx| m.open_file_view_tab(space_id, file_id, mcx));
    }

    /// Open a Log Space of another project: switch to that project first.
    pub fn open_space_in_project(&mut self, project_id: &str, space_id: &str, cx: &mut Context<Self>) {
        if self.active_project().map(|p| p.id.as_str()) != Some(project_id) {
            self.switch_project_to(project_id, cx);
        }
        self.open_log_space_tab(space_id, cx);
    }

    /// Open a file of a Log Space of another project.
    pub fn open_file_in_project(
        &mut self,
        project_id: &str,
        space_id: &str,
        file_id: &str,
        cx: &mut Context<Self>,
    ) {
        if self.active_project().map(|p| p.id.as_str()) != Some(project_id) {
            self.switch_project_to(project_id, cx);
        }
        self.open_file_view_tab(space_id, file_id, cx);
    }
}
