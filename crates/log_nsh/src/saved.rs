//! Log Spaces apart from tabs: what a Log Space is when no tab shows it.
//!
//! A [`SpaceEntry`] is a Log Space in the sidebar: its name, its kind, how
//! each of its files is read again ([`SourceSpec`]), and what its view was
//! ([`ViewState`]: Search Expression, Filter, Focus Tabs, columns). The
//! Highlight Rules are the Project's, shared by every Log Space
//! ([`SpacesFile::rules`]). Its lines are read (`loaded`) only while a tab shows it. A
//! [`TabRef`] is a tab: a Log Space, or one of its files shown alone (a File
//! View). `Ws::spaces` holds the entries in sidebar order, `Ws::tabs` the
//! tabs in tab order.
//!
//! Everything here but `loaded` is what `spaces.json` keeps across restarts
//! ([`SpacesFile`]); [`schedule_save`] is called on every change to it and
//! writes it, gathered, half a second later; [`install`] reads it at start.

use crate::filter_hl::Rule;
use crate::focus_pane::FTab;
use crate::kept_bookmarks::Saved;
use crate::space::Space;
use crate::state::{Cols, GroupId, ViewId, Ws};
use log_core::filter::FilterState;
use log_core::workspace::ViewMode;
use nsh_core::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How one file of a Log Space is read again.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SourceSpec {
    /// A file on this computer.
    Local(PathBuf),
    /// An entry of an Archive on this computer, as saved by an older version
    /// (the entry was read from the archive cache). Read only: opening the
    /// Log Space unpacks it beside the Archive and the file becomes a
    /// [`SourceSpec::Local`] (an Unpacked File); nothing writes this any more.
    ArchiveEntry { archive: PathBuf, inner: String },
    /// A Remote File read whole once into the app's data folder (`data_path`).
    RemoteCopy { device: String, path: String, data_path: PathBuf },
    /// A file on a Device, followed live from its Starting Time (None: its last lines).
    RemoteFile { device: String, path: String, starting_time: Option<String> },
    /// A Remote Command on a Device, whose output is the log.
    RemoteCommand { device: String, command: String },
    /// A Live Glob: files of `pattern` in `dir` on a Device; `stopped` while
    /// it adds no new matching files. `files`: the paths it brought, kept as
    /// they join and leave; a Stopped Live Glob opened again follows only
    /// those still there (rule L23). None: saved before it was kept (or not
    /// read yet), so it reads every file matching then.
    LiveGlob {
        device: String,
        dir: String,
        pattern: String,
        stopped: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        files: Option<Vec<String>>,
    },
    /// One tab of a Browser Device, whose Browser Console is the log
    /// (openspec browser-console). `url`: the tab's URL when it was
    /// followed, which names the source; `last_url`: its latest URL, which
    /// finds the tab again (empty in a file written before it was kept: then
    /// `url`, see [`SourceSpec::latest_url`]).
    BrowserTab {
        device: String,
        url: String,
        #[serde(default)]
        last_url: String,
    },
    /// A URL Pattern on the tabs of a Browser Device: every tab whose URL
    /// matches is read as a Browser Console source, those opened later too.
    UrlPattern { device: String, pattern: String },
}

impl SourceSpec {
    /// What a file of a Static Log Space read from `path` is: a Remote Copy
    /// (under the Device copies folder), or a local file (an Unpacked File
    /// is one).
    pub fn of_path(path: &Path) -> Self {
        let copies = crate::devices::copies_root();
        if let Ok(rest) = path.strip_prefix(&copies) {
            let mut parts = rest.components();
            if let Some(device) = parts.next() {
                let device = device.as_os_str().to_string_lossy().into_owned();
                let on = format!("/{}", parts.as_path().to_string_lossy());
                if on.len() > 1 && crate::devices::copies_dir(&device).join(on.trim_start_matches('/')) == path {
                    return SourceSpec::RemoteCopy { device, path: on, data_path: path.to_path_buf() };
                }
            }
        }
        SourceSpec::Local(path.to_path_buf())
    }

    /// The file on this computer it is read from (None: a Live source, or an
    /// old Archive Entry, which has none until it is unpacked on opening).
    pub fn local_path(&self) -> Option<PathBuf> {
        match self {
            SourceSpec::Local(p) => Some(p.clone()),
            SourceSpec::RemoteCopy { data_path, .. } => Some(data_path.clone()),
            SourceSpec::ArchiveEntry { .. } | SourceSpec::RemoteFile { .. } | SourceSpec::RemoteCommand { .. } | SourceSpec::LiveGlob { .. } | SourceSpec::BrowserTab { .. } | SourceSpec::UrlPattern { .. } => None,
        }
    }

    /// Whether it is a Browser Console source (a tab or a URL Pattern).
    pub fn is_browser(&self) -> bool {
        matches!(self, SourceSpec::BrowserTab { .. } | SourceSpec::UrlPattern { .. })
    }

    /// Whether it has no file to read again, so a Live Log Space of it reads
    /// while any of its tabs is open (rule 44, ADR-0026): a Remote Command
    /// or a Browser Console source.
    pub fn reads_while_open(&self) -> bool {
        matches!(self, SourceSpec::RemoteCommand { .. }) || self.is_browser()
    }

    /// The Device it is read on (None: a file on this computer, or an Archive Entry).
    pub fn device(&self) -> Option<&str> {
        match self {
            SourceSpec::Local(_) | SourceSpec::ArchiveEntry { .. } => None,
            SourceSpec::RemoteCopy { device, .. }
            | SourceSpec::RemoteFile { device, .. }
            | SourceSpec::RemoteCommand { device, .. }
            | SourceSpec::LiveGlob { device, .. }
            | SourceSpec::BrowserTab { device, .. }
            | SourceSpec::UrlPattern { device, .. } => Some(device),
        }
    }

    /// The URL a [`SourceSpec::BrowserTab`] finds its tab again by: the
    /// latest one it saw, else the one it was followed at.
    #[allow(dead_code)] // for the wiring of BrowserConsoleSource (browser-console 5.x)
    pub fn latest_url(&self) -> Option<&str> {
        match self {
            SourceSpec::BrowserTab { url, last_url, .. } => Some(if last_url.is_empty() { url } else { last_url }),
            _ => None,
        }
    }

