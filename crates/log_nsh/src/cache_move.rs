//! What the app caches used to live in the config folder: the archive cache
//! and the Device copies. They are in the cache folder now
//! ([`crate::picker::cache_dir`]), which on Windows is not in the roaming
//! profile. At start the old folders are moved there, once (after it there
//! is no old folder), and the paths `spaces.json` kept follow. What could
//! not be moved (the two folders on different disks, a file held open) stays
//! where it is and is read from there.

use crate::saved::{SourceSpec, SpacesFile};
use std::path::{Path, PathBuf};

/// The folders that moved from the config folder to the cache folder.
const FOLDERS: [&str; 2] = ["archive-cache", crate::devices::COPIES_FOLDER];

/// Moves the old folders of this run's config folder to its cache folder.
pub fn move_old_folders() {
    move_old(&crate::picker::config_dir(), &crate::picker::cache_dir());
}

/// The paths `f` kept that were in the old folders, where they are now.
pub fn follow_saved(f: &mut SpacesFile) {
    follow_in(f, &crate::picker::config_dir(), &crate::picker::cache_dir());
}

/// Moves `archive-cache` and `device-copies` of `config` into `cache`.
/// Nothing in `cache` is written over: a file already there stays, and the
/// old one stays in `config`.
pub fn move_old(config: &Path, cache: &Path) {
    if config == cache {
        return;
    }
    for name in FOLDERS {
        let from = config.join(name);
        if is_dir(&from) {
            if let Err(e) = std::fs::create_dir_all(cache) {
                log::warn!("move cache folder failed: cache folder could not be made ({}): {}", cache.display(), log_core::fail::describe(&e));
            }
            merge(&from, &cache.join(name));
        }
    }
}

fn is_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

/// Moves `from` to `to` by renaming; into a folder already there, entry by
/// entry. A rename that fails leaves the entry where it is.
fn merge(from: &Path, to: &Path) {
    if std::fs::symlink_metadata(to).is_err() {
        if let Err(e) = std::fs::rename(from, to) {
            // A cache folder with many entries can fail on each of them.
            if log_core::fail::limited("move cache folder") {
                log::warn!("move cache folder failed: {} -> {}: {}; it stays where it is", from.display(), to.display(), log_core::fail::describe(&e));
            }
        }
        return;
    }
    if !(is_dir(from) && is_dir(to)) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(from) else { return };
    for e in entries.flatten() {
        merge(&e.path(), &to.join(e.file_name()));
    }
    // Only an empty folder goes.
    let _ = std::fs::remove_dir(from);
}

/// Where a file kept at `path` is now: one of an old folder of `config` is
/// in `cache`, unless it is still only at the old place (its move failed).
pub fn follow(path: &Path, config: &Path, cache: &Path) -> PathBuf {
    if config != cache {
        for name in FOLDERS {
            if let Ok(rest) = path.strip_prefix(config.join(name)) {
                let new = cache.join(name).join(rest);
                if path.exists() && !new.exists() {
                    break;
                }
                return new;
            }
        }
    }
    path.to_path_buf()
}

