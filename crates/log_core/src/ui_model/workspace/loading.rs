//! Reading local files in the background. A file the open tab needs is read
//! and parsed on a worker, with its progress shown on the canvas and the tab,
//! so choosing a tab with a large file never freezes the window. A file whose
//! tab was left while it was being read is dropped. While a file of a Live Log
//! Space is indexed, its last lines show first (L3): they are read on their
//! own. The Archive Entries of a tab are unpacked to the archive cache in the
//! background first, one pass per Archive, then read like local files.
//!
//! This is the state and the plain logic: starting the work and bringing its
//! result back (`Cx::spawn_bg`, or the shell's executor) is the caller's.

use crate::index::cache::{Found, IndexCache, WORTH_BYTES, WORTH_TIME};
use crate::index::file::{Extended, IndexedFile};
use crate::index::indexing::{IndexOptions, Indexed, Outcome, index_into};
use crate::index::tail::{TAIL_BYTES, Tail, read_tail};
use crate::index::{ChainSource, DiskSource, HandleBudget, LineSource};
use crate::model::LogEntry;
use crate::space_view::ParsedFile;
use crate::workspace::log_space::LogFile;
use std::collections::{HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often the progress of a read is shown again.
pub const PROGRESS_EVERY: Duration = Duration::from_millis(100);
/// How often the last lines of a file being indexed are read again.
pub const TAIL_EVERY: Duration = Duration::from_millis(500);
/// Most last lines shown while the files are indexed.
pub const TAIL_ROWS: usize = 500;

/// The notice for a file that could not be read; an Archive Entry is named
/// by its display name.
pub fn read_failure(file: &LogFile, e: &std::io::Error) -> String {
    let name = if file.entry.is_some() {
        file.display_name.as_str()
    } else {
        file.path.as_deref().unwrap_or(&file.display_name)
    };
    if e.kind() == std::io::ErrorKind::NotFound {
        format!("{name} was not found")
    } else {
        format!("Could not read {name}: {e}")
    }
}

/// A file being read; dropping it stops the read.
pub struct FileLoad {
    pub name: String,
    /// What is read so far: bytes read and parsed, and the file's size.
    pub progress: Progress,
    /// The file's last lines, read before Indexing gets there: for a file
    /// of a Live Log Space.
    pub tail: Option<Arc<Mutex<Option<Tail>>>>,
    /// The file is read again (another Log Format or other Detected
    /// Fields) while the view shows it as read before.
    pub again: bool,
    pub cancel: Arc<AtomicBool>,
}

/// How far a read is: what Indexing has built so far, or for an Archive
/// Entry not unpacked yet, the bytes read of its Archive.
pub enum Progress {
    Indexed(Arc<Indexed>),
    Unpacking { read: Arc<AtomicU64>, total: u64 },
}

impl FileLoad {
    /// How far the read is, 0..=100.
    pub fn percent(&self) -> u8 {
        let (done, total) = match &self.progress {
            Progress::Indexed(indexed) => indexed.progress(),
            Progress::Unpacking { read, total } => (read.load(Ordering::Relaxed), *total),
        };
        if total == 0 {
            return 0;
        }
        (done.min(total) * 100 / total) as u8
    }

    /// What Indexing has built so far, for a file read through its Line
    /// Index.
    pub fn indexed(&self) -> Option<&Arc<Indexed>> {
        match &self.progress {
            Progress::Indexed(indexed) => Some(indexed),
            Progress::Unpacking { .. } => None,
        }
    }

    /// Whether the file is an Archive Entry still being unpacked.
    pub fn is_unpacking(&self) -> bool {
        matches!(self.progress, Progress::Unpacking { .. })
    }

    /// The file's name as its progress shows it.
    pub fn label(&self) -> String {
        if self.is_unpacking() { format!("{} (unpacking)", self.name) } else { self.name.clone() }
    }
}

impl Drop for FileLoad {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

/// A file to read in the background, and where its text is: its path, or
/// for an Archive Entry, its file in the archive cache.
#[derive(Debug, Clone)]
pub struct QueuedLoad {
    pub file: LogFile,
    pub read_path: String,
}

/// Read the file at `path` through its Line Index: Indexing builds it into
/// `indexed`, and the file stays open to read its lines again. `None` if the
/// read was cancelled.
pub fn index_file(
    path: &str,
    options: IndexOptions,
    indexed: Arc<Indexed>,
    budget: Arc<HandleBudget>,
    cancel: &AtomicBool,
) -> Option<std::io::Result<ParsedFile>> {
    index_file_cached(path, options, indexed, budget, cancel, None)
}

/// The Index Cache a read uses (`persist-line-index`): where caches are, the
/// key of the way the file is read, and the files whose caches stay
/// whatever the folder's limit (the open tab's).
#[derive(Debug, Clone)]
pub struct CacheUse {
    pub cache: IndexCache,
    pub key: String,
    pub keep: Vec<String>,
}

/// `index_file`, through the file's Index Cache when there is one: a cache
/// of the file as it is is taken instead of Indexing, and only what was
/// written since is read; a file Indexing read that was worth it gets its
/// cache written, in the background.
pub fn index_file_cached(
    path: &str,
    options: IndexOptions,
    indexed: Arc<Indexed>,
    budget: Arc<HandleBudget>,
    cancel: &AtomicBool,
    cache: Option<CacheUse>,
) -> Option<std::io::Result<ParsedFile>> {
    // Read as a chain: a Live Log Space's file can take on a new Generation.
    let source = match DiskSource::stay_open(path, budget) {
        Ok(source) => Arc::new(ChainSource::new(Arc::new(source) as Arc<dyn LineSource>)),
        Err(e) => return Some(Err(e)),
    };
    if let Some(c) = &cache
        && let Some(file) = open_from_cache(path, &source, &options, &indexed, cancel, c)
    {
        return file;
    }
    let started = Instant::now();
    match index_into(&*source, &options, &indexed, cancel) {
        Outcome::Done => {
            let len = source.len().unwrap_or(0);
            if let Some(c) = cache
                && (started.elapsed() >= WORTH_TIME || len >= WORTH_BYTES)
            {
                write_cache_in_background(path, source.clone(), &indexed, c);
            }
            Some(Ok(ParsedFile::from_indexed(IndexedFile::with_chain(source, indexed, options))))
        }
        Outcome::Cancelled => None,
        Outcome::Failed(error) => Some(Err(std::io::Error::other(error))),
    }
}

/// The file read from its Index Cache, and on from there; `None` when there
/// is no cache to take (Indexing reads the file), `Some(None)` if the read
/// was cancelled.
fn open_from_cache(
    path: &str,
    source: &Arc<ChainSource>,
    options: &IndexOptions,
    indexed: &Arc<Indexed>,
    cancel: &AtomicBool,
    c: &CacheUse,
) -> Option<Option<std::io::Result<ParsedFile>>> {
    let Found::Same(saved) = c.cache.open(path, &c.key, &**source) else { return None };
    let len = source.len().ok()?;
    let cached = saved.data.file.lines.end();
    // Written on by more than it held: Indexing reads it faster, on every
    // core, than reading on does.
    if len.saturating_sub(cached) > cached {
        return None;
    }
    indexed.take_saved(saved, len);
    let file = IndexedFile::with_chain(source.clone(), indexed.clone(), options.clone());
    loop {
        if cancel.load(Ordering::Acquire) {
            return Some(None);
        }
        match file.extend() {
            Ok(Extended::Appended { more: true, .. }) => continue,
            Ok(Extended::Appended { .. } | Extended::Same) => break,
            // Changed while it was being opened: read from the start.
            Ok(Extended::Shrunk | Extended::Rewritten) | Err(_) => {
                indexed.reset();
                return None;
            }
        }
    }
    if indexed.data.read_recursive().file.lines.end() > cached + cached / 10 {
        write_cache_in_background(path, source.clone(), indexed, c.clone());
    }
    Some(Some(Ok(ParsedFile::from_indexed(file))))
}

/// Write the Index Cache of the file at `path` on a thread of its own: what
/// `indexed` holds of `source`, the index locked only while it is encoded.
pub fn write_cache_in_background(path: &str, source: Arc<dyn LineSource>, indexed: &Arc<Indexed>, c: CacheUse) {
    let (path, indexed) = (path.to_string(), indexed.clone());
    std::thread::Builder::new()
        .name("index cache".into())
        .spawn(move || {
            if let Err(e) = c.cache.write_indexed(&path, &c.key, &*source, &indexed, &c.keep)
                && std::env::var_os("LOG_GPUI_LIVE_TRACE").is_some()
            {
                eprintln!("index cache of {path} not written: {e}");
            }
        })
        .ok();
}

/// Read the last lines of the file at `path` now and again, on a thread,
/// until the read is stopped or done (`cancel`): a live file grows meanwhile.
pub fn read_tail_while_indexing(
    path: &str,
    options: &IndexOptions,
    cancel: &Arc<AtomicBool>,
    budget: Arc<HandleBudget>,
) -> Arc<Mutex<Option<Tail>>> {
    let cancel = cancel.clone();
    // Opened for each read and closed after it: the handle the file is
    // indexed through is the one it keeps.
    let path = path.to_string();
    let open = move || DiskSource::on_demand(&path, budget.clone());
    let mut parser = crate::parser::text::LineParser::new();
    parser.set_format(options.format.clone());
    parser.set_config(options.config.clone());
    // The first read is here: 64 KiB, for a first screen at once.
    let first = read_tail(&open(), TAIL_BYTES, &mut parser).ok();
    let mut read_to = first.as_ref().map(|t| t.end);
    let tail = Arc::new(Mutex::new(first));
    let out = tail.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(TAIL_EVERY);
            if cancel.load(Ordering::Acquire) {
                break;
            }
            let source = open();
            let len = source.len().ok();
            if len.is_some() && len != read_to {
                if let Ok(read) = read_tail(&source, TAIL_BYTES, &mut parser) {
                    read_to = Some(read.end);
                    *out.lock().unwrap() = Some(read);
                }
            }
        }
    });
    tail
}

