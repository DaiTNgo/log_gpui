//! Log Space: a named group of log files inside a Project.
//!
//! A Log Space is *Static* (a fixed import of files on disk, Archive
//! Entries or Remote Copies) or *Live* (local files and Remote Files followed
//! as they are written). The kind is a property of the space,
//! so which files a kind holds is enforced by the operations below rather
//! than by convention.

use crate::filter::FilterState;
use crate::local_path::{self, PathStyle};
use crate::palette::HighlightColor;
use crate::remote::command::PresetFields;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;

/// A color the user painted on a stretch of one line of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredMarker {
    /// 1-based line index of the entry (`LogEntry::index`).
    pub line: usize,
    /// Bytes of the line's stored text.
    pub range: Range<usize>,
    pub color: HighlightColor,
    /// Hash of the line's content when the marker was set. A marker whose
    /// hash no longer matches the saved line is dropped (the file changed).
    #[serde(default)]
    pub line_hash: Option<u64>,
    /// How many Generations before the file's current one the line was read
    /// in: 0 is the current file, 1 the file before its last rotation.
    #[serde(default)]
    pub generations_ago: u32,
}

/// Read stored markers, skipping any in an older format (a Marker of a whole
/// line with a type and a note): those are not converted.
fn read_markers<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<StoredMarker>, D::Error> {
    let values: Vec<serde_json::Value> = Vec::deserialize(d)?;
    // Only the Markers of the current file come back: after a restart the
    // file is a new Generation and the lines of the older ones are gone.
    Ok(values
        .into_iter()
        .filter_map(|v| serde_json::from_value::<StoredMarker>(v).ok())
        .filter(|m| m.generations_ago == 0)
        .collect())
}

/// Read the members of a Log Space, skipping one that cannot be read (written
/// by a newer version) instead of failing the whole session. The lines of a
/// Remote Command differ from one Run to the next, so its Markers are not
/// brought back.
fn read_files<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<LogFile>, D::Error> {
    let values: Vec<serde_json::Value> = Vec::deserialize(d)?;
    Ok(values
        .into_iter()
        .filter_map(|v| serde_json::from_value::<LogFile>(v).ok())
        .map(|mut file| {
            if file.is_remote_command() {
                file.markers.clear();
            }
            file
        })
        .collect())
}

/// Stable hash of a line's content.
pub fn line_hash(text: &str) -> u64 {
    crate::hash::fnv1a(text.as_bytes())
}

/// What a member of a Remote Log Space is on its Server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemoteTarget {
    /// A file, by absolute path on the Server.
    File { path: String },
    /// A command whose output is read live.
    Command {
        command: String,
        /// The Command Preset it was written from, kept only while the command
        /// is exactly what the preset writes.
        #[serde(default)]
        preset: Option<PresetFields>,
        #[serde(default)]
        restart_on_exit: bool,
        /// The apps of a Logcat (ADB): the packages whose processes it keeps;
        /// empty: every app. Not used over SSH.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        packages: Vec<String>,
    },
}

/// A file or a command on a Server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RemoteRefRepr")]
pub struct RemoteRef {
    pub server_id: String,
    pub target: RemoteTarget,
    /// Starting Time of a Remote File as typed (a span or a time): older
    /// lines are not read. Empty: read the last lines as usual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
}

/// `RemoteRef` as stored: the older form has a `path` and no `target`.
#[derive(Deserialize)]
struct RemoteRefRepr {
    server_id: String,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    target: Option<RemoteTarget>,
    #[serde(default)]
    start_time: Option<String>,
}

impl TryFrom<RemoteRefRepr> for RemoteRef {
    type Error = String;

    fn try_from(repr: RemoteRefRepr) -> Result<Self, String> {
        let target = match (repr.target, repr.path) {
            (Some(target), _) => target,
            (None, Some(path)) => RemoteTarget::File { path },
            (None, None) => return Err("a remote member has neither a path nor a target".into()),
        };
        Ok(RemoteRef { server_id: repr.server_id, target, start_time: repr.start_time })
    }
}

