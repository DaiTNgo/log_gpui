//! The Device tab's right dock, like the log tab's: full height, one panel
//! at a time (Files, Transfers), picked in its footer (Files ⌘⌥1, Transfers
//! ⌘⌥2 with a dot while one runs, hide ⌘⌥B).
//!
//! Files: an icon-only toolbar (Upload, Download, New folder, New file,
//! Delete, Open in Shell, Follow the Shell's folder, Refresh), Up and Home
//! and the path (a folder, a file or a glob; what a glob does is said only
//! while one is typed), the boxes that ask (Delete, a name taken,
//! Permissions), the quick Filter, the list (sorted by its header, with
//! Permissions and Owner columns to turn on, a ⋯ menu per row, keys once it
//! was pressed), files and folders dropped on it upload, and the selection
//! with Open a copy and Follow. A double click (Enter) on a file Edits it
//! with the editor of this computer (`edit`).

use super::files_view::{self, SortKey};
use super::{Conn, DPanel, Devs, Rt, View as DView, base, edit, picked, xfer};
use crate::device::{self, FileEntry, Kind};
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
    pub const HOME: &str = "M2.5 7.5L8 3l5.5 4.5 M4 6.5V13h3v-3.5h2V13h3V6.5";
    pub const NEW_FILE: &str = "M4 1.8h5.2L12 4.6v9.6H4z M9 1.8v3h3 M8 7.5v4.5 M5.75 9.75h4.5";
    pub const SHELL_HERE: &str = "M2 4.5h4.2l1.5 1.6H14v6.4H2z M5.5 8l1.75 1.25L5.5 10.5 M8.5 10.5h2.5";
    pub const LINK: &str = "M6.5 9.5l3-3 M7 4.5l1-1a2.5 2.5 0 0 1 3.5 3.5l-1 1 M9 11.5l-1 1a2.5 2.5 0 0 1-3.5-3.5l1-1";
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
/// ticks, open ⋯ menu, Filter, keys' row and the boxes that ask. The rest
/// of `Rt` is left at its default, so a transfer's progress, or another
/// Device, does not make the toolbar, the list and the selection again:
/// `rt` is one signal for every Device, set on each progress chunk.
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
            filter: rt.filter.clone(),
            cursor: rt.cursor.clone(),
            ..Rt::default()
        })
    })
}

/// Whether the Device `name` is reached over SSH (Permissions…, Open in Shell).
fn is_ssh(devs: Devs, name: &str) -> bool {
    devs.get(name).is_some_and(|d| d.kind == Kind::Ssh)
}

/// The keys of the list, while the list was the last thing pressed
/// (`super::list_key`): bound while Files shows.
fn list_keys(w: Ws, name: &str) {
    for key in ["up", "down", "shift+up", "shift+down", "space", "enter", "mod+down", "mod+up", "backspace", "delete", "mod+backspace", "f2", "mod+a", "escape", "mod+c", "mod+f"] {
        let n = name.to_string();
        let opts = KeyOptions { when: When::NotEditing, repeat: matches!(key, "up" | "down" | "shift+up" | "shift+down"), ..KeyOptions::default() };
        on_key_with(key, opts, move |_| {
            super::list_key(w, &n, key);
        });
    }
}

fn files_panel(w: Ws, name: String) -> View {
    // The name of a new folder or file: only while this panel shows.
    let new_folder: Signal<Option<String>> = signal(None);
    let new_file: Signal<Option<String>> = signal(None);
    let files = files_of(w.dev, &name);
    list_keys(w, &name);
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("dev-files-panel")
        .child(toolbar(w, &name, files, new_folder, new_file))
        .child(path_row(w, &name))
        .child(name_row(w, &name, new_folder, false))
        .child(name_row(w, &name, new_file, true))
        .child(rename_row(w, &name))
        .child(ask_delete(w, &name))
        .child(deleting_row(w, &name))
        .child(clash_box(w, &name))
        .child(edit_box(w, &name))
        .child(big_box(w, &name))
        .child(perms_box(w, &name))
        .child(filter_row(w, &name))
        .child(list_box(w, &name, files))
        .child(selection(w, &name, files))
}

/// The icon-only toolbar: Upload, Download, New folder, New file, Delete;
/// then Open in Shell, Follow the Shell's folder, Refresh.
fn toolbar(w: Ws, name: &str, files: Memo<Rt>, new_folder: Signal<Option<String>>, new_file: Signal<Option<String>>) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    dynamic(move || {
        let rt = files.get();
        let picks = picked(&rt);
        let names: Vec<String> = picks.iter().map(|p| short(p)).collect();
        let (a, b, c, d, e) = (n.clone(), n.clone(), n.clone(), n.clone(), n.clone());
        let dir = rt.dir.clone();
        let (picks2, dir2) = (picks.clone(), dir.clone());
        let ssh = is_ssh(devs, &n);
        view()
            .h(px(size::TITLE_BAR_H))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(sp::XXS))
            .px(px(sp::MD))
            .border_b(px(1.0))
            .border_color(rgb(pal::CELL_LINE.get()))
            .child(tool(tic::UPLOAD, format!("Upload files or folders from this computer to {dir} — or drop them on the list"), "dev-upload", true, false, move || {
                let n = a.clone();
                w.root.run(|| {
                    spawn(async move {
                        let dialog = nsh_core::file_dialog::OpenDialog::files_and_folders().multiple(true).title("Upload to the Device").button_label("Upload");
                        if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                            super::upload(w, &n, paths);
                        }
                    })
                });
            }))
            .child(tool(
                tic::DOWNLOAD,
                if names.is_empty() { "Select files or folders to download them".to_string() } else { format!("Download {} to the Download folder", names.join(", ")) },
                "dev-download",
                !picks.is_empty(),
                false,
                move || super::download(w, &b, picks.clone()),
            ))
            .child(tool(tic::NEW_FOLDER, "New folder".to_string(), "dev-mkdir", true, false, move || new_folder.set(Some(String::new()))))
            .child(tool(tic::NEW_FILE, "New file".to_string(), "dev-newfile", true, false, move || new_file.set(Some(String::new()))))
            .child(tool(
                tic::DELETE,
                if names.is_empty() { "Select files or folders to delete them".to_string() } else { format!("Delete {} selected — asks first", names.len()) },
                "dev-delete",
                !picks2.is_empty(),
                false,
                move || super::ask_delete(w, &e, picks2.clone()),
            ))
            .child(spacer())
            .child(if ssh {
                tool(tic::SHELL_HERE, format!("Open in Shell: types cd {dir2} into the Shell, as if you typed it"), "dev-cd-here", true, false, {
                    let n = n.clone();
                    move || super::cd_shell(w, &n, &dir2)
                })
            } else {
                view()
            })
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

