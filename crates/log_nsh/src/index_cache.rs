//! The Index Cache of the app (`log_core::index::cache`, openspec change
//! `persist-line-index`): what Indexing built of a file worth it (Indexing
//! took `WORTH_TIME`, or the file has `WORTH_BYTES`) is written to disk, and
//! the next open of the same file, read the same way, takes it instead of
//! Indexing the file again. Only what was written on since is read.
//!
//! It lives in `index-cache/` under the app's cache folder
//! (`picker::cache_dir`, beside the archive cache and the Device copies),
//! one folder per file. A cache is taken only when the file is still the
//! one indexed (its Fingerprint: identity, size, first and last bytes) and
//! the Log Format is the same; anything else is dropped and the file is
//! indexed. Deleting the folder is always safe.
//!
//! Settings: the Index Cache switch (off: every cache goes) and its limit.
//! Past the limit the caches opened longest ago go, never those of the
//! files the open tabs read. At start, the caches of files no saved Log
//! Space reads go (`disk_sweep`), then the first pass of the limit runs,
//! keeping the saved Log Spaces' files too (their tabs are opening); a
//! removed Log Space's go with its data (`space_cleanup`).

use log_core::index::cache::{self, Found, IndexCache, REWRITE_GROWTH, WORTH_BYTES, WORTH_TIME};
use log_core::index::file::{Extended, IndexedFile};
use log_core::index::indexing::{IndexOptions, Indexed};
use log_core::index::{ByteSource, DiskSource, HandleBudget};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The setting that turns the Index Cache on or off.
pub const SWITCH_KEY: &str = "indexCache";
/// The setting of its limit, in MB.
pub const LIMIT_KEY: &str = "indexCacheLimit";
/// The default limit: `log_core`'s.
pub const DEFAULT_LIMIT_MB: u64 = cache::DEFAULT_LIMIT_MB as u64;

/// Off until the window gives the setting (`install`): a file read outside
/// the app (a unit test) is only indexed.
static ENABLED: AtomicBool = AtomicBool::new(false);
static LIMIT_MB: AtomicU64 = AtomicU64::new(DEFAULT_LIMIT_MB);
/// The files the open tabs read: their caches stay whatever the limit.
static OPEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Whether the first pass of the limit ran (`first_limit_pass`). Until it
/// has, the files of the saved Log Spaces opening are not known, so
/// turning the cache on does not run one.
static STARTED: AtomicBool = AtomicBool::new(false);

/// The folder of the Index Caches.
pub fn root() -> PathBuf {
    cache::root_in(&crate::picker::cache_dir())
}

/// The Index Cache, unless it is off.
fn store() -> Option<IndexCache> {
    ENABLED.load(Ordering::Acquire).then(|| IndexCache::new(root(), limit_mb()))
}

fn limit_mb() -> u32 {
    LIMIT_MB.load(Ordering::Acquire).clamp(1, u64::from(u32::MAX)) as u32
}

/// The files the open tabs read, as the cache names them.
fn open_files() -> Vec<String> {
    OPEN.lock().unwrap().clone()
}

/// Turns the Index Cache on or off with the limit `mb`. Turned off, every
/// cache goes; on, the folder is brought within the limit (on a thread).
/// Nothing is done when neither changed.
pub fn set(enabled: bool, mb: u64) {
    let was = ENABLED.swap(enabled, Ordering::AcqRel);
    let old_mb = LIMIT_MB.swap(mb.max(1), Ordering::AcqRel);
    let work: Box<dyn FnOnce(PathBuf) + Send> = match work_of(was, enabled, old_mb != mb.max(1), STARTED.load(Ordering::Acquire)) {
        Some(Work::Clear) => Box::new(|root| IndexCache::new(root, 0).clear()),
        Some(Work::Limit) => {
            let (limit, keep) = (limit_mb(), open_files());
            Box::new(move |root| IndexCache::new(root, limit).keep_within_limit(&keep))
        }
        None => return,
    };
    let root = root();
    let _ = std::thread::Builder::new().name("index-cache".into()).spawn(move || work(root));
}

#[derive(Debug, PartialEq)]
enum Work {
    Clear,
    Limit,
}

/// What a change of the setting asks for: the cache was on (`was`) and is
/// now (`enabled`), its limit changed or not. Before the first pass of the
/// limit (`started`), none is run: `first_limit_pass` runs it.
fn work_of(was: bool, enabled: bool, limit_changed: bool, started: bool) -> Option<Work> {
    match (was, enabled) {
        (true, false) => Some(Work::Clear),
        (_, true) if (!was || limit_changed) && started => Some(Work::Limit),
        _ => None,
    }
}

