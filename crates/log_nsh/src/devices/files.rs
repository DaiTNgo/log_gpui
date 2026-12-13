//! The Device tab's right dock, like the log tab's: full height, one panel
//! at a time (Files, Transfers), picked in its footer (Files ⌘⌥1, Transfers
//! ⌘⌥2 with a dot while one runs, hide ⌘⌥B).
//!
//! Files: an icon-only toolbar (Upload, Download, New folder, Delete,
//! Follow the Shell's folder, Refresh), the path (a folder, a file or a
//! glob; what a glob does is said only while one is typed), the list with
//! a ⋯ menu per file, files dropped on it upload, and once something is
//! ticked: Open a copy and Follow.

use super::{Conn, DPanel, Rt, View as DView, picked};
use crate::device::{self, FileEntry};
use log_core::units::format_bytes;
use crate::kit::*;
use crate::state::*;
use nsh_core::element::{input, overlay};
use nsh_core::overlay::{Align, Placement};
use nsh_core::prelude::*;
use std::path::PathBuf;

/// Toolbar icons (16×16, stroked).
mod tic {
    pub const UPLOAD: &str = "M8 12V3 M4.5 6.5L8 3l3.5 3.5 M3 13.5h10";
    pub const DOWNLOAD: &str = "M8 3v9 M4.5 8.5L8 12l3.5-3.5 M3 13.5h10";
    pub const NEW_FOLDER: &str = "M2 4.5h4.2l1.5 1.6H14v6.4H2z M8 7.5v3.5 M6.25 9.25h3.5";
    pub const DELETE: &str = "M3 4.5h10 M6 4.5V3h4v1.5 M4.5 4.5l.7 9h5.6l.7-9";
    pub const FOLLOW_CWD: &str = "M2 3h12v10H2z M4.5 6l2 2-2 2 M8 10.5h3.5";
    pub const REFRESH: &str = "M13 8a5 5 0 1 1-1.5-3.6 M13 2.5v3h-3";
    pub const TRANSFERS: &str = "M5 13V3 M2.5 5.5L5 3l2.5 2.5 M11 3v10 M8.5 10.5L11 13l2.5-2.5";
    pub const UP: &str = "M8 13V3 M4 7l4-4 4 4";
}

/// The dock, while the Device is connected and its Shell shows.
pub fn right_dock(w: Ws, name: String) -> impl IntoElement {
    let devs = w.dev;
    let n = name.clone();
    let shows = computed(move || {
        let rt = devs.rt_of(&n);
        rt.dock && rt.view == DView::Shell && matches!(rt.conn, Conn::On | Conn::Lost) && devs.get(&n).is_some_and(|d| d.supported())
    });
    when(move || shows.get(), move || {
        let n = name.clone();
        let panel = computed(move || devs.rt_of(&n).panel);
        let n = name.clone();
        let body = dynamic(move || match panel.get() {
            // Built untracked: what the panel reads while it is built must not
            // build it again.
            DPanel::Files => untracked(|| files_panel(w, n.clone())),
            DPanel::Transfers => untracked(|| transfers_panel(w, n.clone())),
        });
        view()
            .w(move || px(crate::bottom::dock_w(w, false)))
            .relative()
            .flex_none()
            .bg(rgb(pal::DOCK.get()))
            .border_l(px(1.0))
            .border_color(rgb(pal::LINE.get()))
            .test_id("device-dock")
            .child(view().flex_1().min_h(px(0.0)).child(body))
            .child(footer(w, name.clone()))
            .child(crate::bottom::dock_splitter(w, false))
    })
}

