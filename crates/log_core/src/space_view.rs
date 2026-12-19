//! Building what a Log Space or a File View shows: each file is parsed on its
//! own, then the rows of a Log Space are put in the order of its Row Order
//! (merged by timestamp, one file after another, or Rotation Chains in file
//! order merged by timestamp with the other files).

use crate::archive::{FileSource, read_source};
use crate::column::FieldMaxChars;
use crate::filter_index::{FilterIndex, SpaceIndex, ViewIndex};
use crate::index::view_rows::ViewRows;
use crate::model::LogEntry;
use crate::text_metrics::text_cells;
use crate::view_data::{ViewData, ViewFile};
use crate::marker::TextMarker;
use crate::workspace::log_space::{FileOrigin, LogFile};
use crate::live::BreakMark;
use crate::index::meta::{LineMeta, NO_TIME};
use crate::index::view_rows::{pack, unpack};
use crate::row_order::{RotationNumbering, RowOrder};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;


/// One file, cached by `file_id`: read through its Line Index, so its text
/// stays where it is (on disk, in a Remote Cache, or the bytes it was made
/// from) and its rows are read again when shown.
#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub max_chars: FieldMaxChars,
    /// Breaks of a live file, by position of the line they are drawn above.
    pub raw_breaks: Arc<BTreeMap<usize, Arc<BreakMark>>>,
    /// Why the file could not be read; it then counts as empty.
    pub load_error: Option<String>,
    /// Id of the Log Format the entries were read with (`None`: Auto-detect).
    pub format_id: Option<String>,
    /// The file's Line Index.
    pub indexed: Option<Arc<crate::index::file::IndexedFile>>,
}