    /// The file on this computer to read it from, made ready: an old Archive
    /// Entry is unpacked beside its Archive (an Unpacked File; the Log Space
    /// then keeps it as a local file, see [`SpaceEntry::read_from`]). When it
    /// cannot be (the Archive is gone, or no longer holds it), a path that is
    /// not there, so the file reads as missing. None: a Live source. Blocking.
    pub fn open_path(&self) -> Option<PathBuf> {
        match self {
            SourceSpec::ArchiveEntry { archive, inner } => Some(crate::archives::unpack_entry(archive, inner).unwrap_or_else(|| PathBuf::from(self.label()))),
            other => other.local_path(),
        }
    }

    /// Whether it is the Live Glob `pattern` in `dir` on `device`, stopped
    /// or not (whatever files it brought).
    pub fn is_glob(&self, device: &str, dir: &str, pattern: &str) -> bool {
        matches!(self, SourceSpec::LiveGlob { device: d, dir: f, pattern: p, .. } if d == device && f == dir && p == pattern)
    }

    /// Whether it follows the same as `o`: a Live Glob whatever the files it
    /// brought, any other source as it is.
    pub fn same_as(&self, o: &SourceSpec) -> bool {
        match (self, o) {
            (SourceSpec::LiveGlob { device, dir, pattern, stopped, .. }, SourceSpec::LiveGlob { stopped: s, .. }) => stopped == s && o.is_glob(device, dir, pattern),
            _ => self == o,
        }
    }

    /// How the sidebar writes it: the path, `<server>:<path>`, `<archive> › <entry>`.
    pub fn label(&self) -> String {
        match self {
            SourceSpec::Local(p) => p.display().to_string(),
            SourceSpec::ArchiveEntry { archive, inner } => format!("{} › {inner}", archive.display()),
            SourceSpec::RemoteCopy { device, path, .. } | SourceSpec::RemoteFile { device, path, .. } => format!("{device}:{path}"),
            SourceSpec::RemoteCommand { device, command } => format!("{device}$ {command}"),
            SourceSpec::LiveGlob { device, dir, pattern, .. } => format!("{device}:{dir}{pattern}"),
            SourceSpec::BrowserTab { device, url, .. } => format!("{device} › {}", crate::device::browser_url::host_path(url)),
            SourceSpec::UrlPattern { device, pattern } => format!("{device} › {}", crate::device::browser_url::pattern_text(pattern)),
        }
    }
}

/// Static (files read once) or Live (files followed on a Device).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum SpaceKind {
    #[default]
    Static,
    Live,
}

/// What a Log Space's view was when its tab was left, put back when it is
/// shown again: Search Expression, Filter, Focus Tabs, view mode and
/// columns (not the Highlight Rules: they are the Project's). Not the place in the view or the line selected.
/// Search, its Regex and the Focus Tabs live for the session only (spec
/// `focus-group`): `spaces.json` does not keep them, and a closed tab
/// forgets them ([`ViewState::forget_session`]).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewState {
    /// The Log Space's Search Expression (the view bar's field, for every Focus Tab).
    #[serde(skip)]
    pub query: String,
    #[serde(skip)]
    pub regex: bool,
    /// The Filter's conditions, its Time Range, and the columns with a row in the Filter panel.
    pub filter: FilterState,
    pub time_from: String,
    pub time_to: String,
    pub filter_columns: Vec<String>,
    /// The Highlight Rules a view had before they were the Project's: read
    /// from an older file to move them into [`SpacesFile::rules`], never written.
    #[serde(skip_serializing)]
    pub rules: Vec<Rule>,
    /// The Focus Tabs (each with its Find) and the open one.
    #[serde(skip)]
    pub focus_tabs: Vec<FTab>,
    #[serde(skip)]
    pub focus_active: usize,
    /// Whether its Bottom View shows, and whether it showed by itself or
    /// was shown or hidden by hand already (spec `bottom-view-layout`): for
    /// the session only, so each opening starts hidden.
    #[serde(skip)]
    pub bottom_shown: bool,
    #[serde(skip)]
    pub bottom_auto_done: bool,
    /// log_nsh shows the Parsed View only: kept for the saved file.
    pub mode: ViewMode,
    /// Its columns, one switch for the Main View and the Bottom View.
    pub cols: Cols,
    /// Detected columns switched on in Columns.
    pub det_cols: Vec<String>,
    /// The Log Name Column's switch (log_nsh has no such column yet: stays off).
    pub log_name_column: bool,
}

impl Default for ViewState {
    fn default() -> Self {
        ViewState {
            query: String::new(),
            regex: false,
            filter: FilterState::default(),
            time_from: String::new(),
            time_to: String::new(),
            filter_columns: Vec::new(),
            rules: Vec::new(),
            // None kept: one tab with no Find when shown (`focus_pane::put_tabs`).
            focus_tabs: Vec::new(),
            focus_active: 0,
            bottom_shown: false,
            bottom_auto_done: false,
            mode: ViewMode::Parsed,
            cols: Cols::starting(true),
            det_cols: Vec::new(),
            log_name_column: false,
        }
    }
}

impl ViewState {
    /// The view of a new Log Space: no Search, Filter or Highlights, one
    /// Focus Tab; its own columns: every column of its Log Format on, SOURCE as Settings'
    /// Source Column says, no Detected Field.
    pub fn fresh(w: Ws) -> Self {
        ViewState { focus_tabs: vec![FTab::new(1)], cols: Self::starting_cols(w), ..ViewState::default() }
    }

    /// The view a new Log Space starts with: while no Log Space shows, the
    /// window's view as it is with a new Log Space's columns, and no Search
    /// and one empty Focus Tab; else [`ViewState::fresh`].
    pub fn for_new(w: Ws) -> Self {
        if w.file.with_untracked(|f| f.is_none()) {
            let mut v = ViewState { cols: Self::starting_cols(w), det_cols: Vec::new(), ..ViewState::capture(w) };
            v.forget_session();
            v
        } else {
            ViewState::fresh(w)
        }
    }

    /// Lets go of what lives for the session only: Search, its Regex, the
    /// Focus Tabs and whether the Bottom View shows (shown again: no Search,
    /// one Focus Tab with no Find, the Bottom View hidden).
    pub fn forget_session(&mut self) {
        self.query.clear();
        self.regex = false;
        self.focus_tabs.clear();
        self.focus_active = 0;
        self.bottom_shown = false;
        self.bottom_auto_done = false;
    }

