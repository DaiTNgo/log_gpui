//! The workspace's state: every signal of the window in one `Copy` handle
//! ([`Ws`]), and what the parts of the UI do with it (open and show Log
//! Spaces, the Open picker, Go to time, the status bar's note).
//!
//! Each part of the UI (`left_dock`, `right_dock`, ...) is a function of a
//! `Ws`: it reads and writes these signals and calls these actions.

use crate::file::{GoTo, Stats, parse_go_to};
use crate::filter_hl::{ColInfo, Latest, Paints, Passing};
use crate::focus_pane::{FTab, Listed};
use crate::kit::ic;
use crate::picker::{self, Entry, Recent};
use crate::saved::{CompareSpec, SourceSpec, SpaceEntry, SpaceKind, TabRef, ViewState, schedule_save};
use crate::search::{Bad, Matches};
use crate::space::{Space, numbered};
use log_core::filter::FilterState;
use nsh_core::element::ElementRef;
use nsh_core::element::reactive::create_root;
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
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
    /// A Highlight Template written or made from a Log Space's list ("Save to
    /// template", "Save as new template"): the Highlight state of the View as
    /// it was (`before`, as `ViewHighlights`) and what the Template was
    /// (`template`), so one ⌘Z puts back both.
    TemplateHighlights { view: ViewId, space: u64, before: Box<crate::hl_template::SpaceHighlights>, template: crate::hl_ui::TemplateUndo },
    /// A Highlight Template deleted in Settings ▸ Log Formats, and the Log
    /// Spaces that followed it (they kept its rules as their own lists).
    TemplateDeleted { deleted: Box<crate::hl_template_store::DeletedTemplate>, followers: Vec<u64> },
    /// "Apply to my view": what the user's view of a Log Space (or File
    /// View) held before an Agent Tab's was copied in (`agent_group`).
    Applied { at: (u64, Option<usize>), before: Box<crate::agent_group::ViewLooks> },
    /// The Highlight state (`SpaceHighlights`) of View `view` as it was before
    /// a `highlight.*` call of an agent changed it. The user's View: the one
    /// of its Log Space `space` (it may show another tab by now).
    ViewHighlights { view: ViewId, space: u64, before: Box<crate::hl_template::SpaceHighlights> },
    /// A Log Format chosen for a Log Space or one of its files (ADR-0029): the
    /// Log Space's Log Format (`space`; None: none was kept) and its Source
    /// File's Log Formats as they were, together, so one ⌘Z puts back both
    /// whether or not "Use ‹format› for every file" wrote them. A Static Log
    /// Space keeps them by the file's place (`files`), a Live one by its name (`live`).
    Format { id: u64, space: Option<log_core::log_format::FormatChoice>, files: BTreeMap<usize, log_core::log_format::FormatChoice>, live: BTreeMap<String, log_core::log_format::FormatChoice> },
    /// A Clock Offset (or "Giờ như trong file") of the Live Log Space `id`
    /// changed in Sources: the offsets of every Device and the switch as they
    /// were before the press (or the run of presses that followed one another).
    Clock { id: u64, offsets: BTreeMap<String, i64>, raw: bool },
    /// Clear on a Terminal Log Space `id`: its lines and Breaks, to put back
    /// (what a command that still runs wrote since stays below them).
    Cleared { id: u64, kept: Vec<crate::live::held::ClearedText> },
    /// A Reader Plugin removed in Settings › Plugins (kept until the app starts again).
    Plugin(log_core::plugin::Removed),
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
    /// The Compare tabs that used it (closed with it, back with Undo).
    pub compares: Vec<CompareSpec>,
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
    /// "Show in Finder" (Explorer, Folder) after "Unpacked to …": shows the
    /// folder an Archive was unpacked into.
    Reveal { folder: PathBuf },
    /// "Choose a Reader Plugin…" after "OpenTelemetry: Show Traces" found no
    /// telemetry: the Log Format `format`'s editor at its Telemetry section.
    ChooseReader { format: String },
}

impl ToastAction {
    pub fn label(&self) -> &'static str {
        match self {
            ToastAction::NewSpace { .. } => "Make a new one",
            ToastAction::Reveal { .. } => crate::os_words::show_in_label_here(),
            ToastAction::ChooseReader { .. } => crate::otel_tab::CHOOSE_READER,
        }
    }
}

/// What a new Log Space of `paths` is called: the Archive's name without its
/// compression suffix when it is exactly one Archive (`bundle.zip` is
/// "bundle", ADR-0028), else as [`crate::space::space_name`].
fn name_of(paths: &[PathBuf]) -> String {
    match paths {
        [one] if crate::archives::kind(one).is_some() => crate::archives::space_name(one),
        _ => crate::space::space_name(paths),
    }
}

/// The note after Archives were unpacked: its text and the folder its button
/// shows. None when nothing was written now and nothing was skipped (the
/// Unpacked Files were all there already: the open says nothing of it).
/// A folder that could not be written to, and the entries skipped (a path
/// too long), are named in it.
pub(crate) fn unpack_note(reports: &[crate::archives::Report]) -> Option<(String, PathBuf)> {
    let shown: Vec<&crate::archives::Report> = reports.iter().filter(|r| r.wrote || !r.skipped.is_empty()).collect();
    let first = shown.first()?;
    let mut text = match shown.as_slice() {
        [one] => format!("Unpacked to {}", picker::tilde(&one.folder)),
        many => format!("Unpacked {} archives", many.len()),
    };
    for r in &shown {
        if let Some(why) = &r.fallback {
            let name = r.archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            text.push_str(&format!(" · the folder of {name} cannot be written to ({why})"));
        }
    }
    let skipped: Vec<&str> = shown.iter().flat_map(|r| r.skipped.iter().map(String::as_str)).collect();
    if !skipped.is_empty() {
        text.push_str(&format!(" · skipped {}: {}", crate::kit::plural(skipped.len(), "file"), skipped.join("; ")));
    }
    Some((text, first.folder.clone()))
}

/// The status line while an Archive unpacks: "Unpacking bundle.zip… 42%".
fn unpacking_line(name: &str, percent: u8) -> String {
    format!("Unpacking {name}… {percent}%")
}

/// How often the status line and loading bar follow background unpacking / indexing.
const UNPACK_TICK: std::time::Duration = std::time::Duration::from_millis(120);

thread_local! {
    /// Archives unpacked before the read that opens their files starts (the
    /// Open picker's ticked entries): the read says where they went.
    static NOTED: RefCell<Vec<crate::archives::Report>> = const { RefCell::new(Vec::new()) };
}

/// Remembers `reports` of an unpacking for the read that follows at once.
pub(crate) fn note_unpacked(reports: Vec<crate::archives::Report>) {
    NOTED.with(|n| n.borrow_mut().extend(reports));
}

/// What [`note_unpacked`] kept, given back (and forgotten).
pub(crate) fn take_noted() -> Vec<crate::archives::Report> {
    NOTED.with(|n| std::mem::take(&mut *n.borrow_mut()))
}

/// What reading files for a Log Space came to: its lines, or a Static Log
/// Space of the same files that is already there (its id and name).
enum Opened {
    Read(Space),
    Existing(u64, String),
}

/// One file of a Static Log Space, as compared for "the same files": its
/// canonical path, or (old data only: a Log Space saved before Unpacked
/// Files) an Archive Entry's Archive (canonical) and name in it.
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

/// Stretches of the file `Stats::buckets` counts, and clock labels of the Contents dock. (The overview
/// ruler counts its own stretches, one per 2 px of its height: `ruler::stretches_for_height`.)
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

thread_local! {
    /// An agent opens a Live Log Space for its Agent Tab ([`quietly`]).
    static QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` for an agent's Agent Tab: a Live Log Space it opens or reopens
/// (`live::follow_local`, `live::reopen`) does not show in the window.
pub fn quietly<R>(f: impl FnOnce() -> R) -> R {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            QUIET.with(|q| q.set(self.0));
        }
    }
    let _back = Back(QUIET.with(|q| q.replace(true)));
    f()
}

/// Whether an agent opens something for its Agent Tab now ([`quietly`]):
/// what opens is not shown.
pub fn is_quiet() -> bool {
    QUIET.with(|q| q.get())
}

/// What an agent's quiet read ([`Ws::read_quietly`]) does once it is done,
/// on the UI thread: the Log Space's id, or why it could not be read.
pub type Then = Box<dyn FnOnce(Ws, Result<u64, String>)>;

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
    /// A Compare tab of two Runs, by its id (`compare`).
    Compare(u64),
}

impl Page {
    pub fn label(&self) -> String {
        match self {
            Page::Settings => "Settings".to_string(),
            Page::LogFormat(n) => format!("{n} · Log Format"),
            Page::Device(n) => n.clone(),
            Page::Command(n) => format!("/{n} · Command"),
            // The name needs the window's signals: the tab bar asks `compare::label`.
            Page::Compare(_) => "Compare".to_string(),
        }
    }
    pub fn test_id(&self) -> String {
        match self {
            Page::Settings => "page-settings".to_string(),
            Page::LogFormat(n) => format!("page-format-{n}"),
            Page::Device(n) => format!("page-device-{n}"),
            Page::Command(n) => format!("page-command-{n}"),
            Page::Compare(id) => format!("page-compare-{id}"),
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
    /// The widths the user set by hand (Column Resize Handle), by
    /// [`ViewCol::key`]; a column not listed is Auto-fit. One width for both
    /// views, kept with the Log Space, and kept while the column is switched off.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub widths: BTreeMap<String, ManualWidth>,
}

/// A width the user set by hand: `px` wide at text size `font` (the Main
/// View's mono size then), so it follows the text size (`px * font_now /
/// font`) and still holds about as many characters.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct ManualWidth {
    pub px: f32,
    pub font: f32,
}