impl RemoteRef {
    fn file(server_id: &str, path: &str) -> Self {
        Self { server_id: server_id.to_string(), target: RemoteTarget::File { path: path.to_string() }, start_time: None }
    }

    /// The path of a Remote File.
    fn path(&self) -> Option<&str> {
        match &self.target {
            RemoteTarget::File { path } => Some(path),
            RemoteTarget::Command { .. } => None,
        }
    }

    fn is_command(&self) -> bool {
        matches!(self.target, RemoteTarget::Command { .. })
    }
}

/// Where a Log File comes from. One value, so a file cannot be, say, both
/// an Archive Entry and a Remote File.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOrigin {
    /// A file on this computer, by absolute path.
    Disk { path: String },
    /// An entry of an Archive on this computer: the Archive's absolute path
    /// and the entry's path inside it.
    ArchiveEntry { archive: String, entry: String },
    /// A Remote File or Remote Command on a Server. `from_glob` is the Live
    /// Glob that brought a Remote File in (`None` when it was added by its
    /// path).
    Remote { remote: RemoteRef, from_glob: Option<String> },
    /// A Remote Copy: the folder in the app's data folder that holds it.
    RemoteCopy { dir: String },
}

/// A log file belonging to a Log Space. The file on disk is never modified
/// or deleted.
///
/// Stored flat, as before the origin was one value (`path`, `remote`,
/// `entry`, `from_glob`, `copy`), so sessions saved by either version read
/// in the other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "LogFileRepr", into = "LogFileRepr")]
pub struct LogFile {
    /// Stable identifier, unique within the Project.
    pub file_id: String,
    /// Name shown in tabs, the sidebar and the Source Column.
    pub display_name: String,
    /// Where the file comes from.
    pub origin: FileOrigin,
    /// Sequence number at which the file was added to its Log Space.
    pub added_seq: u64,
    /// The colors painted on text, remembered automatically.
    pub markers: Vec<StoredMarker>,
    /// The file's current Generation, counted from 0 each time it is opened
    /// and raised on every rotation, truncation or deletion. Not stored.
    pub generation: u32,
}

/// `LogFile` as stored: its origin in optional fields.
#[derive(Serialize, Deserialize)]
struct LogFileRepr {
    file_id: String,
    display_name: String,
    /// Absolute path on disk (of the Archive, for an Archive Entry).
    path: Option<String>,
    #[serde(default)]
    added_seq: u64,
    #[serde(default, deserialize_with = "read_markers")]
    markers: Vec<StoredMarker>,
    #[serde(default)]
    remote: Option<RemoteRef>,
    #[serde(default)]
    entry: Option<String>,
    #[serde(default)]
    from_glob: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    copy: Option<String>,
}

impl TryFrom<LogFileRepr> for LogFile {
    type Error = String;

    fn try_from(repr: LogFileRepr) -> Result<Self, String> {
        let origin = match (repr.copy, repr.remote, repr.path, repr.entry) {
            (Some(dir), ..) => FileOrigin::RemoteCopy { dir },
            (None, Some(remote), ..) => FileOrigin::Remote { remote, from_glob: repr.from_glob },
            (None, None, Some(archive), Some(entry)) => FileOrigin::ArchiveEntry { archive, entry },
            (None, None, Some(path), None) => FileOrigin::Disk { path },
            (None, None, None, _) => return Err(format!("log file {} has no origin", repr.file_id)),
        };
        Ok(LogFile {
            file_id: repr.file_id,
            display_name: repr.display_name,
            origin,
            added_seq: repr.added_seq,
            markers: repr.markers,
            generation: 0,
        })
    }
}

