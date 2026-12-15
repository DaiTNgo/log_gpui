//! The log viewer's UI in Rust on Native Shell (task 4.1 of the openspec
//! change `migrate-to-native-shell`): the workspace of the redesign canvas
//! ("01b · Workspace", its Log tab): Static Log Spaces of local files, each
//! one tab, its files merged by timestamp (`log_core`'s space view) into one
//! `virtual_list`, with a SOURCE column when there is more than one file.
//!
//! Layout: the app's own title bar (the system's is hidden) across the top.
//! Under it, on the left, the left dock (Log Spaces / Devices / Commands) and
//! the center (tab bar; view bar with Search and Go to time; the Parsed View
//! with its overview ruler; the Bottom View under it, `bottom`),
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
//! The gutter selects whole lines (click, drag, Shift-click, ⌘-click); B
//! bookmarks them, ⇧B adds them to the last Bookmark, and the Focus Pane's
//! Bookmarks tab shows the cards. Text selected in a cell takes a Marker (M)
//! or is highlighted everywhere (H). ⌘Z takes back any of these and Go to
//! time (`marks`, `bookmarks`).
//!
//! The Terminal (⌃`, `terminal`) runs `/` commands and `!` shell commands
//! on a Device, and says how many lines each caused. The Bottom View
//! (`bottom`, ⌘J) has four groups of tabs: Focus Tabs, Bookmarks, the
//! Terminal (on a Live Log Space) and the Inspector (⌘I); any part can sit
//! on the Left or Right of it or open in a window of its own. It starts
//! hidden on each opening of a Log Space.
//!
//! Go to time (⌃G) jumps to the first line at or after a clock or `-15m`, with
//! Undo in the status bar. Search (`search`) paints its Matches in the view,
//! marks them on the ruler and moves between them with ↑↓ / Enter. Filter
//! conditions, Highlight rules, the Devices list and the Focus Tab's lines are drawn but not wired: no screen
//! behind them is ported yet. Columns, the docks and the Inspector work.
//!
//! Modules: `state` holds every signal of the window in one `Copy` handle
//! (`Ws`) and the actions on it; each part of the layout is a function of a
//! `Ws` in its own module (`title`, `left_dock`, `tab_bar`, `view_bar`,
//! `grid`, `inspector`, `bottom`, `right_dock`, `focus_pane`, `status_bar`,
//! `picker_ui`, `palette_ui`); `kit` has the palette, icons and small builders. `file`,
//! `space` and `picker` are the non-UI parts (reading, merging, listing).

/// The app's name: the window's title (`main.rs`) and the title bar's
/// first crumb when no `.logviewer/` names a Project (`title`). Keep it the
/// same as `name` in `nsh.json`.
pub const APP_NAME: &str = "log_nsh";

pub mod activity;
pub mod device;
pub mod file;
pub mod formats;
pub mod mcp;
pub mod picker;
pub mod prefs;
#[doc(hidden)]
pub mod probe;
pub mod space;
/// Agent Tabs' Views reached from tests (`tests/agent_tab_views.rs`).
#[cfg(feature = "testing")]
#[doc(hidden)]
pub mod view_testing;

mod actions;
mod agent_group;
mod ansi;
mod archives;
mod filter_hl;
mod bookmarks;
mod bottom;
mod cache_move;
mod commands;
mod diagnostics;
mod config_file;
mod disk_sweep;
mod duration_fmt;
mod focus_pane;
mod fonts;
mod grid;
mod history;
mod index_cache;
mod inspector;
mod kept_bookmarks;
mod kit;
mod layers;
mod left_dock;
mod live;
mod marks;
mod os_words;
mod more_cmds;
mod log_format_ui;
mod page;
mod perf_monitor;
mod pretty;
mod cmd_args;
mod cmd_ctx;
mod col_resize;
mod palette_ui;
mod devices;
mod picker_ui;
mod right_dock;
mod saved;
mod start;
mod search;
mod space_ask;
mod space_cmds;
mod space_cleanup;
mod settings;
mod settings_cmds;
mod state;
mod status_bar;
mod tab_bar;
mod theme_ui;
mod terminal;
mod time_delta;
mod title;
mod view_bar;
mod view_nav;
mod view_cmds;
mod warm;

pub use crate::grid::ROW_H;
pub use crate::state::{Cols, SharedSpace};

