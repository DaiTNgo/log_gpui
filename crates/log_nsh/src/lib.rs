//! The log viewer's UI in Rust on Native Shell (task 4.1 of the openspec
//! change `migrate-to-native-shell`): the workspace layout of the redesign
//! canvas ("01b · Workspace"): title bar, left dock (Log Spaces / Servers /
//! Contents), tab bar and breadcrumb, the Parsed View of one file opened from
//! the command line (through `log_core`'s Line Index and a `virtual_list`),
//! bottom dock (Focus), right dock (Filter / Columns / Highlights and the
//! Inspector) and status bar. The docks are toggled from the status bar, as in
//! the design. Search, Filter and the Servers list are layout only here: no
//! screen behind them is ported yet.

pub mod file;

use crate::file::{DEFAULT_COLOR, LogFile, ParsedRow, spans_of};
use nsh_core::element::desktop::window as app_window;
use nsh_core::element::input;
use nsh_core::prelude::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const ROW_H: f32 = 22.0;
const BLOCK: usize = 64;

/// The workspace palette (the light "Paper" look of the redesign canvas).
mod pal {
    pub const BG: u32 = 0xFFFFFF;
    pub const CHROME: u32 = 0xEEF0F4;
    pub const DOCK: u32 = 0xF7F8FA;
    pub const LINE: u32 = 0xDFE3EA;
    pub const LINE_SOFT: u32 = 0xEBEEF2;
    pub const SEP: u32 = 0xD5D9E0;
    pub const FG: u32 = 0x1F2430;
    pub const FG2: u32 = 0x3A4250;
    pub const MUTED: u32 = 0x5B6474;
    pub const FAINT: u32 = 0x8A93A1;
    pub const GHOST: u32 = 0xA3ABB8;
    pub const ACCENT: u32 = 0x1D5BD6;
    pub const ACCENT_BORDER: u32 = 0xC9D3E4;
    pub const HOVER: u32 = 0xE8EBF0;
    pub const PRESSED: u32 = 0xE3E8F0;
    pub const SELECTED: u32 = 0xEEF3FC;
    pub const GREEN_DOT: u32 = 0x1F9D5C;
}

const MONO: &str = "Menlo";

static OPEN_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The file the root component opens (the first command line argument).
pub fn set_open_path(path: Option<PathBuf>) {
    *OPEN_PATH.lock().unwrap() = path;
}

fn open_path() -> Option<PathBuf> {
    OPEN_PATH.lock().unwrap().clone()
}

