//! Remote Cache: the lines a Remote File or a Remote Command received,
//! kept on disk so they are read through a Line Index like a local file
//! and shown again at once when the tab is chosen again (openspec change
//! `remote-local-cache`, decisions 1 and 2).
//!
//! ```text
//! remote-cache/<server id>/<fnv64 of the path>/   (cmd-<fnv64> for a command)
//!   meta.json          the Generations, their segments and checkpoints
//!   lock               held with an OS file lock by the app using it
//!   gen-<id>/seg-<k>.log
//!   gen-<id>/seg-<k>.lens     length of each line on the Server (u32 LE)
//!   gen-<id>/seg-<k>.stream   a command's output of each line (one byte)
//! ```
//!
//! A Generation is a list of segments read top to bottom. New lines go to
//! the end of its last segment, which is rolled over every `segment_lines`
//! lines; older lines read above go into a new segment at its start; the
//! Live Window cut drops whole segments from the top. No file is rewritten.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

pub const META_FILE: &str = "meta.json";
const LOCK_FILE: &str = "lock";

/// The folder of Remote Caches in the data folder `base`.
pub fn root_in(base: &Path) -> PathBuf {
    base.join("remote-cache")
}

/// What a cache holds the lines of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheTarget {
    File { path: String },
    Command { command: String },
}

/// FNV-1a: the same across runs and platforms.
pub fn fnv64(bytes: &[u8]) -> u64 {
    crate::hash::fnv1a(bytes)
}

/// The folder of the cache of `target` on Server `server_id`.
pub fn dir_for(root: &Path, server_id: &str, target: &CacheTarget) -> PathBuf {
    let name = match target {
        CacheTarget::File { path } => format!("{:016x}", fnv64(path.as_bytes())),
        CacheTarget::Command { command } => format!("cmd-{:016x}", fnv64(command.as_bytes())),
    };
    root.join(sanitize(server_id)).join(name)
}

/// A Server id as a folder name.
fn sanitize(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

/// One segment of a Generation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentMeta {
    pub id: u32,
    /// Lines held: the lines of its file after the skipped ones.
    pub lines: usize,
    /// Bytes of its file.
    pub bytes: u64,
    /// Lines at the start of its file that left the Live Window, and the
    /// bytes they take: the segment is read from after them.
    #[serde(default)]
    pub skip_lines: usize,
    #[serde(default)]
    skip_bytes: u64,
}

/// Where the Server's file stood when the lines of a Generation were last
/// read: to tell, when the tab is chosen again, whether it is the same file
/// (decision 5).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    /// The Generation as the source counts them.
    #[serde(default)]
    pub generation: u32,
    pub inode: Option<u64>,
    /// Offset in the Server's file after the last line cached.
    pub server_end: u64,
    /// FNV-1a of its first 4 KiB, and of the 4 KiB before `server_end`.
    pub head_hash: Option<u64>,
    pub tail_hash: Option<u64>,
}

/// One Generation: the stretch of the file between two Breaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerationMeta {
    pub id: u32,
    /// Number of its first line cached, in its file on the Server.
    pub first_line_no: u64,
    pub segments: Vec<SegmentMeta>,
    #[serde(default)]
    pub checkpoint: Checkpoint,
    /// The Rotated File it was read from, for an earlier Generation.
    #[serde(default)]
    rotated_name: Option<String>,
    /// The same Generation as the one before, numbered on after lines that
    /// were never kept (a Remote Command's output dropped while Paused).
    #[serde(default)]
    pub part: bool,
}

