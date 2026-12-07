//! The spike's nshm: what `App.tsx` imports from `nsh-grid-native`.
//!
//! - `Grid` (task 1.3): a `#[class]` over the repo's Line Index; `row(i)` and
//!   `rows(from, n)` return text and colored spans (`#[derive(JsObject)]`).
//! - `Bench`: empty calls, to time a TSX -> Rust call.
//! - `LogGrid` (task 1.5): a `#[component]` over `virtual_list`.
//!
//! The repo's own `src/` files the spike needs are included by path (see
//! `index/mod.rs` and the `#[path]` modules below); `src/` is not touched.

#[path = "../../../../../crates/log_core/src/palette.rs"]
mod palette;
#[path = "../../../../../crates/log_core/src/syntax_color.rs"]
mod syntax_color;
#[path = "../../../../../crates/log_core/src/text_highlight.rs"]
mod text_highlight;
#[path = "../../../../../crates/log_core/src/unicode_text.rs"]
mod unicode_text;

mod core;
mod index;

/// Stand-ins for the few items of the repo's crate that the included files
/// name (`crate::model::LogLevel`, `crate::live::local::FileId`).
mod model {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum LogLevel {
        Verbose,
        Debug,
        Info,
        Warn,
        Error,
        Fatal,
        Unknown,
    }
}
mod live {
    pub mod local {
        pub type FileId = u128;
        #[cfg(unix)]
        pub(crate) fn id_of_open(_file: &std::fs::File, meta: &std::fs::Metadata) -> Option<FileId> {
            Some(std::os::unix::fs::MetadataExt::ino(meta) as FileId)
        }
        #[cfg(windows)]
        pub(crate) fn id_of_open(_file: &std::fs::File, _meta: &std::fs::Metadata) -> Option<FileId> {
            None
        }
    }
}

use crate::core::{DEFAULT_COLOR, GridCore, RowData};
use nsh_base::theme;
use nsh_core::prelude::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// What the nshm exports to TSX, imported from `nsh-grid-native`.
#[native_module("nsh-grid-native")]
fn native(registry: &mut Registry) {
    registry
        .register::<LogGrid>()
        .module::<Bench>()
        .module::<Indexer>()
        .module::<Net>()
        .class::<Grid>();
}

// --- the grids, by id: a `#[component]` takes props, not a class instance ---

fn grids() -> &'static Mutex<HashMap<u32, Arc<GridCore>>> {
    static GRIDS: OnceLock<Mutex<HashMap<u32, Arc<GridCore>>>> = OnceLock::new();
    GRIDS.get_or_init(Default::default)
}

static NEXT_ID: AtomicU32 = AtomicU32::new(1);

// --- 1.3: the class ---------------------------------------------------------

/// A colored stretch of a row (UTF-16 offsets, `0xRRGGBB`).
#[derive(Debug, Clone, JsObject)]
pub struct Span {
    pub start: u32,
    pub end: u32,
    pub color: u32,
}

/// A row: its text and the colored stretches (the rest is the default color).
#[derive(Debug, Clone, JsObject)]
pub struct Row {
    pub text: String,
    pub spans: Vec<Span>,
}

impl From<RowData> for Row {
    fn from(r: RowData) -> Self {
        Row {
            text: r.text,
            spans: r.spans.into_iter().map(|s| Span { start: s.start, end: s.end, color: s.color }).collect(),
        }
    }
}

/// An indexed log file.
#[class]
pub struct Grid {
    id: u32,
    core: Arc<GridCore>,
}

impl Drop for Grid {
    fn drop(&mut self) {
        grids().lock().unwrap().remove(&self.id);
    }
}

#[class]
impl Grid {
    /// Opens and indexes `path` (blocking).
    pub fn new(path: String) -> Result<Self, String> {
        let core = Arc::new(GridCore::open(Path::new(&path), |_| {}).map_err(|e| e.to_string())?);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        grids().lock().unwrap().insert(id, core.clone());
        Ok(Grid { id, core })
    }

    /// Its id, what `<LogGrid grid=...>` takes.
    #[getter]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Lines.
    #[getter]
    pub fn len(&self) -> u32 {
        self.core.len() as u32
    }

    /// Bytes of the Line Index in memory.
    #[getter]
    pub fn index_bytes(&self) -> u32 {
        self.core.heap_bytes() as u32
    }

