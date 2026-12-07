//! Working-set tabs and per-tab session persist/restore.
//!
//! The live editor fields (filter/search/layout/selection) mirror the active
//! tab's `TabSessionState`. Every tab switch persists the current session out
//! to the domain WorkingSet and restores the newly focused tab's session in.
//!
//! A tab is a Log Space (its files merged by timestamp) or a File View (one
//! file). The Filter belongs to the view: one shared by a Log Space, one of
//! its own for each File View. Markers belong to lines of files.

use super::{AppModel, Cx};
use crate::column::FieldMaxChars;
use crate::filter::FilterState;
use crate::focus::FocusTabs;
use crate::space_view::{BuiltView, ParsedFile, build_file_view, build_space_view};
use crate::ui_model::ports::*;
use crate::ui_model::sources::Effect as SourcesEffect;
use crate::ui_model::{Align, Effect, GroupEffect, ListId};
use crate::workspace::log_space::{LogFile, LogSpace, LogSpaceKind};
use crate::workspace::working_set::{CloseScope, TabSessionState, TabTarget, ViewMode, WorkingSet};
use std::path::Path;
use std::sync::Arc;

/// What a tab's view opens with.
pub struct OpenView {
    pub built: BuiltView,
    pub filter: FilterState,
    pub focus: FocusTabs,
    pub source_visible: bool,
    pub name: String,
}

impl OpenView {
    fn empty() -> Self {
        Self {
            built: BuiltView::default(),
            filter: FilterState::new(),
            focus: FocusTabs::default(),
            source_visible: false,
            name: String::new(),
        }
    }
}

impl AppModel {
    /// Persist the live editor state into the active tab's session so no
    /// context is lost when switching or closing tabs.
    pub fn persist_active_session(&mut self) {
        RawPort::flush_scratch_saves(self);
        self.persist_session_state();
    }

    /// Read a Scratch file in the background; a file with no text yet shows
    /// empty at once.
    pub fn ensure_scratch_loaded(&mut self, file: &LogFile) {
        if self.workspace.parsed_files.contains_key(&file.file_id) {
            return;
        }
        let empty = file.path.as_deref().is_none_or(|p| std::fs::metadata(p).map_or(true, |m| m.len() == 0));
        if empty {
            self.workspace.parsed_files.insert(file.file_id.clone(), ParsedFile::empty());
            return;
        }
        self.queue_file_load(file);
    }

    /// Load a file that is read live.
    pub fn ensure_live_file_loaded(&mut self, file: &LogFile) {
        if self.workspace.parsed_files.contains_key(&file.file_id) || file.entry.is_some() {
            return;
        }
        if file.path.is_some() {
            return self.queue_file_load(file);
        }
        self.workspace.parsed_files.insert(file.file_id.clone(), ParsedFile::empty());
    }

    /// Unpack in the background the Archive Entries of a space not read yet,
    /// once per Archive.
    fn ensure_archive_entries_loaded(&mut self, space: &LogSpace, only: Option<&str>) {
        for file in space.files.iter().filter(|f| only.is_none_or(|id| id == f.file_id)) {
            let (Some(archive), Some(_)) = (file.path.as_deref(), file.entry.as_deref()) else { continue };
            if self.workspace.parsed_files.contains_key(&file.file_id) || self.is_queued_or_read(&file.file_id) {
                continue;
            }
            match self.workspace.archive_queue.iter_mut().find(|(a, _)| a == archive) {
                Some((_, files)) => files.push(file.clone()),
                None => self.workspace.archive_queue.push((archive.to_string(), vec![file.clone()])),
            }
        }
    }

