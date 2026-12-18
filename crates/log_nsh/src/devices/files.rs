//! The Device tab's right dock, like the log tab's: full height, one panel
//! at a time (Files, Transfers), picked in its footer (Files ⌘⌥1, Transfers
//! ⌘⌥2 with a dot while one runs, hide ⌘⌥B).
//!
//! Files: a toolbar (Upload and Download with their word; icons for New
//! folder, New file, Delete, Open in Shell, Follow the Shell's folder, Refresh), Up and Home
//! and the path (a folder, a file or a glob; what a glob does is said only
//! while one is typed), the dialogs that ask (Delete, a name taken), the
//! quick Filter, the list (sorted by its header, with
//! Permissions and Owner columns to turn on, a ⋯ menu per row, keys once it
//! was pressed), files and folders dropped on it upload, and the selection
//! with Open a copy and Follow. A double click (Enter) on a file Edits it
//! with the editor of this computer (`edit`).

use super::files_view::{self, SortKey};
use super::{Conn, DPanel, Devs, Rt, View as DView, adb_tab, base, edit, picked, xfer};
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
/// The most folders the path field suggests, and how long it waits before listing another folder.
const SUGGEST_MAX: usize = 8;
const SUGGEST_WAIT_MS: u64 = 300;
/// The suggestions' width at least: a folder name of about 24 letters.
const SUGGEST_W: f32 = 200.0;
/// How long the path field waits after losing focus before it turns back into the breadcrumb:
/// a press on a suggestion takes the focus first and is only a press a moment later.
const PATH_BLUR_WAIT_MS: u64 = 150;
/// A press on a suggestion not let go within this long is given up.
const PICK_ABORT_MS: u64 = 2000;
/// The path's breadcrumb and its field are the same box: the same border, and the same space before the first letter.
const PATH_PAD: f32 = sp::SM + sp::XXS;
/// The floating dialogs of Files: their width, and how much the panel behind them dims.
const DIALOG_W: f32 = 300.0;
const SCRIM_ALPHA: u32 = 0x66;
/// The list scrolls to the cursor's row once it is laid out.
const REVEAL_WAIT_MS: u64 = 30;
use std::path::PathBuf;

/// Toolbar icons (16×16, stroked).
mod tic {
    pub const UPLOAD: &str = "M8 12V3 M4.5 6.5L8 3l3.5 3.5 M3 13.5h10";
    pub const DOWNLOAD: &str = "M8 3v9 M4.5 8.5L8 12l3.5-3.5 M3 13.5h10";
    pub const NEW_FOLDER: &str = "M2 4.5h4.2l1.5 1.6H14v6.4H2z M8 7.5v3.5 M6.25 9.25h3.5";
    pub const DELETE: &str = "M3 4.5h10 M6 4.5V3h4v1.5 M4.5 4.5l.7 9h5.6l.7-9";
    pub const FOLLOW_CWD: &str = "M2 3h12v10H2z M4.5 6l2 2-2 2 M8 10.5h3.5";
    /// An eye: Show hidden files.
    pub const HIDDEN: &str = "M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z M8 6.2a1.8 1.8 0 1 0 0 3.6 1.8 1.8 0 0 0 0-3.6z";
    pub const REFRESH: &str = "M13 8a5 5 0 1 1-1.5-3.6 M13 2.5v3h-3";
    pub const TRANSFERS: &str = "M5 13V3 M2.5 5.5L5 3l2.5 2.5 M11 3v10 M8.5 10.5L11 13l2.5-2.5";
    pub const UP: &str = "M8 13V3 M4 7l4-4 4 4";
    pub const HOME: &str = "M2.5 7.5L8 3l5.5 4.5 M4 6.5V13h3v-3.5h2V13h3V6.5";
    pub const NEW_FILE: &str = "M4 1.8h5.2L12 4.6v9.6H4z M9 1.8v3h3 M8 7.5v4.5 M5.75 9.75h4.5";
    pub const SHELL_HERE: &str = "M2 4.5h4.2l1.5 1.6H14v6.4H2z M5.5 8l1.75 1.25L5.5 10.5 M8.5 10.5h2.5";
    pub const BACK: &str = "M10 3L5 8l5 5";
    pub const FORWARD: &str = "M6 3l5 5-5 5";
    pub const LINK: &str = "M6.5 9.5l3-3 M7 4.5l1-1a2.5 2.5 0 0 1 3.5 3.5l-1 1 M9 11.5l-1 1a2.5 2.5 0 0 1-3.5-3.5l1-1";
    /// A package: Install APK….
    pub const INSTALL: &str = "M8 1.8l5.5 2.7v7L8 14.2l-5.5-2.7v-7z M2.5 4.5L8 7.2l5.5-2.7 M8 7.2v7";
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

/// A `file:` URL of a drop, as a path of this computer.
fn path_of_uri(uri: &str) -> PathBuf {
    PathBuf::from(super::files_view::path_of_file_url(uri, cfg!(windows)))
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

/// A toolbar button with its icon and a word (Upload, Download): the
/// commands used most say what they do without a tooltip.
fn tool_text(path: &'static str, text: &'static str, tip: String, id: &'static str, enabled: bool, go: impl Fn() + 'static) -> View {
    row_btn()
        .h(px(size::BTN))
        .px(px(sp::SM))
        .gap(px(sp::XS))
        .rounded(px(radius::MD))
        .flex_none()
        .opacity(if enabled { 1.0 } else { alpha::MUTED })
        .bg(rgb(pal::DOCK.get()))
        .label(tip)
        .test_id(id)
        .on_press(move || {
            if enabled {
                go()
            }
        })
        .child(icon(path, size::ICON).text_color(rgb(pal::MUTED.get())))
        .child(ui(text).text_size(px(font::SM)).text_color(rgb(pal::FG2.get())))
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
            logcat_tick: rt.logcat_tick,
            menu: rt.menu.clone(),
            menu_at: rt.menu_at,
            dir_menu: rt.dir_menu,
            edit: rt.edit.clone(),
            follow_cwd: rt.follow_cwd,
            filter: rt.filter.clone(),
            cursor: rt.cursor.clone(),
            ..Rt::default()
        })
    })
}

/// Whether the Device `name` is reached over SSH (Edit…, Open in Shell).
fn is_ssh(devs: Devs, name: &str) -> bool {
    devs.get(name).is_some_and(|d| d.kind == Kind::Ssh)
}

/// Whether the Device `name` is an ADB one: the Logcat row, Install APK…,
/// and no Rename, New file or "Files follows the Shell's folder".
fn is_adb(devs: Devs, name: &str) -> bool {
    devs.get(name).is_some_and(|d| d.kind == Kind::Adb)
}

/// The keys of the list (`super::list_key`), bound only while the list was
/// the last thing pressed: a key typed in the Shell or a field is theirs.
fn list_keys(w: Ws, name: &str) {
    let apple = apple_keys();
    let mut keys: Vec<String> = [
        "up", "down", "shift+up", "shift+down", "home", "end", "pageup", "pagedown", "mod+space", "enter", "mod+down", "mod+up", "alt+up", "delete", "mod+backspace", "f2", "mod+a", "escape", "mod+c",
        "mod+f", "f5", "mod+l",
    ]
    .iter()
    .map(|k| k.to_string())
    .collect();
    // Backspace goes up off the Mac only; Back and Forward, Refresh as each platform does.
    // On the Mac ⌘Space is often Spotlight's: ⌥Space adds or takes a row too.
    if apple {
        keys.extend(["mod+[", "mod+]", "mod+r", "alt+space"].map(String::from));
    } else {
        keys.extend(["backspace", "alt+left", "alt+right"].map(String::from));
    }
    // Type-ahead: a letter, a digit, a dot or a dash goes to a name.
    keys.extend(('a'..='z').chain('0'..='9').chain(['.', '-']).map(|c| c.to_string()));
    for key in keys {
        let n = name.to_string();
        let opts = KeyOptions { when: When::NotEditing, repeat: matches!(key.as_str(), "up" | "down" | "shift+up" | "shift+down" | "pageup" | "pagedown"), ..KeyOptions::default() };
        let k = key.clone();
        on_key_with(&key, opts, move |_| {
            if k == "mod+l" {
                edit_path(&n);
            } else {
                super::list_key(w, &n, &k);
            }
        });
    }
}

