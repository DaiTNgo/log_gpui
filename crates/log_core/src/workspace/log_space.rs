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

/// A log file belonging to a Log Space. The file on disk is never modified
/// or deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogFile {
    /// Stable identifier, unique within the Project.
    pub file_id: String,
    /// Name shown in tabs, the sidebar and the Source Column.
    pub display_name: String,
    /// Absolute path on disk.
    pub path: Option<String>,
    /// Sequence number at which the file was added to its Log Space.
    #[serde(default)]
    pub added_seq: u64,
    /// The colors painted on text, remembered automatically.
    #[serde(default, deserialize_with = "read_markers")]
    pub markers: Vec<StoredMarker>,
    /// Where a Remote File is: its Server and path on it.
    #[serde(default)]
    pub remote: Option<RemoteRef>,
    /// For an Archive Entry, its path inside the Archive at `path`.
    #[serde(default)]
    pub entry: Option<String>,
    /// The Live Glob that brought a Remote File in (`None` when it was added
    /// by its path).
    #[serde(default)]
    pub from_glob: Option<String>,
    /// For a Remote Copy, the folder in the app's data folder that holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<String>,
    /// The file's current Generation, counted from 0 each time it is opened
    /// and raised on every rotation, truncation or deletion.
    #[serde(skip)]
    pub generation: u32,
}

impl LogFile {
    /// A file on a Server. Its identity is the Server and the path; it is
    /// shown as `<server>:<path>`.
    pub fn remote(server_id: &str, server_name: &str, path: &str) -> Self {
        Self {
            file_id: format!("remote:{server_id}:{path}"),
            display_name: format!("{server_name}:{path}"),
            path: None,
            added_seq: 0,
            markers: Vec::new(),
            remote: Some(RemoteRef::file(server_id, path)),
            entry: None,
            from_glob: None,
            copy: None,
            generation: 0,
        }
    }

    /// Whether the file is a Remote Command.
    fn is_remote_command(&self) -> bool {
        self.remote.as_ref().is_some_and(RemoteRef::is_command)
    }

    /// Build a file from a filesystem path: id and display name come from it.
    pub fn from_path(path: &str) -> Self {
        let display_name = local_path::file_name(path, PathStyle::native()).unwrap_or(path).to_string();
        Self {
            file_id: path.to_string(),
            display_name,
            path: Some(path.to_string()),
            added_seq: 0,
            markers: Vec::new(),
            remote: None,
            entry: None,
            from_glob: None,
            copy: None,
            generation: 0,
        }
    }

    /// A file inside an Archive. Its identity is the Archive and the entry;
    /// it is shown as `<archive name> › <entry>` (a lone `.gz` shows its
    /// name without `.gz`).
    fn from_archive_entry(archive: &str, entry: &str) -> Self {
        let archive_path = Path::new(archive);
        let archive_name = local_path::file_name(archive, PathStyle::native()).unwrap_or(archive).to_string();
        let lone_gz = crate::archive::SINGLE_SUFFIXES.iter().any(|s| archive_name.ends_with(s)) && entry == crate::archive::gz_entry_name(archive_path);
        Self {
            file_id: format!("{archive}!/{entry}"),
            display_name: if lone_gz { entry.to_string() } else { format!("{archive_name} › {entry}") },
            path: Some(archive.to_string()),
            added_seq: 0,
            markers: Vec::new(),
            remote: None,
            entry: Some(entry.to_string()),
            from_glob: None,
            copy: None,
            generation: 0,
        }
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
            .filter_map(|f| f.remote.as_ref().map(|r| r.server_id.as_str()))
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
        if let (Some(glob_id), Some(path)) =
            (file.from_glob.as_deref(), file.remote.as_ref().and_then(|r| r.path()))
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
}