impl ParsedFile {
    /// The lines of `bytes`, kept in memory, read through a Line Index.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let source = Arc::new(crate::index::BytesSource::new(bytes.to_vec()));
        let file = crate::index::file::IndexedFile::index_now(source, Default::default())
            .expect("bytes in memory are always read");
        Self::from_indexed(file)
    }

    /// A file read through its Line Index.
    pub fn from_indexed(file: crate::index::file::IndexedFile) -> Self {
        let max_chars = file.indexed.data.read().max_chars.clone();
        Self { max_chars, indexed: Some(Arc::new(file)), ..Self::empty() }
    }

    /// Where the file's entries are.
    pub fn file_entries(&self) -> crate::view_data::FileEntries<'_> {
        match &self.indexed {
            Some(file) => crate::view_data::FileEntries::Indexed(file),
            None => crate::view_data::FileEntries::Empty,
        }
    }

    /// The number of lines.
    pub fn len(&self) -> usize {
        self.indexed.as_ref().map_or(0, |f| f.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Entry `n` (0-based), read through the Line Index.
    pub fn entry(&self, n: usize) -> Option<Arc<LogEntry>> {
        self.indexed.as_ref()?.entry(n)
    }

    /// The entries of lines `lines` (0-based), read in one go where the
    /// cache lacks them (`IndexedFile::entries_in`); `None` past the end.
    pub fn entries_in(&self, lines: std::ops::Range<usize>) -> Vec<Option<Arc<LogEntry>>> {
        match &self.indexed {
            Some(file) => file.entries_in(lines),
            None => lines.map(|_| None).collect(),
        }
    }

    /// The text of line `n` (0-based).
    pub fn line(&self, n: usize) -> Option<crate::text::Text> {
        self.indexed.as_ref()?.line(n)
    }

    /// The entries of lines `lines`, parsed now without the Row Cache
    /// (`IndexedFile::parse_uncached`).
    pub fn parse_uncached(&self, lines: std::ops::Range<usize>) -> Vec<LogEntry> {
        match &self.indexed {
            Some(file) => file.parse_uncached(lines),
            None => Vec::new(),
        }
    }

    /// The bytes of lines `lines` as one block (`IndexedFile::raw_block`).
    pub fn raw_block(&self, lines: std::ops::Range<usize>, buf: &mut Vec<u8>, lens: &mut Vec<u32>) -> usize {
        match &self.indexed {
            Some(file) => file.raw_block(lines, buf, lens),
            None => {
                buf.clear();
                lens.clear();
                0
            }
        }
    }

    /// The text of lines `lines` and whether each is a Continuation Line,
    /// read with no parsing and no Row Cache (`IndexedFile::raw_lines`).
    pub fn raw_lines(&self, lines: std::ops::Range<usize>, each: &mut dyn FnMut(usize, &str, bool)) {
        if let Some(file) = &self.indexed {
            file.raw_lines(lines, each);
        }
    }

    /// Scans `range` directly from the underlying source without touching the
    /// Row Cache or full entry parser. Returns `None` if `cancel` is set.
    pub fn scan_raw(
        &self,
        range: std::ops::Range<usize>,
        cancel: &std::sync::atomic::AtomicBool,
        on_lines: &(dyn Fn(usize) + Sync),
        pred: &(dyn Fn(&str) -> bool + Sync),
    ) -> Option<Vec<usize>> {
        match &self.indexed {
            Some(file) => file.scan_raw(range, cancel, on_lines, pred),
            None => Some(Vec::new()),
        }
    }

    /// Scans sorted line numbers `lines` directly from the underlying source
    /// without touching the Row Cache or full entry parser. Returns `None` if
    /// `cancel` is set.
    pub fn scan_selected_raw(
        &self,
        lines: &[usize],
        cancel: &std::sync::atomic::AtomicBool,
        on_lines: &(dyn Fn(usize) + Sync),
        pred: &(dyn Fn(&str) -> bool + Sync),
    ) -> Option<Vec<usize>> {
        match &self.indexed {
            Some(file) => file.scan_selected_raw(lines, cancel, on_lines, pred),
            None => Some(Vec::new()),
        }
    }

    /// Every entry, read now and copied: for tests and small files only.
    pub fn entries(&self) -> Vec<LogEntry> {
        (0..self.len()).filter_map(|n| self.entry(n)).map(|e| (*e).clone()).collect()
    }

    /// Every line's text, read now: for tests and small files only.
    pub fn lines(&self) -> Vec<crate::text::Text> {
        (0..self.len()).filter_map(|n| self.line(n)).collect()
    }

    /// Move the Breaks at line positions `from` and below by `by` lines;
    /// Breaks that move below position 0 are dropped.
    pub fn shift_breaks_from(&mut self, from: usize, by: isize) {
        let moved: Vec<(usize, Arc<BreakMark>)> = std::mem::take(Arc::make_mut(&mut self.raw_breaks))
            .into_iter()
            .collect();
        for (pos, mark) in moved {
            let pos = if pos >= from { pos as isize + by } else { pos as isize };
            if pos >= 0 {
                Arc::make_mut(&mut self.raw_breaks).insert(pos as usize, mark);
            }
        }
    }

    pub fn from_text(text: &str) -> Self {
        Self::from_bytes(text.as_bytes())
    }

    /// The file at `path`, read through its Line Index where it is.
    pub fn from_path(path: &Path) -> std::io::Result<Self> {
        let source = Arc::new(crate::index::DiskSource::on_demand(path, crate::index::HandleBudget::shared()));
        let file = crate::index::file::IndexedFile::index_now(source, Default::default()).map_err(std::io::Error::other)?;
        Ok(Self::from_indexed(file))
    }

    pub fn from_source(source: FileSource) -> std::io::Result<Self> {
        match source {
            FileSource::Disk(path) => Self::from_path(path),
            other => Ok(Self::from_bytes(&read_source(other)?)),
        }
    }

    /// A file with no lines.
    pub fn empty() -> Self {
        Self {
            max_chars: FieldMaxChars::default(),
            raw_breaks: Arc::default(),
            load_error: None,
            format_id: None,
            indexed: None,
        }
    }

    /// An empty file that could not be read, and why.
    pub fn failed(error: String) -> Self {
        Self { load_error: Some(error), ..Self::empty() }
    }
}

/// What the canvas shows instead of rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmptyCanvas {
    /// No Log Space or File View is open.
    NoLogSpace,
    /// The open Log Space has no files; `can_add` when files can be added
    /// to it from here (an Imported Log Space).
    NoFiles { can_add: bool },
    /// Every Source File of the open view failed to load: why, per file.
    LoadFailed { errors: Vec<String> },
    /// The view's files are being read: each name with how far, in percent.
    Reading { files: Vec<(String, u8)> },
}

