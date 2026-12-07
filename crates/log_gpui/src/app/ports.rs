//! The seven frozen ports (`log_core::ui_model::ports`) implemented by the
//! legacy `AppView`, each by delegating to the method of the same name. Nothing
//! calls these yet: they pin the frozen signatures against today's code. They
//! go away at the join step (J) with the `AppView` methods themselves.

#![allow(unused_imports)]

use super::AppView;
use log_core::ui_model::focus::Origin;
use log_core::ui_model::sources::HoldInfo;
use log_core::ui_model::view::RawSection;
use crate::density::TextScale;
use crate::extract::LineConfig;
use crate::focus::{FocusPaneNotice, LineRef};
use crate::highlight::HighlightRule;
use crate::keymap::Command;
use crate::model::LogEntry;
use crate::palette::HighlightColor;
use crate::search::SearchState;
use crate::space_view::EmptyCanvas;
use crate::text_highlight::TextHighlight;
use crate::view_data::BoundRows;
use crate::workspace::log_space::{LogFile, LogSpace};
use crate::workspace::project::Project;
use crate::workspace::working_set::TabTarget;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use log_core::ui_model::ports::*;
use gpui::{Context, Window};

/// What a legacy command needs: the window and the entity's context.
pub struct GpuiCx<'a> {
    pub window: &'a mut Window,
    pub cx: &'a mut Context<'a, AppView>,
}

impl WithCx for AppView {
    type Cx<'a> = GpuiCx<'a>;
}

impl OpenViewPort for AppView {
    fn rows(&self) -> BoundRows<'_> {
        AppView::rows(self)
    }

    fn rows_snapshot(&self) -> Vec<LogEntry> {
        AppView::rows_snapshot(self)
    }

    fn active_project(&self) -> Option<&Project> {
        AppView::active_project(self)
    }

    fn active_project_mut(&mut self) -> Option<&mut Project> {
        AppView::active_project_mut(self)
    }

    fn active_space(&self) -> Option<&LogSpace> {
        AppView::active_space(self)
    }

    fn active_target(&self) -> Option<TabTarget> {
        AppView::active_target(self)
    }

    fn active_tab_is_log_file(&self) -> bool {
        AppView::active_tab_is_log_file(self)
    }

    fn empty_canvas(&self) -> Option<EmptyCanvas> {
        AppView::empty_canvas(self)
    }

    fn schedule_session_save(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::schedule_session_save(self, cx.cx)
    }

    fn persist_active_session(&mut self) {
        AppView::persist_active_session(self)
    }

    fn refresh_after_space_change(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::refresh_after_space_change(self, cx.cx)
    }

    fn rebuild_open_view_keeping_position(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::rebuild_open_view_keeping_position(self, cx.cx)
    }

    fn read_rows_soon(&mut self, rows: Vec<usize>, cx: &mut GpuiCx<'_>) {
        AppView::read_rows_soon(self, rows, cx.cx)
    }

    fn read_indexed_again_if_stale(&mut self) -> bool {
        AppView::read_indexed_again_if_stale(self)
    }

    fn active_file_ids(&self) -> HashSet<String> {
        AppView::active_file_ids(self)
    }

    fn file_id_of_entry(&self, entry_ix: usize) -> Option<String> {
        AppView::file_id_of_entry(self, entry_ix)
    }
}

impl RawPort for AppView {
    fn raw_sections(&self) -> Vec<RawSection> {
        AppView::raw_sections(self)
    }

    fn forget_file(&mut self, file_id: &str) {
        AppView::forget_file(self, file_id)
    }

    fn forget_raw_state(&mut self, file_id: &str) {
        AppView::forget_raw_state(self, file_id)
    }

    fn flush_scratch_saves(&mut self) {
        AppView::flush_scratch_saves(self)
    }

    fn reparse_edited_scratch_files(&mut self) {
        AppView::reparse_edited_scratch_files(self)
    }

    fn reapply_markers(&mut self) {
        AppView::reapply_markers(self)
    }

    fn run_raw_search(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::run_raw_search(self, cx.cx)
    }

    fn raw_jump_next(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::raw_jump_next(self, cx.cx)
    }

    fn raw_jump_prev(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::raw_jump_prev(self, cx.cx)
    }

