//! The Open picker (⌘O), over the workspace: one input, one list, one sentence.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;
use crate::picker;
use nsh_core::element::input;
use std::path::PathBuf;

pub fn picker_overlay(w: Ws) -> impl IntoElement {
    let Ws { spaces, pk_open, pk_q, pk_ticked, pk_into, pk_into_menu, pk_field, recent, .. } = w;
    let open_space = move |p: Vec<PathBuf>, into: Option<u64>| w.open_space(p, into);
    let close_picker = move || w.close_picker();
    let pk_local = move || w.pk_local();
    let pk_listing = move || w.pk_listing();
    let pk_targets = move || w.pk_targets();
    let pk_go = move || w.pk_go();
    let browse_mac = move || w.browse_mac();
    when(move || pk_open.get(), move || {
        // A list row: icon, name, a muted part after it, meta on the right.
        let row = |glyph: &'static str, glyph_c: u32, name: String, sub: String, meta: String| {
            view()
                .h(px(30.0))
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(14.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER)))
                .child(icon(glyph, 14.0).text_color(rgb(glyph_c)))
                .child(mono(name).max_w(px(320.0)).truncate().text_size(px(12.5)).text_color(rgb(pal::FG)))
                .child(mono(sub).flex_1().truncate().text_size(px(11.5)).text_color(rgb(pal::FAINT)))
                .child(mono(meta).text_size(px(11.0)).text_color(rgb(pal::FAINT)))
        };
        let head = |t: String| view().h(px(26.0)).flex_none().justify_end().pb(px(3.0)).px(px(14.0)).child(ui(t).text_size(px(11.0)).font_weight(FontWeight(600)).text_color(rgb(pal::FAINT)));
        let checkbox = |on: bool| {
            view()
                .w(px(14.0))
                .h(px(14.0))
                .flex_none()
                .rounded(px(3.0))
                .border_1()
                .border_color(rgb(if on { pal::ACCENT } else { 0xB4BECC }))
                .bg(rgb(if on { pal::ACCENT } else { pal::BG }))
                .items_center()
                .justify_center()
                .child(icon(ic::CHECK, 10.0).text_color(rgb(pal::BG)).opacity(if on { 1.0 } else { 0.0 }))
        };
        let list_body = dynamic(move || {
            let q = pk_q.get();
            let mut v = view().py(px(4.0));
            if q.trim().is_empty() {
                // Start: Recent, then this Mac.
                let rec = recent.get();
                if !rec.is_empty() {
                    v = v.child(head("Recent — one click opens it again".into()));
                    for (i, r) in rec.into_iter().enumerate() {
                        let sub = match r.paths.as_slice() {
                            [one] => one.parent().map(picker::tilde).unwrap_or_default(),
                            many => format!("{} files", many.len()),
                        };
                        let glyph = if r.paths.len() == 1 { ic::FILE } else { ic::STATIC };
                        let paths = r.paths.clone();
                        v = v.child(
                            row(glyph, pal::HINT, r.name.clone(), sub, "Open ⏎".into())
                                .test_id(&format!("recent-{i}"))
                                .on_press(move || {
                                    close_picker();
                                    open_space(paths.clone(), None);
                                }),
                        );
                    }
                }
                v = v.child(head("This Mac".into()));
                v = v.child(row(ic::FOLDER, pal::HINT, "~/".into(), "your home folder: tick files in it, or type a path above".into(), String::new()).test_id("pk-home").on_press(move || pk_q.set("~/".into())));
                v = v.child(row(ic::MAC, pal::HINT, "Browse this Mac…".into(), "the system's open dialog".into(), String::new()).test_id("pk-browse").on_press(browse_mac));
                return v;
            }
            if !pk_local() {
                return v.child(
                    view().p(px(14.0)).child(
                        text("Servers open from the Devices dock, which comes next. Here, type a path on this Mac: ~/logs/, /var/log/*.log")
                            .font_family(SANS)
                            .text_size(px(12.0))
                            .text_color(rgb(pal::MUTED)),
                    ),
                );
            }
            match pk_listing() {
                Err(e) => v.child(view().p(px(14.0)).child(text(format!("Can't read this folder: {e}")).font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::ERROR)))),
                Ok((dir, pat, entries)) => {
                    v = v.child(head(format!("{}{}", picker::tilde(&dir), if pat.is_empty() { String::new() } else { format!(" · {pat}") })));
                    if let Some(parent) = dir.parent() {
                        let up = format!("{}/", picker::tilde(parent).trim_end_matches('/'));
                        v = v.child(row(ic::UP, pal::FAINT, "..".into(), String::new(), String::new()).test_id("pk-up").on_press(move || pk_q.set(up.clone())));
                    }
                    if entries.is_empty() {
                        v = v.child(view().px(px(14.0)).py(px(8.0)).child(ui("Nothing here matches.").text_size(px(12.0)).text_color(rgb(pal::FAINT))));
                    }
                    let ticked = pk_ticked.get();
                    for e in entries {
                        if e.is_dir {
                            let into = format!("{}/", picker::tilde(&e.path).trim_end_matches('/'));
                            v = v.child(row(ic::FOLDER, pal::HINT, format!("{}/", e.name), String::new(), String::new()).test_id(&format!("pk-dir-{}", e.name)).on_press(move || pk_q.set(into.clone())));
                        } else {
                            let on = ticked.contains(&e.path);
                            let path = e.path.clone();
                            v = v.child(
                                view()
                                    .h(px(30.0))
                                    .flex_none()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .px(px(14.0))
                                    .cursor_pointer()
                                    .bg(rgb(if on { pal::SELECTED } else { pal::BG }))
                                    .hover(|s| s.bg(rgb(pal::HOVER)))
                                    .test_id(&format!("pk-file-{}", e.name))
                                    .on_press(move || {
                                        let mut t = pk_ticked.get();
                                        match t.iter().position(|p| *p == path) {
                                            Some(i) => {
                                                t.remove(i);
                                            }
                                            None => t.push(path.clone()),
                                        }
                                        pk_ticked.set(t);
                                    })
                                    .child(checkbox(on))
                                    .child(icon(ic::FILE, 14.0).text_color(rgb(pal::HINT)))
                                    .child(mono(e.name.clone()).flex_1().truncate().text_size(px(12.5)).text_color(rgb(pal::FG)))
                                    .child(mono(picker::fmt_size(e.size)).text_size(px(11.0)).text_color(rgb(pal::FAINT))),
                            );
                        }
                    }
                    v
                }
            }
        });
        // The sentence: what Enter does, with where the files go as a choice.
        let into_text = move || match pk_into.get().and_then(|id| spaces.with(|v| v.iter().find(|s| s.id == id).map(|s| s.space.name.clone()))) {
            Some(n) => n,
            None => "a new Static Log Space".to_string(),
        };
        let sentence = move || dynamic(move || {
            let targets = pk_targets();
            let n = targets.len();
            let ticked = !pk_ticked.get().is_empty();
            let what = match n {
                0 => String::new(),
                1 => format!("Open {}", targets[0].file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()),
                _ if ticked => format!("Open {n} files"),
                _ => format!("Open all {n} matching files"),
            };
            let mut v = view().flex_1().flex_row().items_center().gap(px(5.0));
            if n == 0 {
                return v.child(ui("Tick files, or type a file or a glob like *.log").text_size(px(12.5)).text_color(rgb(pal::FAINT)));
            }
            v = v.child(ui(what).text_size(px(12.5)).text_color(rgb(pal::FG))).child(ui("in").text_size(px(12.5)).text_color(rgb(pal::FG2)));
            v.child(
                view()
                    .cursor_pointer()
                    .test_id("pk-into")
                    .on_press(move || pk_into_menu.set(!pk_into_menu.get()))
                    .child(ui(into_text()).text_size(px(12.5)).font_weight(FontWeight(600)).text_color(rgb(pal::ACCENT))),
            )
        });
        let into_menu = when(move || pk_into_menu.get(), move || {
            let mut m = view()
                .absolute()
                .left(px(14.0))
                .bottom(px(44.0))
                .w(px(280.0))
                .py(px(4.0))
                .rounded(px(7.0))
                .border_1()
                .border_color(rgb(pal::LINE))
                .bg(rgb(pal::BG))
                .test_id("pk-into-menu");
            let opt = |label: String, hint: String, on: bool, id: String, pick: Option<u64>| {
                view()
                    .h(px(28.0))
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .test_id(&id)
                    .on_press(move || {
                        pk_into.set(pick);
                        pk_into_menu.set(false);
                    })
                    .child(view().w(px(12.0)).child(ui(if on { "✓" } else { "" }).text_color(rgb(pal::ACCENT))))
                    .child(ui(label).text_size(px(12.5)).text_color(rgb(pal::FG)))
                    .child(ui(hint).flex_1().truncate().text_size(px(11.5)).text_color(rgb(pal::FAINT)))
            };
            let into = pk_into.get();
            m = m.child(opt("a new Static Log Space".into(), String::new(), into.is_none(), "pk-into-new".into(), None));
            for sp in spaces.get() {
                let n = sp.space.files.len();
                m = m.child(opt(sp.space.name.clone(), format!("Static · {n} file{}", if n == 1 { "" } else { "s" }), into == Some(sp.id), format!("pk-into-{}", sp.id), Some(sp.id)));
            }
            m
        });
        let can_go = move || !pk_targets().is_empty();
        let dialog = view()
            .w(px(660.0))
            .max_h(px(560.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(rgb(pal::LINE))
            .bg(rgb(pal::BG))
            .overflow_hidden()
            .relative()
            .label("Open")
            .test_id("picker")
            .on_press(|| {})
            .child(
                view()
                    .h(px(46.0))
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(14.0))
                    .border_b(px(1.0))
                    .border_color(rgb(pal::LINE_SOFT))
                    .child(
                        input()
                            .flex_1()
                            .font_family(MONO)
                            .text_size(px(13.5))
                            .placeholder("Open a file, folder, *.log or user@host:/path")
                            .label("Path or user@host:/path")
                            .value(pk_q)
                            .on_change(move |s: &str| {
                                pk_q.set(s.to_string());
                                pk_into_menu.set(false);
                            })
                            .on_submit(move |_: &str| pk_go())
                            .element_ref(&pk_field)
                            .test_id("pk-input"),
                    )
                    .child(ui(move || {
                        let n = pk_ticked.with(|t| t.len());
                        SharedString::from(if n > 0 { format!("{n} ticked") } else { String::new() })
                    })
                    .text_size(px(11.5))
                    .text_color(rgb(pal::FAINT))),
            )
            .child(scroll().flex_1().min_h(px(0.0)).max_h(px(420.0)).child(list_body))
            .child(when(move || !pk_q.get().trim().is_empty() && pk_local(), move || {
                view()
                    .h(px(48.0))
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(14.0))
                    .border_t(px(1.0))
                    .border_color(rgb(pal::LINE_SOFT))
                    .bg(rgb(pal::DOCK))
                    .child(sentence())
                    .child(
                        view()
                            .h(px(28.0))
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .px(px(12.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .bg(move || rgb(if can_go() { pal::ACCENT } else { pal::TRACK_OFF }))
                            .label("Open")
                            .test_id("pk-open")
                            .on_press(pk_go)
                            .child(ui("Open").text_color(rgb(pal::BG)).font_weight(FontWeight(600)))
                            .child(ui("⏎").text_size(px(11.0)).text_color(rgb(pal::BG))),
                    )
            }))
            .child(into_menu);
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .bottom(px(0.0))
            .items_center()
            .pt(px(72.0))
            .test_id("picker-overlay")
            .child(view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).bottom(px(0.0)).bg(rgba(0x1F243033)).test_id("picker-backdrop").on_press(close_picker))
            .child(dialog)
    })
}
