//! The Device tab's right dock, like the log tab's: full height, one panel
//! at a time (Files, Transfers), picked in its footer (Files ⌘⌥1, Transfers
//! ⌘⌥2 with a dot while one runs, hide ⌘⌥B).
//!
//! Files: an icon-only toolbar (Upload, Download, New folder, Delete,
//! Follow the Shell's folder, Refresh), the path (a folder, a file or a
//! glob; what a glob does is said only while one is typed), the list with
//! a ⋯ menu per file, files dropped on it upload, and once something is
//! ticked: Open a copy and Follow.

use super::{Conn, DPanel, Devs, Rt, View as DView, picked};
use crate::device::{self, FileEntry};
use log_core::units::format_bytes;
use crate::kit::*;
use crate::state::*;
use nsh_core::element::{input, overlay};
use nsh_core::keymap::When;
use nsh_core::overlay::{Align, Placement};
use nsh_core::prelude::*;

/// The tab's "transfers running" dot, a notch smaller than the status `size::DOT`.
const XFER_DOT: f32 = 6.0;
/// The header's Name starts where a row's name does (checkbox and icon before it) and ends where the row's menu button begins.
const NAME_INSET: f32 = 32.0;
const TAIL_INSET: f32 = 34.0;
/// The Size and Modified columns: wide enough for "Dec 13, 2026" and "1023.9 KB".
const META_COL_W: f32 = 56.0;
/// Width of the row menu: its longest item, "Open a copy and follow", with padding.
const ROW_MENU_W: f32 = 230.0;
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