fn footer(w: Ws, name: String) -> View {
    let devs = w.dev;
    let btn = |p: DPanel, path: &'static str, tip: &'static str, id: &'static str| {
        let (n, n2, n3) = (name.clone(), name.clone(), name.clone());
        let on = move || devs.rt_of(&n).panel == p;
        let on2 = on.clone();
        box_btn(26.0, 22.0, 4.0)
            .relative()
            .label(tip)
            .test_id(id)
            .on_press(move || devs.update(&n2, |rt| rt.panel = p))
            .child(icon(path, 14.0).text_color(move || rgb(if on2() { pal::ACCENT.get() } else { pal::MUTED.get() })))
            .child(when(move || p == DPanel::Transfers && devs.rt_of(&n3).running() > 0, || view().absolute().top(px(2.0)).right(px(3.0)).w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(rgb(pal::ACCENT.get())).test_id("dev-xdot")))
    };
    let n = name.clone();
    view()
        .h(px(28.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .px(px(6.0))
        .bg(rgb(pal::CHROME.get()))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("device-dock-footer")
        .child(btn(DPanel::Files, ic::FOLDER, "Files  ⌘⌥1", "dev-panel-files"))
        .child(btn(DPanel::Transfers, tic::TRANSFERS, "Transfers  ⌘⌥2", "dev-panel-transfers"))
        .child(spacer())
        .child(bar_btn(ic::RIGHT_DOCK, "Hide the right dock  ⌘⌥B", "dev-hide-dock", || true, move || devs.update(&n, |rt| rt.dock = false)))
}

/// A `file:` URL of a drop, as a path.
fn path_of_uri(uri: &str) -> PathBuf {
    let s = uri.strip_prefix("file://").unwrap_or(uri);
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&out).to_string())
}

fn tool(path: &'static str, tip: String, id: &'static str, enabled: bool, on: bool, go: impl Fn() + 'static) -> View {
    box_btn(26.0, 24.0, 5.0)
        .opacity(if enabled { 1.0 } else { 0.4 })
        .bg(rgb(if on { pal::ACCENT_SOFT.get() } else { pal::DOCK.get() }))
        .label(tip)
        .test_id(id)
        .on_press(move || {
            if enabled {
                go()
            }
        })
        .child(icon(path, 14.0).text_color(rgb(if on { pal::ACCENT.get() } else { pal::MUTED.get() })))
}

fn files_panel(w: Ws, name: String) -> View {
    // Asking before a Delete, and the name of a new folder: only while this panel shows.
    let confirm: Signal<Option<Vec<(String, bool)>>> = signal(None);
    let new_folder: Signal<Option<String>> = signal(None);
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("dev-files-panel")
        .child(toolbar(w, &name, confirm, new_folder))
        .child(path_row(w, &name))
        .child(new_folder_row(w, &name, new_folder))
        .child(ask_delete(w, &name, confirm))
        .child(list_box(w, &name))
        .child(done_note(w, &name))
        .child(selection(w, &name))
}

/// The icon-only toolbar: Upload, Download, New folder, Delete, Follow the Shell's folder, Refresh.
fn toolbar(w: Ws, name: &str, confirm: Signal<Option<Vec<(String, bool)>>>, new_folder: Signal<Option<String>>) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    dynamic(move || {
        let rt = devs.rt_of(&n);
        let picks = picked(&rt);
        let names: Vec<String> = picks.iter().map(|p| p.rsplit('/').next().unwrap_or(p).to_string()).collect();
        let (a, b, c, d) = (n.clone(), n.clone(), n.clone(), n.clone());
        let dir = rt.dir.clone();
        let picks2 = picks.clone();
        view()
            .h(px(34.0))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .px(px(8.0))
            .border_b(px(1.0))
            .border_color(rgb(pal::CELL_LINE.get()))
            .child(tool(tic::UPLOAD, format!("Upload files from this computer to {dir} — or drop them on the list"), "dev-upload", true, false, move || {
                let n = a.clone();
                w.root.run(|| {
                    spawn(async move {
                        let dialog = nsh_core::file_dialog::OpenDialog::files().multiple(true).title("Upload to the Device").button_label("Upload");
                        if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                            super::upload(w, &n, paths);
                        }
                    })
                });
            }))
            .child(tool(
                tic::DOWNLOAD,
                if names.is_empty() { "Tick files to download them".to_string() } else { format!("Download {} to ~/Downloads", names.join(", ")) },
                "dev-download",
                !picks.is_empty(),
                false,
                move || super::download(w, &b, picks.clone()),
            ))
            .child(tool(tic::NEW_FOLDER, "New folder".to_string(), "dev-mkdir", true, false, move || new_folder.set(Some(String::new()))))
            .child(tool(
                tic::DELETE,
                if names.is_empty() { "Tick files to delete them".to_string() } else { format!("Delete {} ticked — asks first", names.len()) },
                "dev-delete",
                !picks2.is_empty(),
                false,
                move || confirm.set(Some(picks2.iter().map(|p| (p.clone(), false)).collect())),
            ))
            .child(spacer())
            .child(tool(
                tic::FOLLOW_CWD,
                if rt.follow_cwd { "Files follows the Shell’s folder — click to stop".to_string() } else { "Make Files follow the Shell’s folder".to_string() },
                "dev-follow-cwd",
                true,
                rt.follow_cwd,
                move || {
                    devs.update(&c, |rt| rt.follow_cwd = !rt.follow_cwd);
                    super::sync_cwd(w, &c, true);
                },
            ))
            .child(tool(tic::REFRESH, "Refresh".to_string(), "dev-refresh", true, false, move || super::list(w, &d, &devs.rt_of(&d).path)))
    })
}

