//! UI: root render for `AppView`, composed from the sibling view modules.

mod chrome;
mod color_bar;
mod columns_panel;
mod context_parts;
mod format_editor_view;
mod command_views;
mod connection_view;
mod dialogs;
mod filter_panel;
mod full_dialog;
mod focus_pane;
mod highlights_panel;
mod live_rows;
mod live_status;
mod raw_view;
mod remote_dialogs;
mod server_list;
mod server_views;
mod status_bar;
mod tab_bar;
mod toolbar;

use super::AppView;
use crate::workspace::working_set::ViewMode;
use gpui_component::ActiveTheme as _;

use crate::ui::canvas::{CanvasColors, CanvasViewState, LogCanvas};
use crate::ui::command_palette::CommandPalette;
use crate::ui::context_sidebar::ContextSidebar;
use crate::ui::project_switcher::ProjectSwitcher;
use crate::ui::sidebar::SidebarView;
use gpui::{
    Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, Styled, Window,
    div, px,
};
use std::sync::Arc;

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        sync_editor_colors(cx);
        self.sync_focus_pane_visibility(cx);
        self.sync_filter_inputs(window, cx);
        self.sync_value_search(window, cx);
        self.apply_pending_effects(window, cx);
        self.sync_search_input(window, cx);
        self.sync_focus_find_input(window, cx);
        self.sync_raw_editors(window, cx);
        self.sync_raw_color_bar(window, cx);
        self.sync_new_space_dialog(window, cx);
        self.sync_secret_prompt(window, cx);
        self.sync_sign_in_dialog(window, cx);
        self.sync_server_dialog(window, cx);
        self.sync_remote_picker(window, cx);
        self.sync_open_in_full(window, cx);

        let window_chrome = self.render_window_chrome(window, cx);
        let editor_toolbar = self.render_editor_toolbar(cx);
        let tab_bar = self.render_tab_bar(cx);
        let go_to_bar = self.render_go_to_bar(cx);
        let detected_hint = self.render_detected_hint_bar(cx);

        self.refresh_text_paint(cx);
        // Whatever changed what the histogram counts since the last frame.
        self.refresh_histogram(cx);

        // 5. Center: Raw View, Parsed View (the Log Canvas) or an empty state.
        let has_files = self.active_space().is_some_and(|s| !s.files.is_empty());
        let colors = self.canvas_colors(cx);
        let parsed = self.active_tab_is_log_file() && has_files && self.model.view.view_mode == ViewMode::Parsed;
        let log_canvas = if self.empty_canvas().is_some() {
            self.render_empty_state(cx)
        } else if self.model.view.view_mode == ViewMode::Raw {
            self.render_raw_view(window, cx)
        } else {
            LogCanvas::render(CanvasViewState {
                view: cx.entity().clone(),
                rows: self.model.workspace.view.len(),
                longest_row: self.model.view.longest_row,
                selected_row_pos: self.model.view.selected_row_pos,
                // Dropped once over, so a row scrolled back into sight does not flash again.
                row_flash: self
                    .model.view.row_flash
                    .filter(|(_, _, at)| at.elapsed() < crate::ui::canvas::ROW_FLASH)
                    .map(|(pos, n, _)| (pos, n)),
                density: self.text_scale(),
                show_minimap: self.model.settings.show_minimap,
                phrase_colors: self.phrase_colors(),
                column_layout: &self.model.settings.column_layout,
                search_state: self.model.focus.focus.search(),
                bounds_sink: self.canvas_bounds.clone(),
                paints: self.paints_preview(),
                marker_preview: self.marker_preview(),
                selection: self.model.view.text_selection,
                colors,
                scroll_handle: &self.scroll_handle,
                coverage: self
                    .model.settings.column_layout
                    .fields
                    .iter()
                    .map(|k| (*k, self.model.query.filter_index.read(&self.model.workspace.view.rows).coverage(k.as_str())))
                    .collect(),
                reading_fields: !self.model.workspace.loads.is_empty(),
                source_tints: Arc::new(self.source_tints(colors.dark)),
                text_highlights: self.text_highlights_preview(),
                value_colors: self.model.query.value_colors.clone(),
            })
        };

        let histogram = self.render_time_histogram(colors, cx);

        let viewport_height = f32::from(window.viewport_size().height);
        let focus_pane =
            self.render_focus_pane(parsed, colors, viewport_height, cx);
        // The sidebars end where the pane begins.
        let pane_taken = if focus_pane.is_some() {
            self.focus_pane_height(viewport_height)
        } else {
            0.0
        };

        let status_bar = self.render_status_bar(cx);

        let keymap = self.model.settings.keymap.clone();
        let command_palette = CommandPalette::render(
            self.model.settings.is_palette_open,
            move |c| keymap.shortcuts(c).first().map(crate::app::shortcut_label).unwrap_or_default(),
            cx,
        );
        let new_space_dialog = self.render_new_space_dialog(cx);
        let format_editor = self.render_format_editor(cx);
        let confirm = self.render_confirm(cx);
        let host_key_dialog = self.render_host_key_dialog(cx);
        let secret_dialog = self.render_secret_dialog(cx);
        let sign_in_dialog = self.render_sign_in_dialog(cx);
        let servers_dialog = self.render_servers_dialog(cx);
        let remote_picker = self.render_remote_picker(cx);
        let download_panel = self.render_download(cx);
        let full_dialog = self.render_open_in_full(cx);
        let download_options = self.render_download_options(cx);
        self.sync_bar_count(cx);
        let color_bar = self.render_color_bar(cx);
        let phrase_menu = self.render_phrase_menu(false, cx);
        let notice = self.render_notice(cx);

        let project_switcher = ProjectSwitcher::render(
            self.model.workspace.project_switcher_open,
            &self.model.workspace.workspace_state.projects,
            self.model.workspace.workspace_state.active_project_id.as_deref(),
            self.model.workspace.project_switcher_index,
            self.model.workspace.project_renaming.as_deref(),
            &self.model.workspace.project_rename_buffer,
            cx,
        );

        // Sidebar
        let renaming = self.model.workspace.renaming.as_ref().zip(self.rename_gui.as_ref()).map(|(model, gui)| {
            super::rename::RenameState { target: model.target.clone(), input: gui.input.clone() }
        });
        let sidebar_view = SidebarView::render(
            &self.model.workspace.sidebar_state,
            &self.model.workspace.workspace_state,
            renaming.as_ref(),
            &self.model.workspace.expanded_spaces,
            &self.model.workspace.no_timestamp_files,
            &self.sidebar_globs(),
            cx,
        );

        let viewport_height = f32::from(window.viewport_size().height);

        // Right context sidebar (Filter / Highlights / Inspector): only for a
        // focused log file tab, built from that file's own state.
        let inspector_text = self.inspector_lines().map(|lines| lines.join("\n"));
        if inspector_text != self.model.focus.inspector_text {
            let text = inspector_text.clone().unwrap_or_default();
            self.inspector_editor
                .update(cx, |state, cx| state.set_value(text, window, cx));
            self.model.focus.inspector_text = inspector_text;
        }
        let context_sidebar = self
            .model.focus.context_sidebar
            // The Raw View keeps the Inspector alone; Filter and Highlights are for parsed rows.
            .is_shown(self.active_tab_is_log_file())
            .then(|| {
                let sections = self.context_sections(cx);
                ContextSidebar::render(
                    &self.model.focus.context_sidebar,
                    &self.model.workspace.workspace_state.context_layout,
                    self.context_body_bounds.clone(),
                    window,
                    viewport_height - pane_taken,
                    sections,
                    cx,
                )
            });

        // Main Layout Container (Base Window Canvas)
        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.handle_key_down(event, window, cx);
            }))
            // Log files dropped anywhere start a New Log Space with them.
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                let paths = paths.paths().iter().map(|p| p.to_string_lossy().to_string()).collect();
                this.drop_paths_on_window(paths, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .child(window_chrome)
            // Three columns: left sidebar | main view | right sidebar(s).
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .flex()
                    .flex_row()
                    .relative()
                    .child(sidebar_view)
                    // Main view: tabs, search, then the log canvas.
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .flex()
                            .flex_col()
                            .bg(crate::ui::main_view::background(cx))
                            .child(tab_bar)
                            .child(editor_toolbar)
                            .children(go_to_bar)
                            .children(detected_hint)
                            .children(histogram)
                            .child(log_canvas)
                            .child(notice),
                    )
                    .children(context_sidebar),
            )
            .children(focus_pane)
            .child(status_bar)
            .child(command_palette)
            .child(project_switcher)
            .child(new_space_dialog)
            .child(format_editor)
            .child(remote_picker)
            // Above the picker: its Manage… opens the Servers dialog.
            .child(servers_dialog)
            .child(download_panel)
            .child(full_dialog)
            .child(download_options)
            .child(secret_dialog)
            .child(host_key_dialog)
            .child(sign_in_dialog)
            // Above every dialog: a Confirm can be asked from one.
            .child(confirm)
            .children(color_bar)
            .children(phrase_menu)
    }
}

