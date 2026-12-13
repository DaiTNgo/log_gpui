//! Archive Entries unpacked to disk (decision 9 of `line-offset-index`): an
//! entry is written once to `<app data>/archive-cache/<archive>/`, then read
//! like a local file, so a 1GB entry does not take 1GB of memory. The
//! entries of one Archive are unpacked in one pass over it.
//!
//! An Archive's folder is named after its path, size and modification time:
//! a changed Archive is unpacked again into a new folder. An entry is first
//! written as `.part` and renamed when whole, so an entry cut off when the
//! app closed is never read; `sweep` clears such files and the folders no
//! Log Space uses. An entry is not flushed to the disk (`fsync`) before the
//! rename: it can be unpacked again from its Archive, and a sync per entry
//! stalls an Archive of many entries.
//!
//! Unpacking keeps within the disk ([`Room`]): entries that will not fit in
//! its free space are refused before anything is written, and an entry
//! whose size is not known first (a lone packed file) stops, leaving
//! nothing, once the free space falls under a floor. The cache as a whole
//! has a limit too ([`make_room`]): past it, the entries used longest ago
//! that nothing reads go. When an entry was last used is its file's access
//! time, set by [`touch`] (its modification time is left alone: a view
//! reads a file again when that changes).

use crate::archive::{ArchiveError, ArchiveKind, io_err, visit_all_entries_counting, visit_entries_counting};
use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::SystemTime;

/// The free space unpacking leaves on the disk of the archive cache.
const FREE_FLOOR: u64 = 512 << 20;

/// The disk an unpacking must keep within.
pub struct Room<'a> {
    /// What each entry unpacks to, for the entries whose size the caller
    /// knows (from the Archive's list): they are checked together, before
    /// anything is written. An entry not here is checked when it is reached.
    pub declared: &'a HashMap<String, u64>,
    /// The free bytes of the disk a folder is on (None: not known, and
    /// nothing is refused on a guess).
    pub free: &'a dyn Fn(&Path) -> Option<u64>,
    /// The free space to leave on the disk.
    pub floor: u64,
    /// How many bytes of an entry are written between two looks at the
    /// free space.
    pub check_every: u64,
}

static NOTHING_DECLARED: std::sync::LazyLock<HashMap<String, u64>> = std::sync::LazyLock::new(HashMap::new);

impl Room<'static> {
    /// The disk as it is, with no size known before.
    fn of_disk() -> Self {
        Room { declared: &NOTHING_DECLARED, free: &crate::remote::estimate::free_bytes, floor: FREE_FLOOR, check_every: 8 << 20 }
    }
}

impl<'a> Room<'a> {
    /// The disk as it is, for entries of these sizes.
    pub fn for_sizes(declared: &'a HashMap<String, u64>) -> Self {
        Room { declared, ..Room::of_disk() }
    }

    /// The free bytes of the disk `path` is (or will be) on: asked of the
    /// nearest folder above it that is there.
    fn free_at(&self, path: &Path) -> Option<u64> {
        let there = path.ancestors().find(|p| p.is_dir())?;
        (self.free)(there)
    }

    /// Whether `needed` more bytes fit in `free` with the floor left.
    fn fits(&self, needed: u64, free: u64) -> bool {
        needed <= free.saturating_sub(self.floor)
    }

    /// The refusal: what is needed (`at_least`: only a lower bound is
    /// known) and what is free.
    fn refusal(&self, needed: u64, at_least: bool, free: u64) -> ArchiveError {
        let more = if at_least { "more than " } else { "" };
        let floor = if self.floor > 0 { format!(" ({} is left free)", crate::units::format_bytes(self.floor)) } else { String::new() };
        let text = format!("not enough disk space: {more}{} needed, {} free{floor}", crate::units::format_bytes(needed), crate::units::format_bytes(free));
        ArchiveError::Io(io::Error::new(io::ErrorKind::StorageFull, text))
    }
}

