//! The workspace's state: every signal of the window in one `Copy` handle
//! ([`Ws`]), and what the parts of the UI do with it (open and show Log
//! Spaces, the Open picker, Go to time, the status bar's note).
//!
//! Each part of the UI (`left_dock`, `right_dock`, ...) is a function of a
//! `Ws`: it reads and writes these signals and calls these actions.

use crate::file::{GoTo, Stats, clock, fmt_clock, parse_go_to};
use crate::kit::ic;
use crate::picker::{self, Entry, Recent};
use crate::saved::{SourceSpec, SpaceEntry, SpaceKind, TabRef, ViewState, schedule_save};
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
    /// Close list: the Bookmarks, the Bookmarks lists, the open one and
    /// their names as they were.
    Lists { kept: crate::marks::Kept, lists: Vec<u32>, list: u32, names: Vec<(u32, String)> },
    /// Terminal Command files as they were (`None`: the file was not there).
    Files(Vec<(PathBuf, Option<String>)>),
    /// A Log Space removed: put back at `index` in the sidebar, with its
    /// tabs at their places (`tabs`), the one that showed (`shown`), and its
    /// Bookmarks and Markers.
    RemoveSpace(Box<Removed>),
    /// The columns as they were before one was hidden from its Column
    /// Header, in the view it was hidden in (a Log Space or a File View).
    Cols { at: Option<(u64, Option<usize>)>, cols: Cols, det: Vec<String> },
    /// The Filter and its Time Range as they were before "Clear all" or the
    /// Time Range's ×, in the view it was cleared in.
    Filter { at: Option<(u64, Option<usize>)>, filter: log_core::filter::FilterState, from: String, to: String },
    /// The Highlight Rules as they were before one was edited, recolored,
    /// moved or removed (the Project's: in every Log Space).
    Rules(Vec<crate::filter_hl::Rule>),
}

/// What Remove Log Space took away, for its Undo.
#[derive(Clone, PartialEq, Debug)]
pub struct Removed {
    pub entry: SpaceEntry,
    pub index: usize,
    pub tabs: Vec<(usize, TabRef)>,
    /// The tab of it that showed (its Log Space, or a File View), if one did.
    pub shown: Option<Option<usize>>,
    pub collapsed: bool,
    pub bookmarks: Vec<crate::marks::Bookmark>,
    pub markers: Vec<crate::marks::RowMarks>,
}

/// A short note in the status bar, with at most one button. `seq` tells one
/// note from the next (each said note gets a new one).
#[derive(Clone, PartialEq, Debug)]
pub struct Toast {
    pub text: String,
    pub button: Option<ToastButton>,
    pub seq: u64,
}

/// The toast's button: Undo (⌘Z), or another action.
#[derive(Clone, PartialEq, Debug)]
pub enum ToastButton {
    Undo,
    Act(ToastAction),
}

thread_local! {
    /// The `seq` of the newest toast said.
    static TOAST_SEQ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What the toast's button does when it is not Undo.
#[derive(Clone, PartialEq, Debug)]
pub enum ToastAction {
    /// "Make a new one": opens `paths` as a new Static Log Space, even though
    /// one of the same files is there.
    NewSpace { paths: Vec<PathBuf>, name: Option<String>, names: Vec<String> },
}

impl ToastAction {
    pub fn label(&self) -> &'static str {
        match self {
            ToastAction::NewSpace { .. } => "Make a new one",
        }
    }
}

/// What reading files for a Log Space came to: its lines, or a Static Log
/// Space of the same files that is already there (its id and name).
enum Opened {
    Read(Space),
    Existing(u64, String),
}

/// One file of a Static Log Space, as compared for "the same files": its
/// canonical path, or an Archive Entry's Archive (canonical) and name in it.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum FileKey {
    File(PathBuf),
    Entry(PathBuf, String),
}

/// The files read from `sources`, order and repeats aside. Blocking (it
/// asks the file system for canonical paths).
fn file_keys(sources: impl Iterator<Item = SourceSpec>) -> std::collections::BTreeSet<FileKey> {
    let canon = |p: PathBuf| std::fs::canonicalize(&p).unwrap_or(p);
    sources
        .map(|s| match s {
            SourceSpec::ArchiveEntry { archive, inner } => FileKey::Entry(canon(archive), inner),
            SourceSpec::Local(p) | SourceSpec::RemoteCopy { data_path: p, .. } => FileKey::File(canon(p)),
            // Not in a Static Log Space: never the same as a file.
            other => FileKey::Entry(PathBuf::new(), other.label()),
        })
        .collect()
}

/// Stretches of the file the overview ruler marks, and clock labels of the Contents dock.
pub const RULER_BUCKETS: usize = 72;
pub const CONTENTS_LABELS: usize = 6;

/// What the log tab shows: a Log Space as read (`SpaceEntry::loaded`),
/// shared with the row closures; signals compare by its id.
/// `part` is the file shown alone (a click on it in the sidebar): `space` is
/// then that file's own view, and `id` still the Log Space's.
#[derive(Clone)]
pub struct SharedSpace {
    pub id: u64,
    pub space: Arc<Space>,
    pub part: Option<usize>,
}

/// What to read for a Log Space, worked out from its entry as it is when
/// the read starts: the entry with its name, files and their names as they
/// are to be read; None: nothing to read any more.
pub type Plan = Rc<dyn Fn(&SpaceEntry) -> Option<SpaceEntry>>;

/// A read of a Log Space from a [`Plan`]: the entry it was worked out from,
/// whether a tab showed it then, and whether the Done line says what was opened.
struct Guard {
    base: SpaceEntry,
    plan: Plan,
    tabbed: bool,
    opened: bool,
}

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

    /// What it shows, as rows: see [`Build`].
    pub fn build(&self) -> Build {
        Build { key: self.key(), lineage: self.space.lineage() }
    }
}

/// What a view shows, as rows: its [`SharedSpace::key`] and
/// [`Space::lineage`](crate::space::Space::lineage). The same while a Live
/// batch only adds rows at the end: the rows read stay as they were.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Build {
    pub key: u64,
    pub lineage: u64,
}

/// `all` (called `all_names`) with each of `paths` not in it yet, called by
/// `names` (in the order of `paths`) or its file name, numbered if taken.
fn with_new(mut all: Vec<PathBuf>, mut all_names: Vec<String>, paths: Vec<PathBuf>, names: Vec<String>) -> (Vec<PathBuf>, Vec<String>) {
    let mut names = names.into_iter();
    for p in paths {
        let given = names.next();
        if !all.contains(&p) {
            all.push(p.clone());
            let n = given.unwrap_or_else(|| crate::space::file_names(&[p], &all_names).remove(0));
            all_names.push(n);
        }
    }
    (all, all_names)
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
    pub fn tip(self) -> String {
        let (name, stroke) = match self {
            Panel::Filter => ("Filter", "mod+alt+1"),
            Panel::Columns => ("Columns", "mod+alt+2"),
            Panel::Highlights => ("Highlights", "mod+alt+3"),
        };
        format!("{name}  {}", crate::palette_ui::key_label(stroke))
    }
    pub fn button_id(self) -> &'static str {
        match self {
            Panel::Filter => "panel-filter",
            Panel::Highlights => "panel-highlights",
            Panel::Columns => "panel-columns",
        }
    }
}