use crate::kit::{pal, size};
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
    // IBM Plex, built in: before any text is measured.
    fonts::register();
    let w = Ws::new();
    // Unit tests of the MCP tools reach the window through a bridge.
    #[cfg(test)]
    mcp::cmds::testing::hook(w);
    kit::bars::install();
    col_resize::install(w);
    // Every Shell's emulator: nsh's own, in the palette's colors (the page is light in any appearance).
    provide_context(nsh_base::TerminalEmulatorFactory::new(|size, scrollback| Box::new(ansi::Lit::new(size, scrollback))));
    settings::apply_at_start(w);
    perf_monitor::apply_at_start(&w.set.prefs.get_untracked());
    theme_ui::apply_at_start(w);
    let look = computed(move || w.set.prefs.with(|p| (p.row_h().to_bits(), p.switch("syntaxColor"), p.switch("valueColors"))));

    // Search, the Filter and the Highlight Rules of the window's View; an
    // Agent Tab's View starts its own (`state::View::new`).
    search::install(w);
    w.fh.start(w);
    live::install(w);
    // Tests of the MCP tools reach the window through a bridge of their own.
    #[cfg(feature = "testing")]
    mcp::rows::testing::install(w);
    #[cfg(feature = "testing")]
    view_testing::install(w);
    // Each column as wide as its longest value, in both views.
    effect(move || {
        let widths = grid::col_widths(w);
        if w.widths.with_untracked(|v| *v != widths) {
            w.widths.set(widths);
        }
    });
    // The Log Format of the shown Log Space changed (or another shows): a
    // column it no longer has forgets its switch; a new one shows (ADR-0022).
    effect(move || {
        let Some(fields) = w.file.with(|f| f.as_ref().map(|f| f.space.reading.fields.clone())) else { return };
        if w.cols.with_untracked(|c| c.off.iter().any(|k| !fields.contains(k))) {
            w.cols.update(|c| c.keep_only(&fields));
        }
    });
    // The commands' shortcuts (⌘K, ⌘O, ⌃G, ⌘I, ...) are bound by the
    // Command Palette's registry: `palette_ui::palette_keys` below.
    on_key("escape", move |_| {
        // A Column Resize Handle held: Esc only lets go of it, nothing is set.
        if col_resize::cancel() {
            return;
        }
        if w.pk.open.get() {
            w.close_picker();
        } else if w.target().is_some() {
            w.end_target();
        } else if !w.palette.open.get() && w.marks.lines.with(|v| !v.is_empty()) {
            // Esc lets go of the Line Selection.
            w.marks.lines.set(Vec::new());
        }
    });
    marks::keys(w);
    more_cmds::install(w);
    focus_pane::install(w);
    history::install(w);
    terminal::install(w);
    commands::install(w);
    bottom::install(w);
    kept_bookmarks::install(w);
    // The Log Spaces and tabs kept at quit come back; the tab shown then is
    // read, unless a file from the command line is to show.
    // Before the saved Log Spaces are read: their files open through it.
    index_cache::install(w);
    saved::install(w, open_path().is_none());
    // Tabs left keep their lines within the Warm Tab Budget (rule 44).
    warm::install(w);
    space_cleanup::install(w);
    archives::install(w);
    // The MCP Server follows its settings (off by default).
    mcp::install(w);

    // The file from the command line opens as a new Log Space, after the kept
    // ones; a Static Log Space of just that file opens instead, if there is one.
    if let Some(path) = open_path() {
        w.open_new_space(vec![path], None, Vec::new());
    }

    // Title bar on top; under it the left dock and the center, with the status bar
    // under both, and the right dock beside them all, down to the bottom.
    let main = move || {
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
                            .relative()
                            // Over the top of the rows (and the ruler's band): out of the flow.
                            .child(bookmarks::target_strip(w, "target-strip"))
                            .child(
                                // The header and the rows scroll sideways together (MESSAGE
                                // as wide as the widest one); the bars show while scrolling,
                                // over the rows' bottom and over the ruler (no column is pinned).
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .relative()
                                    .child(
                                        scroll()
                                            .horizontal()
                                            .scrollbar(false)
                                            .element_ref(&w.hscroll)
                                            .flex_1()
                                            .min_h(px(0.0))
                                            .on_layout(move |b: &Bounds<Points>| w.hscroll_w.set(b.size.width.0))
                                            .on_scroll(move |e: &ScrollEvent| col_resize::scrolled(col_resize::Pane::Main, e.offset.x.0))
                                            .test_id("hscroll")
                                            .child(
                                                view()
                                                    .w(move || Length::from(px(grid::content_width(w))))
                                                    .min_w(relative(1.0))
                                                    .h_full()
                                                    .relative()
                                                    .child({
                                                        // The layout as a memo: a Live batch (it reads `file`) leaves the header as it is.
                                                        let head = computed(move || (w.view_cols(), w.cols_hidden()));
                                                        dynamic(move || {
                                                            let (cols, hidden) = head.get();
                                                            grid::column_header(w, &cols, hidden, "columns")
                                                        })
                                                    })
                                                    .child(
                                                        view()
                                                            .flex_1()
                                                            .min_h(px(0.0))
                                                            .relative()
                                                            .test_id("gridbox")
                                                            .child(dynamic(move || {
                                                                // Density, Syntax Color and Value Colors draw the rows anew.
                                                                look.get();
                                                                grid::grid(w)
                                                            }))
                                                            // The columns' rules, once for all rows, over them.
                                                            .child(grid::col_rules(w, move || w.line_count() as f32 * w.set.prefs.with(|p| p.row_h()))),
                                                    )
                                                    // The guide line of a Column Resize Handle held, over the header and the rows.
                                                    .child(col_resize::guide(col_resize::Pane::Main)),
                                            ),
                                    )
                                    .child(grid::bar(w.hscroll, nsh_core::geometry::Axis::Horizontal, "hbar", "Scroll sideways")),
                            )
                            // The overview ruler starts under the Column Header (whose band goes on
                            // above it), beside the rows; the vertical bar lies over it.
                            .child(
                                view()
                                    .h_full()
                                    .flex_none()
                                    .child(view().h(px(size::COL_HEADER_H)).flex_none().bg(rgb(pal::DOCK.get())).border_b(px(1.0)).border_color(rgb(pal::LINE.get())))
                                    .child(view().flex_1().min_h(px(0.0)).relative().child(grid::ruler(w)).child(grid::bar(w.list, nsh_core::geometry::Axis::Vertical, "vbar", "Scroll lines"))),
                            ),
                    )
                    .child(bottom::bottom_view(w))
        };
        // What the center shows, as a memo: closing or moving a background tab
        // (it writes `tabs`) does not make the whole log view again, and what
        // each builder reads is not tracked here.
        #[derive(Clone, PartialEq)]
        enum Center {
            Page(state::Page),
            Start,
            Log,
        }
        let what = computed(move || match w.page.get() {
            Some(p) => Center::Page(p),
            // No tab yet (or none left): the start page.
            None if w.tabs.with(|v| v.is_empty()) => Center::Start,
            None => Center::Log,
        });
        let center = view().flex_1().min_w(px(0.0)).child(tab_bar::tab_bar(w)).child(dynamic(move || match what.get() {
            Center::Page(p) => untracked(|| page::page_view(w, p)),
            Center::Start => untracked(|| start::start_page(w)),
            Center::Log => untracked(|| log_view()),
        }));
        view()
            .flex_1()
            .relative()
            .bg(rgb(pal::BG.get()))
            .text_color(rgb(pal::FG.get()))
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
            // The Bottom View's drop places while a ⋮⋮ is held, and the parts in windows of their own.
            .child(bottom::drop_hint(w))
            .child(bottom::grab_cursor(w))
            .child(col_resize::cursor_overlay())
            .child(bottom::windows(w))
            .child(picker_ui::picker_overlay(w))
            .child(space_ask::overlay(w))
            .child(live::edit::overlay(w))
            .child(live::ui::sign_in_overlay(w))
            // Files or folders dropped anywhere on the window open as a new Log Space.
            .on_file_drop(move |e: &nsh_core::element::FileDropEvent| w.drop_files(e))
    };
    // A new Theme builds the window again (nsh reads a color when it builds an
    // element); the Command Palette and the theme list stay, so their field
    // keeps the keys while a theme is previewed.
    let content = move || {
        view()
            .flex_1()
            .relative()
            // The text of the overlays outside `main` (the Command Palette, the theme list).
            .text_color(move || {
                w.theme.generation.get();
                rgb(pal::FG.get())
            })
            .child(dynamic(move || {
                w.theme.generation.get();
                untracked(main)
            }))
            .child(palette_ui::palette_overlay(w))
            .child(theme_ui::theme_overlay(w))
            .child(palette_ui::palette_keys(w))
    };
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(size::TITLE_BAR_H));
    let mut attrs = WindowAttributes::default();
    attrs.title_bar = Some(bar);
    app_window().id("main").attributes(attrs).content(content)
}