impl From<LogFile> for LogFileRepr {
    fn from(file: LogFile) -> Self {
        let (mut path, mut remote, mut entry, mut from_glob, mut copy) = (None, None, None, None, None);
        match file.origin {
            FileOrigin::Disk { path: p } => path = Some(p),
            FileOrigin::ArchiveEntry { archive, entry: e } => (path, entry) = (Some(archive), Some(e)),
            FileOrigin::Remote { remote: r, from_glob: g } => (remote, from_glob) = (Some(r), g),
            FileOrigin::RemoteCopy { dir } => copy = Some(dir),
        }
        LogFileRepr {
            file_id: file.file_id,
            display_name: file.display_name,
            path,
            added_seq: file.added_seq,
            markers: file.markers,
            remote,
            entry,
            from_glob,
            copy,
        }
    }
}

impl LogFile {
    fn new(file_id: String, display_name: String, origin: FileOrigin) -> Self {
        Self { file_id, display_name, origin, added_seq: 0, markers: Vec::new(), generation: 0 }
    }

    /// A file on a Server. Its identity is the Server and the path; it is
    /// shown as `<server>:<path>`.
    pub fn remote(server_id: &str, server_name: &str, path: &str) -> Self {
        Self::new(
            format!("remote:{server_id}:{path}"),
            format!("{server_name}:{path}"),
            FileOrigin::Remote { remote: RemoteRef::file(server_id, path), from_glob: None },
        )
    }

    /// Whether the file is a Remote Command.
    fn is_remote_command(&self) -> bool {
        matches!(&self.origin, FileOrigin::Remote { remote, .. } if remote.is_command())
    }

    /// Build a file from a filesystem path: id and display name come from it.
    pub fn from_path(path: &str) -> Self {
        let display_name = local_path::file_name(path, PathStyle::native()).unwrap_or(path).to_string();
        Self::new(path.to_string(), display_name, FileOrigin::Disk { path: path.to_string() })
    }

    /// A file inside an Archive. Its identity is the Archive and the entry;
    /// it is shown as `<archive name> › <entry>` (a lone `.gz` shows its
    /// name without `.gz`).
    fn from_archive_entry(archive: &str, entry: &str) -> Self {
        let archive_path = Path::new(archive);
        let archive_name = local_path::file_name(archive, PathStyle::native()).unwrap_or(archive).to_string();
        let lone_gz = crate::archive::SINGLE_SUFFIXES.iter().any(|s| archive_name.ends_with(s)) && entry == crate::archive::gz_entry_name(archive_path);
        Self::new(
            format!("{archive}!/{entry}"),
            if lone_gz { entry.to_string() } else { format!("{archive_name} › {entry}") },
            FileOrigin::ArchiveEntry { archive: archive.to_string(), entry: entry.to_string() },
        )
    }

    /// How many Generations back a line read in `generation` is.
    pub(crate) fn generations_ago(&self, generation: u32) -> u32 {
        self.generation.saturating_sub(generation)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LogSpaceKind {
    /// A fixed import: files on disk, Archive Entries and Remote Copies,
    /// shown as they are on disk; read-only. Saved as `Imported` before.
    #[serde(alias = "Imported")]
    Static,
    /// Local files and Remote Files, followed as they are written;
    /// read-only. Saved as `Remote` before.
    #[serde(alias = "Remote")]
    Live,
}

/// How the files of a Log Space are ordered everywhere: sidebar, File
/// Sections, and the tie-break for equal timestamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FileOrder {
    #[default]
    Added,
    Name,
}

/// The view a Log Space is shown in: the Parsed View only (ADR-0018). Kept
/// so a saved view that names it still reads; `Raw`, from before the Raw
/// View was dropped, reads as `Parsed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ViewMode {
    #[default]
    #[serde(alias = "Raw")]
    Parsed,
}

/// Why a Log Space name was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceNameError {
    Blank,
    Duplicate,
}

/// An operation was attempted on the wrong kind of Log Space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoveFileError {
    NotFound,
}

/// What to import into a Static Log Space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportSource {
    Disk(String),
    Entry { archive: String, entry: String },
}