/// The last part of a path (`app.log`, `old/`).
fn short(p: &str) -> String {
    let name = p.trim_end_matches('/').rsplit('/').next().unwrap_or(p);
    if p.ends_with('/') { format!("{name}/") } else { name.to_string() }
}

/// The path: a folder lists it, a file selects it, a glob picks what it matches. Up and Home before it.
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
    let nh = n.clone();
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
                .child(tool(tic::HOME, "Home folder".to_string(), "dev-home", true, false, move || super::go_home(w, &nh)))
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
                        .label("Type a folder to go there, a file to select it, or a glob such as /var/log/api/*.log")
                        .value(path_sig)
                        .on_focus({
                            let n = n.clone();
                            move || {
                                super::set_list_focus(&n, false);
                                super::set_path_focus(&n, true)
                            }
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
                )
                .child(dynamic({
                    let n = n.clone();
                    let n2 = n.clone();
                    let filtering = computed(move || devs.rt_with(&n2, |rt| rt.filter.is_some()));
                    move || {
                        let on = filtering.get();
                        let n = n.clone();
                        tool(ic::SEARCH, format!("Filter names  {}", crate::palette_ui::key_label("mod+f")), "dev-files-filter-toggle", true, on, move || {
                            devs.update(&n, |rt| rt.filter = if rt.filter.is_some() { None } else { Some(String::new()) })
                        })
                    }
                })),
        )
        // One line, always there: what the field does, or what a glob does
        // while one is typed. The list does not move as the user types (ticket 23, row 9).
        .child(dynamic(move || {
            let line = |s: &'static str| ui(s).truncate().text_size(px(font::CAP)).text_color(rgb(pal::HINT.get()));
            if device::is_glob(&path_sig.get()) {
                line("A glob: every file of the folder it matches is picked.").test_id("dev-glob-hint")
            } else {
                line("A folder lists it, a file selects it, a glob picks what it matches.").test_id("dev-path-hint")
            }
        }))
}

/// The name of a new folder (`file` false) or an empty file; Enter makes it.
fn name_row(w: Ws, name: &str, sig: Signal<Option<String>>, file: bool) -> impl IntoElement {
    let n = name.to_string();
    let (id, cancel_id, hint) = if file { ("dev-newfile-name", "dev-newfile-cancel", "Name of the new file") } else { ("dev-mkdir-name", "dev-mkdir-cancel", "Name of the new folder") };
    when(move || sig.get().is_some(), move || {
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
                .placeholder(hint)
                .value(text_sig)
                .auto_focus(true)
                .on_change(move |s: &str| text_sig.set(s.to_string()))
                .on_submit(move |s: &str| {
                    sig.set(None);
                    if !s.trim().is_empty() {
                        if file { super::new_file(w, &n, s) } else { super::mkdir(w, &n, s) }
                    }
                })
                .test_id(id),
        )
        .child(super::tab::button("Cancel", cancel_id, false, move || sig.set(None)))
    })
}

/// The new name of a file or folder (Rename… in its ⋯ menu, F2), the old one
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

/// A box of the panel that asks or says something (Delete, a name taken, Permissions).
fn ask_box(id: &str, danger: bool) -> View {
    view()
        .flex_none()
        .mx(px(sp::MD))
        .mb(px(sp::SM))
        .p(px(sp::MD))
        .gap(px(sp::SM))
        .rounded(px(radius::MD))
        .bg(rgb(if danger { pal::ERROR_SOFT.get() } else { pal::ACCENT_WASH.get() }))
        .test_id(id)
}

/// Delete asks first; for a folder it says how much goes with it.
fn ask_delete(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    let asking = computed(move || devs.rt_with(&n, |rt| rt.asking.clone()));
    let n = name.to_string();
    dynamic(move || {
        let Some(items) = asking.get() else { return view() };
        let what: Vec<String> = items.iter().map(|(p, _)| short(p)).collect();
        let dirs: Vec<String> = items.iter().filter(|(_, d)| *d).map(|(p, _)| p.clone()).collect();
        let counted: Signal<Option<(usize, usize)>> = signal(None);
        if !dirs.is_empty() {
            xfer::count(w, &n, dirs.clone(), counted);
        }
        let n = n.clone();
        let (n1, n2) = (n.clone(), n.clone());
        let what = what.join(", ");
        let has_dirs = !dirs.is_empty();
        ask_box("dev-delete-ask", true)
            .child(dynamic({
                let n = n.clone();
                move || {
                    let inside = match (has_dirs, counted.get()) {
                        (false, _) => String::new(),
                        (true, None) => " (counting…)".to_string(),
                        (true, Some((f, d))) => format!(" ({}, {})", plural(f, "file"), plural(d, "folder")),
                    };
                    ui(format!("Delete {what}{inside} from {n}? It cannot be undone.")).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).whitespace_normal().test_id("dev-delete-text")
                }
            }))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::SM))
                    .child(super::tab::button("Delete", "dev-delete-go", true, move || {
                        if let Some(v) = devs.rt_with(&n1, |rt| rt.asking.clone()) {
                            devs.update(&n1, |rt| rt.asking = None);
                            super::delete(w, &n1, v);
                        }
                    }))
                    .child(super::tab::button("Cancel", "dev-delete-cancel", false, move || devs.update(&n2, |rt| rt.asking = None))),
            )
    })
}

