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
pub use log_core::ui_model::app as model;
pub mod shell;
pub use shell::ModelRt;

use crate::theme::AppThemeExt as _;
use gpui::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable, Pixels, Point,
    UniformListScrollHandle, Window, point,
};
use gpui_component::color_picker::{ColorPickerEvent, ColorPickerState};
use std::cell::Cell;
use std::rc::Rc;
use gpui_component::input::{EditorState, InputEvent, InputState};

pub use crate::count::format_count;

pub use log_core::ui_model::{AppModel, ConfirmAction, RefreshCounts};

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
    /// What the Raw View keeps that names a GPUI type.
    pub raw_gpui: raw::RawGpui,
    /// Where the Time Histogram strip was drawn, written while painting.
    pub histogram_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The three inputs of the Log Format editor (the editor's data is `model.settings.format_editor`).
    pub format_inputs: Option<format_editor::FormatInputs>,
    /// What the New Log Space dialog holds that names a GPUI type.
    pub new_space_gui: Option<spaces::NewSpaceGui>,
    /// The input of the inline rename in the sidebar.
    pub rename_gui: Option<rename::RenameGui>,
    /// The dialogs with native inputs (3.7b gives them `TextField`s); `sync_shell_dialogs`
    /// tells the model which are open.
    pub remote_gui: remote::RemoteGui,
    /// What drives the model: its `Cx`, inbox and pending effects (`shell.rs`).
    pub mrt: ModelRt,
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
        let filter_ui = filter::FilterUi::new(window, cx);

        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search lines…  e.g. timeout && (db || cache)")
        });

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

        let (mrt, woken) = ModelRt::new(cx.background_executor().clone());
        let mut this = Self {
            model: {
                let mut model = AppModel::new(persistence, remote);
                model.sources.shell_syncs_live = true;
                model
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
            raw_gpui: Default::default(),
            histogram_bounds: Default::default(),
            format_inputs: None,
            new_space_gui: None,
            rename_gui: None,
            remote_gui: Default::default(),
            mrt,
        };
        this.start_model_pump(woken, cx);
        // Closing the main window closes the Focus Window with it.
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_window, cx| {
            weak.update(cx, |this, cx| this.close_focus_window(cx)).ok();
            true
        });
        this.model.workspace.workspace_state.theme.apply(cx);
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
        // Index Caches of files no Log Space holds, or not opened for long.
        this.model.drop_unused_index_caches();
        this.start_live_pump(cx);
        this
    }
}