    /// A new Log Space's columns.
    fn starting_cols(w: Ws) -> Cols {
        Cols::starting(w.set.prefs.with_untracked(|p| p.switch("sourceCol")))
    }

    /// The view shown now.
    pub fn capture(w: Ws) -> Self {
        let (focus_tabs, focus_active) = crate::focus_pane::kept_tabs(w);
        ViewState {
            query: w.query.get_untracked(),
            regex: w.regex.get_untracked(),
            filter: w.fh.filter.get_untracked(),
            time_from: w.time_from.get_untracked(),
            time_to: w.time_to.get_untracked(),
            filter_columns: w.fh.shown.get_untracked(),
            rules: Vec::new(),
            focus_tabs,
            focus_active,
            bottom_shown: w.focus_open.get_untracked(),
            bottom_auto_done: w.bottom.auto_done.get_untracked(),
            mode: ViewMode::Parsed,
            cols: w.cols.get_untracked(),
            det_cols: w.det_cols.get_untracked(),
            log_name_column: false,
        }
    }

    /// Shows this view: sets the window's signals from it.
    pub fn apply(&self, w: Ws) {
        // Its Search and Filter put back are not the user's first ones (the
        // Bottom View does not show by itself for them).
        crate::bottom::restore(w, self.bottom_shown, self.bottom_auto_done, || {
            let fh = w.fh;
            fh.filter.set(self.filter.clone());
            fh.shown.set(self.filter_columns.clone());
            fh.open.set(Vec::new());
            fh.find.set(Vec::new());
            fh.adding.set(false);
            w.time_from.set(self.time_from.clone());
            w.time_to.set(self.time_to.clone());
            // SOURCE never switched in this view's Columns follows Settings' Source Column.
            let mut cols = self.cols.clone();
            if !cols.source_own {
                cols.source = Self::starting_cols(w).source;
            }
            w.cols.set(cols);
            w.det_cols.set(self.det_cols.clone());
            crate::focus_pane::put_tabs(w, self.focus_tabs.clone(), self.focus_active);
            // The view bar's Search is the Log Space's.
            w.query.set(self.query.clone());
            w.regex.set(self.regex);
        });
    }
}

/// A Log Space in the sidebar, read or not.
#[derive(Clone, Serialize, Deserialize)]
pub struct SpaceEntry {
    pub id: u64,
    pub name: String,
    pub kind: SpaceKind,
    /// How each file is read again, in the order of the Log Space's files.
    pub sources: Vec<SourceSpec>,
    /// Each file's name in the sidebar and the SOURCE column (by place in `sources`).
    #[serde(default)]
    pub names: Vec<String>,
    /// The order the files are listed in (places in `sources`); empty: as in `sources`.
    #[serde(default)]
    pub file_order: Vec<usize>,
    /// Its view, and each File View's (by the file's place).
    #[serde(default)]
    pub view: ViewState,
    #[serde(default)]
    pub part_views: BTreeMap<usize, ViewState>,
    /// Its Bookmarks, by the files and lines they mark.
    #[serde(default)]
    pub bookmarks: Vec<Saved>,
    /// Its own Log Format, which reads every file while it has two files or
    /// more (ADR-0022). None: not set yet (the first file's is taken).
    #[serde(default)]
    pub format: Option<log_core::log_format::FormatChoice>,
    /// The agent that made it (the sidebar marks its row); None: the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_by: Option<String>,
    /// Its lines, while a tab shows it.
    #[serde(skip)]
    pub loaded: Option<Arc<Space>>,
}

impl PartialEq for SpaceEntry {
    fn eq(&self, o: &Self) -> bool {
        let same_loaded = match (&self.loaded, &o.loaded) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same_loaded
            && self.id == o.id
            && self.name == o.name
            && self.kind == o.kind
            && self.sources == o.sources
            && self.names == o.names
            && self.file_order == o.file_order
            && self.view == o.view
            && self.part_views == o.part_views
            && self.bookmarks == o.bookmarks
            && self.format == o.format
            && self.made_by == o.made_by
    }
}

impl std::fmt::Debug for SpaceEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpaceEntry").field("id", &self.id).field("name", &self.name).field("kind", &self.kind).field("sources", &self.sources).field("loaded", &self.loaded.is_some()).finish()
    }
}

impl SpaceEntry {
    pub fn new(id: u64, name: String, kind: SpaceKind, view: ViewState) -> Self {
        SpaceEntry { id, name, kind, sources: Vec::new(), names: Vec::new(), file_order: Vec::new(), view, part_views: BTreeMap::new(), bookmarks: Vec::new(), format: None, made_by: None, loaded: None }
    }

    /// Takes the name, files and their names from `sp`, the Log Space as just read.
    /// A file keeps its [`SourceSpec`] (found by its name) when it was read
    /// from it, or is missing: an old Archive Entry whose Archive is gone stays
    /// one. An Archive Entry that was unpacked is read from its Unpacked File
    /// now, so it becomes a local file and the Log Space is saved so.
    pub fn read_from(&mut self, sp: &Arc<Space>) {
        self.name = sp.name.clone();
        if self.kind == SpaceKind::Static {
            let (old, old_names) = (std::mem::take(&mut self.sources), &self.names);
            let same_count = old.len() == sp.files.len();
            self.sources = sp
                .files
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let at = old_names.iter().position(|n| *n == f.name).or_else(|| (f.missing && same_count).then_some(i));
                    match at.and_then(|j| old.get(j)) {
                        Some(s) if f.missing || s.local_path().as_ref() == Some(&f.path) => s.clone(),
                        _ => SourceSpec::of_path(&f.path),
                    }
                })
                .collect();
        }
        self.names = sp.files.iter().map(|f| f.name.clone()).collect();
        if self.file_order.len() != self.names.len() {
            self.file_order.clear();
        }
        self.format = sp.reading.kept.clone();
        self.loaded = Some(sp.clone());
    }

    /// The files on this computer a Static Log Space reads, with their names,
    /// made ready to read ([`SourceSpec::open_path`]): every file, those not
    /// there as paths that are not. Blocking.
    pub fn open_files(&self) -> (Vec<PathBuf>, Vec<String>) {
        self.sources.iter().enumerate().filter_map(|(i, s)| Some((s.open_path()?, self.names.get(i).cloned().unwrap_or_default()))).unzip()
    }

    /// Locate…: file `i` is read from `path` from now on, keeping its place and name.
    pub fn locate(&mut self, i: usize, path: &Path) -> bool {
        match self.sources.get_mut(i) {
            Some(s) => {
                *s = SourceSpec::of_path(path);
                true
            }
            None => false,
        }
    }

    /// The view kept for the Log Space (`part` None) or a File View of it.
    /// A File View not shown yet starts from the Log Space's view.
    pub fn view_of(&self, part: Option<usize>) -> ViewState {
        match part {
            None => self.view.clone(),
            Some(i) => self.part_views.get(&i).cloned().unwrap_or_else(|| self.view.clone()),
        }
    }

    /// The tab of the Log Space (`part` None) or of a File View of it closed:
    /// its Search and Focus Tabs are let go (spec `focus-group`).
    pub fn forget_session(&mut self, part: Option<usize>) {
        match part {
            None => self.view.forget_session(),
            Some(i) => {
                if let Some(v) = self.part_views.get_mut(&i) {
                    v.forget_session();
                }
            }
        }
    }

    pub fn keep_view(&mut self, part: Option<usize>, v: ViewState) {
        match part {
            None => self.view = v,
            Some(i) => {
                self.part_views.insert(i, v);
            }
        }
    }
}

