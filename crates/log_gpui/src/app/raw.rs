//! Logic: Raw View. Each file of the open Log Space is a collapsible File
//! Section showing its text line by line. Read-only files are one
//! virtualized list (`raw_list`); a scratch file shown alone is edited in an
//! editor and saved by itself after a pause.
//!
//! Raw View ignores Filter, so Search here looks at every line of every
//! section, only highlights, and never hides anything.

use super::AppView;
use log_core::ui_model::ports::RawPort;
use crate::raw_view;
use crate::rope;
use crate::palette::{HighlightColor, Tone, text_rgb};
use crate::workspace::log_space::line_hash;
use crate::workspace::working_set::ViewMode;
use gpui::{
    AppContext as _, Context, HighlightStyle, Pixels, Point, Subscription,
    Window, hsla, point, px,
};
use gpui_component::input::{
    EditorState, InputEvent, Position, RangeDecoration, RangeDecorationStyle,
    TextDecoration, TextDecorationCollection,
};
use gpui_component::ActiveTheme as _;
use std::collections::HashMap;
use std::time::Duration;

pub use log_core::ui_model::view::raw_view::SCRATCH_SAVE_DEBOUNCE;

/// A scratch file's editor.
pub struct ScratchEditor {
    pub state: gpui::Entity<EditorState>,
    pub highlights: Option<TextDecorationCollection>,
    /// The lines Syntax Color was last painted on.
    pub syntax_lines: Option<std::ops::Range<usize>>,
    pub _subscription: Subscription,
    /// Re-renders the view when the editor's selection moves, so the color
    /// bar follows it.
    pub _observe: Subscription,
}

pub use log_core::ui_model::view::RawSection;

/// What the Raw View keeps that names a GPUI type, beside the model
/// (`model.view.raw`) on the `AppView`.
pub struct RawGpui {
    /// Scroll of the list of imported lines.
    pub scroll: gpui::UniformListScrollHandle,
    pub editors: HashMap<String, ScratchEditor>,
    /// The line a jump last landed on, flashed in its editor.
    pub flash: Option<gpui_component::input::RangeDecorationCollection>,
    /// Where the list of read-only sections is drawn (task 8.1).
    pub list_bounds: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
}

impl Default for RawGpui {
    fn default() -> Self {
        Self {
            scroll: gpui::UniformListScrollHandle::new(),
            editors: HashMap::new(),
            flash: None,
            list_bounds: Default::default(),
        }
    }
}

impl AppView {
    // ── View mode ───────────────────────────────────────────────────────────