fn files_panel(w: Ws, name: String) -> View {
    let files = files_of(w.dev, &name);
    let devs = w.dev;
    let (n, nk) = (name.clone(), name.clone());
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .test_id("dev-files-panel")
        .child(when(move || devs.list_on.get().as_deref() == Some(nk.as_str()), move || {
            list_keys(w, &n);
            view()
        }))
        .child(toolbar(w, &name, files))
        .child(path_row(w, &name))
        .child(list_box(w, &name, files))
        .child(selection(w, &name, files))
        .child(ask_delete(w, &name))
        .child(clash_box(w, &name))
        .child(edit_box(w, &name))
        .child(big_box(w, &name))
}

/// The icon-only toolbar: Upload, Download, New folder, New file, Delete;
/// then Open in Shell, Follow the Shell's folder, Refresh.
fn toolbar(w: Ws, name: &str, files: Memo<Rt>) -> impl IntoElement {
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
        let adb = is_adb(devs, &n);
        let nin = n.clone();
        view()
            .h(px(size::TITLE_BAR_H))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(sp::XXS))
            .px(px(sp::MD))
            .border_b(px(1.0))
            .border_color(rgb(pal::CELL_LINE.get()))
            .child(tool_text(tic::UPLOAD, "Upload", format!("Upload files or folders from this computer to {dir} — or drop them on the list"), "dev-upload", true, move || {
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
            .child(tool_text(
                tic::DOWNLOAD,
                "Download",
                if names.is_empty() { "Select files or folders to download them".to_string() } else { format!("Download {} to the Download folder", names.join(", ")) },
                "dev-download",
                !picks.is_empty(),
                move || super::download(w, &b, picks.clone()),
            ))
            .child(tool(tic::NEW_FOLDER, "New folder".to_string(), "dev-mkdir", true, false, {
                let n = n.clone();
                move || super::start_new(w, &n, true)
            }))
            // `adb` has no way to make an empty file (Files makes folders, as it deletes).
            .child(if adb {
                view()
            } else {
                tool(tic::NEW_FILE, "New file".to_string(), "dev-newfile", true, false, {
                    let n = n.clone();
                    move || super::start_new(w, &n, false)
                })
            })
            .child(tool(
                tic::DELETE,
                if names.is_empty() { "Select files or folders to delete them".to_string() } else { format!("Delete {} selected — asks first", names.len()) },
                "dev-delete",
                !picks2.is_empty(),
                false,
                move || super::ask_delete(w, &e, picks2.clone()),
            ))
            // Install APK…: an ADB Device's, and no other Connection Type's.
            .child(if adb {
                tool(tic::INSTALL, format!("Install APK… on {nin}: pick one or more .apk files; each is a Transfer"), "dev-install", true, false, move || install_apks(w, &nin))
            } else {
                view()
            })
            .child(spacer())
            .child(if ssh {
                tool(tic::SHELL_HERE, format!("Open in Shell: types cd {dir2} into the Shell, as if you typed it"), "dev-cd-here", true, false, {
                    let n = n.clone();
                    move || super::cd_shell(w, &n, &dir2)
                })
            } else {
                view()
            })
            // Over ADB Files does not follow the Shell's folder (the shell's folder is not asked of the phone).
            .child(if adb {
                view()
            } else {
                tool(
                    tic::FOLLOW_CWD,
                    if rt.follow_cwd { "Files follows the Shell’s folder — click to stop".to_string() } else { "Make Files follow the Shell’s folder".to_string() },
                    "dev-follow-cwd",
                    true,
                    rt.follow_cwd,
                    move || {
                        devs.update(&c, |rt| rt.follow_cwd = !rt.follow_cwd);
                        super::sync_cwd(w, &c, true);
                    },
                )
            })
            .child({
                let shown = devs.fview.get().hidden;
                tool(
                    tic::HIDDEN,
                    if shown { "Hidden files show — click to hide them".to_string() } else { "Show hidden files (names starting with a dot)".to_string() },
                    "dev-hidden",
                    true,
                    shown,
                    move || {
                        let mut v = devs.fview.get_untracked();
                        v.hidden = !v.hidden;
                        devs.fview.set(v);
                        v.save();
                    },
                )
            })
            .child(tool(tic::REFRESH, format!("Refresh  {}", crate::palette_ui::key_label(if apple_keys() { "mod+r" } else { "f5" })), "dev-refresh", true, false, move || super::refresh(w, &d)))
    })
}

/// Install APK…: picks one or more `.apk` files on this computer; each is a Transfer "Install <name>".
fn install_apks(w: Ws, name: &str) {
    let n = name.to_string();
    w.root.run(|| {
        spawn(async move {
            // A test answers for the native dialog: `LOG_NSH_APK_PICK` names a file that lists the paths, one a line.
            #[cfg(any(test, feature = "testing"))]
            {
                if let Some(paths) = test_picked_apks() {
                    super::install(w, &n, paths);
                    return;
                }
            }
            let dialog = nsh_core::file_dialog::OpenDialog::files()
                .multiple(true)
                .title("Install APK")
                .button_label("Install")
                .filter(nsh_core::file_dialog::FileFilter::new("Android apps", ["apk"]));
            if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                super::install(w, &n, paths);
            }
        })
    });
}

/// What a test picked for Install APK…: the paths listed in the file `LOG_NSH_APK_PICK` names (read when the icon is pressed).
#[cfg(any(test, feature = "testing"))]
fn test_picked_apks() -> Option<Vec<PathBuf>> {
    let file = std::env::var_os("LOG_NSH_APK_PICK")?;
    let text = std::fs::read_to_string(file).ok()?;
    let paths: Vec<PathBuf> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect();
    (!paths.is_empty()).then_some(paths)
}

/// The last part of a path (`app.log`, `old/`).
fn short(p: &str) -> String {
    let name = p.trim_end_matches('/').rsplit('/').next().unwrap_or(p);
    if p.ends_with('/') { format!("{name}/") } else { name.to_string() }
}

thread_local! {
    /// Whether each Device's path shows as a field (else its breadcrumb): ⌘L sets it.
    static PATH_EDIT: std::cell::RefCell<std::collections::HashMap<String, Signal<bool>>> = Default::default();
}

/// ⌘L: the path becomes a field, the whole path selected.
fn edit_path(name: &str) {
    if let Some(s) = PATH_EDIT.with(|m| m.borrow().get(name).copied()) {
        s.set(true);
    }
}

/// The folders a path being typed can go on with: those of its folder whose
/// name starts with what follows the last `/`, any case. A hidden folder is
/// suggested when hidden files show, or once a dot is typed.
fn suggestions(typed: &str, folders: &[String], show_hidden: bool) -> Vec<String> {
    let dir = device::dir_of(typed);
    let part = typed[dir.len().min(typed.len())..].to_lowercase();
    let hidden_ok = show_hidden || part.starts_with('.');
    folders.iter().filter(|f| (hidden_ok || !files_view::is_hidden(f)) && f.to_lowercase().starts_with(&part) && f.to_lowercase() != part).take(SUGGEST_MAX).cloned().collect()
}

