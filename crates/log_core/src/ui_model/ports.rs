//! The frozen cross-group ports (P0.4 of migrate-to-native-shell).
//!
//! Tasks 3.2 to 3.8 each move their part of `AppView` into the model. They
//! reach each other only through these seven traits, whose method names are
//! the names the legacy code already uses, so no call site changes. A group
//! may not rename a method or change a signature: it fills in the `AppModel`
//! impl of the traits it owns (the directory in the heading of each trait).
//!
//! `Cx` is `WithCx::Cx<'_>`: for `AppModel` it is `ui_model::Cx<AppModel>`;
//! for the legacy `AppView` it is `GpuiCx` (a `Window` and a `Context`),
//! which lets `AppView` implement the same traits by delegating to its own
//! methods. Methods that took a `Window` in GPUI (`activate_search`,
//! `open_go_to_line`, `move_focus_to_window`, `sync_search_input`,
//! `execute_command`) take only the `Cx` here: the model asks for focus with
//! `Effect::Focus`, and the GPUI `Cx` carries the window.

use super::focus::Origin;
use super::sources::HoldInfo;
use super::view::RawSection;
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

/// What a command is given besides `&mut self`.
pub trait WithCx {
    type Cx<'a>;
}

/// Task 3.2 (`ui_model/workspace`): tabs, the Project, the open view.
pub trait OpenViewPort: WithCx {
    fn rows(&self) -> BoundRows<'_>;
    fn rows_snapshot(&self) -> Vec<LogEntry>;
    fn active_project(&self) -> Option<&Project>;
    fn active_project_mut(&mut self) -> Option<&mut Project>;
    fn active_space(&self) -> Option<&LogSpace>;
    fn active_target(&self) -> Option<TabTarget>;
    fn active_tab_is_log_file(&self) -> bool;
    fn empty_canvas(&self) -> Option<EmptyCanvas>;
    fn schedule_session_save(&mut self, cx: &mut Self::Cx<'_>);
    fn persist_active_session(&mut self);
    fn refresh_after_space_change(&mut self, cx: &mut Self::Cx<'_>);
    fn rebuild_open_view_keeping_position(&mut self, cx: &mut Self::Cx<'_>);
    fn read_rows_soon(&mut self, rows: Vec<usize>, cx: &mut Self::Cx<'_>);
    /// Whether files read again (the Line Index went stale).
    fn read_indexed_again_if_stale(&mut self) -> bool;
    fn active_file_ids(&self) -> HashSet<String>;
    fn file_id_of_entry(&self, entry_ix: usize) -> Option<String>;
}

/// Task 3.3 (`ui_model/view`): Raw View, Scratch files, Markers.
pub trait RawPort: WithCx {
    fn raw_sections(&self) -> Vec<RawSection>;
    fn forget_file(&mut self, file_id: &str);
    fn forget_raw_state(&mut self, file_id: &str);
    fn flush_scratch_saves(&mut self);
    fn reparse_edited_scratch_files(&mut self);
    fn reapply_markers(&mut self);
    fn run_raw_search(&mut self, cx: &mut Self::Cx<'_>);
    fn raw_jump_next(&mut self, cx: &mut Self::Cx<'_>);
    fn raw_jump_prev(&mut self, cx: &mut Self::Cx<'_>);
    fn update_raw_highlights(&mut self, cx: &mut Self::Cx<'_>);
    fn note_recent_color(&mut self, color: HighlightColor);
    fn toggle_view_mode(&mut self, cx: &mut Self::Cx<'_>);
}

/// Task 3.4 (`ui_model/query`): Filter, Search, Highlight, Go To.
pub trait QueryPort: WithCx {
    fn apply_filters_and_refresh(&mut self, cx: &mut Self::Cx<'_>);
    fn apply_filter_change(&mut self, cx: &mut Self::Cx<'_>);
    fn apply_rows_appended(&mut self, from: usize, cx: &mut Self::Cx<'_>);
    fn sync_view_index(&mut self);
    fn rebuild_space_index(&mut self);
    fn jump_to_row(&mut self, vis_pos: usize, cx: &mut Self::Cx<'_>);
    fn jump_next_match(&mut self, cx: &mut Self::Cx<'_>);
    fn jump_prev_match(&mut self, cx: &mut Self::Cx<'_>);
    fn search_text_changed(&mut self, cx: &mut Self::Cx<'_>);
    fn find_matches(&mut self, jump: bool, cx: &mut Self::Cx<'_>);
    fn supersede_search_scan(&mut self);
    fn record_search_history(&mut self, cx: &mut Self::Cx<'_>);
    /// Focus the Search field (GPUI: `activate_search(window, cx)`).
    fn activate_search(&mut self, cx: &mut Self::Cx<'_>);
    fn text_highlights(&self) -> &[TextHighlight];
    fn highlight_rules(&self) -> &[HighlightRule];
    fn add_text_highlight(&mut self, text: &str, color: HighlightColor, cx: &mut Self::Cx<'_>);
    fn apply_bar_color(&mut self, color: HighlightColor, everywhere: bool, cx: &mut Self::Cx<'_>);
    fn drop_go_to_notice(&mut self);
    /// Open the Go to bar (GPUI: `open_go_to_line(window, cx)`).
    fn open_go_to_line(&mut self, cx: &mut Self::Cx<'_>);
    /// `true` if `text` was added (the field is cleared then).
    fn rule_form_add_custom(&mut self, text: &str, cx: &mut Self::Cx<'_>) -> bool;
}

/// Task 3.5 (`ui_model/histogram`): the Time Histogram.
pub trait HistogramPort: WithCx {
    fn refresh_histogram(&mut self, cx: &mut Self::Cx<'_>);
}

/// Task 3.6 (`ui_model/focus`): Focus Pane, Focus Window, panels.
pub trait FocusPort: WithCx {
    fn refresh_focus(&mut self);
    fn extend_focus(&mut self, matches_before: usize, pass_before: usize);
    fn goto_entry(&mut self, entry_ix: usize, origin: Origin, cx: &mut Self::Cx<'_>);
    fn current_line(&self) -> Option<LineRef>;
    fn set_current_line(&mut self, line: LineRef, origin: Origin, cx: &mut Self::Cx<'_>);
    fn line_ref_of_entry(&self, entry_ix: usize) -> Option<LineRef>;
    fn entry_of_line_ref(&self, line: &LineRef) -> Option<usize>;
    fn active_search_mut(&mut self) -> &mut SearchState;
    fn on_focus_find_changed(&mut self, text: &str, cx: &mut Self::Cx<'_>);
    fn flush_focus_find(&mut self, cx: &mut Self::Cx<'_>);
    fn focus_find_next(&mut self, cx: &mut Self::Cx<'_>);
    fn focus_find_prev(&mut self, cx: &mut Self::Cx<'_>);
    fn toggle_find_filter(&mut self, cx: &mut Self::Cx<'_>);
    fn toggle_focus_pane(&mut self, cx: &mut Self::Cx<'_>);
    fn toggle_filter_builder(&mut self, cx: &mut Self::Cx<'_>);
    fn adopt_view_selection(&mut self);
    fn apply_current_line(&mut self, cx: &mut Self::Cx<'_>);
    fn copy_focus_pane_lines(&mut self, cx: &mut Self::Cx<'_>);
    fn save_focus_pane_lines(&mut self, cx: &mut Self::Cx<'_>);
    /// GPUI: `move_focus_to_window(window, cx)`.
    fn move_focus_to_window(&mut self, cx: &mut Self::Cx<'_>);
    /// Write the open tab's query into the Search field (GPUI:
    /// `sync_search_input(window, cx)`).
    fn sync_search_input(&mut self, cx: &mut Self::Cx<'_>);
}

/// Task 3.7 (`ui_model/sources`): Live, Remote, Servers, copies.
pub trait SourcesPort: WithCx {
    /// The row at the top of the view before rows move (GPUI: `TopAnchor`,
    /// which holds pixels; the model's is plain numbers).
    type TopAnchor;

    fn active_space_is_live(&self) -> bool;
    fn is_dormant_tab(&self, index: usize) -> bool;
    fn drop_unused_remote_caches(&mut self);
    fn delete_copy_of(&mut self, file: &LogFile);
    fn release_servers_without_open_tabs(&mut self);
    fn top_row_anchor(&self) -> Option<Self::TopAnchor>;
    fn restore_top_anchor(&mut self, anchor: Option<Self::TopAnchor>);
    fn hold_info(&self, file_id: &str) -> Option<HoldInfo>;
    fn toggle_follow(&mut self, cx: &mut Self::Cx<'_>);
    fn toggle_pause(&mut self, cx: &mut Self::Cx<'_>);
    fn request_clear_current_file(&mut self, cx: &mut Self::Cx<'_>);
    fn open_servers_dialog(&mut self, cx: &mut Self::Cx<'_>);
    fn copies_root(&self) -> PathBuf;
    fn archive_cache_root(&self) -> PathBuf;
    fn copy_dirs_in_use(&self) -> HashSet<PathBuf>;
    fn archive_dirs_in_use(&self) -> HashSet<PathBuf>;
}

/// Task 3.8 (`ui_model/settings`): settings, columns, Log Formats, keymap.
pub trait SettingsPort: WithCx {
    fn text_scale(&self) -> TextScale;
    fn sync_view_columns(&mut self);
    fn sync_pane_columns(&mut self);
    fn column_shown(&self, key: &str) -> bool;
    fn read_detected_fields(&mut self);
    fn apply_log_formats(&mut self, space: &LogSpace);
    fn wanted_formats(&self, space: &LogSpace) -> Vec<(String, Option<String>)>;
    fn line_config(&mut self) -> Arc<LineConfig>;
    fn unread_filter_notice(&self) -> Option<FocusPaneNotice>;
    /// GPUI: `execute_command(command, window, cx)`.
    fn execute_command(&mut self, command: Command, cx: &mut Self::Cx<'_>);
    /// Close the topmost dialog; `false` if none was open.
    fn close_top_dialog(&mut self, cx: &mut Self::Cx<'_>) -> bool;
}
