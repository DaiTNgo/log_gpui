//! Log Spaces apart from tabs: what a Log Space is when no tab shows it.
//!
//! A [`SpaceEntry`] is a Log Space in the sidebar: its name, its kind, how
//! each of its files is read again ([`SourceSpec`]), and what its view was
//! ([`ViewState`]: Search Expression, Filter, Highlights, Focus Tabs,
//! columns). Its lines are read (`loaded`) only while a tab shows it. A
//! [`TabRef`] is a tab: a Log Space, or one of its files shown alone (a File
//! View). `Ws::spaces` holds the entries in sidebar order, `Ws::tabs` the
//! tabs in tab order.
//!
//! Everything here but `loaded` is what `spaces.json` keeps across restarts;
//! [`schedule_save`] is called on every change to it.

use crate::filter_hl::Rule;
use crate::focus_pane::FTab;
use crate::kept_bookmarks::Saved;
use crate::space::Space;
use crate::state::{Cols, Ws};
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
    /// An entry of an Archive on this computer, unpacked into the archive cache.
    ArchiveEntry { archive: PathBuf, inner: String },
    /// A Remote File read whole once into the app's data folder (`data_path`).
    RemoteCopy { device: String, path: String, data_path: PathBuf },
    /// A file on a Device, followed live from its Starting Time (None: its last lines).
    RemoteFile { device: String, path: String, starting_time: Option<String> },
    /// A Remote Command on a Device, whose output is the log.
    RemoteCommand { device: String, command: String },
    /// A Live Glob: files of `pattern` in `dir` on a Device; `stopped` while
    /// it adds no new matching files.
    LiveGlob { device: String, dir: String, pattern: String, stopped: bool },
}

impl SourceSpec {
    /// What a file of a Static Log Space read from `path` is: an Archive
    /// Entry, a Remote Copy (under the Device copies folder), or a local file.
    pub fn of_path(path: &Path) -> Self {
        if let Some(o) = crate::archives::origin(path) {
            return SourceSpec::ArchiveEntry { archive: o.archive, inner: o.entry };
        }
        let copies = crate::picker::config_dir().join("device-copies");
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
    /// Archive Entry not unpacked in this run).
    pub fn local_path(&self) -> Option<PathBuf> {
        match self {
            SourceSpec::Local(p) => Some(p.clone()),
            SourceSpec::ArchiveEntry { archive, inner } => crate::archives::unpacked(archive, inner),
            SourceSpec::RemoteCopy { data_path, .. } => Some(data_path.clone()),
            SourceSpec::RemoteFile { .. } | SourceSpec::RemoteCommand { .. } | SourceSpec::LiveGlob { .. } => None,
        }
    }

    /// The file on this computer to read it from, made ready: an Archive
    /// Entry gone from the archive cache is unpacked again from its Archive.
    /// When it cannot be (the Archive is gone too), a path that is not there,
    /// so the file reads as missing. None: a Live source. Blocking.
    pub fn open_path(&self) -> Option<PathBuf> {
        match self {
            SourceSpec::ArchiveEntry { archive, inner } => Some(crate::archives::reopen(archive, inner).unwrap_or_else(|| PathBuf::from(self.label()))),
            other => other.local_path(),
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
/// shown again: Search Expression, Filter, Highlights, Focus Tabs, view
/// mode and columns. Not the place in the view or the line selected.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewState {
    /// The Search Expression of the view bar (the open Focus Tab's).
    pub query: String,
    pub regex: bool,
    /// The Filter's conditions, its Time Range, and the columns with a row in the Filter panel.
    pub filter: FilterState,
    pub time_from: String,
    pub time_to: String,
    pub filter_columns: Vec<String>,
    /// The Highlight Rules.
    pub rules: Vec<Rule>,
    /// The Focus Tabs (each with its Search Expression and Find) and the open one.
    pub focus_tabs: Vec<FTab>,
    pub focus_active: usize,
    /// log_nsh shows the Parsed View only: kept for the saved file.
    pub mode: ViewMode,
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
            focus_tabs: vec![FTab::new(1, true)],
            focus_active: 0,
            mode: ViewMode::Parsed,
            cols: Cols { source: true, level: true, module: true, message: true },
            det_cols: Vec::new(),
            log_name_column: false,
        }
    }
}

impl ViewState {
    /// The view of a new Log Space: no Search, Filter or Highlights, one
    /// Focus Tab; the columns as they are now.
    pub fn fresh(w: Ws) -> Self {
        let pen = w.set.prefs.with_untracked(|p| p.switch("searchHighlight"));
        ViewState { focus_tabs: vec![FTab::new(1, pen)], cols: w.cols.get_untracked(), det_cols: w.det_cols.get_untracked(), ..ViewState::default() }
    }