/// A tab: a Log Space (`part` None) or one of its files shown alone. The
/// user's tab, or an Agent Tab of an Agent Group (`group`, ADR-0025). A tab
/// is one of a kind by `(space, part, group)`: the user has one tab of a Log
/// Space or File View, and each Agent Group one more.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TabRef {
    pub space: u64,
    pub part: Option<usize>,
    #[serde(default)]
    pub pinned: bool,
    /// The View it shows (`state::View`): the user's ([`ViewId::USER`], the
    /// window's own signals) or an Agent Tab's own. Never written for the
    /// user's tabs, so `spaces.json` stays as it was.
    #[serde(default, skip_serializing_if = "ViewId::is_user")]
    pub view: ViewId,
    /// The Agent Group of an Agent Tab; None: the user's tab. A tab with a
    /// group is for the session only: [`SpacesFile::now`] never writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupId>,
    /// Watch (live-tab-watch): this tab of a Live Log Space reads on while
    /// another tab shows, is never a Warm or Dormant Tab, and counts its new
    /// ERRORs (`live::watch`). Off when the tab closes; kept across restarts
    /// for the user's tabs (written only while on).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub watch: bool,
}

impl TabRef {
    /// The user's tab of the Log Space `space` (or its file `part` alone).
    pub fn user(space: u64, part: Option<usize>) -> Self {
        TabRef { space, part, pinned: false, view: ViewId::USER, group: None, watch: false }
    }

    /// Whether it is the user's tab, not an Agent Tab.
    pub fn is_user(&self) -> bool {
        self.group.is_none()
    }
}

/// What `spaces.json` holds: every Log Space (without its lines), the tabs
/// in tab order, the tab shown (its place in `tabs`), and the Project's
/// Highlight Rules, in their order (the one on top wins).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SpacesFile {
    pub version: u32,
    pub spaces: Vec<SpaceEntry>,
    pub tabs: Vec<TabRef>,
    #[serde(default)]
    pub active: Option<usize>,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

/// The version `spaces.json` is written with.
pub const SPACES_VERSION: u32 = 1;

/// How long changes are gathered before `spaces.json` is written.
const SAVE_AFTER: std::time::Duration = std::time::Duration::from_millis(500);

pub fn spaces_file() -> PathBuf {
    crate::picker::config_dir().join("spaces.json")
}

impl SpacesFile {
    pub fn empty() -> Self {
        SpacesFile { version: SPACES_VERSION, spaces: Vec::new(), tabs: Vec::new(), active: None, rules: Vec::new() }
    }

    /// The Log Spaces and the user's tabs as they are now, the view shown
    /// kept in its Log Space (or File View) first. Agent Tabs are for the
    /// session only (ADR-0025): not written. While one shows, the window
    /// holds its View, not the user's (kept when it showed), and the tab
    /// written as shown is the user's tab that showed before it.
    pub fn now(w: Ws) -> Self {
        let mut spaces = w.spaces.get_untracked();
        // The Bookmarks of the Log Spaces read now, as kept now (not in the entries until here).
        crate::kept_bookmarks::fold(&mut spaces);
        let user = w.shown.get_untracked().is_user();
        if user {
            if let Some((id, part)) = w.view_key() {
                if let Some(e) = spaces.iter_mut().find(|e| e.id == id) {
                    e.keep_view(part, ViewState::capture(w));
                }
            }
        }
        let tabs: Vec<TabRef> = w.tabs.with_untracked(|v| v.iter().filter(|t| t.is_user()).copied().collect());
        let key = if user { w.view_key() } else { w.user_key() };
        let active = key.and_then(|(id, part)| tabs.iter().position(|t| t.space == id && t.part == part));
        SpacesFile { version: SPACES_VERSION, spaces, tabs, active, rules: w.fh.rules.get_untracked() }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        let mut f: SpacesFile = serde_json::from_str(s)?;
        // A tab of a Log Space that is not there, an Agent Tab (never
        // written), or a shown tab past the end, is dropped.
        f.tabs.retain(|t| t.is_user() && f.spaces.iter().any(|e| e.id == t.space));
        for t in &mut f.tabs {
            t.view = ViewId::USER;
            // Watch is for tabs of Live Log Spaces only.
            t.watch &= f.spaces.iter().any(|e| e.id == t.space && e.kind == SpaceKind::Live);
        }
        if f.active.is_some_and(|a| a >= f.tabs.len()) {
            f.active = None;
        }
        f.take_view_rules();
        Ok(f)
    }

    /// A file from before the Highlight Rules were the Project's kept them
    /// in each view: they all become the Project's, in the order of the
    /// Log Spaces, one of each condition (the first one's color), with ids
    /// of their own; the views keep none.
    fn take_view_rules(&mut self) {
        let mut found: Vec<Rule> = Vec::new();
        for e in &mut self.spaces {
            let views = std::iter::once(&mut e.view).chain(e.part_views.values_mut());
            for v in views {
                for r in std::mem::take(&mut v.rules) {
                    if !self.rules.is_empty() || found.iter().any(|x| x.kind == r.kind) {
                        continue;
                    }
                    found.push(r);
                }
            }
        }
        if self.rules.is_empty() {
            for (i, r) in found.iter_mut().enumerate() {
                r.id = i as u64 + 1;
                if let crate::filter_hl::RuleKind::Column(h) = &mut r.kind {
                    h.id = r.id;
                }
            }
            self.rules = found;
        }
    }
}