/// The path: a breadcrumb whose parts go to their folder; a click on it or
/// ⌘L makes it a field where a folder goes there on Enter, a file selects
/// it, a glob picks what it matches (at once, in this folder). Back,
/// Forward, Up and Home before it.
fn path_row(w: Ws, name: &str) -> View {
    let devs = w.dev;
    let n = name.to_string();
    let editing = signal(false);
    PATH_EDIT.with(|m| m.borrow_mut().insert(n.clone(), editing));
    let path_sig = signal(devs.rt_with(&n, |rt| rt.path.clone()));
    let n2 = n.clone();
    // Files moves by itself (a folder clicked, the Shell's folder): the field follows.
    let follow_path = computed(move || devs.rt_with(&n2, |rt| rt.path.clone()));
    effect(move || {
        let p = follow_path.get();
        if path_sig.get_untracked() != p && !editing.get_untracked() {
            path_sig.set(p);
        }
    });
    // The folders of another folder being typed, listed once it stops for a moment.
    let other: Signal<Option<(String, Vec<String>)>> = signal(None);
    let seq = signal(0u64);
    // A suggestion is being pressed: the focus left the field for it, and the field stays until the press is done.
    let picking = signal(false);
    let (n3, n5) = (n.clone(), n.clone());
    let nav = computed(move || devs.rt_with(&n5, |rt| (rt.dir.clone(), !rt.back.is_empty(), !rt.fwd.is_empty())));
    let nh = n.clone();
    let typed = {
        let n = n.clone();
        move |s: &str| {
            path_sig.set(s.to_string());
            let cur = devs.rt_with(&n, |rt| rt.dir.clone());
            let dir = device::dir_of(s);
            if dir == cur {
                // In this folder: a glob dims what it does not match at once.
                devs.update(&n, |rt| rt.path = s.to_string());
            } else if other.with_untracked(|o| o.as_ref().map(|o| o.0.as_str()) != Some(dir.as_str())) {
                let g = seq.get_untracked() + 1;
                seq.set(g);
                let n = n.clone();
                set_timeout(std::time::Duration::from_millis(SUGGEST_WAIT_MS), move || {
                    if seq.get_untracked() != g {
                        return;
                    }
                    let Some(d) = devs.get(&n) else { return };
                    w.root.run(|| {
                        spawn(async move {
                            let d2 = dir.clone();
                            if let Ok(Ok(v)) = blocking(move || device::remote().list(&d, &d2)).await {
                                other.set(Some((dir, v.into_iter().filter(|e| e.is_dir).map(|e| e.name).collect())));
                            }
                        })
                    });
                });
            }
        }
    };
    let field = {
        let n = n.clone();
        let typed = typed.clone();
        move || {
            let before = devs.rt_with(&n, |rt| rt.path.clone());
            path_sig.set(before.clone());
            picking.set(false);
            let shown = computed({
                let n = n.clone();
                move || {
                    let s = path_sig.get();
                    let dir = device::dir_of(&s);
                    let folders: Vec<String> = devs.rt_with(&n, |rt| {
                        if rt.dir == dir {
                            match &rt.entries {
                                Some(Ok(v)) => v.iter().filter(|e| e.is_dir).map(|e| e.name.clone()).collect(),
                                _ => Vec::new(),
                            }
                        } else {
                            other.with(|o| o.as_ref().filter(|o| o.0 == dir).map(|o| o.1.clone()).unwrap_or_default())
                        }
                    });
                    suggestions(&s, &folders, devs.fview.get().hidden)
                }
            });
            let anchor = element_ref();
            let complete = {
                let typed = typed.clone();
                let anchor = anchor.clone();
                move |pick: &str| {
                    let s = path_sig.get_untracked();
                    typed(&format!("{}{pick}/", device::dir_of(&s)));
                    // A press on a suggestion took the focus: the field has it back, the caret at the end, to go on typing.
                    picking.set(false);
                    anchor.focus();
                    let end = path_sig.get_untracked().encode_utf16().count() as u32;
                    anchor.set_selection(end, end);
                }
            };
            // Tab takes the first folder suggested.
            on_key_with("tab", KeyOptions { when: When::Always, ..KeyOptions::default() }, {
                let complete = complete.clone();
                move |_| {
                    if let Some(first) = shown.get_untracked().first() {
                        complete(first);
                    }
                }
            });
            let (na, nb, nc, nd) = (n.clone(), n.clone(), n.clone(), n.clone());
            let typed2 = typed.clone();
            let before2 = before.clone();
            let np = n.clone();
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    input()
                        .element_ref(&anchor)
                        .h(px(size::ROW_H))
                        .px(px(PATH_PAD))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(rgb(pal::ACCENT_BORDER.get()))
                        .bg(rgb(pal::BG.get()))
                        .font_family(crate::kit::mono_family())
                        .text_size(px(font::SM))
                        .placeholder("/var/log/…")
                        .label("Type a folder and press Enter to go there, a file to select it, or a glob such as /var/log/api/*.log. Tab completes a folder, Esc goes back.")
                        .value(path_sig)
                        .auto_focus(true)
                        .select_text_on_focus(true)
                        .on_focus(move || {
                            super::set_list_focus(devs, &na, false);
                            super::set_path_focus(&na, true)
                        })
                        .on_blur(move || {
                            super::set_path_focus(&nb, false);
                            // Later, and not while a suggestion is pressed: its press would find it gone.
                            let nb = nb.clone();
                            set_timeout(std::time::Duration::from_millis(PATH_BLUR_WAIT_MS), move || {
                                if !picking.get_untracked() && !super::path_focus(&nb) {
                                    editing.set(false);
                                }
                            });
                        })
                        .on_change(move |s: &str| {
                            // Only edits made while the field has focus count: the
                            // Terminal's hidden input can report stray edits to it.
                            if super::path_focus(&nc) {
                                typed2(s);
                            }
                        })
                        .on_key_press(move |k: &str| {
                            if k.eq_ignore_ascii_case("escape") {
                                let b = before2.clone();
                                devs.update(&nd, |rt| rt.path = b.clone());
                                path_sig.set(b);
                                editing.set(false);
                            }
                        })
                        .on_submit(move |s: &str| {
                            editing.set(false);
                            super::list(w, &n, s);
                        })
                        .test_id("dev-path"),
                )
                .child(dynamic(move || {
                    let v = shown.get();
                    if v.is_empty() {
                        return view();
                    }
                    let complete = complete.clone();
                    let np = np.clone();
                    view().child(
                        overlay().anchor(&anchor).placement(Placement::Bottom).align(Align::Start).offset(Points(sp::XXS)).child(
                            view()
                                .min_w(px(SUGGEST_W))
                                .py(px(sp::XS))
                                .rounded(px(radius::LG))
                                .border_1()
                                .border_color(rgb(pal::LINE.get()))
                                .bg(rgb(pal::BG.get()))
                                .test_id("dev-path-suggest")
                                .children(v.into_iter().enumerate().map(move |(i, f)| {
                                    let complete = complete.clone();
                                    let f2 = f.clone();
                                    let np = np.clone();
                                    row_btn()
                                        .h(px(size::ROW_H))
                                        .gap(px(sp::SM))
                                        .px(px(sp::LG))
                                        .focusable(false)
                                        .test_id(&format!("dev-suggest-{f}"))
                                        .on_press_down(move || {
                                            picking.set(true);
                                            // A press let go elsewhere picks nothing: the field then goes back to the breadcrumb.
                                            let np = np.clone();
                                            set_timeout(std::time::Duration::from_millis(PICK_ABORT_MS), move || {
                                                if picking.get_untracked() && !super::path_focus(&np) {
                                                    picking.set(false);
                                                    editing.set(false);
                                                }
                                            });
                                        })
                                        .on_press(move || complete(&f2))
                                        .child(icon(ic::FOLDER, size::ICON_SM).text_color(rgb(pal::MUTED.get())))
                                        .child(mono(format!("{f}/")).flex_1().text_size(px(font::SM)).text_color(rgb(pal::FG.get())))
                                        .child(mono(if i == 0 { "Tab" } else { "" }).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
                                })),
                        ),
                    )
                }))
        }
    };
    let crumbs = {
        let n = n.clone();
        move || {
            let p = path_sig.get();
            let dir = device::dir_of(&p);
            let last = p[dir.len().min(p.len())..].to_string();
            let mut row = pressable()
                .flex_1()
                .min_w(px(0.0))
                .h(px(size::ROW_H))
                .flex_row()
                .items_center()
                .gap(px(sp::XXS))
                .px(px(PATH_PAD - sp::XXS))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(rgb(pal::LINE.get()))
                .bg(rgb(pal::BG.get()))
                .overflow_hidden()
                .label(format!("{p} — click or {} to type a path", crate::palette_ui::key_label("mod+l")))
                .test_id("dev-path")
                .on_press(move || editing.set(true));
            let seg = |label: String, to: String, id: String| {
                let n = n.clone();
                pressable()
                    .flex_none()
                    .px(px(sp::XXS))
                    .rounded(px(radius::SM))
                    .hover_bg()
                    .test_id(&id)
                    .on_press(move || super::list(w, &n, &to))
                    .child(mono(label).text_size(px(font::SM)).text_color(rgb(pal::FG2.get())))
            };
            row = row.child(seg("/".to_string(), "/".to_string(), "dev-crumb-root".to_string()));
            let mut at = String::from("/");
            for part in dir.trim_matches('/').split('/').filter(|s| !s.is_empty()) {
                at.push_str(part);
                at.push('/');
                row = row.child(seg(part.to_string(), at.clone(), format!("dev-crumb-{part}"))).child(mono("›").text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())));
            }
            if !last.is_empty() {
                row = row.child(mono(last).truncate().text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())).test_id("dev-crumb-last"));
            }
            row
        }
    };
    let (nb, nf) = (n.clone(), n.clone());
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
                .child(dynamic(move || {
                    let (_, back, fwd) = nav.get();
                    let (nb, nf) = (nb.clone(), nf.clone());
                    let (kb, kf) = if apple_keys() { ("mod+[", "mod+]") } else { ("alt+left", "alt+right") };
                    view()
                        .flex_row()
                        .gap(px(sp::XXS))
                        .child(tool(tic::BACK, format!("Back  {}", crate::palette_ui::key_label(kb)), "dev-back", back, false, move || super::go_back(w, &nb)))
                        .child(tool(tic::FORWARD, format!("Forward  {}", crate::palette_ui::key_label(kf)), "dev-forward", fwd, false, move || super::go_forward(w, &nf)))
                }))
                // Kept at `/`, disabled: the path field does not move (ticket 23, row 8).
                .child(dynamic(move || {
                    let n = n3.clone();
                    let up = nav.get().0 != "/";
                    tool(tic::UP, if up { "Up one folder".to_string() } else { "At the top folder".to_string() }, "dev-up", up, false, move || super::go_up(w, &n))
                }))
                .child(tool(tic::HOME, "Home folder".to_string(), "dev-home", true, false, move || super::go_home(w, &nh)))
                .child(dynamic(move || if editing.get() { untracked(field.clone()) } else { untracked(crumbs.clone()) }))
                // The Filter opens in this row, where its button was (as Explorer's search box
                // beside the path): the list below does not move.
                .child(dynamic({
                    let n = n.clone();
                    let n2 = n.clone();
                    let filtering = computed(move || devs.rt_with(&n2, |rt| rt.filter.is_some()));
                    move || {
                        let n = n.clone();
                        if filtering.get() {
                            return untracked(|| filter_field(w, &n));
                        }
                        tool(ic::SEARCH, format!("Filter names  {}", crate::palette_ui::key_label("mod+f")), "dev-files-filter-toggle", true, false, move || {
                            devs.update(&n, |rt| rt.filter = Some(String::new()))
                        })
                    }
                })),
        )
        // One line, always there and always as high: what runs (Deleting…, a
        // folder waited on), else what the field does or what a glob does while
        // one is typed. Nothing comes or goes above the list, so it never moves
        // (ticket 23, row 9).
        .child({
            let nd = n.clone();
            let status = computed(move || devs.rt_with(&nd, |rt| (rt.deleting, rt.waiting_logs.clone())));
            let nn = n.clone();
            view().flex_none().h(px(HINT_H)).flex_row().items_center().child(dynamic(move || {
                let line = |s: String| ui(s).flex_1().min_w(px(0.0)).truncate().text_size(px(font::CAP));
                let (deleting, waiting) = status.get();
                if let Some((done, of)) = deleting {
                    let n = nn.clone();
                    return view()
                        .flex_1()
                        .flex_row()
                        .items_center()
                        .gap(px(sp::SM))
                        .test_id("dev-deleting")
                        .child(line(format!("Deleting… {done}/{of}")).text_color(rgb(pal::ERROR.get())))
                        .child(text_btn("Stop", "dev-delete-stop", move || xfer::stop_delete(&n)));
                }
                if let Some(dir) = waiting.first().cloned() {
                    let n = nn.clone();
                    let more = if waiting.len() > 1 { format!(" and {} more", waiting.len() - 1) } else { String::new() };
                    return view()
                        .flex_1()
                        .flex_row()
                        .items_center()
                        .gap(px(sp::SM))
                        .test_id("dev-waiting-logs")
                        .label(format!("Follows them once a .log file is in {dir}"))
                        .child(line(format!("Waiting for *.log in {dir}…{more}")).text_color(rgb(pal::FG2.get())))
                        .child(text_btn("Cancel", "dev-waiting-cancel", move || super::stop_waiting_logs(w, &n, &dir)));
                }
                let hint = |s: &str, id: &str| view().flex_1().min_w(px(0.0)).test_id(id).child(line(s.to_string()).text_color(rgb(pal::HINT.get())));
                if device::is_glob(&path_sig.get()) {
                    hint("A glob: every file of the folder it matches is picked.", "dev-glob-hint")
                } else if editing.get() {
                    hint("Enter goes there; Tab completes a folder; Esc goes back.", "dev-path-hint")
                } else {
                    hint("A folder lists it, a file selects it, a glob picks what it matches.", "dev-path-hint")
                }
            }))
        })
}