/// Whether `e` says the disk has no room for what was to be unpacked.
pub fn is_no_space(e: &ArchiveError) -> bool {
    matches!(e, ArchiveError::Io(e) if e.kind() == io::ErrorKind::StorageFull)
}

/// The archive cache in the app's data folder `base`.
pub fn root_in(base: &Path) -> PathBuf {
    base.join("archive-cache")
}

/// The folder of the Archive at `archive` as it is now on disk.
pub fn dir_of(root: &Path, archive: &Path) -> io::Result<PathBuf> {
    let meta = std::fs::metadata(archive)?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let path = archive.to_string_lossy();
    let hash = crate::hash::fnv1a_parts(&[path.as_bytes(), &meta.len().to_le_bytes(), &modified.to_le_bytes()]);
    Ok(root.join(format!("{hash:016x}")))
}

/// The file entry `entry` is unpacked to in `dir`.
pub fn entry_path(dir: &Path, entry: &str) -> PathBuf {
    dir.join(format!("{:016x}.log", crate::hash::fnv1a_parts(&[entry.as_bytes()])))
}

/// Copy at most `declared` bytes, and never more than `limit`, from
/// `reader` to `out`; more than either is `TooLarge`.
/// Stops with `Cancelled` once `cancel` is set, and with the refusal of
/// `room` once the free space of the disk of `dir` is under its floor.
fn copy_bounded(reader: &mut dyn Read, out: &mut dyn Write, declared: u64, limit: u64, cancel: &AtomicBool, room: &Room, dir: &Path) -> Result<(), ArchiveError> {
    let cap = declared.min(limit);
    let mut reader = reader.take(cap.saturating_add(1));
    let mut buf = vec![0u8; 64 << 10];
    let mut copied = 0u64;
    let free_at_start = room.free_at(dir);
    let mut next_look = room.check_every;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(ArchiveError::Cancelled);
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(io_err(e)),
        };
        out.write_all(&buf[..n]).map_err(io_err)?;
        copied += n as u64;
        if copied >= next_look {
            next_look = copied.saturating_add(room.check_every);
            // What is written may still be in a buffer: counted too.
            out.flush().map_err(io_err)?;
            if room.free_at(dir).is_some_and(|free| free < room.floor) {
                return Err(room.refusal(copied, true, free_at_start.unwrap_or(0)));
            }
        }
    }
    if copied > cap {
        return Err(ArchiveError::TooLarge);
    }
    Ok(())
}

/// How an unpacking in the background is told to stop, and shows how far
/// it is: the bytes read of the Archive.
#[derive(Debug, Clone, Default)]
pub struct Unpacking {
    pub read: Arc<AtomicU64>,
    pub cancel: Arc<AtomicBool>,
}

/// Unpack `entries` of the Archive at `archive` into its folder under
/// `root`, in one pass, and give where each one is. An entry unpacked
/// before is not unpacked again. An entry larger than `limit` is
/// `TooLarge`, and nothing of it is kept.
pub fn unpack(
    root: &Path,
    archive: &Path,
    kind: ArchiveKind,
    entries: &[&str],
    limit: u64,
) -> Result<HashMap<String, Result<PathBuf, ArchiveError>>, ArchiveError> {
    unpack_with(root, archive, kind, entries, limit, &Unpacking::default())
}

/// `unpack`, counting the bytes read of the Archive into `how.read` and
/// stopping once `how.cancel` is set: then the whole unpacking is
/// `Cancelled` and no part of an entry is left.
pub fn unpack_with(
    root: &Path,
    archive: &Path,
    kind: ArchiveKind,
    entries: &[&str],
    limit: u64,
    how: &Unpacking,
) -> Result<HashMap<String, Result<PathBuf, ArchiveError>>, ArchiveError> {
    unpack_within(root, archive, kind, entries, limit, how, &Room::of_disk())
}

