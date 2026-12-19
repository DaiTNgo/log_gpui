//! What can be done to a Log Space or one of its files: the menu a right-click
//! on the sidebar's row shows (or the ⋯ of a hovered row). Items that do not apply to the
//! file are left out, never greyed: on a Static Log Space's row, Add files…
//! (Open Files with it picked as where they go); for Remote Copies, Reload
//! (read again from their Device); for local files, Open in new Log Space
//! (a file of a space of several), Reveal in Finder, Copy path (a file, or
//! a one-file space), then Rename… and Remove Log Space (a space; no
//! question, Undo instead) or Remove from Log Space (a file of a space of several). Also the other ways
//! in: a file shown alone, files dropped on the window, Open Folder….

use crate::state::*;
use nsh_core::element::FileDropEvent;
use nsh_core::element::desktop::{MenuItem, popup_menu};
use log_core::row_order::{RotationNumbering, RowOrder};
use nsh_core::prelude::*;
use std::path::PathBuf;

/// What a menu acts on: a Log Space, or file `.1` of space `.0`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Space(u64),
    File(u64, usize),
}

/// One item of the menu.
pub struct Item {
    pub label: &'static str,
    /// Shown as a submenu of these instead of running `run`.
    pub sub: Option<Vec<MenuItem>>,
    /// A line above it.
    pub sep: bool,
    pub run: Box<dyn Fn()>,
}

/// The Order ▸ and Sort files by ▸ items of the menu of a Log Space of
/// `files` files (none for fewer than two: a Rotation Chain is several).
/// Order: the Row Orders its kind can have, the one in force checked, and for
/// a Static Log Space which way the numbers of a Rotated file count. Sort
/// files by: Added, Name, and Custom while a dragged order is in force.
pub(crate) fn order_items(w: Ws, id: u64, files: usize) -> Vec<Item> {
    if files < 2 {
        return Vec::new();
    }
    let Some((now, numbering, sort, live)) = w.spaces.with(|v| v.iter().find(|e| e.id == id).map(|e| (e.row_order(), e.rotation_numbering, e.file_sort(), e.kind == crate::saved::SpaceKind::Live))) else { return Vec::new() };
    let mut order: Vec<MenuItem> = Vec::new();
    for (o, label) in [(RowOrder::Received, "As received"), (RowOrder::Time, "By time"), (RowOrder::File, "By file"), (RowOrder::Auto, "Auto")] {
        if o.allowed(live) {
            order.push(MenuItem::new(label).checked(o == now).on_select(move || set_row_order(w, id, o)));
        }
    }
    if !live {
        order.push(MenuItem::separator());
        for (n, label) in [(RotationNumbering::HigherIsOlder, "Rotated files: Higher number is older"), (RotationNumbering::HigherIsNewer, "Rotated files: Higher number is newer")] {
            order.push(MenuItem::new(label).checked(n == numbering).on_select(move || set_numbering(w, id, n)));
        }
    }
    let mut sort_items = vec![
        MenuItem::new("Added").checked(sort == crate::saved::FileSort::Added).on_select(move || w.sort_files(id, crate::saved::FileSort::Added)),
        MenuItem::new("Name").checked(sort == crate::saved::FileSort::Name).on_select(move || w.sort_files(id, crate::saved::FileSort::Name)),
    ];
    // Custom is made by dragging a file in the sidebar; it is listed while it is in force.
    if sort == crate::saved::FileSort::Custom {
        sort_items.push(MenuItem::new("Custom").checked(true));
    }
    vec![
        Item { sub: Some(order), label: "Order", sep: false, run: Box::new(|| {}) },
        Item { sub: Some(sort_items), label: "Sort files by", sep: false, run: Box::new(|| {}) },
    ]
}

/// A pick in Order ▸: the Log Space `id` is built again in that Row Order.
fn set_row_order(w: Ws, id: u64, order: RowOrder) {
    if !crate::row_order::set_row_order(w, id, order) {
        w.say("The rows could not be put in that order".to_string());
    }
}

