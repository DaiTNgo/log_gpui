//! The workspace's state: every signal of the window in one `Copy` handle
//! ([`Ws`]), and what the parts of the UI do with it (open and show Log
//! Spaces, the Open picker, Go to time, the status bar's note).
//!
//! Each part of the UI (`left_dock`, `right_dock`, ...) is a function of a
//! `Ws`: it reads and writes these signals and calls these actions.

use crate::file::{GoTo, Stats, clock, fmt_clock, parse_go_to};
use crate::kit::ic;
use crate::picker::{self, Entry, Recent};
use crate::space::{Space, numbered, space_name as name_of};
use nsh_core::element::ElementRef;
use nsh_core::prelude::*;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// A change ⌘Z (or the toast's Undo) takes back: what to put back.
#[derive(Clone, PartialEq)]
pub enum Undo {
    /// Go to time: the line selected before the jump.
    Line(Option<usize>),
    /// Bookmarks, Markers, Text Highlights as they were.
    Marks(crate::marks::Kept),
    /// Terminal Command files as they were (`None`: the file was not there).
    Files(Vec<(PathBuf, Option<String>)>),
}

/// Stretches of the file the overview ruler marks, and clock labels of the Contents dock.
pub const RULER_BUCKETS: usize = 72;
pub const CONTENTS_LABELS: usize = 6;

/// An open Log Space, shared with the row closures; signals compare by its id.
/// `part` is the file shown alone (a click on it in the sidebar): `space` is
/// then that file's own view, and `id` still the Log Space's.
#[derive(Clone)]
pub struct SharedSpace {
    pub id: u64,
    pub space: Arc<Space>,
    pub part: Option<usize>,
}
/// What to read for a Log Space, worked out from the open space it goes
/// into (None for a new one): its name, its files and their names; None:
/// nothing to read any more.
pub type Plan = Rc<dyn Fn(Option<&SharedSpace>) -> Option<(String, Vec<PathBuf>, Vec<String>)>>;

impl PartialEq for SharedSpace {
    fn eq(&self, o: &Self) -> bool {
        self.id == o.id && self.part == o.part && Arc::ptr_eq(&self.space, &o.space)
    }
}
impl SharedSpace {
    /// Tells the merged view of a space from each of its files shown alone.
    pub fn key(&self) -> u64 {
        self.id << 16 | self.part.map_or(0, |p| p as u64 + 1)
    }
}

/// Which panel the left dock shows (the three icons at the left of the status bar).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LeftPanel {
    Spaces,
    Devices,
    Commands,
}

/// What a tab shows when it is not a Log Space: Settings, a Log Format's
/// editor, or a Device (by name). Each has its own tab after the Log Spaces'.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Page {
    Settings,
    LogFormat(String),
    Device(String),
    /// A Terminal Command's editor, by its name.
    Command(String),
}

impl Page {
    pub fn label(&self) -> String {
        match self {
            Page::Settings => "Settings".to_string(),
            Page::LogFormat(n) => format!("{n} · Log Format"),
            Page::Device(n) => n.clone(),
            Page::Command(n) => format!("/{n} · Command"),
        }
    }
    pub fn test_id(&self) -> String {
        match self {
            Page::Settings => "page-settings".to_string(),
            Page::LogFormat(n) => format!("page-format-{n}"),
            Page::Device(n) => format!("page-device-{n}"),
            Page::Command(n) => format!("page-command-{n}"),
        }
    }
}

/// A panel of the right dock: one shows at a time, picked by the buttons of the dock's footer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Filter,
    Highlights,
    Columns,
}

impl Panel {
    /// The order of the footer's buttons.
    pub const FOOTER: [Panel; 3] = [Panel::Filter, Panel::Columns, Panel::Highlights];
    pub fn label(self) -> &'static str {
        match self {
            Panel::Filter => "Filter",
            Panel::Highlights => "Highlights",
            Panel::Columns => "Columns",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Panel::Filter => ic::FILTER,
            Panel::Highlights => ic::HIGHLIGHTS,
            Panel::Columns => ic::COLUMNS,
        }
    }
    /// The footer button's tooltip (the Command Palette's registry binds the shortcuts).
    pub fn tip(self) -> &'static str {
        match self {
            Panel::Filter => "Filter  ⌘⌥1",
            Panel::Columns => "Columns  ⌘⌥2",
            Panel::Highlights => "Highlights  ⌘⌥3",
        }
    }
    pub fn button_id(self) -> &'static str {
        match self {
            Panel::Filter => "panel-filter",
            Panel::Highlights => "panel-highlights",
            Panel::Columns => "panel-columns",
        }
    }
}