/// The reads of the open view and what waits to be read. Reads and writes
/// like the `HashMap` of running reads (by `file_id`) it holds.
#[derive(Default)]
pub struct LoadModel {
    loads: HashMap<String, FileLoad>,
    /// Files to read in the background, once there is a context to.
    pub queue: Vec<QueuedLoad>,
    /// Archives to unpack in the background, with the entries the open tab
    /// shows, once there is a context to.
    pub archive_queue: Vec<(String, Vec<LogFile>)>,
    /// Whether the progress of the reads is being drawn again.
    pub progress_shown: bool,
}

impl Deref for LoadModel {
    type Target = HashMap<String, FileLoad>;
    fn deref(&self) -> &Self::Target {
        &self.loads
    }
}

impl DerefMut for LoadModel {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.loads
    }
}

impl LoadModel {
    /// Whether `file_id` is being read, or waits to be read or unpacked.
    pub fn is_queued_or_read(&self, file_id: &str) -> bool {
        self.loads.contains_key(file_id)
            || self.queue.iter().any(|q| q.file.file_id == file_id)
            || self.archive_queue.iter().any(|(_, files)| files.iter().any(|f| f.file_id == file_id))
    }

    /// Read `file` (a local file read live) in the background, unless it is
    /// read (`parsed`) or being read already.
    pub fn queue_file_load(&mut self, file: &LogFile, parsed: bool) {
        if parsed || self.is_queued_or_read(&file.file_id) {
            return;
        }
        let Some(path) = file.path.clone() else { return };
        self.queue.push(QueuedLoad { file: file.clone(), read_path: path });
    }

