//! Archives on this Mac (`.gz`, `.zip`, `.tar`, `.tar.gz`, `.zst`, `.xz`,
//! `.bz2`): opening one opens every log inside it. Each entry is unpacked
//! once into the archive cache under the config folder (`log_core`'s
//! `archive_cache`) and read from there like a file; the Archive itself is
//! never changed. The cache file remembers which Archive and entry it is,
//! for "Extract this file…" and "Reveal in Finder" (the Archive).

use log_core::archive::{self, ArchiveKind};
use log_core::archive_cache;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// The most one entry may unpack to.
const ENTRY_LIMIT: u64 = 8 << 30;

/// An entry unpacked: the Archive it came from and its name inside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub archive: PathBuf,
    pub entry: String,
}

static ORIGINS: Mutex<Option<HashMap<PathBuf, Origin>>> = Mutex::new(None);

/// The setting of the Archive Cache Limit, in GB (0: no limit).
pub const LIMIT_KEY: &str = "archiveCache";

/// The most the archive cache may hold, in bytes: the Archive Cache Limit
/// of Settings, kept here for the threads that unpack.
static CACHE_LIMIT: AtomicU64 = AtomicU64::new(u64::MAX);

/// The unpacked entries the open Log Spaces read: they never leave the cache.
static READ: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// The Archive Cache Limit is `gb` GB now (0: no limit).
pub fn set_cache_limit_gb(gb: u64) {
    CACHE_LIMIT.store(if gb == 0 { u64::MAX } else { gb.saturating_mul(1 << 30) }, Ordering::Release);
}

/// Keeps what the unpacking threads know in step with the window: the
/// Archive Cache Limit, and the Archive Entries the open Log Spaces read
/// (the Log Spaces read now; a Dormant one's entries may leave the cache,
/// and are unpacked again when it is opened). Called once, by the root
/// component.
pub fn install(w: crate::state::Ws) {
    use nsh_core::prelude::*;
    effect(move || set_cache_limit_gb(w.set.prefs.with(|p| p.number(LIMIT_KEY))));
    effect(move || {
        let read: HashSet<PathBuf> = w.spaces.with(|v| v.iter().filter(|e| e.loaded.is_some()).flat_map(|e| e.sources.iter()).filter_map(read_path).collect());
        *READ.lock().unwrap() = Some(read);
    });
}

/// The file in the archive cache `source` is read from, if it is one.
fn read_path(source: &crate::saved::SourceSpec) -> Option<PathBuf> {
    match source {
        crate::saved::SourceSpec::ArchiveEntry { archive, inner } => unpacked(archive, inner),
        // An unpacked entry opened as a plain file.
        crate::saved::SourceSpec::Local(p) => p.starts_with(cache_root()).then(|| p.clone()),
        _ => None,
    }
}

/// Unpacks `wanted` of `archive` into the cache `root` within the disk and
/// the Archive Cache Limit: entries that will not fit in the free space
/// are refused (`declared`: the sizes known from the Archive's list), and
/// past the limit the entries used longest ago that no open Log Space
/// reads go, never this Archive's. Each entry given back counts as used now.
fn unpack_kept(root: &Path, archive: &Path, kind: ArchiveKind, wanted: &[&str], declared: &HashMap<String, u64>) -> Result<HashMap<String, Result<PathBuf, archive::ArchiveError>>, archive::ArchiveError> {
    unpack_kept_under(root, archive, kind, wanted, declared, CACHE_LIMIT.load(Ordering::Acquire))
}

