//! Saving a file whole or not at all. The bytes go to a temporary file in
//! the same folder, are flushed to disk, and the temporary file is then
//! renamed over the real one: a crash, a failed write or a second process
//! writing at the same time never leaves a half-written file behind, only
//! the old one or the new one.
//!
//! Also where the OS keeps the user's things: the home folder, the user's
//! name and the app's data folder.

use std::collections::HashSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What a temporary file's name ends with, so a folder's owner can tell one
/// left behind by a crash (`<name>.<random>.part`) from its own files.
pub(crate) const TEMP_SUFFIX: &str = ".part";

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
pub(crate) fn write_atomic_with<E: From<io::Error>>(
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

/// Clear a folder the app owns of what it no longer uses: every file below
/// `root` that is not in `keep` and was last written before `before` goes,
/// then the folders left empty (never `root`). A file written since
/// `before` stays, so what is being written while this runs is not taken.
/// Only what is found below `root` is removed: a path in `keep` is compared,
/// never followed, and a link is removed, not what it points to. How many
/// files went.
pub fn remove_unkept(root: &Path, keep: &HashSet<PathBuf>, before: SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(root) else { return 0 };
    let mut removed = 0;
    for path in entries.flatten().map(|e| e.path()) {
        // Not followed: a link to a folder is a file here.
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        let old = meta.modified().is_ok_and(|at| at < before);
        if meta.is_dir() {
            removed += remove_unkept(&path, keep, before);
            if old {
                // Only an empty folder goes.
                let _ = std::fs::remove_dir(&path);
            }
        } else if old && !keep.contains(&path) && (std::fs::remove_file(&path).is_ok() || std::fs::remove_dir(&path).is_ok()) {
            removed += 1;
        }
    }
    removed
}

/// The user's home directory: `$HOME`, or `%USERPROFILE%` on Windows.
pub fn home_dir() -> Option<std::path::PathBuf> {
    home_dir_from(&|key| std::env::var_os(key), cfg!(windows))
}

/// The local user name: `$USER`, or `%USERNAME%` on Windows.
pub fn user_name() -> Option<String> {
    user_name_from(&|key| std::env::var_os(key), cfg!(windows))
}

fn home_dir_from(get: &dyn Fn(&str) -> Option<std::ffi::OsString>, windows: bool) -> Option<std::path::PathBuf> {
    get("HOME")
        .or_else(|| if windows { get("USERPROFILE") } else { None })
        .map(std::path::PathBuf::from)
}

fn user_name_from(get: &dyn Fn(&str) -> Option<std::ffi::OsString>, windows: bool) -> Option<String> {
    get("USER")
        .or_else(|| if windows { get("USERNAME") } else { None })
        .map(|name| name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
        move |key| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| std::ffi::OsString::from(v))
    }

    #[test]
    fn windows_home_and_user_come_from_userprofile_and_username() {
        let env = lookup(&[("USERPROFILE", r"C:\Users\me"), ("USERNAME", "me")]);
        assert_eq!(home_dir_from(&env, true), Some(std::path::PathBuf::from(r"C:\Users\me")));
        assert_eq!(user_name_from(&env, true), Some("me".to_string()));
    }

    #[test]
    fn unix_home_and_user_ignore_windows_variables_and_prefer_home_user() {
        let windows_only = lookup(&[("USERPROFILE", r"C:\Users\me"), ("USERNAME", "me")]);
        assert_eq!(home_dir_from(&windows_only, false), None);
        assert_eq!(user_name_from(&windows_only, false), None);
        let both = lookup(&[("HOME", "/home/me"), ("USER", "me"), ("USERPROFILE", "x"), ("USERNAME", "y")]);
        assert_eq!(home_dir_from(&both, true), Some(std::path::PathBuf::from("/home/me")));
        assert_eq!(user_name_from(&both, true), Some("me".to_string()));
    }

    fn later() -> SystemTime {
        SystemTime::now() + std::time::Duration::from_secs(60)
    }

    #[test]
    fn what_is_not_kept_goes_with_the_folders_it_leaves_empty() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("own");
        let kept = root.join("a/b/kept.log");
        let gone = root.join("a/c/gone.log");
        let part = root.join("a/b/kept.log.x1.part");
        for f in [&kept, &gone, &part] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        }
        let keep = HashSet::from([kept.clone()]);
        assert_eq!(remove_unkept(&root, &keep, later()), 2);
        assert!(kept.exists() && !gone.exists() && !part.exists());
        assert!(!root.join("a/c").exists(), "an empty folder goes");
        assert_eq!(remove_unkept(&root, &HashSet::new(), later()), 1);
        assert!(root.exists() && !root.join("a").exists(), "the folder itself stays");
    }

    #[test]
    fn a_file_written_since_stays() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("own");
        let new = root.join("a/new.log.x1.part");
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&new, "x").unwrap();
        let earlier = SystemTime::now() - std::time::Duration::from_secs(60);
        assert_eq!(remove_unkept(&root, &HashSet::new(), earlier), 0);
        assert!(new.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_folder_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("own");
        let outside = dir.path().join("mine");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("mine.log"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        assert_eq!(remove_unkept(&root, &HashSet::new(), later()), 1);
        assert!(outside.join("mine.log").exists() && !root.join("link").exists());
    }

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