impl AppView {
    /// The colors the Log Canvas and the Focus Pane paint with.
    /// The tint of each file of the open Log Space, by `file_id`; empty for a
    /// Log Space of one file or a File View.
    pub(crate) fn source_tints(&self, dark: bool) -> std::collections::HashMap<Arc<str>, gpui::Hsla> {
        let Some(space) = self.active_space().filter(|_| matches!(self.active_target(), Some(crate::workspace::TabTarget::LogSpace { .. }))) else {
            return Default::default();
        };
        space
            .files
            .iter()
            .filter_map(|f| {
                let ix = space.source_tint_index(&f.file_id)?;
                Some((Arc::from(f.file_id.as_str()), crate::ui::canvas::source_tint(ix, dark)))
            })
            .collect()
    }

    pub(crate) fn canvas_colors(&self, cx: &gpui::App) -> CanvasColors {
        CanvasColors {
            background: crate::ui::main_view::background(cx),
            header_bg: crate::ui::main_view::background(cx),
            header_fg: cx.theme().table_head_foreground,
            border: cx.theme().border,
            selected: cx.theme().list_active,
            search: crate::ui::canvas::search_match_color(cx.theme().is_dark()),
            find: cx.theme().warning,
            muted: cx.theme().muted_foreground,
            danger: cx.theme().danger,
            warning: cx.theme().warning,
            info: cx.theme().info,
            stderr: crate::ui::canvas::stderr_color(cx.theme().is_dark()),
            text_selection: self.selection_fill(cx.theme().selection, cx),
            dark: cx.theme().is_dark(),
            syntax: self
                .model.workspace.workspace_state
                .show_syntax_color
                .then(|| crate::ui::canvas::SyntaxPalette::new(cx.theme().is_dark())),
        }
    }
}

/// Raw View editors paint their own background and line-number gutter from the
/// highlight theme; keep both on the main view's background.
fn sync_editor_colors(cx: &mut gpui::App) {
    let main_bg = crate::ui::main_view::background(cx);
    let style = &cx.theme().highlight_theme.style;
    if style.editor_background == Some(main_bg) && style.editor_gutter_background == Some(main_bg) {
        return;
    }
    let theme = gpui_component::Theme::global_mut(cx);
    let highlight = Arc::make_mut(&mut theme.highlight_theme);
    highlight.style.editor_background = Some(main_bg);
    highlight.style.editor_gutter_background = Some(main_bg);
}