/// The columns that can be switched off in Columns (TIMESTAMP stays: it is pinned).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cols {
    /// The file of each row: shown only in a Log Space of several files.
    pub source: bool,
    pub level: bool,
    pub module: bool,
    pub message: bool,
}

/// Every signal of the workspace window.
#[derive(Clone, Copy)]
pub struct Ws {
    /// Tasks that must outlive the element that starts them (an open started
    /// from the picker, which closes at once) run under the window's owner.
    pub root: Owner,
    /// The open Log Spaces (in tab order) and the one shown; its counts and name.
    pub spaces: Signal<Vec<SharedSpace>>,
    pub file: Signal<Option<SharedSpace>>,
    pub next_id: Signal<u64>,
    pub stats: Signal<Option<Stats>>,
    pub shown_name: Signal<String>,
    pub status: Signal<String>,
    /// The Open picker (⌘O): open, what is typed, the files ticked, where they go
    /// (None: a new Static Log Space), and the Recent list.
    pub pk_open: Signal<bool>,
    pub pk_q: Signal<String>,
    pub pk_ticked: Signal<Vec<PathBuf>>,
    pub pk_into: Signal<Option<u64>>,
    pub pk_into_menu: Signal<bool>,
    pub pk_field: ElementRef,
    pub recent: Signal<Vec<Recent>>,
    pub open_menu: Signal<bool>,
    pub selected: Signal<Option<usize>>,
    /// Docks, panels and bars, toggled from the status bar and the view bar.
    pub left: Signal<Option<LeftPanel>>,
    pub side: Signal<bool>,
    pub panel: Signal<Panel>,
    pub focus_open: Signal<bool>,
    /// Go to time: the field.
    pub gt_q: Signal<String>,
    pub gt_field: ElementRef,
    /// What ⌘Z takes back, newest last.
    pub undo_stack: Signal<Vec<Undo>>,
    /// A short note in the status bar, whether it shows Undo, and which one is current.
    pub toast: Signal<String>,
    pub toast_undo: Signal<bool>,
    pub toast_seq: Signal<u64>,
    pub regex: Signal<bool>,
    pub cols: Signal<Cols>,
    /// Detected columns switched on in Columns (off by default), by key.
    pub det_cols: Signal<Vec<String>>,
    pub query: Signal<String>,
    pub time_from: Signal<String>,
    pub time_to: Signal<String>,
    /// The Parsed View's list (to scroll it).
    pub list: ElementRef,
    /// The open pages (tabs that are not Log Spaces), and the one shown: while
    /// one shows, the center is that page instead of the Log Space in `file`.
    pub pages: Signal<Vec<Page>>,
    pub page: Signal<Option<Page>>,
    /// The Log Spaces sidebar: which spaces are collapsed.
    pub sb: crate::left_dock::Sidebar,
    /// The picker's Name fields (a new Log Space's, each file's).
    pub pk_names: crate::picker_ui::PkNames,
    /// The picker's choices: Open or Follow, from when, Options shown, ….
    pub pk_opt: crate::picker_ui::PkOpts,
    /// Search: its Matches (for the view, the ruler and the Focus Pane) and its error.
    pub search: crate::search::Search,
    /// Filter and Highlight Rules (the right dock's panels).
    pub fh: crate::filter_hl::FilterHl,
    /// Lines selected in the gutter, Bookmarks, Markers (`marks`).
    pub marks: crate::marks::Marks,
    /// The Command Palette (⌘K) and its registry of commands.
    pub palette: crate::palette_ui::Palette,
    /// Settings and the Log Format editors.
    pub set: crate::settings::SettingsState,
    pub fmt: crate::log_format_ui::FormatState,
    /// The Devices dock and the Device tabs.
    pub dev: crate::devices::Devs,
    /// The Focus Pane's Focus Tabs: their lines, Find, and the pane's gutter.
    pub fp: crate::focus_pane::Fp,
    /// The Terminal of the log tab (`/` commands, `!` on a Device).
    pub term: crate::terminal::Term,
    /// The Commands dock, the Commands tabs and the Terminal's pins.
    pub cmds: crate::commands::Cmds,
    /// What the Log Spaces menu asks first: Rename…, Remove Log Space….
    pub ask: crate::space_ask::SpaceAsk,
    /// Live Log Spaces: what they show, Follow, the picker on a Device.
    pub live: crate::live::Live,
    /// The Bottom View: where each part sits, its sizes, the Bookmarks lists.
    pub bottom: crate::bottom::Bottom,
}