    /// A Remote File or Remote Command starts empty: its lines come from its
    /// source.
    pub fn ensure_remote_file_loaded(&mut self, file_id: &str, name: &str, is_command: bool) {
        if self.workspace.parsed_files.contains_key(file_id) {
            return;
        }
        let parsed = match self.open_cached(file_id, name, is_command) {
            Ok(parsed) => parsed,
            Err(e) => {
                let why = if e.kind() == std::io::ErrorKind::WouldBlock {
                    "it is open in another window of the app".to_string()
                } else {
                    format!("its Remote Cache could not be opened ({e})")
                };
                let message = format!("{name} is not read here: {why}");
                self.workspace.notice = Some(message.clone());
                ParsedFile::failed(message)
            }
        };
        self.workspace.parsed_files.insert(file_id.to_string(), parsed);
    }

    /// Load a Remote Copy of a Static Log Space from its folder.
    pub fn ensure_copy_loaded(&mut self, file: &LogFile) {
        if self.workspace.parsed_files.contains_key(&file.file_id) {
            return;
        }
        let Some(dir) = file.copy.as_deref() else { return };
        let (_, options) = self.index_options_for(file);
        let budget = self.sources.live.handle_budget.clone();
        let (parsed, generation) = match crate::live::copy_file::CopyFile::open(Path::new(dir), &file.display_name, options, budget) {
            Ok(copy) => (copy_parsed(&copy), copy.generation),
            Err(e) => {
                let error = format!("{}: the saved copy could not be read ({e})", file.display_name);
                self.workspace.notice = Some(error.clone());
                (ParsedFile::failed(error), 0)
            }
        };
        self.workspace.parsed_files.insert(file.file_id.clone(), parsed);
        // Markers keep their distance: the newest Generation is 0 back.
        if let Some(project) = self.active_project_mut() {
            for space in &mut project.log_spaces {
                if let Some(f) = space.file_mut(&file.file_id) {
                    f.generation = generation;
                }
            }
        }
    }

    /// Put freshly built rows into the live fields, keeping the Filter, the
    /// Focus Tabs and every other setting of the open view.
    pub fn install_live_rows(&mut self, open: OpenView) {
        let OpenView { built, source_visible, .. } = open;
        self.workspace.no_timestamp_files = built.no_timestamp_files.iter().cloned().collect();
        self.workspace.rows_epoch += 1;
        self.workspace.view = built.view;
        self.query.filter_index = built.index;
        self.settings.column_layout.max_chars = built.max_chars;
        SettingsPort::read_detected_fields(self);
        self.settings.column_layout.set_source_visible(source_visible);
        self.sync_stream_column();
        self.sync_log_name_column();
        SettingsPort::sync_pane_columns(self);
    }

    /// Load every file of the Log Space into the cache and re-parse the
    /// scratch files edited since they were parsed.
    pub fn ensure_space_loaded(&mut self, space: &LogSpace) {
        self.ensure_files_loaded(space, None);
    }

    /// `ensure_space_loaded` for the file `only` of the space, or every file.
    pub fn ensure_files_loaded(&mut self, space: &LogSpace, only: Option<&str>) {
        self.ensure_archive_entries_loaded(space, only);
        for file in space.files.iter().filter(|f| only.is_none_or(|id| id == f.file_id)) {
            if file.is_remote_copy() {
                self.ensure_copy_loaded(file);
                continue;
            }
            match space.kind {
                LogSpaceKind::Scratch => self.ensure_scratch_loaded(file),
                LogSpaceKind::Live if file.remote.is_some() => {
                    self.ensure_remote_file_loaded(&file.file_id, &file.display_name, file.is_remote_command())
                }
                _ => self.ensure_live_file_loaded(file),
            }
        }
        RawPort::reparse_edited_scratch_files(self);
    }