fn unpack_kept_under(root: &Path, archive: &Path, kind: ArchiveKind, wanted: &[&str], declared: &HashMap<String, u64>, limit: u64) -> Result<HashMap<String, Result<PathBuf, archive::ArchiveError>>, archive::ArchiveError> {
    let dir = archive_cache::dir_of(root, archive).map_err(archive::ArchiveError::from)?;
    let read = READ.lock().unwrap().clone().unwrap_or_default();
    let keep = |p: &Path| p.starts_with(&dir) || read.contains(p);
    // Room first for what is known to come, so the disk is not filled
    // before the old entries go; then once more with what really came.
    let coming: u64 = wanted.iter().filter(|e| !archive_cache::entry_path(&dir, e).is_file()).filter_map(|e| declared.get(*e)).sum();
    archive_cache::make_room(root, limit, coming, &keep);
    let got = archive_cache::unpack_within(root, archive, kind, wanted, ENTRY_LIMIT, &archive_cache::Unpacking::default(), &archive_cache::Room::for_sizes(declared))?;
    for path in got.values().flatten() {
        archive_cache::touch(path);
    }
    archive_cache::make_room(root, limit, 0, &keep);
    Ok(got)
}

/// Unpacks every entry of `archive` into the cache `root`, listing and
/// unpacking in one pass, within the disk and the Archive Cache Limit as
/// [`unpack_kept`] does. The sizes are known first only where reading them
/// decodes nothing (a zip, a plain tar); a compressed Archive is checked
/// entry by entry as it is written.
fn unpack_all_kept(root: &Path, archive: &Path, kind: ArchiveKind) -> Result<Vec<(String, Result<PathBuf, archive::ArchiveError>)>, archive::ArchiveError> {
    unpack_all_kept_under(root, archive, kind, CACHE_LIMIT.load(Ordering::Acquire))
}

fn unpack_all_kept_under(root: &Path, archive: &Path, kind: ArchiveKind, limit: u64) -> Result<Vec<(String, Result<PathBuf, archive::ArchiveError>)>, archive::ArchiveError> {
    let dir = archive_cache::dir_of(root, archive).map_err(archive::ArchiveError::from)?;
    let read = READ.lock().unwrap().clone().unwrap_or_default();
    let keep = |p: &Path| p.starts_with(&dir) || read.contains(p);
    let declared: HashMap<String, u64> = match kind {
        ArchiveKind::Zip | ArchiveKind::Tar => archive::list(archive, kind)?.into_iter().map(|e| (e.name, e.size)).collect(),
        _ => HashMap::new(),
    };
    let coming: u64 = declared.iter().filter(|(e, _)| !archive_cache::entry_path(&dir, e).is_file()).map(|(_, size)| *size).sum();
    archive_cache::make_room(root, limit, coming, &keep);
    let got = archive_cache::unpack_all_within(root, archive, kind, ENTRY_LIMIT, &archive_cache::Unpacking::default(), &archive_cache::Room::for_sizes(&declared))?;
    for (_, path) in &got {
        if let Ok(path) = path {
            archive_cache::touch(path);
        }
    }
    archive_cache::make_room(root, limit, 0, &keep);
    Ok(got)
}

/// The disk space the archive cache takes now. Blocking.
pub fn cache_size() -> u64 {
    archive_cache::size(&cache_root())
}

pub fn cache_root() -> PathBuf {
    archive_cache::root_in(&crate::picker::cache_dir())
}

/// The Archive and entry a file of a Log Space was unpacked from.
pub fn origin(path: &Path) -> Option<Origin> {
    ORIGINS.lock().unwrap().as_ref().and_then(|m| m.get(path).cloned())
}

/// Where the entry `entry` of `archive` was unpacked in this run, if it was.
pub fn unpacked(archive: &Path, entry: &str) -> Option<PathBuf> {
    ORIGINS.lock().unwrap().as_ref().and_then(|m| m.iter().find(|(_, o)| o.archive == archive && o.entry == entry).map(|(p, _)| p.clone()))
}

/// The unpacked file of the entry `entry` of `archive`, unpacked again into
/// the archive cache when it is not there (the cache was cleared, or it was
/// unpacked in an earlier run). None when the Archive is gone or no longer
/// holds the entry. Blocking.
pub fn reopen(archive: &Path, entry: &str) -> Option<PathBuf> {
    reopen_in(&cache_root(), archive, entry)
}