/// A recursive Delete running: how far, and Stop.
fn deleting_row(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    let at = computed(move || devs.rt_with(&n, |rt| rt.deleting));
    let n = name.to_string();
    dynamic(move || {
        let Some((done, of)) = at.get() else { return view() };
        let n = n.clone();
        ask_box("dev-deleting", true)
            .flex_row()
            .items_center()
            .child(ui(format!("Deleting… {done}/{of}")).flex_1().text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())))
            .child(super::tab::button("Stop", "dev-delete-stop", false, move || xfer::stop_delete(&n)))
    })
}

/// A name already taken where a file goes: Overwrite, Skip or Keep both, for it or for all.
fn clash_box(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    let first = computed(move || devs.rt_with(&n, |rt| (rt.clashes.first().cloned(), rt.clashes.len())));
    let all = signal(false);
    let n = name.to_string();
    dynamic(move || {
        let (Some(c), count) = first.get() else { return view() };
        let (file, dir) = c.place();
        let n = n.clone();
        let go = move |choice: xfer::Choice| {
            let n = n.clone();
            move || xfer::answer_clash(w, &n, choice, all.get_untracked())
        };
        let mut b = ask_box("dev-clash", false)
            .child(ui(format!("{file} already exists in {dir}")).text_size(px(font::MONO)).text_color(rgb(pal::FG.get())).whitespace_normal().test_id("dev-clash-text"));
        if count > 1 {
            b = b.child(
                row_btn()
                    .gap(px(sp::SM))
                    .test_id("dev-clash-all")
                    .on_press(move || all.update(|a| *a = !*a))
                    .child(dynamic(move || checkbox(all.get(), size::ICON, pal::ACCENT.get(), ic::CHECK)))
                    .child(ui(format!("Apply to all {count}")).text_size(px(font::SM)).text_color(rgb(pal::FG2.get()))),
            );
        }
        b.child(
            view()
                .flex_row()
                .gap(px(sp::SM))
                .child(super::tab::button("Overwrite", "dev-clash-over", true, go(xfer::Choice::Overwrite)))
                .child(super::tab::button("Skip", "dev-clash-skip", false, go(xfer::Choice::Skip)))
                .child(super::tab::button("Keep both", "dev-clash-both", false, go(xfer::Choice::KeepBoth))),
        )
    })
}

/// Edit…'s questions, the first one: a file changed on the Device since it
/// was opened (Overwrite, Keep server's, Save as), or changes not uploaded
/// when it is stopped or its tab closes (Upload, Discard, Keep editing). Shown
/// in Files and in Transfers: an edit is saved while Transfers is what shows.
fn edit_box(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    let first = computed(move || devs.rt_with(&n, |rt| rt.edit_asks.first().cloned()));
    let (n, dn) = (name.to_string(), name.to_string());
    dynamic(move || {
        let Some(a) = first.get() else { return view() };
        let file = base(&a.remote);
        let n = n.clone();
        let go = |c: edit::Answer| {
            let (n, r) = (n.clone(), a.remote.clone());
            move || edit::answer(w, &n, &r, c)
        };
        match a.kind {
            edit::AskKind::Conflict => {
                let copy = super::files_view::keep_both_name(&file, |_| false);
                ask_box("dev-edit-conflict", false)
                    .child(ui(format!("{file} changed on {dn} since you opened it")).text_size(px(font::MONO)).text_color(rgb(pal::FG.get())).whitespace_normal().test_id("dev-edit-conflict-text"))
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(sp::SM))
                            .child(super::tab::button("Overwrite", "dev-edit-overwrite", true, go(edit::Answer::Overwrite)))
                            .child(super::tab::button("Keep server's", "dev-edit-keep-server", false, go(edit::Answer::KeepServers)))
                            .child(super::tab::button(format!("Save as {copy}"), "dev-edit-save-as", false, go(edit::Answer::SaveAs))),
                    )
            }
            edit::AskKind::Unsaved => ask_box("dev-edit-unsaved", false)
                .child(ui(format!("{file} has changes not uploaded to {dn}")).text_size(px(font::MONO)).text_color(rgb(pal::FG.get())).whitespace_normal().test_id("dev-edit-unsaved-text"))
                .child(
                    view()
                        .flex_row()
                        .gap(px(sp::SM))
                        .child(super::tab::button("Upload", "dev-edit-upload", true, go(edit::Answer::Upload)))
                        .child(super::tab::button("Discard", "dev-edit-discard", false, go(edit::Answer::Discard)))
                        .child(super::tab::button("Keep editing", "dev-edit-keep", false, go(edit::Answer::KeepEditing))),
                ),
        }
    })
}

/// A file too big to Edit: "app.log is 1.2 GB. Open a copy here instead?"
fn big_box(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    let big = computed(move || devs.rt_with(&n, |rt| rt.big.clone()));
    let n = name.to_string();
    dynamic(move || {
        let Some((path, size)) = big.get() else { return view() };
        let (a, b) = (n.clone(), n.clone());
        ask_box("dev-edit-big", false)
            .child(ui(format!("{} is {}. Open a copy here instead?", base(&path), format_bytes(size))).text_size(px(font::MONO)).text_color(rgb(pal::FG.get())).whitespace_normal().test_id("dev-edit-big-text"))
            .child(
                view()
                    .flex_row()
                    .gap(px(sp::SM))
                    .child(super::tab::button("Open a copy", "dev-edit-big-copy", true, move || super::answer_big(w, &a, false)))
                    .child(super::tab::button("Edit anyway", "dev-edit-big-edit", false, move || super::answer_big(w, &b, true))),
            )
    })
}