/// The path: a folder lists it, a file ticks it, a glob picks what it matches.
fn path_row(w: Ws, name: &str) -> View {
    let devs = w.dev;
    let n = name.to_string();
    let path_sig = signal(devs.rt_of(&n).path);
    let n2 = n.clone();
    // Files moves by itself (a folder clicked, the Shell's folder): the field follows.
    let follow_path = computed(move || devs.rt_of(&n2).path);
    effect(move || {
        let p = follow_path.get();
        if path_sig.get_untracked() != p {
            path_sig.set(p);
        }
    });
    let (n3, n4, n5) = (n.clone(), n.clone(), n.clone());
    let up_dir = computed(move || devs.rt_of(&n5).dir);
    view()
        .flex_none()
        .px(px(8.0))
        .pt(px(6.0))
        .pb(px(4.0))
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(when(move || up_dir.get() != "/", move || {
                    let n = n3.clone();
                    tool(tic::UP, "Up one folder".to_string(), "dev-up", true, false, move || {
                        let dir = devs.rt_of(&n).dir;
                        let parent = device::dir_of(dir.trim_end_matches('/'));
                        super::list(w, &n, &parent);
                    })
                }))
                .child(
                    input()
                        .flex_1()
                        .h(px(26.0))
                        .px(px(8.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(rgb(pal::LINE.get()))
                        .bg(rgb(pal::BG.get()))
                        .font_family(MONO)
                        .text_size(px(11.5))
                        .placeholder("/var/log/…")
                        .label("Type a folder to go there, a file to tick it, or a glob such as /var/log/api/*.log")
                        .value(path_sig)
                        .on_focus({
                            let n = n.clone();
                            move || super::set_path_focus(&n, true)
                        })
                        .on_blur({
                            let n = n.clone();
                            move || super::set_path_focus(&n, false)
                        })
                        .on_change(move |s: &str| {
                            // Only edits made while the field has focus count: the
                            // Terminal's hidden input can report stray edits to it.
                            if !super::path_focus(&n4) {
                                return;
                            }
                            path_sig.set(s.to_string());
                            let rt = devs.rt_of(&n4);
                            let dir = device::dir_of(s);
                            if dir != rt.dir && (s.ends_with('/') || device::is_glob(s)) {
                                super::list(w, &n4, s);
                            } else {
                                devs.update(&n4, |rt| rt.path = s.to_string());
                            }
                        })
                        .on_submit({
                            let n = n.clone();
                            move |s: &str| super::list(w, &n, s)
                        })
                        .test_id("dev-path"),
                ),
        )
        .child(when(move || device::is_glob(&path_sig.get()), || {
            text("A glob: every file of the folder it matches is picked.").font_family(SANS).text_size(px(11.0)).text_color(rgb(pal::HINT.get())).test_id("dev-glob-hint")
        }))
}

/// A new folder's name; Enter makes it.
fn new_folder_row(w: Ws, name: &str, new_folder: Signal<Option<String>>) -> impl IntoElement {
    let n = name.to_string();
    when(move || new_folder.get().is_some(), move || {
        let text_sig = signal(String::new());
        let n = n.clone();
        view().flex_none().flex_row().gap(px(6.0)).px(px(8.0)).pb(px(6.0)).child(
            input()
                .flex_1()
                .h(px(26.0))
                .px(px(8.0))
                .rounded(px(5.0))
                .border_1()
                .border_color(rgb(pal::ACCENT_BORDER.get()))
                .font_family(MONO)
                .text_size(px(11.5))
                .placeholder("Name of the new folder")
                .value(text_sig)
                .on_change(move |s: &str| text_sig.set(s.to_string()))
                .on_submit(move |s: &str| {
                    new_folder.set(None);
                    if !s.trim().is_empty() {
                        super::mkdir(w, &n, s);
                    }
                })
                .test_id("dev-mkdir-name"),
        )
        .child(super::tab::button("Cancel", "dev-mkdir-cancel", false, move || new_folder.set(None)))
    })
}

/// Delete asks first.
fn ask_delete(w: Ws, name: &str, confirm: Signal<Option<Vec<(String, bool)>>>) -> impl IntoElement {
    let n = name.to_string();
    when(move || confirm.get().is_some(), move || {
        let items = confirm.get().unwrap_or_default();
        let what: Vec<String> = items.iter().map(|(p, _)| p.rsplit('/').next().unwrap_or(p).to_string()).collect();
        let n = n.clone();
        view()
            .flex_none()
            .mx(px(8.0))
            .mb(px(6.0))
            .p(px(8.0))
            .gap(px(6.0))
            .rounded(px(6.0))
            .bg(rgb(pal::ERROR_SOFT.get()))
            .test_id("dev-delete-ask")
            .child(ui(format!("Delete {} from {n}? It cannot be undone.", what.join(", "))).text_size(px(12.0)).text_color(rgb(pal::ERROR.get())).whitespace_normal())
            .child(
                view()
                    .flex_row()
                    .gap(px(6.0))
                    .child(super::tab::button("Delete", "dev-delete-go", true, move || {
                        if let Some(v) = confirm.get_untracked() {
                            super::delete(w, &n, v);
                        }
                        confirm.set(None);
                    }))
                    .child(super::tab::button("Cancel", "dev-delete-cancel", false, move || confirm.set(None))),
            )
    })
}

/// What Follow / Open a copy did.
fn done_note(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    dynamic(move || {
        let rt = devs.rt_of(&n);
        if rt.done.is_empty() {
            return view();
        }
        view()
            .flex_none()
            .flex_row()
            .gap(px(8.0))
            .mx(px(8.0))
            .mb(px(6.0))
            .px(px(10.0))
            .py(px(7.0))
            .rounded(px(6.0))
            .bg(rgb(pal::OK_SOFT.get()))
            .test_id("dev-done")
            .child(dot(pal::OK_DOT.get(), 7.0).mt(px(4.0)))
            .child(text(rt.done).flex_1().font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::OK_TEXT.get())))
            .child(match w.loaded().into_iter().find(|s| rt.done_space.map_or(s.id >= rt.done_from, |id| s.id == id)) {
                Some(sp) => view()
                    .px(px(8.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(pal::OK_SOFT_HOVER.get())))
                    .test_id("dev-done-open")
                    .on_press(move || w.activate(Some(sp.clone())))
                    .child(ui("Open Log Space").text_size(px(12.0)).font_weight(FontWeight(600)).text_color(rgb(pal::OK_TEXT.get()))),
                None => view(),
            })
    })
}

