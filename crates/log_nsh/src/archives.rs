//! Archives on this Mac (`.gz`, `.zip`, `.tar`, `.tar.gz`, `.zst`, `.xz`,
//! `.bz2`): opening one opens every log inside it. Each entry is unpacked
//! once into the archive cache under the config folder (`log_core`'s
//! `archive_cache`) and read from there like a file; the Archive itself is
//! never changed. The cache file remembers which Archive and entry it is,
//! for "Extract this file…" and "Reveal in Finder" (the Archive).

use log_core::archive::{self, ArchiveKind};
use log_core::archive_cache;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The most one entry may unpack to.
const ENTRY_LIMIT: u64 = 8 << 30;

/// An entry unpacked: the Archive it came from and its name inside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub archive: PathBuf,
    pub entry: String,
}

static ORIGINS: Mutex<Option<HashMap<PathBuf, Origin>>> = Mutex::new(None);

pub fn cache_root() -> PathBuf {
    archive_cache::root_in(&crate::picker::config_dir())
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
        return Some(p);
    }
    let k = kind(archive)?;
    let got = archive_cache::unpack(root, archive, k, &[entry], ENTRY_LIMIT).ok()?;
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
        let entries = archive_cache::unpack_all(root, p, k, ENTRY_LIMIT).map_err(|e| format!("{}: {e}", p.display()))?;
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
    let got = archive_cache::unpack(&root, path, k, &want, ENTRY_LIMIT).map_err(|e| format!("{}: {e}", path.display()))?;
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
