//! Task 3.2: window, sidebar, Project, tabs.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `crate::ui_model::workspace` with the
//! group's task); the group moves this struct with them.

use super::{AppModel, ConfirmAction, Cx, RefreshCounts};
use crate::space_view::ParsedFile;
use crate::workspace::state::{LeftSidebarState, WorkspaceState};
use std::collections::HashMap;
use crate::ui_model::workspace::new_space::NewSpaceModel;
use crate::ui_model::workspace::rename::RenameState;
use crate::model::LogEntry;
use crate::space_view::EmptyCanvas;
use crate::view_data::BoundRows;
use crate::workspace::log_space::LogSpace;
use crate::workspace::project::Project;
use crate::workspace::working_set::TabTarget;
use std::collections::HashSet;
use crate::ui_model::ports::*;
use crate::ui_model::workspace::loading as core_loading;
use crate::ui_model::workspace::session::SAVE_DEBOUNCE;
use crate::workspace::log_space::LogSpaceKind;
use std::sync::Arc;

pub struct State {
    /// The rows of the open view: lines of the files in `parsed_files`.
    pub view: crate::view_data::ViewData,
    /// The rows the Filter, paints, Matches and Focus Pane were last worked
    /// out for: rows after it were appended since (`apply_rows_appended`).
    pub applied_rows: usize,
    /// The tab the strip last scrolled into view (index, tab count), so it
    /// scrolls only when the active tab changes, not over the user's scroll.
    pub tab_scrolled_to: Option<(usize, usize)>,
    pub file_name: String,
    pub file_format: String,
    /// Local files being read in the background, by `file_id`.
    pub loads: HashMap<String, core_loading::FileLoad>,
    /// The file read and the cache key of each file read through the Index
    /// Cache, by `file_id`: its cache is written again when it is let go.
    pub cached_reads: HashMap<String, (String, String)>,
    /// Files to read in the background, once there is a context to.
    pub load_queue: Vec<core_loading::QueuedLoad>,
    /// Archives to unpack in the background, with the entries the open tab
    /// shows, once there is a context to.
    pub archive_queue: Vec<(String, Vec<crate::workspace::log_space::LogFile>)>,
    /// The files of the tabs left, kept within the Warm Tab Budget.
    pub warm: crate::warm::WarmFiles,
    /// Whether the progress of the reads is being drawn again.
    pub read_progress_shown: bool,
    /// Bumped whenever rows left or moved in the open view (not when rows
    /// were only added at the end): a scan of the rows before that is stale.
    pub rows_epoch: u64,
    /// How often the view was refreshed each way (tests and the perf probe
    /// read it to see which path a change took).
    pub refreshes: RefreshCounts,
    /// How often finding the row of a line walked every row (a stale
    /// selected position), and the row that walk found.
    pub entry_scans: std::cell::Cell<usize>,
    pub entry_found: std::cell::Cell<Option<usize>>,
    // Multi-tab working set inside an isolated project workspace.
    pub workspace_state: WorkspaceState,
    /// Every opened file, parsed once and shared by Log Space and File View tabs.
    pub parsed_files: HashMap<String, ParsedFile>,
    /// Files with no timestamp at all in the open Log Space.
    pub no_timestamp_files: HashSet<String>,
    // Project switcher modal + inline rename state.
    pub project_switcher_open: bool,
    pub project_switcher_index: usize,
    pub project_renaming: Option<String>,
    pub project_rename_buffer: String,
    // Sidebar state
    pub sidebar_state: LeftSidebarState,
    pub expanded_projects: HashSet<String>,
    /// Log Spaces whose file list is open in the sidebar.
    pub expanded_spaces: HashSet<String>,
    /// Inline rename of a sidebar row (project, Log Space or file), if any.
    pub renaming: Option<RenameState>,
    pub new_space: Option<NewSpaceModel>,
    /// Archives dropped on the window and still being read, before the
    /// Imported Log Space they make is created.
    pub dropped_archives_reading: usize,
    /// Blocks of lines of indexed files being read on a worker thread for
    /// rows the canvas drew as placeholders, by (file, block).
    pub rows_reading: std::collections::HashSet<(String, usize)>,
    /// How many such blocks were asked for (for tests).
    pub blocks_read_soon: usize,
    pub confirm: Option<ConfirmAction>,
    /// A light message shown above the status bar until dismissed.
    pub notice: Option<String>,
    pub session_save_gen: u64,
    /// Where the session is saved; `None` keeps the app from touching disk.
    pub persistence: Option<crate::workspace::SessionPersistence>,
}

// ---- OpenViewPort (frozen in P0.4; task 3.2 fills in the stubs)