/// Only once something is ticked (or a glob matches): what will be read, Open a copy, Follow.
fn selection(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    dynamic(move || {
        let rt = devs.rt_of(&n);
        let picks = picked(&rt);
        if picks.is_empty() {
            return view();
        }
        let names: Vec<String> = picks.iter().map(|p| p.rsplit('/').next().unwrap_or(p).to_string()).collect();
        let what = if device::is_glob(&rt.path) {
            format!("{} in {} — {} now", &rt.path[rt.dir.len()..], rt.dir, plural(picks.len(), "file"))
        } else {
            format!("{} to read: {}", names.len(), names.join(", "))
        };
        let live = rt.conn == Conn::On;
        let (a, b) = (n.clone(), n.clone());
        let (p1, p2) = (picks.clone(), picks);
        view()
            .flex_none()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(8.0))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE.get()))
            .bg(rgb(pal::BG.get()))
            .test_id("dev-selection")
            .child(ui(what).truncate().text_size(px(12.0)).text_color(rgb(pal::FG.get())).test_id("dev-selection-text"))
            .child(
                view()
                    .flex_row()
                    .gap(px(6.0))
                    .opacity(if live { 1.0 } else { 0.45 })
                    .child(spacer())
                    .child(super::tab::button("Open a copy", "dev-copy", false, move || {
                        if live {
                            super::open_files(w, &a, p1.clone(), false)
                        }
                    }))
                    .child(super::tab::button("Follow", "dev-follow", true, move || {
                        if live {
                            super::open_files(w, &b, p2.clone(), true)
                        }
                    })),
            )
    })
}