/// Permissions…: Read, Write, Execute for Owner, Group and Others, the
/// same as an octal number; for a folder, everything inside too if asked.
fn perms_box(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    let open = computed(move || devs.rt_with(&n, |rt| rt.perms.clone()));
    let n = name.to_string();
    dynamic(move || {
        let Some(items) = open.get() else { return view() };
        let n = n.clone();
        // What the first one has now.
        let start = devs.rt_with(&n, |rt| {
            let (p, _) = items.first()?;
            let base = p.trim_end_matches('/').rsplit('/').next()?.to_string();
            match &rt.entries {
                Some(Ok(v)) => v.iter().find(|e| e.name == base).and_then(|e| e.perm),
                _ => None,
            }
        });
        let mode = signal(start.unwrap_or(0o644));
        let octal = signal(format!("{:03o}", start.unwrap_or(0o644)));
        let deep = signal(false);
        let any_dir = items.iter().any(|(_, d)| *d);
        let what: Vec<String> = items.iter().map(|(p, _)| short(p)).collect();
        let grid = view().gap(px(sp::XXS)).children(["Owner", "Group", "Others"].into_iter().enumerate().map(move |(who, label)| {
            let shift = 6 - 3 * who as u32;
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::MD))
                .child(ui(label).w(px(PERM_WHO_W)).text_size(px(font::SM)).text_color(rgb(pal::FG2.get())))
                .children([("Read", 4u32), ("Write", 2), ("Execute", 1)].into_iter().map(move |(what, bit)| {
                    let mask = bit << shift;
                    row_btn()
                        .gap(px(sp::XS))
                        .test_id(&format!("dev-perm-{}-{}", label.to_lowercase(), what.to_lowercase()))
                        .on_press(move || {
                            mode.update(|m| *m ^= mask);
                            octal.set(format!("{:03o}", mode.get_untracked()));
                        })
                        .child(dynamic(move || checkbox(mode.get() & mask != 0, size::ICON, pal::ACCENT.get(), ic::CHECK)))
                        .child(ui(what).text_size(px(font::CAP)).text_color(rgb(pal::FG2.get())))
                }))
        }));
        let (n1, n2) = (n.clone(), n.clone());
        let items2 = items.clone();
        let mut b = ask_box("dev-perms", false)
            .child(ui(format!("Permissions of {}", what.join(", "))).text_size(px(font::MONO)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())).truncate())
            .child(grid)
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(sp::SM))
                    .child(ui("Octal").text_size(px(font::SM)).text_color(rgb(pal::FG2.get())))
                    .child(
                        input()
                            .w(px(OCTAL_W))
                            .h(px(size::ROW_H))
                            .px(px(sp::SM))
                            .rounded(px(radius::MD))
                            .border_1()
                            .border_color(rgb(pal::LINE.get()))
                            .font_family(MONO)
                            .text_size(px(font::SM))
                            .value(octal)
                            .on_change(move |s: &str| {
                                octal.set(s.to_string());
                                if let Some(m) = files_view::parse_octal(s) {
                                    mode.set(m);
                                }
                            })
                            .test_id("dev-perm-octal"),
                    )
                    .child(dynamic(move || mono(files_view::perm_text(mode.get(), false, false)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("dev-perm-text"))),
            );
        if any_dir {
            b = b.child(
                row_btn()
                    .gap(px(sp::SM))
                    .test_id("dev-perm-deep")
                    .on_press(move || deep.update(|d| *d = !*d))
                    .child(dynamic(move || checkbox(deep.get(), size::ICON, pal::ACCENT.get(), ic::CHECK)))
                    .child(ui("Apply to everything inside").text_size(px(font::SM)).text_color(rgb(pal::FG2.get()))),
            );
        }
        b.child(
            view()
                .flex_row()
                .gap(px(sp::SM))
                .child(super::tab::button("Apply", "dev-perm-apply", true, move || {
                    devs.update(&n1, |rt| rt.perms = None);
                    xfer::chmod(w, &n1, items2.clone(), mode.get_untracked(), deep.get_untracked());
                }))
                .child(super::tab::button("Cancel", "dev-perm-cancel", false, move || devs.update(&n2, |rt| rt.perms = None))),
        )
    })
}

/// The quick Filter: narrows the list to names holding what is typed.
fn filter_row(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    let shown = computed(move || devs.rt_with(&n, |rt| rt.filter.is_some()));
    let n = name.to_string();
    when(move || shown.get(), move || {
        let n = n.clone();
        let text_sig = signal(devs.rt_with(&n, |rt| rt.filter.clone().unwrap_or_default()));
        let (n1, n2, n3) = (n.clone(), n.clone(), n.clone());
        view().flex_none().flex_row().items_center().gap(px(sp::SM)).px(px(sp::MD)).pb(px(sp::SM)).child(icon(ic::SEARCH, size::ICON).text_color(rgb(pal::MUTED.get()))).child(
            input()
                .flex_1()
                .h(px(size::ROW_H))
                .px(px(sp::MD))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(rgb(pal::ACCENT_BORDER.get()))
                .font_family(MONO)
                .text_size(px(font::SM))
                .placeholder("Filter names")
                .label("Shows only the names holding this, any case. Esc clears it.")
                .value(text_sig)
                .auto_focus(true)
                .on_focus(move || super::set_list_focus(&n3, false))
                .on_change(move |s: &str| {
                    text_sig.set(s.to_string());
                    devs.update(&n1, |rt| rt.filter = Some(s.to_string()));
                })
                .on_key_press(move |k: &str| {
                    if k.eq_ignore_ascii_case("escape") {
                        devs.update(&n2, |rt| rt.filter = None);
                    }
                })
                .test_id("dev-files-filter"),
        )
        .child(tool(ic::CLOSE, "Clear the Filter".to_string(), "dev-files-filter-close", true, false, {
            let n = n.clone();
            move || devs.update(&n, |rt| rt.filter = None)
        }))
    })
}