    /// Build the rows of a tab's view, with the Filter and Focus Tabs it keeps.
    pub fn build_view_for(&mut self, target: &TabTarget) -> Option<OpenView> {
        let space = self.active_project()?.log_space(target.space_id()?)?.clone();
        let only = match target {
            TabTarget::FileView { file_id, .. } => Some(file_id.as_str()),
            _ => None,
        };
        self.ensure_files_loaded(&space, only);
        SettingsPort::apply_log_formats(self, &space);
        match target {
            TabTarget::LogSpace { .. } => {
                let built = build_space_view(&space, &self.workspace.parsed_files);
                Some(OpenView {
                    built,
                    filter: space.filter.clone(),
                    focus: space.focus.clone(),
                    source_visible: space.source_column_shown(),
                    name: space.name.clone(),
                })
            }
            TabTarget::FileView { file_id, .. } => {
                let file = space.file(file_id)?;
                let parsed = self.workspace.parsed_files.get(file_id)?;
                let built = build_file_view(file, parsed);
                Some(OpenView {
                    built,
                    filter: space.file_filter(file_id),
                    focus: space.file_focus(file_id),
                    source_visible: false,
                    name: file.display_name.clone(),
                })
            }
            TabTarget::InvestigationBoard { .. } => None,
        }
    }

    /// Bring the Parsed View's list to its newest row, or the Raw View's.
    pub fn scroll_to_newest(&mut self, cx: &mut Cx) {
        match self.view.view_mode {
            ViewMode::Parsed => cx.emit(Effect::Group(GroupEffect::Sources(SourcesEffect::ScrollToNewest))),
            ViewMode::Raw => self.view.raw.scroll_to_end = true,
        }
    }

    /// Restore the active tab's session and entries into the live fields and
    /// recompute the visible stream. The shell that reads live sources runs
    /// `restore_session_begin`, then its sync, then `restore_session_finish`.
    pub fn restore_active_session(&mut self, cx: &mut Cx) {
        self.restore_session_begin(cx);
        if self.sources.shell_syncs_live {
            // The shell syncs, then calls `restore_session_finish`.
            cx.emit(Effect::Group(GroupEffect::Sources(SourcesEffect::SyncLive)));
        } else {
            self.restore_session_finish(cx);
        }
    }

    /// First half of `restore_active_session`: up to the sync of the live
    /// sources.
    pub fn restore_session_begin(&mut self, cx: &mut Cx) {
        let restored = {
            let tab = self.active_project().and_then(|p| p.working_set.active_tab());
            tab.map(|t| (t.session.clone(), t.target.clone()))
        };

        match restored {
            Some((session, target)) => {
                self.query.search_input_dirty = true;
                self.focus.focus_find_dirty = true;
                self.settings.column_layout = session.column_layout;
                self.view.selected_row_pos = session.selected_row;
                self.view.view_mode = session.mode;
                self.view.raw.clear_search();

                if let Some(open) = self.build_view_for(&target) {
                    self.install_view(open);
                } else if target.is_log_view() {
                    self.install_view(OpenView::empty());
                }
            }
            None => {
                self.install_view(OpenView::empty());
                self.query.search_input_dirty = true;
                self.focus.focus_find_dirty = true;
                self.settings.column_layout = crate::column::ColumnLayoutState::new();
                self.view.selected_row_pos = None;
                self.view.view_mode = ViewMode::Parsed;
            }
        }

        // A layout saved at another text size follows the size in use.
        let scale = SettingsPort::text_scale(self);
        if (self.settings.column_layout.fitted_font - scale.font_size()).abs() > f32::EPSILON {
            self.settings.column_layout.update_density(scale);
        }

        // A Live Log Space opens with Follow on; a Static one has none.
        let live = SourcesPort::active_space_is_live(self);
        self.sources.live.follow = live;
        self.sources.live.unseen = 0;
        // A live Log Space opens at its newest lines, in either view (L3).
        if live {
            self.scroll_to_newest(cx);
        }
    }

