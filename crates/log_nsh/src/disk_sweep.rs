//! At start, the app clears from its own two folders what no saved Log
//! Space reads: in the archive cache, the folders of Archives no Log Space
//! reads (a changed Archive left its old folder), the Archive Entries none
//! reads and `.part` files; in the Device copies folder, the Remote Copies
//! none reads and `.part` files. A killed app, a failed open or a changed
//! Archive leaves these, and nothing else removes them
//! (`space_cleanup` only clears what a removed Log Space used).
//!
//! The sweep runs on a thread of its own, after `spaces.json` was read, and
//! only when it was: with no list of what is read, nothing goes. It removes
//! only what it finds below the two folders; a path of a saved Log Space is
//! compared with what is there, never deleted itself. What is written after
//! the sweep was asked for (an Archive opened meanwhile) stays.

use crate::saved::{SourceSpec, SpaceEntry};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The files `spaces` read on this computer, as the sweep compares them:
/// local files and Remote Copies as saved, and each Archive Entry where the
/// archive cache `cache` puts it for its Archive as it is on disk now.
pub fn kept(spaces: &[SpaceEntry], cache: &Path) -> HashSet<PathBuf> {
    let mut keep = HashSet::new();
    for s in spaces.iter().flat_map(|e| &e.sources) {
        match s {
            // A plain path into one of the two folders counts too.
            SourceSpec::Local(p) => drop(keep.insert(p.clone())),
            SourceSpec::RemoteCopy { data_path, .. } => drop(keep.insert(data_path.clone())),
            SourceSpec::ArchiveEntry { archive, inner } => {
                // An Archive that changed (or is gone) has no folder to keep.
                if let Ok(dir) = log_core::archive_cache::dir_of(cache, archive) {
                    keep.insert(log_core::archive_cache::entry_path(&dir, inner));
                }
            }
            // Live sources keep nothing in the copies or archive folders.
            SourceSpec::RemoteFile { .. } | SourceSpec::RemoteCommand { .. } | SourceSpec::LiveGlob { .. } | SourceSpec::BrowserTab { .. } | SourceSpec::UrlPattern { .. } => {}
        }
    }
    keep
}

/// Clears from the Device copies folder `copies` and the archive cache
/// `cache` what none of `spaces` reads and was written before `before`.
/// How many files went.
pub fn sweep(spaces: &[SpaceEntry], copies: &Path, cache: &Path, before: SystemTime) -> usize {
    let keep = kept(spaces, cache);
    log_core::fs_util::remove_unkept(cache, &keep, before) + log_core::fs_util::remove_unkept(copies, &keep, before)
}

/// What `read` (how reading `spaces.json` went) lets the sweep work from:
/// the saved Log Spaces, or None when the file is not there or did not
/// read, and nothing may be swept.
pub fn spaces_of<E>(read: &Result<Option<crate::saved::SpacesFile>, E>) -> Option<Vec<SpaceEntry>> {
    read.as_ref().ok()?.as_ref().map(|f| f.spaces.clone())
}

/// Starts the sweep of the app's two folders for the saved Log Spaces
/// `spaces`, on a thread of its own: the caller does not wait for it.
pub fn start(spaces: Vec<SpaceEntry>) {
    start_in(spaces, crate::devices::copies_root(), crate::archives::cache_root(), crate::index_cache::root());
}

fn start_in(spaces: Vec<SpaceEntry>, copies: PathBuf, archive_cache: PathBuf, index_cache: PathBuf) -> Option<std::thread::JoinHandle<usize>> {
    // Asked for now: what is written from here on is not the sweep's to take.
    let before = SystemTime::now();
    std::thread::Builder::new()
        .name("disk-sweep".into())
        .spawn(move || {
            let n = sweep(&spaces, &copies, &archive_cache, before) + sweep_index_cache(&spaces, &archive_cache, &index_cache, before);
            // The Index Cache within its limit: the saved Log Spaces' files keep theirs.
            crate::index_cache::first_limit_pass_in(&index_cache, &kept(&spaces, &archive_cache).into_iter().collect::<Vec<_>>());
            n
        })
        .ok()
}

