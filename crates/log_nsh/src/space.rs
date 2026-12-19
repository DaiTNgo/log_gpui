//! A Static Log Space: files opened together, read as one timeline merged by
//! timestamp (`log_core`'s `build_space_view`). Every file is read through its
//! Line Index, so no row text is kept: the rows on screen are read again. No
//! nsh in here.

use crate::file::{GoTo, ParsedRow, Stats, clock, clock_ms};
use log_core::filter_index::{ViewIndex, ViewIndexRead};
use log_core::log_format::{FormatChoice, LogFormat};
use log_core::index::view_rows::ViewRows;
use log_core::row_order::{RotationNumbering, RowOrder};
use log_core::space_view::{ParsedFile, build_space_view_listed, build_space_view_with_offsets, space_index};
use log_core::text_metrics::text_cells;
use log_core::view_data::{BoundRows, ViewData};
use log_core::workspace::log_space::LogFile;
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// One file of a Log Space.
pub struct SpaceFile {
    /// Its name in the sidebar and the SOURCE column.
    pub name: String,
    /// `name`, shared by every row read from the file (their SOURCE).
    source: Arc<str>,
    pub path: PathBuf,
    parsed: ParsedFile,
    /// It was not found when the Log Space was read: it is there with no
    /// lines, keeping its place and name, until it is located or removed.
    pub missing: bool,
    /// Most of its lines do not match the Log Format of its Log Space (of
    /// several files): its row in the sidebar carries a warning.
    pub mismatch: bool,
    /// Its lines are held in memory (a Live file: `SpaceFile::read`), not
    /// read from `path`: read again with another Log Format from those
    /// bytes, never from `path`.
    held: bool,
    /// Its Clock Offset in µs (a Live Log Space's Device Clock Offset, 0 in
    /// any other): added to the time of its lines when the rows are ordered
    /// and when Time Range, Go to Time and Time Delta read it.
    offset_us: i64,
    /// A Live file's id and the place of its first line held among every
    /// line it held ([`Space::row_key`]); None in a Static Log Space.
    row_key: Option<(u64, i64)>,
    /// A copy made by Copy as one file (`copy_one_file`): the Source File of
    /// each of its lines, shown in the SOURCE column in place of `name`.
    row_sources: Option<Arc<crate::copy_one_file::SourceMap>>,
}

/// The Log Format a Log Space reads its lines with (ADR-0022), and the
/// columns it gives the views.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// The format applied (None: Auto-detect): the file's own in a Log
    /// Space of one file, the Log Space's in one of several.
    pub format: Option<LogFormat>,
    /// The Log Space's own Log Format, to keep with it (None: not set yet).
    pub kept: Option<FormatChoice>,
    /// The format's fields in its order (`timestamp`, `pid`, `level`, …).
    pub fields: Vec<String>,
}

impl Default for Reading {
    fn default() -> Self {
        Reading::of(None, None)
    }
}

impl Reading {
    pub fn of(format: Option<LogFormat>, kept: Option<FormatChoice>) -> Self {
        let fields = crate::formats::fields_of(format.as_ref());
        Reading { format, kept, fields }
    }
}

pub struct Space {
    pub name: String,
    pub files: Vec<SpaceFile>,
    /// The merged rows, the files they read (by file id) and their Filter
    /// columns, for Filter and Highlight Rules.
    view: ViewData,
    parsed: HashMap<String, ParsedFile>,
    index: ViewIndex,
    /// Counts for the status bar, the ruler and the Contents dock; times for Go to time.
    pub stats: Stats,
    /// How finely `stats` counts, to count a file shown alone the same way.
    buckets: usize,
    labels: usize,
    /// Each file shown alone (a click on it in the sidebar), made the first
    /// time it is asked for, from the file as already read.
    alone: Vec<OnceLock<Arc<Space>>>,
    /// The Log Format each file reads with when shown alone (ADR-0029),
    /// worked out when the space is made: its Source File's Log Format, else
    /// its File's Own (None: Auto-detect). Differs from `reading.format` in
    /// a Log Space of several files: `alone` then reads the file again.
    alone_formats: Vec<Option<LogFormat>>,
    /// Each row's level as the ruler counts it (0 other, 1 warn, 2 error), so
    /// rows added at the end are counted without reading the others again.
    /// Shared with the build it was appended to (`appended`).
    levels: Levels,
    /// The same for every build made by `appended` from this one: they hold
    /// the same rows at the same places, the later ones more at the end.
    lineage: u64,
    /// The widest MESSAGE, in monospace columns (`widest_message`): found
    /// once when the space is made, off the UI thread.
    widest: usize,
    /// The Log Format its lines are read with.
    pub reading: Reading,
    /// How the rows are ordered (`RowOrder`). Every constructor that does not
    /// say means Time. Clock Offset applies only in Time.
    order: RowOrder,
    /// What a space that is not in time order keeps about the times of its
    /// rows (Late Lines, the earliest and latest row, whether Go to time can
    /// halve). Empty in Time and in a space of one file.
    skew: Skew,
}

/// How many of a file's longest lines are always read to find its widest
/// MESSAGE (`Space::widest_from`), and the most read when lines of wide
/// characters keep the next one in the running.
const WIDEST_SURE: usize = 8;
const WIDEST_READS: usize = 256;

/// How many rows that have a time are read, from either end of the rows
/// counted, to find the first and the last clock.
const CLOCK_TRIES: usize = 64;

/// How often a file read step by step ([`Space::alone_stepwise`]) shows what is read, at most.
const STEP_EVERY: std::time::Duration = std::time::Duration::from_millis(150);

/// The next [`Space::lineage`].
static LINEAGE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// How many rows a mark of [`Levels`] stands for.
const LEVEL_MARK: usize = 64;

/// The level of each row as the ruler counts it (0 other, 1 warn, 2 error),
/// shared in chunks with the copies it was made from, and the errors and
/// warns before every `LEVEL_MARK`-th row: the ruler's stretches are
/// counted from those, not over every row.
#[derive(Clone, Default)]
pub(crate) struct Levels {
    levels: log_core::chunked::Chunked<u8>,
    /// (errors, warns) before row `k * LEVEL_MARK`.
    marks: log_core::chunked::Chunked<[u32; 2]>,
    /// (errors, warns) of every row.
    total: [u32; 2],
}

impl Levels {
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    pub fn push(&mut self, level: u8) {
        if self.levels.len() % LEVEL_MARK == 0 {
            self.marks.push(self.total);
        }
        self.levels.push(level);
        match level {
            2 => self.total[0] += 1,
            1 => self.total[1] += 1,
            _ => {}
        }
    }

    /// (errors, warns) of the rows before row `n`.
    fn before(&self, n: usize) -> [u32; 2] {
        if n >= self.len() {
            return self.total;
        }
        let k = n / LEVEL_MARK;
        let mut c = self.marks.get(k).copied().unwrap_or_default();
        for row in k * LEVEL_MARK..n {
            match self.levels.get(row) {
                Some(2) => c[0] += 1,
                Some(1) => c[1] += 1,
                _ => {}
            }
        }
        c
    }

    /// Keeps the first `n` rows.
    pub fn truncate(&mut self, n: usize) {
        if n >= self.len() {
            return;
        }
        self.total = self.before(n);
        self.levels.truncate(n);
        self.marks.truncate(n.div_ceil(LEVEL_MARK));
    }

    /// The level of row `row` (0 other, 1 warn, 2 error).
    pub fn at(&self, row: usize) -> u8 {
        self.levels.get(row).copied().unwrap_or(0)
    }

    /// (errors, warns) of the rows before row `n`.
    pub fn prefix(&self, n: usize) -> [u32; 2] {
        self.before(n)
    }

    /// The rows in `buckets` equal stretches: row `r` of `n` is in stretch
    /// `r * buckets / n`.
    fn buckets(&self, buckets: usize) -> Vec<crate::file::Bucket> {
        let n = self.len();
        // The first row of stretch `b`: the least `r` with `r * buckets >= b * n`.
        let start = |b: usize| (b * n).div_ceil(buckets);
        (0..buckets)
            .map(|b| {
                let (lo, hi) = (start(b), start(b + 1).min(n));
                let (a, z) = (self.before(lo), self.before(hi));
                let (errors, warns) = ((z[0] - a[0]) as usize, (z[1] - a[1]) as usize);
                crate::file::Bucket { errors, warns, others: hi.saturating_sub(lo) - errors - warns }
            })
            .collect()
    }
}

/// What a [`Space`] whose rows are not in time order keeps about their
/// times, extended as rows are added at the end (openspec `row-order`, D5,
/// D6). Shared in chunks with the builds it was appended to.
#[derive(Clone)]
struct Skew {
    /// For each row, the greatest own time (µs) of the rows above it
    /// (`i64::MIN`: none above).
    above: log_core::chunked::Chunked<i64>,
    /// The greatest own time (µs) of the rows so far.
    max_own: i64,
    /// The greatest effective timestamp (µs) of the rows so far.
    max_ts: i64,
    /// A row whose file has no timestamp at all was seen (Time puts them
    /// after every timed row).
    untimed: bool,
    /// Every row's effective timestamp is at or after the one above it, and
    /// the rows with none come last: Go to time can halve over them.
    ordered: bool,
    /// The row with the earliest and the row with the latest own time
    /// (µs, row): the first of the earliest, the last of the latest.
    min: Option<(i64, usize)>,
    max: Option<(i64, usize)>,
}

impl Default for Skew {
    fn default() -> Self {
        Skew { above: Default::default(), max_own: i64::MIN, max_ts: i64::MIN, untimed: false, ordered: true, min: None, max: None }
    }
}

/// The time (µs) a line has of its own, none for a Continuation Line or a
/// line with none.
fn own_time_of(m: &log_core::index::meta::LineMeta) -> Option<i64> {
    (m.has_time() && m.flags & log_core::index::meta::flags::OWN_TS != 0 && m.parent_dist == 0).then_some(m.ts_us)
}

impl SpaceFile {
    /// A file already read (the lines a Live file holds), called `name`;
    /// `path` is what it is known by (`prod-2:/var/log/api/app.log`).
    pub fn read(name: String, path: PathBuf, parsed: ParsedFile) -> Self {
        Self { source: Arc::from(name.as_str()), name, path, parsed, missing: false, mismatch: false, held: true, offset_us: 0, row_key: None, row_sources: None }
    }

    /// It starts with a UTF-16 byte order mark: it has no lines, and the
    /// sidebar says "This file is UTF-16" (`log_core::index::encoding`).
    pub fn utf16(&self) -> bool {
        self.parsed.indexed.as_ref().is_some_and(|f| f.is_utf16())
    }

    /// The same file with Clock Offset `ms` (milliseconds; 0: none).
    pub fn with_clock_offset_ms(mut self, ms: i64) -> Self {
        self.offset_us = ms.saturating_mul(1000);
        self
    }

    /// The same Live file, its rows keyed by `uid` and their place among
    /// every line it held, its first line held being `first`.
    pub fn with_row_key(mut self, uid: u64, first: i64) -> Self {
        self.row_key = Some((uid, first));
        self
    }

    /// The same file, for another Log Space made from it.
    fn again(&self) -> Self {
        Self { name: self.name.clone(), source: self.source.clone(), path: self.path.clone(), parsed: self.parsed.clone(), missing: self.missing, mismatch: self.mismatch, held: self.held, offset_us: self.offset_us, row_key: self.row_key, row_sources: self.row_sources.clone() }
    }

    pub fn line_count(&self) -> usize {
        self.parsed.len()
    }

    /// Its lines come with the Source File of each (a copy made by Copy as one file).
    pub fn has_row_sources(&self) -> bool {
        self.row_sources.is_some()
    }

    /// The Source File of line `line`: its own name, or the one its copy's `.sources` gives.
    fn source_of(&self, line: usize) -> Arc<str> {
        self.row_sources.as_ref().and_then(|m| m.name_of(line)).cloned().unwrap_or_else(|| self.source.clone())
    }

    fn source_name(&self, line: usize) -> &str {
        self.row_sources.as_ref().and_then(|m| m.name_of(line)).map_or(self.name.as_str(), |n| &**n)
    }
}

/// What a Log Space of `paths` is called: the file's name for one file, else
/// the folder they share (`payments`), else the first file's stem.
pub fn space_name(paths: &[PathBuf]) -> String {
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let whole = |p: &Path| p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    match paths {
        [] => String::new(),
        [one] => whole(one),
        [first, rest @ ..] => {
            let dir = first.parent();
            if rest.iter().all(|p| p.parent() == dir) {
                if let Some(name) = dir.and_then(|d| d.file_name()) {
                    return name.to_string_lossy().into_owned();
                }
            }
            stem(first)
        }
    }
}

/// `name`, or, when `taken` has it, `name` with the first free number before
/// its extension: `payments` -> `payments 2`, `app.log` -> `app 2.log`.
pub fn numbered(name: &str, taken: &[String]) -> String {
    if !taken.iter().any(|t| t == name) {
        return name.to_string();
    }
    // The extension starts at the first dot that is not the first character (`.env` has none).
    let (base, ext) = match name.char_indices().skip(1).find(|&(_, c)| c == '.') {
        Some((i, _)) => name.split_at(i),
        None => (name, ""),
    };
    (2..).map(|n| format!("{base} {n}{ext}")).find(|n| !taken.iter().any(|t| t == n)).unwrap()
}

/// The names `paths` get in a Log Space whose files are already called
/// `taken`: each file's name, numbered when it is taken (or given to a file
/// before it in `paths`).
pub fn file_names(paths: &[PathBuf], taken: &[String]) -> Vec<String> {
    let mut used = taken.to_vec();
    paths
        .iter()
        .map(|p| {
            let n = numbered(&p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), &used);
            used.push(n.clone());
            n
        })
        .collect()
}

/// In a Log Space of several files, marks each file most of whose lines the
/// Log Format of `reading` does not match (`mismatch`).
fn mark_mismatches(files: &mut [SpaceFile], reading: &Reading) {
    if files.len() > 1 {
        if let Some(f) = &reading.format {
            for file in files.iter_mut().filter(|x| !x.missing) {
                let (miss, seen) = crate::formats::mismatches(&file.parsed, f);
                file.mismatch = seen > 0 && miss * 2 > seen;
            }
        }
    }
}

impl Space {
    /// The longest value (in characters) of each column and field, over its
    /// files, from their indexes: how wide each column of the views is.
    pub fn max_chars(&self) -> log_core::column::FieldMaxChars {
        let mut max = log_core::column::FieldMaxChars::new();
        for f in &self.files {
            if let Some(indexed) = f.parsed.indexed.as_ref() {
                max.merge(&indexed.max_chars());
            }
        }
        max
    }

