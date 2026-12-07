//! Task 3.2: window, sidebar, Project, tabs.
//!
//! The state moved out of `AppView` (P0.2). It stays in `log_gpui` for now
//! because its field types do (they move to `log_core::ui_model::workspace` with the
//! group's task); the group moves this struct with them.

use super::super::*;
use super::{AppModel, Cx};
use crate::model::LogEntry;
use crate::space_view::EmptyCanvas;
use crate::view_data::BoundRows;
use crate::workspace::log_space::LogSpace;
use crate::workspace::project::Project;
use crate::workspace::working_set::TabTarget;
use std::collections::HashSet;
use log_core::ui_model::ports::*;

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
    pub loads: HashMap<String, loading::FileLoad>,
    /// Files to read in the background, once there is a context to.
    pub(crate) load_queue: Vec<loading::QueuedLoad>,
    /// Archives to unpack in the background, with the entries the open tab
    /// shows, once there is a context to.
    pub archive_queue: Vec<(String, Vec<crate::workspace::log_space::LogFile>)>,
    /// The files of the tabs left, kept within the Warm Tab Budget.
    pub warm: warm::WarmFiles,
    /// Whether the progress of the reads is being drawn again.
    pub(crate) read_progress_shown: bool,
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
    pub renaming: Option<rename::RenameState>,
    pub new_space: Option<spaces::NewSpaceDialog>,
    /// Archives dropped on the window and still being read, before the
    /// Imported Log Space they make is created.
    pub dropped_archives_reading: usize,
    /// Blocks of lines of indexed files being read on a worker thread for
    /// rows the canvas drew as placeholders, by (file, block).
    pub(crate) rows_reading: std::collections::HashSet<(String, usize)>,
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
        unimplemented!("owned by task 3.2: OpenViewPort::empty_canvas")
    }

    fn schedule_session_save(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.2: OpenViewPort::schedule_session_save")
    }

    fn persist_active_session(&mut self)  {
        unimplemented!("owned by task 3.2: OpenViewPort::persist_active_session")
    }

    fn refresh_after_space_change(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.2: OpenViewPort::refresh_after_space_change")
    }

    fn rebuild_open_view_keeping_position(&mut self, cx: &mut Cx)  {
        unimplemented!("owned by task 3.2: OpenViewPort::rebuild_open_view_keeping_position")
    }

    fn read_rows_soon(&mut self, rows: Vec<usize>, cx: &mut Cx)  {
        unimplemented!("owned by task 3.2: OpenViewPort::read_rows_soon")
    }

    fn read_indexed_again_if_stale(&mut self) -> bool {
        unimplemented!("owned by task 3.2: OpenViewPort::read_indexed_again_if_stale")
    }

    fn active_file_ids(&self) -> HashSet<String> {
        unimplemented!("owned by task 3.2: OpenViewPort::active_file_ids")
    }

    fn file_id_of_entry(&self, entry_ix: usize) -> Option<String> {
        unimplemented!("owned by task 3.2: OpenViewPort::file_id_of_entry")
    }
}