impl EmptyCanvas {
    pub fn title(&self) -> &'static str {
        match self {
            Self::NoLogSpace => "No Log Space open",
            Self::NoFiles { .. } => "This Log Space has no files",
            Self::LoadFailed { .. } => "The log could not be read",
            Self::Reading { .. } => "Reading the log",
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::NoLogSpace => {
                "A Log Space groups log files and reads them as one timeline, merged by timestamp.".into()
            }
            Self::NoFiles { can_add: true } => "Add log files to read them here as one timeline.".into(),
            Self::NoFiles { can_add: false } => "Its lines show here once it has files.".into(),
            Self::LoadFailed { errors } => errors.join("\n"),
            Self::Reading { files } => {
                files.iter().map(|(name, percent)| format!("{name} · {percent}%")).collect::<Vec<_>>().join("\n")
            }
        }
    }
}

/// What the canvas shows for one view.
#[derive(Debug, Clone, Default)]
pub struct BuiltView {
    pub view: ViewData,
    pub index: ViewIndex,
    pub max_chars: FieldMaxChars,
    /// `file_id`s of the files with no timestamp at all.
    pub no_timestamp_files: Vec<String>,
}

impl BuiltView {
    /// The rows with what the view adds to them, copied (for tests).
    #[doc(hidden)]
    pub fn materialize(&self, parsed: &HashMap<String, ParsedFile>) -> Vec<LogEntry> {
        crate::view_data::materialize(&self.view.bind(parsed))
    }
}

/// Merge the files of a Log Space by timestamp, given in its display order
/// (`LogSpace::ordered_files`) each with its read lines; look up the files'
/// Markers and detect the Filter columns on the merged rows. No line is
/// copied: the rows point into the files' `ParsedFile`s.
pub fn build_space_view(files: &[(&LogFile, &ParsedFile)]) -> BuiltView {
    build_space_view_ordered(files, &[], RowOrder::Time, RotationNumbering::default())
}

/// [`build_space_view`] with a Clock Offset per file (`offsets_us[i]` µs for
/// file `i`, in the same order; a file past the end of the list has none):
/// the rows are ordered by the time in the file plus its offset, and the
/// view's times (`ViewIndex::ts`, Time Range) are those adjusted times. The
/// lines' own timestamps are not changed.
pub fn build_space_view_with_offsets(files: &[(&LogFile, &ParsedFile)], offsets_us: &[i64]) -> BuiltView {
    build_space_view_ordered(files, offsets_us, RowOrder::Time, RotationNumbering::default())
}

/// The rows of a Log Space in the order `order` gives. `files` are in the
/// Log Space's file order (a custom order included), which this does not
/// change:
/// - [`RowOrder::Time`]: merged by timestamp plus the file's Clock Offset
///   (`offsets_us`, as [`build_space_view_with_offsets`]); ties go to the
///   file placed first, then to the line;
/// - [`RowOrder::File`]: one file after another, each in its line order;
///   `offsets_us` is ignored;
/// - [`RowOrder::Auto`]: each Rotation Chain (`rotation_chains`, ordered by
///   `numbering`) is one file after another, and the chains and the other
///   files are merged by timestamp; ties go to the lane placed first;
///   `offsets_us` is ignored;
/// - [`RowOrder::Received`] is not built here (a Live Log Space builds it
///   from the order its lines came in): it is read as Time.
///
/// The Filter columns are those of the rows as they come, in time order or
/// not.
pub fn build_space_view_ordered(
    files: &[(&LogFile, &ParsedFile)],
    offsets_us: &[i64],
    order: RowOrder,
    numbering: RotationNumbering,
) -> BuiltView {
    build_space_view_listed(files, offsets_us, order, numbering, &[])
}

