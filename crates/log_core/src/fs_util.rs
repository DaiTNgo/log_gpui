//! Saving a file whole or not at all. The bytes go to a temporary file in
//! the same folder, are flushed to disk, and the temporary file is then
//! renamed over the real one: a crash, a failed write or a second process
//! writing at the same time never leaves a half-written file behind, only
//! the old one or the new one.

use std::io::{self, Write};
use std::path::Path;

/// What a temporary file's name ends with, so a folder's owner can tell one
/// left behind by a crash (`<name>.<random>.part`) from its own files.
pub const TEMP_SUFFIX: &str = ".part";

/// Whether `name` is a temporary file [`write_atomic`] left behind.
pub fn is_temp_name(name: &str) -> bool {
    name.ends_with(TEMP_SUFFIX)
}

/// Replace the file at `path` with `bytes`, whole. The folder must exist.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic_with(path, |out| out.write_all(bytes))
}

/// Replace the file at `path` with what `write` writes, whole. When `write`
/// or the save fails, the old file is left as it was and the temporary file
/// is removed. The folder must exist.
pub fn write_atomic_with<E: From<io::Error>>(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> Result<(), E>,
) -> Result<(), E> {
    write_whole(path, true, write)
}

/// Like [`write_atomic_with`], without flushing the bytes to disk before
/// the rename: for a copy that can be read again (a file read from a
/// Device). `path` still holds the old file or the whole new one, never a
/// part, and a failed write leaves nothing behind; only a power cut right
/// after the rename can leave the new file short.
pub fn write_whole_with<E: From<io::Error>>(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> Result<(), E>,
) -> Result<(), E> {
    write_whole(path, false, write)
}

fn write_whole<E: From<io::Error>>(
    path: &Path,
    sync: bool,
    write: impl FnOnce(&mut dyn Write) -> Result<(), E>,
) -> Result<(), E> {
    let dir = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // A random part in the name, so two writers never share a temporary file.
    let mut temp = tempfile::Builder::new()
        .prefix(&format!("{name}."))
        .suffix(TEMP_SUFFIX)
        .tempfile_in(dir)?;
    {
        let mut out = io::BufWriter::new(temp.as_file_mut());
        write(&mut out)?;
        out.flush()?;
    }
    if sync {
        temp.as_file().sync_all()?;
    }
    temp.persist(path).map_err(|e| E::from(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temps(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| is_temp_name(n))
            .collect()
    }

    #[test]
    fn replaces_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        write_atomic(&path, b"old").unwrap();
        write_atomic(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert!(temps(dir.path()).is_empty());
    }

    #[test]
    fn old_file_survives_a_write_that_fails_midway() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(&path, b"old and whole").unwrap();
        let failed = write_atomic_with(&path, |out| {
            out.write_all(b"half of the new")?;
            Err(io::Error::other("cut off"))
        });
        assert!(failed.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old and whole");
        assert!(temps(dir.path()).is_empty(), "the temporary file is removed");
    }

    #[test]
    fn without_a_sync_the_path_never_holds_a_part_either() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");
        // No file yet: none while it is written, none when the write fails.
        let failed = write_whole_with(&path, |out| {
            out.write_all(b"half")?;
            out.flush()?;
            assert!(!path.exists(), "nothing at the path while it is written");
            Err(io::Error::other("connection lost"))
        });
        assert!(failed.is_err() && !path.exists());
        assert!(temps(dir.path()).is_empty(), "the temporary file is removed");
        // Whole: there. Over it, a write that fails leaves it as it was.
        write_whole_with(&path, |out| out.write_all(b"old and whole")).unwrap();
        let failed = write_whole_with(&path, |out| {
            out.write_all(b"half of the new")?;
            out.flush()?;
            assert_eq!(std::fs::read(&path).unwrap(), b"old and whole");
            Err(io::Error::other("connection lost"))
        });
        assert!(failed.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old and whole");
        write_whole_with(&path, |out| out.write_all(b"new")).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert!(temps(dir.path()).is_empty());
    }

    #[test]
    fn concurrent_writers_do_not_share_a_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let barrier = std::sync::Barrier::new(8);
        let names = std::sync::Mutex::new(std::collections::HashSet::new());
        std::thread::scope(|s| {
            for i in 0..8u8 {
                let (path, barrier, names, dir) = (&path, &barrier, &names, dir.path());
                s.spawn(move || {
                    write_atomic_with(path, |out| {
                        // Every writer's temporary file exists at once here.
                        barrier.wait();
                        names.lock().unwrap().extend(temps(dir));
                        barrier.wait();
                        out.write_all(&[b'a' + i; 1000])
                    })
                    .unwrap();
                });
            }
        });
        assert_eq!(names.lock().unwrap().len(), 8, "eight writers, eight temporary files");
        let saved = std::fs::read(&path).unwrap();
        assert_eq!(saved.len(), 1000);
        assert!(saved.iter().all(|&b| b == saved[0]), "one writer's bytes, whole");
        assert!(temps(dir.path()).is_empty());
    }
}
