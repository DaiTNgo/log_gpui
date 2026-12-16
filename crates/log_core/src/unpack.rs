//! Unpacking an Archive into a folder of the user's (ADR-0028): beside the
//! Archive when it can be written, else under `<app data>/Extracted/`. The
//! entries keep their names and their tree, nothing that is there is ever
//! overwritten (a taken name gets ` (2)`, ` (3)`...), and an entry is written
//! as a hidden `.<name>.<random>.part` in its own folder and renamed when
//! whole, so a file cut off when the app closed is never read; the next
//! unpacking into the same folder clears such files the app named itself.
//!
//! The disk is kept within ([`Room`]): entries that will not fit in its free
//! space are refused before anything is written, and an entry whose size is
//! not known first (a lone packed file) stops, leaving nothing, once the free
//! space falls under a floor.

use crate::archive::{ArchiveError, ArchiveKind, io_err, skipped_name, visit_all_entries_counting, visit_entries_counting};
use crate::fs_util::TEMP_SUFFIX;
use std::collections::{HashMap, HashSet};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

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
    pub(crate) fn of_disk() -> Self {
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
    pub(crate) fn free_at(&self, path: &Path) -> Option<u64> {
        let there = path.ancestors().find(|p| p.is_dir())?;
        (self.free)(there)
    }

    /// Whether `needed` more bytes fit in `free` with the floor left.
    pub(crate) fn fits(&self, needed: u64, free: u64) -> bool {
        needed <= free.saturating_sub(self.floor)
    }

    /// The refusal: what is needed (`at_least`: only a lower bound is
    /// known) and what is free.
    pub(crate) fn refusal(&self, needed: u64, at_least: bool, free: u64) -> ArchiveError {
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


/// Copy at most `declared` bytes, and never more than `limit`, from
/// `reader` to `out`; more than either is `TooLarge`.
/// Stops with `Cancelled` once `cancel` is set, and with the refusal of
/// `room` once the free space of the disk of `dir` is under its floor.
pub fn copy_bounded(reader: &mut dyn Read, out: &mut dyn Write, declared: u64, limit: u64, cancel: &AtomicBool, room: &Room, dir: &Path) -> Result<(), ArchiveError> {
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
/// it is: bytes read of the Archive and uncompressed bytes written out.
#[derive(Debug, Clone, Default)]
pub struct Unpacking {
    pub read: Arc<AtomicU64>,
    pub written: Arc<AtomicU64>,
    pub total_out: Arc<AtomicU64>,
    pub cancel: Arc<AtomicBool>,
}

struct CountedWrite<'a, W> {
    inner: W,
    written: &'a AtomicU64,
}

impl<W: Write> Write for CountedWrite<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.written.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// The names a file system takes: what `safe_rel_path` cleans for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Platform {
    Windows,
    Unix,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(windows) { Platform::Windows } else { Platform::Unix }
    }
}

const WINDOWS_RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Whether `part` is a drive (`C:`).
fn is_drive(part: &str) -> bool {
    matches!(part.as_bytes(), [d, b':'] if d.is_ascii_alphabetic())
}

/// One part of a name as the file system of `platform` takes it; `None` when
/// nothing is left of it.
fn clean_part(part: &str, platform: Platform) -> Option<String> {
    let windows = platform == Platform::Windows;
    let mut s: String = part
        .chars()
        .map(|c| if c == '\0' || (windows && (c.is_control() || "<>:\"|?*".contains(c))) { '_' } else { c })
        .collect();
    if windows {
        s.truncate(s.trim_end_matches(['.', ' ']).len());
        let stem_end = s.find('.').unwrap_or(s.len());
        if WINDOWS_RESERVED.iter().any(|r| r.eq_ignore_ascii_case(s[..stem_end].trim_end())) {
            s.insert(stem_end, '_');
        }
    }
    (!s.is_empty()).then_some(s)
}

/// A name inside an Archive as a path below the folder it is unpacked to: no
/// way out of that folder (`..`, `.`, `/`, `C:\` and `\\server\` are dropped),
/// and on Windows `<>:"|?*` and control characters become `_`, a reserved
/// name (`CON`, `NUL.txt`) gets a `_`, and trailing dots and spaces go.
/// `None` when nothing is left.
pub fn safe_rel_path(entry: &str, platform: Platform) -> Option<PathBuf> {
    let mut parts: Vec<&str> = entry.split(['/', '\\']).filter(|p| !p.is_empty() && *p != "." && *p != "..").collect();
    if entry.starts_with("\\\\") && !parts.is_empty() {
        // `\\server\`: the server is the root.
        parts.remove(0);
    }
    if parts.first().is_some_and(|p| is_drive(p)) {
        parts.remove(0);
    }
    let out: PathBuf = parts.into_iter().filter_map(|p| clean_part(p, platform)).collect();
    (!out.as_os_str().is_empty()).then_some(out)
}