/// The opened file, shared with the row closures; signals compare by identity.
#[derive(Clone)]
pub struct SharedFile(pub Arc<LogFile>);
impl PartialEq for SharedFile {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

/// One aligned block of parsed rows, so a screen of rows is one read, not one per row.
#[derive(Default)]
struct Cache {
    start: usize,
    rows: Vec<ParsedRow>,
    valid: bool,
}

fn with_row<T>(cache: &Mutex<Cache>, file: &LogFile, n: usize, f: impl FnOnce(&Cache, usize) -> T) -> T {
    let mut c = cache.lock().unwrap();
    let start = n / BLOCK * BLOCK;
    if !c.valid || c.start != start {
        c.start = start;
        c.valid = true;
        c.rows = file.parsed(start, BLOCK);
    }
    f(&c, n - start)
}

/// Which panel the left dock shows (the three buttons at the left of the status bar).
#[derive(Clone, Copy, PartialEq, Eq)]
enum LeftPanel {
    Spaces,
    Servers,
    Contents,
}

// ----- small builders -------------------------------------------------------

fn mono(s: impl IntoReactive<SharedString>) -> Text {
    text(s).font_family(MONO).text_size(px(12.0)).whitespace_nowrap()
}

fn ui(s: impl IntoReactive<SharedString>) -> Text {
    text(s).text_size(px(12.5)).whitespace_nowrap()
}

/// A small caps-like section caption (TIME RANGE, LEVEL, INSPECTOR…).
fn cap(s: impl IntoReactive<SharedString>) -> Text {
    text(s).text_size(px(11.0)).font_weight(FontWeight(600)).text_color(rgb(pal::MUTED)).whitespace_nowrap()
}

/// A 1 px vertical separator of the title and status bars.
fn vsep() -> View {
    view().w(px(1.0)).h(px(14.0)).mx(px(6.0)).bg(rgb(pal::SEP))
}

fn spacer() -> View {
    view().flex_1()
}

/// A compact text button of the chrome; `on` paints it pressed.
fn chip(label: &'static str, id: &'static str, on: impl Fn() -> bool + 'static, press: impl Fn() + 'static) -> View {
    let on = std::rc::Rc::new(on);
    let (on_bg, on_fg) = (on.clone(), on);
    view()
        .h(px(22.0))
        .px(px(8.0))
        .rounded(px(5.0))
        .justify_center()
        .items_center()
        .cursor_pointer()
        .bg(move || rgb(if on_bg() { pal::PRESSED } else { pal::CHROME }))
        .hover(|s| s.bg(rgb(pal::HOVER)))
        .test_id(id)
        .label(label)
        .on_press(press)
        .child(ui(label).text_size(px(12.0)).text_color(move || rgb(if on_fg() { pal::ACCENT } else { pal::FG2 })))
}

/// A row of a left-dock tree: chevron, dot, label, a muted sub-label.
fn tree_row(pad: f32, chev: &'static str, dot: u32, label: impl Into<SharedString>, sub: impl Into<SharedString>, selected: bool) -> View {
    view()
        .h(px(26.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .pl(px(pad))
        .pr(px(8.0))
        .bg(rgb(if selected { pal::SELECTED } else { pal::DOCK }))
        .hover(|s| s.bg(rgb(pal::HOVER)))
        .child(text(chev).text_size(px(10.0)).w(px(10.0)).text_color(rgb(pal::MUTED)))
        .child(view().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(rgb(dot)))
        .child(ui(label.into()).text_color(rgb(if selected { pal::ACCENT } else { pal::FG })).font_weight(FontWeight(if selected { 600 } else { 400 })))
        .child(mono(sub.into()).flex_1().truncate().text_size(px(11.0)).text_color(rgb(pal::FAINT)))
}

// ----- the Parsed View grid -------------------------------------------------

const COL_N: f32 = 76.0;
const COL_TIME: f32 = 180.0;
const COL_LEVEL: f32 = 60.0;
const COL_MODULE: f32 = 200.0;

/// A message cell with Syntax Color: stretches of the text in the color of their token.
fn colored(line: &str) -> Text {
    let mut out = mono("").text_color(rgb(DEFAULT_COLOR));
    let mut at = 0usize;
    for s in spans_of(line) {
        if s.start > at {
            out = out.child(SharedString::from(line[at..s.start].to_string()));
        }
        out = out.child(text(SharedString::from(line[s.start..s.end].to_string())).text_color(rgb(s.color)));
        at = s.end;
    }
    if at < line.len() {
        out = out.child(SharedString::from(line[at..].to_string()));
    }
    out
}

/// The gutter: the Error / Warn tick, then the row number, right-aligned.
fn gutter(n: usize, marker: Option<u32>, selected: bool) -> View {
    view()
        .w(px(COL_N))
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(6.0))
        .pr(px(10.0))
        .child(view().w(px(3.0)).h(px(12.0)).bg(rgb(marker.unwrap_or(pal::BG))))
        .child(mono(format!("{}", n + 1)).text_color(rgb(if selected { pal::ACCENT } else { pal::FAINT })))
}

fn parsed_row(n: usize, r: &ParsedRow, selected: bool) -> View {
    view()
        .h(px(ROW_H))
        .flex_row()
        .items_center()
        .bg(rgb(if selected { pal::SELECTED } else { pal::BG }))
        .child(gutter(n, r.marker, selected))
        .child(mono(r.time.clone()).w(px(COL_TIME)).truncate().text_color(rgb(pal::MUTED)))
        .child(mono(r.level.clone()).w(px(COL_LEVEL)).text_color(rgb(r.level_color)).font_weight(FontWeight(600)))
        .child(mono(r.tag.clone()).w(px(COL_MODULE)).truncate().text_color(rgb(0x1D4FB0)))
        .child(colored(&r.message).flex_1().pr(px(24.0)))
}

/// The sticky column header above the grid.
fn column_header() -> View {
    let head = |s: &'static str, w: Option<f32>| {
        let t = cap(s);
        match w {
            Some(w) => t.w(px(w)),
            None => t.flex_1(),
        }
    };
    view()
        .h(px(26.0))
        .flex_none()
        .flex_row()
        .items_center()
        .bg(rgb(pal::BG))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT))
        .test_id("columns")
        .child(head("#", Some(COL_N)).text_right().pr(px(10.0)))
        .child(head("TIME", Some(COL_TIME)).text_color(rgb(pal::ACCENT)))
        .child(head("LEVEL", Some(COL_LEVEL)))
        .child(head("MODULE", Some(COL_MODULE)))
        .child(head("MESSAGE", None))
}