/// [`follow`] for every path `f` keeps: the files of its Log Spaces and of
/// their Bookmarks.
pub fn follow_in(f: &mut SpacesFile, config: &Path, cache: &Path) {
    if config == cache {
        return;
    }
    for e in &mut f.spaces {
        for s in &mut e.sources {
            if let SourceSpec::Local(p) | SourceSpec::RemoteCopy { data_path: p, .. } = s {
                *p = follow(p, config, cache);
            }
        }
        for p in e.bookmarks.iter_mut().flat_map(|b| b.paths.iter_mut()) {
            *p = follow(p, config, cache);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("log_nsh_cache_move_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    fn put(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn the_old_folders_move_to_the_cache_folder_and_the_small_files_stay() {
        let root = root("move");
        let (config, cache) = (root.join("roaming"), root.join("local"));
        put(&config.join("device-copies/web1/app/a.log"), "a");
        put(&config.join("archive-cache/x.zip-1/in/b.log"), "b");
        put(&config.join("spaces.json"), "{}");
        put(&config.join("settings.tsv"), "s");
        move_old(&config, &cache);
        assert_eq!(std::fs::read_to_string(cache.join("device-copies/web1/app/a.log")).unwrap(), "a");
        assert_eq!(std::fs::read_to_string(cache.join("archive-cache/x.zip-1/in/b.log")).unwrap(), "b");
        assert!(!config.join("device-copies").exists() && !config.join("archive-cache").exists());
        assert!(config.join("spaces.json").exists() && config.join("settings.tsv").exists());
        assert!(!cache.join("spaces.json").exists() && !cache.join("settings.tsv").exists());
        // Again: nothing to do, nothing lost.
        move_old(&config, &cache);
        assert!(cache.join("device-copies/web1/app/a.log").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn one_folder_for_both_moves_nothing() {
        let root = root("same");
        put(&root.join("device-copies/web1/a.log"), "a");
        move_old(&root, &root);
        assert!(root.join("device-copies/web1/a.log").exists());
        assert_eq!(follow(&root.join("device-copies/web1/a.log"), &root, &root), root.join("device-copies/web1/a.log"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_move_into_a_folder_already_there_writes_over_nothing() {
        let root = root("merge");
        let (config, cache) = (root.join("roaming"), root.join("local"));
        put(&config.join("device-copies/web1/old.log"), "old");
        put(&config.join("device-copies/web1/both.log"), "from before");
        put(&config.join("device-copies/web2/c.log"), "c");
        put(&cache.join("device-copies/web1/both.log"), "newer");
        move_old(&config, &cache);
        assert_eq!(std::fs::read_to_string(cache.join("device-copies/web1/old.log")).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(cache.join("device-copies/web2/c.log")).unwrap(), "c");
        assert_eq!(std::fs::read_to_string(cache.join("device-copies/web1/both.log")).unwrap(), "newer");
        // The one not moved stays where it was; the folders emptied are gone.
        assert_eq!(std::fs::read_to_string(config.join("device-copies/web1/both.log")).unwrap(), "from before");
        assert!(!config.join("device-copies/web2").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_saved_path_follows_the_move_and_one_not_moved_is_read_where_it_is() {
        let root = root("follow");
        let (config, cache) = (root.join("roaming"), root.join("local"));
        let moved = config.join("device-copies/web1/app/a.log");
        let stuck = config.join("device-copies/web1/app/stuck.log");
        let gone = config.join("archive-cache/x.zip-1/b.log");
        put(&cache.join("device-copies/web1/app/a.log"), "a");
        put(&stuck, "s");
        assert_eq!(follow(&moved, &config, &cache), cache.join("device-copies/web1/app/a.log"));
        assert_eq!(follow(&stuck, &config, &cache), stuck, "its move failed: read from the old place");
        // At neither place: where it would be made again.
        assert_eq!(follow(&gone, &config, &cache), cache.join("archive-cache/x.zip-1/b.log"));
        // Not the app's: as it is.
        assert_eq!(follow(&config.join("spaces.json"), &config, &cache), config.join("spaces.json"));
        assert_eq!(follow(Path::new("/var/log/a.log"), &config, &cache), PathBuf::from("/var/log/a.log"));

        let json = serde_json::json!({
            "version": 1,
            "spaces": [{
                "id": 1, "name": "a.log", "kind": "Static",
                "sources": [
                    { "RemoteCopy": { "device": "web1", "path": "/app/a.log", "data_path": moved } },
                    { "RemoteCopy": { "device": "web1", "path": "/app/stuck.log", "data_path": stuck } },
                    { "Local": "/var/log/a.log" }
                ],
                "bookmarks": [{ "list": 0, "note": "n", "paths": [moved, gone], "lines": [[0, 1]] }]
            }],
            "tabs": []
        });
        let mut f = SpacesFile::from_json(&json.to_string()).unwrap();
        follow_in(&mut f, &config, &cache);
        let e = &f.spaces[0];
        assert_eq!(e.sources[0], SourceSpec::RemoteCopy { device: "web1".into(), path: "/app/a.log".into(), data_path: cache.join("device-copies/web1/app/a.log") });
        assert_eq!(e.sources[1], SourceSpec::RemoteCopy { device: "web1".into(), path: "/app/stuck.log".into(), data_path: stuck.clone() });
        assert_eq!(e.sources[2], SourceSpec::Local("/var/log/a.log".into()));
        assert_eq!(e.bookmarks[0].paths, vec![cache.join("device-copies/web1/app/a.log"), cache.join("archive-cache/x.zip-1/b.log")]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn removing_a_log_space_clears_its_copy_in_the_cache_folder_and_only_there() {
        let root = root("clear");
        let (config, cache) = (root.join("roaming"), root.join("local"));
        let new = cache.join("device-copies/web1/app/a.log");
        let stuck = config.join("device-copies/web1/app/stuck.log");
        put(&new, "a");
        put(&stuck, "s");
        put(&config.join("spaces.json"), "{}");
        let json = serde_json::json!({
            "version": 1,
            "spaces": [{
                "id": 1, "name": "a.log", "kind": "Static",
                "sources": [
                    { "RemoteCopy": { "device": "web1", "path": "/app/a.log", "data_path": config.join("device-copies/web1/app/a.log") } },
                    { "RemoteCopy": { "device": "web1", "path": "/app/stuck.log", "data_path": stuck } }
                ]
            }],
            "tabs": []
        });
        let mut f = SpacesFile::from_json(&json.to_string()).unwrap();
        follow_in(&mut f, &config, &cache);
        let deleted = crate::space_cleanup::clear(&f.spaces[0], &[], &cache.join("device-copies"), &cache.join("archive-cache"));
        assert_eq!(deleted, 1);
        assert!(!new.exists() && cache.join("device-copies").exists(), "the copy in the cache folder goes, the folder stays");
        assert!(stuck.exists() && config.join("spaces.json").exists(), "nothing in the config folder is deleted");
        let _ = std::fs::remove_dir_all(&root);
    }
}