/// A dialog of Files (Delete?, a name taken): its card.
fn ask_box(id: &str, danger: bool) -> View {
    view()
        .w(px(DIALOG_W))
        .max_w(percentage(0.9))
        .p(px(sp::LG))
        .gap(px(sp::MD))
        .rounded(px(radius::LG))
        .border_1()
        .border_color(rgb(if danger { pal::ERROR.get() } else { pal::LINE.get() }))
        .bg(rgb(pal::BG.get()))
        .test_id(id)
}

/// A dialog floating in the middle of Files: the panel behind it dims and
/// takes no click or key; the Shell beside it still works.
fn float(card: View) -> View {
    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .items_center()
        .justify_center()
        .bg(rgba((pal::DOCK.get() << 8) | SCRIM_ALPHA))
        .on_press(|| {})
        .on_context_menu(|_: &ContextMenuEvent| {})
        .test_id("dev-dialog")
        .child(card)
}

/// A size and a time, as a dialog says them: `2.1 KB · 2026-12-17 10:20`.
fn meta_text(size: u64, modified: Option<u64>) -> String {
    let at = modified.and_then(|s| chrono::DateTime::from_timestamp(s as i64, 0)).map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string());
    match at {
        Some(t) => format!("{} · {t}", format_bytes(size)),
        None => format_bytes(size),
    }
}

/// The size and time of a file of this computer.
fn local_meta(p: &std::path::Path) -> Option<(u64, Option<u64>)> {
    let m = std::fs::metadata(p).ok()?;
    let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
    Some((m.len(), at))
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
        let ok = {
            let n = n.clone();
            move || {
                if let Some(v) = devs.rt_with(&n, |rt| rt.asking.clone()) {
                    devs.update(&n, |rt| rt.asking = None);
                    super::delete(w, &n, v);
                }
            }
        };
        let cancel = {
            let n = n.clone();
            move || devs.update(&n, |rt| rt.asking = None)
        };
        super::set_dialog(&n, ok, cancel);
        float(ask_box("dev-delete-ask", true)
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
            ))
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
        let n0 = n.clone();
        let go = move |choice: xfer::Choice| {
            let n = n.clone();
            move || xfer::answer_clash(w, &n, choice, all.get_untracked())
        };
        // Enter keeps both (nothing is lost); Overwrite takes a click.
        super::set_dialog(&n0, go(xfer::Choice::KeepBoth), go(xfer::Choice::Skip));
        // The copy there now and the one coming: their size and time.
        let (there, coming) = if c.up { (c.remote_meta, local_meta(&c.local)) } else { (local_meta(&c.local), c.remote_meta) };
        let line = |label: &str, m: Option<(u64, Option<u64>)>, id: &str| {
            view()
                .flex_row()
                .gap(px(sp::SM))
                .child(ui(label.to_string()).w(px(PERM_WHO_W)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())))
                .child(mono(m.map(|(s, t)| meta_text(s, t)).unwrap_or_else(|| "—".to_string())).text_size(px(font::SM)).text_color(rgb(pal::FG2.get())).test_id(id))
        };
        let mut b = ask_box("dev-clash", false)
            .child(ui(format!("{file} already exists in {dir}")).text_size(px(font::MONO)).text_color(rgb(pal::FG.get())).whitespace_normal().test_id("dev-clash-text"))
            .child(line("There", there, "dev-clash-there"))
            .child(line("New", coming, "dev-clash-new"));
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
        float(b.child(
            view()
                .flex_row()
                .gap(px(sp::SM))
                .child(super::tab::button("Keep both", "dev-clash-both", true, go(xfer::Choice::KeepBoth)))
                .child(super::tab::button("Overwrite", "dev-clash-over", false, go(xfer::Choice::Overwrite)))
                .child(super::tab::button("Skip", "dev-clash-skip", false, go(xfer::Choice::Skip))),
        ))
    })
}