/// `unpack_with`, keeping within the disk `room`. Entries that do not fit
/// in its free space are refused ([`is_no_space`]), with what is needed and
/// what is free: before anything is written when their sizes are known,
/// else when the entry that does not fit is reached or, for one that
/// declares no size, while it is written. Nothing this call wrote is left
/// then.
pub fn unpack_within(
    root: &Path,
    archive: &Path,
    kind: ArchiveKind,
    entries: &[&str],
    limit: u64,
    how: &Unpacking,
    room: &Room,
) -> Result<HashMap<String, Result<PathBuf, ArchiveError>>, ArchiveError> {
    let dir = dir_of(root, archive).map_err(io_err)?;
    let mut out = HashMap::new();
    let missing: Vec<&str> = entries
        .iter()
        .copied()
        .filter(|name| {
            let path = entry_path(&dir, name);
            let done = path.is_file();
            if done {
                out.insert(name.to_string(), Ok(path));
            }
            !done
        })
        .collect();
    if missing.is_empty() {
        return Ok(out);
    }
    // What is known of their sizes, against the free space, first.
    let known: u64 = missing.iter().filter_map(|name| room.declared.get(*name)).sum();
    if let Some(free) = room.free_at(&dir).filter(|free| known > 0 && !room.fits(known, *free)) {
        return Err(room.refusal(known, false, free));
    }
    let made = !dir.exists();
    std::fs::create_dir_all(&dir).map_err(io_err)?;
    // A lone packed file declares no size: `declared` is only the limit.
    let sized = !matches!(kind, ArchiveKind::Gz | ArchiveKind::Zstd | ArchiveKind::Xz | ArchiveKind::Bzip2);
    let mut written = 0u64;
    let mut full: Option<String> = None;
    let unpacked = visit_entries_counting(archive, kind, &missing, limit, Some(how.read.clone()), |name, reader, declared| {
        if how.cancel.load(Ordering::Acquire) {
            return Err(ArchiveError::Cancelled);
        }
        let refused = |e: ArchiveError, full: &mut Option<String>| {
            if is_no_space(&e) {
                full.get_or_insert_with(|| e.to_string());
            }
            e
        };
        if let Some(why) = &full {
            return Err(ArchiveError::Io(io::Error::new(io::ErrorKind::StorageFull, why.clone())));
        }
        if let Some(free) = room.free_at(&dir).filter(|free| sized && !room.fits(declared, *free)) {
            return Err(refused(room.refusal(written.saturating_add(declared), false, free.saturating_add(written)), &mut full));
        }
        let path = entry_path(&dir, name);
        crate::fs_util::write_whole_with(&path, |out| copy_bounded(reader, out, declared, limit, &how.cancel, room, &dir)).map_err(|e| refused(e, &mut full))?;
        written += std::fs::metadata(&path).map_or(0, |m| m.len());
        Ok(path)
    });
    let leave_nothing = |unpacked: &HashMap<String, Result<PathBuf, ArchiveError>>| {
        for path in unpacked.values().flatten() {
            let _ = std::fs::remove_file(path);
        }
        if made {
            // Only an empty folder goes.
            let _ = std::fs::remove_dir(&dir);
        }
    };
    let unpacked = match unpacked {
        Ok(unpacked) => unpacked,
        Err(e) => {
            if made {
                let _ = std::fs::remove_dir(&dir);
            }
            return Err(e);
        }
    };
    if let Some(why) = full {
        leave_nothing(&unpacked);
        return Err(ArchiveError::Io(io::Error::new(io::ErrorKind::StorageFull, why)));
    }
    if how.cancel.load(Ordering::Acquire) || unpacked.values().any(|r| matches!(r, Err(ArchiveError::Cancelled))) {
        return Err(ArchiveError::Cancelled);
    }
    out.extend(unpacked);
    Ok(out)
}