// Widths are finite (`Cols::set_width` takes no other), so `==` is reflexive.
impl Eq for ManualWidth {}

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
    #[serde(default)]
    widths: BTreeMap<String, ManualWidth>,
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
        Cols { source: s.source, source_own: s.source_own, off, widths: s.widths }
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
        Cols { source, source_own: false, off: Vec::new(), widths: BTreeMap::new() }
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

    /// The width the user set for column `key` by hand (None: Auto-fit).
    pub fn manual(&self, key: &str) -> Option<ManualWidth> {
        self.widths.get(key).copied()
    }

    /// Sets column `key` to `px` wide at text size `font`. A width or size
    /// that is not a positive number sets nothing.
    pub fn set_width(&mut self, key: &str, px: f32, font: f32) {
        if px.is_finite() && px > 0.0 && font.is_finite() && font > 0.0 {
            self.widths.insert(key.to_string(), ManualWidth { px, font });
        }
    }

    /// Column `key` back to Auto-fit.
    pub fn auto_fit(&mut self, key: &str) {
        self.widths.remove(key);
    }

    /// Every column back to Auto-fit.
    pub fn auto_fit_all(&mut self) {
        self.widths.clear();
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

/// Which View a tab shows ([`TabView`]). The user's tabs all show the user's
/// View, 0: the window's own signals ([`Ws::user_view`]), each tab's view
/// kept in its Log Space while another shows (`ViewState`). An Agent Tab
/// has a View of its own, numbered from 1 in the window, for the session.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct ViewId(pub u32);

impl ViewId {
    /// The user's View: the window's own signals.
    pub const USER: ViewId = ViewId(0);

    pub fn is_user(&self) -> bool {
        *self == ViewId::USER
    }
}

/// An Agent Group (ADR-0025), by its number in the window: the key its
/// Agent Tabs carry (`TabRef::group`). What else a group is (its name,
/// color, the code an MCP client sends) is kept in its own table, by this
/// key. Never written to `spaces.json`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct GroupId(pub u32);

/// What one tab sees of a Log Space (design `agent-group-mcp`, decision 1):
/// its Search, Filter, Time Range, columns, selected line and Focus Tabs,
/// and what they give (Matches, passing rows, paints, the Focus Tabs'
/// lines), each a signal of its own. Effects under the View's own owner
/// work out what they give (`search::start`, `filter_hl::start_view`,
/// `focus_pane::list_lines`), so an Agent Tab works while it is not on
/// screen. The lines are the Log Space's, shared (`SpaceEntry::loaded`): a
/// View reads no file again.
///
/// [`Ws::user_view`] is the window's own signals seen as a View (the user's
/// tabs, id 0). An Agent Tab's View ([`TabView::new`]) is mirrored into them,
/// both ways, while it shows ([`Ws::show_view`]): the UI draws it and what
/// the user does there is the View's; the window's effects wait meanwhile
/// ([`TabView::mirrored`]). Nothing of the window's place on screen (its list's
/// scroll, the docks, the Bottom View) is a View's.
#[derive(Clone, Copy)]
pub struct TabView {
    pub id: ViewId,
    /// What its effects and tasks run under: disposed with its tab.
    pub owner: Owner,
    /// The Log Space (or File View) it shows, as read.
    pub file: Signal<Option<SharedSpace>>,
    /// Search: the field and its Regex switch.
    pub query: Signal<String>,
    pub regex: Signal<bool>,
    /// The Filter's conditions and its Time Range (as typed), and the
    /// columns with a row in the Filter panel.
    pub filter: Signal<FilterState>,
    pub time_from: Signal<String>,
    pub time_to: Signal<String>,
    pub filter_columns: Signal<Vec<String>>,
    /// Its columns, and the Detected Fields switched on.
    pub cols: Signal<Cols>,
    pub det_cols: Signal<Vec<String>>,
    /// The selected line (a row of `file`): kept between calls of an agent.
    pub selected: Signal<Option<usize>>,
    /// Its Focus Tabs (each with its Find) and the open one. The user's
    /// View holds the open tab's Find in the Focus Pane's own signals.
    pub focus_tabs: Signal<Vec<FTab>>,
    pub focus_active: Signal<usize>,
    /// Search's Matches, why the field holds no valid Search, a scan waiting.
    pub found: Signal<Matches>,
    pub search_error: Signal<Option<Bad>>,
    pub pending: Signal<bool>,
    pub search_progress: Signal<Option<u8>>,
    /// The rows that pass the Filter, the Highlight Rules' paint of each
    /// row, and the Filter columns with their values.
    pub passing: Signal<Option<Passing>>,
    pub paints: Signal<Option<Paints>>,
    pub columns: Signal<Vec<ColInfo>>,
    /// The lines its Focus Tabs list (Filter ∩ Search).
    pub listed: Signal<Listed>,
    /// An Agent Tab's own Highlight state (spec `highlight-rule`, "Highlight
    /// Rule của Agent Tab"), copied from the user's Log Space when it opened.
    /// None for the user's View: its is `SpaceEntry::highlights`.
    pub highlights: Option<Signal<crate::hl_template::SpaceHighlights>>,
    /// Its runs under way: a newer one stops the one before, of this View
    /// only (the user's Search is never stopped by an Agent Tab's).
    pub runs: ViewRuns,
}

/// The runs under way of one View, and the last one of each counted
/// (`filter_hl::next_work` numbers them all, across Views).
#[derive(Clone, Copy)]
pub struct ViewRuns {
    pub search: Latest,
    pub pass: Latest,
    pub paint: Latest,
    pub pass_seq: Signal<u64>,
    pub list_seq: Signal<u64>,
}

impl ViewRuns {
    fn new() -> Self {
        ViewRuns { search: Latest::new(), pass: Latest::new(), paint: Latest::new(), pass_seq: signal(0), list_seq: signal(0) }
    }

    /// Stops every run under way.
    pub fn stop(self) {
        self.search.stop();
        self.pass.stop();
        self.paint.stop();
    }
}

/// Views compare by which they are (`Ws::views` is a signal).
impl PartialEq for TabView {
    fn eq(&self, o: &Self) -> bool {
        self.id == o.id && self.owner == o.owner
    }
}

impl TabView {
    /// A new View `id`, as `init` was, for the Agent Tab whose `TabRef::view`
    /// is `id` (its Log Space and File View are that tab's: the View follows
    /// them, `follow`). Its effects start at once, under an owner of its own.
    pub fn new(w: Ws, id: ViewId, init: &ViewState) -> TabView {
        let (_, v) = w.root.run(|| {
            create_root(|| {
                let mut tabs = init.focus_tabs.clone();
                if tabs.is_empty() {
                    tabs.push(FTab::new(1));
                }
                let active = init.focus_active.min(tabs.len() - 1);
                TabView {
                    id,
                    owner: Owner::current(),
                    file: signal(None),
                    query: signal(init.query.clone()),
                    regex: signal(init.regex),
                    filter: signal(init.filter.clone()),
                    time_from: signal(init.time_from.clone()),
                    time_to: signal(init.time_to.clone()),
                    filter_columns: signal(init.filter_columns.clone()),
                    cols: signal(init.cols.clone()),
                    det_cols: signal(init.det_cols.clone()),
                    selected: signal(None),
                    focus_tabs: signal(tabs),
                    focus_active: signal(active),
                    found: signal(Matches::default()),
                    search_error: signal(None),
                    pending: signal(false),
                    search_progress: signal(None),
                    passing: signal(None),
                    paints: signal(None),
                    columns: signal(Vec::new()),
                    listed: signal(Listed::default()),
                    highlights: Some(signal(crate::hl_template::SpaceHighlights::default())),
                    runs: ViewRuns::new(),
                }
            })
        });
        v.owner.run(|| {
            v.follow(w);
            crate::search::start(v, w);
            crate::filter_hl::start_view(v, w);
            crate::focus_pane::list_lines(v, w);
        });
        v
    }

    /// The window's View (the user's) while an Agent Tab shows: its effects
    /// wait, and the Agent Tab's results are mirrored in. Tracked.
    pub fn mirrored(&self, w: Ws) -> bool {
        self.id.is_user() && !w.shown.get().is_user()
    }

    /// [`TabView::mirrored`], not tracked (in a task, before it writes).
    pub fn mirrored_now(&self, w: Ws) -> bool {
        self.id.is_user() && !w.shown.get_untracked().is_user()
    }

    /// Whether the window shows it now (its list, docks and fields are then
    /// this View's; a change made there gets the status bar's note and Undo).
    pub fn on_screen(&self, w: Ws) -> bool {
        w.shown.get_untracked() == self.id
    }

    /// The fields of the Log Format its Log Space reads with, in its order
    /// (Auto-detect's when it shows none). Not tracked.
    pub fn fmt_fields(&self) -> Vec<String> {
        self.file.with_untracked(|f| f.as_ref().map(|f| f.space.reading.fields.clone())).unwrap_or_else(|| crate::formats::fields_of(None))
    }

    /// Whether it shows a Log Space of several files merged. Not tracked.
    pub fn merged(&self) -> bool {
        self.file.with_untracked(|f| f.as_ref().is_some_and(|f| f.space.is_merged()))
    }

    /// The columns it draws, in order (MESSAGE after them). Not tracked.
    pub fn layout(&self) -> Vec<ViewCol> {
        let (fields, merged) = (self.fmt_fields(), self.merged());
        self.det_cols.with_untracked(|det| self.cols.with_untracked(|c| c.layout(&fields, merged, det)))
    }

    /// The view it holds now, as a Log Space keeps one ("Apply to my view").
    pub fn capture(&self) -> ViewState {
        ViewState {
            query: self.query.get_untracked(),
            regex: self.regex.get_untracked(),
            filter: self.filter.get_untracked(),
            time_from: self.time_from.get_untracked(),
            time_to: self.time_to.get_untracked(),
            filter_columns: self.filter_columns.get_untracked(),
            focus_tabs: self.focus_tabs.get_untracked(),
            focus_active: self.focus_active.get_untracked(),
            cols: self.cols.get_untracked(),
            det_cols: self.det_cols.get_untracked(),
            ..ViewState::default()
        }
    }

    /// Keeps `file` on its tab's Log Space (or File View) as read: a Live
    /// batch, a read again, a file taken out before its own (the tab's
    /// `part` follows, `Ws::file_removed`). Nothing while no tab has it.
    fn follow(self, w: Ws) {
        let v = self;
        // What `file` was made from: the tab's Log Space and part, as read.
        let from: Rc<RefCell<Option<(u64, Option<usize>, Arc<Space>)>>> = Default::default();
        effect(move || {
            let Some(t) = w.tabs.with(|ts| ts.iter().find(|t| !t.is_user() && t.view == v.id).copied()) else { return };
            let Some(space) = w.spaces.with(|s| s.iter().find(|e| e.id == t.space).and_then(|e| e.loaded.clone())) else {
                *from.borrow_mut() = None;
                v.file.set(None);
                return;
            };
            if from.borrow().as_ref().is_some_and(|(id, part, s)| *id == t.space && *part == t.part && Arc::ptr_eq(s, &space)) {
                return;
            }
            *from.borrow_mut() = Some((t.space, t.part, space.clone()));
            let Some(i) = t.part else {
                v.file.set(Some(SharedSpace { id: t.space, space, part: None }));
                return;
            };
            // A File View: its file alone, made off the UI thread.
            let from = from.clone();
            spawn(async move {
                let whole = space.clone();
                let Ok(Some(alone)) = blocking(move || whole.alone(i)).await else { return };
                // Only if the Log Space is still as it was.
                if from.borrow().as_ref().is_some_and(|(_, part, s)| *part == Some(i) && Arc::ptr_eq(s, &space)) {
                    v.file.set(Some(SharedSpace { id: t.space, space: alone, part: Some(i) }));
                }
            });
        });
    }
}

/// `to` takes what `from` holds.
fn copy<T: Clone + PartialEq + 'static>(from: Signal<T>, to: Signal<T>) {
    to.set(from.get_untracked());
}

