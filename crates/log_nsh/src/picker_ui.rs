//! The Open picker (⌘O), over the workspace: one input, one list, one sentence.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;
use crate::picker;
use crate::space::{file_names, numbered, space_name};
use nsh_core::element::input;
use std::path::PathBuf;
use std::rc::Rc;

/// The picker's Name fields: what the user typed over the suggested names
/// (a new Log Space's; each file's, by path). Untouched fields show the
/// suggestion, numbered when the name is taken.
#[derive(Clone, Copy)]
pub struct PkNames {
    pub space: Signal<Option<String>>,
    pub files: Signal<Vec<(PathBuf, String)>>,
}

/// A Name field as it shows: its text, the small note beside it, and whether
/// the name is taken (the field turns red and Open is off).
pub struct NameField {
    pub value: String,
    pub note: String,
    pub bad: bool,
}

impl PkNames {
    pub fn new() -> Self {
        PkNames { space: signal(None), files: signal(Vec::new()) }
    }

    pub fn reset(self) {
        self.space.set(None);
        self.files.set(Vec::new());
    }

    /// The Log Space's field (None when the files go into an open space),
    /// and each file's, for opening `paths`.
    pub fn fields(self, w: Ws, paths: &[PathBuf]) -> (Option<NameField>, Vec<NameField>) {
        let target = w.pk_into.get().and_then(|id| w.spaces.with(|v| v.iter().find(|s| s.id == id).cloned()));
        let in_target: Vec<String> = target.as_ref().map(|t| t.space.files.iter().map(|f| f.name.clone()).collect()).unwrap_or_default();
        let suggested = file_names(paths, &in_target);
        let edits = self.files.get();
        let edit_of = |p: &PathBuf| edits.iter().find(|(q, _)| q == p).map(|(_, v)| v.clone());
        let values: Vec<String> = paths.iter().zip(&suggested).map(|(p, s)| edit_of(p).unwrap_or_else(|| s.clone())).collect();
        let files = paths
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let t = values[i].trim();
                let bad = t.is_empty() || in_target.iter().any(|n| n == t) || values.iter().enumerate().any(|(j, v)| j != i && v.trim() == t);
                let base = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let note = if bad {
                    if t.is_empty() { "needs a name".to_string() } else { "taken".to_string() }
                } else if edit_of(p).is_none() && suggested[i] != base {
                    format!("{base} is taken")
                } else {
                    String::new()
                };
                NameField { value: values[i].clone(), note, bad }
            })
            .collect();
        let space = target.is_none().then(|| {
            let taken = w.spaces.with(|v| v.iter().map(|s| s.space.name.clone()).collect::<Vec<_>>());
            let base = space_name(paths);
            let suggested = numbered(&base, &taken);
            let typed = self.space.get();
            let value = typed.clone().unwrap_or_else(|| suggested.clone());
            let t = value.trim().to_string();
            let bad = t.is_empty() || taken.contains(&t);
            let note = if bad {
                if t.is_empty() { "A Log Space needs a name".to_string() } else { format!("A Log Space named {t} already exists") }
            } else if typed.is_none() && suggested != base {
                format!("{base} is taken, so it got a number")
            } else {
                String::new()
            };
            NameField { value, note, bad }
        });
        (space, files)
    }

    /// The names to open `paths` with (the space's, None when it goes into
    /// an open one; each file's), or None while one of them is taken.
    pub fn chosen(self, w: Ws, paths: &[PathBuf]) -> Option<(Option<String>, Vec<String>)> {
        let (space, files) = self.fields(w, paths);
        if space.as_ref().is_some_and(|s| s.bad) || files.iter().any(|f| f.bad) {
            return None;
        }
        Some((space.map(|s| s.value.trim().to_string()), files.into_iter().map(|f| f.value.trim().to_string()).collect()))
    }
}