/// The columns switched off in Columns, one switch for the Main View and
/// the Bottom View both, by the name of the column in the Log Format the
/// Log Space reads with (`level`, `module`, `pid`, …; ADR-0022): every
/// column of the format not listed here shows. TIMESTAMP and MESSAGE have
/// no switch: they always show. A Log Space keeps its own (in its `ViewState`).
#[derive(Clone, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(from = "SavedCols")]
pub struct Cols {
    /// The file of each row: shown only in a Log Space of several files.
    pub source: bool,
    /// SOURCE was switched in Columns: Settings' Source Column no longer sets it.
    pub source_own: bool,
    /// The columns of the Log Format switched off, by field name.
    pub off: Vec<String>,
}

/// `Cols` as kept, also as kept before the columns followed the Log Format
/// (`level` and `module` switches), which become the same columns off.
#[derive(serde::Deserialize)]
struct SavedCols {
    #[serde(default = "yes")]
    source: bool,
    #[serde(default)]
    source_own: bool,
    #[serde(default)]
    off: Vec<String>,
    #[serde(default)]
    level: Option<bool>,
    #[serde(default)]
    module: Option<bool>,
}

fn yes() -> bool {
    true
}

impl From<SavedCols> for Cols {
    fn from(s: SavedCols) -> Self {
        let mut off = s.off;
        for (key, on) in [("level", s.level), ("module", s.module)] {
            if on == Some(false) && !off.iter().any(|k| k == key) {
                off.push(key.to_string());
            }
        }
        Cols { source: s.source, source_own: s.source_own, off }
    }
}

/// A column the Main View and the Bottom View draw, besides the gutter and
/// MESSAGE (always last, stretching): in the order of [`Cols::layout`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ViewCol {
    Time,
    Source,
    Level,
    Module,
    /// A field of the Log Format that is not a fixed column (`pid`, `thread`).
    Field(String),
    /// A Detected Field switched on.
    Detected(String),
}

impl ViewCol {
    /// Its key: the test ids' and `Cols::off`'s (`time`, `source`, `level`, `module`, the field's name).
    pub fn key(&self) -> &str {
        match self {
            ViewCol::Time => "time",
            ViewCol::Source => "source",
            ViewCol::Level => "level",
            ViewCol::Module => "module",
            ViewCol::Field(k) | ViewCol::Detected(k) => k,
        }
    }

    /// Its name in the Column Headers and in Columns: as the Log Format names it.
    pub fn name(&self) -> String {
        match self {
            ViewCol::Time => "TIMESTAMP".into(),
            ViewCol::Detected(k) => k.clone(),
            other => other.key().to_uppercase(),
        }
    }
}

/// A column of the Log Format (or SOURCE) as Columns lists it, from the
/// format's fields: `timestamp` -> TIMESTAMP, `message` -> None (MESSAGE
/// is listed last on its own).
fn format_col(field: &str) -> Option<ViewCol> {
    Some(match field {
        "timestamp" => ViewCol::Time,
        "level" => ViewCol::Level,
        "module" => ViewCol::Module,
        "message" => return None,
        f => ViewCol::Field(f.to_string()),
    })
}

impl Cols {
    /// A new Log Space's columns: every column of its format on, SOURCE as
    /// Settings' Source Column says.
    pub fn starting(source: bool) -> Self {
        Cols { source, source_own: false, off: Vec::new() }
    }

    /// Whether the column `key` of the format is switched on.
    pub fn on(&self, key: &str) -> bool {
        !self.off.iter().any(|k| k == key)
    }

    /// Switches the column `key` (SOURCE: `source`) on or off.
    pub fn flip(&mut self, key: &str) {
        if key == "source" {
            self.source = !self.source;
            self.source_own = true;
        } else if let Some(i) = self.off.iter().position(|k| k == key) {
            self.off.remove(i);
        } else {
            self.off.push(key.to_string());
        }
    }

    /// The columns Columns lists, in order, for a Log Format of `fields`:
    /// its columns in its order, TIMESTAMP first when it has none, SOURCE
    /// right after TIMESTAMP in a Log Space of several files (`merged`).
    /// MESSAGE is not among them: it is always last.
    pub fn listed(fields: &[String], merged: bool) -> Vec<ViewCol> {
        let mut out: Vec<ViewCol> = Vec::new();
        for f in fields {
            if let Some(c) = format_col(f) {
                if !out.contains(&c) {
                    out.push(c);
                }
            }
        }
        if !out.contains(&ViewCol::Time) {
            out.insert(0, ViewCol::Time);
        }
        if merged {
            let at = out.iter().position(|c| *c == ViewCol::Time).map_or(0, |i| i + 1);
            out.insert(at, ViewCol::Source);
        }
        out
    }

    /// The columns both views draw, in order (ADR-0022): those of
    /// [`Cols::listed`] switched on, then the Detected Fields switched on
    /// (`det`) that are not the format's own; MESSAGE comes after them all.
    pub fn layout(&self, fields: &[String], merged: bool, det: &[String]) -> Vec<ViewCol> {
        let mut out: Vec<ViewCol> = Cols::listed(fields, merged)
            .into_iter()
            .filter(|c| match c {
                ViewCol::Time => true,
                ViewCol::Source => self.source,
                c => self.on(c.key()),
            })
            .collect();
        for d in det {
            if !fields.iter().any(|f| f == d) {
                out.push(ViewCol::Detected(d.clone()));
            }
        }
        out
    }

    /// How many columns of the format (and SOURCE, in a Log Space of
    /// several files) are switched off ("+N hidden").
    pub fn hidden(&self, fields: &[String], merged: bool) -> usize {
        Cols::listed(fields, merged)
            .iter()
            .filter(|c| match c {
                ViewCol::Time => false,
                ViewCol::Source => !self.source,
                c => !self.on(c.key()),
            })
            .count()
    }

    /// "Show all": every column of the format, and SOURCE, on again.
    pub fn show_all(&mut self, merged: bool) {
        self.off.clear();
        if merged && !self.source {
            self.source = true;
            self.source_own = true;
        }
    }

    /// Keeps the switches of the columns a Log Format of `fields` has: a
    /// column it no longer has forgets its switch (ADR-0022).
    pub fn keep_only(&mut self, fields: &[String]) {
        self.off.retain(|k| fields.iter().any(|f| f == k));
    }
}