    /// How many monospace columns the widest MESSAGE takes: how wide the
    /// Main View scrolls sideways. Kept from when the space was made: the
    /// views ask on every layout.
    pub fn widest_message(&self) -> usize {
        self.widest
    }

    /// The widest MESSAGE of each file from line `from[i]` on (0 without
    /// one), found from the Line Index; only the longest lines are read
    /// (blocking). A character never takes more cells than its bytes
    /// (`text_cells`: ASCII one, a wide one 2 of its 3 or 4), so a line of
    /// `b` bytes holds a MESSAGE of at most `b` cells: the lines are read
    /// longest first until the next one could not be wider than the widest
    /// found. A line of wide characters that is not among the longest in
    /// bytes is found that way too, at most `WIDEST_READS` lines a file.
    fn widest_from(&self, from: &[usize]) -> usize {
        let mut widest = 0;
        for (i, file) in self.files.iter().enumerate() {
            let Some(indexed) = file.parsed.indexed.as_ref() else { continue };
            for (k, (line, bytes)) in indexed.longest_lines_from(from.get(i).copied().unwrap_or(0), WIDEST_READS).into_iter().enumerate() {
                if k >= WIDEST_SURE && bytes as usize <= widest {
                    break;
                }
                if let Some(e) = file.parsed.entry(line) {
                    widest = widest.max(text_cells(e.payload()));
                }
            }
        }
        widest
    }

    /// Opens and indexes every file (blocking: run it off the UI thread), merges
    /// them by timestamp and counts what the status bar shows. A file that is
    /// not there is kept with no lines, marked `missing`; any other file that
    /// cannot be read fails the whole open, naming it.
    pub fn open(name: String, paths: &[PathBuf], buckets: usize, labels: usize) -> io::Result<Self> {
        Self::open_named(name, paths, &[], None, buckets, labels)
    }

    /// As [`Space::open`], with the files called `names` (in the order of
    /// `paths`); a file without one is called by its file name, numbered.
    /// `kept` is the Log Space's own Log Format: with two files or more,
    /// every file is read with it (with the first file's when None).
    pub fn open_named(name: String, paths: &[PathBuf], names: &[String], kept: Option<FormatChoice>, buckets: usize, labels: usize) -> io::Result<Self> {
        let lib = crate::formats::library();
        Self::open_in(&lib, name, paths, names, kept, buckets, labels)
    }

    /// As [`Space::open_named`], with the Log Formats of `lib`.
    pub fn open_in(lib: &[LogFormat], name: String, paths: &[PathBuf], names: &[String], kept: Option<FormatChoice>, buckets: usize, labels: usize) -> io::Result<Self> {
        Self::open_in_with(lib, name, paths, names, kept, &BTreeMap::new(), buckets, labels)
    }

    /// As [`Space::open_in`], with the Source File's Log Format of the files
    /// kept (`file_formats`, by the file's place in `paths`, ADR-0029): a
    /// file shown alone reads with it, else with its File's Own Log Format
    /// (`alone`); a Log Space of one file reads that file so. With two files
    /// or more the whole Log Space reads with its own Log Format (`kept`)
    /// whatever `file_formats` holds.
    #[allow(clippy::too_many_arguments)]
    pub fn open_in_with(lib: &[LogFormat], name: String, paths: &[PathBuf], names: &[String], kept: Option<FormatChoice>, file_formats: &BTreeMap<usize, FormatChoice>, buckets: usize, labels: usize) -> io::Result<Self> {
        Self::open_in_with_progress(lib, name, paths, names, kept, file_formats, buckets, labels, None)
    }

    /// As [`Space::open_in_with`], incrementing `progress` by indexed bytes as each file completes blocks.
    #[allow(clippy::too_many_arguments)]
    pub fn open_in_with_progress(
        lib: &[LogFormat],
        name: String,
        paths: &[PathBuf],
        names: &[String],
        kept: Option<FormatChoice>,
        file_formats: &BTreeMap<usize, FormatChoice>,
        buckets: usize,
        labels: usize,
        progress: Option<Arc<std::sync::atomic::AtomicU64>>,
    ) -> io::Result<Self> {
        Self::open_in_with_progress_ordered(lib, name, paths, names, kept, file_formats, buckets, labels, progress, RowOrder::Time, RotationNumbering::default(), &[])
    }

    /// As [`Space::open_in_with`], with the rows in Row Order `order` and the
    /// Rotation Chains of the files numbered as `numbering` says (the Log
    /// Space's saved values). Received is for a Live Log Space only: here it
    /// is read as Time.
    #[allow(clippy::too_many_arguments)]
    pub fn open_in_with_ordered(
        lib: &[LogFormat],
        name: String,
        paths: &[PathBuf],
        names: &[String],
        kept: Option<FormatChoice>,
        file_formats: &BTreeMap<usize, FormatChoice>,
        buckets: usize,
        labels: usize,
        order: RowOrder,
        numbering: RotationNumbering,
    ) -> io::Result<Self> {
        Self::open_in_with_progress_ordered(lib, name, paths, names, kept, file_formats, buckets, labels, None, order, numbering, &[])
    }

