//! The log viewer's UI in Rust on Native Shell (task 4.1 of the openspec
//! change `migrate-to-native-shell`): a minimal shell (sidebar and tab bar
//! placeholders) and a Raw / Parsed grid over one file opened from the command
//! line, through `log_core`'s Line Index and a `virtual_list`. No screens are
//! ported here.

pub mod file;

use crate::file::{DEFAULT_COLOR, LogFile, ParsedRow, spans_of};
use nsh_base::theme;
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const ROW_H: f32 = 20.0;
const BLOCK: usize = 64;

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

/// One aligned block of rows, so a screen of rows is one read, not one per row.
#[derive(Default)]
struct Cache {
    parsed: bool,
    start: usize,
    raw: Vec<String>,
    rows: Vec<ParsedRow>,
    valid: bool,
}

fn with_row<T>(cache: &Mutex<Cache>, file: &LogFile, parsed: bool, n: usize, f: impl FnOnce(&Cache, usize) -> T) -> T {
    let mut c = cache.lock().unwrap();
    let start = n / BLOCK * BLOCK;
    if !c.valid || c.parsed != parsed || c.start != start {
        c.parsed = parsed;
        c.start = start;
        c.valid = true;
        if parsed {
            c.rows = file.parsed(start, BLOCK);
        } else {
            c.raw = file.raw(start, BLOCK);
        }
    }
    f(&c, n - start)
}

fn mono(s: impl Into<SharedString>) -> Text {
    text(s.into()).font_family("Menlo").text_size(px(12.0)).whitespace_nowrap()
}

fn gutter(n: usize) -> Text {
    mono(format!("{}", n + 1)).w(px(64.0)).text_color(rgb(0x6A6A6A))
}

/// A line with Syntax Color: stretches of the text in the color of their token.
fn colored(line: &str) -> Text {
    let mut out = text("").font_family("Menlo").text_size(px(12.0)).text_color(rgb(DEFAULT_COLOR)).whitespace_nowrap();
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

fn parsed_row(n: usize, r: &ParsedRow) -> View {
    view()
        .h(px(ROW_H))
        .flex_row()
        .child(gutter(n))
        .child(mono(r.time.clone()).w(px(120.0)).text_color(rgb(0x808080)))
        .child(mono(r.level.clone()).w(px(64.0)).text_color(rgb(r.level_color)))
        .child(mono(r.tag.clone()).w(px(260.0)).text_color(rgb(0x56B6C2)))
        .child(mono(r.message.clone()).text_color(rgb(DEFAULT_COLOR)))
}

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import.
#[native_module("log-nsh/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The app's root component.
#[component]
pub fn App() -> impl IntoElement {
    let file = signal(None::<SharedFile>);
    let status = signal(String::from("opening..."));
    let progress = signal(0usize);
    let parsed = signal(false);
    let list = element_ref();
    let cache = Arc::new(Mutex::new(Cache::default()));

    // Index on a blocking thread; the result reaches the UI through a task on
    // the engine thread (signals are engine-thread only).
    spawn(async move {
        let Some(path) = open_path() else {
            status.set("no file: pass one on the command line".into());
            return;
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match blocking(move || LogFile::open(&path)).await {
            Ok(Ok(f)) => {
                progress.set(f.len());
                status.set(format!("file={name}"));
                file.set(Some(SharedFile(Arc::new(f))));
            }
            Ok(Err(e)) => status.set(format!("open error: {e}")),
            Err(e) => status.set(format!("join error: {e}")),
        }
    });

    let grid = {
        let cache = cache.clone();
        virtual_list(
            move || file.with(|f| f.as_ref().map_or(0, |f| f.0.len())),
            move |at| {
                let cache = cache.clone();
                view().h(px(ROW_H)).child(dynamic(move || {
                    let n = at.index();
                    let Some(SharedFile(f)) = file.get() else { return view().h(px(ROW_H)) };
                    if parsed.get() {
                        with_row(&cache, &f, true, n, |c, i| match c.rows.get(i) {
                            Some(r) => parsed_row(n, r),
                            None => view().h(px(ROW_H)),
                        })
                    } else {
                        with_row(&cache, &f, false, n, |c, i| {
                            let line = c.raw.get(i).map(String::as_str).unwrap_or("");
                            view().h(px(ROW_H)).flex_row().child(gutter(n)).child(colored(line))
                        })
                    }
                }))
            },
        )
        .estimated_item_size(px(ROW_H))
        .size_full()
        .element_ref(&list)
        .test_id("grid")
    };

    let mode_btn = move |label: &'static str, id: &'static str, to: bool| {
        view()
            .px_3()
            .py_1()
            .rounded(px(6.0))
            .bg(move || if parsed.get() == to { theme().primary } else { theme().secondary })
            .test_id(id)
            .on_press(move || parsed.set(to))
            .child(text(label).text_color(move || theme().primary_foreground))
    };

    let content = move || {
        view()
            .flex_1()
            .flex_row()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            // Sidebar: placeholder for the Projects and Log Spaces (task 4.4).
            .child(
                view()
                    .w(px(200.0))
                    .p_2()
                    .gap_2()
                    .test_id("sidebar")
                    .child(text("Projects").text_size(px(12.0)))
                    .child(text("Log Spaces").text_size(px(12.0))),
            )
            .child(
                view()
                    .flex_1()
                    // Tab bar: placeholder, one tab for the file (task 4.4).
                    .child(
                        view().flex_row().gap_2().p_1().test_id("tabbar").child(
                            view().px_3().py_1().child(text(move || {
                                status.with(|s| s.strip_prefix("file=").unwrap_or(s).to_string())
                            })),
                        ),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap_2()
                            .p_1()
                            .child(mode_btn("Raw", "raw", false))
                            .child(mode_btn("Parsed", "parsed", true))
                            .child(
                                text(move || {
                                    format!(
                                        "lines={} mode={} {}",
                                        file.with(|f| f.as_ref().map_or(0, |f| f.0.len())),
                                        if parsed.get() { "parsed" } else { "raw" },
                                        status.get()
                                    )
                                })
                                .test_id("info")
                                .text_size(px(12.0)),
                            ),
                    )
                    .child(view().flex_1().test_id("gridbox").child(grid.clone())),
            )
    };
    app_window().id("main").content(content)
}