/// What will be read, Open a copy, Follow. Always there, so a row ticked
/// near the foot does not go under it (ticket 23, row 6): with nothing
/// ticked it says how to pick and its buttons are off. Folders ticked are
/// not read: it says they are for Download and Delete.
fn selection(w: Ws, name: &str, files: Memo<Rt>) -> impl IntoElement {
    let n = name.to_string();
    dynamic(move || {
        let rt = files.get();
        let all = picked(&rt);
        let picks = super::picked_files(&rt);
        let names: Vec<String> = picks.iter().map(|p| short(p)).collect();
        let glob = device::is_glob(&rt.path);
        let what = if all.is_empty() {
            "Select files, or type a glob, to read them".to_string()
        } else if glob {
            format!("{} in {} — {} now", &rt.path[rt.dir.len()..], rt.dir, plural(picks.len(), "file"))
        } else if picks.len() < all.len() {
            format!("{} selected · {} to read", all.len(), plural(picks.len(), "file"))
        } else {
            format!("{} selected: {}", names.len(), names.join(", "))
        };
        let live = rt.conn == Conn::On && !picks.is_empty();
        let (a, b, c) = (n.clone(), n.clone(), n.clone());
        let picks_shown = !all.is_empty();
        let follow = if picks.is_empty() { "Follow".to_string() } else { format!("Follow {}", plural(picks.len(), "file")) };
        let (p1, p2) = (picks.clone(), picks);
        let mut head = view()
            .flex_row()
            .items_center()
            .gap(px(sp::SM))
            .child(ui(what).flex_1().min_w(px(0.0)).truncate().text_size(px(font::MONO)).text_color(rgb(if picks_shown { pal::FG.get() } else { pal::FAINT.get() })).test_id("dev-selection-text"));
        // Clear: a stray click would lose a selection of many rows otherwise unseen.
        if picks_shown && !glob {
            head = head.child(
                pressable()
                    .px(px(sp::SM))
                    .rounded(px(radius::MD))
                    .label("Clear the selection")
                    .test_id("dev-clear-selection")
                    .on_press(move || super::clear_selection(w, &c))
                    .child(ui("Clear").text_size(px(font::CAP)).text_color(rgb(pal::ACCENT.get()))),
            );
        }
        view()
            .flex_none()
            .gap(px(sp::SM))
            .px(px(sp::LG))
            .py(px(sp::MD))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE.get()))
            .bg(rgb(pal::BG.get()))
            .test_id("dev-selection")
            .child(head)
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
                    .child(super::tab::button(follow, "dev-follow", true, move || {
                        if live {
                            super::open_files(w, &b, p2.clone(), true)
                        }
                    })),
            )
    })
}

/// Permissions…: the width of a row's name (Owner, Group, Others).
const PERM_WHO_W: f32 = 52.0;
/// Permissions…: the width of the octal field.
const OCTAL_W: f32 = 64.0;
/// The header's Columns menu.
const COLS_MENU_W: f32 = 180.0;
/// The left edge that marks the row cursor.
const CURSOR_EDGE: f32 = 2.0;
/// How far the link mark sits out of a symlink's icon.
const LINK_NUDGE: f32 = 3.0;

/// Width of the Permissions column: `drwxr-x---`.
const PERM_COL_W: f32 = 70.0;
/// Width of the Owner column: `deploy:adm`.
const OWNER_COL_W: f32 = 76.0;

/// A header that sorts: its name, and an arrow while it is the column used.
fn sort_head(w: Ws, label: &'static str, key: SortKey, width: Option<f32>, id: &'static str) -> View {
    let fv = w.dev.fview;
    let v = fv.get();
    let on = v.key == key;
    let arrow = if !on { "" } else if v.desc { " ↓" } else { " ↑" };
    let mut h = pressable()
        .h(px(size::BTN))
        .flex_row()
        .items_center()
        .rounded(px(radius::SM))
        .label(format!("Sort by {label}"))
        .test_id(id)
        .on_press(move || {
            let nv = fv.get_untracked().pressed(key);
            fv.set(nv);
            nv.save();
        })
        .child({
            let t = cap(format!("{label}{arrow}")).flex_1().text_color(rgb(if on { pal::FG2.get() } else { pal::FAINT.get() }));
            if width.is_some() { t.text_right() } else { t }
        });
    h = match width {
        Some(wd) => h.w(px(wd)).flex_none(),
        None => h.flex_1(),
    };
    h
}

/// The list: a header that sorts, then a row per file the Filter keeps (or why there is none).
fn listing(w: Ws, name: &str, files: Memo<Rt>) -> impl IntoElement {
    let n = name.to_string();
    // The ⋯ the open menu hangs from: one for the list, made outside the
    // region, so the menu keeps its anchor when the list runs again.
    let more = element_ref();
    let cols_btn = element_ref();
    let cols_open = signal(false);
    let devs = w.dev;
    dynamic(move || {
        let rt = files.get();
        let fv = devs.fview.get();
        let mut v = view().pb(px(sp::SM)).test_id("dev-files");
        let mut head = view()
            .h(px(size::BTN))
            .flex_row()
            .items_center()
            .gap(px(sp::SM))
            .pl(px(NAME_INSET))
            .pr(px(sp::SM))
            .child(sort_head(w, "Name", SortKey::Name, None, "dev-sort-name"));
        if fv.perm {
            head = head.child(cap("Permissions").w(px(PERM_COL_W)).flex_none());
        }
        if fv.owner {
            head = head.child(cap("Owner").w(px(OWNER_COL_W)).flex_none());
        }
        // The Columns button stands where a row's ⋯ does: the columns line up.
        head = head
            .child(sort_head(w, "Size", SortKey::Size, Some(META_COL_W), "dev-sort-size"))
            .child(sort_head(w, "Modified", SortKey::Modified, Some(META_COL_W), "dev-sort-modified"))
            .child(
                box_btn(size::BTN_SM, size::BTN_XS, radius::MD)
                    .element_ref(&cols_btn)
                    .label("Columns")
                    .test_id("dev-cols")
                    .on_press(move || cols_open.update(|o| *o = !*o))
                    .child(icon(ic::COLUMNS, size::ICON_SM).text_color(rgb(pal::MUTED.get()))),
            );
        v = v.child(head);
        if cols_open.get() {
            v = v.child(
                overlay()
                    .anchor(&cols_btn)
                    .placement(Placement::Bottom)
                    .align(Align::End)
                    .offset(Points(sp::XS))
                    .on_press_outside(move |_: &Point<Points>| cols_open.set(false))
                    .on_cancel(move || cols_open.set(false))
                    .child(cols_menu(w)),
            );
        }
        match &rt.entries {
            None => v = v.child(text("Listing…").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL)).py(px(sp::SM))),
            Some(Err(e)) => v = v.child(text(format!("Could not list {}: {e}", rt.dir)).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).px(px(sp::XL)).py(px(sp::SM)).test_id("dev-list-error")),
            Some(Ok(entries)) => {
                let filter = rt.filter.clone().unwrap_or_default();
                let rows: Vec<&FileEntry> = files_view::sorted(entries, fv).into_iter().filter(|e| files_view::kept(&e.name, &filter)).collect();
                if entries.is_empty() {
                    v = v.child(text("This folder is empty.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL)).py(px(sp::SM)));
                } else if rows.is_empty() {
                    v = v.child(text(format!("No names contain “{}”", filter.trim())).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL)).py(px(sp::SM)).test_id("dev-files-filter-none"));
                }
                let picks = picked(&rt);
                let glob = device::is_glob(&rt.path);
                for e in rows {
                    v = v.child(file_row(w, &n, &rt, e, &picks, glob, fv, &more));
                }
            }
        }
        v
    })
}

