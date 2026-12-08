//! The log viewer's UI in Rust on Native Shell (task 4.1 of the openspec
//! change `migrate-to-native-shell`): the workspace of the redesign canvas
//! ("01b · Workspace", its Log tab), over one file opened from the command
//! line through `log_core`'s Line Index and a `virtual_list`.
//!
//! Layout, top to bottom: the app's own title bar (the system's is hidden),
//! then the left dock (Log Spaces / Devices / Contents), the tab bar, the view
//! bar (Search field, Time Histogram, Go to, Quick Settings), the Time
//! Histogram, the Parsed View with its overview ruler, the Inspector below the
//! view, the right column of panels (Filter / Highlights / Columns), the Focus
//! Pane and the status bar. Search, Filter conditions, Highlight rules, the
//! Devices list and the Focus Tab's lines are drawn but not wired: no screen
//! behind them is ported yet. Columns, the docks, the Inspector and the
//! histogram work.

pub mod file;

use crate::file::{DEFAULT_COLOR, LogFile, ParsedRow, Stats, spans_of};
use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes};
use nsh_core::element::desktop::{title_bar, window as app_window};
use nsh_core::element::{ImageSrc, input, svg};
use nsh_core::prelude::*;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

pub const ROW_H: f32 = 22.0;
const BLOCK: usize = 64;
const HIST_BARS: usize = 72;
const HIST_LABELS: usize = 6;

/// The workspace palette (the light look of the redesign canvas).
mod pal {
    pub const BG: u32 = 0xFFFFFF;
    pub const CHROME: u32 = 0xEEF0F4;
    pub const DOCK: u32 = 0xF7F8FA;
    pub const LINE: u32 = 0xDFE3EA;
    pub const LINE_SOFT: u32 = 0xEBEEF2;
    pub const CELL_LINE: u32 = 0xE6E9EE;
    pub const SEP: u32 = 0xD5D9E0;
    pub const FG: u32 = 0x1F2430;
    pub const FG2: u32 = 0x3A4250;
    pub const MUTED: u32 = 0x5B6474;
    pub const HINT: u32 = 0x6E7787;
    pub const FAINT: u32 = 0x8A93A1;
    pub const GHOST: u32 = 0xA3ABB8;
    pub const ACCENT: u32 = 0x1D5BD6;
    pub const ACCENT_SOFT: u32 = 0xDCE5F6;
    pub const ACCENT_BORDER: u32 = 0xC9D3E4;
    pub const HOVER: u32 = 0xE8EBF0;
    pub const ROW_HOVER: u32 = 0xF5F7FA;
    pub const SELECTED: u32 = 0xEEF3FC;
    pub const RULER: u32 = 0xFAFBFC;
    pub const ERROR: u32 = 0xC2362F;
    pub const WARN: u32 = 0xE09A3A;
    pub const WARN_DOT: u32 = 0xD98A1E;
    pub const BAR: u32 = 0xC9D3E4;
    pub const TRACK_OFF: u32 = 0xC9D0DB;
}

/// Icon paths of the design (16×16 viewBox, stroked).
mod ic {
    pub const SPACES: &str = "M2 4.5h4.2l1.5 1.6H14v6.4H2z";
    pub const DEVICES: &str = "M2.5 2.5h11v4.5h-11z M2.5 9h11v4.5h-11z M5 4.75h1 M5 11.25h1";
    pub const CONTENTS: &str = "M3 4h10 M3 8h10 M3 12h6";
    pub const GEAR: &str = "M8 5.7a2.3 2.3 0 1 1 0 4.6a2.3 2.3 0 0 1 0-4.6z M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M3.4 12.6l1.4-1.4M11.2 4.8l1.4-1.4";
    pub const SEARCH: &str = "M7 2.5a4.5 4.5 0 1 1 0 9a4.5 4.5 0 0 1 0-9z M10.3 10.3L14 14";
    pub const HISTOGRAM: &str = "M2.5 13.5V9 M5.5 13.5V5 M8.5 13.5V7.5 M11.5 13.5V3.5 M14 13.5H2";
    pub const SLIDERS: &str = "M2 4h7 M12 4h2 M2 8h2 M7 8h7 M2 12h9 M13 12h1 M10.5 2.5v3 M5.5 6.5v3 M12 10.5v3";
    pub const STATIC: &str = "M2.5 3h11v3h-11z M3.5 6v7h9V6 M6.5 8.5h3";
    pub const FILE: &str = "M4 1.8h5.2L12 4.6v9.6H4z M9 1.8v3h3";
    pub const FILTER: &str = "M2 3h12l-4.5 5.5V13l-3-1.5V8.5z";
    pub const HIGHLIGHTS: &str = "M3 13h10 M5 10.5l5.5-7 2 1.5-5.5 7H5z";
    pub const COLUMNS: &str = "M2 3h12v10H2z M6 3v10 M10 3v10";
    pub const INSPECTOR: &str = "M2 3h12v10H2z M2 9.5h12 M4.5 11.3h5";
    pub const DOCK: &str = "M2 3h12v10H2z M2 9h12 M9 9v4";
    pub const SPLIT: &str = "M2.5 2.5h11v11h-11z M2.5 8h11";
    pub const PLUS: &str = "M8 3v10 M3 8h10";
    pub const CLOSE: &str = "M3.5 3.5l9 9 M12.5 3.5l-9 9";
    pub const GRIP: &str = "M6 4h.01 M10 4h.01 M6 8h.01 M10 8h.01 M6 12h.01 M10 12h.01";
    pub const CHEV_DOWN: &str = "M4 6l4 4 4-4";
    pub const CHEV_UP: &str = "M4 10l4-4 4 4";
    pub const CHEV_RIGHT: &str = "M6 4l4 4-4 4";
}