/// [`build_space_view_ordered`] for files whose order is the user's own
/// (`listed`: the places of `files` in the order they are listed in, as
/// dragged; empty, or not each place once: the order they are given in).
/// File order puts the files one after another as listed, Auto places its
/// lanes by it, and two lines with the same time go to the file listed
/// first. The rows still name the files by their place in `files`.
pub fn build_space_view_listed(
    files: &[(&LogFile, &ParsedFile)],
    offsets_us: &[i64],
    order: RowOrder,
    numbering: RotationNumbering,
    listed: &[usize],
) -> BuiltView {
    let (logs, parsed_of): (Vec<&LogFile>, Vec<&ParsedFile>) = files.iter().copied().unzip();
    let listed = valid_listing(listed, logs.len());
    // The files as listed, to merge them in that order; the rows are put back to their places below.
    let (p_logs, p_parsed): (Vec<&LogFile>, Vec<&ParsedFile>) = match &listed {
        Some(l) => (l.iter().map(|&i| logs[i]).collect(), l.iter().map(|&i| parsed_of[i]).collect()),
        None => (logs.clone(), parsed_of.clone()),
    };
    // Each file's Clock Offset, by its place.
    let offsets_us: Vec<i64> = if order == RowOrder::Time || order == RowOrder::Received {
        (0..logs.len()).map(|i| offsets_us.get(i).copied().unwrap_or(0)).collect()
    } else {
        Vec::new()
    };
    let (rows, no_timestamp) = match order {
        RowOrder::Time | RowOrder::Received => {
            let p_offsets: Vec<i64> = match &listed {
                Some(l) => l.iter().map(|&i| offsets_us[i]).collect(),
                None => offsets_us.clone(),
            };
            merge_by_meta(&p_parsed, &p_offsets)
        }
        RowOrder::File => merge_in_file_order(&p_parsed),
        RowOrder::Auto => {
            let lanes = file_lanes(&p_logs, numbering);
            merge_auto(&p_parsed, &lanes)
        }
    };
    let (rows, no_timestamp) = match &listed {
        Some(l) => (put_back(rows, l), no_timestamp.into_iter().map(|f| l[f]).collect()),
        None => (rows, no_timestamp),
    };
    let mut view = ViewData { rows, files: logs.iter().map(|f| ViewFile::new(&f.file_id, Some(&f.display_name))).collect() };
    view.set_markers(logs.iter().copied());

    let field_order = union_field_names(&parsed_of);
    let index = merge_filter_indexes(&logs, &parsed_of, &view.rows, &field_order, &no_timestamp, &offsets_us);
    let max_chars = merged_max_chars(&logs, &parsed_of);
    BuiltView {
        view,
        index,
        max_chars,
        no_timestamp_files: no_timestamp.iter().map(|i| logs[*i].file_id.clone()).collect(),
    }
}

/// `listed` when it holds each place `0..n` once and is not just `0..n`.
fn valid_listing(listed: &[usize], n: usize) -> Option<Vec<usize>> {
    if listed.len() != n || listed.iter().copied().eq(0..n) {
        return None;
    }
    let mut seen = vec![false; n];
    for &i in listed {
        if i >= n || std::mem::replace(&mut seen[i], true) {
            return None;
        }
    }
    Some(listed.to_vec())
}

/// `rows`, made over the files as listed (place `k` is file `listed[k]`),
/// over the files by their own places.
fn put_back(rows: ViewRows, listed: &[usize]) -> ViewRows {
    match rows {
        ViewRows::File { .. } => rows,
        ViewRows::Merged(merged) => ViewRows::merged(
            merged
                .iter()
                .map(|&row| {
                    let (file, line) = unpack(row);
                    pack(listed[file], line)
                })
                .collect(),
        ),
    }
}

/// The name of a Source File that tells which log it is a rotation of: its
/// path for a file on disk (so two folders' `app.log` are two logs), else
/// its display name (`<server>:<path>`, `<archive> › <entry>`).
pub fn rotation_name_of(file: &LogFile) -> &str {
    match &file.origin {
        FileOrigin::Disk { path } => path,
        _ => &file.display_name,
    }
}

/// The Rotation Chains among `files` (see
/// [`rotation_name::rotation_chains`](crate::rotation_name::rotation_chains)),
/// by place in `files`: each chain has two files or more, the oldest first.
pub fn file_rotation_chains(files: &[&LogFile], numbering: RotationNumbering) -> Vec<Vec<usize>> {
    let names: Vec<&str> = files.iter().map(|f| rotation_name_of(f)).collect();
    crate::rotation_name::rotation_chains(&names, numbering)
}

/// Every file of `files` in one lane: a Rotation Chain together, the oldest
/// first, and any other file alone; the lanes in the order of their first
/// file (`rotation_name::rotation_lanes`).
fn file_lanes(files: &[&LogFile], numbering: RotationNumbering) -> Vec<Vec<usize>> {
    let names: Vec<&str> = files.iter().map(|f| rotation_name_of(f)).collect();
    crate::rotation_name::rotation_lanes(&names, numbering)
}

