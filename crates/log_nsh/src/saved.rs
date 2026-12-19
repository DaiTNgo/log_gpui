//! Log Spaces apart from tabs: what a Log Space is when no tab shows it.
//!
//! A [`SpaceEntry`] is a Log Space in the sidebar: its name, its kind, how
//! each of its files is read again ([`SourceSpec`]), and what its view was
//! ([`ViewState`]: Search Expression, Filter, Focus Tabs, columns). The
//! Highlight Rules are the Log Space's own ([`SpaceEntry::highlights`]: the
//! Highlight Template it follows, or a list of its own); `spaces.json`
//! version 1 kept one list for the Project ([`SpacesFile::rules`], read
//! only, moved by [`SpacesFile::migrate_highlights`]). Its lines are read (`loaded`) only while a tab shows it. A
//! [`TabRef`] is a tab: a Log Space, or one of its files shown alone (a File
//! View). `Ws::spaces` holds the entries in sidebar order, `Ws::tabs` the
//! tabs in tab order.
//!
//! Everything here but `loaded` is what `spaces.json` keeps across restarts
//! ([`SpacesFile`]); [`schedule_save`] is called on every change to it and
//! writes it, gathered, half a second later; [`install`] reads it at start.

use crate::filter_hl::Rule;
use crate::focus_pane::FTab;
use crate::hl_template::{FormatKey, HlRule, Source, SpaceHighlights, same_list};
use crate::hl_template_store::HighlightTemplateStore;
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
    /// The Logcat of an ADB Device (openspec adb-logcat): its buffers (empty:
    /// main, system, crash) and apps (empty: every app). A file written when
    /// a Logcat had one app has `package` (a string, maybe empty): it reads
    /// as a list of that one.
    Logcat {
        device: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        buffers: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty", alias = "package", deserialize_with = "one_or_many")]
        packages: Vec<String>,
        /// The Advanced options (openspec logcat-advanced); an older file has
        /// none, and all defaults write nothing.
        #[serde(default, skip_serializing_if = "log_core::adb::advanced::LogcatAdvanced::is_default")]
        advanced: log_core::adb::advanced::LogcatAdvanced,
    },
    /// The Log Terminal of a Terminal Log Space (openspec terminal-log-space):
    /// one per Log Space. `pins`: the command lines pinned as chips (kept
    /// across restarts, the user saved them on purpose); `folder`: where its
    /// shell was last, which its next start begins in. Nothing typed is kept.
    Terminal {
        #[serde(default, skip_serializing_if = "log_core::terminal::Pins::is_empty")]
        pins: log_core::terminal::Pins,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
    },
}

/// A list of strings, or one string (the older `package`: empty is none).
fn one_or_many<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match OneOrMany::deserialize(d)? {
        OneOrMany::One(p) => Some(p.trim().to_string()).filter(|p| !p.is_empty()).into_iter().collect(),
        OneOrMany::Many(v) => v,
    })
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
            SourceSpec::ArchiveEntry { .. } | SourceSpec::RemoteFile { .. } | SourceSpec::RemoteCommand { .. } | SourceSpec::LiveGlob { .. } | SourceSpec::BrowserTab { .. } | SourceSpec::UrlPattern { .. } | SourceSpec::Logcat { .. } | SourceSpec::Terminal { .. } => None,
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
        matches!(self, SourceSpec::RemoteCommand { .. } | SourceSpec::Logcat { .. }) || self.is_browser()
    }

    /// The names ([`crate::live::held::LiveFile::format_key`]) of the files of
    /// a Live Log Space it follows, which Source File's Log Formats are kept
    /// by. A Live Glob not kept yet ([`SourceSpec::LiveGlob`] `files`) has none known.
    pub fn format_keys(&self) -> Vec<String> {
        match self {
            SourceSpec::RemoteFile { path, .. } => vec![crate::live::held::key_of_path(path)],
            SourceSpec::RemoteCommand { command, .. } => vec![crate::live::command_name(command)],
            SourceSpec::Logcat { .. } => vec![crate::live::held::LOGCAT_KEY.to_string()],
            SourceSpec::Terminal { .. } => vec![crate::live::held::TERMINAL_KEY.to_string()],
            SourceSpec::BrowserTab { .. } | SourceSpec::UrlPattern { .. } => vec![crate::live::held::BROWSER_KEY.to_string()],
            SourceSpec::LiveGlob { files, .. } => files.iter().flatten().map(|p| crate::live::held::key_of_path(p)).collect(),
            SourceSpec::Local(p) | SourceSpec::RemoteCopy { data_path: p, .. } => vec![crate::live::held::key_of_path(&p.to_string_lossy())],
            SourceSpec::ArchiveEntry { inner, .. } => vec![crate::live::held::key_of_path(inner)],
        }
    }

    /// The Device it is read on (None: a file on this computer, or an Archive Entry).
    pub fn device(&self) -> Option<&str> {
        match self {
            SourceSpec::Local(_) | SourceSpec::ArchiveEntry { .. } | SourceSpec::Terminal { .. } => None,
            SourceSpec::RemoteCopy { device, .. }
            | SourceSpec::RemoteFile { device, .. }
            | SourceSpec::RemoteCommand { device, .. }
            | SourceSpec::LiveGlob { device, .. }
            | SourceSpec::BrowserTab { device, .. }
            | SourceSpec::UrlPattern { device, .. }
            | SourceSpec::Logcat { device, .. } => Some(device),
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
            // One Log Terminal per Log Space, whatever it kept.
            (SourceSpec::Terminal { .. }, SourceSpec::Terminal { .. }) => true,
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
            SourceSpec::Logcat { device, buffers, packages, advanced } => crate::device::LogcatSpec { buffers: buffers.clone(), packages: packages.clone(), advanced: advanced.clone() }.name(device),
            SourceSpec::Terminal { .. } => "Terminal".to_string(),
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
/// columns (not the Highlight Rules: they are the Log Space's, [`SpaceEntry::highlights`]). Not the place in the view or the line selected.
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
    /// The Filter and the Time Range live for the app's run only (spec
    /// `log-filter`): read from an older file but dropped when it is loaded
    /// ([`ViewState::drop_filter`]), never written. The columns are kept.
    #[serde(skip_serializing)]
    pub filter: FilterState,
    #[serde(skip_serializing)]
    pub time_from: String,
    #[serde(skip_serializing)]
    pub time_to: String,
    pub filter_columns: Vec<String>,
    /// The Highlight Rules a view had before they were the Project's (file
    /// version 0): read from an older file to move them into [`SpacesFile::rules`]
    /// and from there into each Log Space, never written.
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

    /// Lets go of the Filter and the Time Range (what an older file held):
    /// they are not kept across a start of the app. The Filter's columns stay.
    pub fn drop_filter(&mut self) {
        self.filter = FilterState::default();
        self.time_from.clear();
        self.time_to.clear();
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

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// How the files of a Log Space are sorted ("Sort files by" in its menu).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileSort {
    /// As they were added to the Log Space.
    Added,
    /// By name, case ignored.
    Name,
    /// An order the user made by dragging.
    Custom,
}

/// `order` when it holds each place `0..n` once, else the places as added.
pub fn listed_order(order: &[usize], n: usize) -> Vec<usize> {
    let mut seen = vec![false; n];
    let valid = order.len() == n
        && order.iter().all(|&i| {
            let fresh = i < n && !seen[i];
            if fresh {
                seen[i] = true;
            }
            fresh
        });
    if valid { order.to_vec() } else { (0..n).collect() }
}

/// The places of `names` sorted by name, case ignored, ties as added.
pub fn name_order(names: &[String]) -> Vec<usize> {
    let mut v: Vec<usize> = (0..names.len()).collect();
    v.sort_by(|&a, &b| names[a].to_lowercase().cmp(&names[b].to_lowercase()).then(a.cmp(&b)));
    v
}

/// `order` cut into the blocks the sidebar drags: each file alone, but the
/// files of a Rotation Chain (`chains`, each oldest first) together as one
/// block, at the place of the chain's first file in `order`, in chain order.
pub fn file_blocks(order: &[usize], chains: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let chains: Vec<&Vec<usize>> = chains.iter().filter(|c| c.len() > 1).collect();
    let mut done = vec![false; chains.len()];
    let mut out = Vec::new();
    for &f in order {
        match chains.iter().position(|c| c.contains(&f)) {
            Some(k) => {
                if !done[k] {
                    done[k] = true;
                    out.push(chains[k].clone());
                }
            }
            None => out.push(vec![f]),
        }
    }
    out
}

/// Whether dragging the block of file `file` onto the block of file `over`
/// puts it below that block (`true`: it comes from above), above it
/// (`false`), or nowhere (None: the same block, or a file not listed).
pub fn block_drop_below(blocks: &[Vec<usize>], file: usize, over: usize) -> Option<bool> {
    let from = blocks.iter().position(|b| b.contains(&file))?;
    let to = blocks.iter().position(|b| b.contains(&over))?;
    (from != to).then_some(from < to)
}

/// The block of file `file` takes the place of the block of file `over`
/// (see [`block_drop_below`]). `false` when nothing moved.
pub fn move_block(blocks: &mut Vec<Vec<usize>>, file: usize, over: usize) -> bool {
    let (Some(from), Some(to)) = (blocks.iter().position(|b| b.contains(&file)), blocks.iter().position(|b| b.contains(&over))) else { return false };
    if from == to {
        return false;
    }
    let b = blocks.remove(from);
    blocks.insert(to, b);
    true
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
    /// Its Highlight Rules: the Highlight Template it follows, or a list of
    /// its own, with the switches of its rules (openspec
    /// `per-space-highlight-templates`). Kept across restarts. Every File
    /// View and Source File Shown Alone uses this one. A file saved before
    /// has none: the default is an empty list of its own (version 1 files
    /// are given the Project's list by [`SpacesFile::migrate_highlights`]).
    #[serde(default)]
    pub highlights: SpaceHighlights,
    /// Its Bookmarks, by the files and lines they mark.
    #[serde(default)]
    pub bookmarks: Vec<Saved>,
    /// Its own Log Format, which reads every file while it has two files or
    /// more (ADR-0022). None: not set yet (the first file's is taken).
    #[serde(default)]
    pub format: Option<log_core::log_format::FormatChoice>,
    /// Each Source File's own Log Format in this Log Space (ADR-0029), by the
    /// file's place in `sources` like `part_views`: what the file reads with
    /// when Shown Alone (a Static Log Space; a Live one keeps
    /// `live_file_formats`). Never used while the whole Log Space shows.
    /// A file with no entry reads with its File's Own Log Format.
    #[serde(default)]
    pub file_formats: BTreeMap<usize, log_core::log_format::FormatChoice>,
    /// The same for a Live Log Space, by the file's `format_key()` (its name):
    /// its sources are not its files one for one (a Live Glob brings many).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub live_file_formats: BTreeMap<String, log_core::log_format::FormatChoice>,
    /// Whether the Source File's Log Formats above are in force: false in a
    /// file saved before they existed, which tells a Log Space from then
    /// (its files are given the Log Space's Log Format, see
    /// [`SpaceEntry::upgrade_file_formats`]) from a new one whose maps are
    /// empty on purpose. [`SpaceEntry::new`] writes true.
    #[serde(default)]
    pub file_formats_kept: bool,
    /// The agent that made it (the sidebar marks its row); None: the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_by: Option<String>,
    /// A Live Log Space's Clock Offset of each place, in milliseconds, by the
    /// Device's name (`os_words::LOCAL_DEVICE` for the files on this
    /// computer). Set by the user; a place with no entry has 0. Saved with
    /// the Log Space, not with a Device: the same Device can need another
    /// offset in another space. A file saved before they existed has none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub clock_offsets: BTreeMap<String, i64>,
    /// "Giờ như trong file" is on: rows show and sort by the time in the
    /// file, and `clock_offsets` stays as set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub raw_time: bool,
    /// Its Row Order (openspec `row-order`). None: the default of its kind,
    /// Received for a Live Log Space and Auto for a Static one; see
    /// [`SpaceEntry::row_order`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_order: Option<log_core::row_order::RowOrder>,
    /// Which way the numbers of a Rotation Chain count in this Log Space.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation_numbering: log_core::row_order::RotationNumbering,
    /// The Start Keyword last used on it in Compare (and its Regex Switch),
    /// filled in the next time (`compare-runs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare_start: Option<StartKeyword>,
    /// A Terminal Log Space the user renamed: the app never gives it the name
    /// of a command again (openspec `terminal-log-space`, D18).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub name_by_hand: bool,
    /// Its lines, while a tab shows it.
    #[serde(skip)]
    pub loaded: Option<Arc<Space>>,
}

/// A Start Keyword as typed, with the Regex Switch it was typed with.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct StartKeyword {
    pub text: String,
    #[serde(default)]
    pub regex: bool,
}

/// One side of a Compare tab: a Log Space cut into Runs by a Start Keyword,
/// and the Run chosen (its place in the list, from 0).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct CompareSide {
    pub space: u64,
    pub keyword: StartKeyword,
    pub run: usize,
}

