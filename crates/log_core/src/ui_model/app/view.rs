//! Task 3.3: Parsed View and Raw View.
//!
//! `State` is `crate::ui_model::view::ViewState`: the state and the logic
//! of the Parsed View's selection and the Raw View live in `log_core`. What
//! stays here is what names a `log_gpui` type: the Raw View's editors, scroll
//! handle and list bounds (`RawGpui`, which the core model carries beside its
//! own and derefs to), and the color bar's target (`ColorTarget`, Filter,
//! Search and Highlight's, which the Selection Menu's targets hold).
//!
//! The `RawPort` impl on `AppModel` is real except where it needs a method of
//! task 3.2 that is not a port (see the two `unimplemented!` below). Code
//! that only reads and writes the model is here, once; `AppView` calls it.

use super::{AppModel, Cx};
use crate::ui_model::query::color::ColorTarget;
use crate::palette::HighlightColor;
use crate::workspace::log_space::{LogFile, LogSpaceKind};
use crate::workspace::scratch_store;
use crate::workspace::working_set::{TabTarget, ViewMode};
use crate::ui_model::view::Effect as ViewEffect;
use crate::ui_model::{Effect, GroupEffect};
use crate::ui_model::focus::Origin;
use crate::ui_model::ports::*;
use crate::ui_model::view::RawSection;
use crate::ui_model::view::raw_view::sections_editable;
use crate::ui_model::view::marking::{LinePiece, selection_pieces};
use crate::ui_model::view::raw_list::{RawRows, RawSelection};
use crate::ui_model::view::selection::{NO_MARKERS_NOTICE, find_error, find_marker};
use std::path::Path;
use std::sync::Arc;

/// The Parsed View and Raw View state of the focused tab. What names a GPUI
/// type (the Raw View's editors, scroll handle and list bounds) is
/// `log_gpui::app::raw::RawGpui`, on the `AppView`.
pub type State = crate::ui_model::view::ViewState<(), ColorTarget>;

/// What a right-click landed on.
pub type SelectionTarget = crate::ui_model::view::selection_menu::SelectionTarget<ColorTarget>;

// ---- reads and writes of the model shared with `AppView`