    /// Bytes of the longest line (with its line break).
    pub fn longest(&self) -> u32 {
        self.core.longest().map_or(0, |(_, b)| b as u32)
    }

    /// Highlight and Search terms (empty: none).
    pub fn set_terms(&self, highlight: String, search: String) {
        self.core.set_terms(&highlight, &search);
    }

    /// Row `i`: text and spans.
    pub fn row(&self, i: u32) -> Row {
        self.core.row(i as usize).into()
    }

    /// Rows `from..from + count` in one call.
    pub fn rows(&self, from: u32, count: u32) -> Vec<Row> {
        self.core.rows(from as usize, count as usize).into_iter().map(Row::from).collect()
    }

    /// Lines per time bin (`bins` numbers), counted once in Rust.
    pub fn histogram(&self, bins: u32) -> Vec<u32> {
        self.core.histogram(bins as usize)
    }

    /// Row `i`'s text only.
    pub fn text(&self, i: u32) -> String {
        self.core.text(i as usize)
    }
}

/// Calls that do nothing, to time a TSX -> Rust call.
#[module]
pub struct Bench;

#[module]
impl Bench {
    /// Nothing, nothing back.
    pub fn noop() {}

    /// A number in, a number back.
    pub fn echo(n: u32) -> u32 {
        n
    }
}

// --- 1.9: async, progress, a tokio connection ----------------------------------

thread_local! {
    /// Lines found by the Indexing in progress: a signal of the engine thread.
    static PROGRESS: std::cell::Cell<Option<Signal<u32>>> = const { std::cell::Cell::new(None) };
}

fn progress_signal() -> Signal<u32> {
    PROGRESS.with(|p| match p.get() {
        Some(s) => s,
        None => {
            let s = signal(0u32);
            p.set(Some(s));
            s
        }
    })
}

/// Indexing in Rust, progress to TSX.
#[module]
pub struct Indexer;

#[module]
impl Indexer {
    /// Lines found so far by `index`: a read-only signal in TSX (an `Accessor`).
    pub fn progress(_cx: &mut ModuleCx) -> Signal<u32> {
        progress_signal()
    }

    /// Indexes `path` on a blocking thread, setting `progress` as it goes (a
    /// Promise in TSX); the id of the new grid, what `<LogGrid grid=...>`
    /// takes.
    pub async fn index(path: String) -> Result<u32, String> {
        let progress = progress_signal();
        progress.set(0);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<usize>();
        let mut work = blocking(move || {
            GridCore::open(Path::new(&path), |n| {
                let _ = tx.send(n);
            })
        });
        let core = loop {
            tokio::select! {
                Some(n) = rx.recv() => progress.set(n as u32),
                done = &mut work => break done.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?,
            }
        };
        while let Ok(n) = rx.try_recv() {
            progress.set(n as u32);
        }
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        grids().lock().unwrap().insert(id, Arc::new(core));
        Ok(id)
    }

    /// Frees a grid made by `index`.
    pub fn dispose(id: u32) {
        grids().lock().unwrap().remove(&id);
    }

    /// An `async fn` that only waits: `ms` later, the answer.
    pub async fn later(ms: u32, answer: String) -> String {
        tokio::time::sleep(std::time::Duration::from_millis(ms as u64)).await;
        answer
    }

    /// The system's open dialog for a log file (what `rfd` does today): a
    /// path, not the file's content (`Picker.pickFiles` reads the content).
    /// Compiled only: a dialog needs a person to answer it.
    pub async fn pick_log() -> Result<Option<String>, String> {
        let picked = pick_paths(nsh_core::file_dialog::OpenDialog::files().title("Open log")).await?;
        Ok(picked.and_then(|p| p.into_iter().next()).map(|p| p.to_string_lossy().into_owned()))
    }
}

/// A `russh` client on the tokio runtime NSH's tasks run on.
#[module]
pub struct Net;

struct Client;

impl russh::client::Handler for Client {
    type Error = russh::Error;
}