/// A Compare tab as kept: the two sides.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct CompareSpec {
    pub id: u64,
    pub left: CompareSide,
    pub right: CompareSide,
}

impl CompareSpec {
    /// Whether it uses the Log Space `space`.
    pub fn uses(&self, space: u64) -> bool {
        self.left.space == space || self.right.space == space
    }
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
            && self.highlights == o.highlights
            && self.bookmarks == o.bookmarks
            && self.format == o.format
            && self.file_formats == o.file_formats
            && self.live_file_formats == o.live_file_formats
            && self.file_formats_kept == o.file_formats_kept
            && self.made_by == o.made_by
            && self.clock_offsets == o.clock_offsets
            && self.raw_time == o.raw_time
            && self.row_order == o.row_order
            && self.rotation_numbering == o.rotation_numbering
            && self.compare_start == o.compare_start
            && self.name_by_hand == o.name_by_hand
    }
}

impl std::fmt::Debug for SpaceEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpaceEntry").field("id", &self.id).field("name", &self.name).field("kind", &self.kind).field("sources", &self.sources).field("loaded", &self.loaded.is_some()).finish()
    }
}

impl SpaceEntry {
    pub fn new(id: u64, name: String, kind: SpaceKind, view: ViewState) -> Self {
        SpaceEntry { id, name, kind, sources: Vec::new(), names: Vec::new(), file_order: Vec::new(), view, part_views: BTreeMap::new(), highlights: SpaceHighlights::default(), bookmarks: Vec::new(), format: None, file_formats: BTreeMap::new(), live_file_formats: BTreeMap::new(), file_formats_kept: true, made_by: None, clock_offsets: BTreeMap::new(), raw_time: false, row_order: None, rotation_numbering: Default::default(), compare_start: None, name_by_hand: false, loaded: None }
    }

    /// The Row Order in force: the one chosen, or the default of its kind
    /// when it is not valid for it.
    pub fn row_order(&self) -> log_core::row_order::RowOrder {
        let live = self.kind == SpaceKind::Live;
        match self.row_order {
            Some(o) if o.allowed(live) => o,
            _ => log_core::row_order::RowOrder::default_for(live),
        }
    }

    /// The order the files are listed in, as places in `sources`, for a Log
    /// Space of `n` files: the custom order when it holds exactly those
    /// places, else the order they were added in.
    pub fn listed_files(&self, n: usize) -> Vec<usize> {
        listed_order(&self.file_order, n)
    }

    /// What "Sort files by" shows: Added (as added), Name, or Custom (a
    /// dragged order that is neither).
    pub fn file_sort(&self) -> FileSort {
        let n = self.names.len();
        let order = listed_order(&self.file_order, n);
        if order.iter().copied().eq(0..n) {
            FileSort::Added
        } else if order == name_order(&self.names) {
            FileSort::Name
        } else {
            FileSort::Custom
        }
    }

    /// The files of `names` (their places) as the sidebar drags them: a
    /// Rotation Chain is one block, in the listed order of the files.
    pub fn file_blocks(&self, names: &[&str]) -> Vec<Vec<usize>> {
        let chains = log_core::rotation_name::rotation_chains(names, self.rotation_numbering);
        file_blocks(&listed_order(&self.file_order, names.len()), &chains)
    }