/// The list: a header, then a row per file (or why there is none).
fn listing(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    dynamic(move || {
        let rt = devs.rt_of(&n);
        let mut v = view().pb(px(6.0)).test_id("dev-files");
        v = v.child(
            view()
                .h(px(24.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .pl(px(32.0))
                .pr(px(34.0))
                .child(cap("Name").flex_1())
                .child(cap("Size").w(px(56.0)).flex_none().text_right())
                .child(cap("Modified").w(px(56.0)).flex_none().text_right()),
        );
        match &rt.entries {
            None => v = v.child(text("Listing…").font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::FAINT.get())).px(px(12.0)).py(px(6.0))),
            Some(Err(e)) => v = v.child(text(format!("Could not list {}: {e}", rt.dir)).font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::ERROR.get())).px(px(12.0)).py(px(6.0)).test_id("dev-list-error")),
            Some(Ok(entries)) => {
                if entries.is_empty() {
                    v = v.child(text("This folder is empty.").font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::FAINT.get())).px(px(12.0)).py(px(6.0)));
                }
                let picks = picked(&rt);
                let glob = device::is_glob(&rt.path);
                for e in entries {
                    v = v.child(file_row(w, &n, &rt, e, &picks, glob));
                }
            }
        }
        v
    })
}

/// The list in its scroll; files dragged over it: drop them to upload here.
fn list_box(w: Ws, name: &str) -> View {
    let devs = w.dev;
    let list = listing(w, name);
    let (n, nd) = (name.to_string(), name.to_string());
    let drop_note = when(move || devs.rt_of(&nd).dropping, {
        let n = name.to_string();
        move || {
            let dir = devs.rt_of(&n).dir;
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .m(px(6.0))
                .rounded(px(8.0))
                .border_2()
                .border_color(rgb(pal::ACCENT.get()))
                .bg(rgba((pal::ACCENT_SOFT.get() << 8) | 0xE6))
                .items_center()
                .justify_center()
                .test_id("dev-drop")
                .child(ui("Drop to upload").font_weight(FontWeight(600)).text_color(rgb(pal::ACCENT.get())))
                .child(mono(format!("→ {n}:{dir}")).text_size(px(11.5)).text_color(rgb(pal::ACCENT.get())))
        }
    });
    let (na, nb, nc) = (n.clone(), n.clone(), n.clone());
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .on_file_drag_enter(move |_: &FileDragEvent| devs.update(&na, |rt| rt.dropping = true))
        .on_file_drag_leave(move |_: &()| devs.update(&nb, |rt| rt.dropping = false))
        .on_file_drop(move |e: &FileDropEvent| {
            let paths: Vec<PathBuf> = e.uris.iter().map(|u| path_of_uri(u)).collect();
            super::upload(w, &nc, paths);
        })
        .test_id("dev-drop-target")
        .child(scroll().flex_1().min_h(px(0.0)).child(list))
        .child(drop_note)
}