    fn update_raw_highlights(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::update_raw_highlights(self, cx.cx)
    }

    fn note_recent_color(&mut self, color: HighlightColor) {
        AppView::note_recent_color(self, color)
    }

    fn toggle_view_mode(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::toggle_view_mode(self, cx.cx)
    }
}

impl QueryPort for AppView {
    fn apply_filters_and_refresh(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::apply_filters_and_refresh(self, cx.cx)
    }

    fn apply_filter_change(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::apply_filter_change(self, cx.cx)
    }

    fn apply_rows_appended(&mut self, from: usize, cx: &mut GpuiCx<'_>) {
        AppView::apply_rows_appended(self, from, cx.cx)
    }

    fn sync_view_index(&mut self) {
        AppView::sync_view_index(self)
    }

    fn rebuild_space_index(&mut self) {
        AppView::rebuild_space_index(self)
    }

    fn jump_to_row(&mut self, vis_pos: usize, cx: &mut GpuiCx<'_>) {
        AppView::jump_to_row(self, vis_pos, cx.cx)
    }

    fn jump_next_match(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::jump_next_match(self, cx.cx)
    }

    fn jump_prev_match(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::jump_prev_match(self, cx.cx)
    }

    fn search_text_changed(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::search_text_changed(self, cx.cx)
    }

    fn find_matches(&mut self, jump: bool, cx: &mut GpuiCx<'_>) {
        AppView::find_matches(self, jump, cx.cx)
    }

    fn supersede_search_scan(&mut self) {
        AppView::supersede_search_scan(self)
    }

    fn record_search_history(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::record_search_history(self, cx.cx)
    }

    fn activate_search(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::activate_search(self, cx.window, cx.cx)
    }

    fn text_highlights(&self) -> &[TextHighlight] {
        AppView::text_highlights(self)
    }

    fn highlight_rules(&self) -> &[HighlightRule] {
        AppView::highlight_rules(self)
    }

    fn add_text_highlight(&mut self, text: &str, color: HighlightColor, cx: &mut GpuiCx<'_>) {
        AppView::add_text_highlight(self, text, color, cx.cx)
    }

    fn apply_bar_color(&mut self, color: HighlightColor, everywhere: bool, cx: &mut GpuiCx<'_>) {
        AppView::apply_bar_color(self, color, everywhere, cx.cx)
    }

    fn drop_go_to_notice(&mut self) {
        AppView::drop_go_to_notice(self)
    }

    fn open_go_to_line(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::open_go_to_line(self, cx.window, cx.cx)
    }

    fn rule_form_add_custom(&mut self, text: &str, cx: &mut GpuiCx<'_>) -> bool {
        AppView::rule_form_add_custom(self, text, cx.cx)
    }
}

impl HistogramPort for AppView {
    fn refresh_histogram(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::refresh_histogram(self, cx.cx)
    }
}

impl FocusPort for AppView {
    fn refresh_focus(&mut self) {
        AppView::refresh_focus(self)
    }

    fn extend_focus(&mut self, matches_before: usize, pass_before: usize) {
        AppView::extend_focus(self, matches_before, pass_before)
    }

    fn goto_entry(&mut self, entry_ix: usize, origin: Origin, cx: &mut GpuiCx<'_>) {
        AppView::goto_entry(self, entry_ix, origin, cx.cx)
    }

    fn current_line(&self) -> Option<LineRef> {
        AppView::current_line(self)
    }

    fn set_current_line(&mut self, line: LineRef, origin: Origin, cx: &mut GpuiCx<'_>) {
        AppView::set_current_line(self, line, origin, cx.cx)
    }

    fn line_ref_of_entry(&self, entry_ix: usize) -> Option<LineRef> {
        AppView::line_ref_of_entry(self, entry_ix)
    }

    fn entry_of_line_ref(&self, line: &LineRef) -> Option<usize> {
        AppView::entry_of_line_ref(self, line)
    }

    fn active_search_mut(&mut self) -> &mut SearchState {
        AppView::active_search_mut(self)
    }

    fn on_focus_find_changed(&mut self, text: &str, cx: &mut GpuiCx<'_>) {
        AppView::on_focus_find_changed(self, text, cx.cx)
    }

    fn flush_focus_find(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::flush_focus_find(self, cx.cx)
    }