/// What the saving of this window knows: its run (a window made again
/// starts a new one, and a write scheduled by the one before is dropped),
/// whether a write is waiting, and what `spaces.json` holds.
struct Saver {
    run: u64,
    waiting: bool,
    written: String,
}

thread_local! {
    static SAVER: std::cell::RefCell<Saver> = const { std::cell::RefCell::new(Saver { run: 0, waiting: false, written: String::new() }) };
}

/// Called on every change to the Log Spaces, the tabs or the view shown:
/// writes `spaces.json` [`SAVE_AFTER`] later, with every change made by
/// then (a Live Log Space changes many times a second: one write gathers
/// them). Nothing is written when the text is what the file holds.
pub fn schedule_save(w: Ws) {
    let run = SAVER.with(|s| {
        let mut s = s.borrow_mut();
        if s.waiting || s.run == 0 {
            return None;
        }
        s.waiting = true;
        Some(s.run)
    });
    let Some(run) = run else { return };
    w.root.run(|| {
        set_timeout(SAVE_AFTER, move || {
            if SAVER.with(|s| s.borrow().run) != run {
                return;
            }
            SAVER.with(|s| s.borrow_mut().waiting = false);
            save_now(w);
        })
    });
}

/// Writes `spaces.json` now, if it would change.
pub fn save_now(w: Ws) {
    let text = SpacesFile::now(w).to_json();
    if SAVER.with(|s| s.borrow().written == text) {
        return;
    }
    // Not written (a full disk, a folder not writable): tried again at the next change.
    let path = spaces_file();
    let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| log_core::fs_util::write_atomic(&path, text.as_bytes()));
    match written {
        Ok(()) => SAVER.with(|s| s.borrow_mut().written = text),
        // Tried again at every change: told once a minute.
        Err(e) if log_core::fail::limited("save spaces.json") => {
            log::warn!("save Log Spaces failed: spaces.json ({}): {}; tried again at the next change", path.display(), log_core::fail::describe(&e));
        }
        Err(_) => {}
    }
}

/// Reads `spaces.json`: None when there is none. A file that does not read
/// is renamed `spaces.json.bad` (Err with what was wrong).
fn read_file() -> Result<Option<SpacesFile>, String> {
    let path = spaces_file();
    let Some(text) = log_core::fail::read_text(&path, "saved Log Spaces") else { return Ok(None) };
    match SpacesFile::from_json(&text) {
        Ok(mut f) => {
            // What moved to the cache folder is read from there.
            crate::cache_move::follow_saved(&mut f);
            Ok(Some(f))
        }
        Err(e) => {
            let bad = path.with_extension("json.bad");
            log::warn!("read saved Log Spaces failed: spaces.json ({}): {}; set aside as {}", path.display(), log_core::fail::json(&e), log_core::fail::file_name(&bad));
            if let Err(re) = std::fs::rename(&path, &bad) {
                log::warn!("set aside saved Log Spaces failed: spaces.json ({}): {}", path.display(), log_core::fail::describe(&re));
            }
            Err(e.to_string())
        }
    }
}

/// Puts back the Log Spaces and tabs of `f`, none read (Dormant). The tab
/// shown at quit is shown and read, unless `show` is false (a file from
/// the command line shows instead).
fn restore(w: Ws, f: SpacesFile, show: bool) {
    let next = f.spaces.iter().map(|e| e.id + 1).max().unwrap_or(1);
    w.next_id.set(next.max(w.next_id.get_untracked()));
    w.fh.put_rules(f.rules);
    w.spaces.set(f.spaces);
    w.tabs.set(f.tabs);
    if let (true, Some(i)) = (show, f.active) {
        w.activate_tab(i);
    }
    // A tab on Watch reads at once too, without showing (live-tab-watch);
    // every other tab stays Dormant until chosen.
    let watched: Vec<u64> = w.tabs.with_untracked(|v| v.iter().filter(|t| t.watch).map(|t| t.space).collect());
    for id in watched {
        if w.loaded_space_untracked(id).is_none() && !crate::live::is_live(w, id) {
            crate::state::quietly(|| crate::live::reopen(w, id));
        }
    }
}