/// The first pass of the limit, on a thread of its own, once the files the
/// saved Log Spaces read are known (`saved`): their caches stay as the open
/// tabs' do, since their tabs are being opened.
pub fn first_limit_pass(saved: Vec<PathBuf>) {
    let root = root();
    let _ = std::thread::Builder::new().name("index-cache".into()).spawn(move || first_limit_pass_in(&root, &saved));
}

/// [`first_limit_pass`] where it is called, on the Index Cache at `root`.
pub fn first_limit_pass_in(root: &Path, saved: &[PathBuf]) {
    STARTED.store(true, Ordering::Release);
    if ENABLED.load(Ordering::Acquire) {
        limit_pass(&IndexCache::new(root.to_path_buf(), limit_mb()), open_files(), saved);
    }
}

/// `c` brought within its limit, the caches of `open` and `saved` kept.
fn limit_pass(c: &IndexCache, mut open: Vec<String>, saved: &[PathBuf]) {
    open.extend(saved.iter().map(|p| name_of(p)));
    c.keep_within_limit(&open);
}

/// Keeps what the reading threads know in step with the window: the
/// setting and its limit, and the files the open tabs read. Called once, by
/// the root component, before the saved Log Spaces are read.
pub fn install(w: crate::state::Ws) {
    use nsh_core::prelude::*;
    effect(move || {
        let (on, mb) = w.set.prefs.with(|p| (p.switch(SWITCH_KEY), p.number(LIMIT_KEY)));
        untracked(|| set(on, mb));
    });
    effect(move || {
        let open: Vec<String> = w.spaces.with(|v| {
            v.iter().filter_map(|e| e.loaded.as_ref()).flat_map(|s| s.files.iter().map(|f| name_of(&f.path))).collect()
        });
        *OPEN.lock().unwrap() = open;
    });
}