impl Ws {
    /// Made once, in the root component (its signals live as long as the window).
    pub fn new() -> Self {
        Ws {
            root: Owner::current(),
            spaces: signal(Vec::new()),
            file: signal(None),
            next_id: signal(1),
            stats: signal(None),
            shown_name: signal(String::new()),
            status: signal(String::from("No Log Space")),
            pk_open: signal(false),
            pk_q: signal(String::new()),
            pk_ticked: signal(Vec::new()),
            pk_into: signal(None),
            pk_into_menu: signal(false),
            pk_field: element_ref(),
            recent: signal(picker::load_recent()),
            open_menu: signal(false),
            selected: signal(None),
            left: signal(Some(LeftPanel::Spaces)),
            side: signal(true),
            panel: signal(Panel::Filter),
            focus_open: signal(false),
            gt_q: signal(String::new()),
            gt_field: element_ref(),
            undo_stack: signal(Vec::new()),
            toast: signal(String::new()),
            toast_undo: signal(false),
            toast_seq: signal(0),
            regex: signal(false),
            cols: signal(Cols { source: true, level: true, module: true, message: true }),
            det_cols: signal(Vec::new()),
            query: signal(String::new()),
            time_from: signal(String::new()),
            time_to: signal(String::new()),
            list: element_ref(),
            pages: signal(Vec::new()),
            page: signal(None),
            sb: crate::left_dock::Sidebar::new(),
            pk_names: crate::picker_ui::PkNames::new(),
            pk_opt: crate::picker_ui::PkOpts::new(),
            search: crate::search::Search::new(),
            fh: crate::filter_hl::FilterHl::new(),
            marks: crate::marks::Marks::new(),
            palette: crate::palette_ui::Palette::new(),
            set: crate::settings::SettingsState::new(),
            fmt: crate::log_format_ui::FormatState::new(),
            dev: crate::devices::Devs::new(),
            fp: crate::focus_pane::Fp::new(),
            term: crate::terminal::Term::new(),
            cmds: crate::commands::Cmds::new(),
            ask: crate::space_ask::SpaceAsk::new(),
            live: crate::live::Live::new(),
            bottom: crate::bottom::Bottom::new(),
        }
    }

    pub fn gt_read(self) -> (GoTo, Option<(u64, u64)>) {
        let Ws { stats, gt_q, .. } = self;
        let span = stats.with(|s| s.as_ref().and_then(|s| Some((s.first_ms?, s.last_ms?))));
        (parse_go_to(&gt_q.get(), span.map(|(_, last)| last)), span)
    }

    pub fn gt_target(self) -> Option<u64> {
        let gt_read = move || self.gt_read();
        match gt_read() {
            (GoTo::At(t), Some((first, last))) if t >= first && t <= last => Some(t),
            _ => None,
        }
    }

    pub fn show_line(self, n: usize) {
        let Ws { selected, list, .. } = self;
        selected.set(Some(n));
        list.scroll_to_index(n as u32, percentage(0.3), px(0.0), false);
    }

    pub fn say(self, text: String) {
        self.toast_for(text, false);
    }

    /// A change that ⌘Z takes back: says `text` with Undo.
    pub fn did(self, text: String, undo: Undo) {
        let mut v = self.undo_stack.get();
        v.push(undo);
        self.undo_stack.set(v);
        self.toast_for(text, true);
    }

    fn toast_for(self, text: String, undo: bool) {
        let Ws { toast, toast_undo, toast_seq, .. } = self;
        let seq = toast_seq.get() + 1;
        toast_seq.set(seq);
        toast.set(text);
        toast_undo.set(undo);
        set_timeout(std::time::Duration::from_secs(6), move || {
            if toast_seq.get() == seq {
                toast.set(String::new());
                toast_undo.set(false);
            }
        });
    }