    /// Unpack an Archive Entry in the background, once per Archive, so a
    /// `.tar.gz` is read a single time however many of its entries the space
    /// holds. Not if it is read (`parsed`) or being read.
    pub fn queue_archive_entry(&mut self, file: &LogFile, parsed: bool) {
        let (Some(archive), Some(_)) = (file.path.as_deref(), file.entry.as_deref()) else { return };
        if parsed || self.is_queued_or_read(&file.file_id) {
            return;
        }
        match self.archive_queue.iter_mut().find(|(a, _)| a == archive) {
            Some((_, files)) => files.push(file.clone()),
            None => self.archive_queue.push((archive.to_string(), vec![file.clone()])),
        }
    }

    /// Read `file` again in the background, from its start; the view shows
    /// it as read before until then. A read of it under way stops.
    pub fn queue_read_again(&mut self, file: &LogFile) {
        if let Some(load) = self.loads.remove(&file.file_id) {
            load.cancel.store(true, Ordering::Release);
        }
        self.queue.retain(|q| q.file.file_id != file.file_id);
        let Some(path) = file.path.clone() else { return };
        self.queue.push(QueuedLoad { file: file.clone(), read_path: path });
    }

    /// Whether a file the open tab shows (`reads`) is still being read.
    pub fn is_reading(&self, reads: &HashSet<String>) -> bool {
        is_reading(&self.loads, reads)
    }

    /// The files the open tab shows (`reads`) that are being read, with how far.
    pub fn reading(&self, reads: &HashSet<String>) -> Vec<(String, u8)> {
        reading(&self.loads, reads)
    }