/// A pick of "Rotated files: …" in Order ▸.
fn set_numbering(w: Ws, id: u64, n: RotationNumbering) {
    if !crate::row_order::set_rotation_numbering(w, id, n) {
        w.say("The rotated files could not be numbered that way".to_string());
    }
}

impl Ws {
    /// The Log Space `id` as read now (None: no tab reads it).
    fn space_of(self, id: u64) -> Option<SharedSpace> {
        self.loaded_space(id)
    }

    /// Shows file `i` of the space `id` alone (ADR-0029). Read with the Log
    /// Format the Log Space reads with, it is the space's own copy of it, at
    /// once. Read with another (its Source File's Log Format, else its own),
    /// it is read again off the UI thread, the status line saying so (rule
    /// 42): the view stays as it is (readable, scrolling) until the first
    /// rows are there, then it switches to the file and the rows come in as
    /// they are read, scroll kept; the Log Space keeps them for next time.
    pub fn show_file(self, id: u64, i: usize) {
        self.note_tab_shown();
        let Some(sp) = self.space_of(id) else { return };
        if sp.space.files.len() < 2 {
            self.activate(Some(sp));
            return;
        }
        let space = sp.space.clone();
        let reading = space.alone_needs_read(i).then(|| {
            let format = space.alone_reading(i).map_or_else(|| "Auto-detect".to_string(), |f| f.name.clone());
            format!("Reading {} as {format}…", space.files[i].name)
        });
        if let Some(line) = &reading {
            self.status.set(line.clone());
        }
        // The file's space as it is read, step by step, ending with the whole
        // one; the channel closes when the reading ends.
        let (tx, rx) = async_channel::unbounded::<std::sync::Arc<crate::space::Space>>();
        self.root.run(|| {
            spawn(async move {
                let _ = blocking(move || {
                    let made = space.alone_stepwise(i, &mut |s| {
                        let _ = tx.send_blocking(s);
                    });
                    if let Some(whole) = made {
                        let _ = tx.send_blocking(whole);
                    }
                })
                .await;
            });
            spawn(async move {
                let mut up = false;
                while let Ok(alone) = rx.recv().await {
                    // Only if the space is still open as it was.
                    if !self.space_of(id).is_some_and(|now| std::sync::Arc::ptr_eq(&now.space, &sp.space)) {
                        continue;
                    }
                    let shown = SharedSpace { id, space: alone, part: Some(i) };
                    if !up {
                        self.activate(Some(shown));
                        up = true;
                    } else if self.file.get_untracked().is_some_and(|f| f.id == id && f.part == Some(i)) {
                        // The file is up: its rows grow, the view stays where it is.
                        self.stats.set(Some(shown.space.stats.clone()));
                        self.file.set(Some(shown));
                    }
                }
                // The line is ours to take away only while it is still the one up.
                if reading.is_some_and(|line| self.status.get_untracked() == line) {
                    self.status.set(String::new());
                }
            });
        });
    }

    /// Opens files and folders (every file in a folder, not its folders), as
    /// one new Log Space (or the Static Log Space of exactly these files).
    pub fn open_paths(self, paths: Vec<PathBuf>) {
        let mut files = Vec::new();
        for p in paths {
            if p.is_dir() {
                files.extend(folder_files(&p));
            } else if p.is_file() {
                files.push(p);
            }
        }
        if files.is_empty() {
            self.say("Nothing to open: no files there".to_string());
            return;
        }
        self.open_new_space(files, None, Vec::new());
    }

    /// Files dropped anywhere on the window open as one new Log Space.
    pub fn drop_files(self, e: &FileDropEvent) {
        let paths = e.uris.iter().filter_map(|u| file_path(u)).collect::<Vec<_>>();
        self.open_paths(paths);
    }