/// Edit…'s questions, the first one: a file changed on the Device since it
/// was opened (Overwrite, Keep server's, Save as), or changes not uploaded
/// when it is stopped or its tab closes (Upload, Discard, Keep editing). A
/// dialog over Files and over Transfers: an edit is saved while either shows.
/// Enter is its main button; Esc leaves a conflict asked (nothing is
/// written) and is Keep editing for the other.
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
                super::set_dialog(&n, go(edit::Answer::Overwrite), || {});
                let copy = super::files_view::keep_both_name(&file, |_| false);
                float(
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
                        ),
                )
            }
            edit::AskKind::Unsaved => {
                super::set_dialog(&n, go(edit::Answer::Upload), go(edit::Answer::KeepEditing));
                float(
                    ask_box("dev-edit-unsaved", false)
                        .child(ui(format!("{file} has changes not uploaded to {dn}")).text_size(px(font::MONO)).text_color(rgb(pal::FG.get())).whitespace_normal().test_id("dev-edit-unsaved-text"))
                        .child(
                            view()
                                .flex_row()
                                .gap(px(sp::SM))
                                .child(super::tab::button("Upload", "dev-edit-upload", true, go(edit::Answer::Upload)))
                                .child(super::tab::button("Discard", "dev-edit-discard", false, go(edit::Answer::Discard)))
                                .child(super::tab::button("Keep editing", "dev-edit-keep", false, go(edit::Answer::KeepEditing))),
                        ),
                )
            }
        }
    })
}

/// A file too big to Edit: "app.log is 1.2 GB. Open a copy here instead?"
/// Enter opens the copy; Esc asks no more and does nothing.
fn big_box(w: Ws, name: &str) -> impl IntoElement {
    let devs = w.dev;
    let n = name.to_string();
    let big = computed(move || devs.rt_with(&n, |rt| rt.big.clone()));
    let n = name.to_string();
    dynamic(move || {
        let Some((path, size)) = big.get() else { return view() };
        let (a, b, c, d) = (n.clone(), n.clone(), n.clone(), n.clone());
        super::set_dialog(&n, move || super::answer_big(w, &a, false), move || devs.update(&d, |rt| rt.big = None));
        float(
            ask_box("dev-edit-big", false)
                .child(ui(format!("{} is {}. Open a copy here instead?", base(&path), format_bytes(size))).text_size(px(font::MONO)).text_color(rgb(pal::FG.get())).whitespace_normal().test_id("dev-edit-big-text"))
                .child(
                    view()
                        .flex_row()
                        .gap(px(sp::SM))
                        .child(super::tab::button("Open a copy", "dev-edit-big-copy", true, move || super::answer_big(w, &b, false)))
                        .child(super::tab::button("Edit anyway", "dev-edit-big-edit", false, move || super::answer_big(w, &c, true))),
                ),
        )
    })
}

/// The quick Filter, open in the path row where its button was: narrows
/// the list to names holding what is typed; × or Esc closes it.
fn filter_field(w: Ws, name: &str) -> View {
    let devs = w.dev;
    let n = name.to_string();
    let text_sig = signal(devs.rt_with(&n, |rt| rt.filter.clone().unwrap_or_default()));
    let (n1, n2, n3, n4) = (n.clone(), n.clone(), n.clone(), n.clone());
    view()
        .w(px(FILTER_W))
        .max_w(percentage(0.45))
        .flex_none()
        .h(px(size::ROW_H))
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .pl(px(sp::SM))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::ACCENT_BORDER.get()))
        .bg(rgb(pal::BG.get()))
        .child(icon(ic::SEARCH, size::ICON_SM).text_color(rgb(pal::MUTED.get())))
        .child(
            input()
                .flex_1()
                .min_w(px(0.0))
                .h(px(size::ROW_H - 2.0))
                .font_family(crate::kit::mono_family())
                .text_size(px(font::SM))
                .placeholder("Filter names")
                .label("Shows only the names holding this, any case. Esc closes it.")
                .value(text_sig)
                .auto_focus(true)
                .on_focus(move || super::set_list_focus(devs, &n3, false))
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
        .child(
            box_btn(size::BTN_SM, size::BTN_SM, radius::MD)
                .label("Close the Filter")
                .test_id("dev-files-filter-close")
                .on_press(move || devs.update(&n4, |rt| rt.filter = None))
                .child(icon(ic::CLOSE, size::ICON_SM).text_color(rgb(pal::MUTED.get()))),
        )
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
        // The Logcat row of an ADB Device, ticked: read live with the files, first.
        let logcat = rt.logcat_tick;
        let reads = picks.len() + usize::from(logcat);
        let what = if logcat {
            let named: Vec<String> = std::iter::once("logcat".to_string()).chain(names.iter().cloned()).collect();
            format!("{} selected: {}", named.len(), named.join(", "))
        } else if all.is_empty() {
            "Select files, or type a glob, to read them".to_string()
        } else if glob {
            format!("{} in {} — {} now", &rt.path[rt.dir.len()..], rt.dir, plural(picks.len(), "file"))
        } else if picks.len() < all.len() {
            format!("{} selected · {} to read", all.len(), plural(picks.len(), "file"))
        } else {
            format!("{} selected: {}", names.len(), names.join(", "))
        };
        // Follow reads the Logcat and the files; Open a copy only the files.
        let live = rt.conn == Conn::On && reads > 0;
        let copy_live = rt.conn == Conn::On && !picks.is_empty();
        let (a, b, c) = (n.clone(), n.clone(), n.clone());
        let picks_shown = !all.is_empty() || logcat;
        let follow = match (logcat, picks.len()) {
            (false, 0) => "Follow".to_string(),
            (false, k) => format!("Follow {}", plural(k, "file")),
            (true, 0) => "Follow logcat".to_string(),
            (true, k) => format!("Follow logcat and {}", plural(k, "file")),
        };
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
                    .child(spacer())
                    .child(
                        super::tab::button("Open a copy", "dev-copy", false, move || {
                            if copy_live {
                                super::open_files(w, &a, p1.clone(), false)
                            }
                        })
                        .opacity(if copy_live { 1.0 } else { alpha::DIM }),
                    )
                    .child(
                        super::tab::button(follow, "dev-follow", true, move || {
                            if live {
                                if logcat {
                                    super::follow_sources(w, &b, p2.clone(), true)
                                } else {
                                    super::open_files(w, &b, p2.clone(), true)
                                }
                            }
                        })
                        .opacity(if live { 1.0 } else { alpha::DIM }),
                    ),
            )
    })
}

