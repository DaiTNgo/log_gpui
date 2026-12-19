//! Archives on this Mac (`.gz`, `.zip`, `.tar`, `.tar.gz`, `.zst`, `.xz`,
//! `.bz2`): opening one unpacks it beside itself (ADR-0028, spec
//! `archive-unpack`) and opens the Unpacked Files like any local file. A
//! multi-file Archive gets a folder named after it, a single-file one a file;
//! nothing is ever overwritten (`log_core::unpack`). The Archive itself is
//! never changed.
//!
//! `unpacked.tsv` in the config folder remembers which Archive (path, size,
//! mtime) each Unpacked File came from: a reopened, unchanged Archive reuses
//! them, and a file local to the opened set that is one of them counts once.
//! It is a hint only: without it the next unpacking just gets ` (2)`.

use log_core::archive::{self, ArchiveKind};
use log_core::unpack::{self, Dest, Room, Unpacking};
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The most one entry may unpack to.
const ENTRY_LIMIT: u64 = 8 << 30;

/// What one Archive's unpacking did, for the notice after it.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// The Archive.
    pub archive: PathBuf,
    /// The folder holding its Unpacked Files (for a single-file Archive: the
    /// folder containing the file).
    pub folder: PathBuf,
    /// At least one file was written now (false: everything was reused).
    pub wrote: bool,
    /// Why `<cache dir>/Extracted/` was used, when it was.
    pub fallback: Option<String>,
    /// `entry: reason` of the entries skipped (path too long, ...).
    pub skipped: Vec<String>,
}

/// What opening a set of paths gives: the local files to open and their names.
#[derive(Clone, Debug, Default)]
pub struct Opened {
    /// The files to open: the Unpacked Files of the Archives, the other
    /// paths as given. Each file once, even when both an Archive and its
    /// Unpacked Files were given.
    pub paths: Vec<PathBuf>,
    /// The names of `paths`, parallel.
    pub names: Vec<String>,
    /// One per Archive unpacked or reused.
    pub reports: Vec<Report>,
}

/// How far the opening (unpacking + indexing) in the background is, shared
/// with the UI thread.
#[derive(Clone, Default)]
pub struct Progress {
    unpacking: Unpacking,
    /// The Archive being unpacked: its file name and its size on disk.
    current: Arc<Mutex<Option<(String, u64)>>>,
    /// Whether at least one Archive was unpacked during this open operation.
    had_archive: Arc<AtomicBool>,
    /// Phase 2 (Indexing): bytes indexed so far and total uncompressed bytes.
    index_done: Arc<AtomicU64>,
    index_total: Arc<AtomicU64>,
}

impl Progress {
    pub fn new() -> Progress {
        Progress::default()
    }

    /// The Archive being unpacked (its file name) and how much of it is done
    /// (percent); None when nothing is unpacking.
    pub fn snapshot(&self) -> Option<(String, u8)> {
        let (name, size) = self.current.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
        let total_out = self.unpacking.total_out.load(Ordering::Relaxed);
        let written = self.unpacking.written.load(Ordering::Relaxed);
        let read = self.unpacking.read.load(Ordering::Relaxed);
        let percent = if total_out > 0 {
            (written.saturating_mul(100) / total_out).min(100)
        } else if size > 0 {
            (read.saturating_mul(100) / size).min(100)
        } else {
            0
        };
        Some((name, percent as u8))
    }

    /// Marks that an Archive was unpacked before indexing started (for example
    /// ticked entries unpacked in the Open picker right before `open_local`).
    pub fn mark_had_archive(&self) {
        self.had_archive.store(true, Ordering::Relaxed);
    }

    /// Whether any Archive was unpacked in this operation.
    pub fn had_archive(&self) -> bool {
        self.had_archive.load(Ordering::Relaxed)
    }

    /// Begins Phase 2 (file indexing) for `paths`, returning the byte counter
    /// to update as blocks finish indexing.
    pub fn begin_indexing(&self, paths: &[PathBuf]) -> Arc<AtomicU64> {
        let total: u64 = paths
            .iter()
            .filter_map(|p| std::fs::metadata(p).ok().map(|m| m.len()))
            .sum();
        self.index_done.store(0, Ordering::Relaxed);
        self.index_total.store(total.max(1), Ordering::Relaxed);
        self.index_done.clone()
    }

    /// Unified progress percentage (`0..=100`) across unpacking (0..=55 when
    /// opening an Archive) and indexing (55..=100, or 0..=100 for plain files).
    pub fn bar_percent(&self) -> u8 {
        if let Some((_, pct)) = self.snapshot() {
            return ((u32::from(pct) * 55) / 100) as u8;
        }
        let total = self.index_total.load(Ordering::Relaxed);
        if total > 0 {
            let done = self.index_done.load(Ordering::Relaxed);
            let idx_pct = (done.saturating_mul(100) / total).min(100) as u32;
            if self.had_archive() {
                (55 + (idx_pct * 45) / 100).min(100) as u8
            } else {
                idx_pct as u8
            }
        } else if self.had_archive() {
            55
        } else {
            0
        }
    }

    /// Stops the unpacking: what was being written is not kept. The hook for a Stop button (not wired yet).
    #[allow(dead_code)]
    pub fn cancel(&self) {
        self.unpacking.cancel.store(true, Ordering::Relaxed);
    }