    /// File `j` leaves the Log Space: its name, source, File View and Source
    /// File's Log Format go, and those of the files after it move up one
    /// place (the places in `sources` they are kept by).
    pub fn drop_file(&mut self, j: usize) {
        if j < self.names.len() {
            self.names.remove(j);
        }
        if j < self.sources.len() {
            self.sources.remove(j);
        }
        shift_down(&mut self.part_views, j);
        shift_down(&mut self.file_formats, j);
    }

    /// Source File's Log Formats of a Log Space saved before they existed:
    /// from two files on, every file is given the Log Space's Log Format
    /// (`format`), so a file Shown Alone reads as it did (ADR-0029). A Static
    /// Log Space gets every place of `sources`; a Live one every file it
    /// follows, by name ([`SourceSpec::format_keys`]; a Live Glob not kept
    /// yet brings none). With one file, or none, nothing is given. Done once:
    /// `file_formats_kept` is set, and a Log Space made now has it from the start.
    ///
    /// `format` None means the Log Space was never read since it had two
    /// files, and it reads with the first file's own Log Format (see
    /// `log_core::log_format::space_format`), which only a read finds
    /// (a File's Own Log Format is chosen by path, a glob by name). So the
    /// upgrade waits for it: [`Self::read_from`] runs it again once `format`
    /// is set, and nothing is given before, so nothing is lost. Until then
    /// Shown Alone reads as the Log Space does, which is what it did.
    ///
    /// Returns whether the entry changed.
    pub fn upgrade_file_formats(&mut self) -> bool {
        if self.file_formats_kept {
            return false;
        }
        let keys: Vec<String> = match self.kind {
            SpaceKind::Static => Vec::new(),
            SpaceKind::Live => self.sources.iter().flat_map(SourceSpec::format_keys).collect(),
        };
        let files = if self.kind == SpaceKind::Live { keys.len() } else { self.sources.len() };
        if files >= 2 {
            let Some(choice) = self.format.clone() else { return false };
            match self.kind {
                SpaceKind::Static => self.file_formats = (0..self.sources.len()).map(|i| (i, choice.clone())).collect(),
                SpaceKind::Live => self.live_file_formats = keys.into_iter().map(|k| (k, choice.clone())).collect(),
            }
        }
        self.file_formats_kept = true;
        true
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
        // A Log Space from an older version that had no Log Format yet has one now.
        self.upgrade_file_formats();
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

    /// Lets go of the Filter and Time Range of the Log Space's view and of
    /// every File View: what a file read from disk is given (spec `log-filter`).
    pub fn drop_filters(&mut self) {
        self.view.drop_filter();
        for v in self.part_views.values_mut() {
            v.drop_filter();
        }
    }

    /// The tab of the Log Space (`part` None) or of a File View of it closed:
    /// its Search and Focus Tabs are let go (spec `focus-group`). Its Filter
    /// and Time Range stay while the app runs: the entry stays in the window's
    /// Log Spaces.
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

/// File `j` of a Log Space is gone: its entry in `m` (kept by the file's
/// place) goes, and the places after it move up one.
fn shift_down<V>(m: &mut BTreeMap<usize, V>, j: usize) {
    m.remove(&j);
    *m = std::mem::take(m).into_iter().map(|(k, v)| (if k > j { k - 1 } else { k }, v)).collect();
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
/// in tab order, and the tab shown (its place in `tabs`). Each Log Space
/// keeps its own Highlight Rules ([`SpaceEntry::highlights`]).
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SpacesFile {
    pub version: u32,
    pub spaces: Vec<SpaceEntry>,
    pub tabs: Vec<TabRef>,
    #[serde(default)]
    pub active: Option<usize>,
    /// The Compare tabs open (`compare-runs`): they have no row on the sidebar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compares: Vec<CompareSpec>,
    /// What a version 1 file held: the Project's Highlight Rules, one list
    /// for every Log Space. Read to be moved ([`SpacesFile::migrate_highlights`],
    /// which leaves this empty), never written.
    #[serde(default, skip_serializing)]
    pub rules: Vec<Rule>,
}

/// The version `spaces.json` is written with (2: Highlight Rules per Log
/// Space; 1 had one list for the Project).
pub const SPACES_VERSION: u32 = 2;

/// The name of the Highlight Template that takes the Project's list when no
/// Log Space is left to take it.
const MIGRATED_TEMPLATE_NAME: &str = "Project";

/// How long changes are gathered before `spaces.json` is written.
const SAVE_AFTER: std::time::Duration = std::time::Duration::from_millis(500);

pub fn spaces_file() -> PathBuf {
    crate::picker::config_dir().join("spaces.json")
}

impl SpacesFile {
    pub fn empty() -> Self {
        SpacesFile { version: SPACES_VERSION, spaces: Vec::new(), tabs: Vec::new(), active: None, compares: Vec::new(), rules: Vec::new() }
    }

    /// The biggest Highlight Rule id any Log Space holds in a list of its own
    /// (0: none): new rule ids must be above it
    /// ([`HighlightTemplateStore::reserve_rule_ids_above`]).
    pub fn max_rule_id(&self) -> u64 {
        self.spaces
            .iter()
            .filter_map(|e| match &e.highlights.source {
                Source::Own { rules, .. } => rules.iter().map(|r| r.id).max(),
                Source::Following { .. } => None,
            })
            .max()
            .unwrap_or(0)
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
        SpacesFile { version: SPACES_VERSION, spaces, tabs, active, compares: w.cmp.specs.get_untracked(), rules: Vec::new() }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Reads `s` with the Highlight Template library of the process
    /// ([`crate::hl_template_store::update`]): a version 1 file's Highlight
    /// Rules move to its Log Spaces ([`SpacesFile::migrate_highlights`]),
    /// and new rule ids are kept above every id read.
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        crate::hl_template_store::update(|store| Self::from_json_in(s, store))
    }

    /// [`SpacesFile::from_json`] with the library `store` (tests give one of their own).
    pub fn from_json_in(s: &str, store: &mut HighlightTemplateStore) -> Result<Self, serde_json::Error> {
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
        // Filter and Time Range are for the app's run only: an older file's are dropped.
        for e in &mut f.spaces {
            e.drop_filters();
        }
        f.take_view_rules();
        // A Log Space saved before Source File's Log Formats: its files are given the Log Space's (once).
        let mut upgraded = false;
        for e in &mut f.spaces {
            upgraded |= e.upgrade_file_formats();
        }
        // A file from before Highlight Rules were the Log Space's: written again as version 2.
        upgraded |= f.migrate_highlights(store);
        // New rule ids (a rule added in a Log Space) never meet one a Log Space holds.
        store.reserve_rule_ids_above(f.max_rule_id());
        if upgraded {
            UPGRADED.with(|u| u.set(true));
        }
        Ok(f)
    }

    /// A file of version 1 (or older) kept one list of Highlight Rules for
    /// the Project, now in `rules` (after [`SpacesFile::take_view_rules`]):
    /// every Log Space is given its own copy of it (`Own`, no Template, in
    /// order, the rules with `on = false` in `off`, colors as hue indexes,
    /// ids kept). With no Log Space to take it, the list becomes the
    /// Highlight Template "Project" under Auto-detect, the ★ of Auto-detect
    /// when it has none (a Template has no on/off: `off` is not kept). Then
    /// `rules` is empty and `version` is [`SPACES_VERSION`], so it runs once:
    /// the file is written as version 2, which has no `rules`. Whether the file changed.
    pub fn migrate_highlights(&mut self, store: &mut HighlightTemplateStore) -> bool {
        let rules = std::mem::take(&mut self.rules);
        if self.version >= SPACES_VERSION {
            return !rules.is_empty();
        }
        self.version = SPACES_VERSION;
        if rules.is_empty() {
            return true;
        }
        if self.spaces.is_empty() {
            let key = FormatKey::AutoDetect;
            let list: Vec<HlRule> = rules.iter().map(HlRule::from_rule).collect();
            // A migration cut short (the file not written) that runs again does not make the Template twice.
            let made = store.templates(&key).iter().any(|t| t.name == MIGRATED_TEMPLATE_NAME && same_list(&t.rules, &list));
            if !made {
                let name = if store.name_is_free(&key, MIGRATED_TEMPLATE_NAME, None) { MIGRATED_TEMPLATE_NAME.to_string() } else { store.suggest_name(&key, MIGRATED_TEMPLATE_NAME) };
                if let Ok(id) = store.create(&key, &name, list) {
                    // The first Template of Auto-detect is the ★ already; one that is not first is ★ only when there is none.
                    if store.default_id(&key).is_none() {
                        store.set_default(id);
                    }
                }
            }
        } else {
            let own = SpaceHighlights::from_legacy(&rules);
            for e in &mut self.spaces {
                e.highlights = own.clone();
            }
        }
        true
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
    /// Set when reading `spaces.json` upgraded a Log Space (its text is not
    /// what the file holds, so it is written again, [`install`]).
    static UPGRADED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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
    // (The Highlight Rules are each Log Space's, in its entry: `w.fh.rules` is worked out when a tab shows.)
    w.spaces.set(f.spaces);
    w.tabs.set(f.tabs);
    // The Compare tabs come back as they were left, each read when shown.
    crate::compare::restore(w, f.compares);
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
    UPGRADED.with(|u| u.set(false));
    let read = read_file();
    let upgraded = UPGRADED.with(|u| u.replace(false));
    // What no saved Log Space reads goes from the app's folders, on a thread
    // of its own; with no list that read, nothing goes.
    // The sweep then brings the Index Cache within its limit; with nothing
    // swept, that is done on its own.
    // Remote Caches of earlier runs go before a tab is read (live-remote-cache 4.3).
    crate::live::sweep_old_runs();
    // A command an earlier run left running (it crashed) is said, with its process id.
    crate::live::terminal::report_leftovers(w);
    match crate::disk_sweep::spaces_of(&read) {
        Some(spaces) => crate::disk_sweep::start(spaces),
        None => crate::index_cache::first_limit_pass(Vec::new()),
    }
    let written = match read {
        Ok(Some(f)) => {
            let text = f.to_json();
            restore(w, f, show_active);
            // Upgraded when read: what the file holds is not this text, so the first save writes it.
            if upgraded { String::new() } else { text }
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
        w.cmp.specs.with(|_| ());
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
        // This run's Remote Caches go with it.
        crate::live::quit_caches();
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
            SourceSpec::Terminal { pins: Default::default(), folder: None },
            SourceSpec::Terminal {
                pins: {
                    let mut p = log_core::terminal::Pins::default();
                    p.pin("docker logs -f api");
                    p
                },
                folder: Some("/Users/me/app".into()),
            },
            SourceSpec::LiveGlob { device: "prod-2".into(), dir: "/var/log/api/".into(), pattern: "*.log".into(), stopped: true, files: None },
            SourceSpec::LiveGlob { device: "prod-2".into(), dir: "/var/log/api/".into(), pattern: "*.log".into(), stopped: true, files: Some(vec!["/var/log/api/app.log".into()]) },
            SourceSpec::LiveGlob { device: "prod-2".into(), dir: "/var/log/api/".into(), pattern: "*.log".into(), stopped: true, files: Some(Vec::new()) },
            SourceSpec::BrowserTab { device: "chrome-dev".into(), url: "http://localhost:3000/cart".into(), last_url: "http://localhost:3000/checkout#pay".into() },
            SourceSpec::UrlPattern { device: "chrome-dev".into(), pattern: "localhost:3000/*".into() },
            SourceSpec::Logcat { device: "pixel-7".into(), buffers: vec!["main".into()], packages: vec!["com.a".into(), "com.b".into()], advanced: Default::default() },
            SourceSpec::Logcat { device: "pixel-7".into(), buffers: Vec::new(), packages: Vec::new(), advanced: Default::default() },
            SourceSpec::Logcat {
                device: "pixel-7".into(),
                buffers: Vec::new(),
                packages: vec!["com.a".into()],
                advanced: log_core::adb::advanced::LogcatAdvanced {
                    device_filter: "OkHttp:D *:S".into(),
                    pid: Some(42),
                    regex: "timeout".into(),
                    time: log_core::adb::advanced::LogcatTime::Us,
                    layout: log_core::adb::advanced::LogcatLayout::Time,
                    extra: "-s".into(),
                },
            },
        ] {
            round_trip(&s);
        }
    }

    #[test]
    fn an_older_logcat_with_one_package_reads_as_a_list() {
        let one: SourceSpec = serde_json::from_str(r#"{"Logcat":{"device":"pixel-7","buffers":["main"],"package":"com.example.shop"}}"#).unwrap();
        assert_eq!(one, SourceSpec::Logcat { device: "pixel-7".into(), buffers: vec!["main".into()], packages: vec!["com.example.shop".into()], advanced: Default::default() });
        assert_eq!(one.label(), "pixel-7:logcat · com.example.shop");
        // An empty package was every app; none at all too.
        let empty: SourceSpec = serde_json::from_str(r#"{"Logcat":{"device":"pixel-7","package":""}}"#).unwrap();
        assert_eq!(empty, SourceSpec::Logcat { device: "pixel-7".into(), buffers: Vec::new(), packages: Vec::new(), advanced: Default::default() });
        let none: SourceSpec = serde_json::from_str(r#"{"Logcat":{"device":"pixel-7"}}"#).unwrap();
        assert_eq!(none, empty);
        // The new file writes `packages`, and a file of several reads.
        let many = SourceSpec::Logcat { device: "pixel-7".into(), buffers: Vec::new(), packages: vec!["com.a".into(), "com.b".into()], advanced: Default::default() };
        let json = serde_json::to_string(&many).unwrap();
        assert!(json.contains("\"packages\":[\"com.a\",\"com.b\"]") && !json.contains("\"package\""), "{json}");
        assert_eq!(many.label(), "pixel-7:logcat · com.a +1");
    }

    #[test]
    fn a_logcat_without_advanced_options_writes_and_reads_as_before() {
        use log_core::adb::advanced::{LogcatAdvanced, LogcatLayout};
        // Older data has no `advanced`: all defaults.
        let old: SourceSpec = serde_json::from_str(r#"{"Logcat":{"device":"pixel-7","buffers":["main"],"packages":["com.a"]}}"#).unwrap();
        assert_eq!(old, SourceSpec::Logcat { device: "pixel-7".into(), buffers: vec!["main".into()], packages: vec!["com.a".into()], advanced: LogcatAdvanced::default() });
        // Default options write nothing: the JSON is the one of before.
        let json = serde_json::to_string(&old).unwrap();
        assert_eq!(json, r#"{"Logcat":{"device":"pixel-7","buffers":["main"],"packages":["com.a"]}}"#);
        // Set options are written and read back.
        let set = SourceSpec::Logcat {
            device: "pixel-7".into(),
            buffers: Vec::new(),
            packages: Vec::new(),
            advanced: LogcatAdvanced { layout: LogcatLayout::Brief, ..Default::default() },
        };
        let json = serde_json::to_string(&set).unwrap();
        assert!(json.contains("\"advanced\"") && json.contains("\"brief\""), "{json}");
        assert_eq!(serde_json::from_str::<SourceSpec>(&json).unwrap(), set);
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
        assert_eq!((back.query.as_str(), back.regex, back.time_from.as_str()), ("", false, ""));
        assert!(back.focus_tabs.len() <= 1 && back.focus_tabs.iter().all(|t| t.find.is_empty() && !t.find_filter), "{:?}", back.focus_tabs);
        // An older file's Search and Focus Tabs are passed over (its Time Range is read, then dropped on load).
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

    fn filtered_view() -> ViewState {
        use log_core::filter::TimeRange;
        ViewState {
            filter: FilterState { time_range: TimeRange { from: "-1h".into(), to: String::new() }, ..FilterState::default() },
            time_from: "-15m".into(),
            time_to: "10:00".into(),
            filter_columns: vec!["level".into()],
            ..ViewState::default()
        }
    }

    #[test]
    fn filter_and_time_range_are_not_written_but_their_columns_are() {
        let v = filtered_view();
        assert!(v.filter.is_applied());
        let json = serde_json::to_value(&v).unwrap();
        for key in ["filter", "time_from", "time_to"] {
            assert!(json.get(key).is_none(), "{key} written: {json}");
        }
        assert_eq!(json["filter_columns"][0], "level");
        // A view and a File View of a Log Space, written and read again (the app started anew).
        let mut e = SpaceEntry::new(1, "a".into(), SpaceKind::Static, filtered_view());
        e.sources = vec![SourceSpec::Local("/x/a.log".into())];
        e.names = vec!["a.log".into()];
        e.part_views.insert(0, filtered_view());
        let back = SpacesFile::from_json(&SpacesFile { spaces: vec![e], ..SpacesFile::empty() }.to_json()).unwrap();
        let back = &back.spaces[0];
        for v in [&back.view, &back.part_views[&0]] {
            assert!(!v.filter.is_applied() && v.filter == FilterState::default(), "{:?}", v.filter);
            assert_eq!((v.time_from.as_str(), v.time_to.as_str()), ("", ""));
            assert_eq!(v.filter_columns, ["level"]);
        }
    }

    #[test]
    fn an_older_files_filter_and_time_range_are_dropped_when_it_is_loaded() {
        let old = r#"{"version":1,"spaces":[{"id":1,"name":"a","kind":"Static","sources":[],
            "view":{"time_from":"-1h","time_to":"10:00","filter":{"time_range":{"from":"-1h","to":""}},"filter_columns":["level"]},
            "part_views":{"0":{"time_from":"-5m","filter":{"time_range":{"from":"-5m","to":""}}}}}],"tabs":[]}"#;
        // Read as they were written ...
        let raw: SpacesFile = serde_json::from_str(old).unwrap();
        assert_eq!((raw.spaces[0].view.time_from.as_str(), raw.spaces[0].view.filter.active_count()), ("-1h", 1));
        // ... and gone once loaded, the Filter's columns kept.
        let f = SpacesFile::from_json(old).unwrap();
        let e = &f.spaces[0];
        for v in [&e.view, &e.part_views[&0]] {
            assert_eq!((v.time_from.as_str(), v.time_to.as_str(), v.filter.active_count()), ("", "", 0));
        }
        assert_eq!(e.view.filter_columns, ["level"]);
    }

    #[test]
    fn a_closed_tab_in_the_run_keeps_its_filter_and_time_range() {
        let mut e = SpaceEntry::new(1, "a".into(), SpaceKind::Static, filtered_view());
        e.keep_view(Some(0), filtered_view());
        e.forget_session(None);
        e.forget_session(Some(0));
        for v in [e.view_of(None), e.view_of(Some(0))] {
            assert!(v.filter.is_applied());
            assert_eq!((v.time_from.as_str(), v.time_to.as_str()), ("-15m", "10:00"));
        }
    }

    #[test]
    fn a_space_entry_round_trips_without_its_lines() {
        let mut e = SpaceEntry::new(7, "payments".into(), SpaceKind::Static, ViewState { filter_columns: vec!["level".into()], ..ViewState::default() });
        e.sources = vec![SourceSpec::Local("/x/api.log".into()), SourceSpec::Local("/x/db.log".into())];
        e.names = vec!["api.log".into(), "db.log".into()];
        e.part_views.insert(1, ViewState { filter_columns: vec!["module".into()], ..ViewState::default() });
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
        let f = SpacesFile { version: SPACES_VERSION, spaces: vec![e], tabs: vec![TabRef::user(3, None)], active: Some(0), compares: Vec::new(), rules: Vec::new() };
        let v: serde_json::Value = serde_json::from_str(&f.to_json()).unwrap();
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        // No `rules`: the Highlight Rules are each Log Space's (`highlights`).
        assert_eq!(keys, ["active", "spaces", "tabs", "version"]);
        assert_eq!(v["version"], 2);
        assert!(v["spaces"][0].get("highlights").is_some());
        assert_eq!(v["active"], 0);
        assert_eq!(v["tabs"][0]["space"], 3);
        let space = v["spaces"][0].as_object().unwrap();
        assert!(!space.contains_key("loaded"), "{space:?}");
        assert_eq!(space["sources"][0]["Local"], "/x/auth.log");
        assert_eq!(SpacesFile::from_json(&f.to_json()).unwrap(), f);
    }

    #[test]
    fn compare_tabs_and_the_start_keyword_are_kept() {
        let mut e = SpaceEntry::new(3, "auth".into(), SpaceKind::Static, ViewState::default());
        e.compare_start = Some(StartKeyword { text: "START checkout".into(), regex: false });
        let side = |run| CompareSide { space: 3, keyword: StartKeyword { text: "START checkout".into(), regex: true }, run };
        let spec = CompareSpec { id: 7, left: side(1), right: side(2) };
        let f = SpacesFile { version: SPACES_VERSION, spaces: vec![e], tabs: Vec::new(), active: None, compares: vec![spec.clone()], rules: Vec::new() };
        let back = SpacesFile::from_json(&f.to_json()).unwrap();
        assert_eq!(back, f);
        assert_eq!(back.compares[0].right.run, 2);
        assert!(back.compares[0].uses(3) && !back.compares[0].uses(4));
        assert_eq!(back.spaces[0].compare_start.as_ref().map(|k| k.text.as_str()), Some("START checkout"));
        // A file written before Compare has neither: it loads with none.
        let old = SpacesFile::from_json(&SpacesFile::empty().to_json()).unwrap();
        assert!(old.compares.is_empty());
    }

    /// A version 1 file: `n` Log Spaces and the Project's `rules` (what that version wrote).
    fn v1_file(n: u64, rules: &[Rule]) -> String {
        let spaces: Vec<serde_json::Value> = (1..=n).map(|id| serde_json::json!({"id": id, "name": format!("s{id}"), "kind": "Static", "sources": []})).collect();
        serde_json::json!({"version": 1, "spaces": spaces, "tabs": [], "rules": rules}).to_string()
    }

    fn project_rules() -> Vec<Rule> {
        use crate::filter_hl::{RuleKind, rule_colors};
        let colors = rule_colors();
        let rule = |id: u64, text: &str, color: u32, on: bool| Rule { id, kind: RuleKind::Expr(text.into()), text: text.into(), color, on, pinned: false };
        vec![rule(2, "timeout", colors[1], true), rule(1, "payment", colors[0], false), rule(3, "odd", 0x123456, true)]
    }

    fn texts_colors_ids(h: &SpaceHighlights, store: &HighlightTemplateStore) -> (Vec<String>, Vec<crate::hl_template::TemplateColor>, Vec<u64>) {
        let r = h.rules(store);
        (r.iter().map(|r| r.text.clone()).collect(), r.iter().map(|r| r.color).collect(), r.iter().map(|r| r.id).collect())
    }

    #[test]
    fn highlights_are_kept_with_their_log_space_and_the_file_has_no_project_rules() {
        use crate::hl_template::TemplateColor;
        let mut store = HighlightTemplateStore::default();
        let mut e = SpaceEntry::new(1, "a".into(), SpaceKind::Static, ViewState::default());
        e.highlights = SpaceHighlights::from_legacy(&project_rules());
        round_trip(&e);
        let mut follower = SpaceEntry::new(2, "b".into(), SpaceKind::Static, ViewState::default());
        follower.highlights = SpaceHighlights::following(7);
        follower.highlights.set_on(4, false);
        round_trip(&follower);
        let f = SpacesFile { spaces: vec![e, follower], ..SpacesFile::empty() };
        let json = f.to_json();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["version"], 2);
        assert!(v.get("rules").is_none(), "{json}");
        let back = SpacesFile::from_json_in(&json, &mut store).unwrap();
        assert_eq!(back, f);
        assert_eq!(texts_colors_ids(&back.spaces[0].highlights, &store).1, [TemplateColor::Swatch(1), TemplateColor::Swatch(0), TemplateColor::Hex(0x123456)]);
        assert_eq!(back.spaces[0].highlights.off.iter().copied().collect::<Vec<_>>(), [1]);
        assert_eq!(back.spaces[1].highlights.following_id(), Some(7));
        assert!(back.spaces[1].highlights.off.contains(&4));
        // A file with none (an entry written before) has an empty list of its own.
        let old: SpaceEntry = serde_json::from_str(r#"{"id":1,"name":"a","kind":"Static","sources":[]}"#).unwrap();
        assert_eq!(old.highlights, SpaceHighlights::default());
        // Rule ids read from the Log Spaces are not given out again.
        assert!(store.next_rule_id() > 3);
    }

    #[test]
    fn a_version_1_file_gives_each_log_space_its_own_copy_of_the_projects_rules() {
        use crate::hl_template::TemplateColor;
        let mut store = HighlightTemplateStore::default();
        let f = SpacesFile::from_json_in(&v1_file(2, &project_rules()), &mut store).unwrap();
        assert_eq!(f.version, SPACES_VERSION);
        assert!(f.rules.is_empty());
        for e in &f.spaces {
            let h = &e.highlights;
            assert!(!h.is_following() && h.from().is_none(), "no Template");
            // In their order, colors as hue indexes (a color of no swatch stays an RGB), ids kept.
            let (texts, colors, ids) = texts_colors_ids(h, &store);
            assert_eq!(texts, ["timeout", "payment", "odd"]);
            assert_eq!(colors, [TemplateColor::Swatch(1), TemplateColor::Swatch(0), TemplateColor::Hex(0x123456)]);
            assert_eq!(ids, [2, 1, 3]);
            // on = false is off.
            assert_eq!(h.off.iter().copied().collect::<Vec<_>>(), [1]);
            let eff = h.effective(&store, log_core::palette::Tone::Light);
            assert_eq!(eff.iter().map(|r| r.on).collect::<Vec<_>>(), [true, false, true]);
        }
        assert!(store.formats.is_empty(), "no Template when a Log Space takes the list");
        // Each has its own copy: changing one leaves the other.
        let mut f = f;
        f.spaces[0].highlights.edit_hl(&store, |v| v.truncate(1));
        assert_eq!(f.spaces[0].highlights.rules(&store).len(), 1);
        assert_eq!(f.spaces[1].highlights.rules(&store).len(), 3);
        // New rule ids stay above the ones read.
        assert!(store.next_rule_id() > 3);
    }

    #[test]
    fn a_version_1_file_with_no_log_space_makes_its_rules_a_template_under_auto_detect() {
        use crate::hl_template::TemplateColor;
        let mut store = HighlightTemplateStore::default();
        let f = SpacesFile::from_json_in(&v1_file(0, &project_rules()), &mut store).unwrap();
        assert!(f.spaces.is_empty() && f.rules.is_empty());
        let key = FormatKey::AutoDetect;
        let ts = store.templates(&key);
        assert_eq!(ts.len(), 1);
        assert_eq!(ts[0].name, "Project");
        assert_eq!(ts[0].rules.iter().map(|r| (r.id, r.text.as_str(), r.color)).collect::<Vec<_>>(), [(2, "timeout", TemplateColor::Swatch(1)), (1, "payment", TemplateColor::Swatch(0)), (3, "odd", TemplateColor::Hex(0x123456))]);
        assert_eq!(store.default_id(&key), Some(ts[0].id), "first of Auto-detect: its star");
        // Another format has none.
        assert!(store.templates(&FormatKey::Format("builtin-logcat".into())).is_empty());
        assert!(store.next_rule_id() > 3);
        // Auto-detect already has a star: the Template is not it.
        let mut store = HighlightTemplateStore::default();
        let mine = store.create(&key, "Mine", Vec::new()).unwrap();
        SpacesFile::from_json_in(&v1_file(0, &project_rules()), &mut store).unwrap();
        assert_eq!(store.templates(&key).iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Mine", "Project"]);
        assert_eq!(store.default_id(&key), Some(mine));
        // A name taken by another list gets a number.
        SpacesFile::from_json_in(&v1_file(0, &project_rules()[..1]), &mut store).unwrap();
        assert_eq!(store.templates(&key).iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Mine", "Project", "Project 2"]);
    }

    #[test]
    fn the_migration_runs_once_the_version_2_file_has_no_rules_and_loads_the_same() {
        // With Log Spaces.
        let mut store = HighlightTemplateStore::default();
        let f = SpacesFile::from_json_in(&v1_file(2, &project_rules()), &mut store).unwrap();
        let json = f.to_json();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["version"], 2);
        assert!(v.get("rules").is_none(), "{json}");
        let again = SpacesFile::from_json_in(&json, &mut store).unwrap();
        assert_eq!(again, f);
        // Without: the Template is not made again.
        let mut store = HighlightTemplateStore::default();
        let f = SpacesFile::from_json_in(&v1_file(0, &project_rules()), &mut store).unwrap();
        let before = store.templates(&FormatKey::AutoDetect).to_vec();
        let again = SpacesFile::from_json_in(&f.to_json(), &mut store).unwrap();
        assert_eq!(store.templates(&FormatKey::AutoDetect), before.as_slice());
        assert_eq!(again, f);
        // A version 1 file read twice (the first time was not written) does not make a second Template either.
        SpacesFile::from_json_in(&v1_file(0, &project_rules()), &mut store).unwrap();
        assert_eq!(store.templates(&FormatKey::AutoDetect).len(), 1);
        // Rules in a version 2 file (written by hand) are not moved.
        let mut store = HighlightTemplateStore::default();
        let hand = v1_file(1, &project_rules()).replace("\"version\":1", "\"version\":2");
        let f = SpacesFile::from_json_in(&hand, &mut store).unwrap();
        assert!(f.rules.is_empty() && f.spaces[0].highlights == SpaceHighlights::default() && store.formats.is_empty());
    }

    #[test]
    fn view_rules_from_a_version_before_the_projects_go_to_every_log_space() {
        // An older file: each view's rules were the Project's first, one of each condition, numbered anew; now each Log Space has them.
        let old = r#"{"version":1,"tabs":[],"spaces":[
            {"id":1,"name":"a","kind":"Static","sources":[],"view":{"rules":[{"id":1,"kind":{"Expr":"timeout"},"text":"timeout","color":16763274,"on":true}]},
             "part_views":{"0":{"rules":[{"id":1,"kind":{"Expr":"timeout"},"text":"timeout","color":16763274,"on":true}]}}},
            {"id":2,"name":"b","kind":"Static","sources":[],"view":{"rules":[{"id":1,"kind":{"Expr":"payment"},"text":"payment","color":12441032,"on":false}]}}]}"#;
        let mut store = HighlightTemplateStore::default();
        let f = SpacesFile::from_json_in(old, &mut store).unwrap();
        assert!(f.spaces.iter().all(|e| e.view.rules.is_empty() && e.part_views.values().all(|v| v.rules.is_empty())));
        for e in &f.spaces {
            let (texts, _, ids) = texts_colors_ids(&e.highlights, &store);
            assert_eq!(texts, ["timeout", "payment"]);
            assert_eq!(ids, [1, 2]);
            assert_eq!(e.highlights.off.iter().copied().collect::<Vec<_>>(), [2]);
        }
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
        // Its Time Range is not kept any more: dropped when the file is read.
        assert_eq!(f.spaces[0].view.time_from, "");
        assert_eq!(f.spaces[1].view.mode, ViewMode::Parsed);
        assert_eq!(f.spaces[1].part_views[&0].mode, ViewMode::Parsed);
        assert_eq!(f.active, Some(1));
        // Written back as Parsed.
        let v: serde_json::Value = serde_json::from_str(&f.to_json()).unwrap();
        assert_eq!(v["spaces"][1]["view"]["mode"], "Parsed");
    }

    fn choice(id: &str) -> log_core::log_format::FormatChoice {
        log_core::log_format::FormatChoice::Format(id.into())
    }

    fn static_entry(files: &[&str]) -> SpaceEntry {
        let mut e = SpaceEntry::new(5, "Checkout".into(), SpaceKind::Static, ViewState::default());
        e.sources = files.iter().map(|f| SourceSpec::Local(format!("/x/{f}").into())).collect();
        e.names = files.iter().map(|f| f.to_string()).collect();
        e
    }

    /// A Live Log Space on two Devices and this computer, with Clock Offsets
    /// (multi-device-live-space 2.2).
    fn skewed_live_entry() -> SpaceEntry {
        let mut e = SpaceEntry::new(7, "checkout-prod".into(), SpaceKind::Live, ViewState::default());
        e.sources = vec![
            SourceSpec::RemoteFile { device: "prod-1".into(), path: "/var/log/api/app.log".into(), starting_time: None },
            SourceSpec::RemoteFile { device: "prod-2".into(), path: "/srv/payment/app.log".into(), starting_time: Some("1h".into()) },
            SourceSpec::RemoteFile { device: crate::os_words::LOCAL_DEVICE.into(), path: "/Users/me/app/flutter.log".into(), starting_time: None },
        ];
        e.names = vec!["api".into(), "payment".into(), "flutter.log".into()];
        e.clock_offsets.insert("prod-2".into(), 1200);
        e.clock_offsets.insert(crate::os_words::LOCAL_DEVICE.into(), -300);
        e.raw_time = true;
        e
    }

    #[test]
    fn clock_offsets_and_each_sources_device_are_saved_and_loaded() {
        let e = skewed_live_entry();
        round_trip(&e);
        let f = SpacesFile { spaces: vec![e.clone()], ..SpacesFile::empty() };
        let back = SpacesFile::from_json(&f.to_json()).unwrap();
        let b = &back.spaces[0];
        assert_eq!(b.clock_offsets, e.clock_offsets);
        assert!(b.raw_time, "the switch is kept, and so are the offsets");
        // Each source keeps its own Device: two Devices and this computer in one space.
        let devices: Vec<&str> = b
            .sources
            .iter()
            .map(|s| match s {
                SourceSpec::RemoteFile { device, .. } => device.as_str(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(devices, ["prod-1", "prod-2", crate::os_words::LOCAL_DEVICE]);
        // By the Device's name, in milliseconds.
        let v: serde_json::Value = serde_json::from_str(&f.to_json()).unwrap();
        assert_eq!(v["spaces"][0]["clock_offsets"]["prod-2"], 1200);
        assert_eq!(v["spaces"][0]["raw_time"], true);
    }

    #[test]
    fn a_space_with_no_offsets_writes_none_and_a_file_saved_before_them_loads_with_offset_zero() {
        let plain = SpaceEntry::new(8, "api".into(), SpaceKind::Live, ViewState::default());
        let v = serde_json::to_value(&plain).unwrap();
        assert!(v.get("clock_offsets").is_none() && v.get("raw_time").is_none(), "spaces.json is as it was: {v}");
        // Written when one Device served the whole space: the Device is in each source, no offsets.
        let old = r#"{"version":1,"spaces":[{"id":2,"name":"checkout-prod","kind":"Live","sources":[{"RemoteFile":{"device":"prod-2","path":"/var/log/api/app.log","starting_time":null}},{"RemoteFile":{"device":"prod-2","path":"/srv/payment/app.log","starting_time":null}}]}],"tabs":[{"space":2,"part":null}],"active":0}"#;
        let f = SpacesFile::from_json(old).unwrap();
        let e = &f.spaces[0];
        assert!(e.clock_offsets.is_empty());
        assert!(!e.raw_time);
        assert_eq!(e.sources.len(), 2);
        // And a source on a second Device, in a file an older build never wrote, reads too.
        let two = old.replace(r#""device":"prod-2","path":"/srv/payment"#, r#""device":"prod-1","path":"/srv/payment"#);
        let g = SpacesFile::from_json(&two).unwrap();
        assert!(matches!(&g.spaces[0].sources[1], SourceSpec::RemoteFile { device, .. } if device == "prod-1"));
        assert!(g.spaces[0].clock_offsets.is_empty());
    }

    #[test]
    fn source_files_log_formats_are_saved_and_loaded() {
        let mut e = static_entry(&["api.log", "worker.log", "db.log"]);
        e.file_formats.insert(1, choice("fmt-syslog"));
        e.file_formats.insert(2, log_core::log_format::FormatChoice::AutoDetect);
        round_trip(&e);
        let f = SpacesFile { spaces: vec![e.clone()], ..SpacesFile::empty() };
        let back = SpacesFile::from_json(&f.to_json()).unwrap();
        assert_eq!(back.spaces[0].file_formats, e.file_formats);
        // Written by place in `sources`, like the File Views.
        let v: serde_json::Value = serde_json::from_str(&f.to_json()).unwrap();
        assert_eq!(v["spaces"][0]["file_formats"]["1"]["Format"], "fmt-syslog");
        assert_eq!(v["spaces"][0]["file_formats"]["2"], "AutoDetect");
        // A Live Log Space keeps them by the file's name.
        let mut live = SpaceEntry::new(6, "Devices".into(), SpaceKind::Live, ViewState::default());
        live.live_file_formats.insert("kernel.log".into(), choice("fmt-syslog"));
        round_trip(&live);
    }

    #[test]
    fn removing_a_middle_file_moves_the_later_formats_up() {
        let mut e = static_entry(&["a.log", "b.log", "c.log", "d.log"]);
        e.file_formats = [(0, choice("fa")), (1, choice("fb")), (2, choice("fc")), (3, choice("fd"))].into();
        e.part_views.insert(2, ViewState { time_from: "-5m".into(), ..ViewState::default() });
        e.part_views.insert(1, ViewState { time_from: "-9m".into(), ..ViewState::default() });
        e.drop_file(1);
        assert_eq!(e.names, ["a.log", "c.log", "d.log"]);
        assert_eq!(e.sources.len(), 3);
        // b.log's entry is gone; c.log and d.log keep theirs at their new places.
        assert_eq!(e.file_formats, [(0, choice("fa")), (1, choice("fc")), (2, choice("fd"))].into());
        assert_eq!(e.part_views.keys().copied().collect::<Vec<_>>(), [1]);
        assert_eq!(e.part_views[&1].time_from, "-5m");
        // The last file: nothing after it to move.
        e.drop_file(2);
        assert_eq!(e.file_formats, [(0, choice("fa")), (1, choice("fc"))].into());
    }

    #[test]
    fn a_multi_file_space_from_before_is_given_its_log_spaces_format_for_every_file() {
        let old = r#"{"version":1,"spaces":[
            {"id":1,"name":"Checkout","kind":"Static","sources":[{"Local":"/x/api.log"},{"Local":"/x/worker.log"},{"Local":"/x/db.log"}],"format":{"Format":"fmt-api"}},
            {"id":2,"name":"One","kind":"Static","sources":[{"Local":"/x/solo.log"}],"format":{"Format":"fmt-api"}}
        ],"tabs":[]}"#;
        let f = SpacesFile::from_json(old).unwrap();
        let (many, one) = (&f.spaces[0], &f.spaces[1]);
        assert_eq!(many.file_formats, [(0, choice("fmt-api")), (1, choice("fmt-api")), (2, choice("fmt-api"))].into());
        assert!(many.file_formats_kept);
        // One file reads with its own Log Format, as before: nothing is given.
        assert!(one.file_formats.is_empty() && one.file_formats_kept);
        // Written again: it reads back as it is, and is not upgraded twice.
        let again = SpacesFile::from_json(&f.to_json()).unwrap();
        assert_eq!(again, f);
        let mut e = again.spaces[0].clone();
        e.file_formats.remove(&1);
        e.format = Some(choice("fmt-other"));
        assert!(!e.upgrade_file_formats());
        assert!(!e.file_formats.contains_key(&1));
    }

    #[test]
    fn a_new_space_with_an_empty_map_is_not_upgraded() {
        let e = static_entry(&["api.log", "worker.log"]);
        let mut e = SpaceEntry { format: Some(choice("fmt-api")), ..e };
        assert!(e.file_formats.is_empty());
        assert!(!e.upgrade_file_formats());
        let f = SpacesFile { spaces: vec![e], ..SpacesFile::empty() };
        let back = SpacesFile::from_json(&f.to_json()).unwrap();
        assert!(back.spaces[0].file_formats.is_empty(), "no file got the Log Space's format");
        assert!(back.spaces[0].file_formats_kept);
    }

    #[test]
    fn a_space_that_never_read_with_two_files_waits_for_its_log_format() {
        // No `format` yet: the Log Space reads with the first file's own, which only a read finds.
        let old = r#"{"version":1,"spaces":[{"id":1,"name":"Checkout","kind":"Static","sources":[{"Local":"/x/api.log"},{"Local":"/x/worker.log"}]}],"tabs":[]}"#;
        let mut e = SpacesFile::from_json(old).unwrap().spaces.remove(0);
        assert!(e.file_formats.is_empty() && !e.file_formats_kept);
        // The read keeps the Log Format it used (`read_from`), and the upgrade runs again.
        e.format = Some(choice("fmt-api"));
        assert!(e.upgrade_file_formats());
        assert_eq!(e.file_formats, [(0, choice("fmt-api")), (1, choice("fmt-api"))].into());
    }

    #[test]
    fn a_live_space_from_before_is_given_its_formats_by_file_name() {
        let old = r#"{"version":1,"spaces":[{"id":3,"name":"Devices","kind":"Live","format":"AutoDetect","sources":[
            {"RemoteFile":{"device":"d1","path":"/var/log/kernel.log","starting_time":null}},
            {"RemoteCommand":{"device":"d1","command":"journalctl -f nginx"}},
            {"LiveGlob":{"device":"d1","dir":"/var/log/","pattern":"*.log","stopped":false,"files":["/var/log/a.log","/var/log/b.log"]}}
        ]}],"tabs":[]}"#;
        let e = SpacesFile::from_json(old).unwrap().spaces.remove(0);
        let keys: Vec<&str> = e.live_file_formats.keys().map(String::as_str).collect();
        assert_eq!(keys, ["a.log", "b.log", "kernel.log", "nginx"]);
        assert!(e.live_file_formats.values().all(|c| *c == log_core::log_format::FormatChoice::AutoDetect));
        assert!(e.file_formats.is_empty(), "a Live Log Space does not use the places");
    }

    // ----- Row Order (openspec `row-order`) ----------------------------------------

    use log_core::row_order::{RotationNumbering, RowOrder};

    #[test]
    fn a_space_with_no_row_order_gets_the_default_of_its_kind() {
        let live = SpaceEntry::new(1, "l".into(), SpaceKind::Live, ViewState::default());
        let stat = SpaceEntry::new(2, "s".into(), SpaceKind::Static, ViewState::default());
        assert_eq!(live.row_order(), RowOrder::Received);
        assert_eq!(stat.row_order(), RowOrder::Auto);
        assert_eq!(live.rotation_numbering, RotationNumbering::HigherIsOlder);
        assert_eq!(stat.rotation_numbering, RotationNumbering::HigherIsOlder);
    }

    #[test]
    fn the_row_order_and_the_numbering_are_kept_across_a_save() {
        let mut live = SpaceEntry::new(1, "l".into(), SpaceKind::Live, ViewState::default());
        live.row_order = Some(RowOrder::Time);
        let mut stat = SpaceEntry::new(2, "s".into(), SpaceKind::Static, ViewState::default());
        stat.row_order = Some(RowOrder::File);
        stat.rotation_numbering = RotationNumbering::HigherIsNewer;
        let mut file = SpacesFile::empty();
        file.spaces = vec![live, stat];
        let json = file.to_json();
        let back = SpacesFile::from_json(&json).unwrap();
        assert_eq!(back.spaces[0].row_order(), RowOrder::Time);
        assert_eq!(back.spaces[1].row_order(), RowOrder::File);
        assert_eq!(back.spaces[1].rotation_numbering, RotationNumbering::HigherIsNewer);
        assert_eq!(back.spaces[0].rotation_numbering, RotationNumbering::HigherIsOlder);
    }

    #[test]
    fn a_default_row_order_is_not_written() {
        let mut file = SpacesFile::empty();
        file.spaces = vec![SpaceEntry::new(1, "s".into(), SpaceKind::Static, ViewState::default())];
        let json = file.to_json();
        assert!(!json.contains("row_order") && !json.contains("rotation_numbering"), "{json}");
    }

    #[test]
    fn a_session_from_before_loads_with_the_defaults() {
        let old = r#"{"version":1,"spaces":[
            {"id":1,"name":"Checkout","kind":"Static","sources":[{"Local":"/x/api.log"},{"Local":"/x/worker.log"}]},
            {"id":2,"name":"Devices","kind":"Live","sources":[{"RemoteFile":{"device":"d1","path":"/var/log/a.log","starting_time":null}}]}
        ],"tabs":[]}"#;
        let f = SpacesFile::from_json(old).unwrap();
        assert_eq!(f.spaces[0].row_order, None);
        assert_eq!(f.spaces[0].row_order(), RowOrder::Auto);
        assert_eq!(f.spaces[1].row_order(), RowOrder::Received);
        assert!(f.spaces.iter().all(|e| e.rotation_numbering == RotationNumbering::HigherIsOlder));
    }

    #[test]
    fn a_row_order_the_kind_cannot_have_falls_back_to_the_default() {
        let mut stat = SpaceEntry::new(1, "s".into(), SpaceKind::Static, ViewState::default());
        stat.row_order = Some(RowOrder::Received);
        assert_eq!(stat.row_order(), RowOrder::Auto);
        let mut live = SpaceEntry::new(2, "l".into(), SpaceKind::Live, ViewState::default());
        live.row_order = Some(RowOrder::Auto);
        assert_eq!(live.row_order(), RowOrder::Received);
        // Read from a file too.
        let bad = r#"{"version":1,"spaces":[{"id":1,"name":"s","kind":"Static","row_order":"Received","sources":[]}],"tabs":[]}"#;
        assert_eq!(SpacesFile::from_json(bad).unwrap().spaces[0].row_order(), RowOrder::Auto);
    }

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn sort_files_by_shows_custom_only_for_an_order_that_is_neither_added_nor_name() {
        let mut e = SpaceEntry::new(1, "s".into(), SpaceKind::Static, ViewState::default());
        e.names = names(&["worker.log", "api.log", "db.log"]);
        assert_eq!(e.file_sort(), FileSort::Added, "no custom order");
        e.file_order = vec![0, 1, 2];
        assert_eq!(e.file_sort(), FileSort::Added, "the order added in, written out");
        e.file_order = vec![1, 2, 0];
        assert_eq!(e.file_sort(), FileSort::Name);
        e.file_order = vec![2, 0, 1];
        assert_eq!(e.file_sort(), FileSort::Custom);
        // An order that does not hold the files is not one.
        e.file_order = vec![0, 0, 1];
        assert_eq!(e.file_sort(), FileSort::Added);
        assert_eq!(e.listed_files(3), [0, 1, 2]);
    }

    #[test]
    fn a_rotation_chain_is_one_block_and_moves_whole() {
        // app.log.1 (0), worker.log (1), app.log (2): the chain is [0, 2], oldest first.
        let chains = vec![vec![0, 2]];
        let mut blocks = file_blocks(&[0, 1, 2], &chains);
        assert_eq!(blocks, [vec![0, 2], vec![1]]);
        // Dragging app.log (2) onto worker.log (1): the whole chain goes below it.
        assert_eq!(block_drop_below(&blocks, 2, 1), Some(true));
        assert!(move_block(&mut blocks, 2, 1));
        assert_eq!(blocks.concat(), [1, 0, 2]);
        // And back, above.
        assert_eq!(block_drop_below(&blocks, 0, 1), Some(false));
        assert!(move_block(&mut blocks, 0, 1));
        assert_eq!(blocks.concat(), [0, 2, 1]);
        // Onto itself, or a file not there: nothing.
        assert!(!move_block(&mut blocks, 0, 2));
        assert_eq!(block_drop_below(&blocks, 0, 9), None);
    }

    #[test]
    fn files_move_one_by_one_without_a_chain() {
        let mut blocks = file_blocks(&[0, 1, 2], &[]);
        assert!(move_block(&mut blocks, 1, 0));
        assert_eq!(blocks.concat(), [1, 0, 2]);
        // A chain of one file is no chain.
        assert_eq!(file_blocks(&[0, 1], &[vec![1]]), [vec![0], vec![1]]);
    }
}