/// The name-taken dialog: the width of a line's label (There, New).
const PERM_WHO_W: f32 = 52.0;
/// The header's Columns menu.
const COLS_MENU_W: f32 = 180.0;
/// The Filter field in the path row.
const FILTER_W: f32 = 160.0;
/// The line under the path: as high whatever it says (a hint, Deleting…, a folder waited on).
const HINT_H: f32 = 18.0;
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
    // The row the keys move: the list scrolls to it when it changes.
    let cur = element_ref();
    let last_cursor: std::rc::Rc<std::cell::RefCell<Option<String>>> = Default::default();
    let devs = w.dev;
    // An ADB Device: the Logcat row's App field. Its text and the apps found for it are made
    // here, not in the region: the list is made again on a tick, the typing stays.
    let adb = is_adb(devs, name);
    let logcat_app = signal(devs.rt_with(name, |rt| rt.adb.app.clone()));
    let logcat_apps: Signal<Vec<String>> = signal(Vec::new());
    if adb {
        let na = name.to_string();
        let listed = computed(move || devs.rt_with(&na, |rt| match &rt.adb.apps {
            Some(Ok(v)) => v.clone(),
            _ => Vec::new(),
        }));
        // The Device's default app lands in the field when connecting has set it.
        let nd = name.to_string();
        effect(move || {
            let v = devs.rt_with(&nd, |rt| rt.adb.app.clone());
            if logcat_app.get_untracked() != v {
                logcat_app.set(v);
            }
        });
        // The apps are offered once something is typed: not under the row of every folder.
        effect(move || {
            let typed = logcat_app.get();
            let all = listed.get();
            logcat_apps.set(if typed.trim().is_empty() { Vec::new() } else { all });
        });
    }
    dynamic(move || {
        let rt = files.get();
        if *last_cursor.borrow() != rt.cursor {
            *last_cursor.borrow_mut() = rt.cursor.clone();
            if rt.cursor.is_some() {
                let cur = cur.clone();
                set_timeout(std::time::Duration::from_millis(REVEAL_WAIT_MS), move || {
                    cur.reveal(nsh_core::RevealOptions::default().vertical(nsh_core::ScrollAlignment::Nearest).animated(false));
                });
            }
        }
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
        // The Logcat: the first row of every folder of an ADB Device, before what the folder holds.
        if adb {
            v = v.child(logcat_row(w, &n, &rt, &more, logcat_app, logcat_apps));
        }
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
            None if rt.edit.is_some() => {}
            None => v = v.child(text("Listing…").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL)).py(px(sp::SM))),
            Some(Err(e)) => v = v.child(text(format!("Could not list {}: {e}", rt.dir)).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::ERROR.get())).px(px(sp::XL)).py(px(sp::SM)).test_id("dev-list-error")),
            Some(Ok(entries)) => {
                let filter = rt.filter.clone().unwrap_or_default();
                let rows: Vec<&FileEntry> = files_view::sorted(entries, fv).into_iter().filter(|e| files_view::kept(&e.name, &filter)).collect();
                if entries.is_empty() {
                    v = v.child(text("This folder is empty.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL)).py(px(sp::SM)));
                } else if rows.is_empty() && filter.trim().is_empty() && !fv.hidden {
                    // Everything here is hidden: say so, so the folder does not look empty.
                    v = v.child(text("Only hidden files here. Press the eye in the toolbar to show them.").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL)).py(px(sp::SM)).test_id("dev-files-only-hidden"));
                } else if rows.is_empty() {
                    v = v.child(text(format!("No names contain “{}”", filter.trim())).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL)).py(px(sp::SM)).test_id("dev-files-filter-none"));
                }
                let picks = picked(&rt);
                let glob = device::is_glob(&rt.path);
                if let Some(ed) = rt.edit.as_ref().filter(|e| !matches!(e.kind, super::EditKind::Rename(_))) {
                    v = v.child(edit_row(w, &n, ed, matches!(ed.kind, super::EditKind::NewFolder)));
                }
                for e in rows {
                    let full = format!("{}{}", rt.dir, e.name);
                    match rt.edit.as_ref() {
                        Some(ed) if matches!(&ed.kind, super::EditKind::Rename(p) if *p == full) => v = v.child(edit_row(w, &n, ed, e.is_dir)),
                        _ => v = v.child(file_row(w, &n, &rt, e, &picks, glob, fv, &more, &cur)),
                    }
                }
            }
        }
        v
    })
}

/// The Logcat, the first row of every folder of an ADB Device's Files: `logcat`,
/// what it reads (the Device's buffers), its ⋯ menu, and under it the App
/// field. Ticking it and pressing Follow adds a Logcat to the Live Log Space,
/// as a file is added; there is no Open a copy of it.
fn logcat_row(w: Ws, name: &str, rt: &Rt, more: &ElementRef, app: Signal<String>, apps: Signal<Vec<String>>) -> View {
    let devs = w.dev;
    let on = rt.logcat_tick;
    let menu_open = rt.menu.as_deref() == Some(super::LOGCAT_KEY);
    let buffers = devs.get(name).map(|d| adb_tab::buffers_text(&d)).unwrap_or_default();
    let (n1, n2, n3, n4) = (name.to_string(), name.to_string(), name.to_string(), name.to_string());
    let mut dots = view().w(px(size::BTN_SM)).h(px(size::BTN_XS)).rounded(px(radius::MD)).items_center().justify_center();
    if menu_open {
        dots = dots.element_ref(more);
    }
    let mut line = row_btn()
        .h(px(size::ROW_H))
        .gap(px(sp::SM))
        .pl(px(sp::LG))
        .pr(px(sp::SM))
        .focusable(false)
        .bg(rgb(if on { pal::ACCENT_WASH.get() } else { pal::DOCK.get() }))
        .border_l(px(CURSOR_EDGE))
        .border_color(rgb(if on { pal::ACCENT_WASH.get() } else { pal::DOCK.get() }))
        .label(format!("logcat · reads {buffers} · click selects it, then Follow reads it live"))
        .test_id("dev-logcat")
        .on_press(move |p: &PressEvent| super::logcat_pressed(w, &n1, p))
        .on_context_menu(move |c: &ContextMenuEvent| super::logcat_context(w, &n3, Some(c.page_position)))
        .child(icon(super::dock::kind_icon(Kind::Adb), size::ICON).text_color(rgb(pal::FG2.get())))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                .child(mono("logcat").flex_none().text_color(rgb(pal::FG.get())).test_id("dev-logcat-name"))
                .child(mono(buffers).flex_shrink(1.0).min_w(px(0.0)).truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())).test_id("dev-logcat-buffers")),
        )
        .child(
            dots.bg(rgb(if menu_open { pal::ACCENT_SOFT.get() } else { pal::DOCK.get() }))
                .hover_bg()
                .label("More for logcat")
                .test_id("dev-more-logcat")
                .on_press(move || {
                    if devs.rt_with(&n2, |rt| rt.menu.as_deref() == Some(super::LOGCAT_KEY)) {
                        devs.update(&n2, |rt| rt.menu = None);
                    } else {
                        super::logcat_context(w, &n2, None);
                    }
                })
                .child(ui("⋯").text_color(rgb(pal::MUTED.get()))),
        );
    if menu_open {
        let (na, nb) = (name.to_string(), name.to_string());
        let o = match rt.menu_at {
            Some(at) => overlay().anchor_point(move || at).placement(Placement::Bottom).align(Align::Start),
            None => overlay().anchor(more).placement(Placement::Bottom).align(Align::End).offset(Points(sp::XS)),
        };
        line = view().child(line).child(
            o.on_press_outside(move |_: &Point<Points>| devs.update(&na, |rt| rt.menu = None))
                .on_cancel(move || devs.update(&nb, |rt| rt.menu = None))
                .child(logcat_menu(w, name)),
        );
    }
    let field = adb_tab::app_field(app, apps, "dev-logcat-app", move |s| devs.update(&n4, |rt| rt.adb.app = s));
    view()
        .flex_none()
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .test_id("dev-logcat-row")
        .child(line)
        .child(view().pl(px(NAME_INSET)).pr(px(sp::MD)).pb(px(sp::SM)).child(field))
}