/// The Name fields under the list: the new Log Space's, then one per file.
fn names_panel(w: Ws) -> View {
    let names = w.pk_names;
    // Rebuilt only when the files change, so typing keeps the caret in its field.
    let body = dynamic(move || {
        let paths = Rc::new(w.pk_targets());
        let into_new = w.pk_into.get().is_none();
        let mut v = view().px(px(14.0)).py(px(8.0)).gap(px(5.0));
        if paths.is_empty() {
            return v;
        }
        let label = |t: &'static str| ui(t).w(px(74.0)).flex_none().text_size(px(12.0)).text_color(rgb(pal::MUTED));
        let field = |value: Rc<dyn Fn() -> NameField>, w_px: f32, id: String, label_text: &'static str, on: Rc<dyn Fn(String)>| {
            let (v1, v2, v3, v4) = (value.clone(), value.clone(), value.clone(), value);
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .min_w(px(0.0))
                .child(
                    input()
                        .w(px(w_px))
                        .flex_none()
                        .h(px(24.0))
                        .px(px(7.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(move || rgb(if v1().bad { 0xE8A39E } else { pal::LINE }))
                        .font_family(MONO)
                        .text_size(px(12.0))
                        .label(label_text)
                        .value(move || v2().value)
                        .on_change(move |s: &str| on(s.to_string()))
                        .test_id(&id),
                )
                .child(ui(move || SharedString::from(v3().note)).truncate().text_size(px(11.0)).text_color(move || rgb(if v4().bad { pal::ERROR } else { pal::FAINT })).test_id(&format!("{id}-note")))
        };
        if into_new {
            let p = paths.clone();
            let value: Rc<dyn Fn() -> NameField> = Rc::new(move || names.fields(w, &p).0.unwrap_or(NameField { value: String::new(), note: String::new(), bad: false }));
            v = v.child(view().flex_row().items_center().child(label("Name")).child(field(value, 220.0, "pk-space-name".into(), "Log Space name", Rc::new(move |s| names.space.set(Some(s))))));
        }
        for (i, path) in paths.iter().enumerate() {
            let p = paths.clone();
            let value: Rc<dyn Fn() -> NameField> = Rc::new(move || names.fields(w, &p).1.remove(i));
            let at = path.clone();
            let on = Rc::new(move |s: String| {
                let mut e = names.files.get();
                match e.iter_mut().find(|(q, _)| *q == at) {
                    Some(x) => x.1 = s,
                    None => e.push((at.clone(), s)),
                }
                names.files.set(e);
            });
            let row = view()
                .flex_row()
                .items_center()
                .child(label(if i == 0 { if paths.len() > 1 { "File names" } else { "File name" } } else { "" }))
                .child(field(value, 170.0, format!("pk-name-{i}"), "File name", on))
                .child(mono(picker::tilde(path)).flex_1().min_w(px(0.0)).ml(px(8.0)).truncate().text_size(px(11.0)).text_color(rgb(pal::GHOST)));
            v = v.child(row);
        }
        v
    });
    // Scrolls on its own, so many files (a glob) never push Open out of the dialog.
    view().flex_none().border_t(px(1.0)).border_color(rgb(pal::LINE_SOFT)).test_id("pk-names").child(scroll().max_h(px(150.0)).child(body))
}

/// `user@host[:port][:/path]` whose host is not a Device: Quick Connect.
pub fn is_quick(w: Ws, q: &str) -> bool {
    let q = q.trim();
    let Some((user, rest)) = q.split_once('@') else { return false };
    if user.is_empty() || user.contains([' ', '/', ':']) || rest.is_empty() {
        return false;
    }
    let host = rest.split(':').next().unwrap_or(rest);
    !host.is_empty() && w.dev.get(host).is_none() && w.dev.get(q.split(':').next().unwrap_or(q)).is_none()
}

fn is_archive_name(name: &str) -> bool {
    [".gz", ".zip", ".tar", ".tgz", ".zst", ".xz", ".bz2"].iter().any(|x| name.ends_with(x))
}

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
                // Devices: a press types `name:` to browse it; Quick Connect for a host that is not one.
                let devs = w.dev.list.get();
                v = v.child(head("Devices".into()));
                for d in devs {
                    let typed = format!("{}:", d.name);
                    v = v.child(row(ic::DEVICES, pal::HINT, d.name.clone(), d.full(), "Follow".into()).test_id(&format!("pk-dev-{}", d.name)).on_press(move || pk_q.set(typed.clone())));
                }
                v = v.child(row(ic::PLUS, pal::HINT, "Quick Connect…".into(), "type user@host:/path above".into(), "⌘⇧O".into()).test_id("pk-quick").on_press(move || pk_field.focus()));
                v = v.child(head("This Mac".into()));
                v = v.child(row(ic::FOLDER, pal::HINT, "~/".into(), "your home folder: tick files in it, or type a path above".into(), String::new()).test_id("pk-home").on_press(move || pk_q.set("~/".into())));
                v = v.child(row(ic::MAC, pal::HINT, "Browse this Mac…".into(), "the system's open dialog".into(), String::new()).test_id("pk-browse").on_press(browse_mac));
                return v;
            }
            // user@host that is no Device yet: Quick Connect makes it and opens it.
            if is_quick(w, &q) {
                let typed = q.trim().to_string();
                return v.child(head("Quick Connect".into())).child(
                    row(ic::DEVICES, pal::HINT, typed.clone(), "a new Device, opened at once".into(), "Connect ⏎".into()).test_id("pk-quick-go").on_press(move || {
                        w.close_picker();
                        crate::devices::quick_connect(w, &typed);
                    }),
                );
            }
            // A Device: its folders over SFTP, Follow as the verb (`live::picker`).
            if !pk_local() {
                return v.child(crate::live::picker::body(w));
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
                                    // An Archive opens as the files inside it.
                                    .child(ui(if is_archive_name(&e.name) { "archive · opens its files" } else { "" }).text_size(px(11.0)).text_color(rgb(pal::FAINT)))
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
            // A Live space is built from what it follows: files go into Static ones only.
            for sp in spaces.get().into_iter().filter(|s| !crate::live::is_live(w, s.id)) {
                let n = sp.space.files.len();
                m = m.child(opt(sp.space.name.clone(), format!("Static · {n} file{}", if n == 1 { "" } else { "s" }), into == Some(sp.id), format!("pk-into-{}", sp.id), Some(sp.id)));
            }
            m
        });
        // Open is off while there is nothing to open or a name is taken.
        let can_go = move || {
            let t = pk_targets();
            !t.is_empty() && w.pk_names.chosen(w, &t).is_some()
        };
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
                            .on_submit(move |q: &str| {
                                if is_quick(w, q) {
                                    let typed = q.trim().to_string();
                                    w.close_picker();
                                    crate::devices::quick_connect(w, &typed);
                                } else {
                                    pk_go()
                                }
                            })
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
            .child(when(move || !pk_q.get().trim().is_empty() && pk_local(), move || names_panel(w)))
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
                            .opacity(move || if can_go() { 1.0_f32 } else { 0.45 })
                            .label("Open")
                            .test_id("pk-open")
                            .on_press(move || {
                                if can_go() {
                                    pk_go();
                                }
                            })
                            .child(ui("Open").text_color(rgb(pal::BG)).font_weight(FontWeight(600)))
                            .child(ui("⏎").text_size(px(11.0)).text_color(rgb(pal::BG))),
                    )
            }))
            .child(when(move || !pk_q.get().trim().is_empty() && !pk_local(), move || dynamic(move || crate::live::picker::footer(w))))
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
