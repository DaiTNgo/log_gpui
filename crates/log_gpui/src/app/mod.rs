//! Application root: `AppView` state + construction.
//!
//! Logic lives in sibling modules (`tabs`, `projects`, `panels`, `search`, `selection`,
//! `view_settings`, `commands`, `keyboard`, `workspace_items`); rendering lives in `view/`.

pub mod color;
mod connection_details;
mod commands;
pub mod columns;
pub mod context_layout;
pub mod line_config;
pub mod formats;
pub mod format_editor;
mod filter;
mod focus;
mod focus_window;
pub mod go_to;
pub mod full_read;
pub mod globs;
mod highlights;
mod keyboard;
mod shortcuts;
pub use shortcuts::shortcut_label;
pub mod live;
pub mod live_more;
pub mod loading;
pub use log_core::warm;
pub mod open_in_full;
mod marking;
pub mod text_paint;
mod persist;
pub mod remote;
pub mod remote_command;
pub mod remote_picker;
pub mod quick_connect;
pub mod server_dialog;
pub mod ssh_import;
pub mod raw;
pub mod raw_list;
mod remote_cache;
mod panels;
mod projects;
pub mod rename;
mod search;
mod selection;
pub mod selection_menu;
mod spaces;
pub mod text_select;
mod tabs;
pub mod time_histogram;
mod view;
mod view_settings;
mod sidebar_settings;
mod phrase_settings;
mod workspace_items;
pub mod model;
pub mod ports;

use crate::theme::AppThemeExt as _;
use crate::column::ColumnLayoutState;
use crate::filter::FilterState;
use crate::filter_index::FilterIndex;
use crate::focus::{FocusRow, FocusTabs};
use crate::space_view::ParsedFile;
use crate::density::Density;
use crate::ui::floating_panel::{
    FloatingPanelState, PanelGesture, PanelKind,
};
use crate::workspace::state::{ContextSidebarState, LeftSidebarState, WorkspaceState};
use crate::workspace::working_set::ViewMode;
use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable, Pixels, Point,
    UniformListScrollHandle, Window, point,
};
use gpui_component::color_picker::{ColorPickerEvent, ColorPickerState};
use std::cell::Cell;
use std::rc::Rc;
use std::collections::{HashMap, HashSet};
use gpui_component::input::{EditorState, InputEvent, InputState};
use std::sync::Arc;

pub use crate::count::format_count;

/// A destructive action waiting for the user's confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmAction {
    DeleteLogSpace { space_id: String },
    DeleteScratchFile { space_id: String, file_id: String },
    /// Clear Remote Files whose lines carry `markers` Markers.
    ClearFiles { file_ids: Vec<String>, markers: usize },
    DeleteServer { server_id: String },
    RemoveProject { project_id: String },
    /// Delete a Log Format a Log Space or Source File has chosen.
    DeleteLogFormat { format_id: String },
}

/// How the open view was refreshed, counted since the app started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RefreshCounts {
    /// Every row read again (`apply_filters_and_refresh`).
    pub full: usize,
    /// Only Filter and the Focus Pane (`apply_filter_change`).
    pub filter: usize,
    /// Rows appended after the last one (`apply_rows_appended`).
    pub appended: usize,
    /// The rows built again from every file (`rebuild_open_view_without`).
    pub rebuilds: usize,
    /// Search scans started on a worker thread.
    pub scans: usize,
}

pub struct AppView {
    pub model: model::AppModel,
    // Held by GPUI only: inputs, handles, bounds written while painting.
    pub filter_ui: filter::FilterUi,
    pub focus_scroll: UniformListScrollHandle,
    /// The scroll of the working-set tab strip.
    pub tab_scroll: gpui::ScrollHandle,
    /// The Focus Window, while the Focus Pane lives there. Never saved.
    pub focus_window: Option<focus_window::FocusWindowHandle>,
    pub focus_find_input: Entity<InputState>,
    /// Where the pane's rows are on screen, written while painting.
    pub pane_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub search_input: Entity<InputState>,
    pub settings_search: Entity<InputState>,
    /// Holds the key presses while a Shortcut is being recorded.
    pub keymap_record_focus: FocusHandle,
    pub scroll_handle: UniformListScrollHandle,
    pub autoscroll_pointer: Point<Pixels>,
    /// Where the rows are on screen, written while painting and read to turn
    /// a pointer position into a row and a character.
    pub canvas_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The hue menu of a Phrase of a search field: where it opened, the Phrase key, and whether
    /// it opened in the Focus window.
    pub phrase_menu: Option<(gpui::Point<gpui::Pixels>, String, bool)>,
    pub color_picker: Entity<ColorPickerState>,
    /// Narrows the value list of the New rule form.
    pub rule_search: Entity<InputState>,
    /// Read-only editor showing the selected line, so its text can be selected and copied.
    pub inspector_editor: Entity<EditorState>,
    /// Where the context sidebar's body was last drawn.
    pub context_body_bounds: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
    /// Search of the Detected Fields in the Columns section.
    pub columns_query: Entity<InputState>,
    pub focus_handle: FocusHandle,

}