    /// The view a new Log Space starts with: while no Log Space shows, the
    /// window's view as it is (the Focus Tabs `bottom_tabs.tsv` put back at
    /// start); else [`ViewState::fresh`].
    pub fn for_new(w: Ws) -> Self {
        if w.file.with_untracked(|f| f.is_none()) { ViewState::capture(w) } else { ViewState::fresh(w) }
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
            rules: w.fh.rules.get_untracked(),
            focus_tabs,
            focus_active,
            mode: ViewMode::Parsed,
            cols: w.cols.get_untracked(),
            det_cols: w.det_cols.get_untracked(),
            log_name_column: false,
        }
    }

    /// Shows this view: sets the window's signals from it.
    pub fn apply(&self, w: Ws) {
        let fh = w.fh;
        fh.filter.set(self.filter.clone());
        fh.shown.set(self.filter_columns.clone());
        fh.open.set(Vec::new());
        fh.find.set(Vec::new());
        fh.adding.set(false);
        fh.put_rules(self.rules.clone());
        w.time_from.set(self.time_from.clone());
        w.time_to.set(self.time_to.clone());
        w.cols.set(self.cols);
        w.det_cols.set(self.det_cols.clone());
        crate::focus_pane::put_tabs(w, self.focus_tabs.clone(), self.focus_active);
        // The view bar's Search is the open Focus Tab's.
        w.query.set(self.query.clone());
        w.regex.set(self.regex);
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
    }
}

impl std::fmt::Debug for SpaceEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpaceEntry").field("id", &self.id).field("name", &self.name).field("kind", &self.kind).field("sources", &self.sources).field("loaded", &self.loaded.is_some()).finish()
    }
}

impl SpaceEntry {
    pub fn new(id: u64, name: String, kind: SpaceKind, view: ViewState) -> Self {
        SpaceEntry { id, name, kind, sources: Vec::new(), names: Vec::new(), file_order: Vec::new(), view, part_views: BTreeMap::new(), bookmarks: Vec::new(), loaded: None }
    }

    /// Takes the name, files and their names from `sp`, the Log Space as just read.
    /// A file keeps its [`SourceSpec`] (found by its name) when it was read
    /// from it, or is missing: an Archive Entry whose Archive is gone stays one.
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

    pub fn keep_view(&mut self, part: Option<usize>, v: ViewState) {
        match part {
            None => self.view = v,
            Some(i) => {
                self.part_views.insert(i, v);
            }
        }
    }
}

/// A tab: a Log Space (`part` None) or one of its files shown alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct TabRef {
    pub space: u64,
    pub part: Option<usize>,
    #[serde(default)]
    pub pinned: bool,
}

/// Called on every change to the Log Spaces, the tabs or the view shown:
/// where `spaces.json` will be written from (not yet: nothing is written).
pub fn schedule_save(_w: Ws) {}

/// Calls [`schedule_save`] whenever the Log Spaces, the tabs or the view
/// shown change. Called once, by the root component.
pub fn install(w: Ws) {
    effect(move || {
        w.spaces.with(|_| ());
        w.tabs.with(|_| ());
        w.query.with(|_| ());
        w.regex.with(|_| ());
        w.fh.filter.with(|_| ());
        w.fh.rules.with(|_| ());
        w.time_from.with(|_| ());
        w.time_to.with(|_| ());
        w.cols.with(|_| ());
        w.det_cols.with(|_| ());
        w.fp.tabs.with(|_| ());
        untracked(|| schedule_save(w));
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
            SourceSpec::LiveGlob { device: "prod-2".into(), dir: "/var/log/api/".into(), pattern: "*.log".into(), stopped: true },
        ] {
            round_trip(&s);
        }
    }

    #[test]
    fn a_space_entry_round_trips_without_its_lines() {
        let mut e = SpaceEntry::new(7, "payments".into(), SpaceKind::Static, ViewState { query: "timeout".into(), regex: true, ..ViewState::default() });
        e.sources = vec![SourceSpec::Local("/x/api.log".into()), SourceSpec::Local("/x/db.log".into())];
        e.names = vec!["api.log".into(), "db.log".into()];
        e.part_views.insert(1, ViewState { time_from: "-15m".into(), ..ViewState::default() });
        e.bookmarks = vec![Saved { list: 1, note: "n".into(), paths: vec!["/x/api.log".into()], lines: vec![(0, 3)] }];
        round_trip(&e);
        round_trip(&TabRef { space: 7, part: Some(1), pinned: true });
        // Fields added later read as their defaults.
        let old: SpaceEntry = serde_json::from_str(r#"{"id":1,"name":"a","kind":"Live","sources":[]}"#).unwrap();
        assert_eq!(old.view, ViewState::default());
        assert_eq!(old.kind, SpaceKind::Live);
    }

    #[test]
    fn a_file_view_starts_from_its_spaces_view() {
        let mut e = SpaceEntry::new(1, "a".into(), SpaceKind::Static, ViewState { query: "x".into(), ..ViewState::default() });
        assert_eq!(e.view_of(Some(0)).query, "x");
        e.keep_view(Some(0), ViewState::default());
        assert_eq!(e.view_of(Some(0)).query, "");
        assert_eq!(e.view_of(None).query, "x");
    }
}