    /// As [`Space::open_in_with_progress`], with the rows in Row Order
    /// `order` and the Rotation Chains numbered as `numbering` says. `listed` is
    /// the order the user listed the files in (`SpaceEntry::file_order`, places
    /// in `paths`; empty: as given), which File order, Auto and two lines of
    /// the same time follow; the rows name the files by their place in `paths`.
    #[allow(clippy::too_many_arguments)]
    pub fn open_in_with_progress_ordered(
        lib: &[LogFormat],
        name: String,
        paths: &[PathBuf],
        names: &[String],
        kept: Option<FormatChoice>,
        file_formats: &BTreeMap<usize, FormatChoice>,
        buckets: usize,
        labels: usize,
        progress: Option<Arc<std::sync::atomic::AtomicU64>>,
        order: RowOrder,
        numbering: RotationNumbering,
        listed: &[usize],
    ) -> io::Result<Self> {
        let own: Vec<Option<LogFormat>> = paths.iter().map(|p| crate::formats::format_for(lib, p)).collect();
        // What each file reads with shown alone: its Source File's Log Format, else its own.
        let alone_formats: Vec<Option<LogFormat>> = own.iter().enumerate().map(|(i, o)| log_core::log_format::alone_format(lib, file_formats.get(&i), o.as_ref()).cloned()).collect();
        // A Log Space of one file reads it as it is shown alone. Of several it reads with its
        // own (`kept`), the first file's as it reads alone when it has none yet: the columns
        // a file had when it was the only one stay.
        let own_refs: Vec<Option<&LogFormat>> = alone_formats.iter().map(Option::as_ref).collect();
        let (applied, kept) = log_core::log_format::space_format(lib, kept.as_ref(), &own_refs);
        let reading = Reading::of(applied.cloned(), kept);
        let mut parsed = Vec::new();
        for path in paths {
            let t = std::time::Instant::now();
            match crate::formats::parsed_along_with_progress(path, reading.format.as_ref(), paths, progress.clone()) {
                Ok(p) => {
                    log::info!("read {}: {} lines in {:.2?}", path.display(), p.len(), t.elapsed());
                    parsed.push((path.clone(), p, false));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound || matches!(path.try_exists(), Ok(false)) => {
                    log::warn!("read file failed: not found ({}); kept as a missing file", path.display());
                    parsed.push((path.clone(), ParsedFile::failed(format!("{}: not found", path.display())), true));
                }
                Err(e) => {
                    log::warn!("read file failed: {} ({}): {}", log_core::fail::file_name(path), path.display(), log_core::fail::describe(&e));
                    return Err(io::Error::new(e.kind(), format!("{}: {e}", path.display())));
                }
            }
        }
        let mut given: Vec<String> = names.iter().take(paths.len()).cloned().collect();
        let rest = file_names(&paths[given.len()..], &given);
        given.extend(rest);
        let mut files: Vec<SpaceFile> = parsed.into_iter().zip(given).map(|((path, parsed, missing), name)| SpaceFile { source: Arc::from(name.as_str()), name, path, parsed, missing, mismatch: false, held: false, offset_us: 0, row_key: None, row_sources: None }).collect();
        // A copy of Copy as one file read alone: its `.sources` gives each line's Source File.
        if let [one] = files.as_mut_slice() {
            one.row_sources = crate::copy_one_file::load_for(&one.path, one.line_count());
        }
        // Received is a Live Log Space's: a Static one reads it as Time.
        let order = if order.allowed(false) { order } else { RowOrder::Time };
        Ok(Self::of_ordered(name, files, reading, Some(alone_formats), order, numbering, listed, buckets, labels))
    }

    /// A Log Space of files already read: merged by timestamp, then counted.
    /// In a Log Space of several files, a file most of whose lines its Log
    /// Format does not match is marked (`mismatch`).
    fn of(name: String, files: Vec<SpaceFile>, reading: Reading, buckets: usize, labels: usize) -> Self {
        Self::of_with(name, files, reading, None, buckets, labels)
    }

    /// [`Space::of`] with the Log Format each file reads with when shown
    /// alone, in the order of `files` (`alone_formats`; None: every file
    /// reads as the space does, so a file shown alone is not read again).
    fn of_with(name: String, files: Vec<SpaceFile>, reading: Reading, alone_formats: Option<Vec<Option<LogFormat>>>, buckets: usize, labels: usize) -> Self {
        Self::of_ordered(name, files, reading, alone_formats, RowOrder::Time, RotationNumbering::default(), &[], buckets, labels)
    }

    /// [`Space::of_with`] with the rows in Row Order `order` (Clock Offset is
    /// applied only in Time) and the Rotation Chains numbered as `numbering`.
    /// Received is not built here (`of_arrival_with`).
    #[allow(clippy::too_many_arguments)]
    fn of_ordered(
        name: String,
        mut files: Vec<SpaceFile>,
        reading: Reading,
        alone_formats: Option<Vec<Option<LogFormat>>>,
        order: RowOrder,
        numbering: RotationNumbering,
        listed: &[usize],
        buckets: usize,
        labels: usize,
    ) -> Self {
        let places = files.len();
        let mut alone_formats = alone_formats.unwrap_or_else(|| files.iter().map(|_| reading.format.clone()).collect());
        alone_formats.resize(files.len(), reading.format.clone());
        mark_mismatches(&mut files, &reading);
        // A file opened twice (same path) is there once, the first time.
        let mut logs: Vec<LogFile> = Vec::new();
        let mut ordered = Vec::new();
        let mut alone_ordered = Vec::new();
        for (sf, alone_format) in files.into_iter().zip(alone_formats) {
            let log = LogFile::from_path(&sf.path.to_string_lossy());
            if !logs.iter().any(|l| l.file_id == log.file_id) {
                logs.push(log);
                ordered.push(sf);
                alone_ordered.push(alone_format);
            }
        }
        // Clock Offset orders the rows (and is added to their times) in Time only.
        let offsets_us: Vec<i64> = if order.is_time() { ordered.iter().map(|sf| sf.offset_us).collect() } else { Vec::new() };
        let refs = logs.iter().zip(&ordered).map(|(l, sf)| (l, &sf.parsed)).collect::<Vec<_>>();
        // One file has one order: its lines.
        // The user's listing holds for the files as given: a file left out (the same path twice) puts it out of use.
        let listed = if ordered.len() == places { listed } else { &[] };
        let built = if ordered.len() <= 1 { build_space_view_with_offsets(&refs, &offsets_us) } else { build_space_view_listed(&refs, &offsets_us, order, numbering, listed) };
        Self::assembled(name, logs, ordered, alone_ordered, built.view, built.index, reading, order, buckets, labels)
    }

    /// A Live Log Space's build in Received: the rows are `rows`, the order
    /// the lines arrived in (as (file place, line) packed, from the arrival
    /// sequence of the caller; nothing is sorted here), over `files` as given
    /// (none is left out: the places in `rows` are theirs). The Filter index
    /// is built over those rows. Clock Offset is not applied.
    pub fn of_arrival_with(name: String, files: Vec<SpaceFile>, rows: ViewRows, reading: Reading, alone_formats: Vec<Option<LogFormat>>, buckets: usize, labels: usize) -> Self {
        use log_core::index::meta::NO_TIME;
        let mut files = files;
        let mut alone_formats = alone_formats;
        alone_formats.resize(files.len(), reading.format.clone());
        mark_mismatches(&mut files, &reading);
        let logs: Vec<LogFile> = files.iter().map(|sf| LogFile::from_path(&sf.path.to_string_lossy())).collect();
        // The files and their Markers as a build of no rows has them: only
        // the rows are the caller's.
        let none = ParsedFile::empty();
        let skeleton = build_space_view_with_offsets(&logs.iter().map(|l| (l, &none)).collect::<Vec<_>>(), &[]);
        let mut view = skeleton.view;
        view.rows = rows;
        // A file with no timestamp at all: its first line has none.
        let untimed: Vec<usize> = files.iter().enumerate().filter(|(_, sf)| sf.parsed.indexed.as_ref().and_then(|ix| ix.meta(0)).is_some_and(|m| m.ts_us == NO_TIME)).map(|(i, _)| i).collect();
        let index = space_index(&logs.iter().zip(&files).map(|(l, sf)| (l, &sf.parsed)).collect::<Vec<_>>(), &view.rows, &untimed);
        Self::assembled(name, logs, files, alone_formats, view, index, reading, RowOrder::Received, buckets, labels)
    }

    /// A space of `files` (their `logs`, in the same order) with the rows
    /// and Filter index built, counted for the status bar and the ruler.
    #[allow(clippy::too_many_arguments)]
    fn assembled(
        name: String,
        logs: Vec<LogFile>,
        files: Vec<SpaceFile>,
        alone_formats: Vec<Option<LogFormat>>,
        view: log_core::view_data::ViewData,
        index: ViewIndex,
        reading: Reading,
        order: RowOrder,
        buckets: usize,
        labels: usize,
    ) -> Self {
        let parsed = logs.into_iter().zip(&files).map(|(l, sf)| (l.file_id, sf.parsed.clone())).collect();
        let alone = files.iter().map(|_| OnceLock::new()).collect();
        let lineage = LINEAGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut out = Self { name, files, view, parsed, index, stats: Stats::default(), buckets, labels, alone, alone_formats, levels: Levels::default(), lineage, widest: 0, reading, order, skew: Skew::default() };
        let (mut levels, mut skew) = (Levels::default(), Skew::default());
        out.stats = out.count(0, Stats::default(), &mut levels, &mut skew);
        out.levels = levels;
        out.skew = skew;
        out.widest = out.widest_from(&[]);
        out
    }

    /// A Log Space of files already read (`SpaceFile::read`) with `reading`, merged by timestamp.
    pub fn of_read(name: String, files: Vec<SpaceFile>, reading: Reading, buckets: usize, labels: usize) -> Self {
        Self::of(name, files, reading, buckets, labels)
    }

    /// [`Space::of_read`] with the Log Format each file reads with when shown
    /// alone (`alone_formats`, in the order of `files`): a Live Log Space's.
    pub fn of_read_with(name: String, files: Vec<SpaceFile>, reading: Reading, alone_formats: Vec<Option<LogFormat>>, buckets: usize, labels: usize) -> Self {
        Self::of_with(name, files, reading, Some(alone_formats), buckets, labels)
    }

    /// The space with the lines its files took since it was made: file `i`
    /// had `had[i]` lines then. The new rows only are placed and counted:
    /// they go after the rows there are, merged among themselves by time.
    /// `None` when a new line sorts before the last row, or the files'
    /// columns changed: then only a build from scratch places it.
    /// (Row Order Time; [`Space::appended_in`] for the others.)
    pub fn appended(&self, had: &[usize]) -> Option<Self> {
        self.appended_in(had, RowOrder::Time)
    }

    /// [`Space::appended`] for a space in Row Order `order`; `None` when this
    /// space is in another (a space of one file has one order: its lines).
    /// - Received: the lines of the tick are sorted by their own time, with no
    ///   Clock Offset (`sort_tick`), and added at the end with no check of the
    ///   time of the last row. `None` only when a file shrank.
    /// - Time and Auto: as `appended`.
    /// - File: a file's new lines follow its block, so only the last file with
    ///   lines can grow; `None` otherwise.
    pub fn appended_in(&self, had: &[usize], order: RowOrder) -> Option<Self> {
        use log_core::filter_index::ViewIndex;
        use log_core::index::meta::{NO_TIME, flags::HAS_TIME};
        let many = self.files.len() > 1;
        if many && order != self.order {
            return None;
        }
        // How many lines the files took; a file that has fewer than it had was rewritten.
        let mut grew = 0;
        for (i, f) in self.files.iter().enumerate() {
            let from = *had.get(i)?;
            let to = f.parsed.len();
            if to < from {
                return None;
            }
            grew += to - from;
        }
        let before = self.len();
        // The new rows, as (file, line), in the order they go.
        let new: Vec<(usize, usize)> = match order {
            RowOrder::Received if many => {
                let new = Self::sort_tick(&self.files, had);
                if new.len() != grew {
                    return None;
                }
                new
            }
            RowOrder::File if many => {
                // The only file that took lines, and no file after it has any.
                let mut grown = self.files.iter().enumerate().filter(|(i, f)| f.parsed.len() > had[*i]).map(|(i, _)| i);
                let (Some(last), None) = (grown.next(), grown.next()) else { return None };
                if self.files[last + 1..].iter().any(|f| f.parsed.len() > 0) {
                    return None;
                }
                (had[last]..self.files[last].parsed.len()).map(|line| (last, line)).collect()
            }
            _ => {
                // (time, file, line) of each new line.
                let mut new: Vec<(f64, usize, usize)> = Vec::new();
                for (i, f) in self.files.iter().enumerate() {
                    let from = had[i];
                    let to = f.parsed.len();
                    let Some(indexed) = f.parsed.indexed.as_ref() else { continue };
                    for line in from..to {
                        let meta = indexed.meta(line)?;
                        if many && meta.flags & HAS_TIME == 0 && meta.parent_dist == 0 {
                            return None;
                        }
                        // The time it sorts by: its own plus its file's Clock Offset (Time only).
                        let at = if meta.ts_us == NO_TIME { meta.ts_us } else { meta.ts_us.saturating_add(self.offset_of(i)) };
                        new.push((at as f64 / 1e6, i, line));
                    }
                }
                if new.is_empty() {
                    return None;
                }
                if many {
                    new.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
                    if let Some(last) = before.checked_sub(1) {
                        let (last_file, _) = self.view.get(last)?;
                        let last_ts = self.index.read(&self.view.rows).effective_timestamp(last)?;
                        let (ts, file, _) = new[0];
                        if ts < last_ts || (ts == last_ts && file < last_file) {
                            return None;
                        }
                    }
                }
                new.into_iter().map(|(_, f, line)| (f, line)).collect()
            }
        };
        if new.is_empty() {
            return None;
        }
        let mut view = self.view.clone();
        view.rows.extend(new.iter().map(|&(f, line)| log_core::index::view_rows::pack(f, line)).collect());
        let index = match &self.index {
            // Only the columns the new lines changed are added up again;
            // the others are shared with this build's.
            ViewIndex::Space(sp) => ViewIndex::Space(Arc::new(sp.appended(&view.rows, before, vec![false; self.files.len()])?)),
            _ => return None,
        };
        let files = self.files.iter().map(SpaceFile::again).collect::<Vec<_>>();
        // A file shown alone that was made: its new lines added too (the
        // same when it has none), so it is not made and counted again. One
        // read again with its own Log Format (`alone_formats`) is not: it
        // was read from the file as it was, so it is read again when asked.
        let alone = self
            .alone
            .iter()
            .enumerate()
            .map(|(i, cell)| {
                let next = OnceLock::new();
                if let Some(one) = cell.get().filter(|_| !self.alone_is_read_again(i)) {
                    let grown = if had.get(i) == Some(&self.files[i].line_count()) { Some(one.clone()) } else { one.appended_in(&had[i..=i], one.order).map(Arc::new) };
                    if let Some(s) = grown {
                        let _ = next.set(s);
                    }
                }
                next
            })
            .collect();
        let mut out = Self {
            name: self.name.clone(),
            files,
            view,
            parsed: self.parsed.clone(),
            index,
            stats: Stats::default(),
            buckets: self.buckets,
            labels: self.labels,
            alone,
            alone_formats: self.alone_formats.clone(),
            levels: Levels::default(),
            lineage: self.lineage,
            widest: 0,
            reading: self.reading.clone(),
            order: self.order,
            skew: Skew::default(),
        };
        let (mut levels, mut skew) = (self.levels.clone(), self.skew.clone());
        out.stats = out.count(before, self.stats.clone(), &mut levels, &mut skew);
        out.levels = levels;
        out.skew = skew;
        // Only the new lines are looked at.
        out.widest = self.widest.max(out.widest_from(had));
        Some(out)
    }

    /// The lines `files` took since file `i` had `had[i]` lines, as (file,
    /// line in it) in the order Received adds them (a tick of a Live Log
    /// Space): by their own time, with no Clock Offset, then by file, then by
    /// line. A line with no time of its own goes right after the line it
    /// continues. One whose Parent Line came in an earlier tick (or that has
    /// none) is kept in line order after the last line of its file in the
    /// tick, and a file with no line of its own time in the tick puts them
    /// last of all.
    pub fn sort_tick(files: &[SpaceFile], had: &[usize]) -> Vec<(usize, usize)> {
        /// A line with a time of its own and the lines that follow it without one.
        struct Unit {
            at: i64,
            file: usize,
            lines: std::ops::Range<usize>,
        }
        let mut units: Vec<Unit> = Vec::new();
        let mut orphans: Vec<Vec<usize>> = vec![Vec::new(); files.len()];
        for (i, f) in files.iter().enumerate() {
            let Some(indexed) = f.parsed.indexed.as_ref() else { continue };
            let mut open = false;
            for line in had.get(i).copied().unwrap_or(0)..f.parsed.len() {
                let Some(m) = indexed.meta(line) else { break };
                if let Some(at) = own_time_of(&m) {
                    units.push(Unit { at, file: i, lines: line..line + 1 });
                    open = true;
                } else if open {
                    if let Some(unit) = units.last_mut() {
                        unit.lines.end = line + 1;
                    }
                } else {
                    orphans[i].push(line);
                }
            }
        }
        units.sort_by(|a, b| a.at.cmp(&b.at).then(a.file.cmp(&b.file)).then(a.lines.start.cmp(&b.lines.start)));
        let mut last_of: Vec<Option<usize>> = vec![None; files.len()];
        for (k, u) in units.iter().enumerate() {
            last_of[u.file] = Some(k);
        }
        let mut out = Vec::with_capacity(units.iter().map(|u| u.lines.len()).sum::<usize>() + orphans.iter().map(Vec::len).sum::<usize>());
        for (k, u) in units.iter().enumerate() {
            out.extend(u.lines.clone().map(|line| (u.file, line)));
            if last_of[u.file] == Some(k) {
                out.extend(std::mem::take(&mut orphans[u.file]).into_iter().map(|line| (u.file, line)));
            }
        }
        for (i, lines) in orphans.into_iter().enumerate() {
            out.extend(lines.into_iter().map(|line| (i, line)));
        }
        out
    }

    /// The row of line `line` of file `file`, if it is shown.
    pub fn row_of(&self, file: usize, line: usize) -> Option<usize> {
        self.view.rows.row_of(file, line)
    }

    /// File `i` shown alone: its rows only, counted on their own, read from
    /// the file as it was read for this space (blocking the first time: the
    /// rows are counted). A one-file space is its own view of the file.
    ///
    /// The file is shown with the Log Format it reads with alone
    /// ([`Space::alone_reading`], ADR-0029). When that is the Log Space's it
    /// is the file as this space read it; when another, the file is read
    /// again with it (blocking: Indexing, through the Index Cache that
    /// keeps a file's Line Index by Log Format). Either way it is made once
    /// and kept until this space is let go.
    pub fn alone(&self, i: usize) -> Option<Arc<Space>> {
        let f = self.files.get(i)?;
        let cell = self.alone.get(i)?;
        Some(cell.get_or_init(|| Arc::new(self.read_alone(i, f))).clone())
    }

    /// [`Space::alone`], with the rows as they are read (blocking: run it off
    /// the UI thread): a file that is read again with its own Log Format is
    /// indexed a batch at a time, and `step` gets the file's space after each
    /// batch (at most every [`STEP_EVERY`], and the first), growing at its
    /// end. The space returned is the whole one, kept as `alone` keeps it. A
    /// file made already, one read as this space reads it, a Live or a
    /// missing one come at once, with no step.
    pub fn alone_stepwise(&self, i: usize, step: &mut dyn FnMut(Arc<Space>)) -> Option<Arc<Space>> {
        use log_core::index::file::Extended;
        let f = self.files.get(i)?;
        let cell = self.alone.get(i)?;
        if let Some(made) = cell.get() {
            return Some(made.clone());
        }
        if !self.alone_is_read_again(i) || f.missing || f.held {
            return self.alone(i);
        }
        let format = self.alone_formats[i].clone();
        let options = crate::formats::options_of(format.as_ref());
        let along: Vec<PathBuf> = self.files.iter().map(|x| x.path.clone()).collect();
        let started = std::time::Instant::now();
        // What the Index Cache holds of it is there at once; else it is read on.
        let (indexed, from_cache) = match crate::index_cache::cached(&f.path, &options) {
            Some(x) => (x, true),
            None => (crate::index_cache::fresh(&f.path, options.clone()), false),
        };
        let mut file = f.again();
        file.mismatch = false;
        file.parsed = ParsedFile::from_indexed(indexed);
        let Some(reading_file) = file.parsed.indexed.clone() else { return self.alone(i) };
        let reading = Reading::of(format.clone(), self.reading.kept.clone());
        let build = |file: &SpaceFile| Self::of_ordered(f.name.clone(), vec![file.again()], reading.clone(), Some(vec![format.clone()]), self.order, RotationNumbering::default(), &[], self.buckets, self.labels);
        let mut shown: Option<Arc<Space>> = None;
        let (mut had, mut last) = (0usize, std::time::Instant::now() - STEP_EVERY);
        let mut more = !from_cache;
        loop {
            if more {
                match reading_file.extend() {
                    Ok(Extended::Appended { more: m, .. }) => more = m,
                    Ok(Extended::Same) => more = false,
                    // Changed while it was read: the blocking read, from the start.
                    Ok(Extended::Shrunk | Extended::Rewritten) | Err(_) => return self.alone(i),
                }
            }
            let len = file.parsed.len();
            let due = !more || last.elapsed() >= STEP_EVERY;
            if due && (len != had || shown.is_none()) {
                let next = match shown.as_ref().and_then(|s| s.appended_in(&[had], s.order)) {
                    Some(grown) => Arc::new(grown),
                    None => Arc::new(build(&file)),
                };
                had = len;
                last = std::time::Instant::now();
                if more {
                    step(next.clone());
                }
                shown = Some(next);
            }
            if !more {
                break;
            }
        }
        if !from_cache {
            log::info!("read {} again with its own Log Format: {} lines in {:.2?}", f.path.display(), had, started.elapsed());
            crate::index_cache::keep(&f.path, &options, &reading_file, started, &along);
        }
        let whole = shown?;
        // Made once: a read of it that raced this one gives its own.
        let _ = cell.set(whole);
        cell.get().cloned()
    }

    /// The Log Format file `i` reads with when shown alone (None: Auto-detect,
    /// or no such file): its Source File's Log Format, else its File's Own.
    pub fn alone_reading(&self, i: usize) -> Option<&LogFormat> {
        self.alone_formats.get(i).and_then(Option::as_ref)
    }

    /// File `i`'s lines as read with its own Log Format ([`Space::alone_reading`],
    /// its Source File's): this space's own read when that is the format it
    /// reads with, else the file read alone (blocking the first time: run it
    /// off the UI thread). For a pass over every line of the file by its
    /// columns (the Telemetry Model, `otel`).
    pub fn own_parsed(&self, i: usize) -> Option<ParsedFile> {
        let f = self.files.get(i)?;
        if !self.alone_is_read_again(i) {
            return Some(f.parsed.clone());
        }
        let alone = self.alone(i)?;
        alone.files.first().map(|f| f.parsed.clone())
    }

    /// File `i`'s lines as this space read them: for reading their text
    /// with no parsing (the first line, an OTLP line).
    pub fn file_parsed(&self, i: usize) -> Option<&ParsedFile> {
        self.files.get(i).map(|f| &f.parsed)
    }

    /// Whether showing file `i` alone reads it again: its Log Format differs
    /// from the one this space reads with.
    fn alone_is_read_again(&self, i: usize) -> bool {
        let same = |a: &Option<LogFormat>, b: &Option<LogFormat>| a.as_ref().map(|f| &f.id) == b.as_ref().map(|f| &f.id);
        self.alone_formats.get(i).is_some_and(|f| !same(f, &self.reading.format))
    }

    /// Whether `alone(i)` has work to do: the file is read again with its
    /// own Log Format and that was not done yet. False once it is made (a
    /// file shown again at once) and for a file read as this space reads it.
    pub fn alone_needs_read(&self, i: usize) -> bool {
        self.alone.get(i).is_some_and(|c| c.get().is_none()) && self.alone_is_read_again(i)
    }

    /// Whether Log Format ids `formats` are what each file reads with alone
    /// here, in order: a Live build is added to only while they hold.
    pub fn alone_formats_are(&self, formats: &[Option<LogFormat>]) -> bool {
        self.alone_formats.len() == formats.len() && self.alone_formats.iter().zip(formats).all(|(a, b)| a.as_ref().map(|f| &f.id) == b.as_ref().map(|f| &f.id))
    }

    /// File `i` as a space of its own, read with `alone_formats[i]`.
    fn read_alone(&self, i: usize, f: &SpaceFile) -> Space {
        if !self.alone_is_read_again(i) {
            // Its lines as this space read them: with this space's Log Format.
            return Self::of_ordered(f.name.clone(), vec![f.again()], self.reading.clone(), None, self.order, RotationNumbering::default(), &[], self.buckets, self.labels);
        }
        let format = self.alone_formats[i].clone();
        let reading = Reading::of(format.clone(), self.reading.kept.clone());
        let mut file = f.again();
        file.mismatch = false;
        if !f.missing {
            let t = std::time::Instant::now();
            let again = if f.held {
                // A Live file's lines are in memory: indexed again from those bytes.
                match f.parsed.indexed.as_ref() {
                    Some(held) => log_core::index::file::IndexedFile::index_now(held.source.clone(), crate::formats::options_of(format.as_ref())).map(|x| {
                        let mut p = ParsedFile::from_indexed(x);
                        p.raw_breaks = f.parsed.raw_breaks.clone();
                        p
                    }).map_err(io::Error::other),
                    None => Ok(f.parsed.clone()),
                }
            } else {
                let along: Vec<PathBuf> = self.files.iter().map(|x| x.path.clone()).collect();
                crate::formats::parsed_along(&f.path, format.as_ref(), &along)
            };
            file.parsed = match again {
                Ok(p) => {
                    log::info!("read {} again with its own Log Format: {} lines in {:.2?}", f.path.display(), p.len(), t.elapsed());
                    p
                }
                Err(e) => {
                    log::warn!("read file failed: {} ({}): {}", log_core::fail::file_name(&f.path), f.path.display(), log_core::fail::describe(&e));
                    ParsedFile::failed(format!("{}: {e}", f.path.display()))
                }
            };
        }
        Self::of_ordered(f.name.clone(), vec![file], reading, Some(vec![format]), self.order, RotationNumbering::default(), &[], self.buckets, self.labels)
    }

    pub fn len(&self) -> usize {
        self.view.len()
    }

    /// The level of row `row`: 0 other, 1 warn, 2 error.
    pub fn level_at(&self, row: usize) -> u8 {
        self.levels.at(row)
    }

    /// (errors, warns) of the rows before row `n`.
    pub fn level_prefix(&self, n: usize) -> [u32; 2] {
        self.levels.prefix(n)
    }

    /// The rows in `stretches` equal stretches, with the errors and warns of each (the overview ruler's Level lane).
    /// Counted from the levels kept, not by reading rows, so any number of stretches costs the same.
    pub fn level_stretches(&self, stretches: usize) -> Vec<crate::file::Bucket> {
        self.levels.buckets(stretches.max(1))
    }

    /// The same for this build and every build `appended` made from it:
    /// their rows are the same at the same places, a later one has more at
    /// the end. Another build (from scratch, another space) has another.
    pub fn lineage(&self) -> u64 {
        self.lineage
    }

    pub fn is_empty(&self) -> bool {
        self.view.is_empty()
    }

    /// Whether the rows come from more than one file (the SOURCE column shows).
    pub fn is_merged(&self) -> bool {
        self.files.len() > 1 || self.files.iter().any(SpaceFile::has_row_sources)
    }

    /// Row `n`'s file (by place) and line in it.
    pub fn at(&self, n: usize) -> Option<(usize, usize)> {
        self.view.get(n)
    }

    /// Reads the rows and their Filter columns (blocking: the files' locks are
    /// held while `f` runs).
    pub fn with_rows<T>(&self, f: impl FnOnce(&BoundRows<'_>, &ViewIndexRead<'_>) -> T) -> T {
        let rows = self.view.bind(&self.parsed);
        let index = self.index.read(&self.view.rows);
        f(&rows, &index)
    }

    /// The name of row `n`'s file, from the view's rows: nothing is read.
    pub fn file_name(&self, n: usize) -> Option<&str> {
        let (f, line) = self.at(n)?;
        self.files.get(f).map(|f| f.source_name(line))
    }

    /// Row `n`'s file (its place in `files`) and line in that file (0-based).
    pub fn place(&self, n: usize) -> Option<(usize, usize)> {
        self.at(n)
    }

    /// What stays the same for row `n`'s line from one build of a Live Log
    /// Space to the next, while rows are merged in above it or older lines
    /// leave: its file's id and its place among every line that file held.
    /// The Main View keys its rows by it, so the line in view keeps its
    /// place on screen. A Static Log Space's is (the file's place, its line):
    /// its rows do not change, but a switch of Row Order moves them.
    pub fn row_key(&self, n: usize) -> Option<(u64, i64)> {
        let (f, line) = self.at(n)?;
        Some(match self.files.get(f)?.row_key {
            Some((uid, first)) => (uid, first + line as i64),
            None => (f as u64, line as i64),
        })
    }

    /// Rows `from..from + count`, parsed (time, level, tag, message, source).
    pub fn parsed(&self, from: usize, count: usize) -> Vec<ParsedRow> {
        #[cfg(any(test, feature = "testing"))]
        crate::probe::parsed();
        let to = (from + count).min(self.len());
        let places: Vec<Option<(usize, usize)>> = (from..to).map(|n| self.at(n)).collect();
        let mut out = Vec::with_capacity(places.len());
        let mut i = 0;
        while i < places.len() {
            let Some((f, line)) = places[i] else {
                out.push(ParsedRow::default());
                i += 1;
                continue;
            };
            // The rows that follow on in the same file: read in one go
            // (`entries_in`: only these lines, not the 256 around a line).
            let run = places[i..].iter().enumerate().take_while(|(k, p)| **p == Some((f, line + k))).count();
            let file = &self.files[f];
            for (k, e) in file.parsed.entries_in(line..line + run).into_iter().enumerate() {
                let source = file.source_of(line + k);
                out.push(match e {
                    Some(e) => ParsedRow::of(&e, source),
                    None => ParsedRow { source, ..ParsedRow::default() },
                });
            }
            i += run;
        }
        out
    }

    /// Row `n`'s own time (µs, `None` when it has none of its own) and
    /// whether it is a Continuation Line, from the Line Index: nothing is read.
    /// The time is the adjusted one: the time in the file plus its file's Clock Offset.
    pub fn row_time(&self, n: usize) -> Option<(Option<i64>, bool)> {
        use log_core::index::meta::flags::OWN_TS;
        let (f, line) = self.at(n)?;
        let m = self.files.get(f)?.parsed.indexed.as_ref()?.meta(line)?;
        let own = (m.has_time() && m.flags & OWN_TS != 0).then_some(m.ts_us.saturating_add(self.offset_of(f)));
        Some((own, m.parent_dist > 0))
    }

    /// Row `n`'s level as the Line Index has it: nothing is read.
    pub fn row_level(&self, n: usize) -> Option<log_core::model::LogLevel> {
        let (f, line) = self.at(n)?;
        Some(self.files.get(f)?.parsed.indexed.as_ref()?.meta(line)?.level())
    }

    /// Row `n`'s text as stored, not copied (what Search matches).
    pub fn line_text(&self, n: usize) -> Option<log_core::text::Text> {
        let (f, line) = self.at(n)?;
        self.files[f].parsed.line(line)
    }

    /// Scans `range` of rows directly via `ByteSource` + `LineIndex`, without
    /// touching `RowCache` or `LineParser`. Reports `(done, total)` work units
    /// to `on_progress` and returns `None` if `cancel` is set.
    pub fn scan_rows(
        &self,
        range: std::ops::Range<usize>,
        cancel: &std::sync::atomic::AtomicBool,
        on_progress: &(dyn Fn(usize, usize) + Sync),
        match_line: &(dyn Fn(&str) -> bool + Sync),
    ) -> Option<log_core::row_set::RowSet> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let end = range.end.min(self.len());
        if range.start >= end {
            return Some(log_core::row_set::RowSet::new());
        }
        let span = end - range.start;
        // Single unmerged file: rows map 1:1 with file lines.
        if self.files.len() == 1
            && self.at(range.start) == Some((0, range.start))
            && self.at(end - 1) == Some((0, end - 1))
        {
            let done = AtomicUsize::new(0);
            let lines = self.files[0].parsed.scan_raw(
                range.start..end,
                cancel,
                &|n| {
                    let d = done.fetch_add(n, Ordering::Relaxed) + n;
                    on_progress(d, span);
                },
                match_line,
            )?;
            let mut out: log_core::row_set::RowSet = lines.into_iter().collect();
            out.optimize();
            return Some(out);
        }
        // Small sub-range on a merged space (e.g. incremental Live tail batch):
        // scan only the referenced rows instead of whole files.
        if span < 4_096 {
            let rows: Vec<usize> = (range.start..end).collect();
            let hits = self.scan_listed(&rows, cancel, on_progress, match_line)?;
            let mut out: log_core::row_set::RowSet = hits.into_iter().collect();
            out.optimize();
            return Some(out);
        }
        // Merged multi-file space: scan each file sequentially in raw blocks into
        // a compact per-file bitset, then resolve `range` rows in parallel.
        let file_total: usize = self.files.iter().map(|f| f.parsed.len()).sum();
        let total_work = (file_total + span).max(1);
        let done = AtomicUsize::new(0);
        let mut file_bits: Vec<Vec<u64>> = Vec::with_capacity(self.files.len());
        for file in &self.files {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let len = file.parsed.len();
            let mut bits = vec![0u64; len.div_ceil(64)];
            if file.parsed.indexed.is_some() {
                let hits = file.parsed.scan_raw(
                    0..len,
                    cancel,
                    &|n| {
                        let d = done.fetch_add(n, Ordering::Relaxed) + n;
                        on_progress(d, total_work);
                    },
                    match_line,
                )?;
                for line in hits {
                    if let Some(word) = bits.get_mut(line / 64) {
                        *word |= 1u64 << (line % 64);
                    }
                }
            } else {
                for l in 0..len {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    if file.parsed.line(l).is_some_and(|t| match_line(&t)) {
                        bits[l / 64] |= 1u64 << (l % 64);
                    }
                }
                let d = done.fetch_add(len, Ordering::Relaxed) + len;
                on_progress(d, total_work);
            }
            file_bits.push(bits);
        }
        let matched = log_core::par::filter_parts(range.start..end, cancel, |part, out| {
            let count = part.len();
            for row in part {
                if let Some((f, line)) = self.at(row) {
                    if file_bits[f].get(line / 64).is_some_and(|w| (w >> (line % 64)) & 1 != 0) {
                        out.push(row);
                    }
                }
            }
            let d = done.fetch_add(count, Ordering::Relaxed) + count;
            on_progress(d, total_work);
        })?;
        let mut out: log_core::row_set::RowSet = matched.into_iter().collect();
        out.optimize();
        Some(out)
    }