impl ImportSource {
    fn to_file(&self) -> LogFile {
        match self {
            ImportSource::Disk(path) => LogFile::from_path(path),
            ImportSource::Entry { archive, entry } => LogFile::from_archive_entry(archive, entry),
        }
    }
}

/// Outcome of importing files into a Static or Live Log Space.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportOutcome {
    /// `file_id`s of the files that were added.
    added: Vec<String>,
    /// Paths skipped because the space already holds them.
    skipped: Vec<String>,
    /// Archive Entries left out of a Live Log Space: only a Static one
    /// holds them.
    static_only: Vec<String>,
}

/// A glob on one Server, kept by a Remote Log Space: the files matching it,
/// including those that appear later, are the space's Remote Files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveGlob {
    pub(crate) glob_id: String,
    pub(crate) server_id: String,
    /// Absolute folder; the glob is only in the file name.
    pub(crate) dir: String,
    pub(crate) pattern: String,
    /// Paths the user removed from the glob: it does not add them again.
    #[serde(default)]
    pub(crate) excluded: Vec<String>,
    /// The user stopped watching: no new file is added.
    #[serde(default)]
    pub(crate) stopped: bool,
}

impl LiveGlob {
    pub(crate) fn path_of(&self, name: &str) -> String {
        crate::remote::browse::join(&self.dir, name)
    }
}

/// What an edit of a Live Glob does to its files, decided from the folder's
/// listing (see `remote::glob_plan::plan_glob_edit`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobEditPlan {
    /// Paths of the files to add.
    pub(crate) add: Vec<String>,
    /// Paths of the glob's files that stop matching.
    pub(crate) remove: Vec<String>,
    /// Paths of the glob's files that go on as they are.
    pub(crate) keep: Vec<String>,
}

/// Why a Live Glob was not added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddGlobError {
    WrongKind,
    /// The space already has a Live Glob with this Server and pattern.
    Duplicate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogSpace {
    pub(crate) id: String,
    pub(crate) name: String,
    kind: LogSpaceKind,
    #[serde(default)]
    file_order: FileOrder,
    #[serde(deserialize_with = "read_files")]
    pub files: Vec<LogFile>,
    /// The Live Globs of a Remote Log Space.
    #[serde(default)]
    globs: Vec<LiveGlob>,
    /// The Filter shared by every file in the Log Space's Parsed View.
    #[serde(default)]
    filter: FilterState,
    /// The separate Filter of each File View.
    #[serde(default)]
    file_filters: HashMap<String, FilterState>,
    /// The user closed the hint that Detected Fields are there to turn on.
    #[serde(default)]
    detected_hint_dismissed: bool,
    /// The Log Name Column is shown (in the Canvas and the Focus Pane).
    #[serde(default)]
    log_name_column: bool,
    /// Next `added_seq` to hand out.
    #[serde(default)]
    next_seq: u64,
}

impl LogSpace {
    pub fn new(id: String, name: String, kind: LogSpaceKind) -> Self {
        Self {
            id,
            name,
            kind,
            file_order: FileOrder::Added,
            files: Vec::new(),
            globs: Vec::new(),
            filter: FilterState::default(),
            file_filters: HashMap::new(),
            detected_hint_dismissed: false,
            log_name_column: false,
            next_seq: 1,
        }
    }

    pub(crate) fn file(&self, file_id: &str) -> Option<&LogFile> {
        self.files.iter().find(|f| f.file_id == file_id)
    }

    fn has_file(&self, file_id: &str) -> bool {
        self.file(file_id).is_some()
    }

    fn take_seq(&mut self) -> u64 {
        let seq = self.next_seq.max(self.files.iter().map(|f| f.added_seq + 1).max().unwrap_or(1));
        self.next_seq = seq + 1;
        seq
    }