fn name_of(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The file at `path` indexed with `options` (blocking): through its Index
/// Cache when the cache is on. `along` are the other files of the Log Space
/// being opened: like the open tabs' files, their caches stay.
pub fn indexed(path: &Path, options: IndexOptions, along: &[PathBuf]) -> std::io::Result<IndexedFile> {
    match store() {
        Some(c) => {
            let mut keep = open_files();
            keep.extend(along.iter().map(|p| name_of(p)));
            indexed_through(&c, path, options, keep, true)
        }
        None => index(source_of(path), options),
    }
}

fn source_of(path: &Path) -> Arc<dyn ByteSource> {
    Arc::new(DiskSource::on_demand(path, HandleBudget::shared()))
}

/// The file at `path` as its Index Cache holds it, read on from there (at
/// once), or None when the cache is off or has none of the file as it is.
/// For a file that is indexed step by step instead ([`fresh`], [`keep`]).
pub fn cached(path: &Path, options: &IndexOptions) -> Option<IndexedFile> {
    let c = store()?;
    from_cache(&c, &name_of(path), &cache::content_key(options), &source_of(path), options)
}

/// The file at `path` with nothing indexed yet: `IndexedFile::extend` reads
/// it a batch at a time, each batch there to read as it is added.
pub fn fresh(path: &Path, options: IndexOptions) -> IndexedFile {
    IndexedFile::new(source_of(path), Arc::new(Indexed::default()), options)
}

/// A file indexed step by step from [`fresh`], that took since `started`,
/// handed to the Index Cache when it is worth keeping (as `indexed` does).
pub fn keep(path: &Path, options: &IndexOptions, file: &IndexedFile, started: Instant, along: &[PathBuf]) {
    let Some(c) = store() else { return };
    let len = file.source.len().unwrap_or(0);
    if started.elapsed() >= WORTH_TIME || len >= WORTH_BYTES {
        let mut keep = open_files();
        keep.extend(along.iter().map(|p| name_of(p)));
        write(&c, name_of(path), cache::content_key(options), file.source.clone(), file.indexed.clone(), keep, true);
    }
}

fn index(source: Arc<dyn ByteSource>, options: IndexOptions) -> std::io::Result<IndexedFile> {
    IndexedFile::index_now(source, options).map_err(std::io::Error::other)
}

/// `indexed` with the Index Cache `c`; `keep` are the files whose caches
/// stay whatever the limit. The cache is written on a thread of its own
/// with `background`, else before this returns.
pub fn indexed_through(c: &IndexCache, path: &Path, options: IndexOptions, keep: Vec<String>, background: bool) -> std::io::Result<IndexedFile> {
    let source = source_of(path);
    let key = cache::content_key(&options);
    let name = name_of(path);
    if let Some(file) = from_cache(c, &name, &key, &source, &options) {
        let cached = c.lines_of(&name).unwrap_or(0);
        // Written on by more than a tenth since: written again, so the next
        // open reads little.
        if file.len() as f64 > cached as f64 * (1.0 + REWRITE_GROWTH) {
            write(c, name, key, source, file.indexed.clone(), keep, background);
        }
        return Ok(file);
    }
    let started = Instant::now();
    let file = index(source.clone(), options)?;
    let len = source.len().unwrap_or(0);
    if started.elapsed() >= WORTH_TIME || len >= WORTH_BYTES {
        write(c, name, key, source, file.indexed.clone(), keep, background);
    }
    Ok(file)
}

/// The file read from its cache, and on from there; None when there is no
/// cache of the file as it is (it is indexed).
fn from_cache(c: &IndexCache, name: &str, key: &str, source: &Arc<dyn ByteSource>, options: &IndexOptions) -> Option<IndexedFile> {
    let Found::Same(saved) = c.open(name, key, &**source) else { return None };
    let len = source.len().ok()?;
    let cached = saved.data.file.lines.end();
    // Written on by more than it held: Indexing reads it faster, on every
    // core, than reading on does.
    if len.saturating_sub(cached) > cached {
        return None;
    }
    let indexed = Arc::new(Indexed::default());
    indexed.take_saved(saved, len);
    let file = IndexedFile::new(source.clone(), indexed, options.clone());
    loop {
        match file.extend() {
            Ok(Extended::Appended { more: true, .. }) => continue,
            Ok(Extended::Appended { .. } | Extended::Same) => {
                if let Some(p) = &options.progress {
                    p.fetch_add(len, Ordering::Relaxed);
                }
                return Some(file);
            }
            // Changed while it was being opened: read from the start.
            Ok(Extended::Shrunk | Extended::Rewritten) | Err(_) => return None,
        }
    }
}

fn write(c: &IndexCache, name: String, key: String, source: Arc<dyn ByteSource>, indexed: Arc<Indexed>, keep: Vec<String>, background: bool) {
    let c = c.clone();
    let run = move || {
        if let Err(e) = c.write_indexed(&name, &key, &*source, &indexed, &keep) {
            log::warn!("write index cache failed: not written ({name}): {e}");
        }
    };
    if background {
        let _ = std::thread::Builder::new().name("index-cache".into()).spawn(run);
    } else {
        run();
    }
}

/// Removes the cache of the file at `path` (its Log Space was removed).
pub fn remove_in(root: &Path, path: &Path) {
    IndexCache::new(root.to_path_buf(), 0).remove(&name_of(path));
}

/// Drops from the Index Cache at `root` the caches of files `wanted` does
/// not keep, those not opened for long, and broken ones; what was written
/// or opened from `before` on stays. How many went.
pub fn sweep_in(root: &Path, wanted: impl Fn(&Path) -> bool, before: std::time::SystemTime) -> usize {
    let open = open_files();
    IndexCache::new(root.to_path_buf(), 0).sweep(|p| wanted(Path::new(p)) || open.iter().any(|o| same_file(o, p)), before)
}

/// Whether the paths `a` and `b` name the same file, as the cache compares
/// them (made absolute).
pub fn same_file(a: &str, b: &str) -> bool {
    absolute(Path::new(a)) == absolute(Path::new(b))
}

/// `p` as the cache names its file: made absolute (as given when it cannot be).
pub fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use log_core::log_format::LogFormat;
    use std::io::Write;

    struct Dir(PathBuf);
    impl Dir {
        fn new(tag: &str) -> Self {
            let d = std::env::temp_dir().join(format!("log_nsh_index_cache_{tag}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn format() -> IndexOptions {
        let f = LogFormat {
            id: "api".into(),
            name: "api".into(),
            template: "%{TIMESTAMP:timestamp} %{LEVEL:level} %{NOTSPACE:module} %{GREEDY:message}".into(),
            globs: vec!["*.log".into()],
            reader: None, mapping_gone: false,
        };
        crate::formats::options_of(Some(&f))
    }

    fn write_lines(path: &Path, from: usize, to: usize, append: bool) {
        let f = std::fs::OpenOptions::new().create(true).append(append).write(true).truncate(!append).open(path).unwrap();
        let mut w = std::io::BufWriter::new(f);
        for i in from..to {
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

    /// The text of every line, and each line's time and level, as `file` reads them.
    fn lines(file: &IndexedFile) -> Vec<(String, i64, log_core::model::LogLevel)> {
        (0..file.len()).map(|n| {
            let m = file.meta(n).unwrap();
            (file.entry(n).map(|e| e.payload().to_string()).unwrap_or_default(), m.ts_us, m.level())
        }).collect()
    }

    /// A cache that takes every file (`WORTH_*` aside, a small file is
    /// written when the test asks through `write`).
    fn store_in(d: &Dir) -> IndexCache {
        IndexCache::new(cache::root_in(&d.0), 64)
    }

    fn write_now(c: &IndexCache, path: &Path, file: &IndexedFile, options: &IndexOptions) {
        write(c, name_of(path), cache::content_key(options), file.source.clone(), file.indexed.clone(), Vec::new(), false);
    }

    #[test]
    fn a_file_opens_from_its_cache_as_it_was_indexed() {
        let d = Dir::new("same");
        let p = d.0.join("api.log");
        write_lines(&p, 0, 3000, false);
        let c = store_in(&d);
        let first = indexed_through(&c, &p, format(), Vec::new(), false).unwrap();
        write_now(&c, &p, &first, &format());
        assert!(c.lines_of(&name_of(&p)).is_some(), "written");
        let Found::Same(_) = c.open(&name_of(&p), &cache::content_key(&format()), &*source_of(&p)) else { panic!("no cache") };
        let again = indexed_through(&c, &p, format(), Vec::new(), false).unwrap();
        assert_eq!(lines(&again), lines(&first));
        assert_eq!(again.max_chars(), first.max_chars());
    }

    #[test]
    fn an_appended_file_reads_on_from_its_cache() {
        let d = Dir::new("appended");
        let p = d.0.join("api.log");
        write_lines(&p, 0, 3000, false);
        let c = store_in(&d);
        let first = indexed_through(&c, &p, format(), Vec::new(), false).unwrap();
        write_now(&c, &p, &first, &format());
        write_lines(&p, 3000, 3100, true);
        let again = indexed_through(&c, &p, format(), Vec::new(), false).unwrap();
        let fresh = index(source_of(&p), format()).unwrap();
        assert!(again.len() > first.len());
        assert_eq!(lines(&again), lines(&fresh));
        // Grown by less than a tenth: the cache is the one written before.
        assert_eq!(c.lines_of(&name_of(&p)), Some(first.len()));
    }

    #[test]
    fn a_replaced_file_is_not_read_from_its_cache() {
        let d = Dir::new("replaced");
        let p = d.0.join("api.log");
        write_lines(&p, 0, 3000, false);
        let c = store_in(&d);
        let first = indexed_through(&c, &p, format(), Vec::new(), false).unwrap();
        write_now(&c, &p, &first, &format());
        // Written over in place, as long as before or longer.
        write_lines(&p, 10_000, 13_100, false);
        let again = indexed_through(&c, &p, format(), Vec::new(), false).unwrap();
        assert_eq!(lines(&again), lines(&index(source_of(&p), format()).unwrap()));
        assert!(lines(&again)[0].0.contains("id=10000"));
        // Cut shorter.
        write_now(&c, &p, &again, &format());
        write_lines(&p, 20_000, 20_010, false);
        let short = indexed_through(&c, &p, format(), Vec::new(), false).unwrap();
        assert_eq!(lines(&short), lines(&index(source_of(&p), format()).unwrap()));
    }

    #[test]
    fn another_log_format_does_not_take_the_cache() {
        let d = Dir::new("format");
        let p = d.0.join("api.log");
        write_lines(&p, 0, 500, false);
        let c = store_in(&d);
        let first = indexed_through(&c, &p, format(), Vec::new(), false).unwrap();
        write_now(&c, &p, &first, &format());
        let auto = indexed_through(&c, &p, IndexOptions::default(), Vec::new(), false).unwrap();
        assert_eq!(lines(&auto), lines(&index(source_of(&p), IndexOptions::default()).unwrap()));
        assert!(c.lines_of(&name_of(&p)).is_none(), "the other format's cache was dropped");
    }

    #[test]
    fn the_cache_keeps_within_its_limit_and_keeps_the_open_files() {
        let d = Dir::new("limit");
        let c = IndexCache { root: cache::root_in(&d.0), limit_bytes: 1 };
        let a = d.0.join("a.log");
        let b = d.0.join("b.log");
        write_lines(&a, 0, 500, false);
        write_lines(&b, 0, 500, false);
        let fa = indexed_through(&c, &a, format(), Vec::new(), false).unwrap();
        write(&c, name_of(&a), cache::content_key(&format()), fa.source.clone(), fa.indexed.clone(), vec![name_of(&a)], false);
        assert!(c.lines_of(&name_of(&a)).is_some(), "kept: an open file");
        // b written, a not kept any more: over the limit, a goes.
        let fb = indexed_through(&c, &b, format(), Vec::new(), false).unwrap();
        write(&c, name_of(&b), cache::content_key(&format()), fb.source.clone(), fb.indexed.clone(), vec![name_of(&b)], false);
        assert!(c.lines_of(&name_of(&a)).is_none() && c.lines_of(&name_of(&b)).is_some());
    }

    #[test]
    fn the_first_limit_pass_waits_for_the_saved_log_spaces_and_keeps_their_files() {
        // Turned on at start, before the saved Log Spaces' files are known: no pass.
        assert_eq!(work_of(false, true, false, false), None);
        assert_eq!(work_of(true, true, true, false), None);
        assert_eq!(work_of(true, false, false, false), Some(Work::Clear));
        // Once it ran, a change of the setting runs one.
        assert_eq!(work_of(false, true, false, true), Some(Work::Limit));
        assert_eq!(work_of(true, true, true, true), Some(Work::Limit));
        assert_eq!(work_of(true, true, false, true), None);
        // The first pass: over the limit, the saved Log Space's file keeps its cache.
        let d = Dir::new("first_pass");
        let c = store_in(&d);
        let (saved, other) = (d.0.join("saved.log"), d.0.join("other.log"));
        for p in [&saved, &other] {
            write_lines(p, 0, 500, false);
            let f = indexed_through(&c, p, format(), Vec::new(), false).unwrap();
            write_now(&c, p, &f, &format());
        }
        limit_pass(&IndexCache { root: c.root.clone(), limit_bytes: 1 }, Vec::new(), std::slice::from_ref(&saved));
        assert!(c.lines_of(&name_of(&saved)).is_some() && c.lines_of(&name_of(&other)).is_none());
    }

    #[test]
    fn the_sweep_and_a_removal_clear_only_what_they_name() {
        let d = Dir::new("sweep");
        let c = store_in(&d);
        let a = d.0.join("a.log");
        let b = d.0.join("b.log");
        for p in [&a, &b] {
            write_lines(p, 0, 200, false);
            let f = indexed_through(&c, p, format(), Vec::new(), false).unwrap();
            write_now(&c, p, &f, &format());
        }
        assert_eq!(sweep_in(&c.root, |p| p == a, std::time::SystemTime::now() + std::time::Duration::from_secs(60)), 1);
        assert!(c.lines_of(&name_of(&a)).is_some() && c.lines_of(&name_of(&b)).is_none());
        remove_in(&c.root, &a);
        assert!(c.lines_of(&name_of(&a)).is_none());
        assert!(a.exists() && b.exists(), "the files themselves stay");
    }

    /// How long a large file read with a Log Format (no fast reader) takes
    /// to open, indexed and from its Index Cache:
    /// `LOG_PROBE_LINES=1000000 cargo test --release --lib index_cache::tests::probe -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn probe_open_from_the_index_cache() {
        let n: usize = std::env::var("LOG_PROBE_LINES").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
        let d = Dir::new("probe");
        let p = d.0.join("big.log");
        write_lines(&p, 0, n, false);
        let size = std::fs::metadata(&p).unwrap().len();
        let c = store_in(&d);
        let t = Instant::now();
        let first = index(source_of(&p), format()).unwrap();
        let indexed = t.elapsed();
        let t = Instant::now();
        write_now(&c, &p, &first, &format());
        let written = t.elapsed();
        let t = Instant::now();
        let again = indexed_through(&c, &p, format(), Vec::new(), false).unwrap();
        let cached = t.elapsed();
        assert_eq!(again.len(), first.len());
        let bin = std::fs::metadata(cache::dir_for(&c.root, &name_of(&p)).join("index.bin")).unwrap().len();
        write_lines(&p, n, n + n / 100, true);
        let t = Instant::now();
        let grown = indexed_through(&c, &p, format(), Vec::new(), false).unwrap();
        let on = t.elapsed();
        let t = Instant::now();
        let auto = index(source_of(&p), IndexOptions::default()).unwrap();
        let auto_t = t.elapsed();
        println!(
            "{} MB, {} lines, Log Format: indexed {indexed:.2?}; cache written {written:.2?} ({} MB); opened from the cache {cached:.2?}; +1% appended, from the cache {on:.2?} ({} lines); Auto-detect indexed {auto_t:.2?} ({} lines)",
            size >> 20,
            first.len(),
            bin >> 20,
            grown.len(),
            auto.len()
        );
    }
}