/// The Filter columns of a Log Space's `files` (in its display order, each
/// with its read lines) over the rows `rows`, built from its files' own;
/// `untimed` are the files (by place) with no timestamp at all.
pub fn space_index(files: &[(&LogFile, &ParsedFile)], rows: &ViewRows, untimed: &[usize]) -> ViewIndex {
    let (logs, parsed_of): (Vec<&LogFile>, Vec<&ParsedFile>) = files.iter().copied().unzip();
    let field_order = union_field_names(&parsed_of);
    merge_filter_indexes(&logs, &parsed_of, rows, &field_order, untimed, &[])
}

/// The fields of the files by name, the first file's order first (as
/// `timeline::union_field_names`): a file read through its Line Index gives
/// its Filter columns' fields, which are in the order they first show.
fn union_field_names(files: &[&ParsedFile]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut names = Vec::new();
    for file in files {
        let Some(indexed) = &file.indexed else { continue };
        let in_file: Vec<String> = {
            let data = indexed.indexed.data.read();
            data.filter.field_columns().filter_map(|c| c.field()).map(|k| k.as_str().to_string()).collect()
        };
        for name in in_file {
            if seen.insert(name.clone()) {
                names.push(name);
            }
        }
    }
    names
}

/// The Filter columns of a Log Space's merged rows, from its files' own,
/// which Indexing built.
fn merge_filter_indexes(
    files: &[&LogFile],
    parsed: &[&ParsedFile],
    rows: &ViewRows,
    field_order: &[String],
    untimed: &[usize],
    offsets_us: &[i64],
) -> ViewIndex {
    use crate::filter_index::MergeFile;
    let offset_s = |file: usize| offsets_us.get(file).map_or(0.0, |&us| us as f64 / 1e6);
    let guards: Vec<_> = parsed.iter().map(|p| p.indexed.as_ref().map(|f| f.indexed.data.read())).collect();
    let empty = FilterIndex::default();
    let merge: Vec<MergeFile> = files
        .iter()
        .enumerate()
        .map(|(i, f)| MergeFile {
            index: guards[i].as_ref().map_or(&empty, |data| &data.filter),
            source: Some(f.display_name.as_str()),
            offset_s: offset_s(i),
        })
        .collect();
    let own_ts = |file: usize, pos: usize| match &guards[file] {
        Some(data) => data
            .file
            .meta
            .get(pos)
            .filter(|m| m.flags & crate::index::meta::flags::OWN_TS != 0)
            .map(|m| seconds(m.ts_us) + offset_s(file)),
        None => None,
    };
    let continues = |file: usize, pos: usize| match &guards[file] {
        Some(data) => data.file.meta.get(pos).is_some_and(|m| m.parent_dist > 0),
        None => false,
    };
    let (meta, maps) = FilterIndex::merge_files(&merge, rows, field_order, own_ts, continues);
    drop(merge);
    drop(guards);
    let indexed = parsed.iter().map(|p| p.indexed.as_ref().map(|f| f.indexed.clone())).collect();
    let untimed = (0..parsed.len()).map(|f| untimed.contains(&f)).collect();
    let offsets_s = (0..parsed.len()).map(offset_s).collect();
    ViewIndex::Space(Arc::new(SpaceIndex::new(meta, indexed, maps, untimed, offsets_s)))
}

/// The longest texts of a Log Space's rows: each file's, and its name in
/// the Source column.
fn merged_max_chars(files: &[&LogFile], parsed: &[&ParsedFile]) -> FieldMaxChars {
    let mut max = FieldMaxChars::new();
    for (file, p) in files.iter().zip(parsed) {
        if p.is_empty() {
            continue;
        }
        if let Some(indexed) = &p.indexed {
            max.merge(&indexed.indexed.data.read().max_chars);
        }
        max.source = max.source.max(text_cells(&file.display_name));
        max.log_name = max.log_name.max(text_cells(&crate::rotation_name::log_name(&file.display_name)));
    }
    max
}

use crate::index::meta::seconds;