/// Puts back what `spaces.json` kept (`show_active`: read and show the tab
/// shown at quit), then writes it again whenever the Log Spaces, the tabs
/// or the view shown change, and at quit. Called once, by the root component.
pub fn install(w: Ws, show_active: bool) {
    let run = SAVER.with(|s| {
        let mut s = s.borrow_mut();
        s.run += 1;
        s.waiting = false;
        s.run
    });
    crate::cache_move::move_old_folders();
    let read = read_file();
    // What no saved Log Space reads goes from the app's folders, on a thread
    // of its own; with no list that read, nothing goes.
    // The sweep then brings the Index Cache within its limit; with nothing
    // swept, that is done on its own.
    match crate::disk_sweep::spaces_of(&read) {
        Some(spaces) => crate::disk_sweep::start(spaces),
        None => crate::index_cache::first_limit_pass(Vec::new()),
    }
    let written = match read {
        Ok(Some(f)) => {
            let text = f.to_json();
            restore(w, f, show_active);
            text
        }
        Ok(None) => SpacesFile::empty().to_json(),
        Err(e) => {
            w.say(format!("Could not read the saved Log Spaces ({e}): kept as spaces.json.bad"));
            SpacesFile::empty().to_json()
        }
    };
    SAVER.with(|s| {
        let mut s = s.borrow_mut();
        if s.run == run {
            s.written = written;
        }
    });
    effect(move || {
        w.spaces.with(|_| ());
        // Bookmarks and their Notes: not in `w.spaces` until saved (kept_bookmarks `fold`).
        w.marks.kept.with(|_| ());
        w.tabs.with(|_| ());
        w.file.with(|_| ());
        // (Not Search or the Focus Tabs: `spaces.json` does not keep them.)
        w.fh.filter.with(|_| ());
        w.fh.rules.with(|_| ());
        w.time_from.with(|_| ());
        w.time_to.with(|_| ());
        w.cols.with(|_| ());
        w.det_cols.with(|_| ());
        untracked(|| schedule_save(w));
    });
    nsh_core::element::desktop::on_app_quit(move || {
        save_now(w);
        async {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip<T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug>(v: &T) {
        let json = serde_json::to_string(v).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        assert_eq!(&back, v, "{json}");
    }

    #[test]
    fn every_source_spec_round_trips_through_json() {
        for s in [
            SourceSpec::Local("/var/log/app.log".into()),
            SourceSpec::ArchiveEntry { archive: "/x/logs.tar.gz".into(), inner: "logs/a.log".into() },
            SourceSpec::RemoteCopy { device: "web1".into(), path: "/app/app.log".into(), data_path: "/cfg/device-copies/web1/app/app.log".into() },
            SourceSpec::RemoteFile { device: "prod-2".into(), path: "/var/log/api/app.log".into(), starting_time: Some("1h".into()) },
            SourceSpec::RemoteFile { device: "prod-2".into(), path: "/var/log/api/app.log".into(), starting_time: None },
            SourceSpec::RemoteCommand { device: "prod-2".into(), command: "kubectl logs -f worker".into() },
            SourceSpec::LiveGlob { device: "prod-2".into(), dir: "/var/log/api/".into(), pattern: "*.log".into(), stopped: true, files: None },
            SourceSpec::LiveGlob { device: "prod-2".into(), dir: "/var/log/api/".into(), pattern: "*.log".into(), stopped: true, files: Some(vec!["/var/log/api/app.log".into()]) },
            SourceSpec::LiveGlob { device: "prod-2".into(), dir: "/var/log/api/".into(), pattern: "*.log".into(), stopped: true, files: Some(Vec::new()) },
            SourceSpec::BrowserTab { device: "chrome-dev".into(), url: "http://localhost:3000/cart".into(), last_url: "http://localhost:3000/checkout#pay".into() },
            SourceSpec::UrlPattern { device: "chrome-dev".into(), pattern: "localhost:3000/*".into() },
        ] {
            round_trip(&s);
        }
    }

    #[test]
    fn a_file_read_from_a_path_is_always_a_local_file() {
        // An Unpacked File is a plain local file: no Archive Entry is made for it any more.
        for p in ["/x/bundle/var/log/app.log", "/x/logs.tar.gz", "/x/Extracted/bundle/app.log"] {
            assert_eq!(SourceSpec::of_path(Path::new(p)), SourceSpec::Local(p.into()));
        }
        // A file in the Device copies folder is still a Remote Copy.
        let copy = crate::devices::copies_dir("web1").join("app/app.log");
        assert!(matches!(SourceSpec::of_path(&copy), SourceSpec::RemoteCopy { .. }), "{copy:?}");
    }

    #[test]
    fn an_old_archive_entry_still_reads_and_has_no_file_until_it_is_unpacked() {
        let old: SourceSpec = serde_json::from_str(r#"{"ArchiveEntry":{"archive":"/x/logs.tar.gz","inner":"logs/a.log"}}"#).unwrap();
        assert_eq!(old, SourceSpec::ArchiveEntry { archive: "/x/logs.tar.gz".into(), inner: "logs/a.log".into() });
        assert_eq!(old.local_path(), None);
        assert_eq!(old.label(), "/x/logs.tar.gz › logs/a.log");
        // A saved Log Space of older data reads, entry and all.
        let f = SpacesFile::from_json(r#"{"version":1,"spaces":[{"id":1,"name":"old","kind":"Static","sources":[{"ArchiveEntry":{"archive":"/x/logs.tar.gz","inner":"logs/a.log"}}]}],"tabs":[]}"#).unwrap();
        assert_eq!(f.spaces[0].sources, vec![old]);
    }

    #[test]
    fn an_old_archive_entry_whose_archive_is_gone_opens_as_a_path_that_is_not_there() {
        let gone = std::env::temp_dir().join(format!("log_nsh_saved_gone_{}", std::process::id())).join("logs.tar.gz");
        let old = SourceSpec::ArchiveEntry { archive: gone, inner: "logs/a.log".into() };
        // The old display path, so the file reads as Missing (with Locate…).
        let at = old.open_path().expect("a path");
        assert_eq!(at, PathBuf::from(old.label()));
        assert!(!at.exists());
        // Locate… then makes it a local file.
        let mut e = SpaceEntry::new(1, "old".into(), SpaceKind::Static, ViewState::default());
        e.sources = vec![old];
        e.names = vec!["a.log".into()];
        assert!(e.locate(0, Path::new("/tmp/a.log")));
        assert_eq!(e.sources, vec![SourceSpec::Local("/tmp/a.log".into())]);
    }

    #[test]
    fn a_live_glob_saved_before_its_files_were_kept_reads_as_not_knowing_them() {
        let old: SourceSpec = serde_json::from_str(r#"{"LiveGlob":{"device":"prod-2","dir":"/var/log/api/","pattern":"*.log","stopped":true}}"#).unwrap();
        assert_eq!(old, SourceSpec::LiveGlob { device: "prod-2".into(), dir: "/var/log/api/".into(), pattern: "*.log".into(), stopped: true, files: None });
        let had = SourceSpec::LiveGlob { device: "prod-2".into(), dir: "/var/log/api/".into(), pattern: "*.log".into(), stopped: true, files: Some(vec!["/var/log/api/app.log".into()]) };
        assert!(had.same_as(&old) && old.same_as(&had) && had.is_glob("prod-2", "/var/log/api/", "*.log"));
        assert!(!had.is_glob("prod-2", "/var/log/api/", "app-*.log"));
    }

    #[test]
    fn a_browser_tab_saved_without_its_latest_url_finds_its_tab_by_the_first() {
        let old: SourceSpec = serde_json::from_str(r#"{"BrowserTab":{"device":"chrome-dev","url":"http://localhost:3000/cart"}}"#).unwrap();
        assert_eq!(old, SourceSpec::BrowserTab { device: "chrome-dev".into(), url: "http://localhost:3000/cart".into(), last_url: String::new() });
        assert_eq!(old.latest_url(), Some("http://localhost:3000/cart"));
        let moved = SourceSpec::BrowserTab { device: "chrome-dev".into(), url: "http://localhost:3000/cart".into(), last_url: "http://localhost:3000/checkout".into() };
        assert_eq!(moved.latest_url(), Some("http://localhost:3000/checkout"));
        assert_eq!(SourceSpec::UrlPattern { device: "d".into(), pattern: "*".into() }.latest_url(), None);
    }

    #[test]
    fn a_browser_source_is_named_by_its_device_and_host_path() {
        let tab = SourceSpec::BrowserTab { device: "chrome-dev".into(), url: "https://localhost:3000/cart?x=1#top".into(), last_url: "https://localhost:3000/checkout".into() };
        // Named by the URL it was followed at, not the latest one.
        assert_eq!(tab.label(), "chrome-dev › localhost:3000/cart");
        let pat = SourceSpec::UrlPattern { device: "chrome-dev".into(), pattern: "http://localhost:3000/*".into() };
        assert_eq!(pat.label(), "chrome-dev › localhost:3000/*");
        for s in [&tab, &pat] {
            assert!(s.is_browser() && s.reads_while_open() && s.local_path().is_none() && s.device() == Some("chrome-dev"));
        }
        let cmd = SourceSpec::RemoteCommand { device: "prod-2".into(), command: "tail -f x".into() };
        assert!(!cmd.is_browser() && cmd.reads_while_open());
        let file = SourceSpec::RemoteFile { device: "prod-2".into(), path: "/x".into(), starting_time: None };
        assert!(!file.reads_while_open());
    }

    #[test]
    fn search_and_focus_tabs_are_not_written() {
        let mut tab = FTab::new(2);
        tab.find = "user=42".into();
        tab.find_filter = true;
        let v = ViewState { query: "timeout".into(), regex: true, focus_tabs: vec![FTab::new(1), tab], focus_active: 1, time_from: "-15m".into(), ..ViewState::default() };
        let json = serde_json::to_string(&v).unwrap();
        assert!(!json.contains("timeout") && !json.contains("user=42") && !json.contains("focus_"), "{json}");
        let back: ViewState = serde_json::from_str(&json).unwrap();
        assert_eq!((back.query.as_str(), back.regex, back.time_from.as_str()), ("", false, "-15m"));
        assert!(back.focus_tabs.len() <= 1 && back.focus_tabs.iter().all(|t| t.find.is_empty() && !t.find_filter), "{:?}", back.focus_tabs);
        // An older file's Search and Focus Tabs are passed over.
        let old: ViewState = serde_json::from_str(r#"{"query":"timeout","regex":true,"focus_tabs":[{"number":2,"query":"x","regex":false,"find":"y","find_regex":false,"find_filter":true,"pen":true}],"focus_active":0,"time_from":"-1h"}"#).unwrap();
        assert_eq!((old.query.as_str(), old.time_from.as_str()), ("", "-1h"));
        assert!(old.focus_tabs.iter().all(|t| t.find.is_empty()));
    }

    #[test]
    fn a_closed_tab_forgets_its_search_and_focus_tabs_and_keeps_its_filter() {
        let mut e = SpaceEntry::new(1, "a".into(), SpaceKind::Static, ViewState { query: "x".into(), focus_tabs: vec![FTab::new(1), FTab::new(2)], time_from: "-15m".into(), ..ViewState::default() });
        e.keep_view(Some(0), ViewState { query: "y".into(), ..ViewState::default() });
        e.forget_session(None);
        assert_eq!((e.view.query.as_str(), e.view.focus_tabs.len(), e.view.time_from.as_str()), ("", 0, "-15m"));
        // A File View's tab is its own.
        assert_eq!(e.view_of(Some(0)).query, "y");
        e.forget_session(Some(0));
        assert_eq!(e.view_of(Some(0)).query, "");
    }

    #[test]
    fn a_space_entry_round_trips_without_its_lines() {
        let mut e = SpaceEntry::new(7, "payments".into(), SpaceKind::Static, ViewState { time_to: "10:00".into(), ..ViewState::default() });
        e.sources = vec![SourceSpec::Local("/x/api.log".into()), SourceSpec::Local("/x/db.log".into())];
        e.names = vec!["api.log".into(), "db.log".into()];
        e.part_views.insert(1, ViewState { time_from: "-15m".into(), ..ViewState::default() });
        e.bookmarks = vec![Saved { list: 1, note: "n".into(), paths: vec!["/x/api.log".into()], lines: vec![(0, 3)], by: None }];
        round_trip(&e);
        round_trip(&TabRef { pinned: true, ..TabRef::user(7, Some(1)) });
        round_trip(&TabRef { watch: true, ..TabRef::user(7, None) });
        // Its own Log Format (ADR-0022) is kept.
        e.format = Some(log_core::log_format::FormatChoice::Format("fmt-1".into()));
        round_trip(&e);
        // Fields added later read as their defaults.
        let old: SpaceEntry = serde_json::from_str(r#"{"id":1,"name":"a","kind":"Live","sources":[]}"#).unwrap();
        assert_eq!(old.view, ViewState::default());
        assert_eq!(old.format, None);
        assert_eq!(old.kind, SpaceKind::Live);
    }

    #[test]
    fn columns_count_what_is_hidden_and_read_old_files() {
        let c = Cols { off: vec!["level".into()], ..Cols::starting(false) };
        let auto = crate::formats::fields_of(None);
        // SOURCE counts only in a Log Space of several files.
        assert_eq!(c.hidden(&auto, false), 1);
        assert_eq!(c.hidden(&auto, true), 2);
        assert_eq!(Cols::starting(true).hidden(&auto, true), 0);
        // A file written when MESSAGE had a switch: the switch is dropped, MESSAGE shows.
        let old: ViewState = serde_json::from_str(r#"{"cols":{"source":true,"level":true,"module":false,"message":false}}"#).unwrap();
        assert_eq!(old.cols, Cols { off: vec!["module".into()], ..Cols::starting(true) });
        round_trip(&ViewState { cols: Cols { source: false, source_own: true, ..Cols::starting(true) }, det_cols: vec!["region".into()], ..ViewState::default() });
    }

    #[test]
    fn the_agent_that_made_a_space_is_kept_and_old_files_read_as_the_user() {
        let mut e = SpaceEntry::new(5, "agent".into(), SpaceKind::Static, ViewState::default());
        e.made_by = Some("Claude Code".into());
        round_trip(&e);
        assert!(!serde_json::to_string(&SpaceEntry::new(6, "mine".into(), SpaceKind::Static, ViewState::default())).unwrap().contains("made_by"));
        let old: SpaceEntry = serde_json::from_str(r#"{"id":1,"name":"a","kind":"Static","sources":[]}"#).unwrap();
        assert_eq!(old.made_by, None);
    }

    #[test]
    fn a_file_view_starts_from_its_spaces_view() {
        let mut e = SpaceEntry::new(1, "a".into(), SpaceKind::Static, ViewState { query: "x".into(), ..ViewState::default() });
        assert_eq!(e.view_of(Some(0)).query, "x");
        e.keep_view(Some(0), ViewState::default());
        assert_eq!(e.view_of(Some(0)).query, "");
        assert_eq!(e.view_of(None).query, "x");
    }

    #[test]
    fn spaces_json_has_version_spaces_tabs_and_active_and_no_lines() {
        let mut e = SpaceEntry::new(3, "auth".into(), SpaceKind::Static, ViewState::default());
        e.sources = vec![SourceSpec::Local("/x/auth.log".into())];
        e.names = vec!["auth.log".into()];
        let f = SpacesFile { version: SPACES_VERSION, spaces: vec![e], tabs: vec![TabRef::user(3, None)], active: Some(0), rules: Vec::new() };
        let v: serde_json::Value = serde_json::from_str(&f.to_json()).unwrap();
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["active", "rules", "spaces", "tabs", "version"]);
        assert_eq!(v["version"], 1);
        assert_eq!(v["active"], 0);
        assert_eq!(v["tabs"][0]["space"], 3);
        let space = v["spaces"][0].as_object().unwrap();
        assert!(!space.contains_key("loaded"), "{space:?}");
        assert_eq!(space["sources"][0]["Local"], "/x/auth.log");
        assert_eq!(SpacesFile::from_json(&f.to_json()).unwrap(), f);
    }

    #[test]
    fn highlight_rules_are_the_projects_and_older_files_move_theirs_there() {
        use crate::filter_hl::{RuleKind, rule_colors};
        let colors = rule_colors();
        let rule = |id: u64, text: &str, color: u32| Rule { id, kind: RuleKind::Expr(text.into()), text: text.into(), color, on: true };
        // Kept once, for the Project, in their order; no view writes any.
        let f = SpacesFile { rules: vec![rule(2, "timeout", colors[1]), rule(1, "payment", colors[0])], ..SpacesFile::empty() };
        let back = SpacesFile::from_json(&f.to_json()).unwrap();
        assert_eq!(back.rules, f.rules);
        let v: serde_json::Value = serde_json::to_value(&ViewState::default()).unwrap();
        assert!(serde_json::to_value(&ViewState { rules: vec![rule(9, "x", colors[0])], ..ViewState::default() }).unwrap().get("rules").is_none());
        assert!(v.get("rules").is_none(), "{v}");
        // An older file: each view's rules move to the Project, one of each condition, numbered anew.
        let old = r#"{"version":1,"tabs":[],"spaces":[
            {"id":1,"name":"a","kind":"Static","sources":[],"view":{"rules":[{"id":1,"kind":{"Expr":"timeout"},"text":"timeout","color":16763274,"on":true}]},
             "part_views":{"0":{"rules":[{"id":1,"kind":{"Expr":"timeout"},"text":"timeout","color":16763274,"on":true}]}}},
            {"id":2,"name":"b","kind":"Static","sources":[],"view":{"rules":[{"id":1,"kind":{"Expr":"payment"},"text":"payment","color":12441032,"on":false}]}}]}"#;
        let f = SpacesFile::from_json(old).unwrap();
        assert_eq!(f.rules.iter().map(|r| (r.id, r.text.as_str(), r.on)).collect::<Vec<_>>(), [(1, "timeout", true), (2, "payment", false)]);
        assert!(f.spaces.iter().all(|e| e.view.rules.is_empty() && e.part_views.values().all(|v| v.rules.is_empty())));
    }

    #[test]
    fn tabs_of_missing_spaces_and_a_shown_tab_past_the_end_are_dropped() {
        let f = SpacesFile::from_json(r#"{"version":1,"spaces":[{"id":1,"name":"a","kind":"Static","sources":[]}],"tabs":[{"space":9,"part":null},{"space":1,"part":null}],"active":4}"#).unwrap();
        assert_eq!(f.tabs, vec![TabRef::user(1, None)]);
        assert_eq!(f.active, None);
        assert!(SpacesFile::from_json("{not json").is_err());
    }

    #[test]
    fn a_users_tab_is_written_as_before_and_an_agent_tab_never_reads_back() {
        // The user's tab writes no `view` or `group`: `spaces.json` is as it was.
        let v = serde_json::to_value(TabRef::user(3, Some(1))).unwrap();
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["part", "pinned", "space"]);
        // An Agent Tab in a file (written by hand) is dropped when read.
        let f = SpacesFile::from_json(r#"{"version":1,"spaces":[{"id":1,"name":"a","kind":"Static","sources":[]}],"tabs":[{"space":1,"part":null},{"space":1,"part":null,"view":4,"group":2}],"active":0}"#).unwrap();
        assert_eq!(f.tabs, vec![TabRef::user(1, None)]);
    }

    #[test]
    fn a_saved_view_mode_of_parsed_or_raw_still_loads_as_parsed() {
        // spaces.json written before the Raw View was dropped: "mode" was "Parsed" or "Raw".
        let old = r#"{"version":1,"spaces":[{"id":1,"name":"a","kind":"Static","sources":[],"view":{"mode":"Parsed","time_from":"-1h"}},{"id":2,"name":"b","kind":"Live","sources":[],"view":{"mode":"Raw"},"part_views":{"0":{"mode":"Raw"}}}],"tabs":[{"space":1,"part":null},{"space":2,"part":null}],"active":1}"#;
        let f = SpacesFile::from_json(old).unwrap();
        assert_eq!(f.spaces.len(), 2);
        assert_eq!(f.spaces[0].view.mode, ViewMode::Parsed);
        assert_eq!(f.spaces[0].view.time_from, "-1h");
        assert_eq!(f.spaces[1].view.mode, ViewMode::Parsed);
        assert_eq!(f.spaces[1].part_views[&0].mode, ViewMode::Parsed);
        assert_eq!(f.active, Some(1));
        // Written back as Parsed.
        let v: serde_json::Value = serde_json::from_str(&f.to_json()).unwrap();
        assert_eq!(v["spaces"][1]["view"]["mode"], "Parsed");
    }
}