/// The Columns menu of the header: Permissions and Owner, on or off.
fn cols_menu(w: Ws) -> View {
    let fv = w.dev.fview;
    let item = |label: &'static str, id: &'static str, on: fn(&files_view::FilesView) -> bool, flip: fn(&mut files_view::FilesView)| {
        row_btn()
            .h(px(size::ROW_H))
            .gap(px(sp::MD))
            .px(px(sp::LG))
            .test_id(id)
            .on_press(move || {
                let mut v = fv.get_untracked();
                flip(&mut v);
                fv.set(v);
                v.save();
            })
            .child(dynamic(move || checkbox(on(&fv.get()), size::ICON, pal::ACCENT.get(), ic::CHECK)))
            .child(ui(label).flex_1().text_color(rgb(pal::FG.get())))
    };
    view()
        .w(px(COLS_MENU_W))
        .py(px(sp::XS))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("dev-cols-menu")
        .child(item("Permissions", "dev-col-perm", |v| v.perm, |v| v.perm = !v.perm))
        .child(item("Owner", "dev-col-owner", |v| v.owner, |v| v.owner = !v.owner))
}

/// The list in its scroll; files or folders dragged over it: drop them to upload here.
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
#[allow(clippy::too_many_arguments)]
fn file_row(w: Ws, name: &str, rt: &Rt, e: &FileEntry, picks: &[String], glob: bool, fv: files_view::FilesView, more: &ElementRef) -> View {
    let devs = w.dev;
    let full = format!("{}{}", rt.dir, e.name);
    let key = if e.is_dir { format!("{full}/") } else { full.clone() };
    let on = picks.contains(&key);
    let dimmed = (glob && !e.is_dir && !on) || e.broken;
    let archive = super::is_archive(&e.name);
    let size = if e.is_dir { String::new() } else { format_bytes(e.size) };
    let at = e.modified.and_then(|s| chrono::DateTime::from_timestamp(s as i64, 0)).map(|t| t.with_timezone(&chrono::Local));
    let modified = at.map(|t| modified_label(t, chrono::Local::now())).unwrap_or_default();
    let modified_full = at.map(|t| t.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_default();
    let menu_open = rt.menu.as_deref() == Some(full.as_str());
    let cursor = rt.cursor.as_deref() == Some(key.as_str());
    let (n1, n2, n3) = (name.to_string(), name.to_string(), name.to_string());
    let (k1, k2) = (key.clone(), key.clone());
    let (f2, f3) = (full.clone(), full.clone());
    let mut dots = view()
        .w(px(size::BTN_SM))
        .h(px(size::BTN_XS))
        .rounded(px(radius::MD))
        .items_center()
        .justify_center();
    if menu_open {
        dots = dots.element_ref(more);
    }
    let label = match (&e.link, e.broken) {
        (Some(t), true) => format!("Broken link → {t}"),
        (Some(t), false) => format!("→ {t}"),
        _ if e.is_dir => format!("{full}/ · double-click opens it"),
        _ if archive || !is_ssh(devs, name) => format!("{full} · double-click opens a copy"),
        _ => format!("{full} · double-click edits it"),
    };
    let mut row = row_btn()
        .h(px(size::ROW_H))
        .gap(px(sp::SM))
        .pl(px(sp::LG))
        .pr(px(sp::SM))
        .focusable(false)
        .bg(rgb(if on { pal::ACCENT_WASH.get() } else { pal::DOCK.get() }))
        .border_l(px(CURSOR_EDGE))
        .border_color(rgb(if cursor { pal::ACCENT.get() } else if on { pal::ACCENT_WASH.get() } else { pal::DOCK.get() }))
        .opacity(if dimmed { alpha::DIM } else { 1.0 })
        .label(label)
        .test_id(&format!("dev-file-{}", e.name))
        .on_press(move |p: &PressEvent| super::row_pressed(w, &n1, &k1, p))
        .on_context_menu(move |_: &ContextMenuEvent| super::row_context(w, &n3, &k2, &f3))
        .child(
            view()
                .relative()
                .child(icon(if e.is_dir { ic::FOLDER } else { ic::FILE }, size::ICON).text_color(rgb(if e.is_dir { pal::MUTED.get() } else { pal::FG2.get() })))
                .child(if e.link.is_some() {
                    icon(tic::LINK, size::ICON_SM).absolute().right(px(-LINK_NUDGE)).bottom(px(-LINK_NUDGE)).text_color(rgb(pal::ACCENT.get())).test_id(&format!("dev-link-{}", e.name))
                } else {
                    icon(tic::LINK, 0.0)
                }),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                // A long name is cut with …, never into the Size column.
                .child(mono(if e.is_dir { format!("{}/", e.name) } else { e.name.clone() }).flex_shrink(1.0).min_w(px(0.0)).truncate().text_color(rgb(pal::FG.get()))),
        );
    if fv.perm {
        let p = e.perm.map(|m| files_view::perm_text(m, e.is_dir, e.link.is_some())).unwrap_or_default();
        row = row.child(mono(p).w(px(PERM_COL_W)).flex_none().truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())).test_id(&format!("dev-perm-of-{}", e.name)));
    }
    if fv.owner {
        let o = match (&e.owner, &e.group) {
            (Some(o), Some(g)) => format!("{o}:{g}"),
            (Some(o), None) => o.clone(),
            _ => String::new(),
        };
        row = row.child(mono(o).w(px(OWNER_COL_W)).flex_none().truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())));
    }
    row = row
        .child(mono(size).w(px(META_COL_W)).flex_none().text_right().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
        .child(ui(modified).w(px(META_COL_W)).flex_none().text_right().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())).tooltip(crate::start::tip(modified_full)))
        .child(
            dots
                .bg(rgb(if menu_open { pal::ACCENT_SOFT.get() } else { pal::DOCK.get() }))
                .hover_bg()
                .label(format!("More for {}", e.name))
                .test_id(&format!("dev-more-{}", e.name))
                .on_press({
                    let k = key.clone();
                    move || {
                        if devs.rt_with(&n2, |rt| rt.menu.as_deref() == Some(f2.as_str())) {
                            devs.update(&n2, |rt| rt.menu = None);
                        } else {
                            super::row_context(w, &n2, &k, &f2);
                        }
                    }
                })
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

/// Picks files or folders of this computer, then uploads them into `dir` of the Device.
fn upload_into(w: Ws, name: &str, dir: String, folders: bool) {
    let n = name.to_string();
    w.root.run(|| {
        spawn(async move {
            let dialog = if folders { nsh_core::file_dialog::OpenDialog::folders() } else { nsh_core::file_dialog::OpenDialog::files_and_folders() };
            let dialog = dialog.multiple(true).title("Upload to the Device").button_label("Upload");
            if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                super::upload_to(w, &n, paths, dir);
            }
        })
    });
}