const MONO: &str = "IBM Plex Mono, Menlo";
const SANS: &str = "IBM Plex Sans";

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

/// Which panel the left dock shows (the three icons at the left of the status bar).
#[derive(Clone, Copy, PartialEq, Eq)]
enum LeftPanel {
    Spaces,
    Devices,
    Contents,
}

/// A panel of the right column (its tab strip, and the three toggles at the right of the status bar).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Filter,
    Highlights,
    Columns,
}

impl Panel {
    const ALL: [Panel; 3] = [Panel::Filter, Panel::Highlights, Panel::Columns];
    fn label(self) -> &'static str {
        match self {
            Panel::Filter => "Filter",
            Panel::Highlights => "Highlights",
            Panel::Columns => "Columns",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Panel::Filter => ic::FILTER,
            Panel::Highlights => ic::HIGHLIGHTS,
            Panel::Columns => ic::COLUMNS,
        }
    }
    fn tab_id(self) -> &'static str {
        match self {
            Panel::Filter => "panel-filter",
            Panel::Highlights => "panel-highlights",
            Panel::Columns => "panel-columns",
        }
    }
    fn toggle_id(self) -> &'static str {
        match self {
            Panel::Filter => "dock-filter",
            Panel::Highlights => "dock-highlights",
            Panel::Columns => "dock-columns",
        }
    }
}

/// The columns that can be switched off in Columns (TIMESTAMP stays: it is pinned).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cols {
    pub level: bool,
    pub module: bool,
    pub message: bool,
}

// ----- small builders -------------------------------------------------------

/// A stroked icon of the design, in the element's text color.
fn icon(path: &'static str, size: f32) -> nsh_core::element::Svg {
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><path d="{path}" stroke="currentColor" fill="none" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    );
    svg(ImageSrc::svg_markup(&markup)).w(px(size)).h(px(size)).flex_none()
}

fn mono(s: impl IntoReactive<SharedString>) -> Text {
    text(s).font_family(MONO).text_size(px(12.0)).whitespace_nowrap()
}

fn ui(s: impl IntoReactive<SharedString>) -> Text {
    text(s).font_family(SANS).text_size(px(12.5)).whitespace_nowrap()
}

/// A small caps-like caption (column headers).
fn cap(s: impl IntoReactive<SharedString>) -> Text {
    text(s).font_family(SANS).text_size(px(11.0)).font_weight(FontWeight(600)).text_color(rgb(pal::MUTED)).whitespace_nowrap()
}

/// A 1 px vertical separator of the bars.
fn vsep() -> View {
    view().w(px(1.0)).h(px(14.0)).mx(px(6.0)).bg(rgb(pal::SEP))
}

fn spacer() -> View {
    view().flex_1()
}

fn dot(color: u32, size: f32) -> View {
    view().w(px(size)).h(px(size)).rounded(px(size / 2.0)).bg(rgb(color)).flex_none()
}