fn file_row(w: Ws, name: &str, rt: &Rt, e: &FileEntry, picks: &[String], glob: bool) -> View {
    let devs = w.dev;
    let full = format!("{}{}", rt.dir, e.name);
    let on = !e.is_dir && picks.contains(&full);
    let dimmed = glob && !e.is_dir && !on;
    let archive = [".gz", ".zst", ".xz", ".bz2", ".zip", ".tar"].iter().any(|x| e.name.ends_with(x));
    let size = if e.is_dir { String::new() } else { format_bytes(e.size) };
    let at = e.modified.and_then(|s| chrono::DateTime::from_timestamp(s as i64, 0)).map(|t| t.with_timezone(&chrono::Local));
    let modified = at.map(|t| modified_label(t, chrono::Local::now())).unwrap_or_default();
    let modified_full = at.map(|t| t.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
    let menu_open = rt.menu.as_deref() == Some(full.as_str());
    let more = element_ref();
    let (n1, n2) = (name.to_string(), name.to_string());
    let (f1, f2) = (full.clone(), full.clone());
    let is_dir = e.is_dir;
    let mut row = row_btn()
        .h(px(26.0))
        .gap(px(6.0))
        .pl(px(10.0))
        .pr(px(6.0))
        .bg(rgb(if on { pal::ACCENT_WASH.get() } else { pal::DOCK.get() }))
        .opacity(if dimmed { 0.45 } else { 1.0 })
        .label(if e.is_dir { format!("Open {full}") } else if archive { "Archive: opens as a copy".to_string() } else { "Tick to read it".to_string() })
        .test_id(&format!("dev-file-{}", e.name))
        .on_press(move || {
            if is_dir {
                super::list(w, &n1, &format!("{f1}/"));
            } else {
                devs.update(&n1, |rt| {
                    if let Some(i) = rt.ticks.iter().position(|t| t == &f1) {
                        rt.ticks.remove(i);
                    } else {
                        rt.ticks.push(f1.clone());
                    }
                    rt.done.clear();
                });
            }
        })
        .child(checkbox(on, 14.0, pal::ACCENT.get(), ic::CHECK).opacity(if e.is_dir { 0.0 } else { 1.0 }))
        .child(icon(if e.is_dir { ic::FOLDER } else { ic::FILE }, 14.0).text_color(rgb(if e.is_dir { pal::MUTED.get() } else { pal::FG2.get() })))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                // A long name is cut with …, never into the Size column.
                .child(mono(if e.is_dir { format!("{}/", e.name) } else { e.name.clone() }).flex_shrink(1.0).min_w(px(0.0)).truncate().text_color(rgb(pal::FG.get()))),
        )
        .child(mono(size).w(px(56.0)).flex_none().text_right().text_size(px(11.0)).text_color(rgb(pal::FAINT.get())))
        .child(ui(modified).w(px(56.0)).flex_none().text_right().text_size(px(11.0)).text_color(rgb(pal::FAINT.get())).tooltip(crate::start::tip(modified_full)))
        .child(
            view()
                .w(px(22.0))
                .h(px(20.0))
                .rounded(px(4.0))
                .items_center()
                .justify_center()
                .element_ref(&more)
                .bg(rgb(if menu_open { pal::ACCENT_SOFT.get() } else { pal::DOCK.get() }))
                .hover_bg()
                .label(format!("More for {}", e.name))
                .test_id(&format!("dev-more-{}", e.name))
                .on_press(move || devs.update(&n2, |rt| rt.menu = if rt.menu.as_deref() == Some(f2.as_str()) { None } else { Some(f2.clone()) }))
                .child(ui("⋯").text_color(rgb(pal::MUTED.get()))),
        );
    if menu_open {
        // It floats under the ⋯, over the rows below: nothing moves. Beside
        // the row, not in it, so its presses do not reach the row's.
        let (na, nb) = (name.to_string(), name.to_string());
        row = view().child(row).child(
            overlay()
                .anchor(&more)
                .placement(Placement::Bottom)
                .align(Align::End)
                .offset(Points(4.0))
                .on_press_outside(move |_: &Point<Points>| devs.update(&na, |rt| rt.menu = None))
                .on_cancel(move || devs.update(&nb, |rt| rt.menu = None))
                .child(row_menu(w, name, &full, e.is_dir, archive)),
        );
    }
    row
}

/// The ⋯ menu of a file or folder.
/// When a file was changed, in the Mac's own time: the hour today, the
/// day this year ("Dec 11"), else the month and year ("Mar 2025").
fn modified_label<Tz: chrono::TimeZone>(at: chrono::DateTime<Tz>, now: chrono::DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    use chrono::Datelike;
    if at.date_naive() == now.date_naive() {
        at.format("%H:%M").to_string()
    } else if at.year() == now.year() {
        at.format("%b %-d").to_string()
    } else {
        at.format("%b %Y").to_string()
    }
}