/// The ⋯ menu of a file or folder.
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
    let ssh = is_ssh(devs, name);
    // What the menu acts on: the selection when this row is in it, else this row.
    let key = if is_dir { format!("{full}/") } else { full.to_string() };
    let ticks = devs.rt_with(name, picked);
    let targets: Vec<String> = if ticks.contains(&key) { ticks } else { vec![key.clone()] };
    let as_items = |v: &[String]| v.iter().map(|p| (p.clone(), p.ends_with('/'))).collect::<Vec<_>>();
    let (t_dl, t_dlto, t_del, t_perm) = (targets.clone(), targets.clone(), targets.clone(), as_items(&targets));
    let f = full.to_string();
    let mut m = view().w(px(ROW_MENU_W)).py(px(sp::XS)).rounded(px(radius::LG)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::BG.get())).test_id("dev-row-menu");
    let (a, b, c, d, e, g, h, i) = (n.clone(), n.clone(), n.clone(), n.clone(), n.clone(), n.clone(), n.clone(), n.clone());
    if is_dir {
        let (fa, fb, fc, fd, fe, ff, fg) = (f.clone(), f.clone(), f.clone(), f.clone(), f.clone(), f.clone(), f.clone());
        m = m.child(item("Open", "", false, true, "dev-m-open", Box::new(move || super::list(w, &a, &format!("{fa}/")))));
        if ssh {
            let nn = n.clone();
            m = m.child(item("Open in Shell", "cd", false, true, "dev-m-cd", Box::new(move || super::cd_shell(w, &nn, &format!("{ff}/")))));
        }
        m = m
            .child(item("Upload here…", "", false, true, "dev-m-upload", Box::new(move || upload_into(w, &b, format!("{fb}/"), false))))
            .child(item("Upload a folder here…", "", false, true, "dev-m-upload-folder", Box::new(move || upload_into(w, &i, format!("{fg}/"), true))))
            .child(sep())
            .child(item("Pick every log in it", "*.log", false, true, "dev-m-glob", Box::new(move || super::list(w, &c, &format!("{fc}/*.log")))))
            .child(sep())
            .child(item("Download", "folder", false, true, "dev-m-download", Box::new(move || super::download(w, &g, t_dl.clone()))))
            .child(item("Download to…", "", false, true, "dev-m-download-to", Box::new(move || super::download_to(w, &h, t_dlto.clone()))))
            .child(item("Copy path", "", false, true, "dev-m-copy-path", Box::new(move || {
                let _ = set_clipboard_text(fd.clone());
            })))
            .child(item("Rename…", "F2", false, true, "dev-m-rename", Box::new(move || devs.update(&e, |rt| rt.rename = Some(fe.clone())))));
    } else {
        let (fd, fe) = (f.clone(), f.clone());
        // Follow and Open a copy read the files of the targets (an archive is not followed).
        let files: Vec<String> = targets.iter().filter(|p| !p.ends_with('/')).cloned().collect();
        let live: Vec<String> = files.iter().filter(|p| !super::is_archive(p)).cloned().collect();
        let (follow, copy) = if files.len() > 1 {
            (format!("Follow {}", plural(live.len(), "file")), format!("Open {} as copies", files.len()))
        } else {
            ("Follow in a Log Space".to_string(), "Open a copy".to_string())
        };
        // Edit… leads and is bold: it is what a double click does. For one file of an SSH
        // Device that an editor can read.
        let copy_files = files.clone();
        if ssh {
            let (nn, ff) = (n.clone(), f.clone());
            let on = files.len() == 1 && !archive;
            m = m.child(
                row_btn()
                    .h(px(size::ROW_H))
                    .gap(px(sp::MD))
                    .px(px(sp::LG))
                    .opacity(if on { 1.0 } else { alpha::MUTED })
                    .test_id("dev-m-edit")
                    .on_press(move || {
                        devs.update(&nn, |rt| rt.menu = None);
                        if on {
                            super::open_default(w, &nn, &ff)
                        }
                    })
                    .child(ui("Edit…").flex_1().font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
                    .child(mono(if archive { "archive".to_string() } else { "⏎".to_string() }).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
            );
        }
        m = m
            .child(item(&copy, "", false, true, "dev-m-copy", Box::new(move || super::open_files(w, &b, copy_files.clone(), false))))
            .child(item(&follow, if archive && files.len() == 1 { "archive" } else { "" }, false, !live.is_empty(), "dev-m-follow", Box::new(move || super::open_files(w, &a, live.clone(), true))))
            .child(sep())
            .child(item("Download", "", false, true, "dev-m-download", Box::new(move || super::download(w, &g, t_dl.clone()))))
            .child(item("Download to…", "", false, true, "dev-m-download-to", Box::new(move || super::download_to(w, &h, t_dlto.clone()))))
            .child(item("Copy path", "", false, true, "dev-m-copy-path", Box::new(move || {
                let _ = set_clipboard_text(fd.clone());
            })))
            .child(item("Rename…", "F2", false, true, "dev-m-rename", Box::new(move || devs.update(&e, |rt| rt.rename = Some(fe.clone())))));
    }
    if ssh {
        let nn = n.clone();
        m = m.child(item("Permissions…", "", false, true, "dev-m-perms", Box::new(move || devs.update(&nn, |rt| rt.perms = Some(t_perm.clone())))));
    }
    m.child(sep()).child(item("Delete…", "", true, true, "dev-m-delete", Box::new(move || super::ask_delete(w, &d, t_del.clone()))))
}

fn transfers_panel(w: Ws, name: String) -> View {
    let devs = w.dev;
    let n = name.clone();
    // Edit…'s questions are asked here too: a file is saved while Transfers shows.
    view().flex_1().child(edit_box(w, &name)).child(dynamic(move || {
        let transfers = devs.rt_with(&n, |rt| rt.transfers.clone());
        let done = transfers.iter().filter(|t| t.finished).count();
        let editing = transfers.iter().filter(|t| t.editing).count();
        let running = transfers.len() - done - editing;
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
                    .child(ui(if editing > 0 { format!("{running} running · {done} done · {editing} editing") } else { format!("{running} running · {done} done") }).flex_1().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("dev-xsum"))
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
            // A file being edited: what it is, how its saves go, Stop.
            if t.editing {
                let (n, id) = (n.clone(), t.id);
                let state = if t.note.is_empty() { "Each save is uploaded".to_string() } else { t.note.clone() };
                v = v.child(
                    view()
                        .px(px(sp::XL))
                        .py(px(sp::MD))
                        .gap(px(sp::SM))
                        .border_b(px(1.0))
                        .border_color(rgb(pal::LINE_SOFT.get()))
                        .test_id(&format!("dev-x-{id}"))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(sp::SM))
                                .child(ui("✎").text_color(rgb(pal::ACCENT.get())))
                                .child(mono(t.what.clone()).flex_1().truncate().text_size(px(font::SM)).text_color(rgb(pal::FG.get())).label(t.what.clone())),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(sp::MD))
                                .child(ui(state).flex_1().min_w(px(0.0)).truncate().text_size(px(font::CAP)).text_color(rgb(if t.error.is_some() { pal::ERROR.get() } else { pal::HINT.get() })).test_id(&format!("dev-x-state-{id}")))
                                .child(
                                    pressable()
                                        .px(px(sp::SM))
                                        .rounded(px(radius::MD))
                                        .test_id(&format!("dev-x-stop-{id}"))
                                        .on_press(move || edit::stop(w, &n, id))
                                        .child(ui("Stop").text_size(px(font::CAP)).text_color(rgb(pal::ACCENT.get()))),
                                ),
                        ),
                );
                continue;
            }
            let pct = t.pct();
            let files = t.files.map(|(d, n)| format!(" · {d}/{n} files")).unwrap_or_default();
            let state = match (&t.error, t.finished) {
                _ if t.cancelled => format!("Cancelled{files}"),
                (Some(e), _) => format!("Failed: {e}"),
                (None, true) => format!("{}{files}", if t.up { "Uploaded" } else { "Saved" }),
                (None, false) if t.waiting || (t.done == 0 && t.files.is_none()) => "Waiting".to_string(),
                (None, false) => match (t.speed(super::now_ms()), t.files.is_some() && t.total > 0) {
                    (Some(b), true) => format!("{pct}%{files} · {}/{} · {}/s", format_bytes(t.done), format_bytes(t.total), format_bytes(b)),
                    (None, true) => format!("{pct}%{files} · {}/{}", format_bytes(t.done), format_bytes(t.total)),
                    (Some(b), false) => format!("{pct}%{files} · {} · {}/s", format_bytes(t.done), format_bytes(b)),
                    (None, false) => format!("{pct}%{files} · {}", format_bytes(t.done)),
                },
            };
            // Running or waiting: Cancel.
            let cancel = (!t.finished).then(|| {
                let (n, id) = (n.clone(), t.id);
                pressable()
                    .px(px(sp::SM))
                    .rounded(px(radius::MD))
                    .test_id(&format!("dev-x-cancel-{id}"))
                    .on_press(move || xfer::cancel(w, &n, id))
                    .child(ui("Cancel").text_size(px(font::CAP)).text_color(rgb(pal::ACCENT.get())))
            });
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
            let bar = if t.error.is_some() { pal::ERROR.get() } else if t.cancelled { pal::LINE.get() } else if t.finished { pal::OK_DOT.get() } else { pal::ACCENT.get() };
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
                            .child(reveal.unwrap_or_else(view))
                            .child(cancel.unwrap_or_else(view)),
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