/// `a` and `b` hold the same from now on: a change of either goes to the
/// other (an equal write notifies no one, so it stops there).
fn both_ways<T: Clone + PartialEq + 'static>(a: Signal<T>, b: Signal<T>) {
    effect(move || {
        let x = a.get();
        untracked(|| b.set(x));
    });
    effect(move || {
        let x = b.get();
        untracked(|| a.set(x));
    });
}

/// `to` follows `from` from now on.
fn one_way<T: Clone + PartialEq + 'static>(from: Signal<T>, to: Signal<T>) {
    effect(move || {
        let x = from.get();
        untracked(|| to.set(x));
    });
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
    /// Unified determinate loading progress (`Some(0..=100)`) while unpacking / indexing.
    pub load_pct: Signal<Option<u8>>,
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
    /// What the width of the columns remembers while the window is open (not
    /// kept): the widest each Auto column has been, per Log Space.
    pub(crate) width_memo: Stored<crate::grid::WidthMemo>,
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
    /// Counts each time the user shows a tab (a Log Space or its file, an
    /// Agent Tab): the tab strip brings the shown tab into sight then.
    pub tab_reveal: Signal<u64>,
    /// The open pages (tabs that are not Log Spaces), and the one shown: while
    /// one shows, the center is that page instead of the Log Space in `file`.
    pub pages: Signal<Vec<Page>>,
    pub page: Signal<Option<Page>>,
    /// The Compare tabs: their two sides, what they worked out, and the picker.
    pub cmp: crate::compare::Compares,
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
    /// The View the log tab shows: the user's (the window's own signals,
    /// [`Ws::user_view`]) or an Agent Tab's, mirrored into them while it
    /// shows ([`Ws::show_view`]).
    pub shown: Signal<ViewId>,
    /// Every Agent Tab's View (the user's is not listed: it is the window's).
    pub views: Signal<Vec<TabView>>,
    next_view: Signal<u32>,
    /// The Agent Groups (ADR-0025): their codes, names, colours, Follow
    /// agent and busy marks. For the session only (`agent_group`).
    pub groups: crate::agent_group::Groups,
    /// While an Agent Tab shows: the owner of what mirrors it into the
    /// window, and the user's tab that showed before it (its Log Space and part).
    mirror: Stored<Option<Owner>>,
    user_key: Stored<Option<(u64, Option<usize>)>>,
}