impl GenerationMeta {
    pub fn lines(&self) -> usize {
        self.segments.iter().map(|s| s.lines).sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheMeta {
    pub server_id: String,
    pub target: CacheTarget,
    /// Oldest first.
    pub generations: Vec<GenerationMeta>,
    /// A Remote Command: when the Run kept here was left (`HH:MM`).
    #[serde(default)]
    pub ended: Option<String>,
}

/// The cache of one Remote File or Remote Command, open for writing.
#[cfg(test)]
#[derive(Debug)]
struct RemoteCache {
    dir: PathBuf,
    meta: CacheMeta,
    /// The `lock` file, locked for as long as this cache is open. The OS
    /// lets the lock go when the process ends, crashed or not.
    _lock: std::fs::File,
}

fn locked() -> io::Error {
    io::Error::new(io::ErrorKind::WouldBlock, "the Remote Cache is used by another app window")
}

/// Lock `file` with the OS file lock; `Ok(false)` when another handle
/// holds it. A child process started by another thread shares the handle
/// for a moment (between fork and exec), so a held lock is tried again for
/// a little while before it counts.
fn try_lock_briefly(file: &std::fs::File) -> io::Result<bool> {
    for attempt in 0..20 {
        match file.try_lock() {
            Ok(()) => return Ok(true),
            Err(std::fs::TryLockError::WouldBlock) if attempt < 19 => std::thread::sleep(std::time::Duration::from_millis(5)),
            Err(std::fs::TryLockError::WouldBlock) => return Ok(false),
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }
    Ok(false)
}

/// Take the OS file lock on the `lock` file of the cache in `dir`, made
/// when there is none. `locked()` when another handle holds it.
#[cfg(test)]
fn take_lock(dir: &Path) -> io::Result<std::fs::File> {
    let file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(dir.join(LOCK_FILE))?;
    if try_lock_briefly(&file)? { Ok(file) } else { Err(locked()) }
}

#[cfg(test)]
impl RemoteCache {
    /// Open the cache in `dir`, making it when there is none. A missing or
    /// broken `meta.json` is a cache with no lines. Fails when another app
    /// process holds it.
    #[cfg(test)]
    fn open(dir: &Path, server_id: &str, target: CacheTarget) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            // Logs of a Server may be private: only the user reads them.
            for d in [dir, dir.parent().unwrap_or(dir)] {
                let _ = std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700));
            }
        }
        let lock = take_lock(dir)?;
        let meta = match read_meta(dir) {
            Ok(meta) if meta.target == target && meta.server_id == server_id => meta,
            _ => CacheMeta {
                server_id: server_id.to_string(),
                target,
                generations: Vec::new(),
                ended: None,
            },
        };
        let mut cache = Self { dir: dir.to_path_buf(), meta, _lock: lock };
        cache.recover()?;
        cache.save()?;
        Ok(cache)
    }

    /// Make `meta.json` agree with the segment files: a segment written to
    /// after the last save is counted again, a missing one dropped.
    #[cfg(test)]
    fn recover(&mut self) -> io::Result<()> {
        let dir = self.dir.clone();
        for generation in &mut self.meta.generations {
            let gen_dir = dir.join(gen_name(generation.id));
            generation.segments.retain_mut(|seg| {
                let path = gen_dir.join(seg_name(seg.id));
                let Ok(len) = std::fs::metadata(&path).map(|m| m.len()) else { return false };
                if len != seg.bytes {
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            seg.lines = memchr::memchr_iter(b'\n', &bytes).count().saturating_sub(seg.skip_lines);
                            seg.bytes = len;
                        }
                        Err(_) => return false,
                    }
                }
                true
            });
        }
        Ok(())
    }

    /// Write `meta.json`, whole and renamed, so a crash leaves the old one.
    #[cfg(test)]
    fn save(&self) -> io::Result<()> {
        let json = serde_json::to_vec_pretty(&self.meta).map_err(io::Error::other)?;
        crate::fs_util::write_atomic(&self.dir.join(META_FILE), &json)
    }
}

#[cfg(test)]
impl Drop for RemoteCache {
    fn drop(&mut self) {
        // The lock goes with `_lock`, after the save. The file stays: one
        // removed while another window opens it could be locked twice.
        let _ = self.save();
    }
}

pub fn stream_of(code: u8) -> Option<crate::model::Stream> {
    match code {
        1 => Some(crate::model::Stream::Stdout),
        2 => Some(crate::model::Stream::Stderr),
        _ => None,
    }
}

