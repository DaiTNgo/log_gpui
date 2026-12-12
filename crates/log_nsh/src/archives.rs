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
        let entries = archive::list(p, k).map_err(|e| format!("{}: {e}", p.display()))?;
        if entries.is_empty() {
            return Err(format!("{}: no files inside", p.display()));
        }
        let wanted: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        let got = archive_cache::unpack(root, p, k, &wanted, ENTRY_LIMIT).map_err(|e| format!("{}: {e}", p.display()))?;
        let arch_name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for e in &entries {
            let Some(Ok(path)) = got.get(&e.name) else { continue };
            let short = e.name.rsplit('/').next().unwrap_or(&e.name).to_string();
            let name = if entries.len() > 1 { format!("{arch_name}/{short}") } else { names.get(i).cloned().unwrap_or(short) };
            ORIGINS.lock().unwrap().get_or_insert_with(HashMap::new).insert(path.clone(), Origin { archive: p.clone(), entry: e.name.clone() });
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