/// The menu of the Logcat row: Follow in a Log Space, and Logcat settings…
/// (no Open a copy). Follow acts on the selection when the Logcat is in it.
fn logcat_menu(w: Ws, name: &str) -> View {
    let (together, files) = w.dev.rt_with(name, |rt| (rt.logcat_tick, super::picked_files(rt)));
    let files: Vec<String> = if together { files.into_iter().filter(|p| !super::is_archive(p)).collect() } else { Vec::new() };
    let (a, b) = (name.to_string(), name.to_string());
    menu_box("dev-logcat-menu")
        .child(menu_item(w, name, "Follow in a Log Space", "", false, true, "dev-m-logcat-follow", Box::new(move || super::follow_sources(w, &a, files.clone(), true))))
        .child(menu_item(w, name, "Logcat settings…", "", false, false, "dev-m-logcat-settings", Box::new(move || super::open_logcat_settings(w, &b))))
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

/// The name field of a row being renamed, or of a new folder or file at the
/// top of the list: Enter saves, Esc cancels, a click elsewhere saves a
/// Rename and cancels a new one; a name refused is said under it.
fn edit_row(w: Ws, name: &str, ed: &super::Edit, folder: bool) -> View {
    let text = super::edit_text(name);
    // The name without its extension is selected (a folder's whole name).
    let stem = match text.rfind('.') {
        Some(i) if i > 0 && !folder => i,
        _ => text.encode_utf16().count(),
    };
    let stem = text[..stem.min(text.len())].encode_utf16().count() as u32;
    let (id, what) = match &ed.kind {
        super::EditKind::Rename(_) => ("dev-rename-name", "New name"),
        super::EditKind::NewFolder => ("dev-mkdir-name", "Name of the new folder"),
        super::EditKind::NewFile => ("dev-newfile-name", "Name of the new file"),
    };
    let (na, nb, nc, nd) = (name.to_string(), name.to_string(), name.to_string(), name.to_string());
    let devs = w.dev;
    let mut v = view().pl(px(sp::LG)).pr(px(sp::SM)).py(px(sp::TINY)).test_id("dev-edit-row").child(
        view()
            .flex_row()
            .items_center()
            .gap(px(sp::SM))
            .child(icon(if folder { ic::FOLDER } else { ic::FILE }, size::ICON).text_color(rgb(pal::MUTED.get())))
            .child(
                input()
                    .flex_1()
                    .h(px(size::ROW_H))
                    .px(px(sp::SM))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(rgb(if ed.error.is_some() { pal::ERROR.get() } else { pal::ACCENT_BORDER.get() }))
                    .bg(rgb(pal::BG.get()))
                    .font_family(crate::kit::mono_family())
                    .text_size(px(font::SM))
                    .label(format!("{what}: Enter saves, Esc cancels"))
                    .value(text.clone())
                    .selected_range((0, stem))
                    .auto_focus(true)
                    .on_focus(move || super::set_list_focus(devs, &nd, false))
                    .on_change(move |s: &str| super::set_edit_text(&na, s))
                    .on_submit(move |s: &str| super::edit_commit(w, &nb, s))
                    .on_key_press({
                        let n = nc.clone();
                        move |k: &str| {
                            if k.eq_ignore_ascii_case("escape") {
                                super::edit_cancel(w, &n);
                            }
                        }
                    })
                    .on_blur(move || super::edit_blur(w, &nc))
                    .test_id(id),
            ),
    );
    if let Some(e) = &ed.error {
        v = v.child(ui(e.clone()).pl(px(NAME_INSET - sp::LG)).text_size(px(font::CAP)).text_color(rgb(pal::ERROR.get())).whitespace_normal().test_id("dev-edit-error"));
    }
    v
}

/// The menu of the folder shown (a right click on the list's empty space).
fn dir_menu(w: Ws, name: &str) -> View {
    let devs = w.dev;
    let dir = devs.rt_with(name, |rt| rt.dir.clone());
    let n = name.to_string();
    let (a, b, c, d, e, f) = (n.clone(), n.clone(), n.clone(), n.clone(), n.clone(), n.clone());
    let (d1, d2, d3) = (dir.clone(), dir.clone(), dir.clone());
    let mut m = menu_box("dev-dir-menu").child(menu_item(w, name, "New folder", "", false, false, "dev-dm-mkdir", Box::new(move || super::start_new(w, &a, true))));
    if !is_adb(devs, name) {
        m = m.child(menu_item(w, name, "New file", "", false, false, "dev-dm-newfile", Box::new(move || super::start_new(w, &b, false))));
    }
    m = m
        .child(menu_item(w, name, "Upload here…", "", false, false, "dev-dm-upload", Box::new(move || upload_into(w, &c, d1.clone(), false))))
        .child(menu_sep())
        .child(menu_item(w, name, "Refresh", if apple_keys() { "⌘R" } else { "F5" }, false, false, "dev-dm-refresh", Box::new(move || super::refresh(w, &d))))
        .child(menu_item(w, name, "Copy path", "", false, false, "dev-dm-copy-path", Box::new(move || {
            let _ = set_clipboard_text(d2.clone());
        })));
    if is_ssh(devs, name) {
        m = m.child(menu_item(w, name, "Open in Shell", "cd", false, false, "dev-dm-cd", Box::new(move || super::cd_shell(w, &e, &d3))));
    }
    let _ = f;
    m
}

/// A menu of Files: its box.
fn menu_box(id: &str) -> View {
    view().w(px(ROW_MENU_W)).py(px(sp::XS)).rounded(px(radius::LG)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::BG.get())).test_id(id)
}

fn menu_sep() -> View {
    view().h(px(1.0)).mx(px(sp::SM)).my(px(sp::TINY)).bg(rgb(pal::LINE_SOFT.get()))
}