/// Every signal of the workspace window.
#[derive(Clone, Copy)]
pub struct Ws {
    /// Tasks that must outlive the element that starts them (an open started
    /// from the picker, which closes at once) run under the window's owner.
    pub root: Owner,
    /// Every Log Space, read or not, in sidebar order (`saved`); the tabs, in
    /// tab order; and what the log tab shows (a tab's Log Space or File View),
    /// with its counts and name.
    pub spaces: Signal<Vec<SpaceEntry>>,
    pub tabs: Signal<Vec<TabRef>>,
    pub file: Signal<Option<SharedSpace>>,
    /// What `file` shows, as rows ([`Build`]). The same while a Live batch
    /// only adds rows at the end, so what reads it (a row on screen) is not
    /// drawn again for one; it reads `file` untracked.
    pub build: Memo<Option<Build>>,
    /// The key of the view `file` shows ([`Ws::view_key`]): its Log Space's id and the
    /// file of a File View. The same for every Live batch, so what only needs to know
    /// which view shows reads this, not `file`.
    pub shown_key: Memo<Option<(u64, Option<usize>)>>,
    pub next_id: Signal<u64>,
    pub stats: Signal<Option<Stats>>,
    pub shown_name: Signal<String>,
    pub status: Signal<String>,
    /// The Open picker (⌘O), and its Recent list.
    pub pk: crate::picker_ui::Picker,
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
    /// The short note in the status bar, if one shows.
    pub toast: Signal<Option<Toast>>,
    pub regex: Signal<bool>,
    pub cols: Signal<Cols>,
    /// How wide each column is, for the Column Headers and the rows of both
    /// views: the longest value it holds (`grid::col_widths`).
    pub(crate) widths: Signal<crate::grid::ColWidths>,
    /// Detected columns switched on in Columns (off by default), by key.
    pub det_cols: Signal<Vec<String>>,
    pub query: Signal<String>,
    pub time_from: Signal<String>,
    pub time_to: Signal<String>,
    /// The Parsed View's list (to scroll it).
    pub list: ElementRef,
    /// The Main View's horizontal scroll view (the header and the rows).
    pub hscroll: ElementRef,
    /// How wide the Main View's sideways scroll view is (its viewport).
    pub hscroll_w: Signal<f32>,
    /// The open pages (tabs that are not Log Spaces), and the one shown: while
    /// one shows, the center is that page instead of the Log Space in `file`.
    pub pages: Signal<Vec<Page>>,
    pub page: Signal<Option<Page>>,
    /// The Device whose tab shows (None: a Log Space or another page). A memo,
    /// so the status bar and right dock (one per Device) are not made again on
    /// every change of page, only when the Device changes.
    pub shown_dev: Memo<Option<String>>,
    /// The Log Spaces sidebar: which spaces are collapsed.
    pub sb: crate::left_dock::Sidebar,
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
    /// The Theme in use and its picker.
    pub theme: crate::theme_ui::ThemeState,
    pub fmt: crate::log_format_ui::FormatState,
    /// The Devices dock and the Device tabs.
    pub dev: crate::devices::Devs,
    /// The Focus Pane's Focus Tabs: their lines, Find, and the pane's gutter.
    pub fp: crate::focus_pane::Fp,
    /// The Terminal of the log tab (`/` commands, `!` on a Device).
    pub term: crate::terminal::Term,
    /// The Commands dock, the Commands tabs and the Terminal's pins.
    pub cmds: crate::commands::Cmds,
    /// What the Log Spaces menu asks first: Rename….
    pub ask: crate::space_ask::SpaceAsk,
    /// Live Log Spaces: what they show, Follow, the picker on a Device.
    pub live: crate::live::Live,
    /// The Bottom View: where each part sits, its sizes, the Bookmarks lists.
    pub bottom: crate::bottom::Bottom,
    /// Search History: Search's and Focus Find's, and the list open.
    pub hist: crate::history::Hist,
}