    /// Second half of `restore_active_session`: after the live sources are
    /// synced.
    pub fn restore_session_finish(&mut self, cx: &mut Cx) {
        self.start_queued_loads(cx);
        QueryPort::apply_filters_and_refresh(self, cx);
        if self.view.view_mode == ViewMode::Raw {
            self.run_raw_search_keep_position(cx);
            self.view.raw.current = 0;
        }
        match self.focus.focus.active_tab().current {
            // The tab's own current line wins when it lists it.
            Some(_) => FocusPort::apply_current_line(self, cx),
            None => {
                if let Some(pos) = self.view.selected_row_pos {
                    if pos < self.workspace.view.len() {
                        cx.emit(Effect::ScrollRows { list: ListId::ParsedRows, row: pos, align: Align::Center });
                    }
                } else if SourcesPort::active_space_is_live(self) && self.view.view_mode == ViewMode::Parsed {
                    cx.emit(Effect::Group(GroupEffect::Sources(SourcesEffect::ScrollToNewest)));
                }
                FocusPort::adopt_view_selection(self);
            }
        }
    }

    /// Put a built view into the live fields.
    fn install_view(&mut self, open: OpenView) {
        let OpenView { built, filter, focus, source_visible, name } = open;
        self.focus.focus = focus;
        let has_query = !self.focus.focus.search().query.trim().is_empty();
        self.focus.focus.search_mut().is_open = has_query;
        let fresh = self.settings.column_layout.max_chars == FieldMaxChars::new();
        self.workspace.no_timestamp_files = built.no_timestamp_files.iter().cloned().collect();
        self.workspace.rows_epoch += 1;
        self.workspace.view = built.view;
        self.query.filter_index = built.index;
        self.query.filter_state = filter;
        // A view opens with its Filter applied, even one paused before.
        self.query.filter_state.paused = false;
        self.query.filter_panel.picker_open = false;
        self.query.filter_panel.expanded = None;
        self.query.filter_panel.inputs_dirty = true;
        self.settings.column_layout.max_chars = built.max_chars;
        SettingsPort::read_detected_fields(self);
        self.settings.column_layout.set_source_visible(source_visible);
        self.sync_stream_column();
        self.sync_log_name_column();
        SettingsPort::sync_pane_columns(self);
        if fresh {
            let scale = SettingsPort::text_scale(self);
            self.settings.column_layout.recompute_widths(scale);
        }
        self.workspace.file_name = name;
    }

    /// Core switching primitive: persist out, apply a WorkingSet mutation, then
    /// restore the newly focused tab's session + entries.
    pub fn do_switch(&mut self, op: impl FnOnce(&mut WorkingSet), cx: &mut Cx) {
        let has_tabs = self.active_project().map(|p| p.working_set.tab_count() > 0).unwrap_or(false);
        if !has_tabs {
            return;
        }
        self.persist_active_session();
        if let Some(proj) = self.active_project_mut() {
            op(&mut proj.working_set);
        }
        self.restore_active_session(cx);
        self.schedule_session_save(cx);
    }

    pub fn switch_to_tab(&mut self, index: usize, cx: &mut Cx) {
        self.do_switch(|ws| ws.set_active_tab(index), cx);
    }

    pub fn next_tab(&mut self, cx: &mut Cx) {
        self.do_switch(|ws| ws.next_tab(), cx);
    }

    pub fn prev_tab(&mut self, cx: &mut Cx) {
        self.do_switch(|ws| ws.prev_tab(), cx);
    }

    pub fn select_tab_number(&mut self, number: usize, cx: &mut Cx) {
        self.do_switch(|ws| ws.select_tab_by_number(number), cx);
    }

    pub fn close_tab_at(&mut self, index: usize, cx: &mut Cx) {
        self.persist_active_session();
        if let Some(proj) = self.active_project_mut() {
            proj.working_set.close_tab(index);
        }
        self.restore_active_session(cx);
        // The Remote Caches and Server connections no open tab uses go with it.
        SourcesPort::drop_unused_remote_caches(self);
        SourcesPort::release_servers_without_open_tabs(self);
        self.schedule_session_save(cx);
    }

    /// Close the active tab, unless it is a Pinned Tab.
    pub fn close_active_tab(&mut self, cx: &mut Cx) {
        if let Some(idx) = self.active_project().and_then(|p| p.working_set.active_tab_index()) {
            if self.active_project().is_some_and(|p| p.working_set.is_pinned(idx)) {
                return;
            }
            self.close_tab_at(idx, cx);
        }
    }

