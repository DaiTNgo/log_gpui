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
mod workspace_items;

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
    /// The rows of the open view: lines of the files in `parsed_files`.
    pub view: crate::view_data::ViewData,
    /// The rows the Filter, paints, Matches and Focus Pane were last worked
    /// out for: rows after it were appended since (`apply_rows_appended`).
    pub applied_rows: usize,
    pub filter_state: FilterState,
    /// The open view's Filter columns and times: its files' own index
    /// (lean-view-memory), read with `filter_index.read(&view.rows)`.
    pub filter_index: crate::filter_index::ViewIndex,
    pub filter_ui: filter::FilterUi,
    /// The Filter result: the entries that pass it, ascending. The view shows
    /// every entry; Filter only narrows the Focus Pane.
    pub filter_pass: crate::filter::FilterPass,
    /// The row with the longest message, which sets the view's width. Found
    /// when the rows change, never while drawing.
    pub longest_row: usize,
    /// The Focus Tabs of the open view; the open tab holds the Search.
    pub focus: FocusTabs,
    /// The lines the open Focus Tab lists.
    pub focus_rows: Arc<Vec<FocusRow>>,
    /// The row of `focus_rows` with the longest text (sets the pane's width).
    pub focus_longest: usize,
    pub focus_scroll: UniformListScrollHandle,
    /// The scroll of the working-set tab strip.
    pub tab_scroll: gpui::ScrollHandle,
    /// The tab the strip last scrolled into view (index, tab count), so it
    /// scrolls only when the active tab changes, not over the user's scroll.
    pub tab_scrolled_to: Option<(usize, usize)>,
    /// The Focus Window, while the Focus Pane lives there. Never saved.
    pub focus_window: Option<focus_window::FocusWindowHandle>,
    pub focus_find_input: Entity<InputState>,
    /// Focus Find's field must be rewritten from the open tab.
    pub focus_find_dirty: bool,
    /// Bumped by each edit of Focus Find's text; a pause in the typing only
    /// finds the hits of the last one.
    pub focus_find_generation: u64,
    /// The typed text replaced the matcher since the hits were last found.
    pub focus_find_reset: bool,
    /// Focus Find's hits are not those of the typed text yet.
    pub focus_find_pending: bool,
    /// Text selected with the mouse in the Focus Pane (rows are pane rows).
    pub pane_selection: Option<crate::text_selection::TextSelection>,
    pub pane_selecting: bool,
    /// Whether a Filter or Search Expression was in effect at the last render.
    pub pane_has_content: bool,
    /// Where the pane's rows are on screen, written while painting.
    pub pane_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub search_input: Entity<InputState>,
    /// The page of the Settings dialog that is open, and its search field.
    pub settings_section: crate::ui::settings::SettingsSection,
    pub settings_search: Entity<InputState>,
    /// Which Shortcut runs which Command, and where it is saved.
    pub keymap: crate::keymap::Keymap,
    pub keymap_path: std::path::PathBuf,
    /// The Command the Keymap settings wait for a key press for.
    pub keymap_recording: Option<crate::keymap::Command>,
    /// What the last change in the Keymap settings did, or why it did not.
    pub keymap_message: Option<String>,
    /// Holds the key presses while a Shortcut is being recorded.
    pub keymap_record_focus: FocusHandle,
    /// The search field must be rewritten from the tab's query (set when a
    /// tab's session is restored); done at render time, where a window exists.
    pub search_input_dirty: bool,
    /// The Recent Search Expression ↑/↓ shows in the Search field, and the
    /// text typed before stepping into them.
    pub search_history_at: Option<(usize, String)>,
    /// The expression being typed was already recorded once (a pause).
    pub search_history_streak: bool,
    /// The Recent Find expression ↑/↓ shows in the Focus Find field, and the
    /// text typed before stepping into them.
    pub find_history_at: Option<(usize, String)>,
    /// The Find expression being typed was already recorded once (a pause).
    pub find_history_streak: bool,
    pub scroll_handle: UniformListScrollHandle,

    pub selected_row_pos: Option<usize>,
    /// The row the view last jumped to, flashed briefly so it can be found:
    /// (row position, jump count, when).
    pub row_flash: Option<(usize, u64, std::time::Instant)>,
    /// Text selected with the mouse in the Parsed View.
    pub text_selection: Option<crate::text_selection::TextSelection>,
    /// The mouse button is down and the selection follows the pointer.
    pub selecting: bool,
    /// Which way a drag past an edge scrolls: (horizontal, vertical).
    pub autoscroll_dir: (i32, i32),
    pub autoscroll_pointer: Point<Pixels>,
    pub autoscroll_running: bool,
    /// Where the rows are on screen, written while painting and read to turn
    /// a pointer position into a row and a character.
    pub canvas_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The Highlight Rule paint of each entry of the open view.
    pub highlight_paints: Arc<crate::highlight::RowPaints>,
    /// How many shown rows each Highlight Rule matches, by rule id.
    pub rule_counts: HashMap<u64, usize>,
    /// The floating bar of colors (or the palette of a rule).
    pub color_bar: Option<color::ColorBar>,
    /// The count running for the bar's "Everywhere", and what it was for.
    pub bar_count: Option<(color::ColorTarget, Arc<std::sync::atomic::AtomicBool>)>,
    /// The Text Highlights of the active project, ready to paint this frame.
    pub th_matcher: Arc<crate::text_highlight::HighlightMatcher>,
    /// Value Colors for this frame; `None` while they are off.
    pub value_colors: Option<Arc<crate::value_color::ValueColors>>,
    /// The sample telling which Field Columns get a Value Color.
    pub value_sample: text_paint::ValueSample,
    /// The hue menu of a Phrase of a search field: where it opened, the Phrase key, and whether
    /// it opened in the Focus window.
    pub phrase_menu: Option<(gpui::Point<gpui::Pixels>, String, bool)>,
    pub color_picker: Entity<ColorPickerState>,
    /// The custom color of the Phrase menu; its hue becomes the Phrase's hue.
    /// What the last right-click landed on, for the Selection Menu.
    pub selection_menu: Option<selection_menu::SelectionTarget>,
    /// The "+ Add rule" form of the Highlights section.
    pub rule_form: Option<highlights::RuleForm>,
    /// Narrows the value list of the New rule form.
    pub rule_search: Entity<InputState>,
    pub rule_search_scope: Option<String>,
    /// Read-only editor showing the selected line, so its text can be selected and copied.
    pub inspector_editor: Entity<EditorState>,
    /// What `inspector_editor` currently holds (`None`: no line selected).
    pub inspector_text: Option<String>,
    pub is_palette_open: bool,

    pub file_name: String,
    pub file_format: String,
    pub floating_panels: HashMap<PanelKind, FloatingPanelState>,
    pub panel_gesture: Option<PanelGesture>,
    pub density: Density,
    /// Zoom steps of the log text (`⌘+` / `⌘−`), kept as an app setting.
    pub text_zoom: i8,
    /// Whether the minimap shows beside the log table.
    pub show_minimap: bool,
    /// The Time Histogram of the open view: its axis and counts.
    pub histogram: time_histogram::HistogramState,
    pub column_layout: ColumnLayoutState,
    /// Live reading: sources, Follow and Pause.
    pub live: live::LiveRuntime,
    /// The newest Search scan asked for: an older one that finishes is
    /// dropped.
    pub search_generation: u64,
    /// The texts of the rows the Search scan reads, kept between scans.
    /// The Scan looking for the Matches of the Search Expression typed last.
    pub(crate) search_scan: Option<search::SearchScan>,
    /// The Scan checking the Filter conditions that need the rows' text.
    pub(crate) filter_scan: Option<filter::FilterScan>,
    /// The Scan painting the rows a Highlight Rule needs the text of.
    pub(crate) paint_scan: Option<highlights::PaintScan>,
    /// The rules needing the text, and the rows left for that Scan.
    pub(crate) paint_scan_wanted: Option<(Vec<crate::highlight::TextRule>, Vec<(usize, u8)>)>,
    /// How far it is: rows read, of those to read.
    pub filter_scanning: Option<(usize, usize)>,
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
    /// The newest Time Range edit waiting for its debounce.
    pub time_range_generation: u64,
    /// How often the view was refreshed each way (tests and the perf probe
    /// read it to see which path a change took).
    pub refreshes: RefreshCounts,
    /// How often finding the row of a line walked every row (a stale
    /// selected position), and the row that walk found.
    pub entry_scans: std::cell::Cell<usize>,
    entry_found: std::cell::Cell<Option<usize>>,
    /// Servers, the SSH hub and their dialogs.
    pub remote: remote::RemoteUi,
    pub server_dialog: Option<server_dialog::ServerDialog>,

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
    pub context_sidebar: ContextSidebarState,
    /// Where the context sidebar's body was last drawn.
    pub context_body_bounds: std::rc::Rc<std::cell::Cell<gpui::Bounds<gpui::Pixels>>>,
    pub expanded_projects: HashSet<String>,
    /// Log Spaces whose file list is open in the sidebar.
    pub expanded_spaces: HashSet<String>,

    /// Inline rename of a sidebar row (project, Log Space or file), if any.
    pub renaming: Option<rename::RenameState>,
    /// The Go to bar above the view, when open.
    pub go_to: Option<go_to::GoToState>,
    /// The note the last Go to left in `notice`, dropped when the line moves on.
    pub go_to_notice: Option<String>,
    /// The Log Format editor, when open.
    pub format_editor: Option<format_editor::FormatEditor>,
    /// The Log Format library (app config) and its compiled templates.
    pub formats: formats::FormatLibrary,
    /// The compiled line reading (Detected Fields) and its background reading.
    pub line_cache: line_config::LineCache,
    /// Search of the Detected Fields in the Columns section.
    pub columns_query: Entity<InputState>,

    /// Raw View or Parsed View of the focused tab.
    pub view_mode: ViewMode,
    pub raw: raw::RawViewState,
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
                    if this.focus.find().query != text {
                        this.on_focus_find_changed(&text, cx);
                    }
                }
                InputEvent::PressEnter { shift, .. } => {
                    this.record_search_history(cx);
                    this.search_history_streak = false;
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
                    if this.focus.search().query == text {
                        return;
                    }
                    this.search_history_at = None;
                    if text.trim().is_empty() {
                        this.search_history_streak = false;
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
            view: Default::default(),
            applied_rows: 0,
            filter_state,
            filter_index: filter_index.into(),
            filter_ui,
            filter_pass: Default::default(),
            longest_row: 0,
            focus: FocusTabs::new(),
            focus_rows: Arc::new(Vec::new()),
            focus_longest: 0,
            focus_scroll: UniformListScrollHandle::new(),
            tab_scroll: gpui::ScrollHandle::new(),
            tab_scrolled_to: None,
            focus_window: None,
            focus_find_input,
            focus_find_dirty: true,
            focus_find_generation: 0,
            focus_find_reset: false,
            focus_find_pending: false,
            pane_selection: None,
            pane_selecting: false,
            pane_has_content: false,
            pane_bounds: Rc::new(Cell::new(Bounds::default())),
            search_input,
            settings_section: Default::default(),
            settings_search,
            keymap,
            keymap_path,
            keymap_recording: None,
            keymap_message: None,
            keymap_record_focus: cx.focus_handle(),
            search_input_dirty: true,
            search_history_at: None,
            search_history_streak: false,
            find_history_at: None,
            find_history_streak: false,
            scroll_handle,
            selected_row_pos: None,
            row_flash: None,
            text_selection: None,
            selecting: false,
            autoscroll_dir: (0, 0),
            autoscroll_pointer: point(gpui::px(0.0), gpui::px(0.0)),
            autoscroll_running: false,
            canvas_bounds: Rc::new(Cell::new(Bounds::default())),
            highlight_paints: Arc::default(),
            rule_counts: HashMap::new(),
            color_bar: None,
            bar_count: None,
            th_matcher: Arc::default(),
            value_colors: None,
            value_sample: Default::default(),
            phrase_menu: None,
            color_picker,
            selection_menu: None,
            rule_form: None,
            rule_search,
            rule_search_scope: None,
            inspector_editor,
            inspector_text: None,
            is_palette_open: false,
            file_name: String::new(),
            file_format: "Text Log".to_string(),
            floating_panels: HashMap::from([
                (PanelKind::Filter, FloatingPanelState::default_for(PanelKind::Filter)),
            ]),
            panel_gesture: None,
            density: Density::Compact,
            text_zoom: 0,
            show_minimap: true,
            histogram: Default::default(),
            column_layout,
            live: live::LiveRuntime::new(),
            refreshes: RefreshCounts::default(),
            entry_scans: std::cell::Cell::new(0),
            entry_found: std::cell::Cell::new(None),
            search_generation: 0,
            search_scan: None,
            filter_scan: None,
            paint_scan: None,
            paint_scan_wanted: None,
            filter_scanning: None,
            loads: HashMap::new(),
            load_queue: Vec::new(),
            archive_queue: Vec::new(),
            warm: Default::default(),
            read_progress_shown: false,
            rows_epoch: 0,
            time_range_generation: 0,
            remote,
            server_dialog: None,
            workspace_state,
            parsed_files: HashMap::new(),
            no_timestamp_files: HashSet::new(),
            project_switcher_open: false,
            project_switcher_index: 0,
            project_renaming: None,
            project_rename_buffer: String::new(),
            sidebar_state: LeftSidebarState::new(),
            context_sidebar: ContextSidebarState::new(),
            context_body_bounds: Default::default(),
            expanded_projects,
            expanded_spaces,
            renaming: None,
            go_to: None,
            go_to_notice: None,
            line_cache: Default::default(),
            format_editor: None,
            formats: formats::FormatLibrary::load(formats_path),
            columns_query,
            view_mode: ViewMode::Parsed,
            raw: raw::RawViewState::new(),
            new_space: None,
            dropped_archives_reading: 0,
            rows_reading: std::collections::HashSet::new(),
            blocks_read_soon: 0,
            confirm: None,
            notice: keymap_error
                .or_else(|| imported_now_static.then(|| crate::workspace::session::IMPORTED_NOW_STATIC.to_string())),
            session_save_gen: 0,
            persistence,
            focus_handle,
        };
        // Closing the main window closes the Focus Window with it.
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_window, cx| {
            weak.update(cx, |this, cx| this.close_focus_window(cx)).ok();
            true
        });
        this.live.window = this.workspace_state.live_window.max(1_000);
        this.live.full_read_limit = this.workspace_state.full_read_limit_lines.clamp(10_000, 20_000_000);
        this.live.glob_limit = this.workspace_state.live_glob_limit.clamp(1, 500);
        this.live.glob_interval = this.workspace_state.live_glob_interval.clamp(2, 300);
        this.density = this.workspace_state.density;
        this.workspace_state.theme.apply(cx);
        this.text_zoom = this.workspace_state.text_zoom;
        this.column_layout.update_density(this.text_scale());
        this.show_minimap = this.workspace_state.show_minimap;
        this.raw.soft_wrap = this.workspace_state.raw_soft_wrap;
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