/// Unpack every entry of the Archive at `archive` into its folder under
/// `root`, listing and unpacking in the same pass: the Archive is decoded
/// once, where `list` then `unpack` decode it twice. Gives the entries in
/// the Archive's order (those `list` gives) and where each one is. An
/// entry unpacked before is not unpacked again, and a lone packed file
/// unpacked before is not read at all. An entry larger than `limit` is
/// `TooLarge`, and nothing of it is kept.
pub fn unpack_all(
    root: &Path,
    archive: &Path,
    kind: ArchiveKind,
    limit: u64,
) -> Result<Vec<(String, Result<PathBuf, ArchiveError>)>, ArchiveError> {
    unpack_all_with(root, archive, kind, limit, &Unpacking::default())
}

/// `unpack_all`, counting the bytes read of the Archive into `how.read` and
/// stopping once `how.cancel` is set. A damaged Archive, a failed write or
/// a cancel fails the whole unpacking, and no entry it unpacked is left.
pub fn unpack_all_with(
    root: &Path,
    archive: &Path,
    kind: ArchiveKind,
    limit: u64,
    how: &Unpacking,
) -> Result<Vec<(String, Result<PathBuf, ArchiveError>)>, ArchiveError> {
    unpack_all_within(root, archive, kind, limit, how, &Room::of_disk())
}

/// `unpack_all_with`, keeping within the disk `room` as `unpack_within`
/// does: entries that do not fit in its free space are refused
/// ([`is_no_space`]), before anything is written when `room` knows their
/// sizes, else when the entry that does not fit is reached or while it is
/// written. Nothing this call wrote is left then.
pub fn unpack_all_within(
    root: &Path,
    archive: &Path,
    kind: ArchiveKind,
    limit: u64,
    how: &Unpacking,
    room: &Room,
) -> Result<Vec<(String, Result<PathBuf, ArchiveError>)>, ArchiveError> {
    let dir = dir_of(root, archive).map_err(io_err)?;
    // What is known of the sizes of the entries not unpacked yet, against
    // the free space, first.
    let known: u64 = room.declared.iter().filter(|(name, _)| !entry_path(&dir, name).is_file()).map(|(_, size)| *size).sum();
    if let Some(free) = room.free_at(&dir).filter(|free| known > 0 && !room.fits(known, *free)) {
        return Err(room.refusal(known, false, free));
    }
    // A lone packed file declares no size: `declared` is only the limit.
    let sized = !matches!(kind, ArchiveKind::Gz | ArchiveKind::Zstd | ArchiveKind::Xz | ArchiveKind::Bzip2);
    // The entries this pass wrote: they go if it fails.
    let mut written: Vec<PathBuf> = Vec::new();
    let mut written_bytes = 0u64;
    // The refusal of the disk, once met: a zip goes on to its next entry
    // after an error, and no entry is tried after this one.
    let mut full: Option<String> = None;
    let unpacked = visit_all_entries_counting(
        archive,
        kind,
        limit,
        Some(how.read.clone()),
        |name| Some(entry_path(&dir, name)).filter(|p| p.is_file()),
        |name, reader, declared| {
            if how.cancel.load(Ordering::Acquire) {
                return Err(ArchiveError::Cancelled);
            }
            if let Some(why) = &full {
                return Err(ArchiveError::Io(io::Error::new(io::ErrorKind::StorageFull, why.clone())));
            }
            let refused = |e: ArchiveError, full: &mut Option<String>| {
                if is_no_space(&e) {
                    full.get_or_insert_with(|| e.to_string());
                }
                e
            };
            if let Some(free) = room.free_at(&dir).filter(|free| sized && !room.fits(declared, *free)) {
                return Err(refused(room.refusal(written_bytes.saturating_add(declared), false, free.saturating_add(written_bytes)), &mut full));
            }
            std::fs::create_dir_all(&dir).map_err(io_err)?;
            let path = entry_path(&dir, name);
            crate::fs_util::write_whole_with(&path, |out| copy_bounded(reader, out, declared, limit, &how.cancel, room, &dir)).map_err(|e| refused(e, &mut full))?;
            written_bytes += std::fs::metadata(&path).map_or(0, |m| m.len());
            written.push(path.clone());
            Ok(path)
        },
    );
    let unpacked = match unpacked {
        Ok(_) if how.cancel.load(Ordering::Acquire) => Err(ArchiveError::Cancelled),
        Ok(_) if full.is_some() => Err(ArchiveError::Io(io::Error::new(io::ErrorKind::StorageFull, full.take().unwrap_or_default()))),
        other => other,
    };
    if unpacked.is_err() {
        for path in &written {
            let _ = std::fs::remove_file(path);
        }
        // Only an empty folder goes.
        let _ = std::fs::remove_dir(&dir);
    }
    unpacked
}