impl Ws {
    /// Made once, in the root component (its signals live as long as the window).
    pub fn new() -> Self {
        let file: Signal<Option<SharedSpace>> = signal(None);
        let live = crate::live::Live::new();
        let page: Signal<Option<Page>> = signal(None);
        Ws {
            root: Owner::current(),
            spaces: signal(Vec::new()),
            tabs: signal(Vec::new()),
            file,
            build: computed(move || file.with(|f| f.as_ref().map(SharedSpace::build))),
            shown_key: computed(move || file.with(|f| f.as_ref().map(|f| (f.id, f.part)))),
            next_id: signal(1),
            stats: signal(None),
            shown_name: signal(String::new()),
            status: signal(String::from("No Log Space")),
            pk: crate::picker_ui::Picker::new(),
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
            toast: signal(None),
            regex: signal(false),
            cols: signal(Cols::starting(true)),
            det_cols: signal(Vec::new()),
            widths: signal(crate::grid::ColWidths::default()),
            query: signal(String::new()),
            time_from: signal(String::new()),
            time_to: signal(String::new()),
            list: element_ref(),
            hscroll: element_ref(),
            hscroll_w: signal(0.0),
            pages: signal(Vec::new()),
            page,
            shown_dev: computed(move || match page.get() {
                Some(Page::Device(n)) => Some(n),
                _ => None,
            }),
            sb: crate::left_dock::Sidebar::new(),
            search: crate::search::Search::new(),
            fh: crate::filter_hl::FilterHl::new(),
            marks: crate::marks::Marks::new(),
            palette: crate::palette_ui::Palette::new(),
            set: crate::settings::SettingsState::new(),
            theme: crate::theme_ui::ThemeState::new(),
            fmt: crate::log_format_ui::FormatState::new(),
            dev: crate::devices::Devs::new(),
            fp: crate::focus_pane::Fp::new(),
            term: crate::terminal::Term::new(file, live.info),
            cmds: crate::commands::Cmds::new(),
            ask: crate::space_ask::SpaceAsk::new(),
            live,
            bottom: crate::bottom::Bottom::new(),
            hist: crate::history::Hist::new(),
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
        self.toast_for(text, None);
    }

    /// Says `text` with a button that does `action`.
    pub fn say_with(self, text: String, action: ToastAction) {
        self.toast_for(text, Some(ToastButton::Act(action)));
    }

    /// The toast's button (not Undo): does what it says, and the toast goes.
    pub fn toast_act(self) {
        let Some(action) = self.toast.with_untracked(|t| match t.as_ref().and_then(|t| t.button.as_ref()) {
            Some(ToastButton::Act(a)) => Some(a.clone()),
            _ => None,
        }) else {
            return;
        };
        self.toast.set(None);
        match action {
            ToastAction::NewSpace { paths, name, names } => self.open_space_as(paths, None, name, names),
        }
    }

    /// A change that ⌘Z takes back: says `text` with Undo.
    pub fn did(self, text: String, undo: Undo) {
        let mut v = self.undo_stack.get();
        v.push(undo);
        self.undo_stack.set(v);
        self.toast_for(text, Some(ToastButton::Undo));
    }

    /// Shows `text` (with `button`) for six seconds, unless another note comes first.
    fn toast_for(self, text: String, button: Option<ToastButton>) {
        let toast = self.toast;
        let seq = TOAST_SEQ.with(|s| {
            s.set(s.get() + 1);
            s.get()
        });
        toast.set(Some(Toast { text, button, seq }));
        // Under the window's owner: a note said from a menu item outlives the menu.
        self.root.run(|| {
            set_timeout(std::time::Duration::from_secs(6), move || {
                if toast.with(|t| t.as_ref().map(|t| t.seq)) == Some(seq) {
                    toast.set(None);
                }
            })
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

    /// "Hide column" of a Column Header: switches column `key` off in both
    /// views (`source`, `level`, `module`, or a Detected Field's key, which
    /// is then no longer read), with an Undo. TIMESTAMP and MESSAGE always show.
    pub fn hide_column(self, key: &str) {
        let (before, det) = (self.cols.get_untracked(), self.det_cols.get_untracked());
        let mut c = before.clone();
        let fields = untracked(|| self.fmt_fields());
        let listed = Cols::listed(&fields, true);
        let name = match key {
            "time" | "message" => return,
            k if det.iter().any(|d| d == k) && !fields.iter().any(|f| f == k) => {
                self.det_cols.set(det.iter().filter(|d| *d != k).cloned().collect());
                k.to_string()
            }
            k => match listed.iter().find(|c| c.key() == k) {
                Some(col) => {
                    if k == "source" {
                        c.source = false;
                        c.source_own = true;
                    } else if c.on(k) {
                        c.flip(k);
                    }
                    col.name()
                }
                None => return,
            },
        };
        self.cols.set(c);
        let at = self.view_key();
        self.did(format!("Hid {name}"), Undo::Cols { at, cols: before, det });
    }

    /// "Show all" of Columns: every column of the Log Format (and SOURCE)
    /// switched off shows again; Detected Fields stay as they are. Undone with ⌘Z.
    pub fn show_all_columns(self) {
        let (before, det) = (self.cols.get_untracked(), self.det_cols.get_untracked());
        let n = untracked(|| self.cols_hidden());
        if n == 0 {
            return;
        }
        let mut c = before.clone();
        c.show_all(untracked(|| self.merged()));
        self.cols.set(c);
        let at = self.view_key();
        self.did(format!("Showed {}", crate::kit::plural(n, "column")), Undo::Cols { at, cols: before, det });
    }

    /// ⌘Z, or the toast's Undo: takes back the newest change.
    pub fn undo(self) {
        let Ws { selected, undo_stack, toast, .. } = self;
        let mut v = undo_stack.get();
        let Some(last) = v.pop() else { return };
        undo_stack.set(v);
        match last {
            Undo::Line(Some(n)) => self.show_line(n),
            Undo::Line(None) => selected.set(None),
            Undo::Marks(kept) => self.marks.kept.set(kept),
            Undo::Lists { kept, lists, list, names } => crate::bookmarks::put_lists_back(self, kept, lists, list, names),
            Undo::Files(files) => crate::commands::restore(self, files),
            Undo::RemoveSpace(r) => self.put_back(*r),
            // Only in the view it was hidden in (another tab shows: nothing).
            Undo::Cols { at, cols, det } => {
                if self.view_key() == at {
                    self.cols.set(cols);
                    self.det_cols.set(det);
                }
            }
            Undo::Filter { at, filter, from, to } => {
                if self.view_key() == at {
                    self.fh.filter.set(filter);
                    self.time_from.set(from);
                    self.time_to.set(to);
                }
            }
            Undo::Rules(rules) => {
                self.fh.cancel_edit();
                self.fh.recolor.set(None);
                self.fh.put_rules(rules);
            }
        }
        toast.set(None);
    }

    /// Shows `sp` (None: nothing) in the log tab. The view of what showed is
    /// kept in its Log Space (or File View), and the view `sp` kept is put
    /// back. `sp` gets a tab if its Log Space has none: the tab of its Log
    /// Space now shows it.
    pub fn activate(self, sp: Option<SharedSpace>) {
        let Ws { file, stats, shown_name, selected, list, .. } = self;
        let leaving = self.view_key();
        let arriving = sp.as_ref().map(|s| (s.id, s.part));
        if leaving != arriving {
            if let Some((id, part)) = leaving {
                let kept = ViewState::capture(self);
                self.spaces.update(|v| {
                    if let Some(e) = v.iter_mut().find(|e| e.id == id) {
                        e.keep_view(part, kept);
                    }
                });
            }
            let next = match arriving {
                Some((id, part)) => self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.view_of(part))),
                None => None,
            };
            next.unwrap_or_else(|| ViewState::fresh(self)).apply(self);
        }
        // A Log Space and each of its File Views have tabs of their own; a
        // new File View's tab goes after the tabs of its Log Space.
        if let Some((id, part)) = arriving {
            let mut tabs = self.tabs.get_untracked();
            if !tabs.iter().any(|t| t.space == id && t.part == part) {
                let at = tabs.iter().rposition(|t| t.space == id).map_or(tabs.len(), |i| i + 1);
                tabs.insert(at, TabRef { space: id, part, pinned: false });
                self.tabs.set(tabs);
            }
        }
        stats.set(sp.as_ref().map(|s| s.space.stats.clone()));
        shown_name.set(sp.as_ref().map(|s| s.space.name.clone()).unwrap_or_default());
        file.set(sp);
        self.page.set(None);
        selected.set(None);
        self.marks.lines.set(Vec::new());
        self.marks.text_sel.set(None);
        list.scroll_to_index(0, percentage(0.0), px(0.0), false);
        schedule_save(self);
    }

    /// The Log Spaces read now, merged, in sidebar order.
    pub fn loaded(self) -> Vec<SharedSpace> {
        self.spaces.with(|v| v.iter().filter_map(|e| Some(SharedSpace { id: e.id, space: e.loaded.clone()?, part: None })).collect())
    }

    /// The Log Space `id`, merged, if it is read now.
    pub fn loaded_space(self, id: u64) -> Option<SharedSpace> {
        self.spaces.with(|v| v.iter().find(|e| e.id == id).and_then(|e| Some(SharedSpace { id, space: e.loaded.clone()?, part: None })))
    }

    pub fn loaded_space_untracked(self, id: u64) -> Option<SharedSpace> {
        untracked(|| self.loaded_space(id))
    }

    /// The name of the Log Space `id`.
    pub fn name_of(self, id: u64) -> Option<String> {
        self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| e.name.clone()))
    }

    /// The names of every Log Space (a new one is numbered past them).
    pub fn names_taken(self) -> Vec<String> {
        self.spaces.with_untracked(|v| v.iter().map(|e| e.name.clone()).collect())
    }

    /// Puts `space` as the lines of the Log Space `id` (made, of `kind`, if
    /// there is none): it was read, read again, or a Live one grew.
    pub fn put_loaded(self, id: u64, kind: SpaceKind, space: Arc<Space>) {
        let mut v = self.spaces.get_untracked();
        match v.iter_mut().find(|e| e.id == id) {
            Some(e) => e.read_from(&space),
            None => {
                let mut e = SpaceEntry::new(id, space.name.clone(), kind, ViewState::for_new(self));
                e.read_from(&space);
                v.push(e);
            }
        }
        self.spaces.set(v);
    }