impl AppModel {
    /// Show the focused tab in `mode`. A selection and its color bar belong
    /// to the view they were made in. Leaving the Raw View parses the scratch
    /// files edited there again.
    pub fn set_view_mode(&mut self, mode: ViewMode, cx: &mut Cx) {
        if self.view.view_mode == mode || !self.active_tab_is_log_file() {
            return;
        }
        self.persist_active_session();
        self.query.color_bar = None;
        self.view.text_selection = None;
        self.view.selecting = false;
        self.focus.pane_selection = None;
        self.view.raw.list_selection = None;
        cx.emit(Effect::Group(GroupEffect::View(ViewEffect::CollapseRawSelections)));
        if let Some(tab) = self.active_project_mut().and_then(|p| p.working_set.active_tab_mut()) {
            tab.session.mode = mode;
        }
        self.restore_active_session(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// The Text Highlights of the active Project (what `QueryPort::text_highlights`
    /// reads; read here so this group's code does not cross a port that is
    /// still a stub).
    fn project_text_highlights(&self) -> &[crate::text_highlight::TextHighlight] {
        self.active_project().map_or(&[], |p| p.text_highlights.as_slice())
    }

    /// The row shown at position `pos`: the view lists every row, in order
    /// (Filter only narrows the Focus Pane).
    pub fn row_at(&self, pos: usize) -> Option<usize> {
        (pos < self.workspace.view.len()).then_some(pos)
    }

    /// The file a row of the open view belongs to.
    pub fn file_id_of_entry(&self, entry_ix: usize) -> Option<String> {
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

    /// Run `f` on the stored file `file_id` of the active project.
    pub fn with_file_mut<R>(&mut self, file_id: &str, f: impl FnOnce(&mut LogFile) -> R) -> Option<R> {
        let project = self.active_project_mut()?;
        for space in &mut project.log_spaces {
            if let Some(file) = space.file_mut(file_id) {
                return Some(f(file));
            }
        }
        None
    }

    /// The path of a file of any Log Space.
    fn file_path_of(&self, file_id: &str) -> Option<String> {
        self.workspace
            .workspace_state
            .projects
            .iter()
            .flat_map(|p| p.log_spaces.iter())
            .find_map(|s| s.file(file_id))
            .and_then(|f| f.path.clone())
    }

    // ── Parsed View: selection and Markers ──────────────────────────────────

    /// The pieces of the text selection, one per line that has selected text.
    pub fn selection_pieces(&self) -> Vec<LinePiece> {
        let rows = self.rows();
        selection_pieces(self.view.text_selection, |row| {
            let entry_ix = self.row_at(row)?;
            Some((entry_ix, rows.get(entry_ix)?.raw_line.len()))
        })
    }

    /// The stored text of the Parsed View's selection.
    pub fn selected_text(&self) -> Option<String> {
        let entries = self.rows();
        self.view.selected_text(self.workspace.view.len(), |pos| entries.get(pos).map(|e| e.raw_line.to_string()))
    }

    /// The Marker under a byte of a row, if any.
    pub fn marker_under(&self, vis_pos: usize, byte: usize) -> Option<crate::marker::TextMarker> {
        let entry_ix = self.row_at(vis_pos)?;
        crate::marker::marker_at(self.rows().markers(entry_ix), byte).cloned()
    }

    /// The key of the Text Highlight painting a byte of a row, if any.
    pub fn text_highlight_under(&self, vis_pos: usize, byte: usize) -> Option<String> {
        let entry_ix = self.row_at(vis_pos)?;
        let entry = self.rows().get(entry_ix)?;
        crate::text_highlight::HighlightMatcher::new(self.project_text_highlights())
            .key_at(&entry.raw_line, byte)
            .map(str::to_string)
    }

    /// Paint the selected text with `color`: one Marker on each line. Returns
    /// whether any was painted (then the color is the newest of the Recent row
    /// and the Markers are on the rows again); the selection and the color bar
    /// are dropped either way.
    pub fn mark_selection_apply(&mut self, color: HighlightColor) -> bool {
        let mut painted = false;
        for piece in self.selection_pieces() {
            let Some(file_id) = self.file_id_of_entry(piece.entry_ix) else { continue };
            let Some(entry) = self.rows().get(piece.entry_ix) else { continue };
            let (line, text, generation) = (entry.index, entry.raw_line.clone(), entry.generation);
            let c = color.clone();
            painted |= self
                .with_file_mut(&file_id, |file| file.paint_marker_in(file.generations_ago(generation), line, &text, piece.range.clone(), c))
                .unwrap_or(false);
        }
        if painted {
            self.note_recent_color(color);
            self.reapply_markers();
        }
        self.view.text_selection = None;
        self.query.color_bar = None;
        painted
    }

    /// Remove the whole Marker under a byte of a row. `None` when there is no
    /// such row; else whether a Marker went.
    pub fn remove_marker_under_apply(&mut self, vis_pos: usize, byte: usize) -> Option<bool> {
        let entry_ix = self.row_at(vis_pos)?;
        let file_id = self.file_id_of_entry(entry_ix)?;
        let entry = self.rows().get(entry_ix)?;
        let (line, text, generation) = (entry.index, entry.raw_line.clone(), entry.generation);
        let removed = self
            .with_file_mut(&file_id, |file| file.remove_marker_in(file.generations_ago(generation), line, &text, byte))
            .unwrap_or(false);
        if removed {
            self.reapply_markers();
        }
        Some(removed)
    }

    /// Give the Marker under a byte of a row another color. `None` when there
    /// is no such row; else whether one changed. The color bar is dropped.
    pub fn recolor_marker_under_apply(&mut self, vis_pos: usize, byte: usize, color: HighlightColor) -> Option<bool> {
        let entry_ix = self.row_at(vis_pos)?;
        let file_id = self.file_id_of_entry(entry_ix)?;
        let entry = self.rows().get(entry_ix)?;
        let (line, text, generation) = (entry.index, entry.raw_line.clone(), entry.generation);
        let c = color.clone();
        let changed = self
            .with_file_mut(&file_id, |file| file.recolor_marker_in(file.generations_ago(generation), line, &text, byte, c))
            .unwrap_or(false);
        if changed {
            self.note_recent_color(color);
            self.reapply_markers();
        }
        self.query.color_bar = None;
        Some(changed)
    }

    /// The position of the next (or previous) row with a Marker, wrapping, or
    /// the notice that there is none.
    pub fn find_marker_row(&self, forward: bool) -> Result<usize, &'static str> {
        let total = self.workspace.view.len();
        // From the Markers' table: no line is read (task 7.3).
        let marked_rows = self.rows().marked_rows();
        let marked = |pos: usize| marked_rows.binary_search(&pos).is_ok();
        find_marker(total, self.view.selected_row_pos, forward, marked).ok_or(NO_MARKERS_NOTICE)
    }

    /// The position of the next (or previous) Error or Fatal row, wrapping.
    pub fn find_error_row(&self, forward: bool) -> Option<usize> {
        let rows = self.rows();
        let is_error = |pos: usize| {
            self.row_at(pos)
                .and_then(|ix| rows.level(ix))
                .is_some_and(|level| matches!(level, crate::model::LogLevel::Fatal | crate::model::LogLevel::Error))
        };
        find_error(self.workspace.view.len(), self.view.selected_row_pos, forward, is_error)
    }

    // ── Raw View: sections ──────────────────────────────────────────────────

    pub fn is_section_collapsed(&self, file_id: &str) -> bool {
        self.active_project()
            .and_then(|p| p.working_set.active_tab())
            .is_some_and(|t| t.session.collapsed_sections.contains(file_id))
    }

    /// Collapse or expand one File Section of the focused tab (the caller
    /// saves the session).
    pub fn set_section_collapsed_flag(&mut self, file_id: &str, collapsed: bool) {
        if let Some(tab) = self.active_project_mut().and_then(|p| p.working_set.active_tab_mut()) {
            if collapsed {
                tab.session.collapsed_sections.insert(file_id.to_string());
            } else {
                tab.session.collapsed_sections.remove(file_id);
            }
        }
    }

    /// Whether every File Section of the focused tab is collapsed.
    pub fn all_sections_collapsed(&self) -> bool {
        self.raw_sections().iter().all(|s| self.is_section_collapsed(&s.file_id))
    }

    /// Collapse or expand every File Section of the focused tab (the caller
    /// saves the session).
    pub fn set_all_sections_collapsed_flag(&mut self, collapsed: bool) {
        let ids: Vec<String> = self.raw_sections().into_iter().map(|s| s.file_id).collect();
        for id in ids {
            self.set_section_collapsed_flag(&id, collapsed);
        }
    }

    /// The sections and the rows of the Raw View's list. `has_actions` says
    /// whether a file has an actions row (what a Remote File holds, and what
    /// can be done about it: `SourcesPort::hold_info`, group 3.7).
    pub fn raw_rows_with(&self, has_actions: impl Fn(&str) -> bool) -> (Vec<RawSection>, RawRows) {
        let sections = self.raw_sections();
        let rows = RawRows::new(sections.iter().map(|s| {
            (
                s.lines.len(),
                self.is_section_collapsed(&s.file_id),
                has_actions(&s.file_id),
                s.breaks.keys().copied().filter(|&b| b < s.lines.len()).collect(),
            )
        }));
        (sections, rows)
    }

    /// [`Self::raw_rows_with`] with the port's answer for the actions row.
    pub fn raw_rows(&self) -> (Vec<RawSection>, RawRows) {
        self.raw_rows_with(|file_id| self.hold_info(file_id).is_some())
    }

    /// Whether the Raw View is the list: no section is edited here.
    pub fn raw_is_list(&self) -> bool {
        !self.raw_sections().iter().any(|s| s.editable)
    }

    /// The text selected in the Raw View's list, lines joined by `\n`.
    pub fn raw_selected_text(&self) -> Option<String> {
        self.view.raw.list_selected_text(&self.raw_sections())
    }

    /// The list's selection, as a Marker target `(file, (line, bytes, text)..)`.
    pub fn raw_list_mark_pieces(&self) -> Option<(String, Vec<(usize, std::ops::Range<usize>, String)>)> {
        self.view.raw.list_mark_pieces(&self.raw_sections())
    }

    /// The Raw View's selection in the list, if it covers text.
    pub fn raw_list_selection(&self) -> Option<RawSelection> {
        self.view.raw.list_selection.filter(|s| !s.is_empty())
    }

    /// Whether a Marker covers a byte of a line (1-based) of a file.
    pub fn marker_on_byte(&self, file_id: &str, line: usize, byte: usize) -> bool {
        self.active_project()
            .and_then(|p| p.log_spaces.iter().find_map(|s| s.file(file_id)))
            .is_some_and(|f| f.markers_on_line(line).iter().any(|m| m.range.start <= byte && byte < m.range.end))
    }

    /// Collapse the selection the Raw View keeps in the model (the editors'
    /// own selections are the shell's).
    pub fn clear_raw_list_selection(&mut self) {
        self.view.raw.list_selection = None;
    }

    // ── Raw View: Search ────────────────────────────────────────────────────

    fn compute_raw_matches(&mut self, reset: bool) {
        let sections = self.raw_sections();
        let matcher = self.focus.focus.search().matcher.clone();
        self.view.raw.compute_matches(&sections, matcher.as_ref(), reset);
    }

    /// Like `run_raw_search`, but the current Match stays where it is.
    pub fn run_raw_search_keep_position(&mut self, cx: &mut Cx) {
        self.focus.focus.search_mut().reparse();
        self.compute_raw_matches(false);
        self.refresh_focus();
        self.update_raw_highlights(cx);
    }

    /// Make the current Match the current line: the pane and the view agree
    /// on it and both scroll to it.
    fn goto_raw_match(&mut self, cx: &mut Cx) {
        let Some(m) = self.view.raw.current_match() else { return };
        let sections = self.raw_sections();
        let Some(section) = sections.get(m.section) else { return };
        let line = crate::focus::LineRef::new(section.file_id.as_str(), m.line + 1);
        self.set_current_line(line, Origin::Jump, cx);
    }

    fn step_raw_match(&mut self, forward: bool, cx: &mut Cx) {
        if self.view.raw.step_match(forward) {
            self.goto_raw_match(cx);
            self.update_raw_highlights(cx);
            cx.notify();
        }
    }
}

// ---- RawPort (frozen in P0.4; task 3.3)

#[allow(unused_variables)]
impl RawPort for AppModel {
    /// The sections of the focused tab: every file of a Log Space in the
    /// space's file order, or the one file of a File View.
    fn raw_sections(&self) -> Vec<RawSection> {
        let Some(target) = self.active_target() else { return Vec::new() };
        let Some(space) = target.space_id().and_then(|id| self.active_project()?.log_space(id)) else {
            return Vec::new();
        };
        let only = match &target {
            TabTarget::FileView { file_id, .. } => Some(file_id.as_str()),
            _ => None,
        };
        let empty = crate::raw_view::RawLines::default();
        let no_breaks = Arc::<std::collections::BTreeMap<_, _>>::default();
        let files = space.ordered_files();
        let scratch = space.kind == LogSpaceKind::Scratch;
        let editable = sections_editable(scratch, only.is_some(), files.len());
        files
            .into_iter()
            .filter(|f| only.is_none_or(|id| id == f.file_id))
            .map(|f| {
                let lines = match self.view.raw.held_lines(&f.file_id) {
                    Some(held) if scratch => held,
                    _ => match self.workspace.parsed_files.get(&f.file_id) {
                        Some(crate::space_view::ParsedFile { indexed: Some(file), .. }) => crate::raw_view::RawLines::Indexed(file.clone()),
                        _ => empty.clone(),
                    },
                };
                RawSection {
                    file_id: f.file_id.clone(),
                    display_name: f.display_name.clone(),
                    folder: f.folder(),
                    lines,
                    breaks: if scratch {
                        no_breaks.clone()
                    } else {
                        self.workspace.parsed_files.get(&f.file_id).map_or_else(|| no_breaks.clone(), |p| p.raw_breaks.clone())
                    },
                    editable,
                    scratch,
                }
            })
            .collect()
    }

    /// Forget everything cached about a file (it was removed).
    fn forget_file(&mut self, file_id: &str) {
        self.sources.live.backlog.remove(file_id);
        if let Some(source) = self.sources.live.sources.remove(file_id) {
            source.handle.close();
        }
        self.workspace.parsed_files.remove(file_id);
        self.workspace.warm.take(file_id);
        self.forget_raw_state(file_id);
        self.view.raw.unsaved.remove(file_id);
        self.workspace.cached_reads.remove(file_id);
        self.drop_unused_remote_caches();
    }

    /// Let go of what the Raw View holds of a file: its editor and the text
    /// typed in it. What is not saved yet (`raw.unsaved`) stays marked.
    fn forget_raw_state(&mut self, file_id: &str) {
        self.view.raw.forget_state(file_id);
    }

    /// Write every edited scratch file to disk. A Marker whose line changed
    /// is dropped: Markers keep the hash of the line they were set on.
    fn flush_scratch_saves(&mut self) {
        for file_id in self.view.raw.take_unsaved() {
            let Some(text) = self.view.raw.texts.get(&file_id).cloned() else { continue };
            let Some(path) = self.file_path_of(&file_id) else { continue };
            if let Err(e) = scratch_store::save_text(Path::new(&path), &text) {
                self.workspace.notice = Some(format!("Could not save {path}: {e}"));
                self.view.raw.unsaved.insert(file_id);
                continue;
            }
            let lines = crate::space_view::split_lines(&text);
            let refs: Vec<&str> = lines.iter().map(|l| l.as_str()).collect();
            for project in &mut self.workspace.workspace_state.projects {
                for space in &mut project.log_spaces {
                    if let Some(file) = space.file_mut(&file_id) {
                        file.prune_markers(&refs);
                    }
                }
            }
        }
    }

    /// Parse again the scratch files edited since they were parsed: they are
    /// saved, then queued to be read again from disk.
    ///
    /// Needs `queue_read_again` and `queue_file_load` (`app/loading.rs`, task
    /// 3.2) on `AppModel`; they are not in a port. They only touch
    /// `workspace.{loads,load_queue}`, so 3.2 moves them as they are and this
    /// body becomes the loop of `AppView::reparse_edited_scratch_files`.
    fn reparse_edited_scratch_files(&mut self) {
        if self.view.raw.edited.is_empty() {
            return;
        }
        // Saved first, then read again from disk: no copy of the text is
        // indexed. A file that could not be saved keeps the rows it had.
        self.flush_scratch_saves();
        for file_id in self.view.raw.take_edited_saved() {
            let file = self.workspace.workspace_state.projects.iter().flat_map(|p| p.log_spaces.iter()).find_map(|s| s.file(&file_id)).cloned();
            match file {
                Some(file) if self.workspace.parsed_files.contains_key(&file_id) => self.queue_read_again(&file),
                Some(file) => self.queue_file_load(&file),
                None => {
                    self.workspace.parsed_files.remove(&file_id);
                }
            }
        }
    }

    /// Put the stored Markers on the rows of the open view again.
    fn reapply_markers(&mut self) {
        let Some(target) = self.active_target() else { return };
        let Some(space_id) = target.space_id() else { return };
        let Some(space) = self.active_project().and_then(|p| p.log_space(space_id)).cloned() else {
            return;
        };
        // The view holds only its own files; the others are not looked at.
        self.workspace.view.set_markers(space.files.iter());
    }

    /// Find the Matches on every line of every section, ignoring Filter.
    fn run_raw_search(&mut self, cx: &mut Cx) {
        let replaced = self.focus.focus.search_mut().reparse();
        self.compute_raw_matches(replaced);
        self.refresh_focus();
        self.update_raw_highlights(cx);
        if replaced {
            self.goto_raw_match(cx);
        }
        self.schedule_session_save(cx);
        cx.notify();
    }

    fn raw_jump_next(&mut self, cx: &mut Cx) {
        self.step_raw_match(true, cx);
    }

    fn raw_jump_prev(&mut self, cx: &mut Cx) {
        self.step_raw_match(false, cx);
    }

    /// The paint of the scratch editors (Syntax Color, Text Highlights, every
    /// Match, Markers) is out of date: the shell paints it again at its next
    /// frame (the GPUI app does it in `sync_raw_editors`).
    fn update_raw_highlights(&mut self, cx: &mut Cx) {
        self.view.raw.highlights_stale = true;
        cx.notify();
    }

    /// Remember a color as the newest of the Recent row.
    fn note_recent_color(&mut self, color: HighlightColor) {
        if let Some(project) = self.active_project_mut() {
            project.recent_colors.push(color);
        }
    }

    /// Switch between Raw View and Parsed View: needs `restore_active_session`
    /// (`app/tabs.rs`, task 3.2) on `AppModel`, which is not a port.
    fn toggle_view_mode(&mut self, cx: &mut Cx) {
        let next = match self.view.view_mode {
            ViewMode::Raw => ViewMode::Parsed,
            ViewMode::Parsed => ViewMode::Raw,
        };
        self.set_view_mode(next, cx);
    }
}