    /// `archive` is being unpacked until the guard drops.
    fn begin(&self, archive: &Path) -> Active<'_> {
        self.unpacking.read.store(0, Ordering::Relaxed);
        self.unpacking.written.store(0, Ordering::Relaxed);
        self.unpacking.total_out.store(0, Ordering::Relaxed);
        self.had_archive.store(true, Ordering::Relaxed);
        let name = archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let size = std::fs::metadata(archive).map(|m| m.len()).unwrap_or(0);
        *self.current.lock().unwrap_or_else(|e| e.into_inner()) = Some((name, size));
        Active(self)
    }
}

struct Active<'a>(&'a Progress);

impl Drop for Active<'_> {
    fn drop(&mut self) {
        *self.0.current.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub fn kind(path: &Path) -> Option<ArchiveKind> {
    if !path.is_file() {
        return None;
    }
    archive::detect(path)
}

/// The Static Log Space name of one Archive: `bundle.zip` is "bundle",
/// `logs.tar.gz` is "logs".
pub fn space_name(archive: &Path) -> String {
    if let Some(k) = kind(archive) {
        return unpack::base_name(archive, k);
    }
    // Gone or unreadable: by its name alone.
    let name = archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let lower = name.to_lowercase();
    for ext in [".tar.gz", ".tgz", ".zip", ".tar", ".gz", ".zst", ".xz", ".bz2"] {
        if lower.ends_with(ext) && name.len() > ext.len() {
            return name[..name.len() - ext.len()].to_string();
        }
    }
    name
}

/// The files inside the Archive `path` and their sizes, for the Open
/// picker to tick one by one. Blocking.
pub fn entries(path: &Path) -> Result<Vec<(String, u64)>, String> {
    let k = kind(path).ok_or_else(|| "not an archive".to_string())?;
    let v = archive::list(path, k).map_err(|e| e.to_string())?;
    Ok(v.into_iter().map(|e| (e.name, e.size)).collect())
}

/// `paths` with each Archive unpacked beside itself (every entry) and
/// replaced by its Unpacked Files; the other paths pass through. `names` are
/// the names given for the files at the same places (a lone Unpacked File of
/// an Archive takes the one given for it); the others are derived from the
/// file names. A file given that is also an Unpacked File of an Archive in
/// `paths` counts once (the first of them stays). Blocking.
pub fn expand(paths: &[PathBuf], names: &[String], progress: &Progress) -> Result<Opened, String> {
    expand_in(&crate::picker::config_dir(), &crate::picker::cache_dir(), paths, names, progress)
}

/// Only the entries `wanted` of the Archive `path` (the ones ticked in the
/// Open picker), each named by `names` at its place, else by its file name.
/// Blocking.
pub fn unpack_entries(path: &Path, wanted: &[String], names: &[String], progress: &Progress) -> Result<Opened, String> {
    unpack_entries_in(&crate::picker::config_dir(), &crate::picker::cache_dir(), path, wanted, names, progress)
}

/// Unpacks `inner` of `archive` beside it, for an Archive Entry of an older
/// version: its Unpacked File, or None when the Archive is gone, no longer
/// holds the entry, or unpacking failed. Blocking.
pub fn unpack_entry(archive: &Path, inner: &str) -> Option<PathBuf> {
    unpack_entry_in(&crate::picker::config_dir(), &crate::picker::cache_dir(), archive, inner)
}

fn unpack_entry_in(config: &Path, cache: &Path, archive: &Path, inner: &str) -> Option<PathBuf> {
    unpack_entries_in(config, cache, archive, &[inner.to_string()], &[], &Progress::new()).ok()?.paths.into_iter().next()
}

fn expand_in(config: &Path, cache: &Path, paths: &[PathBuf], names: &[String], progress: &Progress) -> Result<Opened, String> {
    // First every Archive is unpacked, so the files of all of them are known
    // before the set is put together.
    let mut done: Vec<Option<Unpacked>> = Vec::with_capacity(paths.len());
    for p in paths {
        let Some(k) = kind(p) else {
            done.push(None);
            continue;
        };
        let u = unpack_archive(config, cache, p, k, None, progress)?;
        if u.files.is_empty() {
            return Err(match u.report.skipped.first() {
                Some(why) => format!("{}: {why}", p.display()),
                None => format!("{}: no files inside", p.display()),
            });
        }
        done.push(Some(u));
    }
    // An Archive inside an Archive is written as a file, not opened.
    for (i, u) in done.iter_mut().enumerate() {
        let Some(u) = u else { continue };
        u.files.retain(|(_, p)| kind(p).is_none());
        if u.files.is_empty() {
            return Err(format!("{}: no files inside", paths[i].display()));
        }
    }
    fn same(p: &Path) -> PathBuf {
        std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
    }
    let unpacked: HashSet<PathBuf> = done.iter().flatten().flat_map(|u| u.files.iter().map(|(_, p)| same(p))).collect();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    // Counts once: the first of the files that are one Unpacked File stays.
    let mut again = |p: &Path| -> bool {
        if unpacked.is_empty() {
            return false;
        }
        let k = same(p);
        unpacked.contains(&k) && !seen.insert(k)
    };
    let mut out = Opened::default();
    for (i, p) in paths.iter().enumerate() {
        match &done[i] {
            None => {
                if again(p.as_path()) {
                    continue;
                }
                let name = match names.get(i) {
                    Some(n) => n.clone(),
                    None => crate::space::file_names(std::slice::from_ref(p), &out.names).remove(0),
                };
                out.paths.push(p.clone());
                out.names.push(name);
            }
            Some(u) => {
                let lone = u.files.len() == 1;
                for (_, path) in &u.files {
                    if again(path.as_path()) {
                        continue;
                    }
                    let given = names.get(i).filter(|n| lone && !n.trim().is_empty()).cloned();
                    let name = given.unwrap_or_else(|| crate::space::file_names(std::slice::from_ref(path), &out.names).remove(0));
                    out.paths.push(path.clone());
                    out.names.push(name);
                }
                out.reports.push(u.report.clone());
            }
        }
    }
    Ok(out)
}

fn unpack_entries_in(config: &Path, cache: &Path, path: &Path, wanted: &[String], names: &[String], progress: &Progress) -> Result<Opened, String> {
    let k = kind(path).ok_or_else(|| format!("{}: not an archive", path.display()))?;
    if !is_folder(k) {
        // One file packed: there is nothing to pick from.
        return expand_in(config, cache, &[path.to_path_buf()], names, progress);
    }
    let u = unpack_archive(config, cache, path, k, Some(wanted), progress)?;
    let arch_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = Opened { reports: vec![u.report.clone()], ..Opened::default() };
    for (i, e) in wanted.iter().enumerate() {
        let p = match u.files.iter().find(|(n, _)| n == e) {
            Some((_, p)) => p.clone(),
            None => {
                let skipped = u.report.skipped.iter().find(|s| s.starts_with(&format!("{e}: ")));
                return Err(skipped.cloned().unwrap_or_else(|| format!("{e}: not in {arch_name}")));
            }
        };
        let name = match names.get(i).filter(|n| !n.trim().is_empty()) {
            Some(n) => n.clone(),
            None => crate::space::file_names(std::slice::from_ref(&p), &out.names).remove(0),
        };
        out.paths.push(p);
        out.names.push(name);
    }
    Ok(out)
}

/// Whether `kind` unpacks to a folder (else to one file).
fn is_folder(kind: ArchiveKind) -> bool {
    matches!(kind, ArchiveKind::Zip | ArchiveKind::Tar | ArchiveKind::TarGz)
}

fn fail(archive: &Path, why: impl Display) -> String {
    format!("{}: {why}", archive.display())
}

/// What unpacking (or reusing) one Archive gave.
struct Unpacked {
    report: Report,
    /// Entry and the file of it, in the Archive's order.
    files: Vec<(String, PathBuf)>,
}

/// The Unpacked Files of `archive`: `wanted` entries (all when None). The
/// ones the ledger knows for this very Archive and that are still on disk are
/// reused; the others are unpacked, into the old place when the Archive was
/// unpacked before and unchanged, else into a new one beside it
/// (`unpack::dest_for`). Blocking.
fn unpack_archive(config: &Path, cache: &Path, archive: &Path, kind: ArchiveKind, wanted: Option<&[String]>, progress: &Progress) -> Result<Unpacked, String> {
    let key = Key::of(archive).map_err(|e| fail(archive, e))?;
    let folder_kind = is_folder(kind);
    // A single file has no entries to pick.
    let wanted = if folder_kind { wanted } else { None };
    // The old place, when the Archive is the same and it is still there.
    let old = ledger_line(config, &key).filter(|l| l.folder.is_dir() && (folder_kind || !l.entries.is_empty()));

    // The entries to have: Some when known before reading the Archive.
    let list = || archive::list(archive, kind).map_err(|e| fail(archive, e));
    let names: Option<Vec<String>> = match (wanted, &old) {
        (Some(w), _) => Some(w.to_vec()),
        (None, Some(l)) if l.complete => Some(l.entries.iter().map(|(e, _)| e.clone()).collect()),
        (None, Some(_)) => Some(list()?.into_iter().map(|e| e.name).collect()),
        (None, None) => None,
    };
    let mut have: HashMap<String, PathBuf> = HashMap::new();
    let mut missing: Vec<String> = Vec::new();
    if let Some(names) = &names {
        for n in names {
            let there = old.as_ref().and_then(|l| l.entries.iter().find(|(e, _)| e == n).map(|(_, rel)| l.folder.join(rel))).filter(|p| p.is_file());
            match there {
                Some(p) => {
                    have.insert(n.clone(), p);
                }
                None => missing.push(n.clone()),
            }
        }
    }
    let ordered = |have: &HashMap<String, PathBuf>, new: &[(String, PathBuf)]| -> Vec<(String, PathBuf)> {
        match &names {
            Some(ns) => ns.iter().filter_map(|n| have.get(n).or_else(|| new.iter().find(|(e, _)| e == n).map(|(_, p)| p)).map(|p| (n.clone(), p.clone()))).collect(),
            None => new.to_vec(),
        }
    };
    if names.is_some() && missing.is_empty() {
        // Everything is there already.
        let folder = old.map(|l| l.folder).unwrap_or_default();
        return Ok(Unpacked { report: Report { archive: archive.to_path_buf(), folder, ..Report::default() }, files: ordered(&have, &[]) });
    }

    let (dest_path, folder, fallback) = match &old {
        Some(l) if folder_kind => (l.folder.clone(), l.folder.clone(), None),
        Some(l) => (l.folder.join(&l.entries[0].1), l.folder.clone(), None),
        None => {
            let t = unpack::dest_for(archive, kind, cache).map_err(|e| fail(archive, e))?;
            let folder = if t.is_folder { t.dest.clone() } else { t.dest.parent().map(Path::to_path_buf).unwrap_or_default() };
            (t.dest, folder, t.fallback)
        }
    };
    let fresh = old.is_none();
    // A folder made for this unpacking holds nothing of anyone else's: it
    // goes when nothing came of it.
    let undo = || {
        if fresh && folder_kind {
            let _ = std::fs::remove_dir_all(&dest_path);
        }
    };

    // The sizes known before reading what is to come, where reading them
    // decodes nothing: the disk is checked for all of them first.
    let to_write: Option<Vec<&str>> = names.as_ref().map(|_| missing.iter().map(String::as_str).collect());
    let declared: HashMap<String, u64> = match kind {
        ArchiveKind::Zip | ArchiveKind::Tar => match list() {
            Ok(v) => v.into_iter().filter(|e| to_write.as_ref().is_none_or(|w| w.contains(&e.name.as_str()))).map(|e| (e.name, e.size)).collect(),
            Err(e) => {
                undo();
                return Err(e);
            }
        },
        _ => HashMap::new(),
    };
    let result = {
        let _active = progress.begin(archive);
        let dest = if folder_kind { Dest::Folder(&dest_path) } else { Dest::File(&dest_path) };
        unpack::unpack_into(archive, kind, dest, to_write.as_deref(), ENTRY_LIMIT, &progress.unpacking, &Room::for_sizes(&declared))
    };
    let got = match result {
        Ok(g) => g,
        Err(e) => {
            undo();
            return Err(fail(archive, e));
        }
    };
    let mut new: Vec<(String, PathBuf)> = Vec::new();
    let mut skipped = Vec::new();
    for (entry, r) in got {
        match r {
            Ok(p) => new.push((entry, p)),
            Err(e) => skipped.push(format!("{entry}: {e}")),
        }
    }
    if new.is_empty() {
        undo();
    } else {
        let mut entries = old.as_ref().map(|l| l.entries.clone()).unwrap_or_default();
        for (e, p) in &new {
            let rel = p.strip_prefix(&folder).unwrap_or(p).to_path_buf();
            match entries.iter_mut().find(|(n, _)| n == e) {
                Some(slot) => slot.1 = rel,
                None => entries.push((e.clone(), rel)),
            }
        }
        let complete = old.as_ref().is_some_and(|l| l.complete) || wanted.is_none();
        record(config, Line { archive: key.archive, size: key.size, mtime: key.mtime, complete, folder: folder.clone(), entries });
    }
    let files = ordered(&have, &new);
    Ok(Unpacked { report: Report { archive: archive.to_path_buf(), folder, wrote: !new.is_empty(), fallback, skipped }, files })
}

// The ledger `unpacked.tsv`: one line per Archive unpacked, tab-separated:
// the Archive (canonical path), its size, its mtime (ns since the epoch),
// `all` when every entry was unpacked (`some` when only picked ones), the
// folder holding the Unpacked Files, then `entry`, `relative path` pairs.
// Tabs, newlines and backslashes in a field are escaped.

const LEDGER: &str = "unpacked.tsv";

/// One writer at a time: a line is read, changed and written back whole.
static LEDGER_LOCK: Mutex<()> = Mutex::new(());

/// An Archive as it is now: the same one when none of this changed.
struct Key {
    archive: PathBuf,
    size: u64,
    mtime: u128,
}

impl Key {
    fn of(archive: &Path) -> std::io::Result<Key> {
        let meta = std::fs::metadata(archive)?;
        let mtime = meta.modified()?.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        Ok(Key { archive: std::fs::canonicalize(archive).unwrap_or_else(|_| archive.to_path_buf()), size: meta.len(), mtime })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Line {
    archive: PathBuf,
    size: u64,
    mtime: u128,
    /// Every entry of the Archive was unpacked (else only some).
    complete: bool,
    folder: PathBuf,
    /// Entry name, and the Unpacked File's path relative to `folder`.
    entries: Vec<(String, PathBuf)>,
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

fn path_text(p: &Path) -> String {
    escape(&p.to_string_lossy())
}

impl Line {
    fn parse(text: &str) -> Option<Line> {
        let f: Vec<&str> = text.split('\t').collect();
        if f.len() < 5 || (f.len() - 5) % 2 != 0 {
            return None;
        }
        Some(Line {
            archive: PathBuf::from(unescape(f[0])),
            size: f[1].parse().ok()?,
            mtime: f[2].parse().ok()?,
            complete: f[3] == "all",
            folder: PathBuf::from(unescape(f[4])),
            entries: f[5..].chunks(2).map(|c| (unescape(c[0]), PathBuf::from(unescape(c[1])))).collect(),
        })
    }

    fn text(&self) -> String {
        let mut f = vec![path_text(&self.archive), self.size.to_string(), self.mtime.to_string(), (if self.complete { "all" } else { "some" }).to_string(), path_text(&self.folder)];
        for (e, rel) in &self.entries {
            f.push(escape(e));
            f.push(path_text(rel));
        }
        f.join("\t")
    }
}

fn read_ledger(config: &Path) -> Vec<Line> {
    std::fs::read_to_string(config.join(LEDGER)).unwrap_or_default().lines().filter_map(Line::parse).collect()
}

fn write_ledger(config: &Path, lines: &[Line]) -> std::io::Result<()> {
    std::fs::create_dir_all(config)?;
    let mut text: String = lines.iter().map(Line::text).collect::<Vec<_>>().join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    log_core::fs_util::write_atomic(&config.join(LEDGER), text.as_bytes())
}

/// The line of exactly this Archive (path, size and mtime), if there is one.
fn ledger_line(config: &Path, key: &Key) -> Option<Line> {
    let _lock = LEDGER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    read_ledger(config).into_iter().find(|l| l.archive == key.archive && l.size == key.size && l.mtime == key.mtime)
}

/// Puts `line` in the ledger in place of any other line of its Archive (an
/// older version of it), and drops the lines of Archives no longer on disk.
/// The ledger is a hint: when it cannot be written nothing is lost.
fn record(config: &Path, line: Line) {
    let _lock = LEDGER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut lines = read_ledger(config);
    lines.retain(|l| l.archive != line.archive && l.archive.exists());
    lines.push(line);
    let _ = write_ledger(config, &lines);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("log_nsh_arch_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Opens `paths` with the config and cache folders of the test in `dir`.
    fn open(dir: &Path, paths: &[&Path]) -> Result<Opened, String> {
        let paths: Vec<PathBuf> = paths.iter().map(|p| p.to_path_buf()).collect();
        expand_in(&dir.join("config"), &dir.join("cache"), &paths, &[], &Progress::new())
    }

    fn pick(dir: &Path, archive: &Path, wanted: &[&str]) -> Result<Opened, String> {
        let wanted: Vec<String> = wanted.iter().map(|s| s.to_string()).collect();
        unpack_entries_in(&dir.join("config"), &dir.join("cache"), archive, &wanted, &[], &Progress::new())
    }

    fn read(p: &Path) -> String {
        std::fs::read_to_string(p).unwrap()
    }

    /// A tar entry by hand: its header block, then its content padded to a block.
    fn tar_entry(name: &str, kind: u8, content: &[u8]) -> Vec<u8> {
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[100..108].copy_from_slice(b"0000644\0");
        h[108..116].copy_from_slice(b"0000000\0");
        h[116..124].copy_from_slice(b"0000000\0");
        h[124..136].copy_from_slice(format!("{:011o}\0", content.len()).as_bytes());
        h[136..148].copy_from_slice(b"00000000000\0");
        h[148..156].copy_from_slice(b"        ");
        h[156] = kind;
        h[257..265].copy_from_slice(b"ustar\x0000");
        let sum: u32 = h.iter().map(|&b| b as u32).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        let mut out = h.to_vec();
        out.extend_from_slice(content);
        out.resize(out.len().next_multiple_of(512), 0);
        out
    }

    fn tar_gz(path: &Path, entries: &[Vec<u8>]) {
        let mut enc = flate2_like(path);
        enc.write_all(&entries.concat()).unwrap();
        enc.write_all(&[0u8; 1024]).unwrap();
    }

    fn gz(path: &Path, text: &str) {
        let mut enc = flate2_like(path);
        enc.write_all(text.as_bytes()).unwrap();
    }

    /// A zip by hand (stored, nothing compressed).
    fn zip(path: &Path, files: &[(&str, &str)]) {
        let (mut out, mut central) = (Vec::new(), Vec::new());
        for (name, content) in files {
            let (crc, len, at) = (crc32(content.as_bytes()), content.len() as u32, out.len() as u32);
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
            for n in [crc, len, len] {
                out.extend_from_slice(&n.to_le_bytes());
            }
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(content.as_bytes());

            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
            for n in [crc, len, len] {
                central.extend_from_slice(&n.to_le_bytes());
            }
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 12]);
            central.extend_from_slice(&at.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&at.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        std::fs::write(path, out).unwrap();
    }

    #[test]
    fn a_gz_opens_as_a_file_beside_it() {
        let dir = temp("gz");
        let archive = dir.join("app.log.1.gz");
        gz(&archive, "2026-12-08 10:00:00 INFO a\n");
        let opened = open(&dir, &[&archive]).unwrap();
        assert_eq!(opened.paths, [dir.join("app.log.1")]);
        assert_eq!(opened.names, ["app.log.1"]);
        assert_eq!(read(&opened.paths[0]), "2026-12-08 10:00:00 INFO a\n");
        let r = &opened.reports[0];
        assert!(r.wrote && r.fallback.is_none() && r.skipped.is_empty());
        assert_eq!((r.archive.as_path(), r.folder.as_path()), (archive.as_path(), dir.as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tar_gz_opens_as_a_folder_named_after_it() {
        let dir = temp("targz");
        let tgz = dir.join("logs.tar.gz");
        tar_gz(&tgz, &[tar_entry("var/", b'5', b""), tar_entry("var/a.log", b'0', b"one\n"), tar_entry("__MACOSX/._a.log", b'0', b"fork"), tar_entry("var/b.log", b'0', b"two\n")]);
        assert_eq!(kind(&tgz), Some(ArchiveKind::TarGz));
        let plain = dir.join("plain.log");
        std::fs::write(&plain, "x\n").unwrap();
        let paths = [plain.clone(), tgz.clone()];
        let opened = expand_in(&dir.join("config"), &dir.join("cache"), &paths, &["given".to_string()], &Progress::new()).unwrap();
        // No `<archive>/` in front of the names any more.
        assert_eq!(opened.names, ["given", "a.log", "b.log"]);
        assert_eq!(opened.paths, [plain, dir.join("logs/var/a.log"), dir.join("logs/var/b.log")]);
        assert_eq!(read(&opened.paths[2]), "two\n");
        assert!(!dir.join("logs/__MACOSX").exists());
        assert_eq!(opened.reports.len(), 1);
        assert_eq!(opened.reports[0].folder, dir.join("logs"));
        // The names and sizes the Open picker lists are the same entries.
        assert_eq!(entries(&tgz).unwrap(), [("var/a.log".to_string(), 4), ("var/b.log".to_string(), 4)]);
        // A lone entry takes the name given, or its own.
        let one = dir.join("one.tgz");
        tar_gz(&one, &[tar_entry("var/a.log", b'0', b"one\n")]);
        assert_eq!(open(&dir, &[&one]).unwrap().names, ["a.log"]);
        let given = expand_in(&dir.join("config"), &dir.join("cache"), &[one], &["mine".to_string()], &Progress::new()).unwrap();
        assert_eq!(given.names, ["mine"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_again_does_not_unpack_again() {
        let dir = temp("again");
        let archive = dir.join("bundle.zip");
        zip(&archive, &[("var/log/app.log", "app\n"), ("var/log/sys.log", "sys\n")]);
        let first = open(&dir, &[&archive]).unwrap();
        assert!(first.reports[0].wrote);
        assert_eq!(first.paths, [dir.join("bundle/var/log/app.log"), dir.join("bundle/var/log/sys.log")]);
        // The user's own changes are not undone.
        std::fs::write(&first.paths[0], "mine\n").unwrap();
        let second = open(&dir, &[&archive]).unwrap();
        assert!(!second.reports[0].wrote);
        assert_eq!(second.paths, first.paths);
        assert_eq!(second.names, first.names);
        assert_eq!(read(&second.paths[0]), "mine\n");
        assert!(!dir.join("bundle (2)").exists());
        // The ledger is in the config folder, not beside the Archive.
        assert!(dir.join("config/unpacked.tsv").is_file());
        assert!(!dir.join("bundle/unpacked.tsv").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_deleted_unpacked_file_is_the_only_one_unpacked_again() {
        let dir = temp("deleted");
        let archive = dir.join("bundle.zip");
        zip(&archive, &[("var/log/app.log", "app\n"), ("var/log/sys.log", "sys\n")]);
        let first = open(&dir, &[&archive]).unwrap();
        std::fs::write(&first.paths[0], "mine\n").unwrap();
        std::fs::remove_file(&first.paths[1]).unwrap();
        let second = open(&dir, &[&archive]).unwrap();
        assert!(second.reports[0].wrote);
        assert_eq!(second.paths, first.paths);
        assert_eq!(read(&second.paths[0]), "mine\n", "app.log is not written again");
        assert_eq!(read(&second.paths[1]), "sys\n");
        assert!(!dir.join("bundle (2)").exists());
        // The whole folder gone: unpacked again, in the same place.
        std::fs::remove_dir_all(dir.join("bundle")).unwrap();
        let third = open(&dir, &[&archive]).unwrap();
        assert_eq!(third.paths, first.paths);
        assert_eq!(read(&third.paths[1]), "sys\n");
        assert!(!dir.join("bundle (2)").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_changed_zip_unpacks_to_a_new_folder() {
        let dir = temp("changed");
        let archive = dir.join("bundle.zip");
        zip(&archive, &[("app.log", "old\n")]);
        let first = open(&dir, &[&archive]).unwrap();
        zip(&archive, &[("app.log", "new and longer\n"), ("sys.log", "sys\n")]);
        let second = open(&dir, &[&archive]).unwrap();
        assert!(second.reports[0].wrote);
        assert_eq!(second.paths, [dir.join("bundle (2)/app.log"), dir.join("bundle (2)/sys.log")]);
        assert_eq!(read(&second.paths[0]), "new and longer\n");
        assert_eq!(read(&first.paths[0]), "old\n", "bundle/ is not touched");
        // The new one is the one remembered now.
        let third = open(&dir, &[&archive]).unwrap();
        assert!(!third.reports[0].wrote);
        assert_eq!(third.paths, second.paths);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_archive_and_its_unpacked_file_in_one_set_count_once() {
        let dir = temp("once");
        let archive = dir.join("app.log.1.gz");
        gz(&archive, "old\n");
        std::fs::write(dir.join("app.log"), "now\n").unwrap();
        // Unpacked by an earlier open.
        open(&dir, &[&archive]).unwrap();
        let unpacked = dir.join("app.log.1");
        assert!(unpacked.is_file());
        // Open Folder: the three files, as the folder lists them.
        let opened = open(&dir, &[&dir.join("app.log"), &unpacked, &archive]).unwrap();
        assert_eq!(opened.paths, [dir.join("app.log"), unpacked.clone()]);
        assert_eq!(opened.names, ["app.log", "app.log.1"]);
        assert!(!dir.join("app.log (2).1").exists());
        // The Archive first: its file stays, the one given after it goes.
        let opened = open(&dir, &[&archive, &dir.join("app.log"), &unpacked]).unwrap();
        assert_eq!(opened.paths, [unpacked.clone(), dir.join("app.log")]);
        assert_eq!(opened.names.len(), 2);
        // Nothing was written by either.
        assert!(opened.reports.iter().all(|r| !r.wrote));
        // A file that is not an Unpacked File of an Archive of the set stays.
        let other = dir.join("other.log");
        std::fs::write(&other, "o\n").unwrap();
        let opened = open(&dir, &[&unpacked, &other]).unwrap();
        assert_eq!(opened.paths, [unpacked, other]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lost_ledger_unpacks_beside_and_never_overwrites() {
        let dir = temp("lost");
        let archive = dir.join("bundle.zip");
        zip(&archive, &[("app.log", "app\n")]);
        let first = open(&dir, &[&archive]).unwrap();
        std::fs::write(&first.paths[0], "mine\n").unwrap();
        std::fs::remove_file(dir.join("config/unpacked.tsv")).unwrap();
        let second = open(&dir, &[&archive]).unwrap();
        assert!(second.reports[0].wrote);
        assert_eq!(second.paths, [dir.join("bundle (2)/app.log")]);
        assert_eq!(read(&first.paths[0]), "mine\n");

        let single = dir.join("app.log.1.gz");
        gz(&single, "packed\n");
        std::fs::write(dir.join("app.log.1"), "theirs\n").unwrap();
        let opened = open(&dir, &[&single]).unwrap();
        assert_eq!(opened.paths, [dir.join("app.log (2).1")]);
        assert_eq!(read(&dir.join("app.log.1")), "theirs\n");
        assert_eq!(read(&opened.paths[0]), "packed\n");
        // Gone from the ledger, the unpacked file there is the user's by now.
        let again = open(&dir, &[&single]).unwrap();
        assert_eq!(again.paths, opened.paths);
        assert!(!again.reports[0].wrote);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_picked_entries_are_unpacked_and_more_go_to_the_same_folder() {
        let dir = temp("pick");
        let archive = dir.join("big.zip");
        zip(&archive, &[("logs/app.log", "app\n"), ("logs/sys.log", "sys\n"), ("other/x.log", "x\n")]);
        let first = pick(&dir, &archive, &["logs/app.log"]).unwrap();
        assert_eq!(first.paths, [dir.join("big/logs/app.log")]);
        assert_eq!(first.names, ["app.log"]);
        assert!(!dir.join("big/logs/sys.log").exists() && !dir.join("big/other").exists());
        std::fs::write(&first.paths[0], "mine\n").unwrap();
        let second = pick(&dir, &archive, &["logs/app.log", "logs/sys.log"]).unwrap();
        assert_eq!(second.paths, [dir.join("big/logs/app.log"), dir.join("big/logs/sys.log")]);
        assert!(second.reports[0].wrote);
        assert_eq!(read(&second.paths[0]), "mine\n");
        assert!(!dir.join("big (2)").exists() && !dir.join("big/other").exists());
        // All of it afterwards: the third entry joins the others.
        let all = open(&dir, &[&archive]).unwrap();
        assert_eq!(all.paths.len(), 3);
        assert_eq!(read(&all.paths[0]), "mine\n");
        assert!(dir.join("big/other/x.log").is_file() && !dir.join("big (2)").exists());
        assert!(!open(&dir, &[&archive]).unwrap().reports[0].wrote);
        // An entry the Archive does not hold, and the names given.
        let err = pick(&dir, &archive, &["logs/none.log"]).unwrap_err();
        assert!(err.contains("logs/none.log"), "{err}");
        let named = unpack_entries_in(&dir.join("config"), &dir.join("cache"), &archive, &["logs/sys.log".to_string()], &["mine".to_string()], &Progress::new()).unwrap();
        assert_eq!(named.names, ["mine"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_old_archive_entry_unpacks_beside_its_archive() {
        let dir = temp("entry");
        let (config, cache) = (dir.join("config"), dir.join("cache"));
        let archive = dir.join("logs.tar.gz");
        tar_gz(&archive, &[tar_entry("a.log", b'0', b"one\n"), tar_entry("b.log", b'0', b"two\n")]);
        let got = unpack_entry_in(&config, &cache, &archive, "b.log").unwrap();
        assert_eq!(got, dir.join("logs/b.log"));
        assert!(!dir.join("logs/a.log").exists());
        assert_eq!(unpack_entry_in(&config, &cache, &archive, "b.log"), Some(got));
        assert_eq!(unpack_entry_in(&config, &cache, &archive, "none.log"), None);
        std::fs::remove_file(&archive).unwrap();
        assert_eq!(unpack_entry_in(&config, &cache, &archive, "a.log"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_archive_fails_and_leaves_nothing_unpacked() {
        let dir = temp("damaged");
        let gz_path = dir.join("app.log.gz");
        gz(&gz_path, "2026-12-08 10:00:00 INFO a\n");
        let whole = std::fs::read(&gz_path).unwrap();
        std::fs::write(&gz_path, &whole[..whole.len() - 12]).unwrap();
        let err = open(&dir, &[&gz_path]).unwrap_err();
        assert!(err.contains("app.log.gz") && err.contains("damaged archive"), "{err}");
        assert!(!dir.join("app.log").exists());

        // Cut in its second entry: the first, whole, is not left either.
        let tgz = dir.join("logs.tar.gz");
        tar_gz(&tgz, &[tar_entry("a.log", b'0', b"one\n"), tar_entry("b.log", b'0', &[b'x'; 2000])]);
        let whole = std::fs::read(&tgz).unwrap();
        std::fs::write(&tgz, &whole[..1600]).unwrap();
        let err = open(&dir, &[&tgz]).unwrap_err();
        assert!(err.contains("logs.tar.gz") && err.contains("damaged archive"), "{err}");
        assert!(!dir.join("logs").exists());
        // Nothing of it is remembered, so a mended Archive is unpacked in the same place.
        assert!(read_ledger(&dir.join("config")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_archive_with_no_files_inside_says_so() {
        let dir = temp("empty");
        let tgz = dir.join("empty.tar.gz");
        tar_gz(&tgz, &[tar_entry("logs/", b'5', b"")]);
        assert_eq!(kind(&tgz), Some(ArchiveKind::TarGz));
        let err = open(&dir, &[&tgz]).unwrap_err();
        assert!(err.ends_with("empty.tar.gz: no files inside"), "{err}");
        assert!(!dir.join("empty").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_ledger_keeps_odd_names_and_drops_archives_that_are_gone() {
        let dir = temp("ledger");
        let config = dir.join("config");
        let kept = dir.join("kept.zip");
        std::fs::write(&kept, "z").unwrap();
        let line = |archive: &Path, mtime: u128| Line {
            archive: archive.to_path_buf(),
            size: 1,
            mtime,
            complete: false,
            folder: dir.join("with\ttab"),
            entries: vec![("a\tb\nc\\d.log".to_string(), PathBuf::from("x/y.log")), ("e.log".to_string(), PathBuf::from("e (2).log"))],
        };
        let one = line(&kept, 7);
        assert_eq!(Line::parse(&one.text()), Some(one.clone()));
        record(&config, one.clone());
        record(&config, line(&dir.join("gone.zip"), 8));
        // The next one drops the line of the Archive that is not there.
        record(&config, line(&kept, 9));
        let lines = read_ledger(&config);
        assert_eq!(lines.iter().map(|l| (l.archive.clone(), l.mtime)).collect::<Vec<_>>(), [(kept, 9)]);
        // Lines that are not lines are skipped.
        std::fs::write(config.join(LEDGER), "junk\n\n1\t2\n").unwrap();
        assert!(read_ledger(&config).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_space_name_is_the_archive_without_its_suffix() {
        let dir = temp("name");
        let tgz = dir.join("logs.tar.gz");
        tar_gz(&tgz, &[tar_entry("a.log", b'0', b"one\n")]);
        assert_eq!(space_name(&tgz), "logs");
        let z = dir.join("bundle.zip");
        zip(&z, &[("a.log", "a\n")]);
        assert_eq!(space_name(&z), "bundle");
        let g = dir.join("app.log.1.gz");
        gz(&g, "a\n");
        assert_eq!(space_name(&g), "app.log.1");
        // An Archive that is gone is named the same way.
        assert_eq!(space_name(&dir.join("old.tgz")), "old");
        assert_eq!(space_name(&dir.join("old.zip")), "old");
        assert_eq!(space_name(&dir.join("data")), "data");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_shows_the_archive_being_unpacked_and_is_idle_after() {
        let progress = Progress::new();
        assert_eq!(progress.snapshot(), None);
        let dir = temp("progress");
        let archive = dir.join("a.log.gz");
        gz(&archive, "x\n");
        {
            let _active = progress.begin(&archive);
            let (name, percent) = progress.snapshot().unwrap();
            assert_eq!((name.as_str(), percent), ("a.log.gz", 0));
            progress.unpacking.read.store(1 << 40, Ordering::Relaxed);
            assert_eq!(progress.snapshot().unwrap().1, 100);
        }
        assert_eq!(progress.snapshot(), None);
        let opened = expand_in(&dir.join("config"), &dir.join("cache"), &[archive], &[], &progress).unwrap();
        assert_eq!(opened.paths.len(), 1);
        assert_eq!(progress.snapshot(), None);
        assert!(progress.had_archive());
        let done = progress.begin_indexing(&opened.paths);
        assert_eq!(progress.bar_percent(), 55);
        done.store(std::fs::metadata(&opened.paths[0]).unwrap().len(), Ordering::Relaxed);
        assert_eq!(progress.bar_percent(), 100);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bar_percent_tracks_unpack_by_written_bytes_then_indexing() {
        let progress = Progress::new();
        let dir = temp("bar_percent");
        let archive = dir.join("bundle.zip");
        zip(&archive, &[("a.log", "hello\n"), ("b.log", "world!\n")]);
        {
            let _active = progress.begin(&archive);
            progress.unpacking.total_out.store(100, Ordering::Relaxed);
            progress.unpacking.written.store(50, Ordering::Relaxed);
            assert_eq!(progress.snapshot().unwrap().1, 50);
            assert_eq!(progress.bar_percent(), 27);
        }
        assert_eq!(progress.snapshot(), None);
        let file_path = dir.join("a.log");
        std::fs::write(&file_path, "1234567890").unwrap();
        let done = progress.begin_indexing(std::slice::from_ref(&file_path));
        done.store(5, Ordering::Relaxed);
        assert_eq!(progress.bar_percent(), 77);
        done.store(10, Ordering::Relaxed);
        assert_eq!(progress.bar_percent(), 100);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A gzip stream by hand (stored blocks): no compression crate needed here.
    fn flate2_like(path: &Path) -> GzWriter {
        GzWriter { path: path.to_path_buf(), buf: Vec::new() }
    }

    struct GzWriter {
        path: PathBuf,
        buf: Vec<u8>,
    }
    impl Write for GzWriter {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.buf.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl Drop for GzWriter {
        fn drop(&mut self) {
            let d = &self.buf;
            let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
            // One final stored block.
            out.push(1);
            let len = d.len() as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(d);
            out.extend_from_slice(&crc32(d).to_le_bytes());
            out.extend_from_slice(&(d.len() as u32).to_le_bytes());
            std::fs::write(&self.path, out).unwrap();
        }
    }
    fn crc32(d: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in d {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
            }
        }
        !c
    }
}
