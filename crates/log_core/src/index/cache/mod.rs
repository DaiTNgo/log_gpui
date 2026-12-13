//! Index Cache (openspec change `persist-line-index`): what Indexing built
//! of a local file or an Archive Entry, kept on disk so that opening the
//! file again (the app opened again, a Dormant Tab chosen again) does not
//! read and parse it again.
//!
//! ```text
//! index-cache/<fnv64 of the path>/   0700
//!   meta.json    which file, its Fingerprint, the content key, when used
//!   index.bin    Line Index, line metadata, Filter columns, column widths
//! ```
//!
//! A cache is used only when the file is the one indexed (same identity,
//! first and last indexed bytes alike) and was read the same way (same Log
//! Format, Detected Fields and `INDEX_CACHE_VERSION`). Anything else, or a
//! cache that cannot be read, is no cache: the file is indexed as before.
//! Deleting the folder is always safe.

pub mod bin;

use super::file::Fingerprint;
use super::indexing::{IndexOptions, IndexedData};
use super::{FileIndex, LineIndex, ByteSource};
use crate::column::FieldMaxChars;
use crate::filter_index::FilterIndex;
use crate::fs_util::write_atomic;
use bin::{Bad, Read, Reader, Writer};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Raise whenever the parser, the fast reader or what `IndexedData` holds
/// changes what Indexing builds: a cache of another version is not used.
const INDEX_CACHE_VERSION: u32 = 1;
const MAGIC: &[u8; 8] = b"LGIDXC\0\x01";

/// A file is worth a cache when Indexing took at least this long...
pub const WORTH_TIME: Duration = Duration::from_secs(1);
/// ...or it is at least this large.
pub const WORTH_BYTES: u64 = 64 << 20;
/// A cache not opened for this long is dropped at start.
const MAX_AGE: Duration = Duration::from_secs(14 * 24 * 3600);
/// Default limit of the whole folder.
pub const DEFAULT_LIMIT_MB: u32 = 1024;
/// A file indexed on by this share since its cache was written is written
/// again when it is let go.
pub const REWRITE_GROWTH: f64 = 0.10;

/// The folder of Index Caches under the app's data folder.
pub fn root_in(base: &Path) -> PathBuf {
    base.join("index-cache")
}

/// What reading a file the same way means: its Log Format, its Detected
/// Fields, and how Indexing reads (`INDEX_CACHE_VERSION`, the crate's
/// version).
pub fn content_key(options: &IndexOptions) -> String {
    let format = match &options.format {
        Some(f) => format!("{}|{:?}", f.regex.as_str(), f.fields),
        None => "auto".to_string(),
    };
    let text = format!("v{INDEX_CACHE_VERSION}|{}|{format}|{:?}", env!("CARGO_PKG_VERSION"), options.config);
    format!("{:016x}", crate::hash::fnv1a(text.as_bytes()))
}

/// Where the cache of the file at `path` is.
pub fn dir_for(root: &Path, path: &str) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path));
    root.join(format!("{:016x}", crate::hash::fnv1a(absolute.to_string_lossy().as_bytes())))
}

// ── index.bin ──────────────────────────────────────────────────────────────

/// What a cache holds: Indexing's result and whether the file locked on the
/// fast reader.
pub struct Saved {
    pub data: IndexedData,
    pub locked: bool,
}

fn section(w: &mut Writer, put: impl FnOnce(&mut Writer)) {
    let mut part = Writer::default();
    put(&mut part);
    w.u64(part.buf.len() as u64);
    w.u32(crc32fast::hash(&part.buf));
    w.buf.extend_from_slice(&part.buf);
}

fn read_section<'a>(r: &mut Reader<'a>) -> Read<Reader<'a>> {
    let len = r.usize()?;
    let crc = r.u32()?;
    let bytes = r.take(len)?;
    if crc32fast::hash(bytes) != crc {
        return Err(Bad("checksum differs".into()));
    }
    Ok(Reader::new(bytes))
}