    /// Close the unpinned tabs `scope` reaches from the tab at `index`.
    pub fn close_scope_at(&mut self, scope: CloseScope, index: usize, cx: &mut Cx) {
        self.persist_active_session();
        if let Some(proj) = self.active_project_mut() {
            proj.working_set.close_scope(scope, index);
        }
        self.restore_active_session(cx);
        SourcesPort::drop_unused_remote_caches(self);
        SourcesPort::release_servers_without_open_tabs(self);
        self.schedule_session_save(cx);
    }

    /// Pin or unpin the tab at `index`; the active tab stays the same tab.
    pub fn set_tab_pinned(&mut self, index: usize, pinned: bool, cx: &mut Cx) {
        self.persist_active_session();
        if let Some(proj) = self.active_project_mut() {
            if pinned {
                proj.working_set.pin_tab(index);
            } else {
                proj.working_set.unpin_tab(index);
            }
        }
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// The session a newly opened tab of `space` starts with.
    fn new_tab_session(&mut self, space: &LogSpace) -> TabSessionState {
        self.ensure_space_loaded(space);
        let mut session = TabSessionState::new();
        session.mode = match space.kind {
            LogSpaceKind::Static | LogSpaceKind::Live => ViewMode::Parsed,
            LogSpaceKind::Scratch => {
                let empty = space
                    .files
                    .iter()
                    .all(|f| self.workspace.parsed_files.get(&f.file_id).is_none_or(|p| p.len() == 0));
                if empty { ViewMode::Raw } else { space.last_mode }
            }
        };
        session
    }

    /// Open a Log Space in a tab, or focus its tab when it is already open.
    pub fn open_log_space_tab(&mut self, space_id: &str, cx: &mut Cx) {
        let Some(space) = self.active_project().and_then(|p| p.log_space(space_id)).cloned() else {
            return;
        };
        self.persist_active_session();
        let session = self.new_tab_session(&space);
        self.find_filter_off_when_opened_again(&TabTarget::LogSpace { space_id: space_id.to_string() });
        if let Some(proj) = self.active_project_mut() {
            proj.open_log_space(space_id, session);
        }
        self.workspace.expanded_spaces.insert(space_id.to_string());
        self.restore_active_session(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// A view opened again (no tab shows `target` yet): its Find Filter
    /// starts off on every Focus Tab, while the find text is kept.
    fn find_filter_off_when_opened_again(&mut self, target: &TabTarget) {
        let Some(proj) = self.active_project_mut() else { return };
        if proj.working_set.find_tab(target).is_some() {
            return;
        }
        let Some(space) = target.space_id().and_then(|id| proj.log_space_mut(id)) else { return };
        let focus = match target {
            TabTarget::LogSpace { .. } => Some(&mut space.focus),
            TabTarget::FileView { file_id, .. } => space.file_focus.get_mut(file_id),
            TabTarget::InvestigationBoard { .. } => None,
        };
        if let Some(focus) = focus {
            focus.clear_find_filters();
        }
    }

    /// The first line after row `row` that is not of a file in `gone`, or
    /// the last one before it when none follows.
    fn next_surviving_line(&self, row: usize, gone: &std::collections::HashSet<String>) -> Option<crate::focus::LineRef> {
        let found = next_surviving_row(
            self.workspace.view.len(),
            |ix| self.workspace.view.get(ix).and_then(|(file, _)| self.workspace.view.files.get(file)).map(|f| &*f.file_id),
            row,
            gone,
        );
        found.and_then(|ix| FocusPort::line_ref_of_entry(self, ix))
    }

    /// `rebuild_open_view_keeping_position` for rows of files that were
    /// cleared: the top row, the selected line and the current line of every
    /// Focus Tab that were in them move to the line right after them.
    pub fn rebuild_open_view_without(&mut self, gone: &std::collections::HashSet<String>, cx: &mut Cx) {
        self.workspace.refreshes.rebuilds += 1;
        let mut anchor = SourcesPort::top_row_anchor(self);
        let mut selected = self.view.selected_row_pos.and_then(|pos| FocusPort::line_ref_of_entry(self, pos));
        let mut focus_current: Vec<Option<crate::focus::LineRef>> =
            self.focus.focus.tabs.iter().map(|t| t.current.clone()).collect();
        if !gone.is_empty() {
            let in_gone = |line: &crate::focus::LineRef| gone.contains(&*line.file_id);
            if let Some(a) = anchor.as_mut() {
                if in_gone(&a.line) {
                    match self.next_surviving_line(a.row, gone) {
                        Some(line) => {
                            a.line = line;
                            a.within = 0.0;
                        }
                        None => anchor = None,
                    }
                }
            }
            if let Some(line) = selected.as_ref().filter(|l| in_gone(l)) {
                let row = FocusPort::entry_of_line_ref(self, line);
                selected = row.and_then(|row| self.next_surviving_line(row, gone));
            }
            for current in focus_current.iter_mut() {
                if let Some(line) = current.as_ref().filter(|l| in_gone(l)) {
                    let row = FocusPort::entry_of_line_ref(self, line);
                    *current = row.and_then(|row| self.next_surviving_line(row, gone));
                }
            }
        }
        let Some(target) = self.active_target() else { return };
        // The old rows go first: both lists at once would double the memory
        // for a moment.
        self.workspace.view = Default::default();
        self.query.filter_index = Default::default();
        let Some(open) = self.build_view_for(&target) else { return };
        self.install_live_rows(open);
        self.start_queued_loads(cx);
        QueryPort::apply_filters_and_refresh(self, cx);
        if let Some(line) = selected {
            self.view.selected_row_pos = FocusPort::entry_of_line_ref(self, &line);
        }
        if !gone.is_empty() {
            for (tab, current) in self.focus.focus.tabs.iter_mut().zip(focus_current) {
                tab.current = current;
            }
        }
        SourcesPort::restore_top_anchor(self, anchor);
    }

    /// Open one file of a Log Space on its own, or focus its tab.
    pub fn open_file_view_tab(&mut self, space_id: &str, file_id: &str, cx: &mut Cx) {
        let Some(space) = self.active_project().and_then(|p| p.log_space(space_id)).cloned() else {
            return;
        };
        if !space.has_file(file_id) {
            return;
        }
        self.persist_active_session();
        let session = self.new_tab_session(&space);
        self.find_filter_off_when_opened_again(&TabTarget::FileView {
            space_id: space_id.to_string(),
            file_id: file_id.to_string(),
        });
        if let Some(proj) = self.active_project_mut() {
            proj.open_file_view(space_id, file_id, session);
        }
        self.restore_active_session(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }
}

/// The row to go to when row `row` goes with the files in `gone`: the first
/// row after it of another file, or the last one before it when none
/// follows. `file_of` tells the file of a row.
pub fn next_surviving_row<'a>(
    len: usize,
    file_of: impl Fn(usize) -> Option<&'a str>,
    row: usize,
    gone: &std::collections::HashSet<String>,
) -> Option<usize> {
    let survives = |ix: &usize| file_of(*ix).is_none_or(|f| !gone.contains(f));
    let after = (row.saturating_add(1)..len).find(survives);
    after.or_else(|| (0..row.min(len)).rev().find(survives))
}

/// A `ParsedFile` reading the lines of a Remote Copy through its Line Index.
fn copy_parsed(copy: &crate::live::copy_file::CopyFile) -> ParsedFile {
    let file = copy.file();
    let max_chars = file.indexed.data.read_recursive().max_chars.clone();
    ParsedFile {
        max_chars,
        raw_breaks: Arc::new(copy.marks_by_position()),
        indexed: Some(file),
        ..ParsedFile::empty()
    }
}