    pub fn go_to_time(self) {
        let Ws { file, selected, gt_q, .. } = self;
        let show_line = move |n: usize| self.show_line(n);
        let gt_target = move || self.gt_target();
        let (Some(target), Some(sp)) = (gt_target(), file.get()) else { return };
        let f = sp.space.clone();
        let typed = gt_q.get().trim().to_string();
        spawn(async move {
            let f2 = f.clone();
            let Ok(Some((n, ts))) = blocking(move || f.first_at_or_after(target)).await else { return };
            let prev = selected.get();
            show_line(n);
            gt_q.set(String::new());
            // The clock part of what was typed (`2026-12-08 10:06` -> `10:06`); a relative `-15m` always says where it landed.
            let typed_clock = typed.rsplit([' ', 'T']).next().unwrap_or(&typed);
            let after = if !typed.starts_with('-') && clock(&ts).starts_with(typed_clock) { String::new() } else { format!(" — first line after {}", fmt_clock(target)) };
            let src = f2.raw(n).map(|(_, src)| src).unwrap_or_default();
            self.did(format!("Went to {ts} · {src}{after}"), Undo::Line(prev));
        });
    }

    /// ⌘Z, or the toast's Undo: takes back the newest change.
    pub fn undo(self) {
        let Ws { selected, undo_stack, toast, toast_undo, .. } = self;
        let mut v = undo_stack.get();
        let Some(last) = v.pop() else { return };
        undo_stack.set(v);
        match last {
            Undo::Line(Some(n)) => self.show_line(n),
            Undo::Line(None) => selected.set(None),
            Undo::Marks(kept) => self.marks.kept.set(kept),
            Undo::Files(files) => crate::commands::restore(self, files),
        }
        toast.set(String::new());
        toast_undo.set(false);
    }

    pub fn activate(self, sp: Option<SharedSpace>) {
        let Ws { file, stats, shown_name, selected, list, .. } = self;
        stats.set(sp.as_ref().map(|s| s.space.stats.clone()));
        shown_name.set(sp.as_ref().map(|s| s.space.name.clone()).unwrap_or_default());
        file.set(sp);
        self.page.set(None);
        selected.set(None);
        self.marks.lines.set(Vec::new());
        self.marks.text_sel.set(None);
        list.scroll_to_index(0, percentage(0.0), px(0.0), false);
    }

    pub fn open_space(self, paths: Vec<PathBuf>, into: Option<u64>) {
        self.open_space_as(paths, into, None, Vec::new());
    }

    /// Opens `paths` as a new Log Space called `name` (None: named after
    /// them, numbered if taken), or into the open space `into`. `names` are
    /// the files' names in the order of `paths`; a file without one gets its
    /// file name, numbered if the space has it.
    pub fn open_space_as(self, paths: Vec<PathBuf>, into: Option<u64>, name: Option<String>, names: Vec<String>) {
        let Ws { spaces, .. } = self;
        if paths.is_empty() {
            return;
        }
        // Files go into an open Static space only: a Live one is built from what it follows.
        let target = into.filter(|&id| !crate::live::is_live(self, id) && spaces.with(|v| v.iter().any(|s| s.id == id)));
        let suggested = name_of(&paths);
        let add = move |base: Vec<PathBuf>, base_names: Vec<String>| {
            let (mut all, mut all_names) = (base, base_names);
            let mut names = names.clone().into_iter();
            for p in &paths {
                let given = names.next();
                if !all.contains(p) {
                    all.push(p.clone());
                    let n = given.unwrap_or_else(|| crate::space::file_names(std::slice::from_ref(p), &all_names).remove(0));
                    all_names.push(n);
                }
            }
            (all, all_names)
        };
        match target {
            // Into an open space: its files as they are when the read starts, then these.
            Some(id) => self.load_planned(
                Some(id),
                Rc::new(move |cur: Option<&SharedSpace>| {
                    let t = cur?;
                    let (all, names) = add(t.space.files.iter().map(|f| f.path.clone()).collect(), t.space.files.iter().map(|f| f.name.clone()).collect());
                    Some((t.space.name.clone(), all, names))
                }),
            ),
            None => {
                let taken = spaces.with(|v| v.iter().map(|s| s.space.name.clone()).collect::<Vec<_>>());
                let label = name.unwrap_or_else(|| numbered(&suggested, &taken));
                let (all, names) = add(Vec::new(), Vec::new());
                self.load_space(None, label, all, names);
            }
        }
    }