/// The bytes of `index.bin` for `data`.
pub fn encode(data: &IndexedData, locked: bool) -> Vec<u8> {
    let mut w = Writer::default();
    w.buf.extend_from_slice(MAGIC);
    w.u32(INDEX_CACHE_VERSION);
    w.usize(data.file.len());
    section(&mut w, |w| data.file.lines.save(w));
    section(&mut w, |w| data.file.meta.save(w));
    section(&mut w, |w| data.filter.save(w));
    // Through a `Value`: its maps are sorted, so the bytes do not depend on
    // the order of a `HashMap`.
    let max_chars = serde_json::to_value(&data.max_chars).and_then(|v| serde_json::to_vec(&v)).unwrap_or_default();
    section(&mut w, |w| w.bytes(&max_chars));
    section(&mut w, |w| w.bool(locked));
    w.buf
}

/// `data` read back from the bytes of `index.bin`.
pub fn decode(bytes: &[u8]) -> Read<Saved> {
    let mut r = Reader::new(bytes);
    if r.take(MAGIC.len())? != MAGIC {
        return Err(Bad("not an Index Cache".into()));
    }
    if r.u32()? != INDEX_CACHE_VERSION {
        return Err(Bad("another version".into()));
    }
    let lines = r.usize()?;
    let mut part = read_section(&mut r)?;
    let index = LineIndex::load(&mut part)?;
    end_of(&part)?;
    let mut part = read_section(&mut r)?;
    let meta = super::meta::MetaTable::load(&mut part)?;
    end_of(&part)?;
    let mut part = read_section(&mut r)?;
    let filter = FilterIndex::load(&mut part)?;
    end_of(&part)?;
    let mut part = read_section(&mut r)?;
    let max_chars: FieldMaxChars = serde_json::from_slice(part.bytes()?).map_err(|e| Bad(e.to_string()))?;
    end_of(&part)?;
    let mut part = read_section(&mut r)?;
    let locked = part.bool()?;
    end_of(&part)?;
    if !r.at_end() {
        return Err(Bad("bytes after the last section".into()));
    }
    if index.len() != lines || meta.len() != lines || filter.rows() != lines {
        return Err(Bad("sections disagree on the lines".into()));
    }
    Ok(Saved { data: IndexedData { file: FileIndex { lines: index, meta }, filter, max_chars }, locked })
}

fn end_of(part: &Reader) -> Read<()> {
    if part.at_end() { Ok(()) } else { Err(Bad("bytes left over in a section".into())) }
}

// ── meta.json ──────────────────────────────────────────────────────────────

/// What `meta.json` says of a cache.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Meta {
    pub path: String,
    /// The file's identity (inode), as text: JSON has no 128-bit numbers.
    pub identity: Option<String>,
    /// Bytes indexed, and the hashes of the first and last of them.
    pub len: u64,
    pub head: u64,
    pub tail: u64,
    pub key: String,
    pub lines: usize,
    /// Bytes of `index.bin`.
    pub size: u64,
    /// Seconds since 1970 of the last time the cache was written or used.
    pub opened: u64,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn read_meta(dir: &Path) -> Option<Meta> {
    serde_json::from_slice(&std::fs::read(dir.join("meta.json")).ok()?).ok()
}

fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        if let Some(root) = dir.parent() {
            let _ = std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

// ── The store ──────────────────────────────────────────────────────────────

/// Where Index Caches go and how much they may take; `None` in the app when
/// the Index Cache is off.
#[derive(Debug, Clone)]
pub struct IndexCache {
    pub root: PathBuf,
    pub limit_bytes: u64,
}

/// A cache found for a file, as `IndexCache::open` tells it.
pub enum Found {
    /// The file is the one indexed; it may be longer now (`len` bytes were
    /// indexed of it).
    Same(Saved),
    /// No cache, or one that does not fit the file (dropped).
    None,
}

impl IndexCache {
    pub fn new(root: PathBuf, limit_mb: u32) -> Self {
        Self { root, limit_bytes: u64::from(limit_mb) << 20 }
    }

    /// The cache of the file at `path`, read `key`'s way, if it is of the
    /// file `source` is now (it may have been written on since). A cache of
    /// another file, another way of reading, or that cannot be read is
    /// removed.
    pub fn open(&self, path: &str, key: &str, source: &dyn ByteSource) -> Found {
        let dir = dir_for(&self.root, path);
        let Some(meta) = read_meta(&dir) else {
            if dir.exists() {
                let _ = std::fs::remove_dir_all(&dir);
            }
            return Found::None;
        };
        let absolute = std::path::absolute(path).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let fits = meta.path == absolute && meta.key == key && {
            let now = super::file::fingerprint_of(source, meta.len);
            let identity = |id: Option<crate::live::local::FileId>| id.map(|i| i.to_string());
            now.len == meta.len
                && now.head == meta.head
                && now.tail == meta.tail
                && (meta.identity.is_none() || identity(now.identity).is_none() || identity(now.identity) == meta.identity)
        };
        if !fits {
            let _ = std::fs::remove_dir_all(&dir);
            return Found::None;
        }
        let saved = std::fs::read(dir.join("index.bin")).map_err(|e| Bad(e.to_string())).and_then(|b| decode(&b));
        match saved {
            Ok(saved) if saved.data.file.lines.end() == meta.len && saved.data.file.len() == meta.lines => {
                let _ = write_atomic(&dir.join("meta.json"), &serde_json::to_vec(&Meta { opened: now_secs(), ..meta }).unwrap_or_default());
                Found::Same(saved)
            }
            other => {
                // A cache that does not decode (or does not match its meta) is
                // dropped and the file is indexed again: say why.
                let why = match other {
                    Err(bad) => bad.to_string(),
                    Ok(_) => "its line count does not match its meta".to_owned(),
                };
                log::warn!("read index cache failed: not used ({path}): {why}; the file is indexed again");
                if let Err(e) = std::fs::remove_dir_all(&dir) {
                    log::warn!("remove index cache failed: {} ({}): {}", crate::fail::file_name(&dir), dir.display(), crate::fail::describe(&e));
                }
                Found::None
            }
        }
    }

    /// Lines of the file at `path` its cache holds, if it has one.
    pub fn lines_of(&self, path: &str) -> Option<usize> {
        read_meta(&dir_for(&self.root, path)).map(|m| m.lines)
    }

    /// Write the cache of the file at `path`: `data`, which Indexing built
    /// of the bytes `fingerprint` describes. Then keep the folder within
    /// its limit, never dropping the caches of `keep` (the open tab's
    /// files). A failure leaves no part written.
    pub fn write(
        &self,
        path: &str,
        key: &str,
        fingerprint: &Fingerprint,
        data: &IndexedData,
        locked: bool,
        keep: &[String],
    ) -> std::io::Result<()> {
        self.write_encoded(path, key, fingerprint, &encode(data, locked), data.file.len(), keep)
    }

    /// `write` of what `indexed` holds of the file `source` reads at
    /// `path`; the index is locked only while it is encoded.
    pub fn write_indexed(
        &self,
        path: &str,
        key: &str,
        source: &dyn ByteSource,
        indexed: &super::indexing::Indexed,
        keep: &[String],
    ) -> std::io::Result<()> {
        let (bytes, fingerprint, lines) = {
            let data = indexed.data.read_recursive();
            let fingerprint = super::file::fingerprint_of(source, data.file.lines.end());
            let locked = indexed.locked.load(std::sync::atomic::Ordering::Acquire);
            (encode(&data, locked), fingerprint, data.file.len())
        };
        self.write_encoded(path, key, &fingerprint, &bytes, lines, keep)
    }

    /// `write` of `bytes`, what `encode` made of `lines` lines.
    pub fn write_encoded(
        &self,
        path: &str,
        key: &str,
        fingerprint: &Fingerprint,
        bytes: &[u8],
        lines: usize,
        keep: &[String],
    ) -> std::io::Result<()> {
        let dir = dir_for(&self.root, path);
        make_private_dir(&dir)?;
        let absolute = std::path::absolute(path).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let meta = Meta {
            path: absolute,
            identity: fingerprint.identity.map(|i| i.to_string()),
            len: fingerprint.len,
            head: fingerprint.head,
            tail: fingerprint.tail,
            key: key.to_string(),
            lines,
            size: bytes.len() as u64,
            opened: now_secs(),
        };
        // An old meta.json must not vouch for the new index.bin while it
        // is written.
        let _ = std::fs::remove_file(dir.join("meta.json"));
        let written = write_atomic(&dir.join("index.bin"), bytes)
            .and_then(|()| write_atomic(&dir.join("meta.json"), &serde_json::to_vec(&meta).map_err(std::io::Error::other)?));
        if written.is_err() {
            let _ = std::fs::remove_dir_all(&dir);
            return written;
        }
        self.keep_within_limit(keep);
        Ok(())
    }

    /// Remove the cache of the file at `path`.
    pub fn remove(&self, path: &str) {
        let _ = std::fs::remove_dir_all(dir_for(&self.root, path));
    }

    /// Every cache: its folder and what its meta says (a folder without a
    /// readable meta has `None`).
    fn entries(&self) -> Vec<(PathBuf, Option<Meta>)> {
        let Ok(dirs) = std::fs::read_dir(&self.root) else { return Vec::new() };
        dirs.flatten().filter(|d| d.path().is_dir()).map(|d| (d.path(), read_meta(&d.path()))).collect()
    }

    /// Drop the caches opened longest ago until the folder is within its
    /// limit; those of `keep` stay.
    pub fn keep_within_limit(&self, keep: &[String]) {
        let kept: Vec<PathBuf> = keep.iter().map(|p| dir_for(&self.root, p)).collect();
        let mut caches: Vec<(PathBuf, u64, u64)> =
            self.entries().into_iter().filter_map(|(dir, meta)| meta.map(|m| (dir, m.size, m.opened))).collect();
        let mut total: u64 = caches.iter().map(|c| c.1).sum();
        caches.sort_by_key(|c| c.2);
        for (dir, size, _) in caches {
            if total <= self.limit_bytes {
                break;
            }
            if kept.contains(&dir) {
                continue;
            }
            let _ = std::fs::remove_dir_all(&dir);
            total -= size;
        }
    }

    /// Drop the caches of files no Log Space reads any more (`wanted` says
    /// of a file's path), those not opened for `MAX_AGE`, and folders that
    /// are not a whole cache. A folder changed at or after `before` (a
    /// cache written or opened since the sweep was asked for, or one being
    /// written, with no `meta.json` yet) stays. How many were dropped.
    pub fn sweep(&self, wanted: impl Fn(&str) -> bool, before: SystemTime) -> usize {
        let oldest = now_secs().saturating_sub(MAX_AGE.as_secs());
        let mut dropped = 0;
        for (dir, meta) in self.entries() {
            let new = std::fs::metadata(&dir).and_then(|m| m.modified()).is_ok_and(|at| at >= before);
            let keep = new || meta.is_some_and(|m| m.opened >= oldest && wanted(&m.path));
            if !keep {
                let _ = std::fs::remove_dir_all(&dir);
                dropped += 1;
            }
        }
        dropped
    }

    /// Remove every cache (the Index Cache was switched off).
    pub fn clear(&self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::indexing::index_all;
    use crate::index::{BytesSource, DiskSource, HandleBudget};
    use std::sync::Arc;

    /// Lines of every kind Indexing reads: timed lines the fast reader
    /// takes, `key=value` fields, a stack trace (Continuation Lines), JSON
    /// lines, a line not in UTF-8 and blank lines.
    fn mixed(n: usize) -> Vec<u8> {
        let levels = ["INFO", "DEBUG", "WARN", "ERROR"];
        let mut out = Vec::new();
        for i in 0..n {
            let s = i % 86_400;
            let line = match i % 50 {
                7 => "    at com.example.Foo.bar(Foo.java:42)\n".to_string(),
                8 => "\n".to_string(),
                9 => format!("{{\"ts\":\"2026-09-05T10:00:{:02}Z\",\"level\":\"warn\",\"user\":\"u{}\"}}\n", s % 60, i % 7),
                _ => format!(
                    "2026-09-05 {:02}:{:02}:{:02}.{:03} [{}] [api] request {i} handled user={} took {}ms\n",
                    s / 3600,
                    (s / 60) % 60,
                    s % 60,
                    i % 1000,
                    levels[i % 4],
                    i % 977,
                    i % 300
                ),
            };
            out.extend_from_slice(line.as_bytes());
            if i == 123 {
                out.extend_from_slice(b"bad \xff\xfe bytes\n");
            }
        }
        out
    }

    fn options() -> IndexOptions {
        IndexOptions { config: Arc::new(crate::extract::LineConfig::new(&["took".to_string()])), ..Default::default() }
    }

    #[test]
    fn indexed_data_reads_back_the_same() {
        for (bytes, options) in [
            (mixed(20_000), options()),
            (mixed(3_000), IndexOptions { no_lock: true, ..options() }),
            (Vec::new(), options()),
            (b"one line without a break".to_vec(), options()),
        ] {
            let (data, _) = index_all(&BytesSource::new(bytes.clone()), &options);
            let encoded = encode(&data, true);
            let saved = decode(&encoded).unwrap();
            assert!(saved.locked);
            assert_eq!(saved.data.file.lines, data.file.lines);
            assert_eq!(saved.data.file.meta.as_slice(), data.file.meta.as_slice());
            assert_eq!(saved.data.max_chars, data.max_chars);
            assert_eq!(encode(&saved.data, true), encoded, "a second write is byte for byte the first");
            // Indexing again builds the same bytes: the cache is what
            // Indexing builds, whatever order its maps hold.
            let (again, _) = index_all(&BytesSource::new(bytes), &options);
            assert_eq!(encode(&again, true), encoded);
        }
    }

    #[test]
    fn a_damaged_cache_is_refused() {
        let (data, _) = index_all(&BytesSource::new(mixed(2_000)), &options());
        let good = encode(&data, false);
        assert!(decode(&good).is_ok());
        assert!(decode(&good[..good.len() - 3]).is_err(), "cut short");
        let mut flipped = good.clone();
        let mid = flipped.len() / 2;
        flipped[mid] ^= 0x40;
        assert!(decode(&flipped).is_err(), "a byte changed");
        let mut other = good.clone();
        other[MAGIC.len()] = 99;
        assert!(decode(&other).is_err(), "another version");
        assert!(decode(b"").is_err());
    }

    struct Dir {
        dir: tempfile::TempDir,
    }

    impl Dir {
        fn new() -> Self {
            Self { dir: tempfile::tempdir().unwrap() }
        }

        fn cache(&self) -> IndexCache {
            IndexCache::new(self.dir.path().join("index-cache"), DEFAULT_LIMIT_MB)
        }

        fn file(&self, name: &str, bytes: &[u8]) -> String {
            let path = self.dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            path.to_string_lossy().into_owned()
        }
    }

    fn source(path: &str) -> DiskSource {
        DiskSource::on_demand(path, HandleBudget::shared())
    }

    /// Index the file at `path` and write its cache.
    fn cached(cache: &IndexCache, path: &str, key: &str) -> IndexedData {
        let src = source(path);
        let (data, _) = index_all(&src, &options());
        let fingerprint = crate::index::file::fingerprint_of(&src, data.file.lines.end());
        cache.write(path, key, &fingerprint, &data, false, &[]).unwrap();
        data
    }

    #[test]
    fn a_file_not_changed_opens_from_its_cache() {
        let d = Dir::new();
        let cache = d.cache();
        let path = d.file("a.log", &mixed(5_000));
        let data = cached(&cache, &path, "k");
        let Found::Same(saved) = cache.open(&path, "k", &source(&path)) else { panic!("no cache") };
        assert_eq!(encode(&saved.data, false), encode(&data, false));
        assert_eq!(cache.lines_of(&path), Some(data.file.len()));
    }

    #[test]
    fn a_file_written_on_opens_from_its_cache_of_the_start() {
        let d = Dir::new();
        let cache = d.cache();
        let path = d.file("a.log", &mixed(5_000));
        let data = cached(&cache, &path, "k");
        let mut more = mixed(5_000);
        more.extend_from_slice(b"2026-09-05 23:59:59.000 [INFO] [api] one more\n");
        std::fs::write(&path, &more).unwrap();
        let Found::Same(saved) = cache.open(&path, "k", &source(&path)) else { panic!("no cache") };
        assert_eq!(saved.data.file.len(), data.file.len(), "the cache holds the lines before; the rest is read on");
    }

    #[test]
    fn a_cache_that_does_not_fit_is_dropped() {
        let d = Dir::new();
        let cache = d.cache();
        let path = d.file("a.log", &mixed(5_000));
        // Another way of reading it (Log Format, Detected Fields).
        cached(&cache, &path, "k");
        assert!(matches!(cache.open(&path, "other", &source(&path)), Found::None));
        assert!(!dir_for(&cache.root, &path).exists(), "dropped");
        // Rewritten in place, same length.
        cached(&cache, &path, "k");
        let mut bytes = mixed(5_000);
        bytes[3] = b'X';
        std::fs::write(&path, &bytes).unwrap();
        assert!(matches!(cache.open(&path, "k", &source(&path)), Found::None));
        // Cut shorter.
        let path = d.file("b.log", &mixed(5_000));
        cached(&cache, &path, "k");
        std::fs::write(&path, &mixed(100)).unwrap();
        assert!(matches!(cache.open(&path, "k", &source(&path)), Found::None));
        // index.bin damaged.
        let path = d.file("c.log", &mixed(5_000));
        cached(&cache, &path, "k");
        let bin = dir_for(&cache.root, &path).join("index.bin");
        let mut bytes = std::fs::read(&bin).unwrap();
        let n = bytes.len();
        bytes.truncate(n - 10);
        std::fs::write(&bin, bytes).unwrap();
        assert!(matches!(cache.open(&path, "k", &source(&path)), Found::None));
        assert!(!dir_for(&cache.root, &path).exists());
        // No meta.json: a write that did not finish.
        let path = d.file("d.log", &mixed(500));
        cached(&cache, &path, "k");
        std::fs::remove_file(dir_for(&cache.root, &path).join("meta.json")).unwrap();
        assert!(matches!(cache.open(&path, "k", &source(&path)), Found::None));
    }

    #[test]
    fn rotated_file_is_another_file() {
        let d = Dir::new();
        let cache = d.cache();
        let path = d.file("app.log", &mixed(3_000));
        cached(&cache, &path, "k");
        // Renamed away, and a new file with the same bytes takes its path:
        // another inode.
        std::fs::rename(&path, d.dir.path().join("app.log.1")).unwrap();
        d.file("app.log", &mixed(3_000));
        let found = cache.open(&path, "k", &source(&path));
        if cfg!(unix) {
            assert!(matches!(found, Found::None));
        }
    }

    #[test]
    fn the_folder_keeps_within_its_limit_and_sweeps() {
        let d = Dir::new();
        let mut cache = d.cache();
        let paths: Vec<String> = (0..4).map(|i| d.file(&format!("{i}.log"), &mixed(4_000))).collect();
        for p in &paths {
            cached(&cache, p, "k");
        }
        let size = |p: &str| read_meta(&dir_for(&cache.root, p)).unwrap().size;
        // Opened longest ago first: make 0 the oldest, 3 the newest.
        for (i, p) in paths.iter().enumerate() {
            let dir = dir_for(&cache.root, p);
            let meta = Meta { opened: 1_000 + i as u64, ..read_meta(&dir).unwrap() };
            std::fs::write(dir.join("meta.json"), serde_json::to_vec(&meta).unwrap()).unwrap();
        }
        cache.limit_bytes = size(&paths[0]) * 2 + 10;
        // 0 belongs to the open tab: it stays; 1 and 2 go.
        cache.keep_within_limit(&[paths[0].clone()]);
        let left: Vec<bool> = paths.iter().map(|p| dir_for(&cache.root, p).exists()).collect();
        assert_eq!(left, [true, false, false, true]);
        // Sweep: 3 is not in any Log Space; 0 was not opened for 14 days.
        cache.limit_bytes = u64::MAX;
        cached(&cache, &paths[1], "k");
        let wanted: Vec<String> =
            [&paths[0], &paths[1]].iter().map(|p| std::path::absolute(p).unwrap().to_string_lossy().into_owned()).collect();
        // Asked for before `1` was written again: it is new, so it stays
        // whatever `wanted` says; asked for after, the sweep runs.
        let asked = SystemTime::now() - Duration::from_secs(60);
        assert_eq!(cache.sweep(|_| false, asked), 0);
        let dropped = cache.sweep(|p| wanted.iter().any(|w| w == p), SystemTime::now() + Duration::from_secs(60));
        assert_eq!(dropped, 2);
        let left: Vec<bool> = paths.iter().map(|p| dir_for(&cache.root, p).exists()).collect();
        assert_eq!(left, [false, true, false, false]);
        cache.clear();
        assert!(!cache.root.exists());
    }

    /// Task 3.6: a committed cache of a committed log. Indexing the log
    /// again must write the same bytes; when it does not, the format or
    /// what Indexing builds changed: raise `INDEX_CACHE_VERSION`, then write
    /// the fixture again with `LOG_CORE_WRITE_INDEX_CACHE_FIXTURE=1`.
    #[test]
    fn the_committed_cache_is_what_indexing_writes() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/index-cache");
        let (log, bin) = (dir.join("sample.log"), dir.join(format!("sample.v{INDEX_CACHE_VERSION}.index.bin")));
        if std::env::var_os("LOG_CORE_WRITE_INDEX_CACHE_FIXTURE").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            if !log.exists() {
                std::fs::write(&log, mixed(500)).unwrap();
            }
            let (data, _) = index_all(&BytesSource::new(std::fs::read(&log).unwrap()), &options());
            std::fs::write(&bin, encode(&data, true)).unwrap();
        }
        let (data, _) = index_all(&BytesSource::new(std::fs::read(&log).unwrap()), &options());
        let committed = std::fs::read(&bin).unwrap_or_else(|_| {
            panic!("no fixture for INDEX_CACHE_VERSION {INDEX_CACHE_VERSION}: write it with LOG_CORE_WRITE_INDEX_CACHE_FIXTURE=1")
        });
        assert!(
            encode(&data, true) == committed,
            "Indexing writes another cache than the committed one: raise INDEX_CACHE_VERSION and write the fixture again \
             (LOG_CORE_WRITE_INDEX_CACHE_FIXTURE=1)"
        );
        let saved = decode(&committed).unwrap();
        assert_eq!(saved.data.file.len(), data.file.len());
    }

    /// Task 1.2: size and times of a cache of 3,000,000 lines.
    /// `cargo test --release -p log_core --lib index_cache_probe -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn index_cache_probe() {
        use std::time::Instant;
        let d = Dir::new();
        let cache = d.cache();
        for (label, options) in [("locks on the fast reader", options()), ("does not lock", IndexOptions { no_lock: true, ..options() })] {
            let path = d.file("big.log", &mixed(3_000_000));
            let size = std::fs::metadata(&path).unwrap().len();
            let src = source(&path);
            let t = Instant::now();
            let (data, _) = index_all(&src, &options);
            let index = t.elapsed();
            let t = Instant::now();
            let bytes = encode(&data, false);
            let enc = t.elapsed();
            let fingerprint = crate::index::file::fingerprint_of(&src, data.file.lines.end());
            let t = Instant::now();
            cache.write(&path, "k", &fingerprint, &data, false, &[]).unwrap();
            let write = t.elapsed();
            let t = Instant::now();
            let Found::Same(saved) = cache.open(&path, "k", &source(&path)) else { panic!("no cache") };
            let open = t.elapsed();
            let t = Instant::now();
            let _ = decode(&bytes).unwrap();
            let dec = t.elapsed();
            assert_eq!(saved.data.file.len(), data.file.len());
            println!(
                "{label}: file {:.0} MB, {} lines; Indexing {index:.2?}; cache {:.1} MB ({:.1} B/line); encode {enc:.2?}, write {write:.2?}; open (read + decode, warm) {open:.2?}, decode alone {dec:.2?}",
                size as f64 / 1e6,
                data.file.len(),
                bytes.len() as f64 / 1e6,
                bytes.len() as f64 / data.file.len() as f64,
            );
        }
    }
}
