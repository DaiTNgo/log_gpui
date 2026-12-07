//! The Focus Pane in the GPUI app: Focus Tabs, the lines the open tab lists,
//! Focus Find, the line the view and the pane agree on, and the pane's
//! height. The state and the steps are `log_core::ui_model::focus` and
//! `AppModel` (`app/model/focus.rs`); this file asks the Raw View and the
//! other groups for what the steps need (`raw_sections`, the views' scroll
//! handles) and turns the steps' results into GPUI effects (scroll, clipboard,
//! timers).

use super::AppView;
use super::model::focus::FindFilterStep;
use crate::app::raw::RawSection;
use crate::focus::{FocusPaneNotice, FocusRow, LineRef};
use crate::search::SearchState;
use crate::text_selection::TextPos;
use crate::workspace::working_set::ViewMode;
use gpui::{Context, Pixels, Point, ScrollStrategy, Window};
use log_core::ui_model::focus::{FindEdit, PaneRelease, pane};
use log_core::ui_model::ports::FocusPort as _;

pub use log_core::ui_model::focus::Origin;

impl AppView {
    // ── The open tab ────────────────────────────────────────────────────────

    pub fn active_search(&self) -> &SearchState {
        self.model.active_search()
    }

    pub fn active_search_mut(&mut self) -> &mut SearchState {
        self.model.focus.focus.search_mut()
    }

    // ── Lines ───────────────────────────────────────────────────────────────

    /// The line an entry of the Parsed View is.
    pub fn line_ref_of_entry(&self, entry_ix: usize) -> Option<LineRef> {
        self.model.line_ref_of_entry(entry_ix)
    }

    /// The entry of the Parsed View a line is, if the view has it.
    pub fn entry_of_line_ref(&self, line: &LineRef) -> Option<usize> {
        self.model.entry_of_line_ref(line)
    }

    /// The row of the open view a line is: an entry of the Parsed View or a
    /// line of a File Section of the Raw View.
    pub fn focus_row_of_line(&self, line: &LineRef, sections: &[RawSection]) -> Option<FocusRow> {
        self.model.focus_row_of_line(line, sections)
    }

    /// The line a row of the pane is.
    pub fn line_of_focus_row(&self, row: FocusRow, sections: &[RawSection]) -> Option<LineRef> {
        self.model.line_of_focus_row(row, sections)
    }

    /// The sections of the Raw View, empty in the Parsed View.
    fn sections_if_raw(&self) -> Vec<RawSection> {
        if self.model.view.view_mode == ViewMode::Raw { self.raw_sections() } else { Vec::new() }
    }

    // ── Rows of the open tab ────────────────────────────────────────────────

    /// Work out the lines the open tab lists and the Focus Find hits among
    /// them. The tab's current line stays whatever it was.
    pub fn refresh_focus(&mut self) {
        let sections = self.sections_if_raw();
        self.model.refresh_focus_with(&sections);
    }

    /// Switch the open tab's Find Filter on or off, keeping the user's place:
    /// switched on, a current line it drops moves to the nearest kept row
    /// (above, else below); switched off, the current line stays and the pane
    /// centers it among the restored rows.
    pub fn toggle_find_filter(&mut self, cx: &mut Context<Self>) {
        let sections = self.sections_if_raw();
        match self.model.toggle_find_filter_step(&sections) {
            FindFilterStep::GotoRow(index) => {
                self.goto_pane_row(index, Origin::Jump, cx);
                return;
            }
            FindFilterStep::CenterRow(index) => self.focus_scroll.scroll_to_item_strict(index, ScrollStrategy::Center),
            FindFilterStep::ScrollToCurrent => self.scroll_pane_to_current(),
        }
        cx.notify();
    }

    /// `refresh_focus` after rows were appended to the view: the pane lists
    /// the new Matches (or, with no Search Expression, the new rows that pass
    /// Filter), after the rows it had. `matches_before` and `pass_before`
    /// are how many Matches and rows passing Filter there were before.
    pub(crate) fn extend_focus(&mut self, matches_before: usize, pass_before: usize) {
        if self.model.view.view_mode != ViewMode::Parsed {
            return self.refresh_focus();
        }
        self.model.extend_focus_parsed(matches_before, pass_before);
    }

    /// Called when lines are appended to the open view (tail). Filter and
    /// Search are evaluated again over the whole view, and the tab's current
    /// line stays when it is still listed.
    pub fn on_entries_appended(&mut self, cx: &mut Context<Self>) {
        self.apply_filters_and_refresh(cx);
    }