fn row_menu(w: Ws, name: &str, full: &str, is_dir: bool, archive: bool) -> View {
    let devs = w.dev;
    let item = |label: &str, key: &str, danger: bool, enabled: bool, id: &str, go: Box<dyn Fn()>| {
        let n = name.to_string();
        row_btn()
            .h(px(26.0))
            .gap(px(8.0))
            .px(px(10.0))
            .opacity(if enabled { 1.0 } else { 0.4 })
            .test_id(id)
            .on_press(move || {
                devs.update(&n, |rt| rt.menu = None);
                if enabled {
                    go()
                }
            })
            .child(ui(label.to_string()).flex_1().text_color(rgb(if danger { pal::ERROR.get() } else { pal::FG.get() })))
            .child(mono(key.to_string()).text_size(px(11.0)).text_color(rgb(pal::FAINT.get())))
    };
    let sep = || view().h(px(1.0)).mx(px(6.0)).my(px(3.0)).bg(rgb(pal::LINE_SOFT.get()));
    let n = name.to_string();
    let f = full.to_string();
    let mut m = view().w(px(230.0)).py(px(4.0)).rounded(px(7.0)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::BG.get())).test_id("dev-row-menu");
    if is_dir {
        let (a, b, c, d) = (n.clone(), n.clone(), n.clone(), n.clone());
        let (fa, fb, fc, fd) = (f.clone(), f.clone(), f.clone(), f.clone());
        m = m
            .child(item("Open", "", false, true, "dev-m-open", Box::new(move || super::list(w, &a, &format!("{fa}/")))))
            .child(item("Upload here…", "", false, true, "dev-m-upload", Box::new(move || {
                let (n, dir) = (b.clone(), format!("{fb}/"));
                w.root.run(|| {
                    spawn(async move {
                        let dialog = nsh_core::file_dialog::OpenDialog::files().multiple(true).title("Upload to the Device").button_label("Upload");
                        if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                            super::list(w, &n, &dir);
                            super::upload(w, &n, paths);
                        }
                    })
                });
            })))
            .child(sep())
            .child(item("Pick every log in it", "*.log", false, true, "dev-m-glob", Box::new(move || super::list(w, &c, &format!("{fc}/*.log")))))
            .child(sep())
            .child(item("Copy path", "", false, true, "dev-m-copy-path", Box::new(move || {
                let _ = set_clipboard(fd.clone());
            })))
            .child(item("Delete…", "", true, true, "dev-m-delete", Box::new(move || super::delete(w, &d, vec![(f.clone(), true)]))));
    } else {
        let (a, b, c, d) = (n.clone(), n.clone(), n.clone(), n.clone());
        let (fa, fb, fc, fd) = (f.clone(), f.clone(), f.clone(), f.clone());
        m = m
            .child(item("Follow in a Log Space", if archive { "archive" } else { "" }, false, !archive, "dev-m-follow", Box::new(move || super::open_files(w, &a, vec![fa.clone()], true))))
            .child(item("Open a copy", "", false, true, "dev-m-copy", Box::new(move || super::open_files(w, &b, vec![fb.clone()], false))))
            .child(sep())
            .child(item("Download", "~/Downloads", false, true, "dev-m-download", Box::new(move || super::download(w, &c, vec![fc.clone()]))))
            .child(item("Copy path", "", false, true, "dev-m-copy-path", Box::new(move || {
                let _ = set_clipboard(fd.clone());
            })))
            .child(sep())
            .child(item("Delete…", "", true, true, "dev-m-delete", Box::new(move || super::delete(w, &d, vec![(f.clone(), false)]))));
    }
    m
}