    pub fn ordered_files(&self) -> Vec<&LogFile> {
        let mut files: Vec<&LogFile> = self.files.iter().collect();
        match self.file_order {
            FileOrder::Added => files.sort_by_key(|f| f.added_seq),
            FileOrder::Name => files.sort_by(|a, b| {
                a.display_name
                    .to_lowercase()
                    .cmp(&b.display_name.to_lowercase())
                    .then(a.added_seq.cmp(&b.added_seq))
            }),
        }
        files
    }

    /// Import files by path into an Imported Log Space. Paths the space
    /// already holds are skipped and reported.
    pub fn add_imported_files(&mut self, paths: &[String]) -> Result<ImportOutcome, WrongKind> {
        let sources: Vec<ImportSource> = paths.iter().cloned().map(ImportSource::Disk).collect();
        self.add_imported_sources(&sources)
    }

    /// Import files and Archive Entries into a Static Log Space, or files on
    /// disk into a Live one (its Archive Entries are left out). A source the
    /// space already holds (same path, or same Archive and entry) is skipped
    /// and reported by name.
    fn add_imported_sources(&mut self, sources: &[ImportSource]) -> Result<ImportOutcome, WrongKind> {
        let mut outcome = ImportOutcome::default();
        for source in sources {
            let mut file = source.to_file();
            if self.kind == LogSpaceKind::Live && matches!(source, ImportSource::Entry { .. }) {
                outcome.static_only.push(file.display_name.clone());
                continue;
            }
            if self.has_file(&file.file_id) {
                outcome.skipped.push(match source {
                    ImportSource::Disk(path) => path.clone(),
                    ImportSource::Entry { .. } => file.display_name.clone(),
                });
                continue;
            }
            file.added_seq = self.take_seq();
            outcome.added.push(file.file_id.clone());
            self.files.push(file);
        }
        Ok(outcome)
    }

    /// Add a Live Glob on a Server: `dir` is an existing folder and `pattern`
    /// has the glob characters. Returns its id.
    pub fn add_live_glob(&mut self, server_id: &str, dir: &str, pattern: &str) -> Result<String, AddGlobError> {
        if self.kind != LogSpaceKind::Live {
            return Err(AddGlobError::WrongKind);
        }
        if self.globs.iter().any(|g| g.server_id == server_id && g.dir == dir && g.pattern == pattern) {
            return Err(AddGlobError::Duplicate);
        }
        let glob_id = format!("glob-{}", self.take_seq());
        self.globs.push(LiveGlob {
            glob_id: glob_id.clone(),
            server_id: server_id.to_string(),
            dir: dir.to_string(),
            pattern: pattern.to_string(),
            excluded: Vec::new(),
            stopped: false,
        });
        Ok(glob_id)
    }

    fn glob_mut(&mut self, glob_id: &str) -> Option<&mut LiveGlob> {
        self.globs.iter_mut().find(|g| g.glob_id == glob_id)
    }

    /// The one Device this Log Space listens to: the Server of its Remote
    /// Files, Remote Commands and Live Globs, leaving out the member
    /// `except` (a `file_id` or `glob_id`). `None` while it has none.
    pub fn device(&self, except: Option<&str>) -> Option<&str> {
        self.files
            .iter()
            .filter(|f| except != Some(f.file_id.as_str()))
            .filter_map(|f| match &f.origin {
                FileOrigin::Remote { remote, .. } => Some(remote.server_id.as_str()),
                _ => None,
            })
            .chain(self.globs.iter().filter(|g| except != Some(g.glob_id.as_str())).map(|g| g.server_id.as_str()))
            .next()
    }

    /// Remove a file from the space: it only drops it from the list.
    pub fn remove_file(&mut self, file_id: &str) -> Result<LogFile, RemoveFileError> {
        let pos = self
            .files
            .iter()
            .position(|f| f.file_id == file_id)
            .ok_or(RemoveFileError::NotFound)?;
        self.forget_file_view(file_id);
        let file = self.files.remove(pos);
        // A file the user takes out of a Live Glob is not added again by it.
        if let FileOrigin::Remote { remote, from_glob: Some(glob_id) } = &file.origin
            && let Some(path) = remote.path()
        {
            if let Some(glob) = self.glob_mut(glob_id) {
                if !glob.excluded.iter().any(|p| p == path) {
                    glob.excluded.push(path.to_string());
                }
            }
        }
        Ok(file)
    }

