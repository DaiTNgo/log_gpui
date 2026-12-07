//! Spike: the log viewer's UI in pure Rust on Native Shell (nsh 0.8.1).
//!
//! The Line Index, Syntax Color and Text Highlight code of the repo's `src/`
//! is included by path (`src/` is not touched), through the model of the
//! first spike (`../nsh_grid/ext/nsh-grid-native/src/core.rs`).

#![allow(dead_code)]

#[path = "../../../crates/log_core/src/palette.rs"]
mod palette;
#[path = "../../../crates/log_core/src/syntax_color.rs"]
mod syntax_color;
#[path = "../../../crates/log_core/src/text_highlight.rs"]
mod text_highlight;
#[path = "../../../crates/log_core/src/unicode_text.rs"]
mod unicode_text;
#[path = "../../nsh_grid/ext/nsh-grid-native/src/core.rs"]
mod core;
#[path = "../../nsh_grid/ext/nsh-grid-native/src/index/mod.rs"]
mod index;

/// Stand-ins for the few items of the repo's crate the included files name.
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

pub mod bench;
pub mod net;

use crate::core::{DEFAULT_COLOR, GridCore, RowData};
use nsh_base::theme;
use nsh_core::element::desktop::window as app_window;
use nsh_core::element::input;
use nsh_core::prelude::*;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

fn env_f32(name: &str, default: f32) -> f32 {
    std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default)
}
/// Row height in points (`NSH_ROW_H`; the GPUI baseline used 24).
pub fn row_h() -> f32 {
    env_f32("NSH_ROW_H", 18.0)
}
/// Grid viewport height in points (`NSH_GRID_H`; the GPUI baseline's was 341).
pub fn grid_h() -> f32 {
    env_f32("NSH_GRID_H", 700.0)
}