/// An item of a Files menu: pressing it closes the menu first. The default
/// one (what a double click does) is bold.
#[allow(clippy::too_many_arguments)]
fn menu_item(w: Ws, name: &str, label: &str, key: &str, danger: bool, bold: bool, id: &str, go: Box<dyn Fn()>) -> View {
    let devs = w.dev;
    let n = name.to_string();
    let mut l = ui(label.to_string()).flex_1().text_color(rgb(if danger { pal::ERROR.get() } else { pal::FG.get() }));
    if bold {
        l = l.font_weight(font::weight::semibold());
    }
    row_btn()
        .h(px(size::ROW_H))
        .gap(px(sp::MD))
        .px(px(sp::LG))
        .test_id(id)
        .on_press(move || {
            devs.update(&n, |rt| {
                rt.menu = None;
                rt.dir_menu = None;
            });
            go()
        })
        .child(l)
        .child(mono(key.to_string()).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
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
    let (ne, nf) = (n.clone(), n.clone());
    let ng = n.clone();
    let dmenu = computed(move || devs.rt_with(&ng, |rt| rt.dir_menu));
    let nm = n.clone();
    let menu = dynamic(move || {
        let Some(at) = dmenu.get() else { return view() };
        let (n1, n2) = (nm.clone(), nm.clone());
        view().child(
            overlay()
                .anchor_point(move || at)
                .placement(Placement::Bottom)
                .align(Align::Start)
                .on_press_outside(move |_: &Point<Points>| devs.update(&n1, |rt| rt.dir_menu = None))
                .on_cancel(move || devs.update(&n2, |rt| rt.dir_menu = None))
                .child(untracked(|| dir_menu(w, &nm))),
        )
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .on_press(move || super::empty_pressed(w, &ne))
        .on_context_menu(move |e: &ContextMenuEvent| super::dir_context(w, &nf, e.page_position))
        .on_file_drag_enter(move |_: &FileDragEvent| devs.update(&na, |rt| rt.dropping = true))
        .on_file_drag_leave(move |_: &()| devs.update(&nb, |rt| rt.dropping = false))
        .on_file_drop(move |e: &FileDropEvent| {
            let paths: Vec<PathBuf> = e.uris.iter().map(|u| path_of_uri(u)).collect();
            super::upload(w, &nc, paths);
        })
        .test_id("dev-drop-target")
        .child({
            let nh = n.clone();
            scroll().flex_1().min_h(px(0.0)).on_layout(move |b: &Bounds<Points>| super::set_list_height(&nh, b.size.height.0)).child(list)
        })
        .child(drop_note)
        .child(menu)
}

/// `more` is put on the ⋯ of the row whose menu is open only.
#[allow(clippy::too_many_arguments)]
fn file_row(w: Ws, name: &str, rt: &Rt, e: &FileEntry, picks: &[String], glob: bool, fv: files_view::FilesView, more: &ElementRef, cur: &ElementRef) -> View {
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
        .on_context_menu(move |c: &ContextMenuEvent| super::row_context(w, &n3, &k2, &f3, Some(c.page_position)))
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
                            super::row_context(w, &n2, &k, &f2, None);
                        }
                    }
                })
                .child(ui("⋯").text_color(rgb(pal::MUTED.get()))),
        );
    if menu_open {
        // It floats under the ⋯, over the rows below: nothing moves. Beside
        // the row, not in it, so its presses do not reach the row's.
        // A right click opens it at the pointer; the ⋯, under it.
        let (na, nb) = (name.to_string(), name.to_string());
        let o = match rt.menu_at {
            Some(at) => overlay().anchor_point(move || at).placement(Placement::Bottom).align(Align::Start),
            None => overlay().anchor(more).placement(Placement::Bottom).align(Align::End).offset(Points(sp::XS)),
        };
        row = view().child(row).child(
            o.on_press_outside(move |_: &Point<Points>| devs.update(&na, |rt| rt.menu = None))
                .on_cancel(move || devs.update(&nb, |rt| rt.menu = None))
                .child(row_menu(w, name, &full, e.is_dir, archive)),
        );
    }
    if cursor {
        row = row.element_ref(cur);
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

/// The menu of a file or folder (a right click, its ⋯): what a double
/// click does first, in bold.
fn row_menu(w: Ws, name: &str, full: &str, is_dir: bool, archive: bool) -> View {
    let devs = w.dev;
    let item = |label: &str, key: &str, danger: bool, bold: bool, id: &str, go: Box<dyn Fn()>| menu_item(w, name, label, key, danger, bold, id, go);
    let n = name.to_string();
    let ssh = is_ssh(devs, name);
    // What the menu acts on: the selection when this row is in it, else this row.
    let key = if is_dir { format!("{full}/") } else { full.to_string() };
    let ticks = devs.rt_with(name, picked);
    let targets: Vec<String> = if ticks.contains(&key) { ticks } else { vec![key.clone()] };
    let (t_dl, t_dlto, t_del) = (targets.clone(), targets.clone(), targets.clone());
    let f = full.to_string();
    let mut m = menu_box("dev-row-menu");
    let adb = is_adb(devs, name);
    let (a, b, c, d, e, g, h, i) = (n.clone(), n.clone(), n.clone(), n.clone(), n.clone(), n.clone(), n.clone(), n.clone());
    let k_rename = key.clone();
    if is_dir {
        let (fa, fb, fc, fd, ff, fg) = (f.clone(), f.clone(), f.clone(), f.clone(), f.clone(), f.clone());
        m = m.child(item("Open", "", false, true, "dev-m-open", Box::new(move || super::list(w, &a, &format!("{fa}/")))));
        if ssh {
            let nn = n.clone();
            m = m.child(item("Open in Shell", "cd", false, false, "dev-m-cd", Box::new(move || super::cd_shell(w, &nn, &format!("{ff}/")))));
        }
        m = m
            .child(item("Follow logs in it", "*.log", false, false, "dev-m-follow-logs", Box::new(move || super::follow_logs_in(w, &c, &fc))))
            .child(menu_sep())
            .child(item("Upload here…", "", false, false, "dev-m-upload", Box::new(move || upload_into(w, &b, format!("{fb}/"), false))))
            .child(item("Upload a folder here…", "", false, false, "dev-m-upload-folder", Box::new(move || upload_into(w, &i, format!("{fg}/"), true))))
            .child(menu_sep())
            .child(item("Download", "folder", false, false, "dev-m-download", Box::new(move || super::download(w, &g, t_dl.clone()))))
            .child(item("Download to…", "", false, false, "dev-m-download-to", Box::new(move || super::download_to(w, &h, t_dlto.clone()))))
            .child(item("Copy path", "", false, false, "dev-m-copy-path", Box::new(move || {
                let _ = set_clipboard_text(fd.clone());
            })));
        // `adb` has no rename.
        if !adb {
            m = m.child(item("Rename…", "F2", false, false, "dev-m-rename", Box::new(move || super::start_rename(w, &e, &k_rename))));
        }
    } else {
        let fd = f.clone();
        // Open a copy reads every file of the targets; Follow those it can read live (not an archive).
        let files: Vec<String> = targets.iter().filter(|p| !p.ends_with('/')).cloned().collect();
        let live: Vec<String> = files.iter().filter(|p| !super::is_archive(p)).cloned().collect();
        let (follow, copy) = if files.len() > 1 {
            (format!("Follow {}", plural(live.len(), "file")), format!("Open {} as copies", files.len()))
        } else {
            ("Follow in a Log Space".to_string(), "Open a copy".to_string())
        };
        let can_follow = !live.is_empty();
        // Edit… leads and is bold: it is what a double click does, for one file of an SSH
        // Device that an editor can read. Open a copy is the default where it cannot Edit.
        let copy_files = files.clone();
        let on = files.len() == 1 && !archive;
        if ssh {
            let (nn, ff) = (n.clone(), f.clone());
            let go = move || {
                if on {
                    super::open_default(w, &nn, &ff)
                }
            };
            let edit_item = item("Edit…", if archive { "archive" } else { "⏎" }, false, true, "dev-m-edit", Box::new(go));
            m = m.child(if on { edit_item } else { edit_item.opacity(alpha::MUTED) });
        }
        m = m
            .child(item(&copy, "", false, !ssh, "dev-m-copy", Box::new(move || super::open_files(w, &b, copy_files.clone(), false))))
            .child(if can_follow {
                item(&follow, "", false, false, "dev-m-follow", Box::new(move || super::open_files(w, &a, live.clone(), true)))
            } else {
                item(&follow, if archive { "archive" } else { "" }, false, false, "dev-m-follow", Box::new(|| {})).opacity(alpha::MUTED)
            })
            .child(menu_sep())
            .child(item("Download", "", false, false, "dev-m-download", Box::new(move || super::download(w, &g, t_dl.clone()))))
            .child(item("Download to…", "", false, false, "dev-m-download-to", Box::new(move || super::download_to(w, &h, t_dlto.clone()))))
            .child(item("Copy path", "", false, false, "dev-m-copy-path", Box::new(move || {
                let _ = set_clipboard_text(fd.clone());
            })));
        // `adb` has no rename.
        if !adb {
            m = m.child(item("Rename…", "F2", false, false, "dev-m-rename", Box::new(move || super::start_rename(w, &e, &k_rename))));
        }
    }
    m.child(menu_sep()).child(item("Delete…", "", true, false, "dev-m-delete", Box::new(move || super::ask_delete(w, &d, t_del.clone()))))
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
                (None, true) => format!("{}{files}{}", if t.install { "Installed" } else if t.up { "Uploaded" } else { "Saved" }, if t.note.is_empty() { String::new() } else { format!(" · {}", t.note) }),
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
            // Failed: Retry copies again only the files that failed.
            let retry = (t.finished && t.error.is_some() && xfer::can_retry(t.id)).then(|| {
                let (n, id) = (n.clone(), t.id);
                pressable()
                    .px(px(sp::SM))
                    .rounded(px(radius::MD))
                    .test_id(&format!("dev-x-retry-{id}"))
                    .on_press(move || xfer::retry(w, &n, id))
                    .child(ui("Retry").text_size(px(font::CAP)).text_color(rgb(pal::ACCENT.get())))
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
                            .child(mono(t.what.clone()).flex_1().truncate().text_size(px(font::SM)).text_color(rgb(pal::FG.get())).label(t.what.clone()))
                            .child({
                                // ×: the row goes (a running one is cancelled first).
                                let (n, id) = (n.clone(), t.id);
                                box_btn(size::BTN_SM, size::BTN_SM, radius::MD)
                                    .label(if t.finished { "Remove from the list".to_string() } else { "Cancel and remove from the list".to_string() })
                                    .test_id(&format!("dev-x-close-{id}"))
                                    .on_press(move || xfer::close(w, &n, id))
                                    .child(icon(ic::CLOSE, size::ICON_SM).text_color(rgb(pal::MUTED.get())))
                            }),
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
                            .child({
                                // An install's refusal is read whole: its hint is the part that helps.
                                let line = ui(state).flex_1().min_w(px(0.0));
                                let line = if t.install && t.error.is_some() { line.whitespace_normal() } else { line.truncate() };
                                line.text_size(px(font::CAP)).text_color(rgb(if t.error.is_some() { pal::ERROR.get() } else { pal::HINT.get() })).test_id(&format!("dev-x-state-{}", t.id))
                            })
                            .child(retry.unwrap_or_else(view))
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