/// Merge the files by the `LineMeta` of their Line Index, with `Merger`:
/// the merged rows and the files with no timestamp at all. A file not
/// read has no lines. One file's rows are its lines, with no list.
fn merge_by_meta(files: &[&ParsedFile], offsets_us: &[i64]) -> (ViewRows, Vec<usize>) {
    use crate::index::view_rows::{Lane, Merger};
    let guards: Vec<_> = files.iter().map(|p| p.indexed.as_ref().map(|f| f.indexed.data.read())).collect();
    if let [one] = guards.as_slice() {
        // A merge of one file keeps its lines in order; with no timestamp
        // at all (its first line has none) it is untimed.
        let meta = one.as_ref().map_or(&[][..], |data| data.file.meta.as_slice());
        let untimed = meta.first().is_some_and(|m| m.ts_us == crate::index::meta::NO_TIME);
        return (ViewRows::File { lines: meta.len() }, if untimed { vec![0] } else { Vec::new() });
    }
    let lanes: Vec<Lane> = guards
        .iter()
        .map(|g| match g {
            Some(data) => Lane { meta: data.file.meta.as_slice(), done: true },
            None => Lane { meta: &[], done: true },
        })
        .collect();
    let mut merger = Merger::with_offsets(offsets_us);
    let mut rows = Vec::new();
    merger.advance(&lanes, &mut rows);
    let untimed: Vec<usize> = (0..files.len()).filter(|&f| merger.is_untimed(f)).collect();
    (ViewRows::merged(rows), untimed)
}

/// The `LineMeta` of each file's lines (an empty list for a file not read),
/// read while the files' data is locked.
fn with_metas<R>(files: &[&ParsedFile], read: impl FnOnce(&[&[LineMeta]]) -> R) -> R {
    let guards: Vec<_> = files.iter().map(|p| p.indexed.as_ref().map(|f| f.indexed.data.read())).collect();
    let metas: Vec<&[LineMeta]> =
        guards.iter().map(|g| g.as_ref().map_or(&[][..], |data| data.file.meta.as_slice())).collect();
    read(&metas)
}

/// The files (by place) with no timestamp at all: their first line has none.
fn untimed_files(metas: &[&[LineMeta]]) -> Vec<usize> {
    (0..metas.len()).filter(|&f| metas[f].first().is_some_and(|m| m.ts_us == NO_TIME)).collect()
}

/// The rows of the files `order` (by place in `metas`), one after another,
/// each in its line order. The lines of file 0 alone are its File rows.
fn concatenated(metas: &[&[LineMeta]], order: &[usize]) -> ViewRows {
    if order == [0] && !metas.is_empty() {
        return ViewRows::File { lines: metas[0].len() };
    }
    let total = order.iter().map(|&f| metas[f].len()).sum();
    let mut rows = Vec::with_capacity(total);
    for &f in order {
        rows.extend((0..metas[f].len()).map(|line| pack(f, line)));
    }
    ViewRows::merged(rows)
}

/// The rows of a Log Space's files (in the Log Space's file order) one file
/// after another, each in its line order, and the files with no timestamp at
/// all. A file not read has no lines.
pub(crate) fn merge_in_file_order(files: &[&ParsedFile]) -> (ViewRows, Vec<usize>) {
    with_metas(files, |metas| {
        let order: Vec<usize> = (0..metas.len()).collect();
        (concatenated(metas, &order), untimed_files(metas))
    })
}

