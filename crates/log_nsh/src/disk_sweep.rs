//! At start, the app clears from its own folders what no saved Log Space
//! reads: in the Device copies folder, the Remote Copies none reads and
//! `.part` files; and the archive cache of an older version, whole, once no
//! saved Log Space holds an Archive Entry any more (spec
//! `log-space-persistence`; opening such a Log Space unpacks the entry beside
//! its Archive, see `SourceSpec::open_path`). A killed app or a failed open
//! leaves these, and nothing else removes them (`space_cleanup` only clears
//! what a removed Log Space used). Unpacked Files are the user's: nothing
//! about Archives is ever swept (ADR-0028), the archive cache aside.
//!
//! The sweep runs on a thread of its own, after `spaces.json` was read, and
//! only when it was: with no list of what is read, nothing goes (not the
//! archive cache either: an unreadable `spaces.json` may hold Archive
//! Entries). It removes only what it finds below those folders; a path of a
//! saved Log Space is compared with what is there, never deleted itself. What
//! is written after the sweep was asked for stays.

use crate::saved::{SourceSpec, SpaceEntry};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The files `spaces` read on this computer, as the sweep compares them:
/// local files (Unpacked Files too) and Remote Copies, as saved.
pub fn kept(spaces: &[SpaceEntry]) -> HashSet<PathBuf> {
    let mut keep = HashSet::new();
    for s in spaces.iter().flat_map(|e| &e.sources) {
        match s {
            // A plain path into the Device copies folder counts too.
            SourceSpec::Local(p) => drop(keep.insert(p.clone())),
            SourceSpec::RemoteCopy { data_path, .. } => drop(keep.insert(data_path.clone())),
            SourceSpec::ArchiveEntry { .. } | SourceSpec::RemoteFile { .. } | SourceSpec::RemoteCommand { .. } | SourceSpec::LiveGlob { .. } | SourceSpec::BrowserTab { .. } | SourceSpec::UrlPattern { .. } | SourceSpec::Logcat { .. } | SourceSpec::Terminal { .. } => {}
        }
    }
    keep
}

/// Whether one of `spaces` still holds an Archive Entry, saved by an older
/// version: it is unpacked and becomes a local file when its Log Space is opened.
pub fn has_archive_entry(spaces: &[SpaceEntry]) -> bool {
    spaces.iter().flat_map(|e| &e.sources).any(|s| matches!(s, SourceSpec::ArchiveEntry { .. }))
}

/// Clears from the Device copies folder `copies` what none of `spaces`
/// reads, and the archive cache `archive_cache` of an older version when none
/// of `spaces` holds an Archive Entry, of what was written before `before`.
/// How many files went.
pub fn sweep(spaces: &[SpaceEntry], copies: &Path, archive_cache: &Path, before: SystemTime) -> usize {
    let mut gone = log_core::fs_util::remove_unkept(copies, &kept(spaces), before);
    if !has_archive_entry(spaces) {
        gone += log_core::fs_util::remove_unkept(archive_cache, &HashSet::new(), before);
        // The folder itself, when nothing is left in it.
        let _ = std::fs::remove_dir(archive_cache);
    }
    gone
}

/// What `read` (how reading `spaces.json` went) lets the sweep work from:
/// the saved Log Spaces, or None when the file is not there or did not
/// read, and nothing may be swept.
pub fn spaces_of<E>(read: &Result<Option<crate::saved::SpacesFile>, E>) -> Option<Vec<SpaceEntry>> {
    read.as_ref().ok()?.as_ref().map(|f| f.spaces.clone())
}

/// Starts the sweep of the app's folders for the saved Log Spaces
/// `spaces`, on a thread of its own: the caller does not wait for it.
pub fn start(spaces: Vec<SpaceEntry>) {
    let cache_dir = crate::picker::cache_dir();
    start_in(spaces, crate::devices::copies_root(), log_core::archive_cache::root_in(&cache_dir), crate::index_cache::root());
}

fn start_in(spaces: Vec<SpaceEntry>, copies: PathBuf, archive_cache: PathBuf, index_cache: PathBuf) -> Option<std::thread::JoinHandle<usize>> {
    // Asked for now: what is written from here on is not the sweep's to take.
    let before = SystemTime::now();
    std::thread::Builder::new()
        .name("disk-sweep".into())
        .spawn(move || {
            let n = sweep(&spaces, &copies, &archive_cache, before) + sweep_index_cache(&spaces, &index_cache, before);
            // The Index Cache within its limit: the saved Log Spaces' files keep theirs.
            crate::index_cache::first_limit_pass_in(&index_cache, &kept(&spaces).into_iter().collect::<Vec<_>>());
            n
        })
        .ok()
}