    /// Open Folder…: the system's dialog for a folder; every file in it opens.
    pub fn open_folder(self) {
        self.close_picker();
        self.root.run(|| spawn(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::folders().title("Open a folder of logs").button_label("Open");
            if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                self.open_paths(paths);
            }
        }));
    }

    /// The menu of `t`, in the order it shows: Compare… first on a Log
    /// Space's row (the Log Space is the left side of the picker).
    pub fn menu_items(self, t: Target) -> Vec<Item> {
        let mut items = self.menu_items_of(t);
        if let Target::Space(id) = t {
            if let Some(first) = items.first_mut() {
                first.sep = true;
            }
            items.insert(0, Item { sub: None, label: "Compare…", sep: false, run: Box::new(move || crate::compare::picker::open(self, Some(id))) });
        }
        items
    }

    fn menu_items_of(self, t: Target) -> Vec<Item> {
        // A Live Log Space has its own: Follow other files…, Reconnect, Open Device, Download…
        if let Some(items) = crate::live::ui::menu_items(self, t) {
            return items;
        }
        let mut out: Vec<Item> = Vec::new();
        let id = match t {
            Target::Space(id) | Target::File(id, _) => id,
        };
        // The row of a Static Log Space (open or not): Add files… into it.
        let is_static = self.spaces.with(|v| v.iter().any(|e| e.id == id && e.kind == crate::saved::SpaceKind::Static));
        if matches!(t, Target::Space(_)) && is_static {
            out.push(Item { sub: None, label: "Add files…", sep: false, run: Box::new(move || self.open_picker_into(id)) });
        }
        let Some(sp) = self.space_of(id) else {
            // Not read now (no tab): only what needs no file. A Live Glob can
            // be stopped or resumed (Edit glob… needs its files read).
            out.extend(crate::live::ui::glob_items(self, id, crate::live::edit::globs(self, id)).into_iter().filter(|it| !it.label.starts_with("Edit")));
            if self.name_of(id).is_some() {
                let sep = !out.is_empty();
                out.push(Item { sub: None, label: "Rename…", sep, run: Box::new(move || crate::space_ask::rename(self, Target::Space(id))) });
                out.push(Item { sub: None, label: "Remove Log Space", sep: false, run: Box::new(move || self.remove_space(id)) });
            }
            return out;
        };
        let many = sp.space.files.len() > 1;
        // The file the item acts on: the file row's, or a one-file space's only file.
        let file = match t {
            Target::File(_, i) => sp.space.files.get(i),
            Target::Space(_) if !many => sp.space.files.first(),
            Target::Space(_) => None,
        };
        // A file not found when the space was read: Locate… it, or take it out.
        if let Some(f) = file.filter(|f| f.missing) {
            let i = match t {
                Target::File(_, i) => i,
                Target::Space(_) => 0,
            };
            let name = f.name.clone();
            let mut sep = !out.is_empty();
            // A Remote Copy no longer there: Reload reads it again from its Device.
            if crate::devices::remote_copy_of(self, id, i).is_some() {
                out.push(Item { sub: None, label: "Reload", sep, run: Box::new(move || crate::devices::reload_copies(self, id, vec![i])) });
                sep = false;
            }
            out.push(Item { sub: None, label: "Locate…", sep, run: Box::new(move || self.locate_file(id, i, name.clone())) });
            let sep = true;
            match t {
                Target::File(id, i) if many => out.push(Item { sub: None, label: "Remove from Log Space", sep, run: Box::new(move || self.remove_file(id, i)) }),
                _ => out.push(Item { sub: None, label: "Remove Log Space", sep, run: Box::new(move || self.remove_space(id)) }),
            }
            return out;
        }
        let file = file.map(|f| (f.path.clone(), f.name.clone()));
        // The File group: a line above it when Add files… is there.
        let group = out.len();
        // Remote Copies (the file's, or a Log Space's): Reload reads them again from their Device.
        let copies: Vec<usize> = match t {
            Target::File(_, i) => vec![i],
            Target::Space(_) => (0..sp.space.files.len()).collect(),
        }
        .into_iter()
        .filter(|&i| crate::devices::remote_copy_of(self, id, i).is_some())
        .collect();
        if !copies.is_empty() {
            out.push(Item { sub: None, label: "Reload", sep: false, run: Box::new(move || crate::devices::reload_copies(self, id, copies.clone())) });
        }
        if let (Target::File(_, i), Some((path, name))) = (t, file.clone()) {
            out.push(Item {
                sub: None,
                label: "Open in new Log Space",
                sep: false,
                // The file keeps the Log Format it reads alone with here (ADR-0029).
                run: Box::new(move || crate::log_format_ui::open_file_in_new_space(self, id, i, path.clone(), name.clone())),
            });
        }
        // An Unpacked File is a plain local file: Finder shows it, not its Archive.
        if let Some((path, name)) = file {
            out.push(Item {
                sub: None,
                label: crate::os_words::reveal_label_here(),
                sep: false,
                run: Box::new(move || {
                    let (path, name) = (path.clone(), name.clone());
                    self.root.run(|| spawn(async move {
                        match nsh_core::element::reveal_path(path).await {
                            Ok(()) => self.say(crate::os_words::revealed_here(&name)),
                            Err(e) => self.say(format!("Could not show {name}: {e}")),
                        }
                    }));
                }),
            });
        }
        if let Some(path) = match t {
            Target::File(_, i) => sp.space.files.get(i).map(|f| f.path.clone()),
            Target::Space(_) if !many => sp.space.files.first().map(|f| f.path.clone()),
            Target::Space(_) => None,
        } {
            out.push(Item {
                sub: None,
                label: "Copy path",
                sep: false,
                run: Box::new(move || {
                    let text = path.display().to_string();
                    let _ = set_clipboard_text(text.clone());
                    self.say(format!("Copied {text}"));
                }),
            });
        }
        // Log Format ▸: a file's own (a Log Space of one file), a Log Space's of several files (ADR-0022) or what a file of one reads alone with (ADR-0029), picked from the list.
        let formats = match t {
            Target::Space(id) if many => Some(crate::log_format_ui::space_format_items(self, id)),
            // A file of a Log Space of several files: the format it reads alone with here (ADR-0029).
            Target::File(id, i) if many => sp.space.files.get(i).map(|_| crate::log_format_ui::source_format_items(self, id, i)),
            Target::File(_, i) => sp.space.files.get(i).map(|f| crate::log_format_ui::file_format_items(self, &f.path)),
            Target::Space(_) => sp.space.files.first().map(|f| crate::log_format_ui::file_format_items(self, &f.path)),
        };
        if let Some(sub) = formats {
            out.push(Item { sub: Some(sub), label: "Log Format", sep: false, run: Box::new(|| {}) });
        }
        // Order ▸ and Sort files by ▸: on the space's row, when it has several files.
        if matches!(t, Target::Space(_)) {
            out.extend(order_items(self, id, sp.space.files.len()));
        }
        if group > 0 {
            if let Some(first) = out.get_mut(group) {
                first.sep = true;
            }
        }
        let sep = !out.is_empty();
        let rename_t = match t {
            Target::File(id, i) if many => Target::File(id, i),
            Target::Space(id) | Target::File(id, _) => Target::Space(id),
        };
        out.push(Item { sub: None, label: "Rename…", sep, run: Box::new(move || crate::space_ask::rename(self, rename_t)) });
        match t {
            Target::File(id, i) if many => out.push(Item { sub: None, label: "Remove from Log Space", sep: false, run: Box::new(move || self.remove_file(id, i)) }),
            Target::Space(id) | Target::File(id, _) => out.push(Item { sub: None, label: "Remove Log Space", sep: false, run: Box::new(move || self.remove_space(id)) }),
        }
        out
    }

    /// Locate…: the system's open dialog for file `i` (called `name`) of the
    /// Log Space `id`, which was not found; the file picked takes its place.
    pub fn locate_file(self, id: u64, i: usize, name: String) {
        self.root.run(|| spawn(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::files().title(format!("Locate {name}")).button_label("Locate");
            if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                if let Some(path) = paths.into_iter().next() {
                    self.locate(id, i, path);
                }
            }
        }));
    }

    /// File `i` of the Log Space `id` is read from `path` from now on: the
    /// space is read again, the file keeping its place and name.
    pub fn locate(self, id: u64, i: usize, path: PathBuf) {
        let mut entry = None;
        self.spaces.update(|v| {
            if let Some(e) = v.iter_mut().find(|e| e.id == id) {
                if e.locate(i, &path) {
                    entry = Some(e.clone());
                }
            }
        });
        let Some(e) = entry else { return };
        let name = e.names.get(i).cloned().unwrap_or_default();
        let recent = e.sources.iter().filter_map(|s| s.local_path()).collect();
        let format = e.format.clone();
        let file_formats = e.file_formats.clone();
        self.load_with_formats(Some(id), e.name.clone(), recent, None, None, format, file_formats, move || e.open_files());
        self.say(format!("Located {name} at {}", path.display()));
    }

    /// The names of the files of the Log Space `id`, by place: as read now,
    /// else as kept.
    fn file_names_of(self, id: u64) -> Vec<String> {
        match self.loaded_space_untracked(id) {
            Some(sp) => sp.space.files.iter().map(|f| f.name.clone()).collect(),
            None => self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.names.clone())).unwrap_or_default(),
        }
    }

    /// Dragging file `file` onto file `over` in the sidebar: the file, or
    /// its whole Rotation Chain, takes the place of `over` (or its chain)
    /// in the order of the Log Space's files, which is kept with it
    /// (`SpaceEntry::file_order`), and the Log Space is built again.
    pub fn move_file(self, id: u64, file: usize, over: usize) {
        let names = self.file_names_of(id);
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut moved = false;
        self.spaces.update(|v| {
            let Some(e) = v.iter_mut().find(|e| e.id == id) else { return };
            let mut blocks = e.file_blocks(&refs);
            if crate::saved::move_block(&mut blocks, file, over) {
                e.file_order = blocks.concat();
                moved = true;
            }
        });
        if moved {
            self.files_reordered(id);
        }
    }

    /// "Sort files by": the files of the Log Space `id` in the order added
    /// (`FileSort::Added`) or by name. A Custom order is made by dragging.
    pub fn sort_files(self, id: u64, by: crate::saved::FileSort) {
        let names = self.file_names_of(id);
        let mut changed = false;
        self.spaces.update(|v| {
            let Some(e) = v.iter_mut().find(|e| e.id == id) else { return };
            let order = match by {
                crate::saved::FileSort::Added => Vec::new(),
                crate::saved::FileSort::Name => crate::saved::name_order(&names),
                crate::saved::FileSort::Custom => return,
            };
            // Kept as nothing when it is the order added in (that is "Added").
            let order = if order.iter().copied().eq(0..order.len()) { Vec::new() } else { order };
            if e.file_order != order {
                e.file_order = order;
                changed = true;
            }
        });
        if changed {
            self.files_reordered(id);
        }
    }

    /// The order of the files of the Log Space `id` changed: it is built
    /// again with it. A Live one builds again from what it holds; a Static one is read again, as Locate… does.
    fn files_reordered(self, id: u64) {
        let Some(e) = self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).cloned()) else { return };
        if e.kind == crate::saved::SpaceKind::Live {
            crate::live::rebuild_now(self, id);
            return;
        }
        if self.space_of(id).is_none() {
            return;
        }
        let recent = e.sources.iter().filter_map(|s| s.local_path()).collect();
        let format = e.format.clone();
        let file_formats = e.file_formats.clone();
        let name = e.name.clone();
        self.load_with_formats(Some(id), name, recent, None, None, format, file_formats, move || e.open_files());
    }

    /// Shows the menu of `t` at the pointer.
    pub fn popup_actions(self, t: Target) {
        let mut items = Vec::new();
        for it in self.menu_items(t) {
            if it.sep {
                items.push(MenuItem::separator());
            }
            if let Some(sub) = it.sub {
                items.push(MenuItem::submenu(it.label, sub));
                continue;
            }
            let run = it.run;
            items.push(MenuItem::new(it.label).on_select(move || run()));
        }
        if !items.is_empty() {
            let _ = popup_menu(items);
        }
    }

    /// Takes file `i` out of the space `id` (the file stays where it is); the space reads the rest again.
    /// Renames a Log Space, or a file in it (its name in the sidebar and the
    /// SOURCE column; the file on disk keeps its name).
    pub fn rename(self, t: Target, new: String) {
        let id = match t {
            Target::Space(id) | Target::File(id, _) => id,
        };
        // A Terminal Log Space named by hand keeps its name (no more "claude · 3 runs").
        if matches!(t, Target::Space(_)) {
            crate::live::terminal::named_by_hand(self, id);
        }
        let Some(sp) = self.space_of(id) else {
            // Not read now: only its name changes.
            if let (Target::Space(_), Some(old)) = (t, self.name_of(id)) {
                self.spaces.update(|v| {
                    if let Some(e) = v.iter_mut().find(|e| e.id == id) {
                        e.name = new.clone();
                    }
                });
                self.say(format!("Renamed {old} to {new}"));
            }
            return;
        };
        let old_name = match t {
            Target::Space(_) => sp.space.name.clone(),
            Target::File(_, i) => sp.space.files.get(i).map(|f| f.name.clone()).unwrap_or_default(),
        };
        // A Live Log Space keeps its lines in memory: it is built again from them.
        if crate::live::rename(self, t, new.clone()) {
            self.say(format!("Renamed {old_name} to {new}"));
            return;
        }
        let old = match t {
            Target::Space(_) => sp.space.name.clone(),
            Target::File(_, i) => match sp.space.files.get(i) {
                Some(f) => f.name.clone(),
                None => return,
            },
        };
        // From the space as it is when the read starts (another open may have added files).
        let to = new.clone();
        self.load_planned(
            id,
            false,
            std::rc::Rc::new(move |e: &crate::saved::SpaceEntry| {
                let mut e = e.clone();
                match t {
                    Target::Space(_) => e.name = to.clone(),
                    Target::File(_, i) => *e.names.get_mut(i)? = to.clone(),
                }
                Some(e)
            }),
        );
        self.say(format!("Renamed {old} to {new}"));
    }

    pub fn remove_file(self, id: u64, i: usize) {
        let Some(sp) = self.space_of(id) else { return };
        let (mut paths, mut names): (Vec<PathBuf>, Vec<String>) = sp.space.files.iter().map(|f| (f.path.clone(), f.name.clone())).unzip();
        if i >= paths.len() || paths.len() < 2 {
            return;
        }
        let path = paths.remove(i);
        let gone = names.remove(i);
        self.file_removed(id, i);
        // From the space as it is when the read starts, by name (another open may have added files).
        let gone_name = gone.clone();
        self.load_planned(
            id,
            false,
            std::rc::Rc::new(move |e: &crate::saved::SpaceEntry| {
                let mut e = e.clone();
                let j = e.names.iter().position(|n| *n == gone_name).or_else(|| e.sources.iter().position(|s| s.local_path().as_ref() == Some(&path)))?;
                e.drop_file(j);
                (!e.sources.is_empty()).then_some(e)
            }),
        );
        self.say(format!("Removed {gone} from {} — the file is unchanged", sp.space.name));
    }
}