/// The rows of a Log Space's files (in the Log Space's file order) in
/// `Auto` order: `lanes` are lists of files (by place), a Rotation Chain
/// being one lane with its files oldest first and any other file a lane of
/// its own. Each lane is its files one after another, and the lanes are
/// merged by timestamp with `Merger`: ties go to the lane placed first, then
/// to the line. A Clock Offset is not applied. A file in no lane is a lane
/// of its own, placed last. Also the files with no timestamp at all.
pub(crate) fn merge_auto(files: &[&ParsedFile], lanes: &[Vec<usize>]) -> (ViewRows, Vec<usize>) {
    use crate::index::view_rows::{Lane, Merger};
    let mut lanes: Vec<Vec<usize>> =
        lanes.iter().map(|l| l.iter().copied().filter(|&f| f < files.len()).collect::<Vec<_>>()).filter(|l| !l.is_empty()).collect();
    let mut placed = vec![false; files.len()];
    for &f in lanes.iter().flatten() {
        placed[f] = true;
    }
    lanes.extend((0..files.len()).filter(|&f| !placed[f]).map(|f| vec![f]));

    with_metas(files, |metas| {
        let untimed = untimed_files(metas);
        // One lane is its files in order: nothing to merge.
        if let [one] = lanes.as_slice() {
            return (concatenated(metas, one), untimed);
        }
        // A chain's lines are read as one file's: a file with no timestamp
        // takes the time of the line before it.
        let lane_metas: Vec<std::borrow::Cow<[LineMeta]>> = lanes
            .iter()
            .map(|lane| match lane.as_slice() {
                [file] => std::borrow::Cow::Borrowed(metas[*file]),
                chain => std::borrow::Cow::Owned(chain_meta(chain, metas)),
            })
            .collect();
        let merge_lanes: Vec<Lane> = lane_metas.iter().map(|m| Lane { meta: &m[..], done: true }).collect();
        let mut merger = Merger::new(lanes.len());
        let mut rows = Vec::new();
        merger.advance(&merge_lanes, &mut rows);

        // The rows name a lane and a line of its concatenation: back to the file.
        let starts: Vec<Vec<usize>> = lanes
            .iter()
            .map(|lane| {
                let mut at = 0;
                lane.iter()
                    .map(|&f| {
                        let start = at;
                        at += metas[f].len();
                        start
                    })
                    .collect()
            })
            .collect();
        for row in &mut rows {
            let (lane, at) = unpack(*row);
            *row = match lanes[lane].as_slice() {
                [file] => pack(*file, at),
                chain => {
                    let k = starts[lane].partition_point(|&start| start <= at) - 1;
                    pack(chain[k], at - starts[lane][k])
                }
            };
        }
        (ViewRows::merged(rows), untimed)
    })
}

/// The `LineMeta` of the files `chain` (by place in `metas`) one after
/// another, as one file's. A line with no timestamp takes the one of the
/// line before it, so a file with none does not send the rest of the chain
/// to the end; lines before the first timestamp take that one.
fn chain_meta(chain: &[usize], metas: &[&[LineMeta]]) -> Vec<LineMeta> {
    let mut all: Vec<LineMeta> = Vec::with_capacity(chain.iter().map(|&f| metas[f].len()).sum());
    let mut last = NO_TIME;
    for &f in chain {
        for meta in metas[f] {
            let mut meta = *meta;
            if meta.ts_us == NO_TIME {
                meta.ts_us = last;
            } else {
                last = meta.ts_us;
            }
            all.push(meta);
        }
    }
    if let Some(first) = all.iter().find(|m| m.ts_us != NO_TIME).map(|m| m.ts_us) {
        for meta in all.iter_mut().take_while(|m| m.ts_us == NO_TIME) {
            meta.ts_us = first;
        }
    }
    all
}

/// The rows of a single file (a File View): no Source Column.
pub fn build_file_view(file: &LogFile, parsed: &ParsedFile) -> BuiltView {
    let mut view = ViewData {
        rows: crate::index::view_rows::ViewRows::File { lines: parsed.len() },
        files: vec![ViewFile::new(&file.file_id, None)],
    };
    view.set_markers([file]);
    // Its file's own index, which Indexing keeps up to date.
    let index = parsed.indexed.as_ref().map_or_else(ViewIndex::default, |indexed| ViewIndex::File(indexed.indexed.clone()));
    BuiltView { max_chars: parsed.max_chars.clone(), index, no_timestamp_files: Vec::new(), view }
}

/// Restore each file's stored Markers onto the merged rows.
pub fn apply_markers_merged(files: &[&LogFile], entries: &mut [LogEntry]) {
    let stored: HashMap<&str, (&LogFile, HashMap<(usize, u32), Vec<TextMarker>>)> = files
        .iter()
        .copied()
        .filter(|f| !f.markers.is_empty())
        .map(|f| {
            let mut by_line: HashMap<(usize, u32), Vec<TextMarker>> = HashMap::new();
            for m in &f.markers {
                by_line
                    .entry((m.line, m.generations_ago))
                    .or_default()
                    .push(TextMarker { range: m.range.clone(), color: m.color.clone(), by: None });
            }
            (f.file_id.as_str(), (f, by_line))
        })
        .collect();
    for entry in entries {
        entry.markers = entry
            .file_id
            .as_deref()
            .and_then(|file_id| stored.get(file_id))
            .and_then(|(file, by_line)| by_line.get(&(entry.index, file.generations_ago(entry.generation))))
            .cloned()
            .unwrap_or_default();
    }
}