/// `path` (an unpacked entry) is used now: it goes last when the cache
/// makes room.
pub fn touch(path: &Path) {
    set_last_use(path, SystemTime::now());
}

/// Says `path` was last used at `at`: its access time, the time it was
/// written left as it is.
pub fn set_last_use(path: &Path, at: SystemTime) {
    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_times(std::fs::FileTimes::new().set_accessed(at));
    }
}

/// When `path` was last used: its access time, else when it was written.
pub fn last_use(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    meta.accessed().or_else(|_| meta.modified()).ok()
}

/// The files of the cache, each with its size: whole entries, and with
/// `parts` the ones being written too.
fn files(root: &Path, parts: bool) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let dirs = std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path());
    for dir in dirs {
        for file in std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
            let Ok(meta) = std::fs::symlink_metadata(&file) else { continue };
            let part = file.extension().is_some_and(|e| e == "part");
            if meta.is_file() && (parts || !part) {
                out.push((file, meta.len()));
            }
        }
    }
    out
}

/// The disk space the cache takes now.
pub fn size(root: &Path) -> u64 {
    files(root, true).iter().map(|(_, len)| len).sum()
}

/// Keep the cache within `limit` bytes with `incoming` more to come: while
/// it would be past it, the entries `keep` does not hold go, the one used
/// longest ago first, with the folders left empty. An entry `keep` holds
/// (a Log Space reads it, or it belongs to the Archive being opened) never
/// goes, whatever the limit. The entries that went, in the order they went.
pub fn make_room(root: &Path, limit: u64, incoming: u64, keep: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut total = size(root).saturating_add(incoming);
    if total <= limit {
        return Vec::new();
    }
    let mut free: Vec<(Option<SystemTime>, PathBuf, u64)> = files(root, false).into_iter().filter(|(path, _)| !keep(path)).map(|(path, len)| (last_use(&path), path, len)).collect();
    // Oldest use first; the path settles two of the same time.
    free.sort();
    let mut gone = Vec::new();
    for (_, path, len) in free {
        if total <= limit {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
            if let Some(dir) = path.parent() {
                // Only an empty folder goes.
                let _ = std::fs::remove_dir(dir);
            }
            gone.push(path);
        }
    }
    gone
}

/// Remove the unpacked file of `entry` of `archive`, and the Archive's
/// folder once it holds nothing.
pub fn remove_entry(root: &Path, archive: &Path, entry: &str) {
    let Ok(dir) = dir_of(root, archive) else { return };
    let _ = std::fs::remove_file(entry_path(&dir, entry));
    // Only an empty folder goes.
    let _ = std::fs::remove_dir(&dir);
}

/// Clear what no Log Space uses: folders not in `in_use`, and in the others
/// the files cut off before they were whole (`.part`). How many went.
pub fn sweep(root: &Path, in_use: &HashSet<PathBuf>) -> usize {
    let Ok(dirs) = std::fs::read_dir(root) else { return 0 };
    let mut removed = 0;
    for dir in dirs.flatten().map(|e| e.path()) {
        if !dir.is_dir() {
            continue;
        }
        if !in_use.contains(&dir) {
            if std::fs::remove_dir_all(&dir).is_ok() {
                removed += 1;
            }
            continue;
        }
        for file in std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if file.extension().is_some_and(|e| e == "part") && std::fs::remove_file(&file).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}