    /// Reads `all` (called `names`) as the Log Space `label`: the open space
    /// `id` again, or a new one; then shows it and remembers it in Recent.
    pub fn load_space(self, id: Option<u64>, space_label: String, all: Vec<PathBuf>, names: Vec<String>) {
        self.load_planned(id, Rc::new(move |_: Option<&SharedSpace>| Some((space_label.clone(), all.clone(), names.clone()))));
    }

    /// As [`Ws::load_space`], with what to read worked out by `plan` from the
    /// open space `id` (None for a new space). The space is read again from
    /// `plan` if it changed while it was read (another open into it, a rename),
    /// so neither change is lost; if its tab was closed meanwhile, the read is
    /// dropped and the space stays closed.
    pub fn load_planned(self, id: Option<u64>, plan: Plan) {
        let Ws { root, spaces, next_id, status, recent, .. } = self;
        let say = move |t: String| self.say(t);
        let activate = move |sp: Option<SharedSpace>| self.activate(sp);
        let base = id.and_then(|id| spaces.with_untracked(|v| v.iter().find(|s| s.id == id).cloned()));
        if id.is_some() && base.is_none() {
            return;
        }
        let Some((space_label, all, names)) = plan(base.as_ref()) else { return };
        let base = base.map(|b| b.space);
        let count = all.len();
        // What the Done line names: the file's own name, as the space shows it.
        let what = if count == 1 {
            names.first().filter(|n| !n.trim().is_empty()).cloned().unwrap_or_else(|| all[0].file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default())
        } else {
            format!("{count} files")
        };
        status.set(format!("Opening {count} file{}…", if count == 1 { "" } else { "s" }));
        root.run(|| spawn(async move {
            let label = space_label.clone();
            let opened = all.clone();
            // An Archive opens as the files inside it.
            let open = move || {
                let (opened, names) = crate::archives::expand(&opened, &names).map_err(std::io::Error::other)?;
                Space::open_named(label, &opened, &names, RULER_BUCKETS, CONTENTS_LABELS)
            };
            match blocking(open).await {
                Ok(Ok(sp)) => {
                    let mut v = spaces.get_untracked();
                    let id = match id {
                        Some(id) => {
                            let Some(i) = v.iter().position(|s| s.id == id) else {
                                // Its tab was closed while it was read: it stays closed.
                                status.set(String::new());
                                return;
                            };
                            if base.as_ref().is_some_and(|b| !Arc::ptr_eq(b, &v[i].space)) {
                                // It changed meanwhile: read it again from what it is now.
                                self.load_planned(Some(id), plan);
                                return;
                            }
                            id
                        }
                        None => {
                            let id = next_id.get_untracked();
                            next_id.set(id + 1);
                            id
                        }
                    };
                    let shared = SharedSpace { id, space: Arc::new(sp), part: None };
                    match v.iter().position(|s| s.id == id) {
                        Some(i) => v[i] = shared.clone(),
                        None => v.push(shared.clone()),
                    }
                    spaces.set(v);
                    activate(Some(shared));
                    status.set(String::new());
                    say(format!("Opened {what} in {space_label}"));
                    // Copies of a Device's files: its own Recent entry opens them again.
                    let copies = picker::config_dir().join("device-copies");
                    if !all.iter().all(|p| p.starts_with(&copies)) {
                        let mut r = recent.get();
                        picker::remember(&mut r, Recent::local(space_label, all));
                        recent.set(r);
                    }
                }
                Ok(Err(e)) => {
                    status.set(String::new());
                    say(format!("Could not open: {e}"));
                }
                Err(e) => {
                    status.set(String::new());
                    say(format!("Could not open: {e}"));
                }
            }
        }));
    }

    pub fn close_space(self, id: u64) {
        let Ws { spaces, file, .. } = self;
        let activate = move |sp: Option<SharedSpace>| self.activate(sp);
        let mut v = spaces.get();
        let Some(i) = v.iter().position(|s| s.id == id) else { return };
        v.remove(i);
        let was_shown = file.with(|f| f.as_ref().is_some_and(|f| f.id == id));
        let next = v.get(i.min(v.len().saturating_sub(1))).cloned();
        spaces.set(v);
        if was_shown {
            activate(next);
        }
    }