    /// Stop reading the files the open tab does not show (`reads`).
    pub fn drop_dormant(&mut self, reads: &HashSet<String>) {
        self.loads.retain(|id, _| reads.contains(id));
        self.queue.retain(|q| reads.contains(&q.file.file_id));
        for (_, files) in &mut self.archive_queue {
            files.retain(|f| reads.contains(&f.file_id));
        }
        self.archive_queue.retain(|(_, files)| !files.is_empty());
    }

    /// See `reading_tail`.
    pub fn reading_tail(&self, view_empty: bool, reads: &HashSet<String>) -> Vec<LogEntry> {
        reading_tail(&self.loads, view_empty, reads)
    }

    /// See `filter_read_so_far`.
    pub fn filter_read_so_far(&self, view_empty: bool, reads: &HashSet<String>) -> Option<u8> {
        filter_read_so_far(&self.loads, view_empty, reads)
    }
}

/// Whether a file the open tab shows (`reads`) is still being read.
pub fn is_reading(loads: &HashMap<String, FileLoad>, reads: &HashSet<String>) -> bool {
    loads.keys().any(|id| reads.contains(id))
}

/// The files the open tab shows (`reads`) that are being read, with how far.
pub fn reading(loads: &HashMap<String, FileLoad>, reads: &HashSet<String>) -> Vec<(String, u8)> {
    let mut out: Vec<(String, u8)> =
        loads.iter().filter(|(id, _)| reads.contains(*id)).map(|(_, l)| (l.label(), l.percent())).collect();
    out.sort();
    out
}