// ----- the app --------------------------------------------------------------

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import.
#[native_module("log-nsh/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The app's root component.
#[component]
pub fn App() -> impl IntoElement {
    let file = signal(None::<SharedFile>);
    let name = signal(String::new());
    let full_path = signal(String::new());
    let status = signal(String::from("opening..."));
    let selected = signal(None::<usize>);
    // Docks and bars, toggled from the status bar and the breadcrumb.
    let left = signal(Some(LeftPanel::Spaces));
    let bottom = signal(true);
    let right = signal(false);
    let find = signal(false);
    let query = signal(String::new());
    let list = element_ref();
    let cache = Arc::new(Mutex::new(Cache::default()));

    // Index on a blocking thread; the result reaches the UI through a task on
    // the engine thread (signals are engine-thread only).
    spawn(async move {
        let Some(path) = open_path() else {
            status.set("no file: pass one on the command line".into());
            return;
        };
        name.set(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        full_path.set(path.to_string_lossy().into_owned());
        match blocking(move || LogFile::open(&path)).await {
            Ok(Ok(f)) => {
                status.set("ready".into());
                file.set(Some(SharedFile(Arc::new(f))));
            }
            Ok(Err(e)) => status.set(format!("open error: {e}")),
            Err(e) => status.set(format!("join error: {e}")),
        }
    });

    let line_count = move || file.with(|f| f.as_ref().map_or(0, |f| f.0.len()));
    let space_name = move || {
        let n = name.get();
        if n.is_empty() { "No Log Space".to_string() } else { n.rsplit_once('.').map_or(n.clone(), |(stem, _)| stem.to_string()) }
    };

    let grid = {
        let cache = cache.clone();
        virtual_list(line_count, move |at| {
            let cache = cache.clone();
            view().h(px(ROW_H)).cursor_pointer().on_press(move || selected.set(Some(at.index()))).child(dynamic(move || {
                let n = at.index();
                let Some(SharedFile(f)) = file.get() else { return view().h(px(ROW_H)) };
                let sel = selected.get() == Some(n);
                with_row(&cache, &f, n, |c, i| match c.rows.get(i) {
                    Some(r) => parsed_row(n, r, sel),
                    None => view().h(px(ROW_H)),
                })
            }))
        })
        .estimated_item_size(px(ROW_H))
        .size_full()
        .element_ref(&list)
        .test_id("grid")
    };

    // ---- title bar
    let title_bar = move || {
        view()
            .h(px(34.0))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .bg(rgb(pal::CHROME))
            .border_b(px(1.0))
            .border_color(rgb(pal::LINE))
            .test_id("titlebar")
            .window_drag(true)
            .child(ui("log_nsh").font_weight(FontWeight(600)).px(px(8.0)))
            .child(ui("/").text_color(rgb(pal::GHOST)))
            .child(ui(move || SharedString::from(space_name())).text_color(rgb(pal::FG2)).px(px(8.0)).test_id("space"))
            .child(ui("static").text_size(px(11.0)).text_color(rgb(pal::MUTED)))
            .child(spacer())
            .child(mono("⌘K").text_color(rgb(pal::MUTED)).px(px(8.0)))
    };

    // ---- left dock
    let left_dock = move || {
        let head = view()
            .flex_none()
            .p(px(8.0))
            .border_b(px(1.0))
            .border_color(rgb(pal::LINE_SOFT))
            .child(
                view()
                    .h(px(28.0))
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(rgb(pal::ACCENT_BORDER))
                    .bg(rgb(pal::BG))
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .cursor_pointer()
                    .test_id("open-files")
                    .child(ui("+").text_size(px(15.0)).text_color(rgb(pal::ACCENT)))
                    .child(ui(move || {
                        SharedString::from(if left.get() == Some(LeftPanel::Servers) { "Add Server" } else { "Open Files…" })
                    })
                    .text_color(rgb(pal::ACCENT))
                    .font_weight(FontWeight(500)))
                    .child(spacer())
                    .child(mono(move || {
                        SharedString::from(if left.get() == Some(LeftPanel::Servers) { "" } else { "⌘O" })
                    })
                    .text_size(px(11.0))
                    .text_color(rgb(pal::FAINT))),
            );
        let body = dynamic(move || match left.get() {
            Some(LeftPanel::Servers) => view().p(px(12.0)).gap(px(6.0)).child(
                text("No servers saved yet. Add Server, or Quick Connect from Open Files (⌘⇧O).")
                    .text_size(px(12.0))
                    .text_color(rgb(pal::MUTED)),
            ),
            Some(LeftPanel::Contents) => view()
                .py(px(4.0))
                .child(tree_row(10.0, " ", pal::GHOST, "Start of file", "line 1", false))
                .child(tree_row(10.0, " ", pal::GHOST, "End of file", format!("line {}", line_count()), false)),
            _ => {
                let has = !name.get().is_empty();
                let mut v = view().py(px(4.0)).test_id("sidebar");
                if has {
                    v = v
                        .child(tree_row(8.0, "▾", pal::GHOST, space_name(), "Static", false))
                        .child(tree_row(26.0, " ", pal::GREEN_DOT, name.get(), format!("{} lines", line_count()), true));
                } else {
                    v = v.child(text("Open a file to start a Log Space.").text_size(px(12.0)).text_color(rgb(pal::MUTED)).p(px(12.0)));
                }
                v
            }
        });
        view()
            .w(px(250.0))
            .flex_none()
            .bg(rgb(pal::DOCK))
            .border_r(px(1.0))
            .border_color(rgb(pal::LINE))
            .test_id("left-dock")
            .child(head)
            .child(view().flex_1().child(body))
    };

    // ---- tab bar, breadcrumb, find bar
    let tab_bar = move || {
        view()
            .h(px(32.0))
            .flex_none()
            .flex_row()
            .items_stretch()
            .bg(rgb(pal::CHROME))
            .border_b(px(1.0))
            .border_color(rgb(pal::LINE))
            .test_id("tabbar")
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(2.0))
                    .px(px(6.0))
                    .border_r(px(1.0))
                    .border_color(rgb(pal::LINE))
                    .child(ui("←").text_color(rgb(pal::MUTED)).px(px(5.0)))
                    .child(ui("→").text_color(rgb(pal::GHOST)).px(px(5.0))),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .px(px(12.0))
                    .bg(rgb(pal::BG))
                    .border_r(px(1.0))
                    .border_color(rgb(pal::LINE))
                    .child(view().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(rgb(pal::GREEN_DOT)))
                    .child(ui(move || {
                        let n = name.get();
                        SharedString::from(if n.is_empty() { status.get() } else { n })
                    })
                    .text_color(rgb(pal::FG)))
                    .child(ui("×").text_size(px(11.0)).text_color(rgb(pal::FAINT))),
            )
            .child(spacer())
            .child(view().justify_center().px(px(10.0)).child(ui("+").text_color(rgb(pal::MUTED))))
    };

    let breadcrumb = move || {
        view()
            .h(px(30.0))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .pl(px(14.0))
            .pr(px(6.0))
            .border_b(px(1.0))
            .border_color(rgb(pal::LINE_SOFT))
            .test_id("breadcrumb")
            .child(ui(move || SharedString::from(space_name())).text_color(rgb(pal::MUTED)))
            .child(ui("›").text_color(rgb(pal::GHOST)))
            .child(mono(move || SharedString::from(full_path.get())).truncate().text_color(rgb(pal::MUTED)))
            .child(when(move || selected.get().is_some(), move || {
                view()
                    .flex_row()
                    .gap(px(6.0))
                    .child(ui("›").text_color(rgb(pal::GHOST)))
                    .child(mono(move || SharedString::from(format!("line {}", selected.get().map_or(0, |n| n + 1)))))
            }))
            .child(spacer())
            .child(chip("Search", "toggle-find", move || find.get(), move || find.set(!find.get())))
            .child(chip("Aa", "quick-settings", || false, || {}))
    };

    let find_bar = move || {
        when(move || find.get(), move || {
            view()
                .h(px(38.0))
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .pl(px(14.0))
                .pr(px(10.0))
                .bg(rgb(0xFAFBFC))
                .border_b(px(1.0))
                .border_color(rgb(pal::LINE))
                .test_id("findbar")
                .child(
                    view()
                        .flex_1()
                        .max_w(px(560.0))
                        .h(px(26.0))
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(8.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(rgb(pal::ACCENT))
                        .bg(rgb(pal::BG))
                        .child(mono("F1").text_size(px(11.0)).font_weight(FontWeight(600)).text_color(rgb(pal::ACCENT)))
                        .child(
                            input()
                                .flex_1()
                                .font_family(MONO)
                                .text_size(px(12.5))
                                .placeholder("Search Expression")
                                .value(query)
                                .on_change(move |s: &str| query.set(s.to_string()))
                                .test_id("search"),
                        ),
                )
                .child(ui("Go to line").text_size(px(12.0)).text_color(rgb(pal::FG2)))
                .child(mono("⌘L").text_size(px(11.0)).text_color(rgb(pal::FAINT)))
                .child(spacer())
                .child(chip("✕", "close-find", || false, move || find.set(false)))
        })
    };

    // ---- bottom dock: Focus
    let bottom_dock = move || {
        when(move || bottom.get(), move || {
            view()
                .h(px(220.0))
                .flex_none()
                .bg(rgb(pal::BG))
                .border_t(px(1.0))
                .border_color(rgb(pal::LINE))
                .test_id("focus")
                .child(
                    view()
                        .h(px(32.0))
                        .flex_none()
                        .flex_row()
                        .items_stretch()
                        .bg(rgb(pal::DOCK))
                        .border_b(px(1.0))
                        .border_color(rgb(pal::LINE))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(7.0))
                                .px(px(12.0))
                                .bg(rgb(pal::BG))
                                .border_r(px(1.0))
                                .border_color(rgb(pal::LINE))
                                .child(mono("F1").text_size(px(11.0)).text_color(rgb(pal::FAINT)))
                                .child(mono(move || {
                                    let q = query.get();
                                    SharedString::from(if q.is_empty() { "Focus".to_string() } else { q })
                                })),
                        )
                        .child(view().justify_center().px(px(8.0)).child(ui("Bookmarks").text_color(rgb(pal::MUTED))))
                        .child(spacer())
                        .child(view().justify_center().pr(px(6.0)).child(chip("✕", "close-focus", || false, move || bottom.set(false)))),
                )
                .child(
                    view().flex_1().items_center().justify_center().child(
                        text(move || {
                            SharedString::from(if query.get().is_empty() {
                                "Type a Search Expression to list the matching lines here."
                            } else {
                                "Search is not wired in log_nsh yet."
                            })
                        })
                        .text_size(px(12.0))
                        .text_color(rgb(pal::MUTED)),
                    ),
                )
        })
    };

    // ---- right dock: Filter / Columns / Highlights, Inspector
    let right_dock = move || {
        when(move || right.get(), move || {
            let tab = |label: &'static str, on: bool| {
                view()
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(5.0))
                    .bg(rgb(if on { pal::PRESSED } else { pal::DOCK }))
                    .child(ui(label).text_size(px(12.0)).text_color(rgb(if on { pal::FG } else { pal::MUTED })))
            };
            view()
                .w(px(290.0))
                .flex_none()
                .bg(rgb(pal::DOCK))
                .border_l(px(1.0))
                .border_color(rgb(pal::LINE))
                .test_id("right-dock")
                .child(
                    view()
                        .h(px(32.0))
                        .flex_none()
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .px(px(8.0))
                        .border_b(px(1.0))
                        .border_color(rgb(pal::LINE))
                        .child(tab("Filter", true))
                        .child(tab("Columns", false))
                        .child(tab("Highlights", false)),
                )
                .child(
                    view()
                        .flex_1()
                        .p(px(12.0))
                        .gap(px(14.0))
                        .child(cap("TIME RANGE"))
                        .child(text("Filters narrow the Focus Pane; the view keeps every line.").text_size(px(11.5)).text_color(rgb(0x6E7787))),
                )
                .child(
                    view()
                        .flex_none()
                        .p(px(12.0))
                        .bg(rgb(pal::BG))
                        .border_t(px(1.0))
                        .border_color(rgb(pal::LINE))
                        .test_id("inspector")
                        .child(cap(move || SharedString::from(match selected.get() {
                            Some(n) => format!("INSPECTOR · {}", n + 1),
                            None => "INSPECTOR".to_string(),
                        })))
                        .child(
                            text(move || {
                                let (Some(SharedFile(f)), Some(n)) = (file.get(), selected.get()) else {
                                    return SharedString::from("Click a line to see all of its text here.");
                                };
                                SharedString::from(f.raw(n, 1).into_iter().next().unwrap_or_default())
                            })
                            .font_family(MONO)
                            .text_size(px(11.5))
                            .mt(px(6.0))
                            .text_color(rgb(pal::FG)),
                        ),
                )
        })
    };

    // ---- status bar
    let status_bar = move || {
        let dock = |label: &'static str, id: &'static str, p: LeftPanel| {
            chip(label, id, move || left.get() == Some(p), move || left.set(if left.get() == Some(p) { None } else { Some(p) }))
        };
        view()
            .h(px(28.0))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .bg(rgb(pal::CHROME))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE))
            .test_id("statusbar")
            .child(dock("Log Spaces", "dock-spaces", LeftPanel::Spaces))
            .child(dock("Servers", "dock-servers", LeftPanel::Servers))
            .child(dock("Contents", "dock-contents", LeftPanel::Contents))
            .child(vsep())
            .child(view().flex_row().items_center().gap(px(6.0)).child(view().w(px(7.0)).h(px(7.0)).rounded(px(4.0)).bg(rgb(pal::GHOST))).child(ui("Static").text_size(px(12.0)).text_color(rgb(pal::FG2))))
            .child(spacer())
            .child(
                mono(move || SharedString::from(selected.get().map_or(String::new(), |n| format!("{}", n + 1))))
                    .text_size(px(11.5))
                    .text_color(rgb(pal::MUTED))
                    .px(px(8.0)),
            )
            .child(
                mono(move || SharedString::from(format!("{} lines", line_count())))
                    .text_size(px(11.5))
                    .text_color(rgb(pal::MUTED))
                    .px(px(8.0))
                    .test_id("info"),
            )
            .child(ui("Auto-detect").text_size(px(12.0)).text_color(rgb(pal::FG2)).px(px(8.0)))
            .child(vsep())
            .child(chip("Focus", "dock-focus", move || bottom.get(), move || bottom.set(!bottom.get())))
            .child(chip("Filter", "dock-filter", move || right.get(), move || right.set(!right.get())))
    };

    let content = move || {
        view()
            .flex_1()
            .bg(rgb(pal::BG))
            .text_color(rgb(pal::FG))
            .child(title_bar())
            .child(
                view()
                    .flex_1()
                    .flex_row()
                    .min_h(px(0.0))
                    .child(when(move || left.get().is_some(), left_dock))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(tab_bar())
                            .child(breadcrumb())
                            .child(find_bar())
                            .child(column_header())
                            .child(view().flex_1().min_h(px(0.0)).test_id("gridbox").child(grid.clone()))
                            .child(bottom_dock()),
                    )
                    .child(right_dock()),
            )
            .child(status_bar())
    };
    app_window().id("main").content(content)
}