    // ── Current line ────────────────────────────────────────────────────────

    /// The line the open tab considers current.
    pub fn current_line(&self) -> Option<LineRef> {
        self.model.current_line()
    }

    /// Make `line` the current line of the open tab: the view selects it, the
    /// pane selects it when it lists it, and whichever side did not originate
    /// the change scrolls to it.
    pub fn set_current_line(&mut self, line: LineRef, origin: Origin, cx: &mut Context<Self>) {
        self.drop_go_to_notice();
        let file_id = line.file_id.clone();
        let moved = self.model.move_current_line(line, origin);
        if let Some(ix) = moved.scroll_view_to {
            self.scroll_handle.scroll_to_item(ix, ScrollStrategy::Center);
        }
        if let Some((_, raw_line)) = moved.reveal_raw {
            let sections = self.raw_sections();
            if let Some(section) = sections.iter().position(|s| *s.file_id == *file_id) {
                self.reveal_raw_line(section, raw_line, cx);
                self.flash_raw_line(&file_id, raw_line, cx);
            }
        }
        if moved.scroll_pane {
            self.scroll_pane_to_current();
        }
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Select an entry of the Parsed View as the current line.
    pub fn goto_entry(&mut self, entry_ix: usize, origin: Origin, cx: &mut Context<Self>) {
        match self.line_ref_of_entry(entry_ix) {
            Some(line) => self.set_current_line(line, origin, cx),
            None => {
                if self.model.select_entry_without_line(entry_ix, origin, std::time::Instant::now()) {
                    self.scroll_handle.scroll_to_item(entry_ix, ScrollStrategy::Center);
                }
                cx.notify();
            }
        }
    }

    /// Select a row of the pane as the current line.
    pub fn goto_pane_row(&mut self, index: usize, origin: Origin, cx: &mut Context<Self>) {
        let sections = self.sections_if_raw();
        if let Some(line) = self.model.select_pane_row(index, &sections) {
            self.set_current_line(line, origin, cx);
        }
    }

    /// Index in the pane of the row the current line is, when the pane lists it.
    pub fn pane_selected_index(&self) -> Option<usize> {
        self.model.pane_selected_index(&self.sections_if_raw())
    }

    /// Scroll the pane to the current line, or to the nearest listed line
    /// before it when the tab does not list it.
    pub fn scroll_pane_to_current(&mut self) {
        let sections = self.sections_if_raw();
        if let Some(i) = self.model.pane_scroll_target(&sections) {
            self.focus_scroll.scroll_to_item(i, ScrollStrategy::Center);
        }
    }

    /// Select the current line in the view (after a view or tab change) and
    /// bring it into sight, when the open tab lists it. Otherwise the view
    /// keeps its own selection and the tab follows it.
    pub fn apply_current_line(&mut self, cx: &mut Context<Self>) {
        let sections = self.sections_if_raw();
        match self.model.listed_current_line(&sections) {
            Some(line) => self.set_current_line(line, Origin::Jump, cx),
            None => self.adopt_view_selection(),
        }
    }

    /// Make the open tab's current line the one the view has selected.
    pub fn adopt_view_selection(&mut self) {
        self.model.adopt_view_selection();
    }

    // ── Focus Tabs ──────────────────────────────────────────────────────────

    /// Work out again what the open tab shows after another tab opened.
    fn after_focus_tab_changed(&mut self, cx: &mut Context<Self>) {
        self.model.mark_focus_tab_changed();
        match self.model.view.view_mode {
            ViewMode::Parsed => {
                self.supersede_search_scan();
                self.active_search_mut().reparse();
                self.find_matches(false, cx);
            }
            ViewMode::Raw => {
                self.run_raw_search_keep_position(cx);
            }
        }
        self.refresh_focus();
        self.apply_current_line(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn switch_focus_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.model.switch_focus_tab_state(index) {
            self.after_focus_tab_changed(cx);
        }
    }

    /// "+": a new tab opens with the Search Expression now in the toolbar, so
    /// the field keeps its text; the cursor goes to the Search field to edit it.
    pub fn add_focus_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model.add_focus_tab_state();
        self.after_focus_tab_changed(cx);
        self.sync_search_input(window, cx);
        self.search_input.update(cx, |state, cx| state.focus(window, cx));
    }

    pub fn close_focus_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.model.close_focus_tab_state(index) {
            None => {}
            Some(true) => self.after_focus_tab_changed(cx),
            Some(false) => {
                self.schedule_session_save(cx);
                cx.notify();
            }
        }
    }