#[allow(unused_variables)]
impl OpenViewPort for AppModel {
    fn rows(&self) -> BoundRows<'_> {
        self.workspace.view.bind(&self.workspace.parsed_files)
    }

    fn rows_snapshot(&self) -> Vec<LogEntry> {
        crate::view_data::materialize(&self.rows())
    }

    fn active_project(&self) -> Option<&Project> {
        self.workspace.workspace_state.active_project()
    }

    fn active_project_mut(&mut self) -> Option<&mut Project> {
        self.workspace.workspace_state.active_project_mut()
    }

    fn active_space(&self) -> Option<&LogSpace> {
        let target = self.active_target()?;
        let space_id = target.space_id()?.to_string();
        self.active_project()?.log_space(&space_id)
    }

    fn active_target(&self) -> Option<TabTarget> {
        self.active_project()
            .and_then(|p| p.working_set.active_tab())
            .map(|t| t.target.clone())
    }

    fn active_tab_is_log_file(&self) -> bool {
        self.active_target().map(|t| t.is_log_view()).unwrap_or(false)
    }

    fn empty_canvas(&self) -> Option<EmptyCanvas> {
        let space = self.active_space().filter(|_| self.active_tab_is_log_file());
        let Some(space) = space else {
            let log_space_open = matches!(self.active_target(), Some(TabTarget::LogSpace { .. }));
            return Some(if log_space_open { EmptyCanvas::NoFiles { can_add: false } } else { EmptyCanvas::NoLogSpace });
        };
        if space.files.is_empty() {
            return Some(EmptyCanvas::NoFiles { can_add: space.kind == LogSpaceKind::Static });
        }
        if !self.workspace.view.is_empty() {
            return None;
        }
        if self.is_reading() {
            return Some(EmptyCanvas::Reading { files: self.reading() });
        }
        // A File View shows one file; a Log Space all of its files.
        let viewed = match self.active_target() {
            Some(TabTarget::FileView { file_id, .. }) => vec![file_id],
            _ => space.files.iter().map(|f| f.file_id.clone()).collect(),
        };
        let errors: Vec<String> = viewed
            .iter()
            .map(|id| self.workspace.parsed_files.get(id).and_then(|p| p.load_error.clone()))
            .collect::<Option<_>>()?;
        Some(EmptyCanvas::LoadFailed { errors })
    }

    fn schedule_session_save(&mut self, cx: &mut Cx) {
        if self.workspace.persistence.is_none() {
            return;
        }
        self.workspace.session_save_gen += 1;
        let generation = self.workspace.session_save_gen;
        cx.after(SAVE_DEBOUNCE, move |m: &mut AppModel, _| {
            if m.workspace.session_save_gen == generation {
                m.save_session_now();
            }
        })
        .detach();
    }

    fn persist_active_session(&mut self) {
        self.flush_scratch_saves();
        self.persist_session_state();
    }

    // At the join step: it needs `restore_active_session` (tabs.rs), which
    // calls into every other group.
    fn refresh_after_space_change(&mut self, cx: &mut Cx) {
        self.restore_active_session(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    // Owned by 3.7 in the map (`live_more.rs`), listed on this port.
    fn rebuild_open_view_keeping_position(&mut self, cx: &mut Cx) {
        self.rebuild_open_view_without(&HashSet::new(), cx);
    }

    fn read_rows_soon(&mut self, rows: Vec<usize>, cx: &mut Cx) {
        let wanted = self.plan_read_rows(rows);
        if wanted.is_empty() {
            return;
        }
        cx.spawn_bg(
            move |_| {
                let mut found = false;
                for (file, pos, _) in &wanted {
                    found |= file.entry(*pos).is_some();
                }
                (found, wanted.into_iter().map(|(_, _, key)| key).collect::<Vec<_>>())
            },
            |m: &mut AppModel, cx, (found, keys)| {
                m.finish_read_rows(keys);
                // Nothing read (the file has fewer lines now): drawing again
                // would only ask again.
                if found {
                    cx.notify();
                }
            },
        )
        .detach();
    }

    // Needs the Log Formats and the Line Config of the settings group
    // (`wanted_formats`, `line_config`): at the join step.
    fn read_indexed_again_if_stale(&mut self) -> bool {
        AppModel::read_indexed_again_if_stale(self)
    }

    fn active_file_ids(&self) -> HashSet<String> {
        let Some((space_id, only)) = self.active_tab_files() else { return HashSet::new() };
        let Some(space) = self.active_project().and_then(|p| p.log_space(&space_id)) else { return HashSet::new() };
        space
            .files
            .iter()
            .filter(|f| only.as_deref().is_none_or(|id| id == f.file_id))
            .map(|f| f.file_id.clone())
            .collect()
    }

    fn file_id_of_entry(&self, entry_ix: usize) -> Option<String> {
        let rows = self.rows();
        rows.get(entry_ix)?;
        match rows.file_id(entry_ix) {
            Some(id) => Some(id.to_string()),
            None => match self.active_target()? {
                TabTarget::FileView { file_id, .. } => Some(file_id),
                _ => None,
            },
        }
    }
}

/// Plain parts of the workspace group's commands: no `Cx`, no other group.
impl AppModel {
    /// What the active tab reads: its Log Space, and the one file of a File
    /// View (`None`: every file of the space).
    pub fn active_tab_files(&self) -> Option<(String, Option<String>)> {
        let tab = self.active_project()?.working_set.active_tab()?;
        match &tab.target {
            TabTarget::LogSpace { space_id } => Some((space_id.clone(), None)),
            TabTarget::FileView { space_id, file_id } => Some((space_id.clone(), Some(file_id.clone()))),
            TabTarget::InvestigationBoard { .. } => None,
        }
    }

    /// Whether a file the open tab shows is still being read.
    pub fn is_reading(&self) -> bool {
        core_loading::is_reading(&self.workspace.loads, &self.active_file_ids())
    }

    /// The files the open tab shows that are being read, with how far.
    pub fn reading(&self) -> Vec<(String, u8)> {
        core_loading::reading(&self.workspace.loads, &self.active_file_ids())
    }

    /// Write the session to disk now (the live state goes to the active tab first).
    pub fn save_session_now(&mut self) {
        self.persist_active_session();
        self.write_session();
    }

    /// Write the session to disk as it is.
    pub fn write_session(&self) {
        if let Some(persistence) = &self.workspace.persistence {
            if let Err(e) = persistence.save(&self.workspace.workspace_state) {
                eprintln!("Failed to save session: {e}");
            }
        }
    }

    /// Put the live editor state into the active tab's session so no context
    /// is lost when switching or closing tabs. The Filter belongs to the view
    /// (the Log Space, or the File View). Markers are edited on the files of
    /// the Log Space directly. Scratch edits are flushed by the caller first.
    pub fn persist_session_state(&mut self) {
        let (layout, selected_row, mode) =
            (self.settings.column_layout.clone(), self.view.selected_row_pos, self.view.view_mode);
        let filter = self.query.filter_state.clone();
        let focus = self.focus.focus.clone();
        // While its files are read the view has no rows: the row the tab
        // was at stays for when they are.
        let reading = self.is_reading() && self.workspace.view.is_empty();
        let mut target = None;
        if let Some(proj) = self.workspace.workspace_state.active_project_mut() {
            if let Some(tab) = proj.working_set.active_tab_mut() {
                tab.session.column_layout = layout;
                if !reading {
                    tab.session.selected_row = selected_row;
                }
                tab.session.mode = mode;
                target = Some(tab.target.clone());
            }
            match target {
                Some(TabTarget::LogSpace { space_id }) => {
                    if let Some(space) = proj.log_space_mut(&space_id) {
                        space.filter = filter;
                        space.focus = focus;
                        space.last_mode = mode;
                    }
                }
                Some(TabTarget::FileView { space_id, file_id }) => {
                    if let Some(space) = proj.log_space_mut(&space_id) {
                        space.set_file_filter(&file_id, filter);
                        space.set_file_focus(&file_id, focus);
                        space.last_mode = mode;
                    }
                }
                _ => {}
            }
        }
    }

    /// Rows the canvas drew as placeholders: the lines of their files are
    /// read on a worker thread, a block of `READ_AROUND` at a time. A block
    /// already being read is not asked for again. What to read, as (Line
    /// Index, position, block key).
    pub fn plan_read_rows(&mut self, rows: Vec<usize>) -> Vec<(Arc<crate::index::file::IndexedFile>, usize, (String, usize))> {
        use crate::index::file::READ_AROUND;
        let mut wanted = Vec::new();
        for row in rows {
            let Some((file, pos)) = self.workspace.view.get(row) else { continue };
            let Some(file_id) = self.workspace.view.files.get(file).map(|f| f.file_id.to_string()) else { continue };
            let Some(indexed) = self.workspace.parsed_files.get(&file_id).and_then(|p| p.indexed.clone()) else { continue };
            let key = (file_id, pos / READ_AROUND);
            if self.workspace.rows_reading.insert(key.clone()) {
                wanted.push((indexed, pos, key));
            }
        }
        self.workspace.blocks_read_soon += wanted.len();
        wanted
    }

    /// The blocks of `keys` were read.
    pub fn finish_read_rows(&mut self, keys: Vec<(String, usize)>) {
        for key in keys {
            self.workspace.rows_reading.remove(&key);
        }
    }
}