#[cfg(test)]
fn gen_name(id: u32) -> String {
    format!("gen-{id}")
}

#[cfg(test)]
fn seg_name(id: u32) -> String {
    format!("seg-{id}.log")
}

pub fn read_meta(dir: &Path) -> io::Result<CacheMeta> {
    let bytes = std::fs::read(dir.join(META_FILE))?;
    serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

// ── Cleanup (decisions 7 and 10) ────────────────────────────────────────────

/// One cache folder found on disk.
#[derive(Debug, Clone)]
pub struct CacheInfo {
    pub dir: PathBuf,
}

/// Whether an open `RemoteCache`, of any app window, holds the cache in
/// `dir` now. A `lock` file no one holds (left by a crash) is not a use.
fn used_by_another(dir: &Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new().write(true).open(dir.join(LOCK_FILE)) else { return false };
    matches!(try_lock_briefly(&file), Ok(false))
}

/// Remove the cache in `dir`. Only a folder holding nothing but what a cache
/// writes is removed, so a wrong path never deletes more; a cache another
/// app window uses is left.
pub fn remove(dir: &Path) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    if used_by_another(dir) {
        return Err(locked());
    }
    for entry in std::fs::read_dir(dir)? {
        let name = entry?.file_name().to_string_lossy().to_string();
        let ours = name == META_FILE || crate::remote::copy::is_meta_temp(&name) || name == LOCK_FILE || name.starts_with("gen-");
        if !ours {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("not a Remote Cache folder: {}", dir.display())));
        }
    }
    std::fs::remove_dir_all(dir)
}

/// Every cache folder under `root` (`<server>/<target>`).
pub fn list(root: &Path) -> Vec<CacheInfo> {
    let mut found = Vec::new();
    for server in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let server = server.path();
        if !server.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(&server).into_iter().flatten().flatten() {
            let dir = entry.path();
            if dir.is_dir() {
                found.push(CacheInfo { dir });
            }
        }
    }
    found
}

/// Remove the Server folders left empty.
fn remove_empty_servers(root: &Path) {
    for server in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let _ = std::fs::remove_dir(server.path());
    }
}

/// Remove the caches under `root` but those in `keep` (the files of open
/// tabs; empty: every one). A cache another app window uses stays. Returns
/// how many went.
pub fn sweep(root: &Path, keep: &std::collections::HashSet<PathBuf>) -> usize {
    let mut removed = 0;
    for info in list(root) {
        if !keep.contains(&info.dir) && remove(&info.dir).is_ok() {
            removed += 1;
        }
    }
    remove_empty_servers(root);
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> CacheTarget {
        CacheTarget::File { path: "/var/log/app.log".into() }
    }

    #[test]
    fn a_second_open_is_refused_while_the_first_lives() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("srv-1").join("a");
        let first = RemoteCache::open(&dir, "srv-1", target()).unwrap();
        let err = RemoteCache::open(&dir, "srv-1", target()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert!(err.to_string().contains("used by another app window"));
        assert_eq!(sweep(root.path(), &Default::default()), 0, "a held cache stays");
        assert!(dir.is_dir());
        drop(first);
        let _again = RemoteCache::open(&dir, "srv-1", target()).expect("the lock goes with the cache");
    }

    #[test]
    fn a_lock_file_left_by_a_gone_holder_does_not_block() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("srv-1").join("a");
        std::fs::create_dir_all(&dir).unwrap();
        // A holder that is gone: the file was locked, then its handle
        // closed without any cleanup, as when the process ends.
        {
            let file = take_lock(&dir).unwrap();
            std::fs::write(dir.join(LOCK_FILE), "1").unwrap();
            drop(file);
        }
        assert!(dir.join(LOCK_FILE).exists());
        let cache = RemoteCache::open(&dir, "srv-1", target()).unwrap();
        drop(cache);
        assert_eq!(sweep(root.path(), &Default::default()), 1, "an unheld cache goes");
        assert!(!dir.exists());
    }
}