/// Drops from the Index Cache at `index_cache` the caches of files none of
/// `spaces` reads (nor an open tab), those not opened for long, and broken
/// ones; what was written or opened from `before` on stays. How many went.
pub fn sweep_index_cache(spaces: &[SpaceEntry], index_cache: &Path, before: SystemTime) -> usize {
    use crate::index_cache::absolute;
    let keep: HashSet<PathBuf> = kept(spaces).iter().map(|p| absolute(p)).collect();
    crate::index_cache::sweep_in(index_cache, |p| keep.contains(&absolute(p)), before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saved::{SpaceKind, SpacesFile, ViewState};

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

    fn old_entry(archive: &Path, inner: &str) -> SourceSpec {
        SourceSpec::ArchiveEntry { archive: archive.to_path_buf(), inner: inner.into() }
    }

    #[test]
    fn a_browser_source_keeps_no_file() {
        let (root, _copies, _cache) = config("browser");
        let spaces = vec![entry(1, vec![
            SourceSpec::BrowserTab { device: "chrome-dev".into(), url: "http://localhost:3000/cart".into(), last_url: String::new() },
            SourceSpec::UrlPattern { device: "chrome-dev".into(), pattern: "localhost:3000/*".into() },
        ])];
        assert!(kept(&spaces).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_part_file_in_the_copies_folder_goes() {
        let (root, copies, cache) = config("part");
        let copy = copies.join("web1/app/app.log");
        let parts = [copies.join("web1/app/app.log.Ab3.part"), copies.join("web2/db.log.part")];
        for f in [&copy].into_iter().chain(&parts) {
            put(f);
        }
        let spaces = vec![entry(1, vec![copy_of(&copy)])];
        assert_eq!(sweep(&spaces, &copies, &cache, now()), 2);
        assert!(parts.iter().all(|p| !p.exists()));
        assert!(copy.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_archive_cache_goes_once_no_saved_log_space_holds_an_archive_entry() {
        let (root, copies, cache) = config("cache_goes");
        let unpacked = root.join("logs/a.log");
        let held = [cache.join("00ab/00cd.log"), cache.join("00ab/00ce.log"), cache.join("ffff/0456.log.Zz9.part")];
        for f in held.iter().chain([&unpacked]) {
            put(f);
        }
        // Log Spaces of local files only, an Unpacked File among them: migrated, or never an Archive Entry.
        let spaces = vec![entry(1, vec![SourceSpec::Local(unpacked.clone())])];
        assert_eq!(sweep(&spaces, &copies, &cache, now()), 3);
        assert!(!cache.exists(), "the archive cache goes whole");
        assert!(unpacked.exists(), "an Unpacked File is not the cache's");
        assert!(copies.exists());
        // Nothing saved at all (a readable, empty list): the same.
        std::fs::create_dir_all(&cache).unwrap();
        put(&cache.join("00ab/00cd.log"));
        assert_eq!(sweep(&[], &copies, &cache, now()), 1);
        assert!(!cache.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_archive_cache_stays_while_an_archive_entry_is_saved() {
        let (root, copies, cache) = config("cache_stays");
        let archive = root.join("logs.zip");
        put(&archive);
        let held = [cache.join("00ab/00cd.log"), cache.join("ffff/0456.log.Zz9.part"), cache.join("0001/unread.log")];
        for f in &held {
            put(f);
        }
        // One Log Space with an old Archive Entry is enough: nothing of the Archives is touched.
        let spaces = vec![entry(1, vec![SourceSpec::Local(root.join("x.log"))]), entry(2, vec![old_entry(&archive, "a.log")])];
        assert!(has_archive_entry(&spaces));
        assert_eq!(sweep(&spaces, &copies, &cache, now()), 0);
        assert!(held.iter().all(|f| f.exists()) && archive.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn what_a_saved_log_space_reads_stays_and_the_rest_goes() {
        let (root, copies, cache) = config("stays");
        let (copy, old_copy) = (copies.join("web1/app/app.log"), copies.join("web1/old/gone.log"));
        // A copy opened as a plain file is read too.
        let plain = copies.join("web2/var/log/sys.log");
        for f in [&copy, &old_copy, &plain] {
            put(f);
        }
        let spaces = vec![entry(2, vec![copy_of(&copy), SourceSpec::Local(plain.clone())])];
        assert_eq!(sweep(&spaces, &copies, &cache, now()), 1);
        assert!(copy.exists() && plain.exists());
        assert!(!old_copy.exists());
        assert!(!copies.join("web1/old").exists(), "an empty folder goes");
        assert!(copies.exists());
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
    fn an_unreadable_spaces_json_removes_nothing_not_even_the_archive_cache() {
        let (root, copies, cache) = config("unreadable");
        let (copy, held) = (copies.join("web1/app/app.log"), cache.join("00ab/00cd.log"));
        for f in [&copy, &held, &cache.join("ffff/0456.log.Zz9.part")] {
            put(f);
        }
        // What `saved::install` does with `read_file`'s answer: no list, no sweep.
        let bad: Result<Option<SpacesFile>, String> = Err("expected value at line 1".into());
        if let Some(spaces) = spaces_of(&bad) {
            sweep(&spaces, &copies, &cache, now());
        }
        assert!(copy.exists() && held.exists() && cache.join("ffff/0456.log.Zz9.part").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn nothing_outside_the_two_folders_goes_whatever_is_saved() {
        let (root, copies, cache) = config("outside");
        let mine = root.join("mine.log");
        let archive = root.join("logs.zip");
        let elsewhere = root.join("elsewhere/app.log");
        // An Unpacked File beside an Archive, and one in the app's `Extracted/` folder.
        let unpacked = root.join("logs/a.log");
        let extracted = root.join("Extracted/logs/b.log");
        let all = [&mine, &archive, &elsewhere, &unpacked, &extracted, &root.join("spaces.json")];
        for f in all {
            put(f);
        }
        let spaces = vec![entry(1, vec![
            SourceSpec::Local(mine.clone()),
            copy_of(&mine),
            copy_of(&copies.join("../mine.log")),
            copy_of(&cache.join("../elsewhere/app.log")),
            copy_of(&elsewhere),
            old_entry(&archive, "../../mine.log"),
            old_entry(&root.join("elsewhere/../logs.zip"), "/etc/hosts"),
        ])];
        sweep(&spaces, &copies, &cache, now());
        // And with nothing saved at all, and with local files only.
        sweep(&[], &copies, &cache, now());
        sweep(&[entry(1, vec![SourceSpec::Local(unpacked.clone())])], &copies, &cache, now());
        for f in all {
            assert!(f.exists(), "{}", f.display());
        }
        assert!(copies.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_index_caches_of_files_no_saved_log_space_reads_go() {
        use log_core::index::cache::IndexCache;
        let (root, copies, _cache) = config("index");
        let index = root.join("index-cache");
        let store = IndexCache::new(index.clone(), 64);
        let (read, copy, unread) = (root.join("app.log"), copies.join("web1/app/app.log"), root.join("old.log"));
        for f in [&read, &copy, &unread] {
            put(f);
            store.write_encoded(&f.to_string_lossy(), "k", &Default::default(), b"x", 1, &[]).unwrap();
        }
        let spaces = vec![entry(1, vec![SourceSpec::Local(read.clone()), copy_of(&copy)])];
        assert_eq!(sweep_index_cache(&spaces, &index, now()), 1);
        let has = |p: &Path| store.lines_of(&p.to_string_lossy()).is_some();
        assert!(has(&read) && has(&copy) && !has(&unread));
        assert!(read.exists() && copy.exists() && unread.exists(), "the files themselves stay");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_index_cache_written_while_the_sweep_runs_stays() {
        use log_core::index::cache::IndexCache;
        let (root, _copies, _cache) = config("index_meanwhile");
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
        assert_eq!(sweep_index_cache(&[], &index, asked), 0);
        assert!(store.lines_of(&new.to_string_lossy()).is_some() && writing.exists());
        // Asked for after: both go.
        assert_eq!(sweep_index_cache(&[], &index, now()), 2);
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
        let part = copies.join("web1/app.log.Xy1.part");
        let held = cache.join("abcd/0123.log");
        put(&part);
        put(&held);
        // The files are older than the asking, whatever the clock's step.
        std::thread::sleep(std::time::Duration::from_millis(50));
        let sweeping = start_in(Vec::new(), copies, cache.clone(), root.join("index-cache")).expect("a thread");
        assert_ne!(sweeping.thread().id(), std::thread::current().id());
        assert_eq!(sweeping.join().unwrap(), 2);
        assert!(!part.exists() && !held.exists() && !cache.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