#[module]
impl Net {
    /// Starts a one-shot TCP server on loopback that sends an SSH
    /// identification line, connects a `russh` client to it (from this task:
    /// the tokio runtime of NSH's engine), and answers what the server read:
    /// the client's identification line, which proves the client ran.
    pub async fn ssh_handshake_probe() -> Result<String, String> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let server = background(async move {
            let (mut sock, _) = listener.accept().await.map_err(|e| e.to_string())?;
            sock.write_all(b"SSH-2.0-spike_server\r\n").await.map_err(|e| e.to_string())?;
            let mut got = vec![0u8; 64];
            let n = tokio::time::timeout(std::time::Duration::from_secs(2), sock.read(&mut got))
                .await
                .map_err(|_| "server read timed out".to_string())?
                .map_err(|e| e.to_string())?;
            got.truncate(n);
            Ok::<String, String>(String::from_utf8_lossy(&got).lines().next().unwrap_or("").to_string())
        });
        let config = Arc::new(russh::client::Config::default());
        // The server never answers the key exchange: the connect ends in an
        // error or a timeout, after the identification lines crossed.
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            russh::client::connect(config, addr, Client),
        )
        .await;
        server.await.map_err(|e| e.to_string())?
    }
}

// --- 1.5: the component ----------------------------------------------------

/// The props of [`LogGrid`].
#[derive(Debug, Clone, PartialEq, Props)]
pub struct LogGridProps {
    /// The id of a `Grid`.
    pub grid: Prop<u32>,
    /// Text Highlight.
    #[prop(default = SharedString::from(""))]
    pub highlight: Prop<SharedString>,
    /// Search.
    #[prop(default = SharedString::from(""))]
    pub search: Prop<SharedString>,
    /// Scrolls to this offset (points) when it changes; negative: not set.
    #[prop(default = -1.0)]
    pub scroll_to: Prop<f64>,
    /// Width of the line number column (points); the app drags it.
    #[prop(default = 72.0)]
    pub gutter: Prop<f32>,
    /// Width of a row (points): the longest line's, for a horizontal scroll
    /// around the grid; 0: as wide as the grid.
    #[prop(default = 0.0)]
    pub width: Prop<f32>,
}

/// The events of a [`LogGrid`].
#[derive(Debug, Clone, PartialEq, Event)]
pub enum LogGridEvent {
    /// A line was pressed.
    #[args(line)]
    Select(u32),
}

/// The log grid: a virtualized list of the file's lines, colored.
#[component]
pub fn LogGrid(props: LogGridProps, cx: Scope<LogGridEvent>) -> impl IntoElement {
    let core = grids().lock().unwrap().get(&props.grid.get()).cloned();
    let count = core.as_ref().map_or(0, |c| c.len());
    let highlight = props.highlight;
    let search = props.search;
    let (gutter, width) = (props.gutter, props.width);
    let list = element_ref();
    let scroll_to = props.scroll_to;
    effect(move || {
        let to = scroll_to.get();
        if to >= 0.0 {
            list.scroll_to_offset(px(to as f32), false);
        }
    });
    virtual_list(count, move |at| {
        let core = core.clone();
        let (highlight, search) = (highlight.clone(), search.clone());
        view()
            .h(px(18.0))
            .flex_row()
            .w(move || if width.get() > 0.0 { px(width.get()).into() } else { relative(1.0) })
            .on_press(move || cx.emit(LogGridEvent::Select(at.index() as u32)))
            .child(
                text(move || SharedString::from(format!("{}", at.index() + 1)))
                    .w(move || px(gutter.get()))
                    .font_family("Menlo")
                    .text_size(px(12.0))
                    .text_color(rgb(0x6A6A6A)),
            )
            .child(dynamic(move || {
                let Some(core) = &core else { return text("") };
                core.set_terms(&highlight.get(), &search.get());
                colored(&core.row(at.index()))
            }))
    })
    .estimated_item_size(px(18.0))
    .size_full()
    .element_ref(&list)
    .test_id("rust-grid")
}

fn colored(row: &RowData) -> Text {
    let mut line = text("").font_family("Menlo").text_size(px(12.0)).text_color(rgb(DEFAULT_COLOR)).whitespace_nowrap();
    let units: Vec<u16> = row.text.encode_utf16().collect();
    let slice = |a: usize, b: usize| SharedString::from(String::from_utf16_lossy(&units[a..b]));
    let mut at = 0usize;
    for s in &row.spans {
        let (a, b) = (s.start as usize, (s.end as usize).min(units.len()));
        if a > at {
            line = line.child(slice(at, a));
        }
        if b > a {
            line = line.child(text(slice(a, b)).text_color(rgb(s.color)));
        }
        at = at.max(b);
    }
    if at < units.len() {
        line = line.child(slice(at, units.len()));
    }
    let _ = theme;
    line
}