impl Ws {
    /// Made once, in the root component (its signals live as long as the window).
    pub fn new() -> Self {
        let file: Signal<Option<SharedSpace>> = signal(None);
        let live = crate::live::Live::new();
        let page: Signal<Option<Page>> = signal(None);
        let dev = crate::devices::Devs::new();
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
            load_pct: signal(None),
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
            width_memo: stored(crate::grid::WidthMemo::default()),
            query: signal(String::new()),
            time_from: signal(String::new()),
            time_to: signal(String::new()),
            list: element_ref(),
            hscroll: element_ref(),
            hscroll_w: signal(0.0),
            tab_reveal: signal(0),
            pages: signal(Vec::new()),
            cmp: crate::compare::Compares::new(),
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
            dev,
            fp: crate::focus_pane::Fp::new(),
            term: crate::terminal::Term::new(file, live.info, dev.list),
            cmds: crate::commands::Cmds::new(),
            ask: crate::space_ask::SpaceAsk::new(),
            live,
            bottom: crate::bottom::Bottom::new(),
            hist: crate::history::Hist::new(),
            shown: signal(ViewId::USER),
            views: signal(Vec::new()),
            next_view: signal(1),
            groups: crate::agent_group::Groups::new(),
            mirror: stored(None),
            user_key: stored(None),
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

    /// Waits for `job`, a blocking task that unpacks/indexes with `progress`,
    /// updating `load_pct` continuously and `status` while unpacking (`show`:
    /// off for an agent's read, which shows nothing).
    pub(crate) async fn unpacking<T>(
        self,
        progress: &crate::archives::Progress,
        show: bool,
        space_label: &str,
        mut job: tokio::task::JoinHandle<T>,
    ) -> Result<T, tokio::task::JoinError> {
        loop {
            tokio::select! {
                r = &mut job => return r,
                _ = timer(UNPACK_TICK) => {
                    if !show {
                        continue;
                    }
                    self.load_pct.set(Some(progress.bar_percent()));
                    if let Some((name, percent)) = progress.snapshot() {
                        self.status.set(unpacking_line(&name, percent));
                    } else if progress.had_archive() {
                        self.status.set(format!("Reading {space_label}…"));
                    }
                }
            }
        }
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
            ToastAction::Reveal { folder } => {
                let shown = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| folder.display().to_string());
                self.root.run(|| spawn(async move {
                    match nsh_core::element::reveal_path(folder).await {
                        Ok(()) => self.say(crate::os_words::revealed_here(&shown)),
                        Err(e) => self.say(format!("Could not show {shown}: {e}")),
                    }
                }));
            }
            ToastAction::ChooseReader { format } => crate::plugins_ui::edit_reader(self, &format),
        }
    }

    /// A change that ⌘Z takes back: says `text` with Undo.
    pub fn did(self, text: String, undo: Undo) {
        let mut v = self.undo_stack.get();
        v.push(undo);
        self.undo_stack.set(v);
        self.toast_for(text, Some(ToastButton::Undo));
    }

    /// [`Ws::did`] for a change that follows another of the same kind (the
    /// press of a − or + after one before it): when the newest step is one
    /// `same` accepts, the change joins it (⌘Z takes back all of them at
    /// once) and only the note is said again; else it is a step of its own.
    pub fn did_joined(self, text: String, undo: Undo, same: impl Fn(&Undo) -> bool) {
        if self.undo_stack.with_untracked(|v| v.last().is_some_and(|u| same(u))) {
            self.toast_for(text, Some(ToastButton::Undo));
        } else {
            self.did(text, undo);
        }
    }

    /// Shows `text` (with `button`) for six seconds, unless another note comes first.
    fn toast_for(self, text: String, button: Option<ToastButton>) {
        // An agent's call: its name first (`cmd_ctx::acting`).
        let text = crate::cmd_ctx::by_agent(text);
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

    /// "Hide column" of a Column Header: switches column `key` off in both
    /// views (`source`, `level`, `module`, or a Detected Field's key, which
    /// is then no longer read), with an Undo. TIMESTAMP and MESSAGE always show.
    pub fn hide_column(self, key: &str) {
        self.hide_column_in(self.shown_view(), key);
    }

    /// The View the window shows: an Agent Tab's, or the user's (what the
    /// panels, the Column Headers and the fields act on).
    pub fn shown_view(self) -> TabView {
        self.view(self.shown.get_untracked()).unwrap_or_else(|| self.user_view())
    }

    /// "Hide column" in View `v` (shown or not): column `key` switched off,
    /// its name given back (None: no such column, or one always shown). On
    /// screen, with an Undo.
    pub fn hide_column_in(self, v: TabView, key: &str) -> Option<String> {
        let (before, det) = (v.cols.get_untracked(), v.det_cols.get_untracked());
        let mut c = before.clone();
        let fields = v.fmt_fields();
        let listed = Cols::listed(&fields, true);
        let name = match key {
            "time" | "message" => return None,
            k if det.iter().any(|d| d == k) && !fields.iter().any(|f| f == k) => {
                v.det_cols.set(det.iter().filter(|d| *d != k).cloned().collect());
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
                None => return None,
            },
        };
        v.cols.set(c);
        if v.on_screen(self) {
            let at = self.view_key();
            self.did(format!("Hid {name}"), Undo::Cols { at, cols: before, det });
        }
        Some(name)
    }

    /// A column switched on in View `v` (shown or not), as its switch in
    /// Columns does: one of the Log Format (or SOURCE) switched off, or a
    /// Detected Field the lines hold (`v.columns`). Its name given back
    /// (None: no such column).
    pub fn show_column_in(self, v: TabView, key: &str) -> Option<String> {
        let fields = v.fmt_fields();
        if matches!(key, "time" | "message") {
            return Some(if key == "time" { "TIMESTAMP".into() } else { "MESSAGE".into() });
        }
        if let Some(col) = Cols::listed(&fields, true).into_iter().find(|c| c.key() == key) {
            v.cols.update(|c| {
                if key == "source" {
                    c.source = true;
                    c.source_own = true;
                } else if !c.on(key) {
                    c.flip(key);
                }
            });
            return Some(col.name());
        }
        let detected = crate::right_dock::is_detected(key) && v.columns.with_untracked(|c| c.iter().any(|c| c.key == key));
        if !detected {
            return None;
        }
        if !v.det_cols.with_untracked(|d| d.iter().any(|d| d == key)) {
            v.det_cols.update(|d| d.push(key.to_string()));
        }
        Some(key.to_string())
    }

    /// "Show all" of Columns: every column of the Log Format (and SOURCE)
    /// switched off shows again; Detected Fields stay as they are. Undone with ⌘Z.
    pub fn show_all_columns(self) {
        self.show_all_columns_in(self.shown_view());
    }

    /// "Show all" in View `v` (shown or not): how many columns it showed
    /// again. On screen, with an Undo.
    pub fn show_all_columns_in(self, v: TabView) -> usize {
        let (before, det) = (v.cols.get_untracked(), v.det_cols.get_untracked());
        let (fields, merged) = (v.fmt_fields(), v.merged());
        let n = before.hidden(&fields, merged);
        if n == 0 {
            return 0;
        }
        let mut c = before.clone();
        c.show_all(merged);
        v.cols.set(c);
        if v.on_screen(self) {
            let at = self.view_key();
            self.did(format!("Showed {}", crate::kit::plural(n, "column")), Undo::Cols { at, cols: before, det });
        }
        n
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
                    // Only what was switched: a width set since stays (⌘Z does not undo it).
                    let mut cols = cols;
                    cols.widths = self.cols.with_untracked(|c| c.widths.clone());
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
            Undo::TemplateHighlights { view, space, before, template } => crate::hl_ui::put_template_back(self, view, space, *before, template),
            Undo::TemplateDeleted { deleted, followers } => crate::hl_ui::put_deleted_template_back(self, *deleted, followers),
            // In the user's view it was applied to, shown or kept.
            Undo::Applied { at, before } => crate::agent_group::put_user_looks(self, at, *before),
            // A change to the Highlight state of the user's tab or an Agent Tab (`highlight.*` over MCP).
            Undo::ViewHighlights { view, space, before } => crate::agent_group::put_highlights_back(self, view, space, *before),
            Undo::Format { id, space, files, live } => crate::log_format_ui::put_formats_back(self, id, space, files, live),
            Undo::Clock { id, offsets, raw } => crate::live::sources::put_clock_back(self, id, offsets, raw),
            Undo::Cleared { id, kept } => crate::live::put_cleared_back(self, id, kept),
            Undo::Plugin(r) => crate::plugins_ui::put_back(self, r),
        }
        toast.set(None);
    }

    /// Shows `sp` (None: nothing) in the log tab, in the user's tab of it.
    /// The view of what showed is kept in its Log Space (or File View), and
    /// the view `sp` kept is put back. `sp` gets a tab of the user's if its
    /// Log Space has none (an Agent Tab on it does not count): the user's tab
    /// of its Log Space now shows it. From an Agent Tab, the user's view was
    /// kept when that tab showed (`show_view`): it is only put back.
    pub fn activate(self, sp: Option<SharedSpace>) {
        self.note_tab_shown();
        let Ws { file, stats, shown_name, selected, list, .. } = self;
        let scroll_to_top = batch(|| {
            let from_agent = !self.shown.get_untracked().is_user();
            if from_agent {
                self.leave_view();
            }
            let leaving = if from_agent { None } else { self.view_key() };
            let arriving = sp.as_ref().map(|s| (s.id, s.part));
            if from_agent || leaving != arriving {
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
            // new File View's tab goes after the tabs of its Log Space, a new
            // Log Space's after the user's tabs (the Agent Groups' come last).
            if let Some((id, part)) = arriving {
                let mut tabs = self.tabs.get_untracked();
                if !tabs.iter().any(|t| t.is_user() && t.space == id && t.part == part) {
                    let at = match tabs.iter().rposition(|t| t.is_user() && t.space == id) {
                        Some(i) => i + 1,
                        None => tabs.iter().position(|t| !t.is_user()).unwrap_or(tabs.len()),
                    };
                    tabs.insert(at, TabRef::user(id, part));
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
            true
        });
        if scroll_to_top {
            list.scroll_to_index(0, percentage(0.0), px(0.0), false);
            schedule_save(self);
        }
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
            Some(e) => {
                e.read_from(&space);
                // Highlights: a Log Space read for the first time starts on the ★ of its format; one read again whose format changed follows the ★ of the new one.
                crate::hl_ui::reading_changed(e, &space);
            }
            None => {
                let mut e = SpaceEntry::new(id, space.name.clone(), kind, ViewState::for_new(self));
                e.read_from(&space);
                // A copy made by Copy as one file keeps the order it was copied in (row-order).
                if kind == SpaceKind::Static && space.files.iter().any(|f| f.has_row_sources()) {
                    e.row_order = Some(log_core::row_order::RowOrder::File);
                }
                crate::hl_ui::start_highlights(&mut e, &space);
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

    /// The tab the log tab shows (whether or not a page covers it): the
    /// user's tab of the view shown, or the Agent Tab whose View shows.
    pub fn shown_tab(self) -> Option<usize> {
        untracked(|| self.shown_tab_tracked())
    }

    /// [`Ws::shown_tab`], tracked: a view using it is drawn again when it
    /// changes. An Agent Tab shows by its View (its Log Space read or not yet).
    pub fn shown_tab_tracked(self) -> Option<usize> {
        let view = self.shown.get();
        if !view.is_user() {
            return self.tabs.with(|v| v.iter().position(|t| !t.is_user() && t.view == view));
        }
        let (id, part) = self.view_key_tracked()?;
        self.tabs.with(|v| v.iter().position(|t| t.is_user() && t.space == id && t.part == part))
    }

    /// Shows tab `i`: its Log Space or File View, read first if it is not;
    /// an Agent Tab, its View.
    /// The user showed a tab: the tab strip brings the shown tab into sight.
    pub fn note_tab_shown(self) {
        self.tab_reveal.update(|n| *n += 1);
    }

    pub fn activate_tab(self, i: usize) {
        let Some(t) = self.tabs.with_untracked(|v| v.get(i).copied()) else { return };
        crate::activity::record("switch-tab", format!("tab {} of {}", i + 1, self.tabs.with_untracked(|v| v.len())));
        if !t.is_user() {
            self.show_view(t.view);
            return;
        }
        self.open_entry(t.space, t.part);
    }

    /// The window's own signals, seen as a View: the user's View (id 0),
    /// what the log tab shows. While an Agent Tab shows they mirror its View
    /// (see [`TabView`]); the user's view is then kept in its Log Space.
    pub fn user_view(self) -> TabView {
        TabView {
            id: ViewId::USER,
            owner: self.root,
            file: self.file,
            query: self.query,
            regex: self.regex,
            filter: self.fh.filter,
            time_from: self.time_from,
            time_to: self.time_to,
            filter_columns: self.fh.shown,
            cols: self.cols,
            det_cols: self.det_cols,
            selected: self.selected,
            focus_tabs: self.fp.tabs,
            focus_active: self.fp.active,
            found: self.search.found,
            search_error: self.search.error,
            pending: self.search.pending,
            search_progress: self.search.progress,
            passing: self.fh.passing,
            paints: self.fh.paints,
            columns: self.fh.columns,
            listed: self.fp.listed,
            highlights: None,
            runs: ViewRuns { search: self.search.run, pass: self.fh.pass_run, paint: self.fh.paint_run, pass_seq: self.fh.pass_seq, list_seq: self.fp.seq },
        }
    }

    /// The View `id`: an Agent Tab's (None: no such tab now), or the user's.
    pub fn view(self, id: ViewId) -> Option<TabView> {
        if id.is_user() {
            return Some(self.user_view());
        }
        self.views.with_untracked(|v| v.iter().find(|v| v.id == id).copied())
    }

    /// The View tab `i` shows now, if it has one: an Agent Tab's own, or the
    /// user's View for the user's tab that shows (another tab of the user
    /// has only the view its Log Space keeps, `SpaceEntry::view_of`).
    // For the MCP tools' `target` (agent-group-mcp tasks 4, 7).
    #[allow(dead_code)]
    pub fn tab_view(self, i: usize) -> Option<TabView> {
        let t = self.tabs.with_untracked(|v| v.get(i).copied())?;
        if t.is_user() {
            return (self.shown_tab() == Some(i)).then(|| self.user_view());
        }
        self.view(t.view)
    }

    /// The Agent Tab of `group` on the Log Space `space` (or its file `part`
    /// alone): its View id, if the group has one there.
    pub fn agent_tab(self, group: GroupId, space: u64, part: Option<usize>) -> Option<ViewId> {
        self.tabs.with_untracked(|v| v.iter().find(|t| t.group == Some(group) && t.space == space && t.part == part).map(|t| t.view))
    }

    /// Opens an Agent Tab of `group` on the Log Space `space` (or its file
    /// `part` alone), or gives the one the group has there (one per group,
    /// as the user has one): its View id. The tab goes after the group's
    /// other tabs, after the user's tabs. Nothing shows: its View works in
    /// the background, on the Log Space's lines as read; a Log Space not read
    /// gets them once it is (the caller reads it). None: no such Log Space.
    pub fn open_agent_tab(self, group: GroupId, space: u64, part: Option<usize>) -> Option<ViewId> {
        if !self.spaces.with_untracked(|v| v.iter().any(|e| e.id == space)) {
            return None;
        }
        if let Some(id) = self.agent_tab(group, space, part) {
            return Some(id);
        }
        let id = ViewId(self.next_view.get_untracked());
        self.next_view.set(id.0 + 1);
        let tab = TabRef { view: id, group: Some(group), ..TabRef::user(space, part) };
        self.tabs.update(|v| {
            let at = v.iter().rposition(|t| t.group == Some(group)).map_or(v.len(), |i| i + 1);
            v.insert(at, tab);
        });
        let v = TabView::new(self, id, &ViewState::fresh(self));
        // Its Highlight Rules start as the user's Log Space has them.
        crate::agent_group::start_agent_highlights(self, v, space);
        self.views.update(|vs| vs.push(v));
        Some(id)
    }

    /// The user's tab that showed before the Agent Tab shown now (its Log
    /// Space and part); None while the user's view shows.
    pub fn user_key(self) -> Option<(u64, Option<usize>)> {
        self.user_key.get()
    }

    /// Shows the Agent Tab of View `id` in the log tab. The user's view is
    /// kept in its Log Space, as when another tab of the user's shows; the
    /// window's signals take the View's, and mirror it both ways while it
    /// shows: the UI draws it, and what the user does there is the View's.
    /// The docks, the Bottom View and the Inspector's place stay as they are.
    pub fn show_view(self, id: ViewId) {
        if id.is_user() {
            return;
        }
        self.note_tab_shown();
        let Some(v) = self.view(id) else { return };
        let now = self.shown.get_untracked();
        if now == id {
            self.page.set(None);
            return;
        }
        if now.is_user() {
            let key = self.view_key();
            if let Some((sid, part)) = key {
                let kept = ViewState::capture(self);
                self.spaces.update(|s| {
                    if let Some(e) = s.iter_mut().find(|e| e.id == sid) {
                        e.keep_view(part, kept);
                    }
                });
            }
            self.user_key.replace(key);
        } else {
            self.stop_mirror();
        }
        // Set first: the window's effects wait from now on (`TabView::mirrored`).
        self.shown.set(id);
        self.put_on_window(v);
        // The Highlights panel lists the Agent Tab's own rules from now on.
        crate::agent_group::sync_window_rules(self);
        self.start_mirror(v);
        self.page.set(None);
        self.marks.lines.set(Vec::new());
        self.marks.text_sel.set(None);
        match v.selected.get_untracked() {
            Some(n) => self.list.scroll_to_index(n as u32, percentage(0.3), px(0.0), false),
            None => self.list.scroll_to_index(0, percentage(0.0), px(0.0), false),
        }
        schedule_save(self);
    }

    /// The window's signals take what View `v` holds, as `ViewState::apply`
    /// puts a kept view back: not the Bottom View, which is the window's.
    fn put_on_window(self, v: TabView) {
        let u = self.user_view();
        let (open, auto_done) = (self.focus_open.get_untracked(), self.bottom.auto_done.get_untracked());
        crate::bottom::restore(self, open, auto_done, || {
            batch(|| {
                let f = v.file.get_untracked();
                self.stats.set(f.as_ref().map(|s| s.space.stats.clone()));
                self.shown_name.set(f.as_ref().map(|s| s.space.name.clone()).unwrap_or_default());
                u.file.set(f);
                for (from, to) in [(v.query, u.query), (v.time_from, u.time_from), (v.time_to, u.time_to)] {
                    copy(from, to);
                }
                copy(v.regex, u.regex);
                copy(v.filter, u.filter);
                copy(v.filter_columns, u.filter_columns);
                copy(v.cols, u.cols);
                copy(v.det_cols, u.det_cols);
                copy(v.selected, u.selected);
                self.fh.open.set(Vec::new());
                self.fh.find.set(Vec::new());
                self.fh.adding.set(false);
                crate::focus_pane::put_tabs(self, v.focus_tabs.get_untracked(), v.focus_active.get_untracked());
                copy(v.found, u.found);
                copy(v.search_error, u.search_error);
                copy(v.pending, u.pending);
                copy(v.search_progress, u.search_progress);
                copy(v.passing, u.passing);
                copy(v.paints, u.paints);
                copy(v.columns, u.columns);
                copy(v.listed, u.listed);
            });
        });
    }

    /// While View `v` shows: what the user changes goes to it, what it
    /// changes and works out shows (the window's own effects wait).
    fn start_mirror(self, v: TabView) {
        let w = self;
        let u = w.user_view();
        let fp = w.fp;
        let (owner, ()) = w.root.run(|| {
            create_root(|| {
                both_ways(v.query, u.query);
                both_ways(v.regex, u.regex);
                both_ways(v.filter, u.filter);
                both_ways(v.time_from, u.time_from);
                both_ways(v.time_to, u.time_to);
                both_ways(v.filter_columns, u.filter_columns);
                both_ways(v.cols, u.cols);
                both_ways(v.det_cols, u.det_cols);
                both_ways(v.selected, u.selected);
                // Its lines as read (a Live batch), and the top bar's counts.
                effect(move || {
                    let f = v.file.get();
                    untracked(|| {
                        w.stats.set(f.as_ref().map(|s| s.space.stats.clone()));
                        w.shown_name.set(f.as_ref().map(|s| s.space.name.clone()).unwrap_or_default());
                        u.file.set(f);
                    });
                });
                one_way(v.found, u.found);
                one_way(v.search_error, u.search_error);
                one_way(v.pending, u.pending);
                one_way(v.search_progress, u.search_progress);
                one_way(v.passing, u.passing);
                one_way(v.paints, u.paints);
                one_way(v.columns, u.columns);
                one_way(v.listed, u.listed);
                // The Focus Tabs: the pane's open tab holds its Find in signals of its own.
                effect(move || {
                    let at = fp.active.get();
                    let mut tabs = fp.tabs.get();
                    let (find, find_regex, find_filter) = (fp.find.get(), fp.find_regex.get(), fp.find_filter.get());
                    if let Some(t) = tabs.get_mut(at) {
                        *t = FTab { number: t.number, find, find_regex, find_filter };
                    }
                    untracked(|| {
                        v.focus_tabs.set(tabs);
                        v.focus_active.set(at);
                    });
                });
                effect(move || {
                    let (tabs, at) = (v.focus_tabs.get(), v.focus_active.get());
                    untracked(|| {
                        if crate::focus_pane::kept_tabs(w) != (tabs.clone(), at) {
                            crate::focus_pane::put_tabs(w, tabs, at);
                        }
                    });
                });
            })
        });
        if let Some(old) = self.mirror.replace(Some(owner)) {
            old.dispose();
        }
    }

    /// Stops mirroring the Agent Tab shown into the window.
    fn stop_mirror(self) {
        if let Some(o) = self.mirror.replace(None) {
            o.dispose();
        }
    }

    /// Back from an Agent Tab to the user's view: the mirror stops, and the
    /// window's effects work for the user's view again once it is put back
    /// (`activate`); what the Agent Tab had found goes meanwhile.
    fn leave_view(self) {
        self.stop_mirror();
        self.shown.set(ViewId::USER);
        self.user_key.replace(None);
        self.search.found.set(Matches::default());
        self.search.error.set(None);
        self.search.pending.set(false);
        self.search.progress.set(None);
        self.fh.passing.set(None);
    }

    /// Lets go of the View of an Agent Tab whose tab is gone: its runs stop,
    /// its effects go with its owner.
    fn drop_view(self, id: ViewId) {
        let Some(v) = self.views.with_untracked(|v| v.iter().find(|v| v.id == id).copied()) else { return };
        if self.shown.get_untracked() == id {
            self.stop_mirror();
        }
        v.runs.stop();
        self.views.update(|vs| vs.retain(|x| x.id != id));
        v.owner.dispose();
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
                // A file not there opens as missing; an old Archive Entry is
                // turned into an Unpacked File first (`saved.rs`).
                let recent = e.sources.iter().filter_map(|s| s.local_path()).collect();
                let format = e.format.clone();
                let file_formats = e.file_formats.clone();
                self.load_with_formats(Some(id), e.name.clone(), recent, part, None, format, file_formats, move || e.open_files());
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
        self.load_planned_at(id, opened, None, plan);
    }

    /// [`Ws::load_planned`] that shows file `part` alone when it is read (a
    /// file Shown Alone stays so while its format changes, ADR-0029); None
    /// shows the Log Space.
    pub fn load_planned_at(self, id: u64, opened: bool, part: Option<usize>, plan: Plan) {
        let Some(base) = self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).cloned()) else { return };
        let Some(next) = plan(&base) else { return };
        if next.sources.is_empty() {
            return;
        }
        let tabbed = self.tabs.with_untracked(|v| v.iter().any(|t| t.space == id));
        let recent = next.sources.iter().filter_map(|s| s.local_path()).collect();
        let guard = Guard { base, plan, tabbed, opened };
        let format = next.format.clone();
        let file_formats = next.file_formats.clone();
        self.read(Some(id), next.name.clone(), recent, part, None, Some(guard), format, file_formats, None, move || next.open_files());
    }

    /// Reads `paths` as a new Static Log Space called `name` (None: named
    /// after them, numbered if taken), or the Static Log Space `id` again
    /// from its files, for an agent's Agent Tab (MCP `open_tab`): nothing
    /// shows, no tab of the user's opens, nothing goes in Recent, and the
    /// status bar says only "Opening…" meanwhile. `then` gets the Log
    /// Space's id once its lines are read, or why it could not be.
    pub fn read_quietly(self, id: Option<u64>, paths: Vec<PathBuf>, name: Option<String>, then: Then) {
        match id {
            None => {
                let label = name.unwrap_or_else(|| numbered(&name_of(&paths), &self.names_taken()));
                let (all, all_names) = with_new(Vec::new(), Vec::new(), paths, Vec::new());
                let recent = all.clone();
                self.read(None, label, recent, None, None, None, None, Default::default(), Some(then), move || (all, all_names));
            }
            Some(id) => {
                let Some(e) = self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).cloned()) else {
                    return then(self, Err(format!("There is no Log Space {id}.")));
                };
                if e.sources.is_empty() {
                    return then(self, Err(format!("Could not open {}: none of its files is here", e.name)));
                }
                let recent = e.sources.iter().filter_map(|s| s.local_path()).collect();
                let format = e.format.clone();
                let file_formats = e.file_formats.clone();
                self.read(Some(id), e.name.clone(), recent, None, None, None, format, file_formats, Some(then), move || e.open_files());
            }
        }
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
        self.load_with_formats(id, space_label, recent_paths, part, again, format, Default::default(), files);
    }

    /// [`Ws::load_with`] for a Log Space already kept: `file_formats` are its
    /// Source Files' Log Formats (`SpaceEntry::file_formats`, by the file's
    /// place in `files`), which a file Shown Alone, or the only file of the
    /// Log Space, reads with (ADR-0029).
    #[allow(clippy::too_many_arguments)]
    pub fn load_with_formats(self, id: Option<u64>, space_label: String, recent_paths: Vec<PathBuf>, part: Option<usize>, again: Option<ToastAction>, format: Option<log_core::log_format::FormatChoice>, file_formats: std::collections::BTreeMap<usize, log_core::log_format::FormatChoice>, files: impl FnOnce() -> (Vec<PathBuf>, Vec<String>) + Send + 'static) {
        self.read(id, space_label, recent_paths, part, again, None, format, file_formats, None, files);
    }

    /// `quiet`: an agent's read ([`Ws::read_quietly`]): nothing shows, and
    /// it says how it went to `quiet` only.
    #[allow(clippy::too_many_arguments)]
    fn read(self, id: Option<u64>, space_label: String, recent_paths: Vec<PathBuf>, part: Option<usize>, again: Option<ToastAction>, guard: Option<Guard>, format: Option<log_core::log_format::FormatChoice>, file_formats: std::collections::BTreeMap<usize, log_core::log_format::FormatChoice>, quiet: Option<Then>, files: impl FnOnce() -> (Vec<PathBuf>, Vec<String>) + Send + 'static) {
        let Ws { root, status, load_pct, .. } = self;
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
        // An agent's read shows nothing; the user's says where Archives were unpacked.
        let shows_progress = quiet.is_none();
        if shows_progress {
            load_pct.set(Some(0));
        }
        let noted = take_noted();
        let had_noted = !noted.is_empty();
        // The Row Order and the Rotation Chain numbering the Log Space was kept with (a new one: Auto).
        // and the order its files are listed in (dragged), which File order and Auto follow.
        let (row_order, numbering, listed) = id
            .and_then(|id| self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).map(|e| (e.row_order(), e.rotation_numbering, e.file_order.clone()))))
            .unwrap_or((log_core::row_order::RowOrder::Auto, Default::default(), Vec::new()));
        root.run(|| spawn(async move {
            let label = space_label.clone();
            let label_for_log = space_label.clone();
            // An Archive unpacks beside itself and opens as the files it gave.
            let progress = crate::archives::Progress::new();
            if had_noted {
                progress.mark_had_archive();
            }
            let unpacking = progress.clone();
            let open = move || {
                let (opened, names) = files();
                let asked = opened.len();
                let crate::archives::Opened { paths: opened, names, reports } = crate::archives::expand(&opened, &names, &unpacking).map_err(std::io::Error::other)?;
                // The places the Source File's Log Formats are kept by hold only while no Archive gave more files.
                let file_formats = if opened.len() == asked { file_formats } else { Default::default() };
                if !existing.is_empty() {
                    let mine = file_keys(opened.iter().map(|p| SourceSpec::of_path(p)));
                    if let Some((id, name, _)) = existing.into_iter().find(|(_, _, sources)| file_keys(sources.iter().cloned()) == mine) {
                        return Ok((Opened::Existing(id, name), reports));
                    }
                }
                let idx_progress = shows_progress.then(|| unpacking.begin_indexing(&opened));
                Space::open_in_with_progress_ordered(&crate::formats::library(), label, &opened, &names, format, &file_formats, RULER_BUCKETS, CONTENTS_LABELS, idx_progress, row_order, numbering, &listed).map(|sp| (Opened::Read(sp), reports))
            };
            // The status line and loading bar follow unpacking & indexing while the read runs off the UI thread.
            match self.unpacking(&progress, shows_progress, &space_label, blocking(open)).await {
                Ok(Ok((Opened::Existing(found, name), _))) => {
                    status.set(String::new());
                    if shows_progress {
                        load_pct.set(None);
                    }
                    if let Some(then) = quiet {
                        return then(self, Ok(found));
                    }
                    self.open_entry(found, None);
                    if let Some(again) = again {
                        self.say_with(format!("Opened the existing Log Space {name}"), again);
                    }
                }
                Ok(Ok((Opened::Read(sp), mut reports))) => {
                    reports.extend(noted);
                    let Some((id, sp)) = self.read_into(id, guard, sp) else {
                        if shows_progress {
                            load_pct.set(None);
                        }
                        if let Some(then) = quiet {
                            then(self, Err(format!("{label_for_log} was removed or changed while it was read")));
                        }
                        return;
                    };
                    match quiet {
                        Some(then) => {
                            log::info!("opened Log Space {id} \"{space_label}\" for an agent: {} files, {} rows", sp.files.len(), sp.len());
                            self.put_loaded(id, SpaceKind::Static, Arc::new(sp));
                            status.set(String::new());
                            schedule_save(self);
                            then(self, Ok(id));
                        }
                        None => {
                            self.show_read(id, sp, part, space_label, all, say_opened);
                            // After "Opened …": where the Archives were unpacked, with a button to show it.
                            if let Some((text, folder)) = unpack_note(&reports) {
                                self.say_with(text, ToastAction::Reveal { folder });
                            }
                        }
                    }
                }
                Ok(Err(e)) => {
                    log::warn!("open Log Space failed: {} files ({label_for_log}): {}", count, log_core::fail::describe(&e));
                    status.set(String::new());
                    if shows_progress {
                        load_pct.set(None);
                    }
                    match quiet {
                        Some(then) => then(self, Err(format!("Could not open: {e}"))),
                        None => self.say(format!("Could not open: {e}")),
                    }
                }
                Err(e) => {
                    log::warn!("open Log Space failed: the background task ended, {} files ({label_for_log}): {e}", count);
                    status.set(String::new());
                    if shows_progress {
                        load_pct.set(None);
                    }
                    match quiet {
                        Some(then) => then(self, Err(format!("Could not open: {e}"))),
                        None => self.say(format!("Could not open: {e}")),
                    }
                }
            }
        }));
    }

    /// The id the read `sp` goes in: Log Space `id` (if it is still as it
    /// was), or a new one. None: it goes nowhere now (removed meanwhile, read
    /// again, or kept without a tab).
    fn read_into(self, id: Option<u64>, guard: Option<Guard>, sp: Space) -> Option<(u64, Space)> {
        let status = self.status;
        let load_pct = self.load_pct;
        let Some(id) = id else {
            let id = self.next_id.get_untracked();
            self.next_id.set(id + 1);
            return Some((id, sp));
        };
        let Some(now) = self.spaces.with_untracked(|v| v.iter().find(|e| e.id == id).cloned()) else {
            // Removed while it was read: it stays removed.
            status.set(String::new());
            load_pct.set(None);
            return None;
        };
        let Some(g) = guard else { return Some((id, sp)) };
        if (&now.name, &now.sources, &now.names, &now.format) != (&g.base.name, &g.base.sources, &g.base.names, &g.base.format) {
            // It changed meanwhile: read it again from what it is now.
            status.set(String::new());
            load_pct.set(None);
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
            load_pct.set(None);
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
        self.load_pct.set(None);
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
    ///
    /// An Agent Tab's View goes with its tab; its Log Space keeps its lines
    /// while another tab (the user's or an Agent Tab) has it, within the
    /// Warm Tab Budget as any tab left (rule 44).
    pub fn close_tab(self, i: usize) {
        let Some(t) = self.tabs.with_untracked(|v| v.get(i).copied()) else { return };
        crate::activity::record("close-tab", format!("tab {} of {}", i + 1, self.tabs.with_untracked(|v| v.len())));
        let was_shown = self.shown_tab() == Some(i);
        self.tabs.update(|v| {
            v.remove(i);
        });
        if !t.is_user() {
            // `shown` stays on it until another tab shows: `activate` then
            // does not take the window's signals for the user's view.
            self.drop_view(t.view);
        }
        if was_shown {
            let left = self.tabs.with_untracked(|v| v.len());
            if left == 0 {
                self.activate(None);
            } else {
                self.activate_tab(i.min(left - 1));
            }
        }
        // Opened again, it starts with no Search and one Focus Tab (spec `focus-group`).
        if t.is_user() {
            self.spaces.update(|v| {
                if let Some(e) = v.iter_mut().find(|e| e.id == t.space) {
                    e.forget_session(t.part);
                }
            });
        }
        self.let_go_unless_tabbed(t.space);
    }

    /// Close Other Tabs: every tab of the user's but `keep` and the pinned
    /// ones (the Agent Groups' tabs close with their group).
    pub fn close_other_tabs(self, keep: usize) {
        let Some(k) = self.tabs.with_untracked(|v| v.get(keep).copied()) else { return };
        self.close_tabs_where(move |t| t.is_user() && *t != k && !t.pinned);
    }

    /// Close All Tabs: every tab of the user's but the pinned ones.
    pub fn close_all_tabs(self) {
        self.close_tabs_where(|t| t.is_user() && !t.pinned);
    }

    fn close_tabs_where(self, gone: impl Fn(&TabRef) -> bool) {
        while let Some(i) = self.tabs.with_untracked(|v| v.iter().rposition(&gone)) {
            self.close_tab(i);
        }
    }

    /// The Log Space `id` lets its lines go when no tab has it, the user's
    /// or an Agent Tab; a Live one also stops reading and lets its Devices
    /// go (`live::stop`). With a tab left it stays: a Warm Tab, or Dormant
    /// past the Warm Tab Budget (`warm`). An Agent Tab keeps it as the
    /// user's tab left does, but reads only while shown, on Watch or called
    /// (`live::call`), and keeps no connection to a Device once Dormant
    /// (`live::uses_device`).
    fn let_go_unless_tabbed(self, id: u64) {
        if self.tabs.with_untracked(|v| v.iter().any(|t| t.space == id)) {
            return;
        }
        if self.let_go_lines(id) {
            crate::live::stop(self, id);
        }
    }

    /// Lets the lines of the Log Space `id` go (its Bookmarks stay in its
    /// entry once nothing reads it). Whether it is a Live one.
    fn let_go_lines(self, id: u64) -> bool {
        let mut live = false;
        self.spaces.update(|v| {
            if let Some(e) = v.iter_mut().find(|e| e.id == id) {
                crate::kept_bookmarks::fold_entry(e, true);
                e.loaded = None;
                live = e.kind == SpaceKind::Live;
            }
        });
        live
    }

    /// The Log Space `id`, left and past the Warm Tab Budget (`warm`),
    /// becomes a Dormant Tab: its lines go and it reads nothing, its tabs
    /// stay with their view; a Live one keeps the connection to its Device
    /// (`live::let_go`). Chosen again, it is read again (`open_entry`).
    pub fn go_dormant(self, id: u64) {
        if self.view_key().is_some_and(|(s, _)| s == id) {
            return;
        }
        if self.let_go_lines(id) {
            crate::live::let_go(self, id);
        }
    }

    /// Remove Log Space: out of the sidebar, its tabs and File Views closed,
    /// its Bookmarks gone; no question, a note with Undo instead (⌘Z puts it
    /// all back). Its files stay where they are; the copies the app made for
    /// it are cleared once its Undo is gone (`space_cleanup`).
    pub fn remove_space(self, id: u64) {
        // Its Agent Tabs close first (Undo does not bring them back).
        while let Some(i) = self.tabs.with_untracked(|v| v.iter().position(|t| !t.is_user() && t.space == id)) {
            self.close_tab(i);
        }
        let Some(index) = self.spaces.with_untracked(|v| v.iter().position(|e| e.id == id)) else { return };
        // Its view as it is now is what Undo shows again.
        let shown = if self.shown.get_untracked().is_user() { self.file.with_untracked(|f| f.as_ref().filter(|f| f.id == id).map(|f| f.part)) } else { None };
        if let Some(part) = shown {
            let kept = ViewState::capture(self);
            self.spaces.update(|v| v[index].keep_view(part, kept));
        }
        let mut entry = self.spaces.with_untracked(|v| v[index].clone());
        // Undo puts it back with the Bookmarks it had.
        crate::kept_bookmarks::fold_entry(&mut entry, false);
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
        // Watch goes with its tab (Undo puts the tabs back without it).
        let tabs: Vec<(usize, TabRef)> = tabs.into_iter().map(|(i, t)| (i, TabRef { watch: false, ..t })).collect();
        self.tabs.update(|v| v.retain(|t| t.space != id));
        // A Live one stops reading now, and lets go of its Device unless
        // something else uses it (one gone Dormant read nothing to stop).
        if entry.kind == SpaceKind::Live {
            crate::live::stop(self, id);
        }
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
        // The Compare tabs that use it close with it.
        let compares = crate::compare::close_using(self, id);
        let removed = Removed { entry, index, tabs, shown, collapsed, bookmarks, markers, compares };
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
        // The Bookmarks first: once the entry is back, `kept_bookmarks::sync` puts a Static
        // Log Space's own (from its entry) in place of any of its that are there.
        if !r.bookmarks.is_empty() || !r.markers.is_empty() {
            self.marks.kept.update(|k| {
                k.bookmarks.extend(r.bookmarks);
                k.markers.extend(r.markers);
            });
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
        crate::compare::reopen(self, r.compares);
        if let Some(part) = r.shown {
            self.open_entry(id, part);
        }
    }

    /// File `i` of the Log Space `id` was taken out: its File View's tab
    /// closes, and the tabs of the files after it follow them up.
    pub fn file_removed(self, id: u64, i: usize) {
        // An Agent Tab of that file closes with its View.
        while let Some(k) = self.tabs.with_untracked(|v| v.iter().position(|t| !t.is_user() && t.space == id && t.part == Some(i))) {
            self.close_tab(k);
        }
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
        // Following, a file that is not there yet is taken when the folder is: the
        // source waits for it ("Waiting for <path>"), as for a log that is deleted
        // and made again.
        if self.pk.opt.follow_local.get() && p.is_absolute() && !q.ends_with('/') && !picker::is_glob(&p.to_string_lossy()) && !p.exists() && p.parent().is_some_and(|d| d.is_dir()) {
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

    /// "Browse this Mac…": the system's open dialog. The files picked follow the
    /// picker's Open / Follow switch as it was when pressed: Follow follows them
    /// (into the Live Log Space picked, or a new one), Open opens them as they are.
    pub fn browse_mac(self) {
        let Ws { root, .. } = self;
        let follow = self.pk.opt.follow_local.get_untracked();
        let into = crate::picker_ui::follow_dest(self).filter(|_| follow);
        let close_picker = move || self.close_picker();
        close_picker();
        root.run(|| spawn(async move {
            let dialog = nsh_core::file_dialog::OpenDialog::files().multiple(true).title(if follow { "Follow log files" } else { "Open log files" }).button_label(if follow { "Follow" } else { "Open" });
            if let Ok(Some(paths)) = nsh_core::element::pick_paths(dialog).await {
                crate::picker_ui::browsed(self, paths, follow, into);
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
        self.page.set(Some(p.clone()));
        // A Compare tab put back from the last run reads its Log Spaces now.
        if let Page::Compare(id) = p {
            crate::compare::shown(self, id);
        }
    }

    /// Closes the tab of `p`; if it showed, the Log Space shows again. A
    /// Device's tab disconnects it.
    pub fn close_page(self, p: &Page) {
        // A Log Format with changes not saved asks first.
        if crate::log_format_ui::ask_before_close(self, p) {
            return;
        }
        // A Device with files edited whose changes are not uploaded asks first.
        if let Page::Device(n) = p {
            if crate::devices::edit::ask_before_close(self, n) {
                return;
            }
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
        if let Page::Compare(id) = p {
            crate::compare::closed(self, *id);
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

    fn report(archive: &str, folder: &str, wrote: bool) -> crate::archives::Report {
        crate::archives::Report { archive: archive.into(), folder: folder.into(), wrote, ..Default::default() }
    }

    #[test]
    fn unpacking_says_where_only_when_it_wrote() {
        // Reused files: nothing to say.
        assert_eq!(unpack_note(&[report("/d/bundle.zip", "/d/bundle", false)]), None);
        assert_eq!(unpack_note(&[]), None);
        let (text, folder) = unpack_note(&[report("/d/bundle.zip", "/d/bundle", true)]).unwrap();
        assert_eq!(text, "Unpacked to /d/bundle");
        assert_eq!(folder, PathBuf::from("/d/bundle"));
        // Two Archives, one of them reused.
        let (text, folder) = unpack_note(&[report("/d/a.zip", "/d/a", false), report("/d/b.zip", "/d/b", true)]).unwrap();
        assert_eq!((text.as_str(), folder), ("Unpacked to /d/b", PathBuf::from("/d/b")));
    }

    #[test]
    fn unpacking_names_the_fallback_and_the_skipped() {
        let mut r = report("/Volumes/Logs/bundle.zip", "/cfg/Extracted/bundle", true);
        r.fallback = Some("Permission denied".into());
        r.skipped = vec!["a/very/long.log: path too long".into()];
        let (text, _) = unpack_note(&[r]).unwrap();
        assert!(text.starts_with("Unpacked to /cfg/Extracted/bundle"), "{text}");
        assert!(text.contains("bundle.zip cannot be written to (Permission denied)"), "{text}");
        assert!(text.contains("skipped 1 file: a/very/long.log: path too long"), "{text}");
    }

    #[test]
    fn the_status_line_follows_the_unpacking() {
        assert_eq!(unpacking_line("bundle.zip", 42), "Unpacking bundle.zip… 42%");
    }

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
        assert_eq!(old, Cols { source: false, source_own: true, off: v(&["level"]), ..Cols::starting(false) });
        let new = Cols { source: true, source_own: false, off: v(&["pid"]), ..Cols::starting(true) };
        assert_eq!(serde_json::from_str::<Cols>(&serde_json::to_string(&new).unwrap()).unwrap(), new);
        assert_eq!(serde_json::from_str::<Cols>("{}").unwrap(), Cols::starting(true));
    }

    #[test]
    fn manual_widths_are_kept_and_old_files_read_as_all_auto() {
        let mut c = Cols::starting(true);
        assert_eq!(c.manual("module"), None);
        c.set_width("module", 140.0, 12.0);
        c.set_width("pid", 55.5, 12.0);
        assert_eq!(c.manual("module"), Some(ManualWidth { px: 140.0, font: 12.0 }));
        // Kept with the Log Space: written, then read back.
        let back: Cols = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        assert_eq!(back.manual("pid"), Some(ManualWidth { px: 55.5, font: 12.0 }));
        // A file from before widths has none: every column Auto-fit.
        let old: Cols = serde_json::from_str(r#"{"source":true,"source_own":false,"off":["level"]}"#).unwrap();
        assert!(old.widths.is_empty() && old.manual("module").is_none());
        // Cols with no widths do not write the field.
        assert!(!serde_json::to_string(&Cols::starting(true)).unwrap().contains("widths"));
    }

    #[test]
    fn widths_stay_while_a_column_is_off_and_auto_fit_takes_them_away() {
        let mut c = Cols::starting(true);
        c.set_width("module", 140.0, 12.0);
        c.set_width("level", 70.0, 12.0);
        c.flip("module");
        assert!(!c.on("module") && c.manual("module").is_some());
        c.flip("module");
        assert_eq!(c.manual("module"), Some(ManualWidth { px: 140.0, font: 12.0 }));
        // A new width for the same column replaces the old one.
        c.set_width("module", 90.0, 12.0);
        assert_eq!(c.widths.len(), 2);
        assert_eq!(c.manual("module").map(|m| m.px), Some(90.0));
        c.auto_fit("module");
        assert!(c.manual("module").is_none() && c.manual("level").is_some());
        c.auto_fit_all();
        assert!(c.widths.is_empty());
        // Not a width: nothing set.
        c.set_width("time", f32::NAN, 12.0);
        c.set_width("time", 0.0, 12.0);
        c.set_width("time", 100.0, 0.0);
        assert!(c.widths.is_empty());
    }
}