impl Focusable for AppView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_persistence(
            Some(crate::workspace::SessionPersistence::new(
                crate::workspace::session::default_session_path(),
            )),
            window,
            cx,
        )
    }

    pub fn with_persistence(
        persistence: Option<crate::workspace::SessionPersistence>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_services(persistence, remote::RemoteUi::load(), window, cx)
    }

    /// Like `with_persistence`, with the Servers, known hosts and secret
    /// store given. Tests use it to keep the app off the user's config and
    /// the OS keychain (see `remote::RemoteUi::with_paths`).
    pub fn with_services(
        persistence: Option<crate::workspace::SessionPersistence>,
        remote: remote::RemoteUi,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Column widths restored below are fitted with the measured font.
        crate::ui::mono::measure(cx);
        let focus_handle = cx.focus_handle();
        let scroll_handle = UniformListScrollHandle::new();
        let column_layout = ColumnLayoutState::new();

        let filter_state = FilterState::new();
        let filter_index = FilterIndex::default();
        let filter_ui = filter::FilterUi::new(window, cx);

        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search lines…  e.g. timeout && (db || cache)")
        });

        // Restore the last session; a session from an older format is ignored.
        // The Log Format library sits beside the session (in the app's
        // config directory).
        let formats_path = persistence
            .as_ref()
            .and_then(|p| p.path().parent().map(|d| d.join("log_formats.json")))
            .unwrap_or_else(crate::log_format::LogFormatStore::default_path);
        let keymap_path = persistence
            .as_ref()
            .and_then(|p| p.path().parent().map(|d| d.join("keymap.json")))
            .unwrap_or_else(crate::keymap::Keymap::default_path);
        let (keymap, keymap_error) = match crate::keymap::Keymap::load(&keymap_path) {
            Ok(keymap) => (keymap, None),
            Err(e) => (Default::default(), Some(format!("keymap.json could not be read ({e}); using the default shortcuts."))),
        };
        let manifest = persistence.as_ref().and_then(|p| p.load().ok().flatten());
        let imported_now_static = manifest.as_ref().is_some_and(|m| m.imported_local_files);
        let mut workspace_state = manifest.map(|manifest| manifest.into_workspace()).unwrap_or_default();
        if workspace_state.projects.is_empty() {
            workspace_state = WorkspaceState::new();
            workspace_state.create_project("Log Workspace", crate::workspace::ProjectColorAccent::Blue);
        } else if workspace_state.active_project().is_none() {
            let first = workspace_state.projects[0].id.clone();
            workspace_state.active_project_id = Some(first);
        }
        crate::search_color::set_hue_overrides(workspace_state.phrase_hues.clone());
        crate::search_color::set_rgb_overrides(workspace_state.phrase_rgbs.clone());
        let expanded_spaces: HashSet<String> = workspace_state
            .projects
            .iter()
            .flat_map(|p| p.log_spaces.iter().map(|s| s.id.clone()))
            .collect();
        let expanded_projects: HashSet<String> = workspace_state
            .active_project_id
            .iter()
            .cloned()
            .collect();

        let settings_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search settings…"));
        cx.subscribe_in(
            &settings_search,
            window,
            |_this: &mut Self, _input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    // The open dialog reads the field when it draws.
                    window.refresh();
                    cx.notify();
                }
            },
        )
        .detach();

        let focus_find_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Find in this tab…")
        });
        cx.subscribe_in(
            &focus_find_input,
            window,
            |this: &mut Self, input, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    if this.model.focus.focus.find().query != text {
                        this.on_focus_find_changed(&text, cx);
                    }
                }
                InputEvent::PressEnter { shift, .. } => {
                    this.record_search_history(cx);
                    this.model.query.search_history_streak = false;
                    this.flush_focus_find(cx);
                    if *shift {
                        this.focus_find_prev(cx);
                    } else {
                        this.focus_find_next(cx);
                    }
                }
                _ => {}
            },
        )
        .detach();

        cx.subscribe_in(
            &search_input,
            window,
            |this: &mut Self, input, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    if this.model.focus.focus.search().query == text {
                        return;
                    }
                    this.model.query.search_history_at = None;
                    if text.trim().is_empty() {
                        this.model.query.search_history_streak = false;
                    }
                    let search = this.active_search_mut();
                    search.query = text;
                    if !search.query.trim().is_empty() {
                        search.is_open = true;
                    }
                    this.search_text_changed(cx);
                }
                InputEvent::PressEnter { shift, .. } => {
                    if *shift {
                        this.jump_prev_match(cx);
                    } else {
                        this.jump_next_match(cx);
                    }
                }
                _ => {}
            },
        )
        .detach();

        let color_picker = cx.new(|cx| ColorPickerState::new(window, cx));
        cx.subscribe_in(
            &color_picker,
            window,
            |this: &mut Self, _, event: &ColorPickerEvent, _window, cx| {
                if let ColorPickerEvent::Change(Some(color)) = event {
                    this.apply_bar_color(color::color_from_hsla(*color), false, cx);
                }
            },
        )
        .detach();
        // Pointing at a color in the picker previews it on the selection, as pointing at a swatch does.
        cx.observe(&color_picker, |this: &mut Self, picker, cx| {
            let state = picker.read(cx);
            let hovered = state.preview().filter(|p| Some(*p) != state.value());
            this.preview_bar_color(hovered.map(color::color_from_hsla), cx);
        })
        .detach();
        let columns_query = cx.new(|cx| InputState::new(window, cx).placeholder("Find a field…"));
        cx.subscribe(&columns_query, |_this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let inspector_editor = cx.new(|cx| {
            let mut state = EditorState::new(window, cx);
            state.set_soft_wrap(true, window, cx);
            // One stored line has no use for a gutter number.
            state.set_line_number(false, window, cx);
            state
        });
        // Typing narrows the values; Enter adds the text as a Custom Value.
        let rule_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search or add a value…"));
        cx.subscribe_in(
            &rule_search,
            window,
            |this: &mut Self, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => {
                    let text = input.read(cx).value().to_string();
                    if this.rule_form_add_custom(&text, cx) {
                        input.update(cx, |state, cx| state.set_value(gpui::SharedString::from(""), window, cx));
                    }
                }
                _ => {}
            },
        )
        .detach();

        let mut this = Self {
            model: model::AppModel {
                workspace: model::workspace::State {
                    view: Default::default(),
                    applied_rows: 0,
                    tab_scrolled_to: None,
                    file_name: String::new(),
                    file_format: "Text Log".to_string(),
                    loads: HashMap::new(),
                    load_queue: Vec::new(),
                    archive_queue: Vec::new(),
                    warm: Default::default(),
                    read_progress_shown: false,
                    rows_epoch: 0,
                    refreshes: RefreshCounts::default(),
                    entry_scans: std::cell::Cell::new(0),
                    entry_found: std::cell::Cell::new(None),
                    workspace_state,
                    parsed_files: HashMap::new(),
                    no_timestamp_files: HashSet::new(),
                    project_switcher_open: false,
                    project_switcher_index: 0,
                    project_renaming: None,
                    project_rename_buffer: String::new(),
                    sidebar_state: LeftSidebarState::new(),
                    expanded_projects,
                    expanded_spaces,
                    renaming: None,
                    new_space: None,
                    dropped_archives_reading: 0,
                    rows_reading: std::collections::HashSet::new(),
                    blocks_read_soon: 0,
                    confirm: None,
                    notice: keymap_error
                .or_else(|| imported_now_static.then(|| crate::workspace::session::IMPORTED_NOW_STATIC.to_string())),
                    session_save_gen: 0,
                    persistence,
                },
                view: model::view::State {
                    longest_row: 0,
                    selected_row_pos: None,
                    row_flash: None,
                    text_selection: None,
                    selecting: false,
                    autoscroll_dir: (0, 0),
                    autoscroll_running: false,
                    selection_menu: None,
                    view_mode: ViewMode::Parsed,
                    raw: raw::RawViewState::new(),
                },
                query: model::query::State {
                    filter_state,
                    filter_index: filter_index.into(),
                    filter_pass: Default::default(),
                    search_input_dirty: true,
                    search_history_at: None,
                    search_history_streak: false,
                    highlight_paints: Arc::default(),
                    rule_counts: HashMap::new(),
                    color_bar: None,
                    bar_count: None,
                    th_matcher: Arc::default(),
                    value_colors: None,
                    value_sample: Default::default(),
                    rule_form: None,
                    rule_search_scope: None,
                    search_generation: 0,
                    search_scan: None,
                    filter_scan: None,
                    paint_scan: None,
                    paint_scan_wanted: None,
                    filter_scanning: None,
                    time_range_generation: 0,
                    go_to: None,
                    go_to_notice: None,
                },
                histogram: model::histogram::State {
                    histogram: Default::default(),
                },
                focus: model::focus::State {
                    focus: FocusTabs::new(),
                    focus_rows: Arc::new(Vec::new()),
                    focus_longest: 0,
                    focus_find_dirty: true,
                    focus_find_generation: 0,
                    focus_find_reset: false,
                    focus_find_pending: false,
                    pane_selection: None,
                    pane_selecting: false,
                    pane_has_content: false,
                    find_history_at: None,
                    find_history_streak: false,
                    inspector_text: None,
                    floating_panels: HashMap::from([
                (PanelKind::Filter, FloatingPanelState::default_for(PanelKind::Filter)),
            ]),
                    panel_gesture: None,
                    context_sidebar: ContextSidebarState::new(),
                },
                sources: model::sources::State {
                    live: live::LiveRuntime::new(),
                    remote,
                    server_dialog: None,
                },
                settings: model::settings::State {
                    settings_section: Default::default(),
                    keymap,
                    keymap_path,
                    keymap_recording: None,
                    keymap_message: None,
                    is_palette_open: false,
                    density: Density::Compact,
                    text_zoom: 0,
                    show_minimap: true,
                    column_layout,
                    format_editor: None,
                    formats: formats::FormatLibrary::load(formats_path),
                    line_cache: Default::default(),
                },
            },
            filter_ui,
            focus_scroll: UniformListScrollHandle::new(),
            tab_scroll: gpui::ScrollHandle::new(),
            focus_window: None,
            focus_find_input,
            pane_bounds: Rc::new(Cell::new(Bounds::default())),
            search_input,
            settings_search,
            keymap_record_focus: cx.focus_handle(),
            scroll_handle,
            autoscroll_pointer: point(gpui::px(0.0), gpui::px(0.0)),
            canvas_bounds: Rc::new(Cell::new(Bounds::default())),
            phrase_menu: None,
            color_picker,
            rule_search,
            inspector_editor,
            context_body_bounds: Default::default(),
            columns_query,
            focus_handle,
        };
        // Closing the main window closes the Focus Window with it.
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_window, cx| {
            weak.update(cx, |this, cx| this.close_focus_window(cx)).ok();
            true
        });
        this.model.sources.live.window = this.model.workspace.workspace_state.live_window.max(1_000);
        this.model.sources.live.full_read_limit = this.model.workspace.workspace_state.full_read_limit_lines.clamp(10_000, 20_000_000);
        this.model.sources.live.glob_limit = this.model.workspace.workspace_state.live_glob_limit.clamp(1, 500);
        this.model.sources.live.glob_interval = this.model.workspace.workspace_state.live_glob_interval.clamp(2, 300);
        this.model.settings.density = this.model.workspace.workspace_state.density;
        this.model.workspace.workspace_state.theme.apply(cx);
        this.model.settings.text_zoom = this.model.workspace.workspace_state.text_zoom;
        this.model.settings.column_layout.update_density(this.text_scale());
        this.model.settings.show_minimap = this.model.workspace.workspace_state.show_minimap;
        this.model.view.raw.soft_wrap = this.model.workspace.workspace_state.raw_soft_wrap;
        // Remote Caches live only while the app runs: what a run that
        // stopped short left goes before any tab opens.
        this.remove_all_remote_caches();
        this.restore_active_session(cx);
        // Remote Copies no Log Space holds any more (the app closed in the
        // middle of removing one) are cleared away.
        crate::remote::copy::sweep(&this.copies_root(), &this.copy_dirs_in_use());
        // So are Archive Entries cut off while being unpacked, or held by
        // no Log Space.
        crate::archive_cache::sweep(&this.archive_cache_root(), &this.archive_dirs_in_use());
        this.start_live_pump(cx);
        this
    }
}