/// The regular files of `dir` (not its folders, not hidden ones, not a
/// temporary `.part` file a killed app left while saving one), by name.
pub fn folder_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.is_file() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.') || log_core::fs_util::is_temp_name(&n.to_string_lossy())))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// The path of a `file:` URL (percent-decoded), or the text itself when it is a plain path.
pub(crate) fn file_path(uri: &str) -> Option<PathBuf> {
    let Some(rest) = uri.strip_prefix("file://") else { return uri.starts_with('/').then(|| PathBuf::from(uri)) };
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(PathBuf::from(String::from_utf8_lossy(&out).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_file_urls() {
        assert_eq!(file_path("file:///tmp/a%20b/app.log"), Some(PathBuf::from("/tmp/a b/app.log")));
        assert_eq!(file_path("file://localhost/tmp/x.log"), Some(PathBuf::from("/tmp/x.log")));
        assert_eq!(file_path("/tmp/y.log"), Some(PathBuf::from("/tmp/y.log")));
        assert_eq!(file_path("https://x"), None);
    }

    #[test]
    fn a_folder_opens_without_the_part_files_a_killed_app_left() {
        let dir = std::env::temp_dir().join(format!("log_nsh_folder_files_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["app.log", "app.log.x7Gq2k.part", ".hidden", "worker.log"] {
            std::fs::write(dir.join(n), "x\n").unwrap();
        }
        assert_eq!(folder_files(&dir), vec![dir.join("app.log"), dir.join("worker.log")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