/// The dock, whenever it is on and the Shell side of the tab shows: it does
/// not come and go with the connection, so the Shell keeps its width
/// (ticket 23, row 4). Until the Device is connected, Files says so.
pub fn right_dock(w: Ws, name: String) -> impl IntoElement {
    let devs = w.dev;
    let n = name.clone();
    let shows = computed(move || devs.rt_with(&n, |rt| rt.dock && rt.view == DView::Shell) && devs.get(&n).is_some_and(|d| d.supported() && d.kind.has_files()));
    when(move || shows.get(), move || {
        let n = name.clone();
        let panel = computed(move || devs.rt_with(&n, |rt| (rt.panel, matches!(rt.conn, Conn::On | Conn::Lost))));
        let n = name.clone();
        let body = dynamic(move || match panel.get() {
            // Built untracked: what the panel reads while it is built must not
            // build it again.
            (DPanel::Files, true) => untracked(|| files_panel(w, n.clone())),
            (DPanel::Files, false) => not_connected(&n),
            (DPanel::Transfers, _) => untracked(|| transfers_panel(w, n.clone())),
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

/// Files before the Device is connected: what it will show.
fn not_connected(name: &str) -> View {
    view()
        .flex_1()
        .test_id("dev-files-wait")
        .child(text(format!("Files show once {name} is connected.")).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).p(px(sp::XL)))
}

fn footer(w: Ws, name: String) -> View {
    let devs = w.dev;
    let btn = |p: DPanel, path: &'static str, tip: String, id: &'static str| {
        let (n, n2, n3) = (name.clone(), name.clone(), name.clone());
        let on = move || devs.rt_with(&n, |rt| rt.panel) == p;
        let on2 = on.clone();
        box_btn(size::ROW_H, size::BTN_SM, radius::MD)
            .relative()
            .label(tip)
            .test_id(id)
            .on_press(move || devs.update(&n2, |rt| rt.panel = p))
            .child(icon(path, size::ICON).text_color(move || rgb(if on2() { pal::ACCENT.get() } else { pal::MUTED.get() })))
            .child(when(move || p == DPanel::Transfers && devs.rt_with(&n3, |rt| rt.running()) > 0, || view().absolute().top(px(sp::XXS)).right(px(sp::TINY)).w(px(XFER_DOT)).h(px(XFER_DOT)).rounded(px(radius::FULL)).bg(rgb(pal::ACCENT.get())).test_id("dev-xdot")))
    };
    let n = name.clone();
    view()
        .h(px(size::SMALL_BAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::XXS))
        .px(px(sp::SM))
        .bg(rgb(pal::CHROME.get()))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("device-dock-footer")
        .child(btn(DPanel::Files, ic::FOLDER, format!("Files  {}", crate::palette_ui::key_label("mod+alt+1")), "dev-panel-files"))
        .child(btn(DPanel::Transfers, tic::TRANSFERS, format!("Transfers  {}", crate::palette_ui::key_label("mod+alt+2")), "dev-panel-transfers"))
        .child(spacer())
        .child(bar_btn(ic::RIGHT_DOCK, format!("Hide the right dock  {}", crate::palette_ui::key_label("mod+alt+b")), "dev-hide-dock", || true, move || devs.update(&n, |rt| rt.dock = false)))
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
    box_btn(size::ROW_H, size::BTN, radius::MD)
        .opacity(if enabled { 1.0 } else { alpha::MUTED })
        .bg(rgb(if on { pal::ACCENT_SOFT.get() } else { pal::DOCK.get() }))
        .label(tip)
        .test_id(id)
        .on_press(move || {
            if enabled {
                go()
            }
        })
        .child(icon(path, size::ICON).text_color(rgb(if on { pal::ACCENT.get() } else { pal::MUTED.get() })))
}

/// What Files shows of one Device: its connection, path, folder, list,
/// ticks, open ⋯ menu and Follow. The rest of `Rt` is left at its default,
/// so a transfer's progress, or another Device, does not make the toolbar,
/// the list and the selection again: `rt` is one signal for every Device,
/// set on each progress chunk.
fn files_of(devs: Devs, name: &str) -> Memo<Rt> {
    let n = name.to_string();
    computed(move || {
        // Read by field: no clone of the whole `Rt` (transfers, steps) per progress chunk. The path
        // counts only as a glob (it decides what a glob picks): typing a folder in the path field,
        // which writes `rt.path` per keystroke, does not make the list again.
        devs.rt_with(&n, |rt| Rt {
            conn: rt.conn,
            path: if device::is_glob(&rt.path) { rt.path.clone() } else { String::new() },
            dir: rt.dir.clone(),
            entries: rt.entries.clone(),
            ticks: rt.ticks.clone(),
            menu: rt.menu.clone(),
            follow_cwd: rt.follow_cwd,
            ..Rt::default()
        })
    })
}

fn files_panel(w: Ws, name: String) -> View {
    // Asking before a Delete, and the name of a new folder: only while this panel shows.
    let confirm: Signal<Option<Vec<(String, bool)>>> = signal(None);
    let new_folder: Signal<Option<String>> = signal(None);
    let files = files_of(w.dev, &name);
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("dev-files-panel")
        .child(toolbar(w, &name, files, confirm, new_folder))
        .child(path_row(w, &name))
        .child(new_folder_row(w, &name, new_folder))
        .child(rename_row(w, &name))
        .child(ask_delete(w, &name, confirm))
        .child(list_box(w, &name, files))
        .child(selection(w, &name, files))
}

/// The icon-only toolbar: Upload, Download, New folder, Delete, Follow the Shell's folder, Refresh.
fn toolbar(w: Ws, name: &str, files: Memo<Rt>, confirm: Signal<Option<Vec<(String, bool)>>>, new_folder: Signal<Option<String>>) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    dynamic(move || {
        let rt = files.get();
        let picks = picked(&rt);
        let names: Vec<String> = picks.iter().map(|p| p.rsplit('/').next().unwrap_or(p).to_string()).collect();
        let (a, b, c, d) = (n.clone(), n.clone(), n.clone(), n.clone());
        let dir = rt.dir.clone();
        let picks2 = picks.clone();
        view()
            .h(px(size::TITLE_BAR_H))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(sp::XXS))
            .px(px(sp::MD))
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
            .child(tool(tic::REFRESH, "Refresh".to_string(), "dev-refresh", true, false, move || super::list(w, &d, &devs.rt_with(&d, |rt| rt.path.clone()))))
    })
}

/// The path: a folder lists it, a file ticks it, a glob picks what it matches.
fn path_row(w: Ws, name: &str) -> View {
    let devs = w.dev;
    let n = name.to_string();
    let path_sig = signal(devs.rt_with(&n, |rt| rt.path.clone()));
    let n2 = n.clone();
    // Files moves by itself (a folder clicked, the Shell's folder): the field follows.
    let follow_path = computed(move || devs.rt_with(&n2, |rt| rt.path.clone()));
    effect(move || {
        let p = follow_path.get();
        if path_sig.get_untracked() != p {
            path_sig.set(p);
        }
    });
    let (n3, n4, n5) = (n.clone(), n.clone(), n.clone());
    let up_dir = computed(move || devs.rt_with(&n5, |rt| rt.dir.clone()));
    view()
        .flex_none()
        .px(px(sp::MD))
        .pt(px(sp::SM))
        .pb(px(sp::XS))
        .gap(px(sp::XS))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::XS))
                // Kept at `/`, disabled: the path field does not move (ticket 23, row 8).
                .child(dynamic(move || {
                    let n = n3.clone();
                    let up = up_dir.get() != "/";
                    tool(tic::UP, if up { "Up one folder".to_string() } else { "At the top folder".to_string() }, "dev-up", up, false, move || {
                        let dir = devs.rt_with(&n, |rt| rt.dir.clone());
                        let parent = device::dir_of(dir.trim_end_matches('/'));
                        super::list(w, &n, &parent);
                    })
                }))
                .child(
                    input()
                        .flex_1()
                        .h(px(size::ROW_H))
                        .px(px(sp::MD))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(rgb(pal::LINE.get()))
                        .bg(rgb(pal::BG.get()))
                        .font_family(MONO)
                        .text_size(px(font::SM))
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
                            let cur = devs.rt_with(&n4, |rt| rt.dir.clone());
                            let dir = device::dir_of(s);
                            if dir != cur && (s.ends_with('/') || device::is_glob(s)) {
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
        // One line, always there: what the field does, or what a glob does
        // while one is typed. The list does not move as the user types (ticket 23, row 9).
        .child(dynamic(move || {
            let line = |s: &'static str| ui(s).truncate().text_size(px(font::CAP)).text_color(rgb(pal::HINT.get()));
            if device::is_glob(&path_sig.get()) {
                line("A glob: every file of the folder it matches is picked.").test_id("dev-glob-hint")
            } else {
                line("A folder lists it, a file ticks it, a glob picks what it matches.").test_id("dev-path-hint")
            }
        }))
}

/// A new folder's name; Enter makes it.
fn new_folder_row(w: Ws, name: &str, new_folder: Signal<Option<String>>) -> impl IntoElement {
    let n = name.to_string();
    when(move || new_folder.get().is_some(), move || {
        let text_sig = signal(String::new());
        let n = n.clone();
        view().flex_none().flex_row().gap(px(sp::SM)).px(px(sp::MD)).pb(px(sp::SM)).child(
            input()
                .flex_1()
                .h(px(size::ROW_H))
                .px(px(sp::MD))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(rgb(pal::ACCENT_BORDER.get()))
                .font_family(MONO)
                .text_size(px(font::SM))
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

/// The new name of a file or folder (Rename… in its ⋯ menu), the old one
/// in the field to start with: Enter renames, Esc or Cancel leaves it as it
/// was. A name already there is refused: the note says so.
fn rename_row(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    let renaming = computed(move || devs.rt_of(&n).rename);
    let n = name.to_string();
    dynamic(move || {
        let Some(from) = renaming.get() else { return view() };
        let n = n.clone();
        let cancel = {
            let n = n.clone();
            move || devs.update(&n, |rt| rt.rename = None)
        };
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, {
            let cancel = cancel.clone();
            move |_| cancel()
        });
        let old = from.trim_end_matches('/').rsplit('/').next().unwrap_or(&from).to_string();
        let text_sig = signal(old.clone());
        view()
            .flex_none()
            .flex_row()
            .gap(px(sp::SM))
            .px(px(sp::MD))
            .pb(px(sp::SM))
            .test_id("dev-rename")
            .child(
                input()
                    .flex_1()
                    .h(px(size::ROW_H))
                    .px(px(sp::MD))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(rgb(pal::ACCENT_BORDER.get()))
                    .font_family(MONO)
                    .text_size(px(font::SM))
                    .placeholder("New name")
                    .label(format!("New name for {old}: Enter renames, Esc cancels"))
                    .value(text_sig)
                    .auto_focus(true)
                    .select_text_on_focus(true)
                    .on_change(move |s: &str| text_sig.set(s.to_string()))
                    .on_submit(move |s: &str| {
                        devs.update(&n, |rt| rt.rename = None);
                        super::rename(w, &n, &from, s);
                    })
                    .test_id("dev-rename-name"),
            )
            .child(super::tab::button("Cancel", "dev-rename-cancel", false, cancel))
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
            .mx(px(sp::MD))
            .mb(px(sp::SM))
            .p(px(sp::MD))
            .gap(px(sp::SM))
            .rounded(px(radius::MD))
            .bg(rgb(pal::ERROR_SOFT.get()))
            .test_id("dev-delete-ask")
            .child(ui(format!("Delete {} from {n}? It cannot be undone.", what.join(", "))).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).whitespace_normal())
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::SM))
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

/// What will be read, Open a copy, Follow. Always there, so a row ticked
/// near the foot does not go under it (ticket 23, row 6): with nothing
/// ticked it says how to pick and its buttons are off.
fn selection(w: Ws, name: &str, files: Memo<Rt>) -> impl IntoElement {
    let n = name.to_string();
    dynamic(move || {
        let rt = files.get();
        let picks = picked(&rt);
        let names: Vec<String> = picks.iter().map(|p| p.rsplit('/').next().unwrap_or(p).to_string()).collect();
        let what = if picks.is_empty() {
            "Tick files, or type a glob, to read them".to_string()
        } else if device::is_glob(&rt.path) {
            format!("{} in {} — {} now", &rt.path[rt.dir.len()..], rt.dir, plural(picks.len(), "file"))
        } else {
            format!("{} to read: {}", names.len(), names.join(", "))
        };
        let live = rt.conn == Conn::On && !picks.is_empty();
        let (a, b) = (n.clone(), n.clone());
        let picks_shown = !picks.is_empty();
        let (p1, p2) = (picks.clone(), picks);
        view()
            .flex_none()
            .gap(px(sp::SM))
            .px(px(sp::LG))
            .py(px(sp::MD))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE.get()))
            .bg(rgb(pal::BG.get()))
            .test_id("dev-selection")
            .child(ui(what).truncate().text_size(px(font::MONO)).text_color(rgb(if picks_shown { pal::FG.get() } else { pal::FAINT.get() })).test_id("dev-selection-text"))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::SM))
                    .opacity(if live { 1.0 } else { alpha::DIM })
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
fn listing(w: Ws, name: &str, files: Memo<Rt>) -> impl IntoElement {
    let n = name.to_string();
    // The ⋯ the open menu hangs from: one for the list, made outside the
    // region, so the menu keeps its anchor when the list runs again.
    let more = element_ref();
    dynamic(move || {
        let rt = files.get();
        let mut v = view().pb(px(sp::SM)).test_id("dev-files");
        v = v.child(
            view()
                .h(px(size::BTN))
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                .pl(px(NAME_INSET))
                .pr(px(TAIL_INSET))
                .child(cap("Name").flex_1())
                .child(cap("Size").w(px(META_COL_W)).flex_none().text_right())
                .child(cap("Modified").w(px(META_COL_W)).flex_none().text_right()),
        );
        match &rt.entries {
            None => v = v.child(text("Listing…").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL)).py(px(sp::SM))),
            Some(Err(e)) => v = v.child(text(format!("Could not list {}: {e}", rt.dir)).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).px(px(sp::XL)).py(px(sp::SM)).test_id("dev-list-error")),
            Some(Ok(entries)) => {
                if entries.is_empty() {
                    v = v.child(text("This folder is empty.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL)).py(px(sp::SM)));
                }
                let picks = picked(&rt);
                let glob = device::is_glob(&rt.path);
                for e in entries {
                    v = v.child(file_row(w, &n, &rt, e, &picks, glob, &more));
                }
            }
        }
        v
    })
}

/// The list in its scroll; files dragged over it: drop them to upload here.
fn list_box(w: Ws, name: &str, files: Memo<Rt>) -> View {
    let devs = w.dev;
    let list = listing(w, name, files);
    let (n, nd) = (name.to_string(), name.to_string());
    let drop_note = when(move || devs.rt_with(&nd, |rt| rt.dropping), {
        let n = name.to_string();
        move || {
            let dir = devs.rt_with(&n, |rt| rt.dir.clone());
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .m(px(sp::SM))
                .rounded(px(radius::XL))
                .border_2()
                .border_color(rgb(pal::ACCENT.get()))
                .bg(rgba((pal::ACCENT_SOFT.get() << 8) | 0xE6))
                .items_center()
                .justify_center()
                .test_id("dev-drop")
                .child(ui("Drop to upload").font_weight(font::weight::semibold()).text_color(rgb(pal::ACCENT.get())))
                .child(mono(format!("→ {n}:{dir}")).text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())))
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

/// `more` is put on the ⋯ of the row whose menu is open only.
fn file_row(w: Ws, name: &str, rt: &Rt, e: &FileEntry, picks: &[String], glob: bool, more: &ElementRef) -> View {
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
    let (n1, n2) = (name.to_string(), name.to_string());
    let (f1, f2) = (full.clone(), full.clone());
    let is_dir = e.is_dir;
    let mut dots = view()
        .w(px(size::BTN_SM))
        .h(px(size::BTN_XS))
        .rounded(px(radius::MD))
        .items_center()
        .justify_center();
    if menu_open {
        dots = dots.element_ref(more);
    }
    let mut row = row_btn()
        .h(px(size::ROW_H))
        .gap(px(sp::SM))
        .pl(px(sp::LG))
        .pr(px(sp::SM))
        .bg(rgb(if on { pal::ACCENT_WASH.get() } else { pal::DOCK.get() }))
        .opacity(if dimmed { alpha::DIM } else { 1.0 })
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
                });
            }
        })
        .child(checkbox(on, size::ICON, pal::ACCENT.get(), ic::CHECK).opacity(if e.is_dir { 0.0 } else { 1.0 }))
        .child(icon(if e.is_dir { ic::FOLDER } else { ic::FILE }, size::ICON).text_color(rgb(if e.is_dir { pal::MUTED.get() } else { pal::FG2.get() })))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                // A long name is cut with …, never into the Size column.
                .child(mono(if e.is_dir { format!("{}/", e.name) } else { e.name.clone() }).flex_shrink(1.0).min_w(px(0.0)).truncate().text_color(rgb(pal::FG.get()))),
        )
        .child(mono(size).w(px(META_COL_W)).flex_none().text_right().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
        .child(ui(modified).w(px(META_COL_W)).flex_none().text_right().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())).tooltip(crate::start::tip(modified_full)))
        .child(
            dots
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
                .anchor(more)
                .placement(Placement::Bottom)
                .align(Align::End)
                .offset(Points(sp::XS))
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
            .h(px(size::ROW_H))
            .gap(px(sp::MD))
            .px(px(sp::LG))
            .opacity(if enabled { 1.0 } else { alpha::MUTED })
            .test_id(id)
            .on_press(move || {
                devs.update(&n, |rt| rt.menu = None);
                if enabled {
                    go()
                }
            })
            .child(ui(label.to_string()).flex_1().text_color(rgb(if danger { pal::ERROR.get() } else { pal::FG.get() })))
            .child(mono(key.to_string()).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
    };
    let sep = || view().h(px(1.0)).mx(px(sp::SM)).my(px(sp::TINY)).bg(rgb(pal::LINE_SOFT.get()));
    let n = name.to_string();
    let f = full.to_string();
    let mut m = view().w(px(ROW_MENU_W)).py(px(sp::XS)).rounded(px(radius::LG)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::BG.get())).test_id("dev-row-menu");
    if is_dir {
        let (a, b, c, d, e) = (n.clone(), n.clone(), n.clone(), n.clone(), n.clone());
        let (fa, fb, fc, fd, fe) = (f.clone(), f.clone(), f.clone(), f.clone(), f.clone());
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
                let _ = set_clipboard_text(fd.clone());
            })))
            .child(item("Rename…", "", false, true, "dev-m-rename", Box::new(move || devs.update(&e, |rt| rt.rename = Some(fe.clone())))))
            .child(item("Delete…", "", true, true, "dev-m-delete", Box::new(move || super::delete(w, &d, vec![(f.clone(), true)]))));
    } else {
        let (a, b, c, d, e) = (n.clone(), n.clone(), n.clone(), n.clone(), n.clone());
        let (fa, fb, fc, fd, fe) = (f.clone(), f.clone(), f.clone(), f.clone(), f.clone());
        m = m
            .child(item("Follow in a Log Space", if archive { "archive" } else { "" }, false, !archive, "dev-m-follow", Box::new(move || super::open_files(w, &a, vec![fa.clone()], true))))
            .child(item("Open a copy", "", false, true, "dev-m-copy", Box::new(move || super::open_files(w, &b, vec![fb.clone()], false))))
            .child(sep())
            .child(item("Download", "~/Downloads", false, true, "dev-m-download", Box::new(move || super::download(w, &c, vec![fc.clone()]))))
            .child(item("Copy path", "", false, true, "dev-m-copy-path", Box::new(move || {
                let _ = set_clipboard_text(fd.clone());
            })))
            .child(item("Rename…", "", false, true, "dev-m-rename", Box::new(move || devs.update(&e, |rt| rt.rename = Some(fe.clone())))))
            .child(sep())
            .child(item("Delete…", "", true, true, "dev-m-delete", Box::new(move || super::delete(w, &d, vec![(f.clone(), false)]))));
    }
    m
}