    pub fn open_picker(self) {
        let Ws { pk_open, pk_q, pk_ticked, pk_into, pk_into_menu, pk_field, open_menu, .. } = self;
        pk_q.set(String::new());
        pk_ticked.set(Vec::new());
        pk_into.set(None);
        pk_into_menu.set(false);
        open_menu.set(false);
        self.pk_names.reset();
        self.pk_opt.reset();
        self.live.pk.reset();
        pk_open.set(true);
        set_timeout(std::time::Duration::from_millis(30), move || pk_field.focus());
    }

    pub fn close_picker(self) {
        let Ws { pk_open, pk_into_menu, .. } = self;
        pk_open.set(false);
        pk_into_menu.set(false);
        self.pk_opt.pop.set(None);
    }

    /// A path on this Mac lists its folder; anything else (a server) waits for the Devices dock.
    pub fn pk_local(self) -> bool {
        picker::is_local(self.pk_q.get().trim())
    }

    pub fn pk_listing(self) -> Result<(PathBuf, String, Vec<Entry>), String> {
        let Ws { pk_q, .. } = self;
        let (dir, pat) = picker::split_query(pk_q.get().trim());
        picker::list(&dir, &pat).map(|v| (dir, pat, v)).map_err(|e| e.to_string())
    }

    pub fn pk_targets(self) -> Vec<PathBuf> {
        let Ws { pk_q, pk_ticked, .. } = self;
        let ticked = pk_ticked.get();
        if !ticked.is_empty() {
            return ticked;
        }
        let q = pk_q.get();
        let q = q.trim();
        if !picker::is_local(q) {
            return Vec::new();
        }
        let p = picker::expand(q);
        if p.is_file() {
            return vec![p];
        }
        let (dir, pat) = picker::split_query(q);
        if !picker::is_glob(&pat) {
            return Vec::new();
        }
        picker::list(&dir, &pat).map(|v| v.into_iter().filter(|e| !e.is_dir).map(|e| e.path).collect()).unwrap_or_default()
    }

    pub fn pk_go(self) {
        // A Device typed: Follow (or Copy whole).
        if !self.pk_q.get().trim().is_empty() && !self.pk_local() {
            crate::live::picker::go(self);
            return;
        }
        crate::picker_ui::go_local(self);
    }

    pub fn browse_mac(self) {
        let Ws { root, .. } = self;
        let open_space = move |p: Vec<PathBuf>, into: Option<u64>| self.open_space(p, into);
        let close_picker = move || self.close_picker();
        close_picker();
        root.run(|| spawn(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::files().multiple(true).title("Open log files").button_label("Open");
            if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                open_space(paths, None);
            }
        }));
    }

    /// Opens `p` in its own tab (or shows its tab, if it is open).
    pub fn show_page(self, p: Page) {
        let mut v = self.pages.get();
        if !v.contains(&p) {
            v.push(p.clone());
            self.pages.set(v);
        }
        self.page.set(Some(p));
    }

    /// Closes the tab of `p`; if it showed, the Log Space shows again. A
    /// Device's tab disconnects it.
    pub fn close_page(self, p: &Page) {
        // A Log Format with changes not saved asks first.
        if crate::log_format_ui::ask_before_close(self, p) {
            return;
        }
        let mut v = self.pages.get();
        v.retain(|x| x != p);
        self.pages.set(v);
        if self.page.with(|s| s.as_ref() == Some(p)) {
            self.page.set(None);
        }
        // Closing a Device's tab is how it disconnects.
        if let Page::Device(n) = p {
            crate::devices::tab_closed(self, n);
        }
    }

    pub fn line_count(self) -> usize {
        self.file.with(|f| f.as_ref().map_or(0, |f| f.space.len()))
    }

    pub fn merged(self) -> bool {
        self.file.with(|f| f.as_ref().is_some_and(|f| f.space.is_merged()))
    }

    pub fn space_name(self) -> String {
        let Ws { shown_name, .. } = self;
        let n = shown_name.get();
        if n.is_empty() { "No Log Space".to_string() } else { n }
    }

    pub fn selected_text(self) -> Option<(usize, String, String)> {
        let Ws { file, selected, .. } = self;
        let (Some(sp), Some(n)) = (file.get(), selected.get()) else { return None };
        let (line, src) = sp.space.raw(n)?;
        Some((n, line, src))
    }
}