/// The last lines of the open tab's files (`reads`) while they are indexed,
/// by time, oldest first; their line numbers are not known yet. Empty once a
/// file of the tab is read (its rows show: `view_empty` is false) or for a
/// Static Log Space.
pub fn reading_tail(loads: &HashMap<String, FileLoad>, view_empty: bool, reads: &HashSet<String>) -> Vec<LogEntry> {
    if !view_empty {
        return Vec::new();
    }
    let mut ids: Vec<&String> = loads.keys().filter(|id| reads.contains(*id)).collect();
    ids.sort();
    // Each line by the time of the nearest timed line at or above it.
    let mut lines: Vec<(f64, LogEntry)> = Vec::new();
    for id in ids {
        let Some(tail) = loads[id].tail.as_ref() else { continue };
        let Some(tail) = tail.lock().unwrap().as_ref().map(|t| t.lines.clone()) else { continue };
        let source: Option<Arc<str>> = (reads.len() > 1).then(|| loads[id].name.as_str().into());
        let mut at = f64::NEG_INFINITY;
        for mut entry in tail {
            if !entry.is_continuation() {
                at = entry.timestamp;
            }
            if source.is_some() {
                entry.source = source.clone();
            }
            lines.push((at, entry));
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let skip = lines.len().saturating_sub(TAIL_ROWS);
    lines.into_iter().skip(skip).map(|(_, entry)| entry).collect()
}

/// How far the open tab's files are read while its Filter shows the values
/// read so far: `None` once they are read (or `view_empty` is false: the rows
/// show).
pub fn filter_read_so_far(loads: &HashMap<String, FileLoad>, view_empty: bool, reads: &HashSet<String>) -> Option<u8> {
    if !view_empty {
        return None;
    }
    reading(loads, reads).into_iter().map(|(_, percent)| percent).min()
}

#[cfg(test)]
mod cache_tests {
    //! A file opened from its Index Cache is the file Indexing reads
    //! (`persist-line-index` decision 6, task 3.5).
    use super::*;
    use crate::index::cache::{self, encode};

    /// Lines of every kind: with a level and a field, JSON, Continuation
    /// Lines, blank lines and bytes that are not UTF-8.
    fn lines(from: usize, n: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for i in from..from + n {
            let s = i % 86_400;
            let line = match i % 13 {
                5 => "    at com.example.Foo.bar(Foo.java:42)\n".to_string(),
                8 => "\n".to_string(),
                11 => format!("{{\"ts\":\"2026-09-05T10:00:{:02}Z\",\"level\":\"warn\",\"user\":\"u{}\"}}\n", s % 60, i % 7),
                _ => format!(
                    "2026-09-05 {:02}:{:02}:{:02}.{:03} [{}] [api] request {i} user={} took {}ms\n",
                    s / 3600,
                    (s / 60) % 60,
                    s % 60,
                    i % 1000,
                    ["INFO", "WARN", "ERROR", "DEBUG"][i % 4],
                    i % 97,
                    i % 300
                ),
            };
            out.extend_from_slice(line.as_bytes());
            if i % 1000 == 123 {
                out.extend_from_slice(b"junk \xff\xfe bytes\n");
            }
        }
        out
    }

    fn options(no_lock: bool) -> IndexOptions {
        IndexOptions { config: Arc::new(crate::extract::LineConfig::new(&["took".to_string()])), no_lock, ..Default::default() }
    }

    fn cache_use(dir: &std::path::Path, options: &IndexOptions) -> CacheUse {
        CacheUse { cache: IndexCache::new(cache::root_in(dir), cache::DEFAULT_LIMIT_MB), key: cache::content_key(options), keep: Vec::new() }
    }

    /// What Indexing builds of the file at `path`, as its cache holds it.
    fn indexed(path: &str, options: &IndexOptions) -> Arc<Indexed> {
        let read = index_file(path, options.clone(), Arc::default(), HandleBudget::shared(), &AtomicBool::new(false));
        read.unwrap().unwrap().indexed.unwrap().indexed.clone()
    }

    fn bytes_of(indexed: &Indexed) -> Vec<u8> {
        encode(&indexed.data.read_recursive(), indexed.locked.load(Ordering::Acquire))
    }

    /// The file at `path` opened from its cache: `None` when it was not.
    fn from_cache(path: &str, options: &IndexOptions, c: &CacheUse) -> Option<Arc<Indexed>> {
        let disk = DiskSource::stay_open(path, HandleBudget::shared()).unwrap();
        let source = Arc::new(ChainSource::new(Arc::new(disk) as Arc<dyn LineSource>));
        let indexed = Arc::new(Indexed::default());
        let parsed = open_from_cache(path, &source, options, &indexed, &AtomicBool::new(false), c)?;
        Some(parsed.unwrap().unwrap().indexed.unwrap().indexed.clone())
    }

    #[test]
    fn a_file_opened_from_its_cache_is_the_file_indexed_again() {
        for no_lock in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let options = options(no_lock);
            let c = cache_use(dir.path(), &options);
            let path = dir.path().join("a.log").to_string_lossy().into_owned();
            std::fs::write(&path, lines(0, 4_000)).unwrap();
            let first = indexed(&path, &options);
            c.cache.write_indexed(&path, &c.key, &DiskSource::on_demand(&path, HandleBudget::shared()), &first, &[]).unwrap();

            let opened = from_cache(&path, &options, &c).expect("opened from its cache");
            assert_eq!(bytes_of(&opened), bytes_of(&first), "no_lock={no_lock}: the same file");
            assert_eq!(opened.outcome(), Some(Outcome::Done));

            // Written on since (less than a tenth: the cache stays as it is).
            let mut more = lines(0, 4_000);
            more.extend(lines(4_000, 300));
            std::fs::write(&path, &more).unwrap();
            let opened = from_cache(&path, &options, &c).expect("opened from its cache of the start");
            assert_eq!(bytes_of(&opened), bytes_of(&indexed(&path, &options)), "no_lock={no_lock}: read on from the cache");
        }
    }

    #[test]
    fn a_file_written_on_by_more_than_it_held_is_indexed() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(false);
        let c = cache_use(dir.path(), &options);
        let path = dir.path().join("a.log").to_string_lossy().into_owned();
        std::fs::write(&path, lines(0, 500)).unwrap();
        c.cache.write_indexed(&path, &c.key, &DiskSource::on_demand(&path, HandleBudget::shared()), &indexed(&path, &options), &[]).unwrap();
        let mut more = lines(0, 500);
        more.extend(lines(500, 2_000));
        std::fs::write(&path, &more).unwrap();
        assert!(from_cache(&path, &options, &c).is_none());
    }

    #[test]
    fn a_cancelled_read_writes_no_cache() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(false);
        let c = cache_use(dir.path(), &options);
        let root = cache::root_in(dir.path());
        let path = dir.path().join("a.log").to_string_lossy().into_owned();
        std::fs::write(&path, lines(0, 2_000)).unwrap();
        let read = index_file_cached(&path, options, Arc::default(), HandleBudget::shared(), &AtomicBool::new(true), Some(c));
        assert!(read.is_none());
        assert!(!root.exists() || std::fs::read_dir(&root).unwrap().next().is_none());
    }
}