    fn focus_find_next(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::focus_find_next(self, cx.cx)
    }

    fn focus_find_prev(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::focus_find_prev(self, cx.cx)
    }

    fn toggle_find_filter(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::toggle_find_filter(self, cx.cx)
    }

    fn toggle_focus_pane(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::toggle_focus_pane(self, cx.cx)
    }

    fn toggle_filter_builder(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::toggle_filter_builder(self, cx.cx)
    }

    fn adopt_view_selection(&mut self) {
        AppView::adopt_view_selection(self)
    }

    fn apply_current_line(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::apply_current_line(self, cx.cx)
    }

    fn copy_focus_pane_lines(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::copy_focus_pane_lines(self, cx.cx)
    }

    fn save_focus_pane_lines(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::save_focus_pane_lines(self, cx.cx)
    }

    fn move_focus_to_window(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::move_focus_to_window(self, cx.window, cx.cx)
    }

    fn sync_search_input(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::sync_search_input(self, cx.window, cx.cx)
    }
}

impl SourcesPort for AppView {
    type TopAnchor = super::live::TopAnchor;

    fn active_space_is_live(&self) -> bool {
        AppView::active_space_is_live(self)
    }

    fn is_dormant_tab(&self, index: usize) -> bool {
        AppView::is_dormant_tab(self, index)
    }

    fn drop_unused_remote_caches(&mut self) {
        AppView::drop_unused_remote_caches(self)
    }

    fn delete_copy_of(&mut self, file: &LogFile) {
        AppView::delete_copy_of(self, file)
    }

    fn release_servers_without_open_tabs(&mut self) {
        AppView::release_servers_without_open_tabs(self)
    }

    fn top_row_anchor(&self) -> Option<Self::TopAnchor> {
        AppView::top_row_anchor(self)
    }

    fn restore_top_anchor(&mut self, anchor: Option<Self::TopAnchor>) {
        AppView::restore_top_anchor(self, anchor)
    }

    fn hold_info(&self, file_id: &str) -> Option<HoldInfo> {
        AppView::hold_info(self, file_id)
    }

    fn toggle_follow(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::toggle_follow(self, cx.cx)
    }

    fn toggle_pause(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::toggle_pause(self, cx.cx)
    }

    fn request_clear_current_file(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::request_clear_current_file(self, cx.cx)
    }

    fn open_servers_dialog(&mut self, cx: &mut GpuiCx<'_>) {
        AppView::open_servers_dialog(self, cx.cx)
    }

    fn copies_root(&self) -> PathBuf {
        AppView::copies_root(self)
    }

    fn archive_cache_root(&self) -> PathBuf {
        AppView::archive_cache_root(self)
    }

    fn copy_dirs_in_use(&self) -> HashSet<PathBuf> {
        AppView::copy_dirs_in_use(self)
    }

    fn archive_dirs_in_use(&self) -> HashSet<PathBuf> {
        AppView::archive_dirs_in_use(self)
    }
}

impl SettingsPort for AppView {
    fn text_scale(&self) -> TextScale {
        AppView::text_scale(self)
    }

    fn sync_view_columns(&mut self) {
        AppView::sync_view_columns(self)
    }

    fn sync_pane_columns(&mut self) {
        AppView::sync_pane_columns(self)
    }

    fn column_shown(&self, key: &str) -> bool {
        AppView::column_shown(self, key)
    }

    fn read_detected_fields(&mut self) {
        AppView::read_detected_fields(self)
    }

    fn apply_log_formats(&mut self, space: &LogSpace) {
        AppView::apply_log_formats(self, space)
    }

    fn wanted_formats(&self, space: &LogSpace) -> Vec<(String, Option<String>)> {
        AppView::wanted_formats(self, space)
    }

    fn line_config(&mut self) -> Arc<LineConfig> {
        AppView::line_config(self)
    }

    fn unread_filter_notice(&self) -> Option<FocusPaneNotice> {
        AppView::unread_filter_notice(self)
    }

    fn execute_command(&mut self, command: Command, cx: &mut GpuiCx<'_>) {
        AppView::execute_command(self, command, cx.window, cx.cx)
    }

    fn close_top_dialog(&mut self, cx: &mut GpuiCx<'_>) -> bool {
        AppView::close_top_dialog(self, cx.cx)
    }
}