    // ── Focus Find ──────────────────────────────────────────────────────────

    /// The Focus Find field's text changed. The text is parsed at once; the
    /// hits are found once the typing pauses (`SEARCH_DEBOUNCE`), only for
    /// the last text.
    pub fn on_focus_find_changed(&mut self, text: &str, cx: &mut Context<Self>) {
        let edit = self.model.focus.focus_find_typed(text);
        self.after_focus_find_edit(edit, cx);
    }

    /// Do what an edit of the Focus Find text asks: find the hits now, or
    /// when the typing pauses.
    fn after_focus_find_edit(&mut self, edit: FindEdit, cx: &mut Context<Self>) {
        match edit {
            FindEdit::FindNow => self.flush_focus_find(cx),
            FindEdit::FindAfterPause { generation } => {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(super::search::SEARCH_DEBOUNCE).await;
                    this.update(cx, |this, cx| {
                        if this.model.focus.find_debounce_due(generation) {
                            this.flush_focus_find(cx);
                        }
                    })
                    .ok();
                })
                .detach();
                cx.notify();
            }
        }
    }

    /// Find the hits of the typed text now, if they are not found yet.
    pub fn flush_focus_find(&mut self, cx: &mut Context<Self>) {
        let Some(reset) = self.model.focus.take_pending_find() else { return };
        self.record_find_history(cx);
        let sections = self.sections_if_raw();
        if self.model.find_hits_now(reset, &sections) {
            // The rows the tab lists change with the text.
            self.refresh_focus();
        }
        if let Some(row) = self.model.focus.focus.find().current_row() {
            self.goto_pane_row(row, Origin::Jump, cx);
        }
        self.schedule_session_save(cx);
        cx.notify();
    }

    // ── Recent Find expressions ─────────────────────────────────────────────

    /// The Recent Find expressions of the active Project, newest first.
    pub fn find_history(&self) -> Vec<String> {
        self.model.find_history()
    }

    /// Remember the expression in the Focus Find field when it parses; while
    /// the user goes on typing it, it replaces the one recorded at the last
    /// pause. Not while stepping through the history.
    pub fn record_find_history(&mut self, cx: &mut Context<Self>) {
        if self.model.record_find_history_step() {
            self.schedule_session_save(cx);
        }
    }

    /// ↑ (`older`) or ↓ in the Focus Find field: step through the Recent Find
    /// expressions while the field is empty or already showing one. Returns
    /// whether the key was taken.
    pub fn step_find_history(&mut self, older: bool, cx: &mut Context<Self>) -> bool {
        let Some(text) = self.model.step_find_history_step(older) else { return false };
        self.show_find_text(&text, cx);
        true
    }

    /// Escape while stepping through Recent Find expressions: back to what
    /// was typed. Returns whether it was stepping.
    pub fn leave_find_history(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(typed) = self.model.focus.leave_find_history() else { return false };
        self.show_find_text(&typed, cx);
        true
    }

    /// Find a Recent Find expression picked from the list.
    pub fn pick_find_history(&mut self, expression: &str, cx: &mut Context<Self>) {
        self.model.focus.pick_find_history();
        self.show_find_text(expression, cx);
    }

    pub fn remove_find_history(&mut self, expression: &str, cx: &mut Context<Self>) {
        self.model.remove_find_history_step(expression);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Put `text` in the Focus Find field (written from the open tab at the
    /// next render) and find it now, as typing and pausing would.
    fn show_find_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.model.focus.focus_find_dirty = true;
        let edit = self.model.focus.apply_focus_find_text(text);
        self.after_focus_find_edit(edit, cx);
        self.flush_focus_find(cx);
    }

    pub fn focus_find_next(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.model.focus.focus.find_mut().next_hit() {
            self.goto_pane_row(row, Origin::Jump, cx);
        }
    }

    pub fn focus_find_prev(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.model.focus.focus.find_mut().prev_hit() {
            self.goto_pane_row(row, Origin::Jump, cx);
        }
    }

    /// Show the open tab's Focus Find text in its field. Called from `render`.
    pub fn sync_focus_find_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.model.focus.focus_find_dirty {
            return;
        }
        self.model.focus.focus_find_dirty = false;
        let query = self.model.focus.focus.find().query.clone();
        self.focus_find_input.update(cx, |state, cx| {
            state.set_value(gpui::SharedString::from(query), window, cx);
        });
    }

    // ── Pane layout ─────────────────────────────────────────────────────────

    /// What the Focus Pane says while it lists no lines; `None` when it
    /// lists some.
    pub fn focus_pane_notice(&self) -> Option<FocusPaneNotice> {
        self.model.focus_pane_notice_with(|| self.unread_filter_notice())
    }

    /// The Match counter beside the Search field.
    pub fn match_counter_label(&self) -> String {
        self.model.match_counter_label()
    }

    /// Whether there is anything to list: a Filter (Parsed View) or a Search
    /// Expression in any Focus Tab. The pane is not shown without it.
    pub fn focus_pane_has_content(&self) -> bool {
        self.model.focus_pane_has_content()
    }

    /// Whether the Focus Pane is in sight listing lines: docked and open, or
    /// in the Focus Window.
    pub fn focus_pane_shows_lines(&self) -> bool {
        self.focus_pane_has_content()
            && (self.focus_window.is_some()
                || (self.model.workspace.workspace_state.focus_pane.visible && self.active_tab_is_log_file()))
    }

    /// Expand the pane when a Filter or Search Expression appears. Called from
    /// `render`; a pane the user collapsed stays collapsed until the next time
    /// there is something to list.
    pub fn sync_focus_pane_visibility(&mut self, cx: &mut Context<Self>) {
        if self.model.sync_focus_pane_visibility() {
            self.schedule_session_save(cx);
        }
    }

    pub fn toggle_focus_pane(&mut self, cx: &mut Context<Self>) {
        // In the Focus Window the pane cannot be hidden; bring the window up.
        if self.activate_focus_window(cx) {
            return;
        }
        self.model.workspace.workspace_state.focus_pane.toggle();
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Height the pane gets in a window `viewport_height` tall, leaving the
    /// view its minimum.
    pub fn focus_pane_height(&self, viewport_height: f32) -> f32 {
        pane::focus_pane_height(
            &self.model.workspace.workspace_state.focus_pane,
            viewport_height,
            crate::ui::focus_pane::COLLAPSED_HEIGHT,
        )
    }

    pub fn start_resizing_focus_pane(&mut self, cx: &mut Context<Self>) {
        pane::start_resizing(&mut self.model.workspace.workspace_state.focus_pane);
        cx.notify();
    }

    /// The handle was dragged to window y `y`: the pane reaches from there to
    /// the status bar.
    pub fn update_focus_pane_resize(&mut self, y: Pixels, viewport_height: f32, cx: &mut Context<Self>) {
        pane::update_resize(&mut self.model.workspace.workspace_state.focus_pane, f32::from(y), viewport_height);
        cx.notify();
    }

    pub fn finish_resizing_focus_pane(&mut self, cx: &mut Context<Self>) {
        if pane::finish_resizing(&mut self.model.workspace.workspace_state.focus_pane) {
            self.schedule_session_save(cx);
            cx.notify();
        }
    }

    pub fn reset_focus_pane_height(&mut self, cx: &mut Context<Self>) {
        pane::reset_height(&mut self.model.workspace.workspace_state.focus_pane);
        self.schedule_session_save(cx);
        cx.notify();
    }

    // ── Selecting text in the pane ──────────────────────────────────────────

    /// Where a pointer at window position `at` is in the pane's rows: the
    /// pane row (kept inside the rows listed) and the byte of its line.
    fn pane_pos_at(&self, at: Point<Pixels>, window: &Window, cx: &gpui::App) -> Option<TextPos> {
        let total = self.model.focus.focus_rows.len();
        if total == 0 {
            return None;
        }
        let bounds = self.pane_bounds.get();
        let offset = self.focus_scroll.0.borrow().base_handle.offset();
        let row_h = self.text_scale().row_height();
        let y = f32::from(at.y - bounds.origin.y) - f32::from(offset.y);
        let row = ((y / row_h).floor().max(0.0) as usize).min(total - 1);
        if let Some(layout) = self.pane_columns() {
            // The same columns as the view, none pinned, scrolled with the pane.
            let entry = match self.model.focus.focus_rows.get(row) {
                Some(crate::focus::FocusRow::Entry(ix)) => self.rows().get(*ix)?,
                _ => return None,
            };
            let hit = crate::ui::cells::hit_cell(&layout, f32::from(at.x - bounds.origin.x), -f32::from(offset.x));
            let font = self.text_scale().font_size();
            let byte = crate::ui::cells::byte_for_hit(&entry, hit, |text, x| {
                crate::ui::mono::index_for_x(text, x, font, window, cx)
            });
            return Some(TextPos::new(row, byte));
        }
        let parsed = self.model.view.view_mode == ViewMode::Parsed;
        let x = f32::from(at.x - bounds.origin.x)
            - f32::from(offset.x)
            - crate::ui::focus_pane::text_offset(parsed, self.pane_shows_source());
        let sections = self.sections_if_raw();
        let text = self.model.pane_row_text(row, &sections);
        let byte = crate::ui::mono::index_for_x(&text, x, self.text_scale().font_size(), window, cx);
        Some(TextPos::new(row, byte))
    }

    /// The view's columns when the pane shows them (the Parsed View), read
    /// in place. What the pane draws does not depend on which are pinned.
    pub fn pane_layout(&self) -> Option<&crate::column::ColumnLayoutState> {
        self.model.pane_layout()
    }

    /// The columns the pane shows in the Parsed View: the view's, with none
    /// pinned (the pane scrolls as one). `None` in the Raw View. A copy: for
    /// hit-testing a click, not for a frame.
    pub fn pane_columns(&self) -> Option<crate::column::ColumnLayoutState> {
        self.model.pane_columns()
    }

    /// Whether the pane names the Source File of each line (the Raw View;
    /// the Parsed View has the Source Column when it is turned on).
    pub fn pane_shows_source(&self) -> bool {
        self.model.pane_shows_source()
    }

    pub fn start_pane_selection(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        self.model.view.text_selection = None;
        self.model.query.color_bar = None;
        let pos = self.pane_pos_at(at, window, cx);
        self.model.focus.start_pane_selection(pos);
        cx.notify();
    }

    pub fn drag_pane_selection(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if !self.model.focus.pane_selecting {
            return;
        }
        let pos = self.pane_pos_at(at, window, cx);
        self.model.focus.drag_pane_selection(pos);
        cx.notify();
    }

    /// The button went up: a drag leaves a selection, a plain click makes the
    /// row under the pointer the current line.
    pub fn finish_pane_selection(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if !self.model.focus.pane_selecting {
            return;
        }
        let pos = self.pane_pos_at(at, window, cx);
        if let PaneRelease::Click { row } = self.model.focus.finish_pane_selection(pos) {
            self.goto_pane_row(row, Origin::Pane, cx);
        }
        cx.notify();
    }

    /// The stored text of the pane's selection, one line per row listed.
    pub fn pane_selected_text(&self) -> Option<String> {
        let sections = self.sections_if_raw();
        self.model.pane_selected_text(&sections)
    }

    /// ⌘C with text selected in the pane.
    pub fn copy_pane_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.pane_selected_text() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
    }
}

