//! `AppModel`: the state of the app, partitioned by owning group, and the
//! commands that run on it (J2 of migrate-to-native-shell). The GPUI layer
//! (`log_gpui::AppView`) holds one and keeps only what names a GPUI type
//! beside it; the nsh layer will hold one too.
//!
//! See `openspec/changes/migrate-to-native-shell/ui-model-map.md` section 1.

pub mod workspace;
pub mod view;
pub mod query;
pub mod histogram;
pub mod focus;
pub mod sources;
pub mod settings;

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

pub struct AppModel {
    pub workspace: workspace::State,
    pub view: view::State,
    pub query: query::State,
    pub histogram: histogram::State,
    pub focus: focus::State,
    pub sources: sources::State,
    pub settings: settings::State,
}

/// The `Cx` a command on `AppModel` gets.
pub type Cx = super::Cx<AppModel>;

impl super::ports::WithCx for AppModel {
    type Cx<'a> = Cx;
}

impl AppModel {
    /// The model of a fresh run: the last session read from `persistence`
    /// (a session of an older format is ignored), the Keymap and the Log
    /// Format library beside it, the settings the session carries applied.
    ///
    /// What needs a `Cx` or a window is the shell's to do after this:
    /// applying the theme, `remove_all_remote_caches`, `restore_active_session`,
    /// the sweeps of Remote Copies and Archive Entries, and the live pump.
    pub fn new(persistence: Option<crate::workspace::SessionPersistence>, remote: crate::ui_model::sources::RemoteUi) -> Self {
        use crate::density::Density;
        use crate::filter::FilterState;
        use crate::filter_index::FilterIndex;
        use crate::focus::FocusTabs;
        use crate::ui_model::focus::panels::{FloatingPanelState, PanelKind};
        use crate::workspace::state::{ContextSidebarState, LeftSidebarState, WorkspaceState};
        use crate::workspace::working_set::ViewMode;
        use std::collections::{HashMap, HashSet};
        use std::sync::Arc;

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
        let expanded_spaces: HashSet<String> =
            workspace_state.projects.iter().flat_map(|p| p.log_spaces.iter().map(|s| s.id.clone())).collect();
        let expanded_projects: HashSet<String> = workspace_state.active_project_id.iter().cloned().collect();

        let mut live = crate::ui_model::sources::live::LiveRuntime::new();
        live.window = workspace_state.live_window.max(1_000);
        live.full_read_limit = workspace_state.full_read_limit_lines.clamp(10_000, 20_000_000);
        live.glob_limit = workspace_state.live_glob_limit.clamp(1, 500);
        live.glob_interval = workspace_state.live_glob_interval.clamp(2, 300);
        let (density, text_zoom, show_minimap, soft_wrap) =
            (workspace_state.density, workspace_state.text_zoom, workspace_state.show_minimap, workspace_state.raw_soft_wrap);

        let mut model = AppModel {
            workspace: workspace::State {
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
                rows_reading: HashSet::new(),
                blocks_read_soon: 0,
                confirm: None,
                notice: keymap_error
                    .or_else(|| imported_now_static.then(|| crate::workspace::session::IMPORTED_NOW_STATIC.to_string())),
                session_save_gen: 0,
                persistence,
            },
            view: view::State {
                longest_row: 0,
                selected_row_pos: None,
                row_flash: None,
                text_selection: None,
                selecting: false,
                autoscroll_dir: (0, 0),
                autoscroll_running: false,
                selection_menu: None,
                view_mode: ViewMode::Parsed,
                raw: crate::ui_model::view::RawViewModel::new(),
            },
            query: query::State::new(FilterState::new(), FilterIndex::default().into()),
            histogram: histogram::State { histogram: Default::default() },
            focus: focus::State {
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
                floating_panels: HashMap::from([(PanelKind::Filter, FloatingPanelState::default_for(PanelKind::Filter))]),
                panel_gesture: None,
                context_sidebar: ContextSidebarState::new(),
            },
            sources: sources::State { live, remote, shell_dialogs: Default::default() },
            settings: settings::State {
                settings_section: Default::default(),
                keymap,
                keymap_path,
                keymap_recording: None,
                keymap_message: None,
                is_palette_open: false,
                density: Density::Compact,
                text_zoom: 0,
                show_minimap: true,
                column_layout: crate::column::ColumnLayoutState::new(),
                format_editor: None,
                formats: crate::ui_model::settings::formats::FormatLibrary::load(formats_path),
                line_cache: Default::default(),
            },
        };
        model.settings.density = density;
        model.settings.text_zoom = text_zoom;
        use crate::ui_model::ports::SettingsPort;
        let scale = model.text_scale();
        model.settings.column_layout.update_density(scale);
        model.settings.show_minimap = show_minimap;
        model.view.raw.soft_wrap = soft_wrap;
        model
    }
}