/// Where to put ` (n)` in a file name: before what Log Name takes as the
/// rotation (`app.log.1` is `app.log` and `.1`), else before the extension
/// (`logs.tar.gz` before `.tar.gz`), else at the end.
fn copy_split(name: &str) -> (&str, &str) {
    if let Some((base, _)) = crate::rotation_name::rotation(name) {
        return name.split_at(base.len());
    }
    let lower = name.to_ascii_lowercase();
    if let Some(i) = [".tar.gz", ".tar.zst", ".tar.xz", ".tar.bz2"].iter().find_map(|s| lower.ends_with(s).then(|| name.len() - s.len())).filter(|i| *i > 0) {
        return name.split_at(i);
    }
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// The first of `path`, ` (2)`, ` (3)`... that nothing is on disk at. `whole`:
/// the number goes at the end of the name, not before its extension.
fn free_name_with(path: &Path, whole: bool) -> PathBuf {
    if std::fs::symlink_metadata(path).is_err() {
        return path.to_path_buf();
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (head, tail) = if whole { (name.as_str(), "") } else { copy_split(&name) };
    (2..10_000)
        .map(|n| path.with_file_name(format!("{head} ({n}){tail}")))
        .find(|p| std::fs::symlink_metadata(p).is_err())
        .unwrap_or_else(|| path.to_path_buf())
}

/// `path` when nothing is on disk there, else the first free ` (2)`, ` (3)`...
/// put before the rotation-aware extension: `app.log` gives `app (2).log`,
/// `app.log.1` gives `app.log (2).1`, a folder `foo` gives `foo (2)`.
pub fn free_name(path: &Path) -> PathBuf {
    let is_dir = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
    free_name_with(path, is_dir)
}

/// Whether `kind` is one packed file, not an Archive of many.
fn is_single(kind: ArchiveKind) -> bool {
    matches!(kind, ArchiveKind::Gz | ArchiveKind::Zstd | ArchiveKind::Xz | ArchiveKind::Bzip2)
}

/// The name of the Archive without its compression suffix: `bundle.zip` is
/// `bundle`, `logs.tar.gz` and `logs.tgz` are `logs`, `app.log.1.gz` is
/// `app.log.1`; a name without one stays as it is.
pub fn base_name(archive: &Path, kind: ArchiveKind) -> String {
    let name = archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let suffixes: &[&str] = match kind {
        ArchiveKind::Zip => &[".zip"],
        ArchiveKind::Tar => &[".tar"],
        ArchiveKind::TarGz => &[".tar.gz", ".tgz", ".gz"],
        ArchiveKind::Gz => &[".gz"],
        ArchiveKind::Zstd => &[".zst"],
        ArchiveKind::Xz => &[".xz"],
        ArchiveKind::Bzip2 => &[".bz2"],
    };
    suffixes
        .iter()
        .find_map(|s| {
            let at = name.len().checked_sub(s.len())?;
            (name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(s)).then(|| &name[..at])
        })
        .filter(|n| !n.is_empty())
        .unwrap_or(&name)
        .to_string()
}

/// Where an Archive is unpacked to.
#[derive(Clone, Copy, Debug)]
pub enum Dest<'a> {
    /// An Archive of many files (zip, tar, tar.gz): the entries go under this
    /// folder, keeping their tree.
    Folder(&'a Path),
    /// One packed file (`.gz`, `.zst`, `.xz`, `.bz2`): the path of the file.
    File(&'a Path),
}

impl Dest<'_> {
    /// The folder the unpacking writes in (the one above a file).
    fn anchor(&self) -> PathBuf {
        match self {
            Dest::Folder(f) => f.to_path_buf(),
            Dest::File(p) => p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf(),
        }
    }
}

/// A `.part` file the app named: `.<name>.<6 letters and digits>.part`.
fn is_app_part(name: &str) -> bool {
    let Some(inner) = name.strip_prefix('.').and_then(|n| n.strip_suffix(TEMP_SUFFIX)) else { return false };
    inner.rsplit_once('.').is_some_and(|(_, random)| random.len() == RANDOM_LEN && random.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Remove the `.part` files an earlier unpacking cut off left in the
/// destination: below a folder, or beside a file and named after it.
fn clear_stale_parts(dest: Dest) {
    fn below(dir: &Path) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            if meta.is_dir() {
                below(&path);
            } else if meta.is_file() && is_app_part(&entry.file_name().to_string_lossy()) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    match dest {
        Dest::Folder(dir) => below(dir),
        Dest::File(path) => {
            let own = format!(".{}.", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
            for entry in std::fs::read_dir(dest.anchor()).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with(&own) && is_app_part(&name) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}

const RANDOM_LEN: usize = 6;

/// A temporary file in the folder of the file it is written for: removed when
/// dropped, unless renamed.
struct Part {
    path: PathBuf,
    file: std::fs::File,
    kept: bool,
}

impl Part {
    /// `.<name>.<random>.part` in `dir`, new. Made like a file the user made
    /// (the permissions follow the umask), not a private temporary file.
    fn create(dir: &Path, name: &str) -> io::Result<Part> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let mut last = io::Error::from(io::ErrorKind::AlreadyExists);
        for _ in 0..16 {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
            let seed = crate::hash::fnv1a_parts(&[&std::process::id().to_le_bytes(), &COUNT.fetch_add(1, Ordering::Relaxed).to_le_bytes(), &nanos.to_le_bytes()]);
            let random: String = (0..RANDOM_LEN).map(|i| char::from_digit(((seed >> (i * 8)) % 36) as u32, 36).unwrap_or('0')).collect();
            let path = dir.join(format!(".{name}.{random}{TEMP_SUFFIX}"));
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok(Part { path, file, kept: false }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
                Err(e) => return Err(e),
            }
        }
        Err(last)
    }

    /// Rename to `to`, which nothing is at.
    fn finish(mut self, to: &Path) -> io::Result<()> {
        let mut attempt = 0;
        loop {
            match std::fs::rename(&self.path, to) {
                Ok(()) => {
                    self.kept = true;
                    return Ok(());
                }
                // An antivirus may hold the file for a moment.
                Err(_) if cfg!(windows) && attempt < 5 => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        if !self.kept {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

type Placed = Result<PathBuf, ArchiveError>;

/// What an unpacking has done so far, to undo it when it fails.
struct Writer<'a> {
    dest: Dest<'a>,
    platform: Platform,
    limit: u64,
    unpacking: &'a Unpacking,
    room: &'a Room<'a>,
    /// Whether entries declare their sizes (a lone packed file does not).
    sized: bool,
    anchor: PathBuf,
    written: Vec<PathBuf>,
    /// The folders this unpacking made, the first made first.
    created: Vec<PathBuf>,
    bytes: u64,
    /// The disk's refusal once met: no entry is tried after it.
    full: Option<String>,
}

impl Writer<'_> {
    fn note(&mut self, e: ArchiveError) -> ArchiveError {
        if is_no_space(&e) {
            self.full.get_or_insert_with(|| e.to_string());
        }
        e
    }

    /// An error of this entry alone, but for a full disk, which stops all.
    fn entry_error(&mut self, e: io::Error) -> Result<Placed, ArchiveError> {
        let e = ArchiveError::Io(e);
        if is_no_space(&e) { Err(self.note(e)) } else { Ok(Err(e)) }
    }

    fn make_dirs(&mut self, dir: &Path) -> io::Result<()> {
        let missing: Vec<PathBuf> = dir.ancestors().take_while(|p| !p.as_os_str().is_empty() && !p.exists()).map(Path::to_path_buf).collect();
        let made = std::fs::create_dir_all(dir);
        self.created.extend(missing.into_iter().rev().filter(|p| p.exists()));
        made
    }

    fn write_entry(&mut self, name: &str, reader: &mut dyn Read, declared: u64) -> Result<Placed, ArchiveError> {
        if self.unpacking.cancel.load(Ordering::Acquire) {
            return Err(ArchiveError::Cancelled);
        }
        if let Some(why) = &self.full {
            return Err(ArchiveError::Io(io::Error::new(io::ErrorKind::StorageFull, why.clone())));
        }
        let target = match self.dest {
            Dest::Folder(folder) => match safe_rel_path(name, self.platform) {
                Some(rel) => folder.join(rel),
                None => return Ok(Err(ArchiveError::Io(io::Error::new(io::ErrorKind::InvalidInput, "nothing is left of the name")))),
            },
            Dest::File(path) => path.to_path_buf(),
        };
        if let Some(free) = self.room.free_at(&self.anchor).filter(|free| self.sized && !self.room.fits(declared, *free)) {
            let refusal = self.room.refusal(self.bytes.saturating_add(declared), false, free.saturating_add(self.bytes));
            return Err(self.note(refusal));
        }
        let parent = target.parent().unwrap_or(&self.anchor).to_path_buf();
        let file_name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Err(e) = self.make_dirs(&parent) {
            return self.entry_error(e);
        }
        let mut part = match Part::create(&parent, &file_name) {
            Ok(part) => part,
            Err(e) => return self.entry_error(e),
        };
        let copied = {
            let mut out = CountedWrite { inner: BufWriter::new(&mut part.file), written: &self.unpacking.written };
            copy_bounded(reader, &mut out, declared, self.limit, &self.unpacking.cancel, self.room, &parent).and_then(|()| out.flush().map_err(io_err))
        };
        if let Err(e) = copied {
            return Err(self.note(e));
        }
        let len = part.file.metadata().map_or(0, |m| m.len());
        // Nothing may be there when it is renamed: the name is chosen again.
        let path = free_name(&target);
        if let Err(e) = part.finish(&path) {
            return self.entry_error(e);
        }
        self.bytes += len;
        self.written.push(path.clone());
        Ok(Ok(path))
    }

    /// Undo what was written: the files, then the folders made, then the
    /// destination folder when nothing is in it.
    fn leave_nothing(&mut self) {
        for path in self.written.drain(..) {
            let _ = std::fs::remove_file(path);
        }
        for dir in self.created.drain(..).rev() {
            // Only an empty folder goes.
            let _ = std::fs::remove_dir(dir);
        }
        if let Dest::Folder(folder) = self.dest {
            let _ = std::fs::remove_dir(folder);
        }
    }
}

/// Unpack the Archive at `archive` into `dest`: every entry, or only the
/// `wanted` ones, in one pass. For each entry (the Archive's name for it) the
/// path it was written to, or its own error (a path the file system refuses,
/// a name nothing is left of, larger than `limit`); the others are still
/// written. `__MACOSX/…`, `.DS_Store` and folders are left out, and an
/// Archive inside is written as a file. Every path is the first one nothing
/// is on disk at ([`free_name`]): nothing is overwritten.
///
/// A cancel, a damaged Archive, a full disk (`room`: refused before anything
/// is written when the sizes are known) or a failed read fails the whole
/// unpacking, and nothing it wrote is left, not even a `.part` or, in a
/// folder, the empty destination.
pub fn unpack_into(
    archive: &Path,
    kind: ArchiveKind,
    dest: Dest,
    wanted: Option<&[&str]>,
    limit: u64,
    unpacking: &Unpacking,
    room: &Room,
) -> Result<Vec<(String, Result<PathBuf, ArchiveError>)>, ArchiveError> {
    let mut writer = Writer {
        dest,
        platform: Platform::current(),
        limit,
        unpacking,
        room,
        sized: !is_single(kind),
        anchor: dest.anchor(),
        written: Vec::new(),
        created: Vec::new(),
        bytes: 0,
        full: None,
    };
    if matches!(dest, Dest::File(_)) && !is_single(kind) {
        return Err(ArchiveError::Io(io::Error::new(io::ErrorKind::InvalidInput, "an archive of many files is unpacked into a folder")));
    }
    let names: Option<Vec<&str>> = wanted.map(|w| {
        let mut seen = HashSet::new();
        w.iter().copied().filter(|n| !skipped_name(n) && seen.insert(*n)).collect()
    });
    // What is known of the sizes, against the free space, first.
    let known: u64 = match &names {
        Some(names) => names.iter().filter_map(|n| room.declared.get(*n)).sum(),
        None => room.declared.iter().filter(|(n, _)| !skipped_name(n)).map(|(_, size)| *size).sum(),
    };
    if let Some(free) = room.free_at(&writer.anchor).filter(|free| known > 0 && !room.fits(known, *free)) {
        writer.leave_nothing();
        return Err(room.refusal(known, false, free));
    }
    clear_stale_parts(dest);
    unpacking.written.store(0, Ordering::Relaxed);
    unpacking.total_out.store(known, Ordering::Relaxed);
    let read = Some(unpacking.read.clone());
    let visited: Result<Vec<(String, Result<Placed, ArchiveError>)>, ArchiveError> = match &names {
        Some(names) => visit_entries_counting(archive, kind, names, limit, read, |name, reader, declared| writer.write_entry(name, reader, declared)).map(|mut map| {
            names.iter().map(|n| (n.to_string(), map.remove(*n).unwrap_or(Err(ArchiveError::NotFound)))).collect()
        }),
        None => visit_all_entries_counting(archive, kind, limit, read, |_| None, |name, reader, declared| writer.write_entry(name, reader, declared)),
    };
    let results = match visited {
        Ok(results) => results,
        Err(e) => {
            writer.leave_nothing();
            return Err(e);
        }
    };
    let results: Vec<(String, Placed)> = results.into_iter().map(|(name, r)| (name, r.and_then(|placed| placed))).collect();
    if unpacking.cancel.load(Ordering::Acquire) || results.iter().any(|(_, r)| matches!(r, Err(ArchiveError::Cancelled))) {
        writer.leave_nothing();
        return Err(ArchiveError::Cancelled);
    }
    if let Some(why) = writer.full.take() {
        writer.leave_nothing();
        return Err(ArchiveError::Io(io::Error::new(io::ErrorKind::StorageFull, why)));
    }
    Ok(results)
}

/// Where a new unpacking of an Archive goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The folder (made) for an Archive of many files, the path of the file
    /// for a lone packed one.
    pub dest: PathBuf,
    pub is_folder: bool,
    /// Why `<app data>/Extracted/` was used, when it was (the Archive's folder
    /// refuses writes).
    pub fallback: Option<String>,
}

/// Whether the folder of the Archive may be swapped for `Extracted/` after
/// `e`: it refuses writes. A full disk is not one: `Extracted/` is as full.
fn falls_back(e: &io::Error) -> Option<&'static str> {
    match e.kind() {
        io::ErrorKind::PermissionDenied => Some("Permission denied"),
        io::ErrorKind::ReadOnlyFilesystem => Some("Read-only file system"),
        _ => None,
    }
}

/// A place for the unpacking of `archive` in `base`: made when it is a
/// folder; for a file, `base` is tried by making and removing a hidden file.
fn place(base: &Path, archive: &Path, kind: ArchiveKind) -> io::Result<Target> {
    let name = base_name(archive, kind);
    if is_single(kind) {
        let dest = free_name_with(&base.join(&name), false);
        let file_name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        drop(Part::create(base, &file_name)?);
        return Ok(Target { dest, is_folder: false, fallback: None });
    }
    // Made by `create_dir`: when someone takes the name meanwhile, the next one.
    for _ in 0..100 {
        let dest = free_name_with(&base.join(&name), true);
        match std::fs::create_dir(&dest) {
            Ok(()) => return Ok(Target { dest, is_folder: true, fallback: None }),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// The place for a new unpacking of `archive`: beside it, named after it
/// ([`base_name`], through [`free_name`]); the folder is made there. When that
/// folder refuses writes (permission, read-only), once more under
/// `<cache_dir>/Extracted/`, with the reason in `fallback`. A full disk or any
/// other error is the answer as it is: no fallback.
pub fn dest_for(archive: &Path, kind: ArchiveKind, cache_dir: &Path) -> io::Result<Target> {
    let beside = archive.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    match place(beside, archive, kind) {
        Err(e) => {
            let Some(reason) = falls_back(&e) else { return Err(e) };
            let extracted = cache_dir.join("Extracted");
            std::fs::create_dir_all(&extracted)?;
            let mut target = place(&extracted, archive, kind)?;
            target.fallback = Some(reason.to_string());
            Ok(target)
        }
        ok => ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    fn rel(entry: &str, platform: Platform) -> Option<String> {
        safe_rel_path(entry, platform).map(|p| p.to_string_lossy().replace('\\', "/"))
    }

    #[test]
    fn nothing_leaves_the_folder() {
        for platform in [Platform::Unix, Platform::Windows] {
            assert_eq!(rel("../../.ssh/authorized_keys", platform).as_deref(), Some(".ssh/authorized_keys"));
            assert_eq!(rel("a/../../b.log", platform).as_deref(), Some("a/b.log"));
            assert_eq!(rel("/etc/passwd", platform).as_deref(), Some("etc/passwd"));
            assert_eq!(rel("./var//log/./app.log", platform).as_deref(), Some("var/log/app.log"));
            assert_eq!(rel(r"C:\Windows\app.log", platform).as_deref(), Some("Windows/app.log"));
            assert_eq!(rel("C:/Windows/app.log", platform).as_deref(), Some("Windows/app.log"));
            assert_eq!(rel(r"\\server\share\app.log", platform).as_deref(), Some("share/app.log"));
            assert_eq!(rel("..", platform), None);
            assert_eq!(rel("/", platform), None);
            assert_eq!(rel("", platform), None);
        }
    }

    #[test]
    fn windows_names_lose_what_windows_refuses() {
        assert_eq!(rel("logs/12:00.log", Platform::Windows).as_deref(), Some("logs/12_00.log"));
        assert_eq!(rel("logs/12:00.log", Platform::Unix).as_deref(), Some("logs/12:00.log"));
        assert_eq!(rel("a<b>c\"d|e?f*g.log", Platform::Windows).as_deref(), Some("a_b_c_d_e_f_g.log"));
        assert_eq!(rel("bell\u{7}.log", Platform::Windows).as_deref(), Some("bell_.log"));
        for (name, shown) in [("logs/CON.log", "logs/CON_.log"), ("nul", "nul_"), ("Com1.txt", "Com1_.txt"), ("lpt9", "lpt9_"), ("aux.tar.gz", "aux_.tar.gz")] {
            assert_eq!(rel(name, Platform::Windows).as_deref(), Some(shown), "{name}");
            assert_eq!(rel(name, Platform::Unix).as_deref(), Some(name), "{name}");
        }
        assert_eq!(rel("CONSOLE.log", Platform::Windows).as_deref(), Some("CONSOLE.log"));
        assert_eq!(rel("dir. /app.log. ", Platform::Windows).as_deref(), Some("dir/app.log"));
        assert_eq!(rel("dir. /app.log. ", Platform::Unix).as_deref(), Some("dir. /app.log. "));
        // Nothing left of the name.
        assert_eq!(rel("... ", Platform::Windows), None);
    }

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }

    #[test]
    fn a_free_name_is_kept_and_a_taken_one_gets_a_number_before_the_extension() {
        let d = tempfile::tempdir().unwrap();
        let p = |n: &str| d.path().join(n);
        assert_eq!(free_name(&p("app.log")), p("app.log"));
        touch(&p("app.log"));
        assert_eq!(free_name(&p("app.log")), p("app (2).log"));
        touch(&p("app (2).log"));
        assert_eq!(free_name(&p("app.log")), p("app (3).log"));
    }

    #[test]
    fn the_number_goes_before_a_rotation_and_a_folder_gets_it_at_the_end() {
        let d = tempfile::tempdir().unwrap();
        let p = |n: &str| d.path().join(n);
        for taken in ["app.log.1", "app.log.1.gz", "logs.tar.gz", "data", ".hidden", "foo", "v1.2"] {
            if taken == "foo" || taken == "v1.2" {
                std::fs::create_dir_all(p(taken)).unwrap();
            } else {
                touch(&p(taken));
            }
        }
        assert_eq!(free_name(&p("app.log.1")), p("app.log (2).1"));
        assert_eq!(free_name(&p("app.log.1.gz")), p("app.log (2).1.gz"));
        assert_eq!(free_name(&p("logs.tar.gz")), p("logs (2).tar.gz"));
        // No extension, and a hidden file is no extension either.
        assert_eq!(free_name(&p("data")), p("data (2)"));
        assert_eq!(free_name(&p(".hidden")), p(".hidden (2)"));
        // A folder: its whole name, dots or not.
        assert_eq!(free_name(&p("foo")), p("foo (2)"));
        assert_eq!(free_name(&p("v1.2")), p("v1.2 (2)"));
    }

    #[test]
    fn an_archive_is_named_without_its_compression_suffix() {
        let name = |n: &str, kind| base_name(Path::new("/x").join(n).as_path(), kind);
        assert_eq!(name("bundle.zip", ArchiveKind::Zip), "bundle");
        assert_eq!(name("Bundle.ZIP", ArchiveKind::Zip), "Bundle");
        assert_eq!(name("logs.tar.gz", ArchiveKind::TarGz), "logs");
        assert_eq!(name("logs.tgz", ArchiveKind::TarGz), "logs");
        assert_eq!(name("logs.tar", ArchiveKind::Tar), "logs");
        assert_eq!(name("app.log.1.gz", ArchiveKind::Gz), "app.log.1");
        assert_eq!(name("app.log.zst", ArchiveKind::Zstd), "app.log");
        assert_eq!(name("app.log.xz", ArchiveKind::Xz), "app.log");
        assert_eq!(name("app.log.bz2", ArchiveKind::Bzip2), "app.log");
        assert_eq!(name("data", ArchiveKind::Zip), "data");
        assert_eq!(name(".zip", ArchiveKind::Zip), ".zip");
    }

    fn zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, content) in files {
            writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(content).unwrap();
        }
        writer.finish().unwrap();
    }

    fn gz_bytes(content: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(content).unwrap();
        encoder.finish().unwrap()
    }

    fn tar_gz(path: &Path, files: &[(&str, &[u8])]) {
        let mut builder = tar::Builder::new(Vec::new());
        for (name, content) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, name, *content).unwrap();
        }
        std::fs::write(path, gz_bytes(&builder.into_inner().unwrap())).unwrap();
    }

    fn unpack_all(archive: &Path, dest: Dest, wanted: Option<&[&str]>) -> Result<Vec<(String, Result<PathBuf, ArchiveError>)>, ArchiveError> {
        let kind = crate::archive::detect(archive).unwrap();
        unpack_into(archive, kind, dest, wanted, u64::MAX, &Unpacking::default(), &Room::for_sizes(&HashMap::new()))
    }

    /// Every file below `dir`, relative, sorted.
    fn tree(dir: &Path) -> Vec<String> {
        fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = e.path();
                if path.is_dir() {
                    walk(&path, base, out);
                } else {
                    out.push(path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    #[test]
    fn a_zip_keeps_its_tree_and_leaves_out_what_macos_adds() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("bundle.zip");
        zip(&archive, &[("var/log/app.log", b"app\n"), ("var/log/sys.log", b"sys\n"), ("__MACOSX/var/._app.log", b"x"), ("var/.DS_Store", b"x")]);
        let out = d.path().join("bundle");
        std::fs::create_dir(&out).unwrap();
        let done = unpack_all(&archive, Dest::Folder(&out), None).unwrap();
        assert_eq!(done.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["var/log/app.log", "var/log/sys.log"]);
        assert_eq!(done[0].1.as_ref().unwrap(), &out.join("var/log/app.log"));
        assert_eq!(std::fs::read(out.join("var/log/sys.log")).unwrap(), b"sys\n");
        assert_eq!(tree(&out), ["var/log/app.log", "var/log/sys.log"]);
    }

    #[test]
    fn an_entry_cannot_leave_the_folder() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("evil.zip");
        zip(&archive, &[("../../.ssh/authorized_keys", b"key"), ("/abs/path.log", b"abs")]);
        let out = d.path().join("evil");
        std::fs::create_dir(&out).unwrap();
        let done = unpack_all(&archive, Dest::Folder(&out), None).unwrap();
        assert_eq!(done.len(), 2, "{done:?}");
        assert_eq!(tree(&out), [".ssh/authorized_keys", "abs/path.log"]);
        assert_eq!(tree(d.path()), ["evil.zip", "evil/.ssh/authorized_keys", "evil/abs/path.log"], "nothing was written outside evil/");
    }

    #[test]
    fn a_tar_gz_keeps_its_tree() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("logs.tar.gz");
        tar_gz(&archive, &[("a.log", b"one\n"), ("dir/b.log", b"two\n")]);
        let out = d.path().join("logs");
        let done = unpack_all(&archive, Dest::Folder(&out), None).unwrap();
        assert_eq!(done.len(), 2);
        assert_eq!(tree(&out), ["a.log", "dir/b.log"]);
    }

    #[test]
    fn a_lone_gz_gives_one_file() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("app.log.1.gz");
        std::fs::write(&archive, gz_bytes(b"line\n")).unwrap();
        let file = d.path().join("app.log.1");
        let done = unpack_all(&archive, Dest::File(&file), None).unwrap();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].0, "app.log.1");
        assert_eq!(done[0].1.as_ref().unwrap(), &file);
        assert_eq!(std::fs::read(&file).unwrap(), b"line\n");
        assert_eq!(tree(d.path()), ["app.log.1", "app.log.1.gz"]);
    }

    #[test]
    fn nothing_that_is_there_is_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("bundle.zip");
        zip(&archive, &[("app.log", b"new\n"), ("b.log", b"b\n")]);
        let out = d.path().join("bundle");
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join("app.log"), "mine\n").unwrap();
        let done = unpack_all(&archive, Dest::Folder(&out), None).unwrap();
        assert_eq!(done[0].1.as_ref().unwrap(), &out.join("app (2).log"));
        assert_eq!(std::fs::read(out.join("app.log")).unwrap(), b"mine\n");
        assert_eq!(std::fs::read(out.join("app (2).log")).unwrap(), b"new\n");
        // Again: the next free number.
        let again = unpack_all(&archive, Dest::Folder(&out), None).unwrap();
        assert_eq!(again[0].1.as_ref().unwrap(), &out.join("app (3).log"));
        assert_eq!(std::fs::read(out.join("app.log")).unwrap(), b"mine\n");
        // A lone file too.
        let gz = d.path().join("app.log.1.gz");
        std::fs::write(&gz, gz_bytes(b"packed\n")).unwrap();
        std::fs::write(d.path().join("app.log.1"), "mine\n").unwrap();
        let done = unpack_all(&gz, Dest::File(&d.path().join("app.log.1")), None).unwrap();
        assert_eq!(done[0].1.as_ref().unwrap(), &d.path().join("app.log (2).1"));
        assert_eq!(std::fs::read(d.path().join("app.log.1")).unwrap(), b"mine\n");
    }

    #[test]
    fn only_the_wanted_entries_are_written() {
        let d = tempfile::tempdir().unwrap();
        for (file, wanted_all) in [("big.zip", false), ("big.tar.gz", true)] {
            let archive = d.path().join(file);
            let files: &[(&str, &[u8])] = &[("logs/app.log", b"app\n"), ("logs/sys.log", b"sys\n"), ("other.log", b"o\n")];
            if wanted_all { tar_gz(&archive, files) } else { zip(&archive, files) }
            let out = d.path().join(format!("out-{file}"));
            let done = unpack_all(&archive, Dest::Folder(&out), Some(&["logs/app.log", "missing.log", "__MACOSX/x"])).unwrap();
            assert_eq!(tree(&out), ["logs/app.log"], "{file}");
            assert_eq!(done.len(), 2, "{file}: {done:?}");
            assert!(done[0].1.is_ok());
            assert_eq!(done[1].0, "missing.log");
            assert!(matches!(done[1].1, Err(ArchiveError::NotFound)));
        }
    }

    #[test]
    fn an_archive_inside_is_written_as_a_file() {
        let d = tempfile::tempdir().unwrap();
        let inner = d.path().join("day1.tar.gz");
        tar_gz(&inner, &[("x.log", b"x\n")]);
        let archive = d.path().join("bundle.zip");
        zip(&archive, &[("day1.tar.gz", &std::fs::read(&inner).unwrap()), ("app.log", b"a\n")]);
        let out = d.path().join("bundle");
        unpack_all(&archive, Dest::Folder(&out), None).unwrap();
        assert_eq!(tree(&out), ["app.log", "day1.tar.gz"]);
        assert_eq!(std::fs::read(out.join("day1.tar.gz")).unwrap(), std::fs::read(&inner).unwrap());
    }

    #[test]
    fn an_entry_that_cannot_be_written_is_its_own_error() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("bundle.zip");
        let long = format!("{}.log", "n".repeat(300));
        zip(&archive, &[(long.as_str(), b"long\n"), ("..", b"nothing\n"), ("ok.log", b"ok\n")]);
        let out = d.path().join("bundle");
        let done = unpack_all(&archive, Dest::Folder(&out), None).unwrap();
        let by = |name: &str| done.iter().find(|(n, _)| n == name).map(|(_, r)| r);
        assert!(by(&long).unwrap().is_err(), "{done:?}");
        assert!(by("..").is_none_or(|r| r.is_err()), "{done:?}");
        assert!(by("ok.log").unwrap().is_ok());
        assert_eq!(tree(&out), ["ok.log"], "no half-written file stays");
    }

    fn assert_no_part(dir: &Path) {
        for f in tree(dir) {
            assert!(!f.ends_with(".part"), "{f}");
        }
    }

    #[test]
    fn a_room_that_refuses_leaves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("big.zip");
        zip(&archive, &[("a.log", b"a\n"), ("dir/b.log", b"b\n")]);
        let cache = d.path().join("cache");
        let out = target(&archive, &cache).dest;
        let declared = HashMap::from([("a.log".to_string(), 6u64 << 30), ("dir/b.log".to_string(), 1)]);
        let free = |_: &Path| Some(4u64 << 30);
        let room = Room { declared: &declared, free: &free, floor: 512 << 20, check_every: 1 << 20 };
        let e = unpack_into(&archive, ArchiveKind::Zip, Dest::Folder(&out), None, u64::MAX, &Unpacking::default(), &room).unwrap_err();
        assert!(is_no_space(&e));
        let text = e.to_string();
        assert!(text.contains("6.0 GB needed") && text.contains("4.0 GB free"), "{text}");
        assert!(!out.exists(), "the empty destination goes too");
        assert!(!cache.join("Extracted").exists(), "a full disk is not a reason for Extracted/");
        assert_eq!(tree(d.path()), ["big.zip"]);
    }

    #[test]
    fn a_disk_that_fills_up_midway_leaves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("app.log.gz");
        std::fs::write(&archive, gz_bytes(&vec![b'x'; 1 << 20])).unwrap();
        // The free space reads fine, then falls under the floor while writing.
        let calls = std::cell::Cell::new(0u32);
        let free = |_: &Path| {
            calls.set(calls.get() + 1);
            Some(if calls.get() <= 2 { 10u64 << 30 } else { 1 })
        };
        let declared = HashMap::new();
        let room = Room { declared: &declared, free: &free, floor: 512 << 20, check_every: 64 << 10 };
        let file = d.path().join("app.log");
        let e = unpack_into(&archive, ArchiveKind::Gz, Dest::File(&file), None, u64::MAX, &Unpacking::default(), &room).unwrap_err();
        assert!(is_no_space(&e), "{e}");
        assert_eq!(tree(d.path()), ["app.log.gz"]);
    }

    #[test]
    fn cancelling_midway_leaves_no_part() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("bundle.zip");
        zip(&archive, &[("first.log", &vec![b'a'; 1 << 20]), ("dir/second.log", &vec![b'b'; 1 << 20])]);
        let out = d.path().join("bundle");
        std::fs::create_dir(&out).unwrap();
        let unpacking = Unpacking::default();
        // Cancelled while the first entry is being written.
        let cancel = unpacking.cancel.clone();
        let free = move |_: &Path| {
            cancel.store(true, Ordering::Release);
            Some(u64::MAX)
        };
        let declared = HashMap::new();
        let room = Room { declared: &declared, free: &free, floor: 0, check_every: 1 };
        let e = unpack_into(&archive, ArchiveKind::Zip, Dest::Folder(&out), None, u64::MAX, &unpacking, &room).unwrap_err();
        assert!(matches!(e, ArchiveError::Cancelled), "{e}");
        assert!(tree(d.path()) == ["bundle.zip"], "{:?}", tree(d.path()));
        assert!(!d.path().join("bundle/dir").exists());
        assert_no_part(d.path());
    }

    #[test]
    fn cancelled_before_the_start_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("app.log.gz");
        std::fs::write(&archive, gz_bytes(b"x\n")).unwrap();
        let unpacking = Unpacking::default();
        unpacking.cancel.store(true, Ordering::Release);
        let e = unpack_into(&archive, ArchiveKind::Gz, Dest::File(&d.path().join("app.log")), None, u64::MAX, &unpacking, &Room::for_sizes(&HashMap::new())).unwrap_err();
        assert!(matches!(e, ArchiveError::Cancelled));
        assert_eq!(tree(d.path()), ["app.log.gz"]);
    }

    #[test]
    fn the_bytes_read_of_the_archive_are_counted() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("bundle.zip");
        zip(&archive, &[("a.log", &vec![b'a'; 1 << 16])]);
        let unpacking = Unpacking::default();
        unpack_into(&archive, ArchiveKind::Zip, Dest::Folder(&d.path().join("bundle")), None, u64::MAX, &unpacking, &Room::for_sizes(&HashMap::new())).unwrap();
        assert!(unpacking.read.load(Ordering::Relaxed) > 0);
    }

    #[test]
    fn parts_the_app_left_are_cleared_before_unpacking_and_the_users_files_stay() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("bundle.zip");
        zip(&archive, &[("dir/a.log", b"a\n")]);
        let out = d.path().join("bundle");
        for f in ["dir/.a.log.k3j9x2.part", ".b.log.AbC123.part", "mine.part", ".mine.part", ".hidden.log"] {
            touch(&out.join(f));
        }
        unpack_all(&archive, Dest::Folder(&out), None).unwrap();
        assert_eq!(tree(&out), [".hidden.log", ".mine.part", "dir/a.log", "mine.part"]);
        // Beside a lone file: only the ones named after it.
        let gz = d.path().join("app.log.gz");
        std::fs::write(&gz, gz_bytes(b"x\n")).unwrap();
        touch(&d.path().join(".app.log.k3j9x2.part"));
        touch(&d.path().join(".other.log.k3j9x2.part"));
        unpack_all(&gz, Dest::File(&d.path().join("app.log")), None).unwrap();
        assert!(!d.path().join(".app.log.k3j9x2.part").exists());
        assert!(d.path().join(".other.log.k3j9x2.part").exists());
    }

    fn target(archive: &Path, cache: &Path) -> Target {
        dest_for(archive, crate::archive::detect(archive).unwrap(), cache).unwrap()
    }

    #[test]
    fn a_zip_is_unpacked_to_a_folder_beside_it_and_a_gz_to_a_file() {
        let d = tempfile::tempdir().unwrap();
        let cache = d.path().join("cache");
        let zipped = d.path().join("bundle.zip");
        zip(&zipped, &[("a.log", b"a\n")]);
        let t = target(&zipped, &cache);
        assert_eq!(t, Target { dest: d.path().join("bundle"), is_folder: true, fallback: None });
        assert!(t.dest.is_dir());
        // The name is taken now: the next one.
        assert_eq!(target(&zipped, &cache).dest, d.path().join("bundle (2)"));
        let gz = d.path().join("app.log.1.gz");
        std::fs::write(&gz, gz_bytes(b"x\n")).unwrap();
        let t = target(&gz, &cache);
        assert_eq!(t, Target { dest: d.path().join("app.log.1"), is_folder: false, fallback: None });
        assert!(!t.dest.exists(), "the probe leaves nothing");
        assert_no_part(d.path());
        std::fs::write(d.path().join("app.log.1"), "mine").unwrap();
        assert_eq!(target(&gz, &cache).dest, d.path().join("app.log (2).1"));
        assert!(!cache.exists(), "no fallback was needed");
    }

    #[test]
    fn an_archive_without_an_extension_gets_a_numbered_folder() {
        let d = tempfile::tempdir().unwrap();
        let archive = d.path().join("data");
        zip(&archive, &[("a.log", b"a\n")]);
        let t = target(&archive, &d.path().join("cache"));
        assert_eq!(t.dest, d.path().join("data (2)"));
        assert!(t.is_folder && t.dest.is_dir());
        assert!(archive.is_file(), "the archive itself is untouched");
    }

    #[test]
    fn only_a_refused_write_falls_back() {
        for kind in [io::ErrorKind::PermissionDenied, io::ErrorKind::ReadOnlyFilesystem] {
            assert!(falls_back(&io::Error::from(kind)).is_some(), "{kind:?}");
        }
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::NotFound, io::ErrorKind::Other, io::ErrorKind::QuotaExceeded] {
            assert!(falls_back(&io::Error::from(kind)).is_none(), "{kind:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_written_falls_back_to_extracted() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let (ro, cache) = (d.path().join("ro"), d.path().join("cache"));
        std::fs::create_dir(&ro).unwrap();
        let zipped = ro.join("bundle.zip");
        zip(&zipped, &[("a.log", b"a\n")]);
        let gz = ro.join("app.log.gz");
        std::fs::write(&gz, gz_bytes(b"x\n")).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        let writable = std::fs::File::create(ro.join("probe")).is_ok();
        if !writable {
            let t = target(&zipped, &cache);
            assert_eq!(t.dest, cache.join("Extracted/bundle"));
            assert!(t.is_folder && t.dest.is_dir());
            assert_eq!(t.fallback.as_deref(), Some("Permission denied"));
            // The same rules there: taken names are not reused.
            assert_eq!(target(&zipped, &cache).dest, cache.join("Extracted/bundle (2)"));
            let t = target(&gz, &cache);
            assert_eq!(t.dest, cache.join("Extracted/app.log"));
            assert!(!t.is_folder && t.fallback.is_some());
            assert_eq!(tree(&ro), ["app.log.gz", "bundle.zip"]);
        }
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}