/// Drops from the Index Cache at `index_cache` the caches of files none of
/// `spaces` reads (nor an open tab), those not opened for long, and broken
/// ones; what was written or opened from `before` on stays. How many went.
/// `archive_cache` is where the Archive Entries `spaces` read are.
pub fn sweep_index_cache(spaces: &[SpaceEntry], archive_cache: &Path, index_cache: &Path, before: SystemTime) -> usize {
    use crate::index_cache::absolute;
    let keep: HashSet<PathBuf> = kept(spaces, archive_cache).iter().map(|p| absolute(p)).collect();
    crate::index_cache::sweep_in(index_cache, |p| keep.contains(&absolute(p)), before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saved::{SpaceKind, SpacesFile, ViewState};
    use log_core::archive_cache::{dir_of, entry_path};

    fn entry(id: u64, sources: Vec<SourceSpec>) -> SpaceEntry {
        let mut e = SpaceEntry::new(id, format!("s{id}"), SpaceKind::Static, ViewState::default());
        e.sources = sources;
        e
    }

    /// A config folder of its own, with both folders in it.
    fn config(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("log_nsh_sweep_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (copies, cache) = (root.join("device-copies"), root.join("archive-cache"));
        std::fs::create_dir_all(&copies).unwrap();
        std::fs::create_dir_all(&cache).unwrap();
        (root, copies, cache)
    }

    fn put(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }

    /// After everything the test wrote.
    fn now() -> SystemTime {
        SystemTime::now() + std::time::Duration::from_secs(60)
    }

    fn copy_of(data: &Path) -> SourceSpec {
        SourceSpec::RemoteCopy { device: "web1".into(), path: "/app/app.log".into(), data_path: data.to_path_buf() }
    }

    #[test]
    fn a_browser_source_keeps_no_file() {
        let (root, _copies, cache) = config("browser");
        let spaces = vec![entry(1, vec![
            SourceSpec::BrowserTab { device: "chrome-dev".into(), url: "http://localhost:3000/cart".into(), last_url: String::new() },
            SourceSpec::UrlPattern { device: "chrome-dev".into(), pattern: "localhost:3000/*".into() },
        ])];
        assert!(kept(&spaces, &cache).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_part_file_in_either_folder_goes() {
        let (root, copies, cache) = config("part");
        let archive = root.join("logs.zip");
        put(&archive);
        let dir = dir_of(&cache, &archive).unwrap();
        let read = entry_path(&dir, "a.log");
        let copy = copies.join("web1/app/app.log");
        let parts = [dir.join("0123.log.Xy1.part"), cache.join("ffff/0456.log.Zz9.part"), copies.join("web1/app/app.log.Ab3.part"), copies.join("web2/db.log.part")];
        for f in [&read, &copy].into_iter().chain(&parts) {
            put(f);
        }
        let spaces = vec![entry(1, vec![SourceSpec::ArchiveEntry { archive: archive.clone(), inner: "a.log".into() }, copy_of(&copy)])];
        assert_eq!(sweep(&spaces, &copies, &cache, now()), 4);
        assert!(parts.iter().all(|p| !p.exists()));
        assert!(read.exists() && copy.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_folder_of_an_archive_that_changed_goes() {
        let (root, copies, cache) = config("changed");
        let archive = root.join("logs.zip");
        put(&archive);
        let old_dir = dir_of(&cache, &archive).unwrap();
        put(&entry_path(&old_dir, "a.log"));
        // Another size: it is another Archive now, with another folder.
        std::fs::write(&archive, "longer than before").unwrap();
        let new_dir = dir_of(&cache, &archive).unwrap();
        assert_ne!(old_dir, new_dir);
        put(&entry_path(&new_dir, "a.log"));
        let spaces = vec![entry(1, vec![SourceSpec::ArchiveEntry { archive, inner: "a.log".into() }])];
        assert_eq!(sweep(&spaces, &copies, &cache, now()), 1);
        assert!(!old_dir.exists() && entry_path(&new_dir, "a.log").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_a_saved_log_space_reads_stays_and_the_rest_goes() {
        let (root, copies, cache) = config("stays");
        let archive = root.join("logs.zip");
        put(&archive);
        let dir = dir_of(&cache, &archive).unwrap();
        let (read, unread) = (entry_path(&dir, "a.log"), entry_path(&dir, "b.log"));
        let (copy, old_copy) = (copies.join("web1/app/app.log"), copies.join("web1/old/gone.log"));
        // A copy opened as a plain file is read too.
        let plain = copies.join("web2/var/log/sys.log");
        for f in [&read, &unread, &copy, &old_copy, &plain] {
            put(f);
        }
        let spaces = vec![
            entry(1, vec![SourceSpec::ArchiveEntry { archive, inner: "a.log".into() }]),
            entry(2, vec![copy_of(&copy), SourceSpec::Local(plain.clone())]),
        ];
        assert_eq!(sweep(&spaces, &copies, &cache, now()), 2);
        assert!(read.exists() && copy.exists() && plain.exists());
        assert!(!unread.exists() && !old_copy.exists());
        assert!(!copies.join("web1/old").exists(), "an empty folder goes");
        assert!(copies.exists() && cache.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn nothing_is_swept_when_the_saved_log_spaces_did_not_read() {
        let bad: Result<Option<SpacesFile>, String> = Err("expected value at line 1".into());
        assert_eq!(spaces_of(&bad), None);
        let none: Result<Option<SpacesFile>, String> = Ok(None);
        assert_eq!(spaces_of(&none), None);
        let mut f = SpacesFile::empty();
        f.spaces = vec![entry(1, vec![])];
        assert_eq!(spaces_of(&Ok::<_, String>(Some(f))).map(|v| v.len()), Some(1));
    }

    #[test]
    fn nothing_outside_the_two_folders_goes_whatever_is_saved() {
        let (root, copies, cache) = config("outside");
        let mine = root.join("mine.log");
        let archive = root.join("logs.zip");
        let elsewhere = root.join("elsewhere/app.log");
        for f in [&mine, &archive, &elsewhere, &root.join("spaces.json")] {
            put(f);
        }
        let spaces = vec![entry(1, vec![
            SourceSpec::Local(mine.clone()),
            copy_of(&mine),
            copy_of(&copies.join("../mine.log")),
            copy_of(&cache.join("../elsewhere/app.log")),
            copy_of(&elsewhere),
            SourceSpec::ArchiveEntry { archive: archive.clone(), inner: "../../mine.log".into() },
            SourceSpec::ArchiveEntry { archive: root.join("elsewhere/../logs.zip"), inner: "/etc/hosts".into() },
        ])];
        sweep(&spaces, &copies, &cache, now());
        // And with nothing saved at all.
        sweep(&[], &copies, &cache, now());
        for f in [&mine, &archive, &elsewhere, &root.join("spaces.json")] {
            assert!(f.exists(), "{}", f.display());
        }
        assert!(copies.exists() && cache.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_index_caches_of_files_no_saved_log_space_reads_go() {
        use log_core::index::cache::IndexCache;
        let (root, copies, cache) = config("index");
        let index = root.join("index-cache");
        let store = IndexCache::new(index.clone(), 64);
        let (read, copy, unread) = (root.join("app.log"), copies.join("web1/app/app.log"), root.join("old.log"));
        for f in [&read, &copy, &unread] {
            put(f);
            store.write_encoded(&f.to_string_lossy(), "k", &Default::default(), b"x", 1, &[]).unwrap();
        }
        let spaces = vec![entry(1, vec![SourceSpec::Local(read.clone()), copy_of(&copy)])];
        assert_eq!(sweep_index_cache(&spaces, &cache, &index, now()), 1);
        let has = |p: &Path| store.lines_of(&p.to_string_lossy()).is_some();
        assert!(has(&read) && has(&copy) && !has(&unread));
        assert!(read.exists() && copy.exists() && unread.exists(), "the files themselves stay");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_index_cache_written_while_the_sweep_runs_stays() {
        use log_core::index::cache::IndexCache;
        let (root, _copies, cache) = config("index_meanwhile");
        let index = root.join("index-cache");
        let store = IndexCache::new(index.clone(), 64);
        let asked = SystemTime::now() - std::time::Duration::from_secs(60);
        // Opened after the sweep was asked for, read by no saved Log Space.
        let new = root.join("new.log");
        put(&new);
        store.write_encoded(&new.to_string_lossy(), "k", &Default::default(), b"x", 1, &[]).unwrap();
        // Being written: its folder has no meta.json yet.
        let writing = index.join("00000000000000ff");
        put(&writing.join("index.bin.tmp"));
        assert_eq!(sweep_index_cache(&[], &cache, &index, asked), 0);
        assert!(store.lines_of(&new.to_string_lossy()).is_some() && writing.exists());
        // Asked for after: both go.
        assert_eq!(sweep_index_cache(&[], &cache, &index, now()), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_is_written_while_the_sweep_runs_stays() {
        let (root, copies, cache) = config("meanwhile");
        let asked = SystemTime::now() - std::time::Duration::from_secs(60);
        let (new_entry, new_part) = (cache.join("abcd/0123.log"), copies.join("web1/app.log.Qq1.part"));
        put(&new_entry);
        put(&new_part);
        assert_eq!(sweep(&[], &copies, &cache, asked), 0);
        assert!(new_entry.exists() && new_part.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_sweep_runs_on_a_thread_of_its_own() {
        let (root, copies, cache) = config("thread");
        let part = cache.join("abcd/0123.log.Xy1.part");
        put(&part);
        // The file is older than the asking, whatever the clock's step.
        std::thread::sleep(std::time::Duration::from_millis(50));
        let sweeping = start_in(Vec::new(), copies, cache, root.join("index-cache")).expect("a thread");
        assert_ne!(sweeping.thread().id(), std::thread::current().id());
        assert_eq!(sweeping.join().unwrap(), 1);
        assert!(!part.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