fn transfers_panel(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    view().flex_1().child(dynamic(move || {
        let rt = devs.rt_of(&n);
        let done = rt.transfers.iter().filter(|t| t.finished).count();
        let running = rt.transfers.len() - done;
        let n2 = n.clone();
        let mut v = view()
            .child(
                view()
                    .h(px(32.0))
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .pl(px(12.0))
                    .pr(px(8.0))
                    .border_b(px(1.0))
                    .border_color(rgb(pal::CELL_LINE.get()))
                    .child(ui("Transfers").text_size(px(12.0)).font_weight(FontWeight(600)).text_color(rgb(pal::FG.get())))
                    .child(ui(format!("{running} running · {done} done")).flex_1().text_size(px(11.5)).text_color(rgb(pal::FAINT.get())).test_id("dev-xsum"))
                    .child(if done > 0 {
                        pressable()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .test_id("dev-xclear")
                            .on_press(move || devs.update(&n2, |rt| rt.transfers.retain(|t| !t.finished)))
                            .child(ui("Clear finished").text_size(px(11.5)).text_color(rgb(pal::ACCENT.get())))
                    } else {
                        view()
                    }),
            )
            .test_id("dev-transfers");
        if rt.transfers.is_empty() {
            return v.child(text("No transfers yet. Upload, download or drop files in Files.").font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::FAINT.get())).p(px(12.0)));
        }
        for t in rt.transfers {
            let pct = t.pct();
            let state = match (&t.error, t.finished) {
                (Some(e), _) => format!("Failed: {e}"),
                (None, true) => (if t.up { "Uploaded" } else { "Saved" }).to_string(),
                (None, false) if t.done == 0 => "Waiting".to_string(),
                (None, false) => match t.speed(super::now_ms()) {
                    Some(b) => format!("{pct}% · {} · {}/s", format_bytes(t.done), format_bytes(b)),
                    None => format!("{pct}% · {}", format_bytes(t.done)),
                },
            };
            // A finished download: Show in Finder.
            let reveal = t.saved.clone().map(|p| {
                pressable()
                    .px(px(6.0))
                    .rounded(px(4.0))
                    .test_id(&format!("dev-x-reveal-{}", t.id))
                    .on_press(move || {
                        let p = p.clone();
                        w.root.run(|| spawn(async move {
                            if let Err(e) = nsh_core::element::reveal_path(p).await {
                                w.say(format!("Could not show it: {e}"));
                            }
                        }));
                    })
                    .child(ui("Show in Finder").text_size(px(11.0)).text_color(rgb(pal::ACCENT.get())))
            });
            let bar = if t.error.is_some() { pal::ERROR.get() } else if t.finished { pal::OK_DOT.get() } else { pal::ACCENT.get() };
            v = v.child(
                view()
                    .px(px(12.0))
                    .py(px(8.0))
                    .gap(px(5.0))
                    .border_b(px(1.0))
                    .border_color(rgb(pal::LINE_SOFT.get()))
                    .test_id(&format!("dev-x-{}", t.id))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(ui(if t.up { "↑" } else { "↓" }).text_color(rgb(if t.up { pal::ACCENT.get() } else { pal::OK_TEXT.get() })))
                            .child(mono(t.what.clone()).flex_1().truncate().text_size(px(11.5)).text_color(rgb(pal::FG.get())).label(t.what.clone())),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(view().flex_1().h(px(4.0)).rounded(px(2.0)).bg(rgb(pal::LINE.get())).child(view().h(px(4.0)).rounded(px(2.0)).w(percentage(pct as f32 / 100.0)).bg(rgb(bar))))
                            .child(ui(state).text_size(px(11.0)).text_color(rgb(if t.error.is_some() { pal::ERROR.get() } else { pal::HINT.get() })))
                            .child(reveal.unwrap_or_else(view)),
                    ),
            );
        }
        v
    }))
}

#[cfg(test)]
mod tests {
    use super::modified_label;
    use chrono::{FixedOffset, TimeZone};

    #[test]
    fn modified_reads_as_the_hour_the_day_or_the_month() {
        let tz = FixedOffset::east_opt(7 * 3600).unwrap();
        let now = tz.with_ymd_and_hms(2026, 12, 12, 9, 30, 0).unwrap();
        assert_eq!(modified_label(tz.with_ymd_and_hms(2026, 12, 12, 0, 5, 0).unwrap(), now), "00:05");
        assert_eq!(modified_label(tz.with_ymd_and_hms(2026, 12, 11, 23, 48, 0).unwrap(), now), "Dec 11");
        assert_eq!(modified_label(tz.with_ymd_and_hms(2025, 3, 4, 8, 0, 0).unwrap(), now), "Mar 2025");
    }
}