fn transfers_panel(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    view().flex_1().child(dynamic(move || {
        let transfers = devs.rt_with(&n, |rt| rt.transfers.clone());
        let done = transfers.iter().filter(|t| t.finished).count();
        let running = transfers.len() - done;
        let n2 = n.clone();
        let mut v = view()
            .child(
                view()
                    .h(px(size::TAB_BAR_H))
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .gap(px(sp::MD))
                    .pl(px(sp::XL))
                    .pr(px(sp::MD))
                    .border_b(px(1.0))
                    .border_color(rgb(pal::CELL_LINE.get()))
                    .child(ui("Transfers").text_size(px(font::MONO)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
                    .child(ui(format!("{running} running · {done} done")).flex_1().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("dev-xsum"))
                    .child(if done > 0 {
                        pressable()
                            .px(px(sp::SM))
                            .py(px(sp::XXS))
                            .rounded(px(radius::MD))
                            .test_id("dev-xclear")
                            .on_press(move || devs.update(&n2, |rt| rt.transfers.retain(|t| !t.finished)))
                            .child(ui("Clear finished").text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())))
                    } else {
                        view()
                    }),
            )
            .test_id("dev-transfers");
        if transfers.is_empty() {
            return v.child(text("No transfers yet. Upload, download or drop files in Files.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).p(px(sp::XL)));
        }
        for t in transfers {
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
                    .px(px(sp::SM))
                    .rounded(px(radius::MD))
                    .test_id(&format!("dev-x-reveal-{}", t.id))
                    .on_press(move || {
                        let p = p.clone();
                        w.root.run(|| spawn(async move {
                            if let Err(e) = nsh_core::element::reveal_path(p).await {
                                w.say(format!("Could not show it: {e}"));
                            }
                        }));
                    })
                    .child(ui(crate::os_words::show_in_label_here()).text_size(px(font::CAP)).text_color(rgb(pal::ACCENT.get())))
            });
            let bar = if t.error.is_some() { pal::ERROR.get() } else if t.finished { pal::OK_DOT.get() } else { pal::ACCENT.get() };
            v = v.child(
                view()
                    .px(px(sp::XL))
                    .py(px(sp::MD))
                    .gap(px(sp::SM))
                    .border_b(px(1.0))
                    .border_color(rgb(pal::LINE_SOFT.get()))
                    .test_id(&format!("dev-x-{}", t.id))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(sp::SM))
                            .child(ui(if t.up { "↑" } else { "↓" }).text_color(rgb(if t.up { pal::ACCENT.get() } else { pal::OK_TEXT.get() })))
                            .child(mono(t.what.clone()).flex_1().truncate().text_size(px(font::SM)).text_color(rgb(pal::FG.get())).label(t.what.clone())),
                    )
                    // The bar on the full row, the state on its own line with the
                    // link at its end: a tick or the end of a transfer does not
                    // change the bar's length (ticket 23, row 5).
                    .child(view().w_full().h(px(sp::XS)).rounded(px(radius::XS)).bg(rgb(pal::LINE.get())).child(view().h(px(sp::XS)).rounded(px(radius::XS)).w(percentage(pct as f32 / 100.0)).bg(rgb(bar))))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(sp::MD))
                            .child(ui(state).flex_1().min_w(px(0.0)).truncate().text_size(px(font::CAP)).text_color(rgb(if t.error.is_some() { pal::ERROR.get() } else { pal::HINT.get() })).test_id(&format!("dev-x-state-{}", t.id)))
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