fn reopen_in(root: &Path, archive: &Path, entry: &str) -> Option<PathBuf> {
    if let Some(p) = unpacked(archive, entry).filter(|p| p.is_file()) {
        // Used now: it goes last when the cache makes room.
        archive_cache::touch(&p);
        return Some(p);
    }
    let k = kind(archive)?;
    let got = unpack_kept(root, archive, k, &[entry], &HashMap::new()).ok()?;
    let path = got.get(entry)?.as_ref().ok()?.clone();
    ORIGINS.lock().unwrap().get_or_insert_with(HashMap::new).insert(path.clone(), Origin { archive: archive.to_path_buf(), entry: entry.to_string() });
    Some(path)
}

/// The unpacked file `path` was deleted (its Log Space removed): it is no Archive Entry now.
pub fn forget(path: &Path) {
    if let Some(m) = ORIGINS.lock().unwrap().as_mut() {
        m.remove(path);
    }
}

pub fn kind(path: &Path) -> Option<ArchiveKind> {
    if !path.is_file() {
        return None;
    }
    archive::detect(path)
}

/// `paths` with each Archive replaced by its entries (unpacked), and their
/// names: `names` for the files given one, the entry's name (with the
/// Archive's name in front when it holds several) for entries. Blocking.
pub fn expand(paths: &[PathBuf], names: &[String]) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    expand_in(&cache_root(), paths, names)
}

fn expand_in(root: &Path, paths: &[PathBuf], names: &[String]) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let mut out = Vec::new();
    let mut out_names = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        let Some(k) = kind(p) else {
            out.push(p.clone());
            if let Some(n) = names.get(i) {
                out_names.push(n.clone());
            } else {
                let taken = out_names.clone();
                out_names.push(crate::space::file_names(std::slice::from_ref(p), &taken).remove(0));
            }
            continue;
        };
        // Listed and unpacked in the same pass: the Archive is decoded once.
        let entries = unpack_all_kept(root, p, k).map_err(|e| format!("{}: {e}", p.display()))?;
        if entries.is_empty() {
            return Err(format!("{}: no files inside", p.display()));
        }
        let arch_name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for (entry, unpacked) in &entries {
            let Ok(path) = unpacked else { continue };
            let short = entry.rsplit('/').next().unwrap_or(entry).to_string();
            let name = if entries.len() > 1 { format!("{arch_name}/{short}") } else { names.get(i).cloned().unwrap_or(short) };
            ORIGINS.lock().unwrap().get_or_insert_with(HashMap::new).insert(path.clone(), Origin { archive: p.clone(), entry: entry.clone() });
            out.push(path.clone());
            out_names.push(name);
        }
    }
    Ok((out, out_names))
}

/// The files inside the Archive `path` and their sizes, for the Open
/// picker to tick one by one. Blocking.
pub fn entries(path: &Path) -> Result<Vec<(String, u64)>, String> {
    let k = kind(path).ok_or_else(|| "not an archive".to_string())?;
    let v = archive::list(path, k).map_err(|e| e.to_string())?;
    Ok(v.into_iter().map(|e| (e.name, e.size)).collect())
}

/// Unpacks the entries `wanted` of the Archive `path` only, and names each
/// as `<archive>/<entry>` (its entry's name alone when `names` gives one).
/// Blocking.
pub fn unpack_entries(path: &Path, wanted: &[String], names: &[String]) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let root = cache_root();
    let k = kind(path).ok_or_else(|| format!("{}: not an archive", path.display()))?;
    let want: Vec<&str> = wanted.iter().map(String::as_str).collect();
    let got = unpack_kept(&root, path, k, &want, &HashMap::new()).map_err(|e| format!("{}: {e}", path.display()))?;
    let arch_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (mut out, mut out_names) = (Vec::new(), Vec::new());
    for (i, e) in wanted.iter().enumerate() {
        let p = match got.get(e) {
            Some(Ok(p)) => p.clone(),
            Some(Err(err)) => return Err(format!("{e}: {err}")),
            None => return Err(format!("{e}: not in {arch_name}")),
        };
        let short = e.rsplit('/').next().unwrap_or(e).to_string();
        ORIGINS.lock().unwrap().get_or_insert_with(HashMap::new).insert(p.clone(), Origin { archive: path.to_path_buf(), entry: e.clone() });
        out.push(p);
        out_names.push(names.get(i).filter(|n| !n.trim().is_empty()).cloned().unwrap_or(short));
    }
    Ok((out, out_names))
}