    /// Scans specific ascending `rows` (e.g. Focus Find) directly via
    /// `ByteSource` + `LineIndex` without touching `RowCache` or `LineParser`.
    pub fn scan_listed(
        &self,
        rows: &[usize],
        cancel: &std::sync::atomic::AtomicBool,
        on_progress: &(dyn Fn(usize, usize) + Sync),
        match_line: &(dyn Fn(&str) -> bool + Sync),
    ) -> Option<Vec<usize>> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        if rows.is_empty() {
            return Some(Vec::new());
        }
        let mut per_file: Vec<Vec<(usize, usize)>> = vec![Vec::new(); self.files.len()];
        for &row in rows {
            if let Some((f, line)) = self.at(row) {
                per_file[f].push((line, row));
            }
        }
        let total = rows.len().max(1);
        let done = AtomicUsize::new(0);
        let mut matched: Vec<usize> = Vec::new();
        for (f, mut pairs) in per_file.into_iter().enumerate() {
            if pairs.is_empty() {
                continue;
            }
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            pairs.sort_unstable_by_key(|&(line, row)| (line, row));
            let file = &self.files[f];
            if file.parsed.indexed.is_some() {
                let mut lines: Vec<usize> = Vec::with_capacity(pairs.len());
                for &(line, _) in &pairs {
                    if lines.last() != Some(&line) {
                        lines.push(line);
                    }
                }
                let hit_lines = file.parsed.scan_selected_raw(
                    &lines,
                    cancel,
                    &|n| {
                        let d = done.fetch_add(n, Ordering::Relaxed) + n;
                        on_progress(d, total);
                    },
                    match_line,
                )?;
                let mut hi = 0usize;
                for &(line, row) in &pairs {
                    while hi < hit_lines.len() && hit_lines[hi] < line {
                        hi += 1;
                    }
                    if hi < hit_lines.len() && hit_lines[hi] == line {
                        matched.push(row);
                    }
                }
            } else {
                for &(line, row) in &pairs {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    if file.parsed.line(line).is_some_and(|t| match_line(&t)) {
                        matched.push(row);
                    }
                }
                let d = done.fetch_add(pairs.len(), Ordering::Relaxed) + pairs.len();
                on_progress(d, total);
            }
        }
        matched.sort_unstable();
        Some(matched)
    }

    /// Row `n`'s text as stored, and the name of its file.
    pub fn raw(&self, n: usize) -> Option<(String, String)> {
        #[cfg(any(test, feature = "testing"))]
        crate::probe::raw();
        let (f, line) = self.at(n)?;
        let file = &self.files[f];
        Some((file.parsed.line(line).map(|t| t.to_string()).unwrap_or_default(), file.source_name(line).to_string()))
    }

    /// The first row whose clock is at or after `target` (ms since midnight),
    /// and its time cell; rows without a time are passed over (blocking).
    /// A clock has no date: in a file of several days it is the first row at
    /// or after it from the top, so in the first day that reaches it.
    ///
    /// Found by halves over the Line Index's timestamps (rows are in time
    /// order), day by day; the row found is then read and its clock checked
    /// against its timestamp. When they differ (a time with a zone, no Line
    /// Index), the rows are read from the top instead.
    ///
    /// When the rows are not in time order (`in_time_order`) there is no
    /// halving: the rows are read from the top, and the first at or after
    /// `target` is the answer, a Late Line among them.
    pub fn first_at_or_after(&self, target: u64) -> Option<(usize, String)> {
        if !self.in_time_order() {
            return self.first_at_or_after_by_reading(target);
        }
        match self.first_at_or_after_by_index(target) {
            Some(Some(found)) => Some(found),
            Some(None) => None,
            None => self.first_at_or_after_by_reading(target),
        }
    }

    /// [`Self::first_at_or_after`] from the Line Index: `None` when it cannot
    /// say (a row without a Line Index, a clock that is not its timestamp's).
    fn first_at_or_after_by_index(&self, target: u64) -> Option<Option<(usize, String)>> {
        use log_core::index::meta::{NO_TIME, flags::OWN_TS};
        const DAY_US: i64 = 86_400_000_000;
        let len = self.len();
        // Row `n`'s timestamp, own or taken (None: no Line Index).
        // Adjusted by its file's Clock Offset (a row with no time stays so).
        let ts = |n: usize| -> Option<i64> {
            let (f, line) = self.at(n)?;
            let t = self.files.get(f)?.parsed.indexed.as_ref()?.meta(line)?.ts_us;
            Some(if t == NO_TIME { t } else { t.saturating_add(self.offset_of(f)) })
        };
        let own = |n: usize| -> Option<bool> {
            let (f, line) = self.at(n)?;
            let m = self.files.get(f)?.parsed.indexed.as_ref()?.meta(line)?;
            Some(m.has_time() && m.flags & OWN_TS != 0)
        };
        // The first row at or after `at` (µs) that has a time of its own.
        // A row with no time (NO_TIME) is of a file with no timestamp at all
        // (a file's lines before its first time take that time): the merge
        // puts those rows after every timed row, so they count as after
        // any time and nothing past the first of them is looked at.
        let first_from = |at: i64| -> Option<Option<usize>> {
            let (mut lo, mut hi) = (0, len);
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let t = ts(mid)?;
                if t != NO_TIME && t < at { lo = mid + 1 } else { hi = mid }
            }
            for n in lo..len {
                if ts(n)? == NO_TIME {
                    return Some(None);
                }
                if own(n)? {
                    return Some(Some(n));
                }
            }
            Some(None)
        };
        let target_us = target as i64 * 1000;
        let mut at = i64::MIN + 1;
        loop {
            let Some(n) = first_from(at)? else { return Some(None) };
            let t = ts(n)?;
            let day = t.div_euclid(DAY_US);
            let wanted = day * DAY_US + target_us;
            if t < wanted {
                // Not yet in this row's day: look later in it (or the next day).
                at = wanted;
                continue;
            }
            // Check the row found: its clock is its timestamp's (as in the
            // file: the time the row shows is not adjusted by the Clock Offset).
            let row = self.parsed(n, 1).pop()?;
            let clock = clock_ms(row.time())?;
            let in_file = t.saturating_sub(self.offset_us(self.at(n)?.0));
            if clock as i64 != in_file.div_euclid(1000).rem_euclid(DAY_US / 1000) {
                return None;
            }
            return Some(Some((n, row.time().to_string())));
        }
    }

    /// [`Self::first_at_or_after`] by reading the rows from the top.
    fn first_at_or_after_by_reading(&self, target: u64) -> Option<(usize, String)> {
        const CHUNK: usize = 4096;
        let mut from = 0;
        while from < self.len() {
            let rows = self.parsed(from, CHUNK);
            // The clock the row shows, moved by its file's Clock Offset.
            let clock_at = |i: usize, r: &ParsedRow| {
                let off_ms = self.offset_us(self.at(from + i)?.0).div_euclid(1000);
                let c = clock_ms(r.time())?;
                Some(if off_ms == 0 { c } else { (c as i64 + off_ms).rem_euclid(86_400_000) as u64 })
            };
            if let Some(i) = rows.iter().enumerate().position(|(i, r)| clock_at(i, r).is_some_and(|t| t >= target)) {
                return Some((from + i, rows[i].time().to_string()));
            }
            from += rows.len().max(1);
        }
        None
    }

    /// Row `n`'s own timestamp (µs) from the Line Index, when the line has
    /// one (a Continuation Line has none of its own). The adjusted time: the
    /// time in the file plus its file's Clock Offset, which Time Delta and
    /// the gaps between rows go by.
    pub fn own_time(&self, n: usize) -> Option<i64> {
        let (f, line) = self.at(n)?;
        let m = self.files[f].parsed.indexed.as_ref()?.meta(line)?;
        (m.flags & log_core::index::meta::flags::OWN_TS != 0).then_some(m.ts_us.saturating_add(self.offset_of(f)))
    }

    /// File `file`'s Clock Offset in µs (0 for a file that has none, or no
    /// such file, or when the rows are not in Row Order Time): the time of its
    /// rows is the time in the file plus this. The offset set on the file is
    /// kept for when the space is in Time again.
    pub fn offset_us(&self, file: usize) -> i64 {
        self.offset_of(file)
    }

    fn offset_of(&self, file: usize) -> i64 {
        if self.order.is_time() { self.files.get(file).map_or(0, |f| f.offset_us) } else { 0 }
    }

    /// How the rows are ordered.
    pub fn row_order(&self) -> RowOrder {
        self.order
    }

    /// Whether the times of the rows go the way the rows do, so a time can be
    /// found by halves: Time always, a space of one file (its lines), and the
    /// other orders when no row is earlier than the one above and the rows
    /// with no time come last.
    pub fn in_time_order(&self) -> bool {
        !self.skewed() || self.skew.ordered
    }

    /// Whether the rows may be out of time order, and the space keeps what
    /// says so ([`Skew`]): not in Time, and of more than one file.
    fn skewed(&self) -> bool {
        !self.order.is_time() && self.files.len() > 1
    }

    /// How much earlier (seconds) row `row`'s own time is than the newest own
    /// time above it, when it is a Late Line: it has a time of its own (not a
    /// Continuation Line) that is below one above it. None for any other row,
    /// and for every row in Time.
    pub fn late(&self, row: usize) -> Option<f64> {
        if !self.skewed() {
            return None;
        }
        let (f, line) = self.at(row)?;
        let m = self.files.get(f)?.parsed.indexed.as_ref()?.meta(line)?;
        let own = own_time_of(&m)?;
        let above = *self.skew.above.get(row)?;
        (own < above).then(|| above.saturating_sub(own) as f64 / 1e6)
    }

    /// The row whose timestamp row `n` goes by: itself when it has one, its
    /// Parent Line's row when it is a Continuation Line; None when neither
    /// has a timestamp.
    pub fn timed_row(&self, n: usize) -> Option<usize> {
        if self.own_time(n).is_some() {
            return Some(n);
        }
        let (f, line) = self.at(n)?;
        let parent = self.files[f].parsed.indexed.as_ref()?.meta(line)?.parent_of(line)?;
        let row = self.row_of(f, parent)?;
        self.own_time(row).map(|_| row)
    }

    /// The rows of row `n`'s block, in order: its Parent Line (itself when it
    /// is no Continuation Line) and every Continuation Line of it that is
    /// shown, at most `max`. Just `n` when the block is longer and `n` is
    /// past the first `max`, or when the file has no Line Index.
    pub fn block(&self, n: usize, max: usize) -> Vec<usize> {
        let Some((f, line)) = self.at(n) else { return Vec::new() };
        let Some(ix) = self.files[f].parsed.indexed.as_ref() else { return vec![n] };
        let parent = ix.meta(line).and_then(|m| m.parent_of(line)).unwrap_or(line);
        let mut out = Vec::new();
        let mut l = parent;
        while out.len() < max {
            if l != parent && !ix.meta(l).is_some_and(|m| m.parent_of(l) == Some(parent)) {
                break;
            }
            if let Some(r) = self.row_of(f, l) {
                out.push(r);
            }
            l += 1;
        }
        if out.contains(&n) { out } else { vec![n] }
    }

    /// Row `n`'s MODULE (empty when it has none), read again from its line.
    pub fn module_of(&self, n: usize) -> String {
        let Some((f, line)) = self.at(n) else { return String::new() };
        self.files[f].parsed.entry(line).map(|e| e.tag().to_string()).unwrap_or_default()
    }

    /// What the Go to time field holds is a time this space has.
    pub fn has_time(&self, g: GoTo) -> Option<u64> {
        match (g, self.stats.first_ms, self.stats.last_ms) {
            (GoTo::At(t), Some(a), Some(b)) if t >= a && t <= b => Some(t),
            _ => None,
        }
    }

    /// Takes the rows after those `skew` has (a build's before it was added
    /// to, or none): the greatest own time above each, whether the rows are in
    /// time order, and the rows with the earliest and the latest own time.
    fn track(&self, skew: &mut Skew) {
        use log_core::index::meta::NO_TIME;
        let n = self.len();
        if skew.above.len() > n {
            *skew = Skew::default();
        }
        // Each file's index is locked once, not once a row.
        let data: Vec<_> = self.files.iter().map(|f| f.parsed.indexed.as_ref().map(|ix| ix.indexed.data.read())).collect();
        for row in skew.above.len()..n {
            let meta = self.at(row).and_then(|(f, line)| data.get(f)?.as_ref()?.file.meta.get(line).copied());
            skew.above.push(skew.max_own);
            let Some(m) = meta else { continue };
            if m.ts_us == NO_TIME {
                skew.untimed = true;
            } else if skew.untimed || m.ts_us < skew.max_ts {
                skew.ordered = false;
            } else {
                skew.max_ts = m.ts_us;
            }
            if let Some(t) = own_time_of(&m) {
                skew.max_own = skew.max_own.max(t);
                if skew.min.is_none_or(|(least, _)| t < least) {
                    skew.min = Some((t, row));
                }
                if skew.max.is_none_or(|(most, _)| t >= most) {
                    skew.max = Some((t, row));
                }
            }
        }
    }

    /// Error / Warn counts in `buckets` stretches, `labels` clock labels, the
    /// first and last clock. The rows from `from` on are counted (and their
    /// levels added to `levels`); `st` holds the counts of the rows before.
    /// The levels come from the Line Index: no line is read for them. The
    /// clocks are those of the first and the last row that has one, looked
    /// for among the `CLOCK_TRIES` rows with a time at either end; when the
    /// rows are not in time order, those of the rows with the earliest and
    /// the latest time (`skew`, which holds what the rows before `from` were).
    fn count(&self, from: usize, mut st: Stats, levels: &mut Levels, skew: &mut Skew) -> Stats {
        use std::collections::VecDeque;
        let (buckets, labels) = (self.buckets, self.labels);
        let n = self.len();
        levels.truncate(from);
        // Rows with a time of their own: the first ones and the last ones.
        let mut head: Vec<usize> = Vec::new();
        let mut tail: VecDeque<usize> = VecDeque::with_capacity(CLOCK_TRIES);
        {
            // Each file's index is locked once, not once a row.
            let data: Vec<_> = self.files.iter().map(|f| f.parsed.indexed.as_ref().map(|ix| ix.indexed.data.read())).collect();
            for row in from..n {
                let meta = self.at(row).and_then(|(f, line)| data.get(f)?.as_ref()?.file.meta.get(line).copied());
                levels.push(match meta.and_then(|m| crate::file::level_marker(m.level())) {
                    Some(crate::file::ERROR_MARK) => {
                        st.errors += 1;
                        2
                    }
                    Some(_) => {
                        st.warns += 1;
                        1
                    }
                    None => 0,
                });
                if meta.is_some_and(|m| m.has_time()) {
                    if head.len() < CLOCK_TRIES {
                        head.push(row);
                    }
                    if tail.len() == CLOCK_TRIES {
                        tail.pop_front();
                    }
                    tail.push_back(row);
                }
            }
        }
        let clock_of = |row: &usize| self.parsed(*row, 1).first().and_then(|r| clock_ms(r.time()));
        if st.first_ms.is_none() {
            st.first_ms = head.iter().find_map(clock_of);
        }
        if let Some(t) = tail.iter().rev().find_map(clock_of) {
            st.last_ms = Some(t);
        }
        if self.skewed() {
            // The first and the last row are not the earliest and the latest.
            self.track(skew);
            if let Some(t) = skew.min.and_then(|(_, row)| clock_of(&row)) {
                st.first_ms = Some(t);
            }
            if let Some(t) = skew.max.and_then(|(_, row)| clock_of(&row)) {
                st.last_ms = Some(t);
            }
        }
        // The stretches and the clock labels are over every row, counted from the levels kept.
        st.buckets = levels.buckets(buckets.max(1));
        st.labels = (0..labels)
            .map(|i| {
                let row = if labels > 1 { i * n.saturating_sub(1) / (labels - 1) } else { 0 };
                self.parsed(row, 1).first().map(|r| clock(r.time())).unwrap_or_default()
            })
            .collect();
        if n == 0 {
            st.labels = vec![String::new(); labels];
        }
        st
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log_core::index::view_rows::ViewRows;
    use std::io::Write;

    struct Dir(PathBuf);
    impl Dir {
        fn new(tag: &str) -> Self {
            let d = std::env::temp_dir().join(format!("log_nsh_space_{tag}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        fn file(&self, name: &str, text: &str) -> PathBuf {
            let p = self.0.join(name);
            std::fs::File::create(&p).unwrap().write_all(text.as_bytes()).unwrap();
            p
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn merges_files_by_timestamp() {
        let d = Dir::new("merge");
        let a = d.file("app.log", "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n");
        let b = d.file("gateway.log", "2026-12-08 10:00:03.000 WARN gw two\n2026-12-08 10:00:09.000 INFO gw four\n");
        let s = Space::open(space_name(&[a.clone(), b.clone()]), &[a, b], 4, 2).unwrap();
        assert!(s.name.starts_with("log_nsh_space_merge"), "{}", s.name);
        assert!(s.is_merged());
        let rows = s.parsed(0, 10);
        let msgs: Vec<_> = rows.iter().map(|r| (&*r.source, r.message())).collect();
        assert_eq!(msgs, vec![("app.log", "api one"), ("gateway.log", "gw two"), ("app.log", "api three"), ("gateway.log", "gw four")]);
        assert_eq!((s.stats.errors, s.stats.warns), (1, 1));
        assert_eq!(s.first_at_or_after(clock_ms("10:00:04").unwrap()).map(|(n, _)| n), Some(2));
        assert_eq!(s.raw(1).map(|(_, f)| f), Some("gateway.log".to_string()));
    }

    #[test]
    fn rows_carry_their_stored_text_to_paint() {
        // What Markers and Text Highlights are found in comes with the row
        // (ticket 05): drawing it reads nothing again.
        let d = Dir::new("raw");
        let a = d.file("app.log", "2026-12-08 10:00:01.000 INFO api one\n  at Foo.bar(Foo.java:3)\n2026-12-08 10:00:05.000 ERROR api é three\n");
        let s = Space::open(space_name(&[a.clone()]), &[a], 4, 2).unwrap();
        let rows = s.parsed(0, 10);
        assert_eq!(rows.len(), 3);
        for (n, r) in rows.iter().enumerate() {
            assert_eq!(Some(r.raw.to_string()), s.raw(n).map(|(t, _)| t), "row {n}");
        }
        assert_eq!(rows[1].raw.as_str(), "  at Foo.bar(Foo.java:3)");
    }

    #[test]
    fn goes_to_time_with_an_untimed_file_merged_in() {
        let d = Dir::new("gototime_untimed");
        // 100 rows 10:00..11:39, one a minute; the untimed file's rows come after them all.
        let a = d.file("app.log", &(0..100).map(|i| format!("2026-12-08 {}:{:02}:00.000 INFO api line {i}\n", 10 + i / 60, i % 60)).collect::<String>());
        let b = d.file("notes.txt", &(0..1000).map(|i| format!("note {i}\n")).collect::<String>());
        let s = Space::open("x".into(), &[a, b], 4, 2).unwrap();
        assert_eq!(s.len(), 1100);
        let at = |t: &str| s.first_at_or_after_by_index(clock_ms(t).unwrap()).expect("the index answers").map(|(n, _)| n);
        assert_eq!((at("09:00"), at("10:30"), at("11:39"), at("11:40")), (Some(0), Some(30), Some(99), None));
        for t in ["09:00", "10:30", "10:30:00.001", "11:39", "11:40"] {
            let t = clock_ms(t).unwrap();
            assert_eq!(s.first_at_or_after(t), s.first_at_or_after_by_reading(t), "{t}");
        }
    }

    #[test]
    fn goes_to_time_from_the_index_as_reading_does() {
        let d = Dir::new("gototime");
        // Lines before the first time, Continuation Lines, three days, a day skipped.
        let a = d.file(
            "app.log",
            "banner\n2026-12-08 22:00:00.000 INFO a one\n  at x\n2026-12-08 23:30:00.500 WARN a two\n2026-12-09 01:00:00.000 INFO a three\n  at y\n  at z\n2026-12-09 12:00:00.000 INFO a four\n2026-12-11 05:00:00.000 INFO a five\n",
        );
        let b = d.file("gw.log", "2026-12-08 23:00:00.000 INFO g one\n2026-12-09 23:59:59.999 INFO g two\n");
        let z = d.file("zoned.log", "2026-12-08T10:00:01.000+02:00 INFO z one\n2026-12-08T10:00:05.000+02:00 INFO z two\n");
        let targets = ["00:00", "01:00", "05:00", "11:59:59.999", "12:00", "21:00", "22:00:00.001", "23:15", "23:30:00.500", "23:30:00.501", "23:59:59.999", "10:00:03", "10:00:06"];
        for paths in [vec![a.clone()], vec![a.clone(), b.clone()], vec![z.clone()]] {
            let s = Space::open("x".into(), &paths, 4, 2).unwrap();
            for t in targets {
                let t = clock_ms(t).unwrap();
                assert_eq!(s.first_at_or_after(t), s.first_at_or_after_by_reading(t), "{t} in {} files", paths.len());
            }
        }
        // Found from the index, not by reading: 23:59 is first reached on the
        // second day; 05:00 on the first (its 22:00); 23:31 never.
        let s = Space::open("x".into(), &[a.clone(), b], 4, 2).unwrap();
        let at = |t: &str| s.first_at_or_after_by_index(clock_ms(t).unwrap()).expect("the index answers");
        assert!(at("23:59").is_some_and(|(_, time)| time.starts_with("2026-12-09 23:59:59.999")), "{:?}", at("23:59"));
        let s = Space::open("x".into(), &[a], 4, 2).unwrap();
        let at = |t: &str| s.first_at_or_after_by_index(clock_ms(t).unwrap()).expect("the index answers").map(|(n, _)| n);
        assert_eq!((at("05:00"), at("23:30:00.500"), at("23:31")), (Some(1), Some(3), None));
    }

    /// What the status bar and the ruler count, the slow way: every row read.
    fn counted_by_reading(s: &Space) -> (usize, usize, Option<u64>, Option<u64>) {
        let rows = s.parsed(0, s.len());
        let errors = rows.iter().filter(|r| r.marker == Some(crate::file::ERROR_MARK)).count();
        let warns = rows.iter().filter(|r| r.marker.is_some()).count() - errors;
        let clocks: Vec<u64> = rows.iter().filter_map(|r| clock_ms(r.time())).collect();
        (errors, warns, clocks.first().copied(), clocks.last().copied())
    }

    #[test]
    fn counts_from_the_index_as_the_rows_read_show() {
        let d = Dir::new("count");
        // A stack trace that names a level, lines before the first time, a blank line.
        let a = d.file(
            "app.log",
            "starting ERROR before any time\n\n2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:02.000 ERROR api two\n  at ERROR.in(Trace.java:1)\nCaused by: WARN not a level\n2026-12-08 10:00:03.500 WARN api three\n2026-12-08 10:00:04.000 FATAL api four\ntrailing WARN text\n",
        );
        let b = d.file("gw.log", "2026-12-08 10:00:02.500 WARN gw one\n2026-12-08 10:00:09.000 DEBUG gw two\n");
        for paths in [vec![a.clone()], vec![a.clone(), b.clone()]] {
            let s = Space::open("x".into(), &paths, 4, 2).unwrap();
            let st = &s.stats;
            assert_eq!((st.errors, st.warns, st.first_ms, st.last_ms), counted_by_reading(&s), "{} files", paths.len());
            assert_eq!(st.buckets.iter().map(|b| b.errors).sum::<usize>(), st.errors);
            assert_eq!(st.buckets.iter().map(|b| b.errors + b.warns + b.others).sum::<usize>(), s.len());
        }
        let s = Space::open("x".into(), &[a], 4, 2).unwrap();
        assert_eq!((s.stats.first_ms, s.stats.last_ms), (clock_ms("10:00:01"), clock_ms("10:00:04")));
    }

    #[test]
    fn a_static_space_scrolls_as_wide_as_its_widest_message_read() {
        let d = Dir::new("widest");
        let a = d.file("app.log", "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:02.000 ERROR api a much longer message here, wide\n  at a.stack.Trace(Trace.java:1) with an even longer continuation line than that\n");
        let b = d.file("gw.log", "2026-12-08 10:00:02.500 WARN gw one ✓ wide ｗｉｄｅ cells\n2026-12-08 10:00:09.000 DEBUG gw two\n");
        for paths in [vec![a.clone()], vec![a.clone(), b.clone()], vec![b.clone()]] {
            let s = Space::open("x".into(), &paths, 4, 2).unwrap();
            let read = s.parsed(0, s.len()).iter().map(|r| text_cells(r.message())).max().unwrap_or(0);
            assert_eq!(s.widest_message(), read, "{} files", paths.len());
        }
    }

    /// Bytes that grow, as a Live file does, and say how many bytes were read.
    struct Counted {
        bytes: log_core::index::BytesSource,
        read: std::sync::atomic::AtomicUsize,
    }
    impl Counted {
        fn new(text: &str) -> Arc<Self> {
            Arc::new(Self { bytes: log_core::index::BytesSource::new(text.as_bytes().to_vec()), read: Default::default() })
        }
        /// The bytes read since the last call.
        fn taken(&self) -> usize {
            self.read.swap(0, std::sync::atomic::Ordering::Relaxed)
        }
    }
    impl log_core::index::ByteSource for Counted {
        fn len(&self) -> std::io::Result<u64> {
            self.bytes.len()
        }
        fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.bytes.read_at(offset, buf)?;
            self.read.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
            Ok(n)
        }
    }

    /// A Live Log Space of one file read from `src`, and that file.
    fn live_of(src: &Arc<Counted>) -> (Space, ParsedFile) {
        let file = ParsedFile::from_indexed(log_core::index::file::IndexedFile::index_now(src.clone(), Default::default()).unwrap());
        let s = Space::of_read("live".into(), vec![SpaceFile::read("app.log".into(), "h:/a".into(), file.clone())], Reading::default(), 4, 2);
        (s, file)
    }

    #[test]
    fn rows_appended_to_a_live_space_are_counted_without_the_rows_before() {
        let mut text = String::new();
        for i in 0..20_000 {
            let level = if i % 10 == 0 { "ERROR" } else { "INFO" };
            text.push_str(&format!("2026-12-08 10:{:02}:{:02}.000 {level} api row {i} with some words to read\n", i / 60 % 60, i % 60));
        }
        let src = Counted::new(&text);
        let (s, file) = live_of(&src);
        assert_eq!((s.stats.errors, s.stats.warns), (2_000, 0));
        let had = file.len();
        // New rows: a warn, an error with a stack trace that names a level, a line with no level.
        src.bytes.append(b"2026-12-08 11:00:00.000 WARN api new one\n2026-12-08 11:00:01.000 ERROR api new two\n  at WARN.in(Trace.java:1)\n2026-12-08 11:00:02.000 DEBUG api new three\n");
        file.indexed.as_ref().unwrap().extend().unwrap();
        src.taken();
        let t = s.appended(&[had]).expect("appended");
        let read = src.taken();
        // The rows before are not read again: only the new ones and the few
        // rows the ruler's clock labels are read from.
        assert!(read < text.len() / 20, "{read} bytes read of {}", text.len());
        let st = &t.stats;
        assert_eq!((st.errors, st.warns, st.first_ms, st.last_ms), counted_by_reading(&t));
        assert_eq!((st.errors, st.warns), (2_001, 1));
        assert_eq!(st.last_ms, clock_ms("11:00:02"));
        assert_eq!(t.levels.len(), t.len());
        assert_eq!(st.buckets.iter().map(|b| b.errors + b.warns + b.others).sum::<usize>(), t.len());
    }

    /// Each column of `s`: its key, Coverage and each value's count (by its
    /// display), in key order.
    fn column_counts(s: &Space) -> Vec<(String, usize, Vec<(String, usize)>)> {
        use log_core::filter_index::ViewIndex;
        let ViewIndex::Space(sp) = &s.index else { panic!("a Log Space's index") };
        let mut out: Vec<_> = sp
            .meta
            .columns
            .iter()
            .map(|c| {
                let mut v: Vec<(String, usize)> = c.values.iter().map(|v| (v.display.clone(), v.count)).collect();
                v.sort();
                (c.key.clone(), c.covered(), v)
            })
            .collect();
        out.sort();
        out
    }

    #[test]
    fn a_live_append_adds_up_again_only_the_columns_whose_file_column_changed() {
        use log_core::filter_index::ViewIndex;
        let a = Counted::new("2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:03.000 ERROR api two\n");
        let b = Counted::new("2026-12-08 10:00:02.000 WARN gw three\n2026-12-08 10:00:04.000 DEBUG gw four\n");
        let index = |src: &Arc<Counted>| ParsedFile::from_indexed(log_core::index::file::IndexedFile::index_now(src.clone(), Default::default()).unwrap());
        let (fa, fb) = (index(&a), index(&b));
        let files = || vec![SpaceFile::read("a.log".into(), "h:/a".into(), fa.clone()), SpaceFile::read("b.log".into(), "h:/b".into(), fb.clone())];
        let s = Space::of_read("live".into(), files(), Reading::default(), 4, 2);
        // Only file a takes new lines, with values its columns have.
        a.bytes.append(b"2026-12-08 10:00:05.000 INFO api five\n2026-12-08 10:00:06.000 INFO api six\n");
        fa.indexed.as_ref().unwrap().extend().unwrap();
        let t = s.appended(&[2, 2]).expect("appended");
        assert_eq!(t.len(), 6);
        let (ViewIndex::Space(before), ViewIndex::Space(after)) = (&s.index, &t.index) else { panic!("a Log Space's index") };
        let at = |key: &str| after.meta.columns.iter().position(|c| c.key == key).unwrap();
        assert!(!before.shares_column(after, at("level")), "the level column took the new lines");
        // A column no file has a value in is the same column, not a copy.
        let empty: Vec<usize> = (0..after.meta.columns.len()).filter(|&i| after.meta.columns[i].covered() == 0 && after.meta.columns[i].values.is_empty()).collect();
        assert!(!empty.is_empty());
        // The first append adds every column up once; the next shares those its lines left alone.
        a.bytes.append(b"2026-12-08 10:00:07.000 INFO api seven\n");
        fa.indexed.as_ref().unwrap().extend().unwrap();
        let u = t.appended(&[4, 2]).expect("appended");
        let ViewIndex::Space(next) = &u.index else { panic!() };
        for &i in &empty {
            assert!(after.shares_column(next, i), "column {} copied", next.meta.columns[i].key);
        }
        assert!(!after.shares_column(next, at("level")));
        // The counts are those of a build from scratch.
        let fresh = Space::of_read("live".into(), files(), Reading::default(), 4, 2);
        assert_eq!(column_counts(&u), column_counts(&fresh));
    }

    #[test]
    fn the_widest_message_is_kept_and_grows_with_new_lines() {
        let src = Counted::new("2026-12-08 10:00:01.000 INFO api short\n");
        let (s, file) = live_of(&src);
        let short = s.parsed(0, 1)[0].message().chars().count();
        src.taken();
        assert_eq!(s.widest_message(), short);
        assert_eq!(src.taken(), 0, "widest_message reads nothing");
        let long = "x".repeat(300);
        src.bytes.append(format!("2026-12-08 10:00:02.000 INFO api {long}\n2026-12-08 10:00:03.000 INFO api y\n").as_bytes());
        file.indexed.as_ref().unwrap().extend().unwrap();
        let t = s.appended(&[1]).expect("appended");
        // A longer line appended widens the view.
        assert_eq!(t.widest_message(), t.parsed(1, 1)[0].message().chars().count());
        assert!(t.widest_message() > s.widest_message());
        src.taken();
        assert!(t.widest_message() >= 300);
        assert_eq!(src.taken(), 0, "widest_message reads nothing");
    }

    /// How long a large file takes to open, and a screen of rows to read:
    /// `LOG_PROBE_LINES=3000000 cargo test --lib space::tests::probe -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn probe_open_of_a_large_file() {
        use std::time::Instant;
        let lines: usize = std::env::var("LOG_PROBE_LINES").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
        let d = Dir::new("probe");
        let p = d.0.join("big.log");
        {
            let mut w = std::io::BufWriter::new(std::fs::File::create(&p).unwrap());
            for i in 0..lines {
                let (s, ms) = (i / 1000, i % 1000);
                let level = match i % 97 {
                    0 => "ERROR",
                    1..=3 => "WARN",
                    _ => "INFO",
                };
                writeln!(w, "2026-12-08 {:02}:{:02}:{:02}.{ms:03} {level} billing.gateway request id={i} took {}ms user=u{} path=/api/v1/orders/{}", s / 3600 % 24, s / 60 % 60, s % 60, i % 250, i % 5000, i * 7).unwrap();
                if i % 97 == 0 {
                    writeln!(w, "  at com.example.Gateway.call(Gateway.java:{})", i % 400).unwrap();
                }
            }
        }
        let size = std::fs::metadata(&p).unwrap().len() >> 20;
        let t = Instant::now();
        let file = crate::formats::parsed_as(&p, None).unwrap();
        let indexed = t.elapsed();
        drop(file);
        let t = Instant::now();
        let s = Space::open("big".into(), std::slice::from_ref(&p), 600, 6).unwrap();
        let opened = t.elapsed();
        let t = Instant::now();
        let mut read = 0;
        for k in 0..200 {
            read += s.parsed(k * (s.len() / 200) / 64 * 64, 64).len();
        }
        let screens = t.elapsed();
        println!("{size} MB, {} rows: index {indexed:.2?}, open (index + count + widest) {opened:.2?}, {} errors, {} warns, widest {}", s.len(), s.stats.errors, s.stats.warns, s.widest_message());
        println!("a block of 64 rows read cold: {:.2?} ({read} rows)", screens / 200);
        // Go to a time near the end: from the index, then by reading (as before).
        let last = s.parsed(s.len() - 1, 1)[0].time().to_string();
        let target = clock_ms(&last).unwrap().saturating_sub(1000);
        let t = Instant::now();
        let fast = s.first_at_or_after(target);
        let by_index = t.elapsed();
        let t = Instant::now();
        let slow = s.first_at_or_after_by_reading(target);
        println!("go to {} near the end: from the index {by_index:.2?}, by reading {:.2?} (row {:?})", crate::file::fmt_clock(target), t.elapsed(), fast.as_ref().map(|f| f.0));
        assert_eq!(fast, slow);
        let t = Instant::now();
        let slow = counted_by_reading(&s);
        println!("the count by reading every row (as before): {:.2?} {slow:?}", t.elapsed());
    }

    #[test]
    fn names_a_space_by_its_files() {
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(space_name(&[p("/x/payments/app.log")]), "app.log");
        assert_eq!(space_name(&[p("/x/payments/app.log"), p("/x/payments/gw.log")]), "payments");
        assert_eq!(space_name(&[p("/x/a/app.log"), p("/x/b/gw.log")]), "app");
    }

    #[test]
    fn numbers_a_name_that_is_taken() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(numbered("payments", &t(&["api"])), "payments");
        assert_eq!(numbered("payments", &t(&["payments"])), "payments 2");
        assert_eq!(numbered("app.log", &t(&["app.log", "app 2.log"])), "app 3.log");
        assert_eq!(numbered("db.log.1.gz", &t(&["db.log.1.gz"])), "db 2.log.1.gz");
        assert_eq!(numbered(".env", &t(&[".env"])), ".env 2");
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(file_names(&[p("/a/app.log"), p("/b/app.log"), p("/b/gw.log")], &t(&["gw.log"])), t(&["app.log", "app 2.log", "gw 2.log"]));
    }

    #[test]
    fn new_lines_are_added_at_the_end_without_a_rebuild() {
        use log_core::index::BytesSource;
        use log_core::index::file::IndexedFile;
        let grow = |text: &str| {
            let src = Arc::new(BytesSource::new(text.as_bytes().to_vec()));
            let file = IndexedFile::index_now(src.clone(), Default::default()).unwrap();
            (src, ParsedFile::from_indexed(file))
        };
        let (a_src, a) = grow("2026-12-08 10:00:01.000 INFO api one\n");
        let (b_src, b) = grow("2026-12-08 10:00:02.000 WARN gw two\n");
        let files = vec![SpaceFile::read("app.log".into(), "prod-2:/a".into(), a.clone()), SpaceFile::read("gw.log".into(), "prod-2:/b".into(), b.clone())];
        let s = Space::of_read("prod-2".into(), files, Reading::default(), 4, 2);
        assert_eq!(s.len(), 2);
        a_src.append(b"2026-12-08 10:00:04.000 ERROR api four\n");
        b_src.append(b"2026-12-08 10:00:03.000 INFO gw three\n");
        a.indexed.as_ref().unwrap().extend().unwrap();
        b.indexed.as_ref().unwrap().extend().unwrap();
        let t = s.appended(&[1, 1]).expect("appended");
        let msgs: Vec<_> = t.parsed(0, 9).iter().map(|r| r.message().to_string()).collect();
        assert_eq!(msgs, vec!["api one", "gw two", "gw three", "api four"]);
        assert_eq!((t.stats.errors, t.stats.warns), (1, 1));
        assert_eq!(t.row_of(0, 1), Some(3));
        // A line older than the last row: only a build from scratch places it.
        b_src.append(b"2026-12-08 10:00:00.000 INFO gw early\n");
        b.indexed.as_ref().unwrap().extend().unwrap();
        assert!(t.appended(&[2, 2]).is_none());
    }

    #[test]
    fn a_file_not_there_is_kept_empty_and_missing() {
        let d = Dir::new("missing");
        let a = d.file("api.log", "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n");
        let gone = d.0.join("worker.log");
        let s = Space::open_named("pay".into(), &[a, gone.clone()], &["api.log".into(), "worker.log".into()], None, 4, 2).unwrap();
        assert_eq!(s.files.iter().map(|f| (f.name.as_str(), f.missing)).collect::<Vec<_>>(), vec![("api.log", false), ("worker.log", true)]);
        assert_eq!(s.files[1].path, gone);
        assert_eq!(s.len(), 2);
        assert!(s.alone(1).unwrap().is_empty());
        assert!(s.alone(1).unwrap().files[0].missing);
    }

    fn lib() -> Vec<LogFormat> {
        let f = |id: &str, name: &str, template: &str, glob: &str| LogFormat { id: id.into(), name: name.into(), template: template.into(), globs: vec![glob.into()], reader: None, mapping_gone: false };
        vec![
            f("api", "api", "%{TIMESTAMP:timestamp} %{LEVEL:level} %{INT:pid} %{NOTSPACE:module} %{GREEDY:message}", "api*.log"),
            f("worker", "worker", "%{TIMESTAMP:timestamp} [%{DATA:thread}] %{LEVEL:level} %{GREEDY:message}", "worker*.log"),
        ]
    }

    #[test]
    fn a_log_space_of_several_files_reads_them_with_its_own_format() {
        let d = Dir::new("fmt");
        let api = d.file("api.log", "2026-12-08 10:00:01.000 INFO 42 checkout api one\n2026-12-08 10:00:05.000 ERROR 42 checkout api three\n");
        let worker = d.file("worker.log", "2026-12-08 10:00:03.000 [pool-1] WARN worker two\n");
        let lib = lib();
        let names = |s: &Space| s.reading.format.as_ref().map(|f| f.name.clone());
        // One file: its own format.
        let one = Space::open_in(&lib, "w".into(), std::slice::from_ref(&worker), &[], None, 4, 2).unwrap();
        assert_eq!(names(&one), Some("worker".into()));
        assert_eq!(one.reading.fields, vec!["timestamp", "thread", "level", "message"]);
        assert_eq!(one.reading.kept, None);
        // Made from two files: the first file's format reads both, and is kept.
        let both = Space::open_in(&lib, "pay".into(), &[api.clone(), worker.clone()], &[], None, 4, 2).unwrap();
        assert_eq!(names(&both), Some("api".into()));
        assert_eq!(both.reading.kept, Some(FormatChoice::Format("api".into())));
        assert_eq!(both.reading.fields, vec!["timestamp", "level", "pid", "module", "message"]);
        // The worker's line, not matched by "api": still one row, its text in MESSAGE (rule 39).
        let rows = both.parsed(0, 9);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().any(|r| &*r.source == "worker.log" && r.message().contains("worker two")), "{rows:?}");
        let api_row = rows.iter().find(|r| &*r.source == "api.log").unwrap();
        assert_eq!((api_row.tag(), Some(api_row.field("pid").0)), ("checkout", Some("42")));
        // Its own format, kept: "worker" reads both; a file Shown Alone reads with its own format (ADR-0029), not the Log Space's.
        let other = Space::open_in(&lib, "pay".into(), &[api.clone(), worker.clone()], &[], Some(FormatChoice::Format("worker".into())), 4, 2).unwrap();
        assert_eq!(names(&other), Some("worker".into()));
        assert_eq!(names(&other.alone(0).unwrap()), Some("api".into()));
        // One file left: its own format reads it, the Log Space's is kept.
        let left = Space::open_in(&lib, "pay".into(), std::slice::from_ref(&worker), &[], Some(FormatChoice::Format("api".into())), 4, 2).unwrap();
        assert_eq!(names(&left), Some("worker".into()));
        assert_eq!(left.reading.kept, Some(FormatChoice::Format("api".into())));
        // Auto-detect for the Log Space: every file by Auto-detect.
        let auto = Space::open_in(&lib, "pay".into(), &[api, worker], &[], Some(FormatChoice::AutoDetect), 4, 2).unwrap();
        assert_eq!((names(&auto), auto.reading.fields.len()), (None, 4));
        // The width kept is that of the MESSAGE as the space's format reads it.
        for s in [&one, &both, &other, &left, &auto] {
            let read = s.parsed(0, s.len()).iter().map(|r| text_cells(r.message())).max().unwrap_or(0);
            assert_eq!(s.widest_message(), read, "{:?}", names(s));
        }
    }

    #[test]
    fn a_file_without_timestamps_in_the_format_sorts_last_and_is_marked() {
        let d = Dir::new("nots");
        let api = d.file("api.log", "2026-12-08 10:00:01.000 INFO 42 checkout api one\n2026-12-08 10:00:05.000 ERROR 42 checkout api three\n");
        let jobs = d.file("worker.log", "job 1 started\njob 1 done\njob 2 started\n");
        let s = Space::open_in(&lib(), "pay".into(), &[jobs, api], &["worker.log".into(), "api.log".into()], Some(FormatChoice::Format("api".into())), 4, 2).unwrap();
        let rows: Vec<_> = s.parsed(0, 9).iter().map(|r| (r.source.to_string(), r.message().to_string(), r.level().to_string(), r.tag().to_string())).collect();
        assert_eq!(rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), vec!["api.log", "api.log", "worker.log", "worker.log", "worker.log"], "{rows:?}");
        assert_eq!((rows[2].1.as_str(), rows[2].2.as_str(), rows[2].3.as_str()), ("job 1 started", "", ""));
        let marked: Vec<_> = s.files.iter().map(|f| (f.name.as_str(), f.mismatch)).collect();
        assert_eq!(marked, vec![("worker.log", true), ("api.log", false)]);
    }

    #[test]
    fn shows_one_file_alone() {
        let d = Dir::new("alone");
        let a = d.file("app.log", "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n");
        let b = d.file("gateway.log", "2026-12-08 10:00:03.000 WARN gw two\n");
        let s = Space::open_named("pay".into(), &[a, b], &["mine.log".into()], None, 4, 2).unwrap();
        assert_eq!(s.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), vec!["mine.log", "gateway.log"]);
        let gw = s.alone(1).unwrap();
        assert!(!gw.is_merged());
        assert_eq!((gw.len(), gw.name.as_str(), gw.stats.warns, gw.stats.errors), (1, "gateway.log", 1, 0));
        assert!(Arc::ptr_eq(&gw, &s.alone(1).unwrap()), "made once");
        assert_eq!(s.alone(0).unwrap().parsed(0, 5).iter().map(|r| r.message()).collect::<Vec<_>>(), vec!["api one", "api three"]);
    }

    /// A Live Log Space of `files` files of `lines` lines each, read from
    /// bytes that grow, and the bytes.
    fn live(files: usize, lines: usize) -> (Space, Vec<(Arc<log_core::index::BytesSource>, ParsedFile)>) {
        use log_core::index::BytesSource;
        use log_core::index::file::IndexedFile;
        let mut held = Vec::new();
        let mut read = Vec::new();
        for f in 0..files {
            let text: String = (0..lines).map(|i| format!("2026-12-08 10:{:02}:{:02}.{f:03} {} api {f} row {i}\n", i / 60 % 60, i % 60, if i % 7 == 0 { "ERROR" } else if i % 5 == 0 { "WARN" } else { "INFO" })).collect();
            let src = Arc::new(BytesSource::new(text.into_bytes()));
            let parsed = ParsedFile::from_indexed(IndexedFile::index_now(src.clone(), Default::default()).unwrap());
            read.push(SpaceFile::read(format!("f{f}.log"), format!("h:/f{f}").into(), parsed.clone()));
            held.push((src, parsed));
        }
        (Space::of_read("live".into(), read, Reading::default(), 72, 6), held)
    }

    #[test]
    fn a_live_batch_shares_the_rows_before_it() {
        let (s, held) = live(2, 6000);
        let had: Vec<usize> = held.iter().map(|(_, p)| p.len()).collect();
        // A File View made before the batch.
        let alone = s.alone(1).unwrap();
        held[0].0.append(b"2026-12-08 11:00:00.000 ERROR api 0 new\n2026-12-08 11:00:01.000 WARN api 0 newer\n");
        held[0].1.indexed.as_ref().unwrap().extend().unwrap();
        let t = s.appended(&had).expect("appended");
        assert_eq!(t.len(), s.len() + 2);
        assert_eq!(t.lineage(), s.lineage(), "the same rows at the same places");
        // The merged rows and the levels are the build's before, not copies.
        let (ViewRows::Merged(a), ViewRows::Merged(b)) = (&s.view.rows, &t.view.rows) else { panic!("merged rows") };
        assert!(b.shares_with(a));
        assert!(t.levels.levels.shares_with(&s.levels.levels));
        // Counted as a build from scratch counts.
        let files: Vec<SpaceFile> = s.files.iter().map(SpaceFile::again).collect();
        let fresh = Space::of_read("live".into(), files, Reading::default(), 72, 6);
        assert_eq!(t.stats, fresh.stats);
        assert_ne!(fresh.lineage(), t.lineage());
        // The File View of the file that took no line is the same; the other's is made when asked.
        assert!(Arc::ptr_eq(&t.alone(1).unwrap(), &alone));
        assert_eq!(t.alone(0).unwrap().len(), 6002);
        // Shown alone, then a batch: its new rows are added to it too.
        let one = t.alone(0).unwrap();
        let had: Vec<usize> = held.iter().map(|(_, p)| p.len()).collect();
        held[0].0.append(b"2026-12-08 11:00:02.000 INFO api 0 newest\n");
        held[0].1.indexed.as_ref().unwrap().extend().unwrap();
        let u = t.appended(&had).expect("appended");
        let grown = u.alone(0).unwrap();
        assert_eq!((grown.len(), grown.lineage()), (6003, one.lineage()));
        assert_eq!(grown.parsed(6002, 1)[0].message(), "api 0 newest");
    }

    #[test]
    fn the_ruler_counts_its_stretches_as_every_row_counted() {
        for n in [0, 1, 5, 63, 64, 65, 71, 72, 73, 1000, 4096 + 17] {
            let level = |r: usize| [0u8, 1, 2, 0, 0, 2, 1][r * 31 % 7];
            let mut levels = Levels::default();
            for r in 0..n {
                levels.push(level(r));
            }
            for buckets in [1, 4, 72] {
                let mut want = vec![crate::file::Bucket::default(); buckets];
                for r in 0..n {
                    let b = &mut want[r * buckets / n];
                    match level(r) {
                        2 => b.errors += 1,
                        1 => b.warns += 1,
                        _ => b.others += 1,
                    }
                }
                let got = levels.buckets(buckets);
                let same = got.iter().zip(&want).all(|(a, b)| (a.errors, a.warns, a.others) == (b.errors, b.warns, b.others));
                assert!(same, "{n} rows, {buckets} stretches");
            }
            // Cut and counted again.
            let mut cut = levels.clone();
            cut.truncate(n / 2);
            let mut again = Levels::default();
            for r in 0..n / 2 {
                again.push(level(r));
            }
            assert_eq!(cut.len(), n / 2);
            assert_eq!((cut.total, cut.before(n / 3)), (again.total, again.before(n / 3)));
        }
    }

    /// How long a Live batch takes to add to a large Live Log Space:
    /// `cargo test --lib space::tests::probe_a_live_batch -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn probe_a_live_batch() {
        use std::time::Instant;
        let (mut s, held) = live(2, 250_000);
        let t = Instant::now();
        let batches = 20;
        for b in 0..batches {
            let had: Vec<usize> = held.iter().map(|(_, p)| p.len()).collect();
            let text: String = (0..50).map(|i| format!("2026-12-08 11:{:02}:{:02}.000 INFO api 0 batch {b} line {i}\n", b, i)).collect();
            held[0].0.append(text.as_bytes());
            held[0].1.indexed.as_ref().unwrap().extend().unwrap();
            s = s.appended(&had).expect("appended");
        }
        println!("{} rows: a batch of 50 lines added in {:.2?}", s.len(), t.elapsed() / batches);
    }

    /// A file read from bytes that grow, and the bytes.
    fn growing(text: &str) -> (Arc<log_core::index::BytesSource>, ParsedFile) {
        let src = Arc::new(log_core::index::BytesSource::new(text.as_bytes().to_vec()));
        let file = ParsedFile::from_indexed(log_core::index::file::IndexedFile::index_now(src.clone(), Default::default()).unwrap());
        (src, file)
    }

    /// Adds `text` to a file made by `growing`, and takes it up.
    fn grow(src: &log_core::index::BytesSource, file: &ParsedFile, text: &str) {
        src.append(text.as_bytes());
        file.indexed.as_ref().unwrap().extend().unwrap();
    }

    /// A Live Log Space in Received from the files' first tick.
    fn received_of(files: Vec<SpaceFile>) -> Space {
        let first = Space::sort_tick(&files, &vec![0; files.len()]);
        let rows = ViewRows::Merged(first.iter().map(|&(f, l)| log_core::index::view_rows::pack(f, l)).collect::<Vec<_>>().into());
        let n = files.len();
        Space::of_arrival_with("r".into(), files, rows, Reading::default(), vec![None; n], 4, 2)
    }

    fn messages(s: &Space) -> Vec<String> {
        s.parsed(0, s.len()).iter().map(|r| r.message().to_string()).collect()
    }

    #[test]
    fn received_adds_a_lagging_device_at_the_end_with_no_clock_offset() {
        let (_, a) = growing("2026-12-08 10:00:02.000 INFO api a one\n");
        let (b_src, b) = growing("2026-12-08 10:00:00.500 WARN gw b one\n");
        let files = |offset_ms: i64| vec![SpaceFile::read("a.log".into(), "h:/a".into(), a.clone()), SpaceFile::read("b.log".into(), "h:/b".into(), b.clone()).with_clock_offset_ms(offset_ms)];
        // b has a Clock Offset of a minute: Received does not use it.
        let s = received_of(files(60_000));
        assert_eq!((s.row_order(), messages(&s)), (RowOrder::Received, vec!["gw b one".to_string(), "api a one".to_string()]));
        assert!(s.in_time_order());
        let time = Space::of_read("t".into(), files(0), Reading::default(), 4, 2);
        // b's next line is older than the last row (a one).
        grow(&b_src, &b, "2026-12-08 10:00:01.500 INFO gw b two\n");
        assert!(time.appended(&[1, 1]).is_none(), "by time it sorts before the last row: a build from scratch");
        let t = s.appended_in(&[1, 1], RowOrder::Received).expect("Received adds it at the end");
        assert_eq!(messages(&t), vec!["gw b one", "api a one", "gw b two"]);
        assert_eq!((t.lineage(), t.row_order(), t.at(2)), (s.lineage(), RowOrder::Received, Some((1, 1))));
        assert!(s.appended_in(&[1, 1], RowOrder::Time).is_none(), "another order is another build");
        // Times as in the file: row 1 (10:00:02) is half a second after row 2 (10:00:01.5).
        assert_eq!(t.own_time(1).unwrap() - t.own_time(2).unwrap(), 500_000);
        assert_eq!(t.offset_us(1), 0);
        // A Late Line, how late; the others are not.
        assert_eq!((t.late(0), t.late(1), t.late(2)), (None, None, Some(0.5)));
        assert!(!t.in_time_order());
        // The earliest and the latest time, not those of the first and last row.
        assert_eq!((t.stats.first_ms, t.stats.last_ms), (clock_ms("10:00:00.500"), clock_ms("10:00:02")));
        assert!(t.has_time(GoTo::At(clock_ms("10:00:02").unwrap())).is_some());
        // Counted as a build from scratch counts.
        let fresh = received_of(files(60_000));
        assert_eq!((t.stats.first_ms, t.stats.last_ms), (fresh.stats.first_ms, fresh.stats.last_ms));
    }

    #[test]
    fn go_to_time_reads_the_rows_in_order_over_a_late_line() {
        // a: ten lines 10:00:00..09, then one at 10:05:01. b: 10:00:00, and a Late Line at 10:04:59 after it.
        let mut a = (0..10).map(|i| format!("2026-12-08 10:00:{i:02}.000 INFO api a {i}\n")).collect::<String>();
        a.push_str("2026-12-08 10:05:01.000 INFO api a ten\n");
        let (_, a) = growing(&a);
        let (b_src, b) = growing("2026-12-08 10:00:00.000 INFO gw b zero\n");
        let files = || vec![SpaceFile::read("a.log".into(), "h:/a".into(), a.clone()), SpaceFile::read("b.log".into(), "h:/b".into(), b.clone())];
        let s = received_of(files());
        assert_eq!(s.len(), 12);
        let ten = s.row_of(0, 10).unwrap();
        assert_eq!(ten, 11);
        grow(&b_src, &b, "2026-12-08 10:04:59.000 INFO gw b late\n");
        let t = s.appended_in(&[11, 1], RowOrder::Received).expect("appended");
        assert_eq!((t.len(), t.late(12)), (13, Some(2.0)));
        assert!(!t.in_time_order());
        // Not row 12, the Late Line: the first row from the top at or after the time.
        for at in ["10:05:00", "10:04:59", "10:01:00"] {
            assert_eq!(t.first_at_or_after(clock_ms(at).unwrap()).map(|(n, _)| n), Some(ten), "{at}");
        }
        assert_eq!(t.first_at_or_after(clock_ms("10:05:02").unwrap()), None);
        // The span is the real one.
        assert_eq!((t.stats.first_ms, t.stats.last_ms), (clock_ms("10:00:00"), clock_ms("10:05:01")));
    }

    #[test]
    fn the_span_is_the_earliest_and_the_latest_time_not_the_first_and_last_row() {
        // Received: the first row is 10:00:05, a Late Line in the middle has 10:00:01, the last row has 10:00:04.
        let a = "2026-12-08 10:00:05.000 INFO api a one\n2026-12-08 10:00:04.000 INFO api a two\n";
        let b = "2026-12-08 10:00:01.000 INFO gw b one\n";
        let files = vec![SpaceFile::read("a.log".into(), "h:/a".into(), ParsedFile::from_text(a)), SpaceFile::read("b.log".into(), "h:/b".into(), ParsedFile::from_text(b))];
        let rows = ViewRows::Merged(vec![log_core::index::view_rows::pack(0, 0), log_core::index::view_rows::pack(1, 0), log_core::index::view_rows::pack(0, 1)].into());
        let s = Space::of_arrival_with("r".into(), files, rows, Reading::default(), vec![None, None], 4, 2);
        assert_eq!((s.stats.first_ms, s.stats.last_ms), (clock_ms("10:00:01"), clock_ms("10:00:05")));
        assert_eq!((s.late(1), s.late(2)), (Some(4.0), Some(1.0)));
        // Go to time over a minimum that is a Late Line: the first row at or after it from the top.
        assert_eq!(s.first_at_or_after(clock_ms("10:00:01").unwrap()).map(|(n, _)| n), Some(0));
    }

    #[test]
    fn a_tick_is_sorted_by_the_lines_own_time_then_file_then_line() {
        // a: 10:00:03 with a Continuation Line, then 10:00:01. b: 10:00:02.900, then 10:00:03.
        let (a_src, a) = growing("2026-12-08 10:00:03.000 INFO a one\n  at a.Frame\n2026-12-08 10:00:01.000 INFO a two\n");
        let (b_src, b) = growing("2026-12-08 10:00:02.900 WARN b one\n2026-12-08 10:00:03.000 INFO b two\n");
        let files = vec![SpaceFile::read("a.log".into(), "h:/a".into(), a.clone()), SpaceFile::read("b.log".into(), "h:/b".into(), b.clone())];
        // The Continuation Line goes right after its parent; the same time: file order.
        assert_eq!(Space::sort_tick(&files, &[0, 0]), vec![(0, 2), (1, 0), (0, 0), (0, 1), (1, 1)]);
        // Only what came after `had`.
        assert_eq!(Space::sort_tick(&files, &[3, 1]), vec![(1, 1)]);
        assert_eq!(Space::sort_tick(&files, &[3, 2]), Vec::new());
        // A Continuation Line whose parent came in an earlier tick stays in line order, after its file's last line of the tick.
        grow(&a_src, &a, "  at b.Frame\n2026-12-08 10:00:04.000 INFO a three\n");
        grow(&b_src, &b, "2026-12-08 10:00:03.500 INFO b three\n");
        assert_eq!(Space::sort_tick(&files, &[3, 2]), vec![(1, 2), (0, 4), (0, 3)]);
    }

    #[test]
    fn file_order_puts_a_file_after_a_file_and_marks_what_goes_back() {
        let d = Dir::new("file_order");
        let a = d.file("a.log", "2026-12-08 10:04:00.000 INFO api a1\n2026-12-08 10:05:00.000 INFO api a2\n");
        let b = d.file("b.log", "2026-12-08 10:00:00.000 INFO gw b1\n2026-12-08 10:04:30.000 INFO gw b2\n2026-12-08 10:06:00.000 INFO gw b3\n");
        let open = |order| Space::open_in_with_ordered(&[], "x".into(), &[a.clone(), b.clone()], &[], None, &BTreeMap::new(), 4, 2, order, RotationNumbering::default()).unwrap();
        let s = open(RowOrder::File);
        assert_eq!((s.row_order(), messages(&s)), (RowOrder::File, ["api a1", "api a2", "gw b1", "gw b2", "gw b3"].map(String::from).to_vec()));
        // b starts before a ends: its first two lines are Late Lines.
        assert_eq!((0..5).map(|n| s.late(n)).collect::<Vec<_>>(), vec![None, None, Some(300.0), Some(30.0), None]);
        assert!(!s.in_time_order());
        assert_eq!((s.stats.first_ms, s.stats.last_ms), (clock_ms("10:00:00"), clock_ms("10:06:00")));
        assert_eq!(s.first_at_or_after(clock_ms("10:04:15").unwrap()).map(|(n, _)| n), Some(1));
        // A static row has a key: its file's place and its line.
        assert_eq!((s.row_key(0), s.row_key(2), s.row_key(4)), (Some((0, 0)), Some((1, 0)), Some((1, 2))));
        // By time: no Late Line, and the rows go by halves.
        let t = open(RowOrder::Time);
        assert_eq!(((0..5).map(|n| t.late(n)).collect::<Vec<_>>(), t.in_time_order()), (vec![None; 5], true));
        assert_eq!(t.row_order(), RowOrder::Time);
    }

    #[test]
    fn the_files_listed_in_another_order_are_followed_by_file_order_and_keep_their_places() {
        let d = Dir::new("listed_order");
        let a = d.file("a.log", "2026-12-08 10:04:00.000 INFO api a1\n2026-12-08 10:05:00.000 INFO api a2\n");
        let b = d.file("b.log", "2026-12-08 10:00:00.000 INFO gw b1\n2026-12-08 10:04:30.000 INFO gw b2\n");
        let open = |order, listed: &[usize]| Space::open_in_with_progress_ordered(&[], "x".into(), &[a.clone(), b.clone()], &[], None, &BTreeMap::new(), 4, 2, None, order, RotationNumbering::default(), listed).unwrap();
        // b listed first: its rows come first, and each row still names its file by its place (a is 0, b is 1).
        let s = open(RowOrder::File, &[1, 0]);
        assert_eq!(messages(&s), ["gw b1", "gw b2", "api a1", "api a2"].map(String::from).to_vec());
        assert_eq!((s.row_key(0), s.row_key(2)), (Some((1, 0)), Some((0, 0))));
        // As added: a first.
        assert_eq!(messages(&open(RowOrder::File, &[])), ["api a1", "api a2", "gw b1", "gw b2"].map(String::from).to_vec());
        // A listing that is not each place once is ignored.
        assert_eq!(messages(&open(RowOrder::File, &[1, 1])), ["api a1", "api a2", "gw b1", "gw b2"].map(String::from).to_vec());
        // By time the listing only breaks ties, so these rows do not move.
        assert_eq!(messages(&open(RowOrder::Time, &[1, 0])), ["gw b1", "api a1", "gw b2", "api a2"].map(String::from).to_vec());
    }
}