    /// The key of the view the log tab shows: its Log Space's id and the
    /// file of a File View (None: nothing shows). Not tracked.
    pub fn view_key(self) -> Option<(u64, Option<usize>)> {
        self.file.with_untracked(|f| f.as_ref().map(|f| (f.id, f.part)))
    }

    /// `view_key`, tracked: an effect or a view using it runs again when it changes
    /// (not for a Live batch: the memo `Ws::shown_key` stays equal).
    pub fn view_key_tracked(self) -> Option<(u64, Option<usize>)> {
        self.shown_key.get()
    }

    /// The tab the log tab shows (whether or not a page covers it).
    pub fn shown_tab(self) -> Option<usize> {
        let (id, part) = self.view_key()?;
        self.tabs.with_untracked(|v| v.iter().position(|t| t.space == id && t.part == part))
    }

    /// Shows tab `i`: its Log Space or File View, read first if it is not.
    pub fn activate_tab(self, i: usize) {
        let Some(t) = self.tabs.with_untracked(|v| v.get(i).copied()) else { return };
        crate::activity::record("switch-tab", format!("tab {} of {}", i + 1, self.tabs.with_untracked(|v| v.len())));
        self.open_entry(t.space, t.part);
    }

    /// Shows the Log Space `id` (or its file `part` alone, a File View) in
    /// its tab, or a new one: read again from its files first when no tab had it.
    pub fn open_entry(self, id: u64, part: Option<usize>) {
        let Some(e) = self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).cloned()) else { return };
        if let Some(space) = e.loaded.clone() {
            match part {
                Some(i) => self.show_file(id, i),
                None => self.activate(Some(SharedSpace { id, space, part: None })),
            }
            return;
        }
        match e.kind {
            SpaceKind::Live => {
                crate::live::reopen(self, id);
                // A File View shows its file again once the space reads (a Live Glob's files come later).
                if let Some(i) = part.filter(|_| self.loaded_space_untracked(id).is_some()) {
                    self.show_file(id, i);
                }
            }
            SpaceKind::Static => {
                if e.sources.is_empty() {
                    self.say(format!("Could not open {}: none of its files is here", e.name));
                    return;
                }
                // A file not there opens as missing; an Archive Entry gone
                // from the archive cache is unpacked again first.
                let recent = e.sources.iter().filter_map(|s| s.local_path()).collect();
                let format = e.format.clone();
                self.load_with(Some(id), e.name.clone(), recent, part, None, format, move || e.open_files());
            }
        }
    }

    pub fn open_space(self, paths: Vec<PathBuf>, into: Option<u64>) {
        self.open_space_as(paths, into, None, Vec::new());
    }

    /// Opens `paths` as a new Log Space called `name` (None: named after
    /// them, numbered if taken), or into the Log Space `into`. `names` are
    /// the files' names in the order of `paths`; a file without one gets its
    /// file name, numbered if the space has it.
    pub fn open_space_as(self, paths: Vec<PathBuf>, into: Option<u64>, name: Option<String>, names: Vec<String>) {
        self.open_as(paths, into, name, names, false);
    }

    /// Opens `paths` (files dropped, or chosen in the Open picker) as a new
    /// Static Log Space, unless a Static Log Space of exactly these files is
    /// there (in any order): that one opens instead, and the toast offers
    /// "Make a new one".
    pub fn open_new_space(self, paths: Vec<PathBuf>, name: Option<String>, names: Vec<String>) {
        self.open_as(paths, None, name, names, true);
    }

    fn open_as(self, paths: Vec<PathBuf>, into: Option<u64>, name: Option<String>, names: Vec<String>, check: bool) {
        if paths.is_empty() {
            return;
        }
        // Files go into a Static Log Space only: a Live one is built from what it follows.
        let target = into.filter(|&id| self.spaces.with_untracked(|v| v.iter().any(|e| e.id == id && e.kind == SpaceKind::Static)));
        let Some(id) = target else {
            let name_given = name.clone();
            let label = name.unwrap_or_else(|| numbered(&name_of(&paths), &self.names_taken()));
            let again = check.then(|| ToastAction::NewSpace { paths: paths.clone(), name: name_given.clone(), names: names.clone() });
            let (all, all_names) = with_new(Vec::new(), Vec::new(), paths, names);
            let recent = all.clone();
            self.load_with(None, label, recent, None, again, None, move || (all, all_names));
            return;
        };
        // Into a Log Space: its files as they are kept when the read starts, then these.
        self.load_planned(
            id,
            true,
            Rc::new(move |e: &SpaceEntry| {
                let mut e = e.clone();
                // Into a Log Space of one file: it takes that file's Log
                // Format (the first file's, when read), so its columns stay.
                if e.sources.len() == 1 {
                    e.format = None;
                }
                let mut names = names.clone().into_iter();
                for p in &paths {
                    let given = names.next();
                    if !e.sources.iter().any(|s| s.local_path().as_ref() == Some(p)) {
                        let n = given.unwrap_or_else(|| crate::space::file_names(std::slice::from_ref(p), &e.names).remove(0));
                        e.sources.push(SourceSpec::of_path(p));
                        e.names.push(n);
                    }
                }
                Some(e)
            }),
        );
    }

    /// Reads the Log Space `id` again as `plan` makes it from its entry as
    /// it is when the read starts (its name, its files and their names; None:
    /// nothing to read any more). If the entry changed while it was read
    /// (another open into it, a rename), it is read again from `plan`, so
    /// neither change is lost; if it was removed meanwhile, the read is
    /// dropped; if its last tab was closed meanwhile, it keeps the change and
    /// stays closed. `opened`: the Done line says what was opened in it.
    pub fn load_planned(self, id: u64, opened: bool, plan: Plan) {
        let Some(base) = self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).cloned()) else { return };
        let Some(next) = plan(&base) else { return };
        if next.sources.is_empty() {
            return;
        }
        let tabbed = self.tabs.with_untracked(|v| v.iter().any(|t| t.space == id));
        let recent = next.sources.iter().filter_map(|s| s.local_path()).collect();
        let guard = Guard { base, plan, tabbed, opened };
        let format = next.format.clone();
        self.read(Some(id), next.name.clone(), recent, None, None, Some(guard), format, move || next.open_files());
    }

    /// Reads the files and their names `files` gives as the Log Space
    /// `space_label`: the Log Space `id` again, or a new one; `files` is
    /// called off the UI thread (it may unpack Archives); `recent` is what
    /// Recent keeps of them. Then shows its file `part` alone (a File View
    /// tab kept from the last run), or the Log Space when `part` is None.
    /// With `again` (a new Log Space only), a Static Log Space of the same
    /// files, once Archives are read, opens instead, and the toast's button
    /// does `again`.
    /// `format` is the Log Space's own Log Format, as kept (ADR-0022).
    #[allow(clippy::too_many_arguments)]
    pub fn load_with(self, id: Option<u64>, space_label: String, recent_paths: Vec<PathBuf>, part: Option<usize>, again: Option<ToastAction>, format: Option<log_core::log_format::FormatChoice>, files: impl FnOnce() -> (Vec<PathBuf>, Vec<String>) + Send + 'static) {
        self.read(id, space_label, recent_paths, part, again, None, format, files);
    }

    #[allow(clippy::too_many_arguments)]
    fn read(self, id: Option<u64>, space_label: String, recent_paths: Vec<PathBuf>, part: Option<usize>, again: Option<ToastAction>, guard: Option<Guard>, format: Option<log_core::log_format::FormatChoice>, files: impl FnOnce() -> (Vec<PathBuf>, Vec<String>) + Send + 'static) {
        let Ws { root, status, .. } = self;
        // The Static Log Spaces to look for the same files in, in sidebar order.
        let existing: Vec<(u64, String, Vec<SourceSpec>)> = match (&again, id) {
            (Some(_), None) => self.spaces.with_untracked(|v| v.iter().filter(|e| e.kind == SpaceKind::Static && !e.sources.is_empty()).map(|e| (e.id, e.name.clone(), e.sources.clone())).collect()),
            _ => Vec::new(),
        };
        // A new Log Space, or files opened into one: the Done line says what.
        let say_opened = id.is_none() || guard.as_ref().is_some_and(|g| g.opened);
        let all = recent_paths;
        let count = all.len();
        status.set(format!("Opening {}…", crate::kit::plural(count, "file")));
        crate::activity::record("open-file", format!("{count} file(s) into {}", if id.is_some() { "a Log Space" } else { "a new Log Space" }));
        root.run(|| spawn(async move {
            let label = space_label.clone();
            let label_for_log = space_label.clone();
            // An Archive opens as the files inside it.
            let open = move || {
                let (opened, names) = files();
                let (opened, names) = crate::archives::expand(&opened, &names).map_err(std::io::Error::other)?;
                if !existing.is_empty() {
                    let mine = file_keys(opened.iter().map(|p| SourceSpec::of_path(p)));
                    if let Some((id, name, _)) = existing.into_iter().find(|(_, _, sources)| file_keys(sources.iter().cloned()) == mine) {
                        return Ok(Opened::Existing(id, name));
                    }
                }
                Space::open_named(label, &opened, &names, format, RULER_BUCKETS, CONTENTS_LABELS).map(Opened::Read)
            };
            match blocking(open).await {
                Ok(Ok(Opened::Existing(found, name))) => {
                    status.set(String::new());
                    self.open_entry(found, None);
                    if let Some(again) = again {
                        self.say_with(format!("Opened the existing Log Space {name}"), again);
                    }
                }
                Ok(Ok(Opened::Read(sp))) => {
                    let Some((id, sp)) = self.read_into(id, guard, sp) else { return };
                    self.show_read(id, sp, part, space_label, all, say_opened);
                }
                Ok(Err(e)) => {
                    log::warn!("open Log Space failed: {} files ({label_for_log}): {}", count, log_core::fail::describe(&e));
                    status.set(String::new());
                    self.say(format!("Could not open: {e}"));
                }
                Err(e) => {
                    log::warn!("open Log Space failed: the background task ended, {} files ({label_for_log}): {e}", count);
                    status.set(String::new());
                    self.say(format!("Could not open: {e}"));
                }
            }
        }));
    }

    /// The id the read `sp` goes in: Log Space `id` (if it is still as it
    /// was), or a new one. None: it goes nowhere now (removed meanwhile, read
    /// again, or kept without a tab).
    fn read_into(self, id: Option<u64>, guard: Option<Guard>, sp: Space) -> Option<(u64, Space)> {
        let status = self.status;
        let Some(id) = id else {
            let id = self.next_id.get_untracked();
            self.next_id.set(id + 1);
            return Some((id, sp));
        };
        let Some(now) = self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).cloned()) else {
            // Removed while it was read: it stays removed.
            status.set(String::new());
            return None;
        };
        let Some(g) = guard else { return Some((id, sp)) };
        if (&now.name, &now.sources, &now.names, &now.format) != (&g.base.name, &g.base.sources, &g.base.names, &g.base.format) {
            // It changed meanwhile: read it again from what it is now.
            status.set(String::new());
            self.load_planned(id, g.opened, g.plan);
            return None;
        }
        if g.tabbed && !self.tabs.with_untracked(|v| v.iter().any(|t| t.space == id)) {
            // Its tab was closed while it was read: it keeps the
            // change, and stays closed (its lines are let go).
            let space = Arc::new(sp);
            self.spaces.update(|v| {
                if let Some(e) = v.iter_mut().find(|e| e.id == id) {
                    e.read_from(&space);
                    e.loaded = None;
                }
            });
            schedule_save(self);
            status.set(String::new());
            return None;
        }
        Some((id, sp))
    }

    /// Shows the read `sp` as Log Space `id` (or its file `part` alone), says
    /// so, and keeps the files `all` in Recent.
    fn show_read(self, id: u64, sp: Space, part: Option<usize>, space_label: String, all: Vec<PathBuf>, say_opened: bool) {
        // What the Done line names: the file's own name, as the space shows it.
        let what = match sp.files.as_slice() {
            [one] => one.name.clone(),
            fs => format!("{} files", fs.len()),
        };
        log::info!("opened Log Space {id} \"{space_label}\": {} files, {} rows", sp.files.len(), sp.len());
        let space = Arc::new(sp);
        self.put_loaded(id, SpaceKind::Static, space.clone());
        match part {
            Some(i) => self.show_file(id, i),
            None => self.activate(Some(SharedSpace { id, space, part: None })),
        }
        self.status.set(String::new());
        if say_opened {
            self.say(format!("Opened {what} in {space_label}"));
        }
        // Copies of a Device's files: its own Recent entry opens them again.
        let copies = crate::devices::copies_root();
        if !all.iter().all(|p| p.starts_with(&copies)) {
            let mut r = self.recent.get();
            picker::remember(&mut r, Recent::local(space_label, all));
            self.recent.set(r);
        }
    }

    /// Closes tab `i`: its Log Space stays in the sidebar. When it was the
    /// last tab of its Log Space, the Log Space's lines are let go (it is
    /// read again when a tab shows it). If it showed, the tab now at its place
    /// shows (or the one before).
    pub fn close_tab(self, i: usize) {
        let Some(t) = self.tabs.with_untracked(|v| v.get(i).copied()) else { return };
        crate::activity::record("close-tab", format!("tab {} of {}", i + 1, self.tabs.with_untracked(|v| v.len())));
        let was_shown = self.file.with_untracked(|f| f.as_ref().is_some_and(|f| f.id == t.space && f.part == t.part));
        self.tabs.update(|v| {
            v.remove(i);
        });
        if was_shown {
            let left = self.tabs.with_untracked(|v| v.len());
            if left == 0 {
                self.activate(None);
            } else {
                self.activate_tab(i.min(left - 1));
            }
        }
        // Opened again, it starts with no Search and one Focus Tab (spec `focus-group`).
        self.spaces.update(|v| {
            if let Some(e) = v.iter_mut().find(|e| e.id == t.space) {
                e.forget_session(t.part);
            }
        });
        self.let_go_unless_tabbed(t.space);
    }

    /// Close Other Tabs: every tab but `keep` and the pinned ones.
    pub fn close_other_tabs(self, keep: usize) {
        let Some(k) = self.tabs.with_untracked(|v| v.get(keep).copied()) else { return };
        self.close_tabs_where(move |t| *t != k && !t.pinned);
    }

    /// Close All Tabs: every tab but the pinned ones.
    pub fn close_all_tabs(self) {
        self.close_tabs_where(|t| !t.pinned);
    }

    fn close_tabs_where(self, gone: impl Fn(&TabRef) -> bool) {
        while let Some(i) = self.tabs.with_untracked(|v| v.iter().rposition(&gone)) {
            self.close_tab(i);
        }
    }

    /// The Log Space `id` lets its lines go when no tab shows it; a Live one
    /// also stops reading and lets its Devices go (`live::stop`).
    fn let_go_unless_tabbed(self, id: u64) {
        if self.tabs.with_untracked(|v| v.iter().any(|t| t.space == id)) {
            return;
        }
        let mut live = false;
        self.spaces.update(|v| {
            if let Some(e) = v.iter_mut().find(|e| e.id == id) {
                e.loaded = None;
                live = e.kind == SpaceKind::Live;
            }
        });
        if live {
            crate::live::stop(self, id);
        }
    }

    /// Remove Log Space: out of the sidebar, its tabs and File Views closed,
    /// its Bookmarks gone; no question, a note with Undo instead (⌘Z puts it
    /// all back). Its files stay where they are; the copies the app made for
    /// it are cleared once its Undo is gone (`space_cleanup`).
    pub fn remove_space(self, id: u64) {
        let Some(index) = self.spaces.with_untracked(|v| v.iter().position(|e| e.id == id)) else { return };
        // Its view as it is now is what Undo shows again.
        let shown = self.file.with_untracked(|f| f.as_ref().filter(|f| f.id == id).map(|f| f.part));
        if let Some(part) = shown {
            let kept = ViewState::capture(self);
            self.spaces.update(|v| v[index].keep_view(part, kept));
        }
        let mut entry = self.spaces.with_untracked(|v| v[index].clone());
        log::info!("removed Log Space {id} \"{}\"", entry.name);
        // A Live one stops reading with its last tab: Undo follows it again.
        if entry.kind == SpaceKind::Live {
            entry.loaded = None;
        }
        let tabs: Vec<(usize, TabRef)> = self.tabs.with_untracked(|v| v.iter().copied().enumerate().filter(|(_, t)| t.space == id).collect());
        let collapsed = self.sb.collapsed.with_untracked(|c| c.contains(&id));
        let mut kept = self.marks.kept.get_untracked();
        let of_it = |key: u64| key >> 16 == id;
        let (bookmarks, others): (Vec<_>, Vec<_>) = std::mem::take(&mut kept.bookmarks).into_iter().partition(|b| of_it(b.space));
        kept.bookmarks = others;
        let (markers, others): (Vec<_>, Vec<_>) = std::mem::take(&mut *kept.markers).into_iter().partition(|m| of_it(m.space));
        kept.markers = others.into();
        if !bookmarks.is_empty() || !markers.is_empty() {
            kept.target = kept.target.filter(|t| kept.bookmarks.iter().any(|b| b.id == *t));
            kept.last = kept.last.filter(|t| kept.bookmarks.iter().any(|b| b.id == *t));
            self.marks.kept.set(kept);
        }
        let first = tabs.first().map(|(i, _)| *i);
        self.tabs.update(|v| v.retain(|t| t.space != id));
        self.spaces.update(|v| v.retain(|e| e.id != id));
        self.sb.collapsed.update(|c| c.retain(|x| *x != id));
        if shown.is_some() {
            let left = self.tabs.with_untracked(|v| v.len());
            if left == 0 {
                self.activate(None);
            } else {
                self.activate_tab(first.unwrap_or(0).min(left - 1));
            }
        }
        let name = entry.name.clone();
        let removed = Removed { entry, index, tabs, shown, collapsed, bookmarks, markers };
        self.did(format!("Removed the Log Space {name} — the files stay where they are"), Undo::RemoveSpace(Box::new(removed.clone())));
        crate::space_cleanup::removed(self, removed.entry);
    }

    /// Undo of Remove Log Space: the Log Space at its place, its tabs at
    /// theirs, its Bookmarks; the tab of it that showed shows again.
    fn put_back(self, r: Removed) {
        let id = r.entry.id;
        crate::space_cleanup::undone(id);
        if self.spaces.with_untracked(|v| v.iter().any(|e| e.id == id)) {
            return;
        }
        self.spaces.update(|v| {
            let at = r.index.min(v.len());
            v.insert(at, r.entry);
        });
        self.tabs.update(|v| {
            for (i, t) in r.tabs {
                let at = i.min(v.len());
                v.insert(at, t);
            }
        });
        if r.collapsed {
            self.sb.collapsed.update(|c| c.push(id));
        }
        if !r.bookmarks.is_empty() || !r.markers.is_empty() {
            self.marks.kept.update(|k| {
                k.bookmarks.extend(r.bookmarks);
                k.markers.extend(r.markers);
            });
        }
        if let Some(part) = r.shown {
            self.open_entry(id, part);
        }
    }

    /// File `i` of the Log Space `id` was taken out: its File View's tab
    /// closes, and the tabs of the files after it follow them up.
    pub fn file_removed(self, id: u64, i: usize) {
        self.tabs.update(|v| {
            v.retain(|t| !(t.space == id && t.part == Some(i)));
            for t in v.iter_mut().filter(|t| t.space == id) {
                if let Some(p) = t.part.as_mut().filter(|p| **p > i) {
                    *p -= 1;
                }
            }
        });
    }

    pub fn open_picker(self) {
        let pk = self.pk;
        pk.q.set(String::new());
        pk.ticked.set(Vec::new());
        pk.into.set(None);
        self.open_menu.set(false);
        pk.names.reset();
        pk.opt.reset();
        self.live.pk.reset();
        pk.open.set(true);
        set_timeout(std::time::Duration::from_millis(30), move || pk.field.focus());
    }

    /// Add files… (the menu of a Static Log Space's row): Open Files with the
    /// Log Space `id` already picked as where the files go (it can still be changed).
    pub fn open_picker_into(self, id: u64) {
        self.open_picker();
        self.pk.into.set(Some(id));
    }

    pub fn close_picker(self) {
        self.pk.open.set(false);
        self.pk.opt.pop.set(None);
    }

    /// A path on this Mac lists its folder; anything else (a server) waits for the Devices dock.
    pub fn pk_local(self) -> bool {
        picker::is_local(self.pk.q.get().trim())
    }

    pub fn pk_listing(self) -> Result<(PathBuf, String, Vec<Entry>), String> {
        let (dir, pat) = picker::split_query(self.pk.q.get().trim());
        picker::list(&dir, &pat).map(|v| (dir, pat, v)).map_err(|e| e.to_string())
    }

    pub fn pk_targets(self) -> Vec<PathBuf> {
        let ticked = self.pk.ticked.get();
        if !ticked.is_empty() {
            return ticked;
        }
        let q = self.pk.q.get();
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
        if !self.pk.q.get().trim().is_empty() && !self.pk_local() {
            crate::live::picker::go(self);
            return;
        }
        crate::picker_ui::go_local(self);
    }

    pub fn browse_mac(self) {
        let Ws { root, .. } = self;
        let close_picker = move || self.close_picker();
        close_picker();
        root.run(|| spawn(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::files().multiple(true).title("Open log files").button_label("Open");
            if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                self.open_new_space(paths, None, Vec::new());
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
        // A Commands tab lets go of the Devices it connected to run its command.
        if let Page::Command(n) = p {
            crate::commands::run::closed(self, n);
        }
    }

    pub fn line_count(self) -> usize {
        self.file.with(|f| f.as_ref().map_or(0, |f| f.space.len()))
    }

    pub fn merged(self) -> bool {
        self.file.with(|f| f.as_ref().is_some_and(|f| f.space.is_merged()))
    }

    /// The fields of the Log Format the shown Log Space reads with, in its
    /// order (Auto-detect's when none shows).
    pub fn fmt_fields(self) -> Vec<String> {
        self.file.with(|f| f.as_ref().map(|f| f.space.reading.fields.clone())).unwrap_or_else(|| crate::formats::fields_of(None))
    }

    /// The columns both views draw, in order (MESSAGE after them).
    pub fn view_cols(self) -> Vec<ViewCol> {
        let fields = self.fmt_fields();
        let merged = self.merged();
        self.det_cols.with(|det| self.cols.with(|c| c.layout(&fields, merged, det)))
    }

    /// Whether a Filter condition or Highlight Rule on column `key` matches
    /// nothing: the Log Format the shown Log Space reads with has no such
    /// column, nor do its lines (ADR-0022). It shows dimmed, and is kept.
    pub fn column_gone(self, key: &str) -> bool {
        if self.file.with(|f| f.is_none()) || key == "source" || key == log_core::highlight::MESSAGE_COLUMN {
            return false;
        }
        let field = match key {
            "time" => "timestamp",
            k => k,
        };
        !self.fmt_fields().iter().any(|f| f == field) && !self.fh.columns.with(|c| c.iter().any(|c| c.key == key))
    }

    /// How many columns of the format (and SOURCE) are switched off.
    pub fn cols_hidden(self) -> usize {
        let fields = self.fmt_fields();
        let merged = self.merged();
        self.cols.with(|c| c.hidden(&fields, merged))
    }

    pub fn space_name(self) -> String {
        let Ws { shown_name, .. } = self;
        let n = shown_name.get();
        if n.is_empty() { "No Log Space".to_string() } else { n }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    fn keys(cols: &[ViewCol]) -> Vec<String> {
        cols.iter().map(|c| c.name()).collect()
    }

    #[test]
    fn columns_follow_the_log_format_in_its_order() {
        let fields = v(&["timestamp", "pid", "level", "thread", "message"]);
        let c = Cols::starting(true);
        assert_eq!(keys(&Cols::listed(&fields, false)), v(&["TIMESTAMP", "PID", "LEVEL", "THREAD"]));
        // SOURCE right after TIMESTAMP in a Log Space of several files.
        assert_eq!(keys(&c.layout(&fields, true, &[])), v(&["TIMESTAMP", "SOURCE", "PID", "LEVEL", "THREAD"]));
        // A format without MODULE: no MODULE; a new Log Space: nothing hidden.
        assert!(!keys(&c.layout(&fields, true, &[])).contains(&"MODULE".to_string()));
        assert_eq!(c.hidden(&fields, true), 0);
        // Detected Fields switched on come after the format's columns; one of the format's is not detected twice.
        assert_eq!(keys(&c.layout(&fields, false, &v(&["region", "pid"]))), v(&["TIMESTAMP", "PID", "LEVEL", "THREAD", "region"]));
        // Auto-detect: TIMESTAMP, LEVEL, MODULE.
        assert_eq!(keys(&Cols::listed(&crate::formats::fields_of(None), false)), v(&["TIMESTAMP", "LEVEL", "MODULE"]));
        // A format without a timestamp still has TIMESTAMP first.
        assert_eq!(keys(&Cols::listed(&v(&["client", "status"]), true)), v(&["TIMESTAMP", "SOURCE", "CLIENT", "STATUS"]));
    }

    #[test]
    fn switches_are_kept_by_column_name() {
        let mut c = Cols::starting(true);
        c.flip("level");
        let fields = v(&["timestamp", "level", "module", "message"]);
        assert_eq!(c.hidden(&fields, false), 1);
        assert!(!keys(&c.layout(&fields, false, &[])).contains(&"LEVEL".to_string()));
        // Another format with LEVEL and HOST: LEVEL stays off, HOST shows; MODULE's switch is forgotten.
        c.flip("module");
        let other = v(&["timestamp", "host", "level", "message"]);
        c.keep_only(&other);
        assert_eq!(c.off, v(&["level"]));
        assert_eq!(keys(&c.layout(&other, false, &[])), v(&["TIMESTAMP", "HOST"]));
        // Show all: the format's columns and SOURCE on, Detected Fields untouched.
        c.source = false;
        assert_eq!(c.hidden(&other, true), 2);
        c.show_all(true);
        assert_eq!((c.hidden(&other, true), c.source, c.source_own), (0, true, true));
        assert_eq!(keys(&c.layout(&other, true, &[])), v(&["TIMESTAMP", "SOURCE", "HOST", "LEVEL"]));
    }

    #[test]
    fn columns_kept_before_they_followed_the_format_still_read() {
        let old: Cols = serde_json::from_str(r#"{"source":false,"level":false,"module":true,"source_own":true}"#).unwrap();
        assert_eq!(old, Cols { source: false, source_own: true, off: v(&["level"]) });
        let new = Cols { source: true, source_own: false, off: v(&["pid"]) };
        assert_eq!(serde_json::from_str::<Cols>(&serde_json::to_string(&new).unwrap()).unwrap(), new);
        assert_eq!(serde_json::from_str::<Cols>("{}").unwrap(), Cols::starting(true));
    }
}