    /// Forget what the File View of `file_id` kept: its Filter.
    fn forget_file_view(&mut self, file_id: &str) {
        self.file_filters.remove(file_id);
    }
}

/// Validate a Log Space name against the other names in the Project.
pub fn validate_space_name<'a>(
    name: &str,
    existing: impl IntoIterator<Item = &'a str>,
) -> Result<String, SpaceNameError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(SpaceNameError::Blank);
    }
    if existing.into_iter().any(|n| n == trimmed) {
        return Err(SpaceNameError::Duplicate);
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_view_mode_reads_parsed_and_raw_as_parsed() {
        assert_eq!(serde_json::from_str::<ViewMode>(r#""Parsed""#).unwrap(), ViewMode::Parsed);
        assert_eq!(serde_json::from_str::<ViewMode>(r#""Raw""#).unwrap(), ViewMode::Parsed);
        assert_eq!(serde_json::to_string(&ViewMode::Parsed).unwrap(), r#""Parsed""#);
    }

    #[test]
    fn a_saved_log_space_with_dropped_fields_still_loads() {
        // Written when a Log Space kept Focus Tabs and its last View Mode.
        let old = r#"{"id":"p--a","name":"a","kind":"Imported","files":[],"focus":{"tabs":[]},"file_focus":{},"last_mode":"Raw"}"#;
        let space: LogSpace = serde_json::from_str(old).unwrap();
        assert_eq!(space.kind, LogSpaceKind::Static);
        assert_eq!(space.name, "a");
    }

    /// A file as an older version saved it, with its origin in optional fields.
    fn saved(origin: &str) -> String {
        format!(r#"{{"file_id":"f1","display_name":"app.log","added_seq":3,"markers":[],{origin}}}"#)
    }

    /// Reads a saved file, checks its origin, and that it is written back in
    /// the same flat shape (what older versions read).
    fn reads_as(json: &str, origin: FileOrigin) {
        let file: LogFile = serde_json::from_str(json).unwrap();
        assert_eq!(file.origin, origin);
        assert_eq!((file.file_id.as_str(), file.display_name.as_str(), file.added_seq), ("f1", "app.log", 3));
        let written = serde_json::to_value(&file).unwrap();
        let mut expected: serde_json::Value = serde_json::from_str(json).unwrap();
        for key in ["path", "remote", "entry", "from_glob"] {
            expected.as_object_mut().unwrap().entry(key).or_insert(serde_json::Value::Null);
        }
        assert_eq!(written, expected, "written in the shape it was read in");
        assert_eq!(serde_json::from_value::<LogFile>(written).unwrap(), file, "round-trips");
    }

    #[test]
    fn a_saved_file_on_disk_reads_as_disk() {
        reads_as(&saved(r#""path":"/var/log/app.log","remote":null,"entry":null,"from_glob":null"#), FileOrigin::Disk { path: "/var/log/app.log".into() });
        // Written before `remote`, `entry` and `from_glob` were there.
        reads_as(&saved(r#""path":"/var/log/app.log""#), FileOrigin::Disk { path: "/var/log/app.log".into() });
    }

    #[test]
    fn a_saved_archive_entry_reads_as_an_archive_entry() {
        reads_as(
            &saved(r#""path":"/tmp/logs.zip","remote":null,"entry":"a/app.log","from_glob":null"#),
            FileOrigin::ArchiveEntry { archive: "/tmp/logs.zip".into(), entry: "a/app.log".into() },
        );
    }

    #[test]
    fn a_saved_remote_file_reads_as_remote() {
        let remote = RemoteRef::file("srv-1", "/var/log/app.log");
        reads_as(
            &saved(r#""path":null,"remote":{"server_id":"srv-1","target":{"File":{"path":"/var/log/app.log"}}},"entry":null,"from_glob":null"#),
            FileOrigin::Remote { remote: remote.clone(), from_glob: None },
        );
        // The older form of the Remote File, a `path` and no `target`, reads too.
        let old: LogFile = serde_json::from_str(&saved(r#""path":null,"remote":{"server_id":"srv-1","path":"/var/log/app.log"}"#)).unwrap();
        assert_eq!(old.origin, FileOrigin::Remote { remote, from_glob: None });
    }

    #[test]
    fn a_saved_remote_file_of_a_live_glob_keeps_its_glob() {
        reads_as(
            &saved(r#""path":null,"remote":{"server_id":"srv-1","target":{"File":{"path":"/var/log/app.log"}}},"entry":null,"from_glob":"glob-2""#),
            FileOrigin::Remote { remote: RemoteRef::file("srv-1", "/var/log/app.log"), from_glob: Some("glob-2".into()) },
        );
    }

    #[test]
    fn a_saved_remote_command_reads_as_remote_and_drops_its_markers_in_a_space() {
        let command = r#""path":null,"remote":{"server_id":"srv-1","target":{"Command":{"command":"journalctl -f","preset":null,"restart_on_exit":false}}},"entry":null,"from_glob":null"#;
        let remote = RemoteRef {
            server_id: "srv-1".into(),
            target: RemoteTarget::Command { command: "journalctl -f".into(), preset: None, restart_on_exit: false, packages: Vec::new() },
            start_time: None,
        };
        reads_as(&saved(command), FileOrigin::Remote { remote, from_glob: None });
        let marked = saved(command).replace(r#""markers":[]"#, r##""markers":[{"line":1,"range":{"start":0,"end":2},"color":{"Custom":"#ff0000"}}]"##);
        assert_eq!(serde_json::from_str::<LogFile>(&marked).unwrap().markers.len(), 1);
        let space: LogSpace = serde_json::from_str(&format!(r#"{{"id":"s","name":"s","kind":"Live","files":[{marked}]}}"#)).unwrap();
        assert!(space.files[0].markers.is_empty());
    }

    #[test]
    fn a_saved_remote_copy_reads_as_a_remote_copy() {
        reads_as(
            &saved(r#""path":null,"remote":null,"entry":null,"from_glob":null,"copy":"/data/copies/c-1""#),
            FileOrigin::RemoteCopy { dir: "/data/copies/c-1".into() },
        );
    }

    #[test]
    fn a_saved_file_with_no_origin_is_left_out_of_its_space() {
        let none = saved(r#""path":null,"remote":null,"entry":null,"from_glob":null"#);
        assert!(serde_json::from_str::<LogFile>(&none).is_err());
        let disk = saved(r#""path":"/var/log/app.log""#);
        let space: LogSpace = serde_json::from_str(&format!(r#"{{"id":"s","name":"s","kind":"Static","files":[{none},{disk}]}}"#)).unwrap();
        assert_eq!(space.files.len(), 1);
    }

    #[test]
    fn a_file_taken_out_of_a_live_glob_is_excluded_from_it() {
        let mut space = LogSpace::new("s".into(), "s".into(), LogSpaceKind::Live);
        let glob = space.add_live_glob("srv-1", "/var/log", "*.log").unwrap();
        let mut file = LogFile::remote("srv-1", "srv-1", "/var/log/app.log");
        file.origin = FileOrigin::Remote { remote: RemoteRef::file("srv-1", "/var/log/app.log"), from_glob: Some(glob.clone()) };
        let id = file.file_id.clone();
        space.files.push(file);
        space.remove_file(&id).unwrap();
        assert_eq!(space.globs[0].excluded, vec!["/var/log/app.log".to_string()]);
    }
}