    pub fn set_view_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        if self.model.view.view_mode == mode || !self.active_tab_is_log_file() {
            return;
        }
        self.persist_active_session();
        // A selection and its color bar belong to the view they were made in.
        self.model.query.color_bar = None;
        self.model.view.text_selection = None;
        self.model.view.selecting = false;
        self.model.focus.pane_selection = None;
        self.clear_raw_selections(cx);
        if let Some(tab) = self
            .active_project_mut()
            .and_then(|p| p.working_set.active_tab_mut())
        {
            tab.session.mode = mode;
        }
        // Leaving the Raw View parses the scratch files edited there again.
        self.restore_active_session(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn toggle_view_mode(&mut self, cx: &mut Context<Self>) {
        let next = match self.model.view.view_mode {
            ViewMode::Raw => ViewMode::Parsed,
            ViewMode::Parsed => ViewMode::Raw,
        };
        self.set_view_mode(next, cx);
    }

    // ── Sections ────────────────────────────────────────────────────────────

    /// The sections of the focused tab: every file of a Log Space in the
    /// space's file order, or the one file of a File View.
    pub fn raw_sections(&self) -> Vec<RawSection> {
        self.model.raw_sections()
    }

    pub fn is_section_collapsed(&self, file_id: &str) -> bool {
        self.model.is_section_collapsed(file_id)
    }

    pub fn set_section_collapsed(&mut self, file_id: &str, collapsed: bool, cx: &mut Context<Self>) {
        self.model.set_section_collapsed_flag(file_id, collapsed);
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn toggle_section(&mut self, file_id: &str, cx: &mut Context<Self>) {
        let collapsed = self.is_section_collapsed(file_id);
        self.set_section_collapsed(file_id, !collapsed, cx);
    }

    /// Open a scratch file of the focused Log Space in its own File View, in
    /// the Raw View, to edit it.
    pub fn edit_scratch_file(&mut self, file_id: &str, cx: &mut Context<Self>) {
        let Some(space_id) = self.active_target().and_then(|t| t.space_id().map(str::to_string)) else { return };
        self.open_file_view_tab(&space_id, file_id, cx);
        self.set_view_mode(ViewMode::Raw, cx);
    }

    /// Whether every File Section of the focused tab is collapsed.
    pub fn all_sections_collapsed(&self) -> bool {
        self.model.all_sections_collapsed()
    }

    /// Collapse or expand every File Section of the focused tab.
    pub fn set_all_sections_collapsed(&mut self, collapsed: bool, cx: &mut Context<Self>) {
        self.model.set_all_sections_collapsed_flag(collapsed);
        self.schedule_session_save(cx);
        cx.notify();
    }

    // ── Scratch editors ─────────────────────────────────────────────────────

    /// Create the editors of the open scratch space (needs a window, so it is
    /// called while rendering).
    pub fn sync_raw_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.view.view_mode != ViewMode::Raw {
            return;
        }
        let mut created = false;
        for file_id in std::mem::take(&mut self.model.view.raw.stale) {
            self.model.view.raw.pending_appends.remove(&file_id);
            self.raw_gpui.editors.remove(&file_id);
            self.model.view.raw.last_selection.remove(&file_id);
        }
        let search_focused = gpui::Focusable::focus_handle(self.search_input.read(cx), cx).is_focused(window);
        let mut appended = false;
        for (file_id, text) in std::mem::take(&mut self.model.view.raw.pending_appends) {
            let Some(editor) = self.raw_gpui.editors.get(&file_id) else { continue };
            let sel = editor.state.read(cx).selected_range();
            editor.state.update(cx, |state, cx| {
                use gpui_component::input::RopeExt as _;
                let end = state.text().offset_to_position(state.text().len());
                state.set_cursor_position(end, window, cx);
                state.insert(text, window, cx);
            });
            // The caret moved with the insert; the current line is unchanged.
            self.model.view.raw.last_selection.insert(file_id.clone(), sel);
            appended = true;
        }
        if appended && search_focused {
            self.search_input.update(cx, |state, cx| state.focus(window, cx));
        }
        // Read-only sections are the list (task 8.1): only a section edited
        // here has an editor, and an editor no longer edited (its Log Space
        // gained a file) is dropped. Its text stays in `texts` to be saved.
        let editable: Vec<RawSection> = self.raw_sections().into_iter().filter(|s| s.editable).collect();
        self.raw_gpui.editors.retain(|id, _| editable.iter().any(|s| &s.file_id == id));
        for section in editable {
            if self.raw_gpui.editors.contains_key(&section.file_id) {
                continue;
            }
            // The file is still being read: an editor made now would be empty
            // and its empty text kept (and saved over the file). The frame
            // after the read makes it.
            if !self.model.view.raw.texts.contains_key(&section.file_id) && !self.model.workspace.parsed_files.contains_key(&section.file_id) {
                continue;
            }
            let text = self
                .model.view.raw
                .texts
                .get(&section.file_id)
                .cloned()
                .unwrap_or_else(|| section.lines.all().join("\n"));
            let state = cx.new(|cx| EditorState::new(window, cx).scroll_beyond_last_line(Some(0)).context_menu(false));
            state.update(cx, |state, cx| {
                state.set_value(text.clone(), window, cx);
                state.set_soft_wrap(self.model.view.raw.soft_wrap, window, cx);
            });
            let file_id = section.file_id.clone();
            let editable = section.editable;
            let subscription = cx.subscribe_in(
                &state,
                window,
                move |this: &mut Self, state, event: &InputEvent, _window, cx| {
                    if editable && matches!(event, InputEvent::Change) {
                        let text = state.read(cx).value().to_string();
                        this.on_scratch_edited(&file_id, text, cx);
                    }
                },
            );
            // A new, empty scratch file: the cursor starts in it.
            if section.editable && text.is_empty() && self.model.focus.focus.search().query.is_empty() {
                state.update(cx, |state, cx| state.focus(window, cx));
            }
            if section.editable {
                self.model.view.raw.texts.entry(section.file_id.clone()).or_insert(text);
            }
            // Re-render only when the selection moves (not on every cursor blink).
            let observed_id = section.file_id.clone();
            let observe = cx.observe(&state, move |this, state, cx| {
                let (range, cursor) = {
                    let st = state.read(cx);
                    (st.selected_range(), st.cursor())
                };
                if this.model.view.raw.last_selection.get(&observed_id) != Some(&range) {
                    this.model.view.raw.last_selection.insert(observed_id.clone(), range);
                    // The caret's line is the current line.
                    let count = this
                        .raw_sections()
                        .into_iter()
                        .find(|s| s.file_id == observed_id)
                        .map(|s| s.lines.len());
                    let at = count.and_then(|n| {
                        rope::line_and_byte_in_rope(state.read(cx).text(), cursor, n)
                    });
                    if let Some((line, _)) = at {
                        let line = crate::focus::LineRef::new(observed_id.as_str(), line);
                        if this.current_line().as_ref() != Some(&line) {
                            this.set_current_line(line, super::focus::Origin::View, cx);
                        }
                    }
                    cx.notify();
                }
                this.schedule_syntax_check(cx);
            });
            self.raw_gpui.editors.insert(
                section.file_id.clone(),
                ScratchEditor { state, highlights: None, syntax_lines: None, _subscription: subscription, _observe: observe },
            );
            created = true;
        }
        // The model asked for the paint again (`RawPort::update_raw_highlights`).
        if std::mem::take(&mut self.model.view.raw.highlights_stale) || created {
            self.update_raw_highlights(cx);
        }
        // Follow: every File Section shows its last line. The offset past the
        // end is clamped to the bottom once the editor is laid out.
        // The list stays at its last line while it follows, also when the
        // window grows.
        let list_off_end = self.raw_gpui.editors.is_empty() && self.raw_gpui.scroll.is_scrolled_to_end() == Some(false);
        if self.model.sources.live.follow && self.active_space_is_live() && list_off_end {
            self.model.view.raw.scroll_to_end = true;
        }
        if std::mem::take(&mut self.model.view.raw.scroll_to_end) && self.model.sources.live.follow {
            if self.raw_gpui.editors.is_empty() {
                self.raw_list_to_end();
            }
            for editor in self.raw_gpui.editors.values() {
                editor.state.update(cx, |state, cx| {
                    let x = state.scroll_offset().x;
                    state.set_scroll_offset(point(x, px(-1.0e7)), cx);
                });
            }
        }
        if let Some((file_id, line)) = self.model.view.raw.pending_reveal.take() {
            if let Some(editor) = self.raw_gpui.editors.get(&file_id) {
                // Moving the cursor scrolls the line into view but also takes
                // focus; give it back to the Search box so Enter keeps jumping.
                let search_focused = gpui::Focusable::focus_handle(self.search_input.read(cx), cx).is_focused(window);
                editor.state.update(cx, |state, cx| {
                    state.set_cursor_position(Position::new(line as u32, 0), window, cx);
                    // The cursor only scrolls the line into sight; centre it,
                    // as the Parsed View does.
                    if let (Some(rows), Some(line_height)) = (state.visible_row_range(), state.line_height()) {
                        let top = (line as f32 - rows.len() as f32 / 2.0 + 0.5).max(0.0);
                        let x = state.scroll_offset().x;
                        state.set_scroll_offset(point(x, -(line_height * top)), cx);
                    }
                });
                if search_focused {
                    self.search_input.update(cx, |state, cx| state.focus(window, cx));
                }
            }
        }
    }

    pub fn set_raw_soft_wrap(&mut self, wrap: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.model.view.raw.soft_wrap = wrap;
        self.model.workspace.workspace_state.raw_soft_wrap = wrap;
        self.schedule_session_save(cx);
        for editor in self.raw_gpui.editors.values() {
            editor.state.update(cx, |state, cx| state.set_soft_wrap(wrap, window, cx));
        }
        cx.notify();
    }

    fn on_scratch_edited(&mut self, file_id: &str, text: String, cx: &mut Context<Self>) {
        let generation = self.model.view.raw.on_edited(file_id, text);
        self.schedule_scratch_save(file_id, generation, cx);
        // Matches and Markers follow the text.
        if !self.model.focus.focus.search().query.trim().is_empty() {
            self.run_raw_search_keep_position(cx);
        } else {
            self.update_raw_highlights(cx);
        }
        cx.notify();
    }

    /// Save a scratch file after it was left alone for a moment.
    fn schedule_scratch_save(&mut self, file_id: &str, generation: u64, cx: &mut Context<Self>) {
        let file_id = file_id.to_string();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SCRATCH_SAVE_DEBOUNCE).await;
            this.update(cx, |this, cx| {
                if this.model.view.raw.save_is_due(&file_id, generation) {
                    this.flush_scratch_saves();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Write every edited scratch file to disk. A Marker whose line changed
    /// is dropped: Markers keep the hash of the line they were set on.
    pub fn flush_scratch_saves(&mut self) {
        RawPort::flush_scratch_saves(&mut self.model);
    }

    /// ⌘S: write every edited scratch file now.
    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        self.flush_scratch_saves();
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Parse again the scratch files edited since they were parsed.
    pub(crate) fn reparse_edited_scratch_files(&mut self) {
        if self.model.view.raw.edited.is_empty() {
            return;
        }
        // Saved first, then read again from disk: no copy of the text is
        // indexed. A file that could not be saved keeps the rows it had.
        self.flush_scratch_saves();
        for file_id in self.model.view.raw.take_edited_saved() {
            let file = self.model.workspace.workspace_state.projects.iter().flat_map(|p| p.log_spaces.iter()).find_map(|s| s.file(&file_id)).cloned();
            match file {
                Some(file) if self.model.workspace.parsed_files.contains_key(&file_id) => self.queue_read_again(&file),
                Some(file) => self.queue_file_load(&file),
                None => {
                    self.model.workspace.parsed_files.remove(&file_id);
                }
            }
        }
    }

    /// Forget everything cached about a file (it was removed).
    pub(crate) fn forget_file(&mut self, file_id: &str) {
        self.model.sources.live.backlog.remove(file_id);
        if let Some(source) = self.model.sources.live.sources.remove(file_id) {
            source.handle.close();
        }
        self.model.workspace.parsed_files.remove(file_id);
        self.model.workspace.warm.take(file_id);
        self.forget_raw_state(file_id);
        self.model.view.raw.unsaved.remove(file_id);
        self.drop_unused_remote_caches();
    }

    /// Let go of what the Raw View holds of a file: its editor and the text
    /// typed in it. What is not saved yet (`raw.unsaved`) stays marked.
    pub(crate) fn forget_raw_state(&mut self, file_id: &str) {
        RawPort::forget_raw_state(&mut self.model, file_id);
        self.raw_gpui.editors.remove(file_id);
    }

    /// ⌘C in the Raw View: copy the selected imported line.
    pub fn copy_selected_raw_line(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.raw_selected_text() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            return;
        }
        let Some((file_id, line)) = self.model.view.raw.selected.clone() else { return };
        let text = self
            .raw_sections()
            .into_iter()
            .find(|s| s.file_id == file_id)
            .and_then(|s| s.lines.get(line));
        if let Some(text) = text {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
        }
    }

    pub fn select_raw_line(&mut self, file_id: &str, line: usize, cx: &mut Context<Self>) {
        self.model.view.raw.selected = Some((file_id.to_string(), line));
        cx.notify();
    }

    // ── Markers in the Raw View ─────────────────────────────────────────────

    /// Paint Markers on pieces of lines of a file: `(line, bytes, line text)`.
    pub fn mark_raw_pieces(
        &mut self,
        file_id: &str,
        pieces: &[(usize, std::ops::Range<usize>, String)],
        color: HighlightColor,
        cx: &mut Context<Self>,
    ) {
        let mut painted = false;
        for (line, range, text) in pieces {
            let c = color.clone();
            painted |= self
                .with_file_mut(file_id, |file| file.paint_marker(*line, text, range.clone(), c))
                .unwrap_or(false);
        }
        if painted {
            self.note_recent_color(color);
            self.after_raw_markers_changed(cx);
        }
        self.clear_raw_selections(cx);
    }

    /// Give the Marker under a byte of a line another color.
    pub fn recolor_raw_marker(
        &mut self,
        file_id: &str,
        line: usize,
        line_text: &str,
        byte: usize,
        color: HighlightColor,
        cx: &mut Context<Self>,
    ) {
        let c = color.clone();
        let changed = self
            .with_file_mut(file_id, |file| file.recolor_marker_at(line, line_text, byte, c))
            .unwrap_or(false);
        if changed {
            self.note_recent_color(color);
            self.after_raw_markers_changed(cx);
        }
    }

    /// Remove the whole Marker under a byte of a line.
    pub fn remove_raw_marker(&mut self, file_id: &str, line: usize, line_text: &str, byte: usize, cx: &mut Context<Self>) {
        let removed = self
            .with_file_mut(file_id, |file| file.remove_marker_at(line, line_text, byte))
            .unwrap_or(false);
        if removed {
            self.after_raw_markers_changed(cx);
        }
        self.model.query.color_bar = None;
        cx.notify();
    }

    fn after_raw_markers_changed(&mut self, cx: &mut Context<Self>) {
        self.update_raw_highlights(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Collapse the selection of every Raw View editor.
    pub(crate) fn clear_raw_selections(&mut self, cx: &mut Context<Self>) {
        self.model.view.raw.list_selection = None;
        for editor in self.raw_gpui.editors.values() {
            editor.state.update(cx, |state, cx| {
                let at = state.cursor();
                state.set_selected_range(at..at, cx);
            });
        }
    }

    /// Where the bar opens over an editor: there is no pointer to follow.
    pub(crate) fn raw_editor_bar_pos(window: &Window) -> Point<Pixels> {
        point((window.viewport_size().width * 0.5 - px(150.0)).max(px(20.0)), px(110.0))
    }

    /// The editors, the one with the keyboard first.
    fn raw_sections_focused_first(&self, window: &Window, cx: &gpui::App) -> Vec<RawSection> {
        let mut sections = self.raw_sections();
        sections.sort_by_key(|s| {
            let focused = self.raw_gpui.editors.get(&s.file_id).is_some_and(|e| {
                gpui::Focusable::focus_handle(e.state.read(cx), cx).is_focused(window)
            });
            !focused
        });
        sections
    }

    /// The bar's target for the text selected in a section's editor.
    fn editor_mark_target(&self, section: &RawSection, cx: &gpui::App) -> Option<crate::app::color::ColorTarget> {
        let editor = self.raw_gpui.editors.get(&section.file_id)?;
        let range = editor.state.read(cx).selected_range();
        if range.start == range.end {
            return None;
        }
        let all = section.lines.all();
        let pieces = raw_view::pieces_from_range(&all, range)
            .into_iter()
            .map(|(line, r)| (line, r, all[line - 1].to_string()))
            .collect::<Vec<_>>();
        (!pieces.is_empty())
            .then(|| crate::app::color::ColorTarget::RawMark { file_id: section.file_id.clone(), pieces })
    }

    /// The bar's target for the text selected in an editor, the focused one first.
    pub(crate) fn raw_editor_mark_target(&self, window: &Window, cx: &gpui::App) -> Option<crate::app::color::ColorTarget> {
        self.raw_sections_focused_first(window, cx).iter().find_map(|s| self.editor_mark_target(s, cx))
    }

    /// The Raw View's bar follows the editors' caret: inside a Marker or a
    /// Text Highlight it shows the bar to change or remove that one. Selecting
    /// text does not open it, since text is selected there to edit it; Color
    /// Selection opens it, and it stays while the selection does. Called while
    /// rendering.
    pub fn sync_raw_color_bar(&mut self, window: &Window, cx: &mut Context<Self>) {
        use crate::app::color::{ColorBar, ColorTarget};
        let raw_open = matches!(
            self.model.query.color_bar.as_ref().map(|b| &b.target),
            Some(ColorTarget::RawMark { .. } | ColorTarget::RawRecolor { .. } | ColorTarget::RecolorTextHighlight { raw: true, .. })
        );
        if self.model.view.view_mode != ViewMode::Raw {
            if raw_open {
                self.model.query.color_bar = None;
            }
            return;
        }
        // A bar opened for something else (a rule's palette) stays as it is.
        if self.model.query.color_bar.is_some() && !raw_open {
            return;
        }
        // The list opens its bar itself, when a drag or a click ends.
        if self.raw_gpui.editors.is_empty() {
            return;
        }
        let pos = Self::raw_editor_bar_pos(window);
        let mut wanted: Option<ColorTarget> = None;
        let mut selected: Option<ColorTarget> = None;
        for section in &self.raw_sections_focused_first(window, cx) {
            let Some(editor) = self.raw_gpui.editors.get(&section.file_id) else { continue };
            let (range, cursor) = {
                let state = editor.state.read(cx);
                (state.selected_range(), state.cursor())
            };
            if range.start != range.end {
                if let Some(target) = self.editor_mark_target(section, cx) {
                    selected = Some(target);
                    break;
                }
            } else if let Some((line, byte)) = rope::line_and_byte_in_rope(
                editor.state.read(cx).text(),
                cursor,
                section.lines.len(),
            ) {
                let under = self
                    .active_project()
                    .and_then(|p| p.log_spaces.iter().find_map(|s| s.file(&section.file_id)))
                    .is_some_and(|f| f.markers_on_line(line).iter().any(|m| m.range.start <= byte && byte < m.range.end));
                let line_text = section.lines.get(line - 1).map(|t| t.to_string()).unwrap_or_default();
                if under {
                    wanted = Some(ColorTarget::RawRecolor { file_id: section.file_id.clone(), line, line_text, byte });
                    break;
                }
                if let Some(key) = crate::text_highlight::HighlightMatcher::new(self.text_highlights()).key_at(&line_text, byte) {
                    wanted = Some(ColorTarget::RecolorTextHighlight { key: key.to_string(), raw: true });
                    break;
                }
            }
        }
        // A bar Color Selection opened stays while its text stays selected.
        if let Some(target) = selected {
            if raw_open && self.model.query.color_bar.as_ref().is_some_and(|b| b.target != target) {
                self.model.query.color_bar = None;
            }
            return;
        }
        match (wanted, self.model.query.color_bar.as_ref()) {
            (Some(target), Some(bar)) if bar.target == target => {}
            (Some(target), bar) => {
                let palette_open = bar.is_some_and(|b| b.palette_open);
                self.model.query.color_bar = Some(ColorBar { palette_open, ..ColorBar::new(super::color::model_point(pos), target) });
            }
            (None, Some(_)) if raw_open => self.model.query.color_bar = None,
            _ => {}
        }
    }

    // ── Search ──────────────────────────────────────────────────────────────

    /// Find the Matches on every line of every section, ignoring Filter.
    pub fn run_raw_search(&mut self, cx: &mut Context<Self>) {
        let replaced = self.model.focus.focus.search_mut().reparse();
        self.compute_raw_matches(replaced);
        self.refresh_focus();
        self.update_raw_highlights(cx);
        if replaced {
            self.goto_raw_match(cx);
        }
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub(crate) fn run_raw_search_keep_position(&mut self, cx: &mut Context<Self>) {
        self.model.focus.focus.search_mut().reparse();
        self.compute_raw_matches(false);
        self.refresh_focus();
        self.update_raw_highlights(cx);
    }

    fn compute_raw_matches(&mut self, reset: bool) {
        let sections = self.raw_sections();
        let matcher = self.model.focus.focus.search().matcher.clone();
        self.model.view.raw.compute_matches(&sections, matcher.as_ref(), reset);
    }

    pub fn raw_jump_next(&mut self, cx: &mut Context<Self>) {
        self.step_raw_match(true, cx);
    }

    pub fn raw_jump_prev(&mut self, cx: &mut Context<Self>) {
        self.step_raw_match(false, cx);
    }

    fn step_raw_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.model.view.raw.step_match(forward) {
            self.goto_raw_match(cx);
            self.update_raw_highlights(cx);
            cx.notify();
        }
    }

    /// Make the current Match the current line: the pane and the view agree
    /// on it and both scroll to it.
    fn goto_raw_match(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.model.view.raw.current_match() else { return };
        let sections = self.raw_sections();
        let Some(section) = sections.get(m.section) else { return };
        let line = crate::focus::LineRef::new(section.file_id.as_str(), m.line + 1);
        self.set_current_line(line, super::focus::Origin::Jump, cx);
    }

    /// Scroll to a line of a section, opening the section when collapsed.
    pub(crate) fn reveal_raw_line(&mut self, section_ix: usize, line: usize, cx: &mut Context<Self>) {
        let sections = self.raw_sections();
        let Some(section) = sections.get(section_ix) else { return };
        if self.is_section_collapsed(&section.file_id) {
            self.set_section_collapsed(&section.file_id, false, cx);
        }
        if !sections.iter().any(|s| s.editable) {
            self.reveal_raw_list_line(section_ix, line);
            return;
        }
        // The one editor scrolls itself to the line.
        self.model.view.raw.pending_reveal = Some((section.file_id.clone(), line));
    }

    /// Flash `line` of the file's editor so the eye finds the line a jump
    /// landed on: a fill that fades out over [`crate::ui::canvas::ROW_FLASH`].
    pub(crate) fn flash_raw_line(&mut self, file_id: &str, line: usize, cx: &mut Context<Self>) {
        if let Some(old) = self.raw_gpui.flash.take() {
            old.dispose(cx);
        }
        if self.raw_gpui.editors.is_empty() {
            return self.flash_raw_list_line(file_id, line, cx);
        }
        let sections = self.raw_sections();
        let Some((si, section)) = sections.iter().enumerate().find(|(_, s)| *s.file_id == *file_id) else { return };
        let Some(text) = section.lines.get(line) else { return };
        let Some(editor) = self.raw_gpui.editors.get(file_id) else { return };
        let start = raw_view::line_starts(&section.lines.all())[line];
        // An empty line still shows: its newline is filled.
        let range = start..start + text.len().max(1);
        let colors = self.canvas_colors(cx);
        let is_match = self.model.view.raw.matches.get(self.model.view.raw.current).is_some_and(|m| m.section == si && m.line == line);
        // A fill over the text alone is easy to miss in grey, unlike the
        // Parsed View's whole-row flash, so a line that is not a Match
        // flashes in the accent color.
        let color = if is_match { colors.search } else { colors.info };
        let decoration = move |t: f32| {
            RangeDecoration::new(range.clone())
                .with_style(RangeDecorationStyle::Fill)
                .with_color(color.opacity(0.45 * (1.0 - gpui::ease_in_out(t))))
        };
        let collection = editor
            .state
            .update(cx, |state, cx| state.create_range_decorations_collection(vec![decoration(0.0)], cx));
        self.raw_gpui.flash = Some(collection);
        self.model.view.raw.flash_count += 1;
        let count = self.model.view.raw.flash_count;
        let started = std::time::Instant::now();
        let duration = crate::ui::canvas::ROW_FLASH;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(16)).await;
            let t = (started.elapsed().as_secs_f32() / duration.as_secs_f32()).min(1.0);
            let going = this
                .update(cx, |this, cx| {
                    if this.model.view.raw.flash_count != count {
                        return false;
                    }
                    if t >= 1.0 {
                        if let Some(done) = this.raw_gpui.flash.take() {
                            done.dispose(cx);
                        }
                        return false;
                    }
                    if let Some(flash) = &this.raw_gpui.flash {
                        flash.set(vec![decoration(t)], cx);
                    }
                    true
                })
                .unwrap_or(false);
            if !going {
                break;
            }
        })
        .detach();
    }

    /// Look, a moment from now, at whether a scratch editor scrolled past the
    /// lines Syntax Color is painted on, and paint again if so. The editor
    /// lays itself out after the scroll, so its visible lines are only known
    /// once the frame is drawn.
    pub(crate) fn schedule_syntax_check(&mut self, cx: &mut Context<Self>) {
        if self.model.view.raw.syntax_check_pending || self.raw_gpui.editors.is_empty() {
            return;
        }
        self.model.view.raw.syntax_check_pending = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(40)).await;
            this.update(cx, |this, cx| {
                this.model.view.raw.syntax_check_pending = false;
                let off_screen = this.raw_gpui.editors.values().any(|e| {
                    match (&e.syntax_lines, e.state.read(cx).visible_row_range()) {
                        (Some(painted), Some(visible)) => visible.start < painted.start || visible.end > painted.end,
                        _ => false,
                    }
                });
                if off_screen {
                    this.update_raw_highlights(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Paint the scratch editors: Syntax Color, Text Highlights, every Match (the current
    /// one stronger) and Markers, bottom to top.
    pub(crate) fn update_raw_highlights(&mut self, cx: &mut Context<Self>) {
        self.model.view.raw.highlights_stale = false;
        let sections = self.raw_sections();
        let matcher = self.model.focus.focus.search().matcher.clone();
        let current = self.model.view.raw.matches.get(self.model.view.raw.current).copied();
        let all_bg = hsla(0.55, 0.85, 0.55, 0.35);
        let current_bg = hsla(0.55, 0.9, 0.55, 0.7);
        let tone = if cx.theme().is_dark() { Tone::Dark } else { Tone::Light };
        let colors = self.canvas_colors(cx);
        let phrase_fills = (self.phrase_colors() && matcher.is_some()).then(|| {
            let keys = matcher.as_ref().map(|m| m.phrase_keys()).unwrap_or_default();
            crate::ui::canvas::search_phrase_fills(&keys, tone)
        });
        // Markers of each file, leaving out those of a line edited since.
        let stored: HashMap<String, Vec<(usize, std::ops::Range<usize>, HighlightColor)>> = sections
            .iter()
            .filter_map(|section| {
                let file = self
                    .active_project()?
                    .log_spaces
                    .iter()
                    .find_map(|s| s.file(&section.file_id))?;
                let kept = file
                    .markers
                    .iter()
                    .filter(|m| {
                        section.lines.get(m.line - 1).is_some_and(|text| {
                            m.line_hash.is_none_or(|h| h == line_hash(&text))
                        })
                    })
                    .map(|m| (m.line, m.range.clone(), m.color.clone()))
                    .collect();
                Some((section.file_id.clone(), kept))
            })
            .collect();
        let text_highlights = crate::text_highlight::HighlightMatcher::new(self.text_highlights());
        for (si, section) in sections.iter().enumerate() {
            let Some(editor) = self.raw_gpui.editors.get_mut(&section.file_id) else { continue };
            let mut decorations = Vec::new();
            // Syntax Color is the lowest paint: the Text Highlights, Matches
            // and Markers below go over it. Only the lines on screen and a
            // margin around them: the editor says which they are, and
            // `visible` changes as it scrolls.
            editor.syntax_lines = None;
            if colors.syntax.is_some() {
                let lines = section.lines.all();
                let margin = crate::syntax_color::EDITOR_LINE_MARGIN;
                let visible = editor.state.read(cx).visible_row_range().unwrap_or(0..0);
                // Not cut at the last line: the editor counts one more line
                // after a final newline, and a `visible` past `painted` would
                // paint again for ever.
                let span = visible.start.saturating_sub(margin)..visible.end + margin;
                let starts = raw_view::line_starts(&lines);
                for line_ix in span.start..span.end.min(lines.len()) {
                    let (Some(line), Some(&offset)) = (lines.get(line_ix), starts.get(line_ix)) else { continue };
                    for (range, color) in colors.syntax_paints(line, crate::syntax_color::Scope::Line) {
                        decorations.push(TextDecoration::new(
                            offset + range.start..offset + range.end,
                            HighlightStyle { color: Some(color), ..Default::default() },
                        ));
                    }
                }
                editor.syntax_lines = Some(span);
            }
            // Text Highlights under the Matches.
            if !text_highlights.is_empty() {
                let mut offset = 0usize;
                for line in section.lines.all().iter() {
                    for h in text_highlights.ranges(line) {
                        decorations.push(TextDecoration::new(
                            offset + h.range.start..offset + h.range.end,
                            HighlightStyle {
                                background_color: Some(gpui::rgb(h.color.rgb(tone)).into()),
                                color: Some(gpui::rgb(text_rgb(h.color.text_tone(tone))).into()),
                                ..Default::default()
                            },
                        ));
                    }
                    offset += line.len() + 1;
                }
            }
            if let Some(matcher) = &matcher {
                let mut offset = 0usize;
                for (li, line) in section.lines.all().iter().enumerate() {
                    let is_current = current.is_some_and(|m| m.section == si && m.line == li);
                    // Only a line that satisfies the whole expression is a Match;
                    // `a && b` must not paint `a` on a line without `b`.
                    let paints = crate::ui::canvas::line_match_paints(
                        matcher,
                        line,
                        is_current,
                        phrase_fills.as_deref(),
                        crate::ui::canvas::PhraseFill { normal: all_bg, current: current_bg },
                    );
                    for p in paints {
                        decorations.push(TextDecoration::new(
                            offset + p.start..offset + p.end,
                            HighlightStyle {
                                background_color: Some(p.fill),
                                ..Default::default()
                            },
                        ));
                    }
                    offset += line.len() + 1;
                }
            }
            // Markers paint over the Matches.
            if let Some(markers) = stored.get(&section.file_id) {
                let starts = raw_view::line_starts(&section.lines.all());
                for (line, range, color) in markers {
                    let Some(&start) = starts.get(line - 1) else { continue };
                    decorations.push(TextDecoration::new(
                        start + range.start..start + range.end,
                        HighlightStyle {
                            background_color: Some(gpui::rgb(color.rgb(tone)).into()),
                            color: Some(gpui::rgb(text_rgb(color.text_tone(tone))).into()),
                            ..Default::default()
                        },
                    ));
                }
            }
            match &editor.highlights {
                Some(collection) => collection.set(decorations, cx),
                None => {
                    let collection = editor
                        .state
                        .update(cx, |state, cx| state.create_decorations_collection(decorations, cx));
                    editor.highlights = Some(collection);
                }
            }
        }
    }
}