impl AppView {
    /// The lines the open Focus Tab lists, as text to take out: each one's
    /// stored text in view order, the Continuation Lines of a listed line
    /// with it, one per line. In a Log Space of several files whose Focus
    /// Pane shows the Source Column, each line starts with its file's name.
    /// Also how many lines the text holds.
    pub fn focus_pane_export(&self) -> (String, usize) {
        let sections = if self.model.pane_lists_raw_rows() { self.raw_sections() } else { Vec::new() };
        self.model.focus_pane_export_with(&sections, self.column_shown("source"))
    }

    /// Put the lines the Focus Pane lists on the clipboard.
    pub fn copy_focus_pane_lines(&mut self, cx: &mut Context<Self>) {
        let (text, count) = self.focus_pane_export();
        self.model.workspace.notice = Some(pane::copied_notice(count));
        if count > 0 {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
        cx.notify();
    }

    /// Write the lines the Focus Pane lists to a `.log` file the user picks.
    pub fn save_focus_pane_lines(&mut self, cx: &mut Context<Self>) {
        let (text, count) = self.focus_pane_export();
        if count == 0 {
            self.model.workspace.notice = Some(pane::copied_notice(0));
            cx.notify();
            return;
        }
        let name = format!("{}-focus.log", self.active_space().map_or("lines", |s| s.name.as_str()));
        cx.spawn(async move |this, cx| {
            let Some(handle) = rfd::AsyncFileDialog::new().set_file_name(&name).save_file().await else { return };
            let result = std::fs::write(handle.path(), text);
            this.update(cx, |this, cx| {
                let saved = result.map(|()| handle.path()).map_err(|e| e.to_string());
                this.model.workspace.notice = Some(pane::saved_notice(count, saved));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