fn data_path() -> PathBuf {
    std::env::var_os("NSH_GRID_FILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("data/big3m.log"))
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
    line
}

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import.
#[native_module("nsh-grid-rust/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// A shared grid model; signals compare by identity.
#[derive(Clone)]
pub struct SharedCore(pub Arc<GridCore>);
impl PartialEq for SharedCore {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

/// The app's root component.
#[component]
pub fn App() -> impl IntoElement {
    // --- state ---
    let core = signal(None::<SharedCore>);
    let progress = signal(0u32);
    let index_ms = signal(0u64);
    let selected = signal(-1i64);
    let highlight = signal(String::new());
    let search = signal(String::new());
    let composing = signal(String::new());
    let query_text = signal(String::new());
    let focus_log = signal(String::from("focus: none"));
    let net_log = signal(String::from("net: -"));
    let last_key = signal(String::from("key: -"));
    let bins = signal(Vec::<u32>::new());
    let hover_bin = signal(-1i32);
    let sel_bins = signal(None::<(u32, u32)>);
    let hist_w = signal(1000.0f32);
    let offset = Rc::new(Cell::new(0.0f32));
    let jump_k = Rc::new(Cell::new(0u64));
    let list = element_ref();
    let input_ref = element_ref();
    let grid_ref = element_ref();

    // --- async: index on a blocking thread; progress reaches the UI through a
    // channel read by a task on the engine thread (signals are engine-thread) ---
    spawn(async move {
        let path = data_path();
        let t0 = nsh_core::time::Instant::now();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<usize>();
        let mut work = blocking(move || {
            GridCore::open(&path, |n| {
                let _ = tx.send(n);
            })
        });
        let opened = loop {
            tokio::select! {
                Some(n) = rx.recv() => progress.set(n as u32),
                done = &mut work => break done,
            }
        };
        match opened {
            Ok(Ok(c)) => {
                let c = Arc::new(c);
                progress.set(c.len() as u32);
                index_ms.set(t0.elapsed().as_millis() as u64);
                core.set(Some(SharedCore(c.clone())));
                let c2 = c.clone();
                if let Ok(b) = blocking(move || c2.histogram(2000)).await {
                    bins.set(b);
                }
            }
            Ok(Err(e)) => focus_log.set(format!("open error: {e}")),
            Err(e) => focus_log.set(format!("join error: {e}")),
        }
    });

    // --- russh alongside nsh (item 5) ---
    spawn(async move {
        let r = net::ssh_handshake_probe().await;
        net_log.set(format!("net: ssh probe={:?} rsa={}", r, net::rsa_available()));
    });

    // --- shortcuts: app-wide, fire whatever has the focus ---
    on_key("mod+f", move |_| {
        last_key.set("key: shortcut mod+f".into());
        input_ref.focus()
    });
    on_key("mod+1", move |_| {
        last_key.set("key: shortcut mod+1".into());
        grid_ref.focus()
    });
    {
        let offset = offset.clone();
        // mod+down is a text-editing key (caret to the end): `When::Always` makes
        // the shortcut win inside the focused input too (the default, `Auto`, would not).
        let opts = KeyOptions { when: nsh_core::keymap::When::Always, ..Default::default() };
        on_key_with("mod+down", opts, move |_| {
            let o = offset.get() + grid_h();
            last_key.set(format!("key: shortcut mod+down offset {} -> {}", offset.get(), o));
            offset.set(o);
            list.scroll_to_offset(px(o), false);
        });
    }

    let page_down = {
        let offset = offset.clone();
        move || {
            let o = offset.get() + grid_h();
            offset.set(o);
            list.scroll_to_offset(px(o), false);
        }
    };
    let jump = {
        let (offset, k) = (offset.clone(), jump_k.clone());
        move || {
            let n = core.with(|c| c.as_ref().map_or(0, |c| c.0.len())) as u64;
            if n == 0 {
                return;
            }
            let i = k.get();
            k.set(i + 1);
            let o = (((i * 99991 + 12345) % n) as f32) * row_h();
            offset.set(o);
            list.scroll_to_offset(px(o), false);
        }
    };

    // The grid: a virtual_list of rows with colored spans.
    let grid = {
        let offset = offset.clone();
        virtual_list(
            move || core.with(|c| c.as_ref().map_or(0, |c| c.0.len())),
            move |at| {
                view()
                    .h(px(row_h()))
                    .flex_row()
                    .on_press(move || selected.set(at.index() as i64))
                    .child(
                        text(move || SharedString::from(format!("{}", at.index() + 1)))
                            .w(px(72.0))
                            .font_family("Menlo")
                            .text_size(px(12.0))
                            .text_color(rgb(0x6A6A6A)),
                    )
                    .child(dynamic(move || {
                        let Some(SharedCore(c)) = core.get() else { return text("") };
                        c.set_terms(&highlight.get(), &search.get());
                        colored(&c.row(at.index()))
                    }))
            },
        )
        .estimated_item_size(px(row_h()))
        .size_full()
        .element_ref(&list)
        .on_scroll(move |e: &ScrollEvent| offset.set(e.offset.y.0))
        .test_id("grid")
    };

    // The histogram: a canvas of 2000 bins, hover + drag-select.
    let histogram = {
        let drag_from = Rc::new(Cell::new(None::<u32>));
        let bin_at = move |x: f32| -> u32 {
            let w = hist_w.get().max(1.0);
            ((x / w * 2000.0).floor().max(0.0) as u32).min(1999)
        };
        let (df1, df2, df3) = (drag_from.clone(), drag_from.clone(), drag_from.clone());
        canvas(move || {
            let b = bins.get();
            let (w, h) = (hist_w.get(), 56.0f32);
            let max = b.iter().copied().max().unwrap_or(1).max(1) as f32;
            let sel = sel_bins.get();
            let hov = hover_bin.get();
            let mut p = Painter::new().fill_color(rgb(0x2B2B2B)).fill_rect(px(0.0), px(0.0), px(w), px(h));
            let bw = w / 2000.0;
            for (i, v) in b.iter().enumerate() {
                let bh = (*v as f32 / max * (h - 4.0)).max(if *v > 0 { 1.0 } else { 0.0 });
                let in_sel = sel.is_some_and(|(a, z)| (a..=z).contains(&(i as u32)));
                let color = if i as i32 == hov {
                    0xFFD54F
                } else if in_sel {
                    0x61AFEF
                } else {
                    0x56B6C2
                };
                p = p.fill_color(rgb(color)).fill_rect(px(i as f32 * bw), px(h - bh), px(bw.max(0.5)), px(bh));
            }
            p
        })
        .h(px(56.0))
        .w_full()
        .test_id("histogram")
        .on_layout(move |b: &Bounds<Points>| hist_w.set(b.size.width.0))
        .on_mouse_move(move |e: &MouseEvent| hover_bin.set(bin_at(e.position.x.0) as i32))
        .on_mouse_leave(move |_e: &MouseEvent| hover_bin.set(-1))
        .on_responder_start(move |e: &ResponderEvent| {
            let b = bin_at(e.location.x.0);
            df1.set(Some(b));
            sel_bins.set(Some((b, b)));
        })
        .on_responder_move(move |e: &ResponderEvent| {
            if let Some(a) = df2.get() {
                let b = bin_at(e.location.x.0);
                sel_bins.set(Some((a.min(b), a.max(b))));
            }
        })
        .on_responder_end(move |_e: &ResponderEvent| df3.set(None))
        .claim_touches(TouchClaim::on_start())
    };

    if bench::enabled() {
        bench::start(list, offset.clone(), core, search, highlight, hover_bin, sel_bins);
    }

    let content = move || {
        view()
            .flex_1()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            .child(
                text(move || {
                    let n = core.with(|c| c.as_ref().map_or(0, |c| c.0.len()));
                    format!(
                        "lines={} progress={} index={}ms selected={} bins={} hover={} sel={:?} q={:?} composing={:?} {} {} {}",
                        n,
                        progress.get(),
                        index_ms.get(),
                        selected.get(),
                        bins.with(|b| b.len()),
                        hover_bin.get(),
                        sel_bins.get(),
                        query_text.get(),
                        composing.get(),
                        focus_log.get(),
                        last_key.get(),
                        net_log.get()
                    )
                })
                .test_id("info")
                .text_size(px(12.0)),
            )
            .child(
                view()
                    .flex_row()
                    .gap_2()
                    .child(
                        input()
                            .placeholder("Search (cmd-f)")
                            .w(px(300.0))
                            .test_id("query")
                            .element_ref(&input_ref)
                            .on_change(move |t: &str| {
                                query_text.set(t.to_string());
                                search.set(t.to_string());
                            })
                            .on_composition_change(move |c: &Composition| composing.set(c.text.clone()))
                            .on_focus(move || focus_log.set("focus: input".into()))
                            .on_blur(move || focus_log.set("focus: (input blurred)".into())),
                    )
                    .child(btn("PgDn", "pgdn", page_down.clone()))
                    .child(btn("Jump", "jump", jump.clone()))
                    .child(btn("Terms", "terms", move || {
                        highlight.set("took".into());
                        search.set("error".into());
                    }))
                    .child(btn("End", "end", move || list.scroll_to_end(false)))
                    .child(btn("Noop", "noop", || {})),
            )
            .child(histogram.clone())
            .child(
                view()
                    .h(px(grid_h()))
                    .focusable(true)
                    .test_id("gridbox")
                    .element_ref(&grid_ref)
                    .on_focus(move || focus_log.set("focus: grid".into()))
                    .on_key_down({
                        let offset = offset.clone();
                        move |e: &KeyEvent| {
                            last_key.set(format!("key: grid keydown {:?} repeat={}", e.key, e.repeat));
                            match &*e.key {
                            "PageDown" => {
                                let o = offset.get() + grid_h();
                                offset.set(o);
                                list.scroll_to_offset(px(o), false);
                            }
                            "PageUp" => {
                                let o = (offset.get() - grid_h()).max(0.0);
                                offset.set(o);
                                list.scroll_to_offset(px(o), false);
                            }
                            _ => {}
                            }
                        }
                    })
                    .child(grid.clone()),
            )
    };
    app_window().id("main").content(content)
}

fn btn(label: &'static str, id: &'static str, on: impl Fn() + 'static) -> impl IntoElement {
    view()
        .px_3()
        .py_1()
        .rounded(px(6.0))
        .bg(move || theme().primary)
        .test_id(id)
        .on_press(on)
        .child(text(label).text_color(move || theme().primary_foreground))
}