/// The design's 24×24 icon button (`.ib`): pressed paints it accent on a soft accent ground.
fn icon_btn(path: &'static str, label: &'static str, id: &'static str, on: impl Fn() -> bool + 'static, press: impl Fn() + 'static) -> View {
    let on = Rc::new(on);
    let (on_bg, on_fg) = (on.clone(), on);
    view()
        .w(px(24.0))
        .h(px(24.0))
        .rounded(px(5.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(move || if on_bg() { rgb(pal::ACCENT_SOFT) } else { rgba(0) })
        .hover(|s| s.bg(rgb(pal::HOVER)))
        .label(label)
        .test_id(id)
        .on_press(press)
        .child(icon(path, 14.0).text_color(move || rgb(if on_fg() { pal::ACCENT } else { pal::MUTED })))
}

/// A row of a left-dock tree: chevron, icon, label, muted sub-label.
fn tree_row(pad: f32, chevron: Option<&'static str>, glyph: &'static str, label: String, sub: String, selected: bool) -> View {
    view()
        .h(px(26.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .pl(px(pad))
        .pr(px(8.0))
        .bg(rgb(if selected { pal::SELECTED } else { pal::DOCK }))
        .hover(|s| s.bg(rgb(pal::HOVER)))
        .child(match chevron {
            Some(p) => icon(p, 10.0).text_color(rgb(pal::MUTED)),
            None => icon(ic::CHEV_RIGHT, 10.0).opacity(0.0),
        })
        .child(icon(glyph, 14.0).text_color(rgb(if selected { pal::ACCENT } else { pal::MUTED })))
        .child(
            ui(label)
                .max_w(px(150.0))
                .truncate()
                .text_color(rgb(if selected { pal::ACCENT } else { pal::FG }))
                .font_weight(FontWeight(if selected { 600 } else { 400 })),
        )
        .child(mono(sub).flex_1().truncate().text_size(px(11.0)).text_color(rgb(pal::FAINT)))
}

/// A switch of the Columns panel.
fn switch(on: bool) -> View {
    view()
        .w(px(24.0))
        .h(px(14.0))
        .rounded(px(7.0))
        .bg(rgb(if on { pal::ACCENT } else { pal::TRACK_OFF }))
        .relative()
        .child(view().absolute().top(px(2.0)).left(px(if on { 12.0 } else { 2.0 })).w(px(10.0)).h(px(10.0)).rounded(px(5.0)).bg(rgb(pal::BG)))
}

fn fmt_count(n: usize) -> String {
    if n >= 10_000 {
        format!("{}k", n / 1000)
    } else if n >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

/// `1284902` -> `1 284 902`, as the design writes line numbers.
fn spaced(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

// ----- the Parsed View grid -------------------------------------------------

const COL_GUTTER: f32 = 80.0;
const COL_TIME: f32 = 196.0;
const COL_LEVEL: f32 = 62.0;
const COL_MODULE: f32 = 160.0;

/// Text with Syntax Color: stretches of it in the color of their token.
fn colored(line: &str, size: f32) -> Text {
    let mut out = mono("").text_size(px(size)).text_color(rgb(DEFAULT_COLOR));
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

/// The gutter: the Error / Warn triangle, then the row number, right-aligned.
fn gutter(n: usize, marker: Option<u32>, selected: bool) -> View {
    let tri = match marker {
        Some(c) => text("▲").text_size(px(7.0)).text_color(rgb(c)),
        None => text("").text_size(px(7.0)),
    };
    view()
        .w(px(COL_GUTTER))
        .h_full()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .pl(px(6.0))
        .pr(px(8.0))
        .bg(rgb(if selected { pal::SELECTED } else { pal::BG }))
        .border_r(px(1.0))
        .border_color(rgb(0xEEF0F3))
        .child(view().w(px(8.0)).items_center().child(tri))
        .child(mono(format!("{}", n + 1)).flex_1().text_right().text_size(px(11.0)).text_color(rgb(if selected { pal::ACCENT } else { pal::GHOST })))
}

fn cell(w: f32) -> View {
    view().w(px(w)).h_full().flex_none().justify_center().px(px(8.0)).overflow_hidden()
}

fn parsed_row(n: usize, r: &ParsedRow, selected: bool, cols: Cols) -> View {
    let mut row = view()
        .h(px(ROW_H))
        .flex_row()
        .items_center()
        .bg(rgb(if selected { pal::SELECTED } else { pal::BG }))
        .hover(|s| s.bg(rgb(pal::ROW_HOVER)))
        .child(gutter(n, r.marker, selected))
        .child(
            cell(COL_TIME)
                .bg(rgb(if selected { pal::SELECTED } else { pal::BG }))
                .border_r(px(1.0))
                .border_color(rgb(pal::LINE))
                .child(mono(r.time.clone()).truncate().text_color(rgb(pal::MUTED))),
        );
    if cols.level {
        row = row.child(cell(COL_LEVEL).child(mono(r.level.clone()).text_color(rgb(r.level_color)).font_weight(FontWeight(if r.marker.is_some() { 600 } else { 400 }))));
    }
    if cols.module {
        row = row.child(cell(COL_MODULE).child(mono(r.tag.clone()).truncate().text_color(rgb(0x1D4FB0))));
    }
    if cols.message {
        row = row.child(view().flex_1().px(px(8.0)).overflow_hidden().child(colored(&r.message, 12.0)));
    }
    row
}

/// The column headers above the grid.
fn column_header(cols: Cols) -> View {
    let head = |name: &'static str, tag: &'static str, w: Option<f32>| {
        let v = view()
            .h_full()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .px(px(8.0))
            .border_r(px(1.0))
            .border_color(rgb(pal::CELL_LINE))
            .child(cap(name))
            .child(text(tag).font_family(SANS).text_size(px(10.0)).text_color(rgb(pal::FAINT)));
        match w {
            Some(w) => v.w(px(w)).flex_none(),
            None => v.flex_1(),
        }
    };
    let mut h = view()
        .h(px(26.0))
        .flex_none()
        .flex_row()
        .bg(rgb(pal::DOCK))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE))
        .test_id("columns")
        .child(view().w(px(COL_GUTTER)).flex_none())
        .child(head("TIMESTAMP", "pinned", Some(COL_TIME)).border_color(rgb(pal::LINE)));
    if cols.level {
        h = h.child(head("LEVEL", "", Some(COL_LEVEL)));
    }
    if cols.module {
        h = h.child(head("MODULE", "", Some(COL_MODULE)));
    }
    if cols.message {
        h = h.child(head("MESSAGE", "", None));
    }
    h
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
    let stats = signal(None::<Stats>);
    let name = signal(String::new());
    let status = signal(String::from("opening..."));
    let selected = signal(None::<usize>);
    // Docks, panels and bars, toggled from the status bar and the view bar.
    let left = signal(Some(LeftPanel::Spaces));
    let panel = signal(Some(Panel::Filter));
    let inspector = signal(true);
    let focus_open = signal(false);
    let hist = signal(true);
    let regex = signal(false);
    let cols = signal(Cols { level: true, module: true, message: true });
    let query = signal(String::new());
    let time_from = signal(String::new());
    let time_to = signal(String::new());
    let list = element_ref();
    let cache = Arc::new(Mutex::new(Cache::default()));

    // Index, then one pass for the counts, on a blocking thread; the results
    // reach the UI through a task on the engine thread (signals are
    // engine-thread only).
    spawn(async move {
        let Some(path) = open_path() else {
            status.set("no file: pass one on the command line".into());
            return;
        };
        name.set(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        match blocking(move || LogFile::open(&path)).await {
            Ok(Ok(f)) => {
                status.set("ready".into());
                let f = Arc::new(f);
                file.set(Some(SharedFile(f.clone())));
                if let Ok(st) = blocking(move || f.stats(HIST_BARS, HIST_LABELS)).await {
                    stats.set(Some(st));
                }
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
    let selected_text = move || -> Option<(usize, String)> {
        let (Some(SharedFile(f)), Some(n)) = (file.get(), selected.get()) else { return None };
        Some((n, f.raw(n, 1).into_iter().next().unwrap_or_default()))
    };

    let grid = {
        let cache = cache.clone();
        virtual_list(line_count, move |at| {
            let cache = cache.clone();
            view().h(px(ROW_H)).on_press(move || selected.set(Some(at.index()))).child(dynamic(move || {
                let n = at.index();
                let Some(SharedFile(f)) = file.get() else { return view().h(px(ROW_H)) };
                let sel = selected.get() == Some(n);
                let c = cols.get();
                with_row(&cache, &f, n, |cache, i| match cache.rows.get(i) {
                    Some(r) => parsed_row(n, r, sel, c),
                    None => view().h(px(ROW_H)),
                })
            }))
        })
        .estimated_item_size(px(ROW_H))
        .size_full()
        .element_ref(&list)
        .test_id("grid")
    };

    // ---- title bar (the system's is hidden; its traffic lights sit on the left)
    let title = move || {
        view()
            .h(px(34.0))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .pl(move || px(title_bar().left.0.max(0.0) + 12.0))
            .pr(px(8.0))
            .bg(rgb(pal::CHROME))
            .border_b(px(1.0))
            .border_color(rgb(pal::LINE))
            .test_id("titlebar")
            .window_drag(true)
            .child(view().px(px(8.0)).py(px(3.0)).rounded(px(5.0)).hover(|s| s.bg(rgb(pal::HOVER))).child(ui("log_nsh").text_size(px(13.0)).font_weight(FontWeight(600))))
            .child(ui("/").text_color(rgb(pal::GHOST)))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(5.0))
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .child(ui(move || SharedString::from(space_name())).text_size(px(13.0)).text_color(rgb(pal::FG2)).test_id("space"))
                    .child(ui("static").text_size(px(11.0)).text_color(rgb(pal::MUTED))),
            )
            .child(spacer())
            .child(view().px(px(8.0)).py(px(3.0)).rounded(px(5.0)).hover(|s| s.bg(rgb(pal::HOVER))).child(mono("⌘K").text_color(rgb(pal::MUTED))))
            .child(icon_btn(ic::GEAR, "Settings", "settings", || false, || {}))
    };

    // ---- left dock
    let left_dock = move || {
        let devices = move || left.get() == Some(LeftPanel::Devices);
        let head = view().flex_none().px(px(8.0)).pt(px(8.0)).pb(px(6.0)).border_b(px(1.0)).border_color(rgb(pal::LINE_SOFT)).child(
            view()
                .h(px(28.0))
                .flex_row()
                .rounded(px(6.0))
                .border_1()
                .border_color(rgb(pal::ACCENT_BORDER))
                .bg(rgb(pal::BG))
                .overflow_hidden()
                .child(
                    view()
                        .flex_1()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .px(px(10.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(pal::HOVER)))
                        .test_id("open-files")
                        .child(ui("+").text_size(px(15.0)).text_color(rgb(pal::ACCENT)))
                        .child(ui(move || SharedString::from(if devices() { "Add Device" } else { "Open Files…" })).text_color(rgb(pal::ACCENT)).font_weight(FontWeight(500)))
                        .child(spacer())
                        .child(mono(move || SharedString::from(if devices() { "" } else { "⌘O" })).text_size(px(11.0)).text_color(rgb(pal::FAINT))),
                )
                .child(
                    view()
                        .w(px(26.0))
                        .items_center()
                        .justify_center()
                        .border_l(px(1.0))
                        .border_color(rgb(pal::LINE))
                        .hover(|s| s.bg(rgb(pal::HOVER)))
                        .child(icon(ic::CHEV_DOWN, 10.0).text_color(rgb(pal::ACCENT))),
                ),
        );
        let body = dynamic(move || match left.get() {
            Some(LeftPanel::Devices) => view().p(px(12.0)).child(
                text("No devices saved yet. Add a server over SSH, a phone over ADB, a board on a serial port or a box over Telnet.")
                    .font_family(SANS)
                    .text_size(px(12.0))
                    .text_color(rgb(pal::MUTED)),
            ),
            Some(LeftPanel::Contents) => {
                let labels = stats.with(|s| s.as_ref().map(|s| s.labels.clone()).unwrap_or_default());
                let mut v = view().py(px(4.0));
                for l in labels.into_iter().filter(|l| !l.is_empty()) {
                    v = v.child(view().h(px(24.0)).flex_row().items_center().px(px(10.0)).hover(|s| s.bg(rgb(pal::HOVER))).child(mono(l).flex_1().text_color(rgb(pal::FG2))));
                }
                v
            }
            _ => {
                let mut v = view().py(px(4.0)).test_id("sidebar");
                if name.get().is_empty() {
                    v = v.child(text("Open a file to start a Log Space.").font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::MUTED)).p(px(12.0)));
                } else {
                    v = v
                        .child(tree_row(8.0, Some(ic::CHEV_DOWN), ic::STATIC, space_name(), String::new(), false))
                        .child(tree_row(26.0, None, ic::FILE, name.get(), format!("{} lines", spaced(line_count())), true));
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

    // ---- tab bar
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
                    .child(view().w(px(24.0)).items_center().child(ui("←").text_color(rgb(pal::MUTED))))
                    .child(view().w(px(24.0)).items_center().child(ui("→").text_color(rgb(pal::GHOST)))),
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
                    .child(dot(pal::GHOST, 7.0))
                    .child(ui(move || {
                        let n = name.get();
                        SharedString::from(if n.is_empty() { status.get() } else { space_name() })
                    })
                    .text_color(rgb(pal::FG)))
                    .child(ui("×").text_size(px(11.0)).text_color(rgb(pal::FAINT))),
            )
            .child(spacer())
            .child(view().justify_center().px(px(6.0)).child(icon_btn(ic::PLUS, "New Log Space", "new-space", || false, || {})))
    };

    // ---- view bar: Search on the left, view tools on the right
    let view_bar = move || {
        view()
            .h(px(44.0))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .pl(px(14.0))
            .pr(px(10.0))
            .border_b(px(1.0))
            .border_color(rgb(pal::LINE_SOFT))
            .bg(rgb(pal::BG))
            .test_id("viewbar")
            .child(
                view()
                    .flex_1()
                    .max_w(px(720.0))
                    .min_w(px(320.0))
                    .h(px(30.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .pl(px(10.0))
                    .pr(px(5.0))
                    .rounded(px(7.0))
                    .border_1()
                    .border_color(rgb(pal::LINE))
                    .bg(rgb(pal::BG))
                    .child(icon(ic::SEARCH, 14.0).text_color(rgb(pal::MUTED)))
                    .child(
                        input()
                            .flex_1()
                            .font_family(MONO)
                            .text_size(px(13.0))
                            .placeholder("Search")
                            .value(query)
                            .on_change(move |s: &str| query.set(s.to_string()))
                            .test_id("search"),
                    )
                    .child(view().w(px(24.0)).items_center().child(ui("↑").text_color(rgb(pal::MUTED))))
                    .child(view().w(px(24.0)).items_center().child(ui("↓").text_color(rgb(pal::MUTED))))
                    .child(
                        view()
                            .w(px(26.0))
                            .h(px(24.0))
                            .rounded(px(5.0))
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .bg(move || if regex.get() { rgb(pal::ACCENT_SOFT) } else { rgba(0) })
                            .label("Regex")
                            .test_id("regex")
                            .on_press(move || regex.set(!regex.get()))
                            .child(mono(".*").font_weight(FontWeight(600)).text_color(move || rgb(if regex.get() { pal::ACCENT } else { pal::MUTED }))),
                    ),
            )
            .child(spacer())
            .child(icon_btn(ic::HISTOGRAM, "Time Histogram", "toggle-hist", move || hist.get(), move || hist.set(!hist.get())))
            .child(view().w(px(24.0)).h(px(24.0)).rounded(px(5.0)).items_center().justify_center().hover(|s| s.bg(rgb(pal::HOVER))).child(mono("#").text_size(px(11.5)).text_color(rgb(pal::MUTED))))
            .child(icon_btn(ic::SLIDERS, "Quick Settings", "quick-settings", || false, || {}))
    };

    // ---- Time Histogram: Error / Warn / other lines per stretch of the file
    let histogram = move || {
        when(move || hist.get(), move || {
            dynamic(move || {
                let st = stats.get();
                let max = st.as_ref().map_or(1, |s| s.buckets.iter().map(|b| b.errors + b.warns + b.others).max().unwrap_or(1).max(1));
                let mut bars = view().flex_1().flex_row().items_end().gap(px(2.0));
                if let Some(s) = &st {
                    for b in &s.buckets {
                        let h = |n: usize| if n == 0 { 0.0 } else { (n as f32 / max as f32 * 30.0).max(1.0) };
                        bars = bars.child(
                            view()
                                .flex_1()
                                .h_full()
                                .justify_end()
                                .child(view().h(px(h(b.errors))).bg(rgb(pal::ERROR)))
                                .child(view().h(px(h(b.warns))).bg(rgb(pal::WARN)))
                                .child(view().h(px(h(b.others))).bg(rgb(pal::BAR))),
                        );
                    }
                }
                let mut labels = view().flex_row().justify_between().mt(px(2.0));
                for l in st.as_ref().map(|s| s.labels.clone()).unwrap_or_default() {
                    labels = labels.child(mono(l).text_size(px(10.0)).text_color(rgb(pal::FAINT)));
                }
                view()
                    .h(px(46.0))
                    .flex_none()
                    .pt(px(6.0))
                    .pb(px(4.0))
                    .pl(px(78.0))
                    .pr(px(26.0))
                    .border_b(px(1.0))
                    .border_color(rgb(pal::LINE_SOFT))
                    .test_id("histogram")
                    .child(bars)
                    .child(labels)
            })
        })
    };

    // ---- overview ruler: where the errors and warnings are in the whole file
    let ruler = move || {
        dynamic(move || {
            let mut r = view().w(px(14.0)).h_full().flex_none().relative().bg(rgb(pal::RULER)).border_l(px(1.0)).border_color(rgb(pal::LINE_SOFT)).test_id("ruler");
            if let Some(s) = stats.get() {
                let n = s.buckets.len().max(1) as f32;
                for (i, b) in s.buckets.iter().enumerate() {
                    let top = relative(i as f32 / n);
                    if b.errors > 0 {
                        r = r.child(view().absolute().left(px(2.0)).w(px(9.0)).h(px(2.0)).top(top).rounded(px(1.0)).bg(rgb(pal::ERROR)));
                    } else if b.warns > 0 {
                        r = r.child(view().absolute().left(px(6.0)).w(px(5.0)).h(px(2.0)).top(top).rounded(px(1.0)).bg(rgb(pal::WARN)));
                    }
                }
            }
            r
        })
    };

    // ---- Inspector, below the view: the current line exactly as stored, in full
    let inspector_dock = move || {
        when(move || inspector.get(), move || {
            view()
                .flex_none()
                .max_h(px(220.0))
                .bg(rgb(pal::BG))
                .border_t(px(1.0))
                .border_color(rgb(pal::LINE))
                .test_id("inspector")
                .child(
                    view()
                        .h(px(28.0))
                        .flex_none()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .pl(px(8.0))
                        .pr(px(6.0))
                        .child(icon(ic::GRIP, 12.0).text_color(rgb(pal::FAINT)))
                        .child(ui("Inspector").text_size(px(12.0)).font_weight(FontWeight(600)))
                        .child(mono(move || SharedString::from(name.get())).text_size(px(11.5)).text_color(rgb(pal::FAINT)))
                        .child(ui(move || SharedString::from(selected.get().map_or(String::new(), |n| format!("line {}", spaced(n + 1))))).text_size(px(12.0)).text_color(rgb(pal::FAINT)))
                        .child(spacer())
                        .child(icon_btn(ic::DOCK, "Move the Inspector", "inspector-dock", || false, || {}))
                        .child(icon_btn(ic::CLOSE, "Hide Inspector ⌘I", "inspector-close", || false, move || inspector.set(false))),
                )
                .child(dynamic(move || {
                    let body = view().flex_row().pb(px(10.0)).pr(px(14.0));
                    match selected_text() {
                        Some((n, line)) => body
                            .child(mono(spaced(n + 1)).w(px(64.0)).pr(px(10.0)).text_right().text_size(px(11.0)).text_color(rgb(pal::GHOST)))
                            .child(colored(&line, 12.5).flex_1().whitespace_normal()),
                        None => body.pl(px(64.0)).child(text("Click a line to see all of its text here.").font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::FAINT))),
                    }
                }))
        })
    };

    // ---- right column: one panel at a time, in tabs
    let right_column = move || {
        when(move || panel.get().is_some(), move || {
            let tab = move |p: Panel| {
                let on = move || panel.get() == Some(p);
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .pl(px(9.0))
                    .pr(px(5.0))
                    .mt(px(4.0))
                    .rounded_t(px(6.0))
                    .cursor_pointer()
                    .bg(move || if on() { rgb(pal::DOCK) } else { rgba(0) })
                    .test_id(p.tab_id())
                    .on_press(move || panel.set(Some(p)))
                    .child(ui(p.label()).text_size(px(12.0)).font_weight(FontWeight(600)).text_color(move || rgb(if on() { pal::FG } else { pal::MUTED })))
                    .child(when(on, move || {
                        view()
                            .w(px(18.0))
                            .h(px(18.0))
                            .items_center()
                            .justify_center()
                            .label("Close panel")
                            .on_press(move || panel.set(None))
                            .child(icon(ic::CLOSE, 8.0).text_color(rgb(pal::MUTED)))
                    }))
            };
            let strip = view()
                .h(px(34.0))
                .flex_none()
                .flex_row()
                .items_stretch()
                .pl(px(4.0))
                .bg(rgb(pal::CHROME))
                .border_b(px(1.0))
                .border_color(rgb(pal::LINE))
                .child(tab(Panel::Filter))
                .child(tab(Panel::Highlights))
                .child(tab(Panel::Columns))
                .child(spacer())
                .child(view().flex_row().items_center().gap(px(2.0)).pr(px(6.0)).child(icon_btn(ic::SPLIT, "Split", "split", || false, || {})).child(icon_btn(ic::PLUS, "Open a panel", "add-panel", || false, || {})));
            let summary = |s: String| view().h(px(30.0)).flex_row().items_center().px(px(12.0)).child(ui(s).text_size(px(11.5)).text_color(rgb(pal::FAINT)));
            let body = dynamic(move || match panel.get() {
                Some(Panel::Highlights) => view()
                    .child(
                        view()
                            .h(px(30.0))
                            .flex_row()
                            .items_center()
                            .px(px(12.0))
                            .child(ui("0 on").text_size(px(11.5)).text_color(rgb(pal::FAINT)))
                            .child(spacer())
                            .child(view().flex_row().items_center().gap(px(5.0)).child(icon(ic::PLUS, 10.0).text_color(rgb(pal::ACCENT))).child(ui("New rule").text_size(px(11.5)).text_color(rgb(pal::ACCENT)))),
                    )
                    .child(view().px(px(18.0)).child(text("A Highlight Rule paints every row that matches it.").font_family(SANS).text_size(px(11.5)).text_color(rgb(pal::HINT)))),
                Some(Panel::Columns) => {
                    let c = cols.get();
                    let row = move |label: &'static str, on: bool, id: &'static str, flip: fn(&mut Cols)| {
                        view()
                            .h(px(26.0))
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .pl(px(23.0))
                            .pr(px(8.0))
                            .mx(px(6.0))
                            .rounded(px(5.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(pal::HOVER)))
                            .test_id(id)
                            .on_press(move || {
                                let mut c = cols.get();
                                flip(&mut c);
                                cols.set(c);
                            })
                            .child(mono(label).flex_1().text_color(rgb(pal::FG)))
                            .child(switch(on))
                    };
                    let shown = 1 + c.level as usize + c.module as usize + c.message as usize;
                    view()
                        .child(summary(format!("{shown} shown")))
                        .child(
                            view()
                                .h(px(26.0))
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .pl(px(23.0))
                                .pr(px(8.0))
                                .mx(px(6.0))
                                .child(mono("TIMESTAMP").flex_1().text_color(rgb(pal::FG)))
                                .child(ui("pinned").text_size(px(11.0)).text_color(rgb(pal::FAINT))),
                        )
                        .child(row("LEVEL", c.level, "col-level", |c| c.level = !c.level))
                        .child(row("MODULE", c.module, "col-module", |c| c.module = !c.module))
                        .child(row("MESSAGE", c.message, "col-message", |c| c.message = !c.message))
                }
                _ => {
                    let time_field = |placeholder: &'static str, sig: Signal<String>| {
                        input()
                            .flex_1()
                            .h(px(22.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(rgb(pal::LINE))
                            .bg(rgb(pal::BG))
                            .font_family(MONO)
                            .text_size(px(11.5))
                            .placeholder(placeholder)
                            .value(sig)
                            .on_change(move |s: &str| sig.set(s.to_string()))
                    };
                    view()
                        .child(summary("No conditions — every line shows".to_string()))
                        .child(
                            view()
                                .h(px(28.0))
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .pl(px(29.0))
                                .pr(px(14.0))
                                .child(ui("Time").w(px(42.0)).text_size(px(12.0)).text_color(rgb(pal::FG)))
                                .child(time_field("from", time_from))
                                .child(ui("–").text_color(rgb(pal::GHOST)))
                                .child(time_field("to", time_to)),
                        )
                        .child(
                            view()
                                .h(px(26.0))
                                .flex_row()
                                .items_center()
                                .gap(px(7.0))
                                .pl(px(15.0))
                                .child(icon(ic::PLUS, 10.0).text_color(rgb(pal::ACCENT)))
                                .child(ui("Filter by column").text_size(px(12.0)).text_color(rgb(pal::ACCENT))),
                        )
                }
            });
            view()
                .w(px(272.0))
                .flex_none()
                .bg(rgb(pal::DOCK))
                .border_l(px(1.0))
                .border_color(rgb(pal::LINE))
                .test_id("right-column")
                .child(strip)
                .child(view().flex_1().child(body))
        })
    };

    // ---- Focus Pane: collapsed to its tab strip by default
    let focus_pane = move || {
        view()
            .flex_none()
            .h(move || px(if focus_open.get() { 300.0 } else { 33.0 }))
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
                    .bg(rgb(pal::CHROME))
                    .border_b(px(1.0))
                    .border_color(rgb(pal::LINE))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(7.0))
                            .px(px(12.0))
                            .max_w(px(280.0))
                            .cursor_pointer()
                            .bg(move || rgb(if focus_open.get() { pal::BG } else { pal::CHROME }))
                            .border_r(px(1.0))
                            .border_color(rgb(pal::LINE))
                            .test_id("focus-tab")
                            .on_press(move || focus_open.set(!focus_open.get()))
                            .child(icon(ic::SEARCH, 13.0).text_color(rgb(pal::MUTED)))
                            .child(
                                mono(move || {
                                    let q = query.get();
                                    SharedString::from(if q.is_empty() { "(empty)".to_string() } else { q })
                                })
                                .truncate()
                                .text_size(px(12.5))
                                .text_color(rgb(pal::FG2)),
                            ),
                    )
                    .child(view().justify_center().ml(px(4.0)).child(icon_btn(ic::PLUS, "New Focus Tab ⌘⇧F", "new-focus-tab", || false, || {})))
                    .child(spacer())
                    .child(
                        view().justify_center().mr(px(6.0)).child(
                            view()
                                .w(px(24.0))
                                .h(px(24.0))
                                .rounded(px(5.0))
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(rgb(pal::HOVER)))
                                .test_id("toggle-focus")
                                .on_press(move || focus_open.set(!focus_open.get()))
                                .child(dynamic(move || icon(if focus_open.get() { ic::CHEV_DOWN } else { ic::CHEV_UP }, 10.0).text_color(rgb(pal::MUTED)))),
                        ),
                    ),
            )
            .child(when(move || focus_open.get(), move || {
                view().flex_1().pt(px(14.0)).pl(px(74.0)).child(
                    text(move || {
                        SharedString::from(if query.get().is_empty() {
                            "Type a Search Expression above: this Focus Tab lists the lines passing Filter and that Search."
                        } else {
                            "Search is not wired in log_nsh yet."
                        })
                    })
                    .font_family(SANS)
                    .text_size(px(12.5))
                    .text_color(rgb(pal::FAINT)),
                )
            }))
    };

    // ---- status bar
    let status_bar = move || {
        let dock = |p: LeftPanel, path: &'static str, label: &'static str, id: &'static str| {
            icon_btn(path, label, id, move || left.get() == Some(p), move || left.set(if left.get() == Some(p) { None } else { Some(p) }))
        };
        let counts = move |error: bool| {
            view()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .hover(|s| s.bg(rgb(pal::HOVER)))
                .test_id(if error { "errors" } else { "warnings" })
                .child(view().w(px(7.0)).h(px(7.0)).rounded(px(if error { 1.0 } else { 4.0 })).bg(rgb(if error { pal::ERROR } else { pal::WARN_DOT })))
                .child(
                    ui(move || SharedString::from(stats.with(|s| s.as_ref().map_or("–".to_string(), |s| fmt_count(if error { s.errors } else { s.warns })))))
                        .text_size(px(12.0))
                        .text_color(rgb(pal::FG2)),
                )
        };
        let mut panels = view().flex_row().items_center().gap(px(1.0)).ml(px(4.0)).p(px(1.0)).rounded(px(5.0)).bg(rgb(pal::CHROME));
        for p in Panel::ALL {
            let on = move || panel.get() == Some(p);
            panels = panels.child(
                view()
                    .w(px(24.0))
                    .h(px(20.0))
                    .rounded(px(4.0))
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(move || if on() { rgb(pal::BG) } else { rgba(0) })
                    .label(p.label())
                    .test_id(p.toggle_id())
                    .on_press(move || panel.set(if panel.get() == Some(p) { None } else { Some(p) }))
                    .child(icon(p.icon(), 13.0).text_color(move || rgb(if on() { pal::ACCENT } else { pal::MUTED }))),
            );
        }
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
            .child(dock(LeftPanel::Spaces, ic::SPACES, "Log Spaces", "dock-spaces"))
            .child(dock(LeftPanel::Devices, ic::DEVICES, "Devices", "dock-devices"))
            .child(dock(LeftPanel::Contents, ic::CONTENTS, "Contents", "dock-contents"))
            .child(vsep())
            .child(counts(true))
            .child(counts(false))
            .child(vsep())
            .child(view().flex_row().items_center().gap(px(6.0)).ml(px(6.0)).child(dot(pal::GHOST, 7.0)).child(ui("Static · 1 file").text_size(px(12.0)).text_color(rgb(pal::FG2))))
            .child(spacer())
            .child(
                mono(move || {
                    SharedString::from(match selected.get() {
                        Some(n) => format!("{} of {}", spaced(n + 1), spaced(line_count())),
                        None => format!("{} lines", spaced(line_count())),
                    })
                })
                .text_size(px(11.5))
                .text_color(rgb(pal::MUTED))
                .test_id("info"),
            )
            .child(view().ml(px(12.0)).px(px(8.0)).py(px(2.0)).rounded(px(4.0)).hover(|s| s.bg(rgb(pal::HOVER))).child(ui("Auto-detect").text_size(px(12.0)).text_color(rgb(pal::FG2))))
            .child(vsep())
            .child(icon_btn(ic::INSPECTOR, "Inspector ⌘I", "dock-inspector", move || inspector.get(), move || inspector.set(!inspector.get())))
            .child(panels)
    };

    let content = move || {
        view()
            .flex_1()
            .bg(rgb(pal::BG))
            .text_color(rgb(pal::FG))
            .child(title())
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
                            .child(
                                view()
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .flex_row()
                                    .child(
                                        view()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .child(view_bar())
                                            .child(histogram())
                                            .child(
                                                view()
                                                    .flex_1()
                                                    .min_h(px(0.0))
                                                    .flex_row()
                                                    .child(
                                                        view()
                                                            .flex_1()
                                                            .min_w(px(0.0))
                                                            .child(dynamic(move || column_header(cols.get())))
                                                            .child(view().flex_1().min_h(px(0.0)).test_id("gridbox").child(grid.clone())),
                                                    )
                                                    .child(ruler()),
                                            )
                                            .child(inspector_dock()),
                                    )
                                    .child(right_column()),
                            )
                            .child(focus_pane()),
                    ),
            )
            .child(status_bar())
    };
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(34.0));
    let mut attrs = WindowAttributes::default();
    attrs.title_bar = Some(bar);
    app_window().id("main").attributes(attrs).content(content)
}
