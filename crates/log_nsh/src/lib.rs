//! The log viewer's UI in Rust on Native Shell (task 4.1 of the openspec
//! change `migrate-to-native-shell`): the workspace of the redesign canvas
//! ("01b · Workspace", its Log tab): Static Log Spaces of local files, each
//! one tab, its files merged by timestamp (`log_core`'s space view) into one
//! `virtual_list`, with a SOURCE column when there is more than one file.
//!
//! Layout: the app's own title bar (the system's is hidden) across the top.
//! Under it, on the left, the left dock (Log Spaces / Devices / Contents) and
//! the center (tab bar; view bar with Search and Go to time; the Parsed View
//! with its overview ruler; the Inspector below the view; the Focus Pane),
//! with the status bar under both. On the right, the right dock runs the full
//! height from the title bar to the bottom, as in Zed: one panel at a time
//! (Filter / Highlights / Columns), each with a head line of its name and
//! summary, and a footer in line with the status bar whose buttons pick the
//! panel or hide the dock; while it is hidden, a button at the end of the
//! status bar shows it again.
//!
//! Open files (⌘O, or the left dock's button) shows the app's own picker:
//! Recent spaces, then folders to browse with ticks, a typed file or glob, a
//! sentence saying what Open will do (a new space, or into an open one), and
//! "Browse this Mac…" for the system's dialog. Servers come with the Devices
//! dock. A file named on the command line opens as the first space.
//!
//! Go to time (⌃G) jumps to the first line at or after a clock or `-15m`, with
//! Undo in the status bar. Search, Filter conditions, Highlight rules, the
//! Devices list and the Focus Tab's lines are drawn but not wired: no screen
//! behind them is ported yet. Columns, the docks and the Inspector work.
//!
//! Modules: `state` holds every signal of the window in one `Copy` handle
//! (`Ws`) and the actions on it; each part of the layout is a function of a
//! `Ws` in its own module (`title`, `left_dock`, `tab_bar`, `view_bar`,
//! `grid`, `inspector`, `right_dock`, `focus_pane`, `status_bar`,
//! `picker_ui`); `kit` has the palette, icons and small builders. `file`,
//! `space` and `picker` are the non-UI parts (reading, merging, listing).

pub mod device;
pub mod file;
pub mod picker;
pub mod space;

mod focus_pane;
mod grid;
mod inspector;
mod kit;
mod left_dock;
mod page;
mod devices;
mod picker_ui;
mod right_dock;
mod state;
mod status_bar;
mod tab_bar;
mod title;
mod view_bar;

pub use crate::grid::ROW_H;
pub use crate::state::{Cols, SharedSpace};

use crate::kit::pal;
use crate::state::Ws;
use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes};
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;
use std::path::PathBuf;
use std::sync::Mutex;

static OPEN_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The file the root component opens (the first command line argument).
pub fn set_open_path(path: Option<PathBuf>) {
    *OPEN_PATH.lock().unwrap() = path;
}

fn open_path() -> Option<PathBuf> {
    OPEN_PATH.lock().unwrap().clone()
}

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import.
#[native_module("log-nsh/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The app's root component: the state of the window, its keys, and its layout.
/// Each part of the layout is a module, a function of the state ([`Ws`]).
#[component]
pub fn App() -> impl IntoElement {
    let w = Ws::new();

    // ⌃G puts the caret in the Go to time field.
    on_key("ctrl+g", move |_| w.gt_field.focus());
    on_key("mod+o", move |_| w.open_picker());
    on_key("escape", move |_| {
        if w.pk_open.get() {
            w.close_picker();
        }
    });

    // The file from the command line opens as the first Log Space.
    if let Some(path) = open_path() {
        w.open_space(vec![path], None);
    }

    // Title bar on top; under it the left dock and the center, with the status bar
    // under both, and the right dock beside them all, down to the bottom.
    let content = move || {
        // The Log Space's view, or the page (Settings, a Log Format, a Device) shown over it.
        let log_view = move || {
            view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(view_bar::view_bar(w))
                    .child(
                        view()
                            .flex_1()
                            .min_h(px(0.0))
                            .flex_row()
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(dynamic(move || grid::column_header(w.cols.get(), w.merged())))
                                    .child(view().flex_1().min_h(px(0.0)).test_id("gridbox").child(grid::grid(w))),
                            )
                            .child(grid::ruler(w)),
                    )
                    .child(inspector::inspector_dock(w))
                    .child(focus_pane::focus_pane(w))
        };
        let center = view()
            .flex_1()
            .min_w(px(0.0))
            .child(tab_bar::tab_bar(w))
            .child(dynamic(move || match w.page.get() {
                Some(p) => page::page_view(w, p),
                None => log_view(),
            }));
        view()
            .flex_1()
            .relative()
            .bg(rgb(pal::BG))
            .text_color(rgb(pal::FG))
            .child(title::title(w))
            .child(
                view()
                    .flex_1()
                    .flex_row()
                    .min_h(px(0.0))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(view().flex_1().min_h(px(0.0)).flex_row().child(when(move || w.left.get().is_some(), move || left_dock::left_dock(w))).child(center))
                            // Each tab has its own status bar and right dock: a Device tab's are its own.
                            .child(dynamic(move || match devices::shown(w) {
                                Some(n) => untracked(|| devices::tab::status_bar(w, n)),
                                None => untracked(|| status_bar::status_bar(w)),
                            })),
                    )
                    .child(dynamic(move || match devices::shown(w) {
                        // A row, so the dock inside keeps the full height.
                        Some(n) => untracked(|| view().flex_none().flex_row().child(devices::files::right_dock(w, n))),
                        None => untracked(|| view().flex_none().flex_row().child(right_dock::right_dock(w))),
                    })),
            )
            .child(picker_ui::picker_overlay(w))
    };
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(34.0));
    let mut attrs = WindowAttributes::default();
    attrs.title_bar = Some(bar);
    app_window().id("main").attributes(attrs).content(content)
}