/// Extract this file…: copies the unpacked entry to `to`.
pub fn extract(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::copy(from, to).map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_gz_opens_as_its_entry() {
        let dir = std::env::temp_dir().join(format!("log_nsh_arch_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let gz = dir.join("app.log.gz");
        let mut enc = flate2_like(&gz);
        enc.write_all(b"2026-12-08 10:00:00 INFO a\n").unwrap();
        drop(enc);
        let (paths, names) = expand_in(&dir.join("cache"), &[gz.clone()], &[]).unwrap();
        assert_eq!(names, vec!["app.log".to_string()]);
        assert_eq!(std::fs::read_to_string(&paths[0]).unwrap(), "2026-12-08 10:00:00 INFO a\n");
        assert_eq!(origin(&paths[0]).map(|o| o.archive), Some(gz));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_entry_gone_from_the_cache_is_unpacked_again() {
        let dir = std::env::temp_dir().join(format!("log_nsh_arch_again_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let gz = dir.join("a.log.gz");
        let mut enc = flate2_like(&gz);
        enc.write_all(b"2026-12-08 10:00:00 INFO a\n").unwrap();
        drop(enc);
        let cache = dir.join("cache");
        let (paths, _) = expand_in(&cache, &[gz.clone()], &[]).unwrap();
        let entry = origin(&paths[0]).unwrap().entry;
        std::fs::remove_dir_all(&cache).unwrap();
        let again = reopen_in(&cache, &gz, &entry).expect("unpacked again");
        assert_eq!(std::fs::read_to_string(&again).unwrap(), "2026-12-08 10:00:00 INFO a\n");
        // The Archive gone too: nothing to read.
        std::fs::remove_dir_all(&cache).unwrap();
        std::fs::remove_file(&gz).unwrap();
        assert_eq!(reopen_in(&cache, &gz, &entry), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("log_nsh_arch_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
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

    // disk-writes 06: one pass lists and unpacks; what the Log Space gets is as before.

    #[test]
    fn a_tar_gz_opens_as_its_entries_named_after_it() {
        let dir = temp("targz");
        let tgz = dir.join("logs.tar.gz");
        tar_gz(&tgz, &[tar_entry("var/", b'5', b""), tar_entry("var/a.log", b'0', b"one\n"), tar_entry("__MACOSX/._a.log", b'0', b"fork"), tar_entry("var/b.log", b'0', b"two\n")]);
        assert_eq!(kind(&tgz), Some(ArchiveKind::TarGz));
        let plain = dir.join("plain.log");
        std::fs::write(&plain, "x\n").unwrap();
        let (paths, names) = expand_in(&dir.join("cache"), &[plain.clone(), tgz.clone()], &["given".to_string()]).unwrap();
        assert_eq!(names, ["given", "logs.tar.gz/a.log", "logs.tar.gz/b.log"]);
        assert_eq!(paths[0], plain);
        assert_eq!(std::fs::read_to_string(&paths[1]).unwrap(), "one\n");
        assert_eq!(std::fs::read_to_string(&paths[2]).unwrap(), "two\n");
        assert_eq!(origin(&paths[2]), Some(Origin { archive: tgz.clone(), entry: "var/b.log".to_string() }));
        // The names and sizes the Open picker lists are the same entries.
        assert_eq!(entries(&tgz).unwrap(), [("var/a.log".to_string(), 4), ("var/b.log".to_string(), 4)]);
        // A lone entry takes the name given, or its own.
        let one = dir.join("one.tgz");
        tar_gz(&one, &[tar_entry("var/a.log", b'0', b"one\n")]);
        assert_eq!(expand_in(&dir.join("cache"), &[one.clone()], &[]).unwrap().1, ["a.log"]);
        assert_eq!(expand_in(&dir.join("cache"), &[one], &["mine".to_string()]).unwrap().1, ["mine"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_archive_fails_and_leaves_nothing_unpacked() {
        let dir = temp("damaged");
        let cache = dir.join("cache");
        let gz = dir.join("app.log.gz");
        let mut enc = flate2_like(&gz);
        enc.write_all(b"2026-12-08 10:00:00 INFO a\n").unwrap();
        drop(enc);
        let whole = std::fs::read(&gz).unwrap();
        std::fs::write(&gz, &whole[..whole.len() - 12]).unwrap();
        let err = expand_in(&cache, &[gz.clone()], &[]).unwrap_err();
        assert!(err.contains("app.log.gz") && err.contains("damaged archive"), "{err}");

        // Cut in its second entry: the first, whole, is not left either.
        let tgz = dir.join("logs.tar.gz");
        tar_gz(&tgz, &[tar_entry("a.log", b'0', b"one\n"), tar_entry("b.log", b'0', &[b'x'; 2000])]);
        let whole = std::fs::read(&tgz).unwrap();
        std::fs::write(&tgz, &whole[..1600]).unwrap();
        let err = expand_in(&cache, &[tgz.clone()], &[]).unwrap_err();
        assert!(err.contains("logs.tar.gz") && err.contains("damaged archive"), "{err}");

        let left: Vec<_> = std::fs::read_dir(&cache).into_iter().flatten().flatten().flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten()).collect();
        assert!(left.is_empty(), "{left:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn gz(path: &Path, text: &str) {
        let mut enc = flate2_like(path);
        enc.write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn past_the_limit_the_oldest_unread_entry_goes_and_is_unpacked_again_when_opened() {
        let dir = std::env::temp_dir().join(format!("log_nsh_arch_limit_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("cache");
        let (old, mid, new) = (dir.join("old.log.gz"), dir.join("mid.log.gz"), dir.join("new.log.gz"));
        gz(&old, &"o".repeat(1000));
        gz(&mid, &"m".repeat(1000));
        gz(&new, &"n".repeat(1000));
        let none = HashMap::new();
        let open = |a: &Path, entry: &str, limit: u64| unpack_kept_under(&cache, a, ArchiveKind::Gz, &[entry], &none, limit).unwrap()[entry].as_ref().unwrap().clone();
        let old_at = open(&old, "old.log", u64::MAX);
        let mid_at = open(&mid, "mid.log", u64::MAX);
        let ago = |s: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(s);
        archive_cache::set_last_use(&old_at, ago(200));
        archive_cache::set_last_use(&mid_at, ago(100));
        // A third Archive under a limit two fit in: the one used longest ago
        // goes; the Archive just opened stays.
        let new_at = open(&new, "new.log", 2500);
        assert!(!old_at.exists() && mid_at.exists() && new_at.exists());
        // A limit not even the Archive opened fits in: it still stays.
        let new_at = open(&new, "new.log", 10);
        assert!(new_at.exists() && !mid_at.exists());
        // Its Log Space opened again: the entry dropped is unpacked again.
        ORIGINS.lock().unwrap().get_or_insert_with(HashMap::new).insert(old_at.clone(), Origin { archive: old.clone(), entry: "old.log".into() });
        let again = reopen_in(&cache, &old, "old.log").expect("unpacked again");
        assert_eq!(again, old_at);
        assert_eq!(std::fs::read_to_string(&again).unwrap(), "o".repeat(1000));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_archive_with_no_files_inside_says_so() {
        let dir = temp("empty");
        let tgz = dir.join("empty.tar.gz");
        tar_gz(&tgz, &[tar_entry("logs/", b'5', b"")]);
        assert_eq!(kind(&tgz), Some(ArchiveKind::TarGz));
        let err = expand_in(&dir.join("cache"), &[tgz], &[]).unwrap_err();
        assert!(err.ends_with("empty.tar.gz: no files inside"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_limit_setting_is_in_gb_and_zero_is_no_limit() {
        // (The one test that sets the limit: the others pass theirs.)
        set_cache_limit_gb(2);
        assert_eq!(CACHE_LIMIT.load(Ordering::Acquire), 2 << 30);
        set_cache_limit_gb(0);
        assert_eq!(CACHE_LIMIT.load(Ordering::Acquire), u64::MAX);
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
