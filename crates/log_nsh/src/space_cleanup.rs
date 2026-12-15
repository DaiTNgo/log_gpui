//! What the app made for a removed Log Space, cleared once its Undo is gone:
//! its Remote Copies (in the Device copies folder) and its Archive Entries
//! (in the archive cache) that no other Log Space uses.
//!
//! Remove Log Space keeps the Log Space for its Undo ([`removed`]). When the
//! note with that Undo goes (it timed out, another note took its place, or
//! the app quits), the Undo goes too, and what only that Log Space used is
//! deleted. A Log Space still there, or removed but still undoable, keeps
//! what it uses. Nothing outside the app's own folders is ever deleted: the
//! files a Log Space reads stay where they are.

use crate::saved::{SourceSpec, SpaceEntry};
use crate::state::{Undo, Ws};
use nsh_core::element::desktop::on_app_quit;
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};

/// A Log Space removed whose Undo is still there, and the note that offers it.
struct Pending {
    entry: SpaceEntry,
    seq: u64,
}

thread_local! {
    static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
}

/// The Log Space `entry` was removed, and the note now shown offers its Undo.
pub fn removed(w: Ws, entry: SpaceEntry) {
    let seq = w.toast.with_untracked(|t| t.as_ref().map_or(0, |t| t.seq));
    PENDING.with(|p| p.borrow_mut().push(Pending { entry, seq }));
}

/// The Log Spaces removed whose Undo is still there: Undo shows them again,
/// read from the same files.
pub fn undoable() -> Vec<SpaceEntry> {
    PENDING.with(|p| p.borrow().iter().map(|x| x.entry.clone()).collect())
}

/// The removal of the Log Space `id` was undone: nothing of it is cleared.
pub fn undone(id: u64) {
    PENDING.with(|p| p.borrow_mut().retain(|x| x.entry.id != id));
}

/// Clears what removed Log Spaces left whenever their note goes, and all of
/// it when the app quits. Called once, by the root component.
pub fn install(w: Ws) {
    effect(move || {
        let shown = w.toast.with(|t| t.as_ref().map(|t| t.seq));
        untracked(|| expire(w, |p| Some(p.seq) != shown));
    });
    on_app_quit(move || {
        expire(w, |_| true);
        async {}
    });
}

/// Ends the Undo of the removals `gone` picks, and clears what they used alone.
fn expire(w: Ws, gone: impl Fn(&Pending) -> bool) {
    let ended: Vec<SpaceEntry> = PENDING.with(|p| {
        let mut p = p.borrow_mut();
        let (ended, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut *p).into_iter().partition(|x| gone(x));
        *p = kept;
        ended.into_iter().map(|x| x.entry).collect()
    });
    if ended.is_empty() {
        return;
    }
    let ids: Vec<u64> = ended.iter().map(|e| e.id).collect();
    w.undo_stack.update(|v| v.retain(|u| !matches!(u, Undo::RemoveSpace(r) if ids.contains(&r.entry.id))));
    let mut keep: Vec<SpaceEntry> = w.spaces.get_untracked();
    PENDING.with(|p| keep.extend(p.borrow().iter().map(|x| x.entry.clone())));
    let copies = crate::devices::copies_root();
    let cache = crate::archives::cache_root();
    let index = crate::index_cache::root();
    for e in &ended {
        // Found before the Archive Entries go: where they were unpacked is forgotten with them.
        let indexed = indexed_files(e, &keep, &cache);
        clear(e, &keep, &copies, &cache);
        for p in &indexed {
            crate::index_cache::remove_in(&index, p);
        }
    }
}

/// The files of the removed Log Space `gone` that none of `keep` reads,
/// whose Index Caches go with it: its local files (they stay; only what
/// the app kept of them goes), Remote Copies and Archive Entries (the
/// archive cache `cache` has them).
pub fn indexed_files(gone: &SpaceEntry, keep: &[SpaceEntry], cache: &Path) -> Vec<PathBuf> {
    let used = |s: &SourceSpec| keep.iter().any(|e| e.sources.iter().any(|k| same_data(k, s)));
    gone.sources
        .iter()
        .filter(|s| !used(s))
        .filter_map(|s| match s {
            SourceSpec::ArchiveEntry { archive, inner } => crate::archives::unpacked(archive, inner)
                .or_else(|| log_core::archive_cache::dir_of(cache, archive).ok().map(|d| log_core::archive_cache::entry_path(&d, inner))),
            other => data_of(other),
        })
        .collect()
}

/// Deletes the Remote Copies (under `copies`) and Archive Entries (under
/// `cache`) of the removed Log Space `gone` that none of `keep` uses. How
/// many files went.
pub fn clear(gone: &SpaceEntry, keep: &[SpaceEntry], copies: &Path, cache: &Path) -> usize {
    let used = |s: &SourceSpec| keep.iter().any(|e| e.sources.iter().any(|k| same_data(k, s)));
    let mut deleted = 0;
    for s in gone.sources.iter().filter(|s| !used(s)) {
        match s {
            SourceSpec::RemoteCopy { data_path, .. } => {
                if inside(data_path, copies) && std::fs::remove_file(data_path).is_ok() {
                    deleted += 1;
                    prune_dirs(data_path, copies);
                }
            }
            SourceSpec::ArchiveEntry { archive, inner } => {
                // Where it was unpacked in this run (the Archive may be gone), else where the cache puts it.
                let at = crate::archives::unpacked(archive, inner).or_else(|| log_core::archive_cache::dir_of(cache, archive).ok().map(|d| log_core::archive_cache::entry_path(&d, inner)));
                if let Some(p) = at.filter(|p| inside(p, cache)) {
                    if std::fs::remove_file(&p).is_ok() {
                        deleted += 1;
                    }
                    crate::archives::forget(&p);
                    // Only an empty folder goes.
                    if let Some(dir) = p.parent().filter(|d| inside(d, cache)) {
                        let _ = std::fs::remove_dir(dir);
                    }
                }
            }
            SourceSpec::Local(_) | SourceSpec::RemoteFile { .. } | SourceSpec::RemoteCommand { .. } | SourceSpec::LiveGlob { .. } | SourceSpec::BrowserTab { .. } | SourceSpec::UrlPattern { .. } => {}
        }
    }
    deleted
}

/// Whether `a` and `b` read the same data the app keeps (a Remote Copy, or
/// an Archive Entry); a plain local path of that data counts too.
fn same_data(a: &SourceSpec, b: &SourceSpec) -> bool {
    match (a, b) {
        (SourceSpec::ArchiveEntry { archive: x, inner: i }, SourceSpec::ArchiveEntry { archive: y, inner: j }) => x == y && i == j,
        _ => match (data_of(a), data_of(b)) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        },
    }
}

fn data_of(s: &SourceSpec) -> Option<PathBuf> {
    match s {
        SourceSpec::Local(p) => Some(p.clone()),
        SourceSpec::RemoteCopy { data_path, .. } => Some(data_path.clone()),
        SourceSpec::ArchiveEntry { archive, inner } => crate::archives::unpacked(archive, inner),
        _ => None,
    }
}

/// `p` is below `root` (strictly), with no `..` to climb out of it.
fn inside(p: &Path, root: &Path) -> bool {
    p != root && p.starts_with(root) && !p.components().any(|c| matches!(c, Component::ParentDir))
}

/// The folders above `file` up to `root` (not it) that are empty now go.
fn prune_dirs(file: &Path, root: &Path) {
    let mut dir = file.parent();
    while let Some(d) = dir.filter(|d| inside(d, root)) {
        if std::fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saved::{SpaceKind, ViewState};

    fn entry(id: u64, sources: Vec<SourceSpec>) -> SpaceEntry {
        let mut e = SpaceEntry::new(id, format!("s{id}"), SpaceKind::Static, ViewState::default());
        e.sources = sources;
        e
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("log_nsh_cleanup_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_remote_copy_no_one_else_uses_goes_and_a_shared_one_stays() {
        let root = tmp("copies");
        let copies = root.join("device-copies");
        let alone = copies.join("web1/app/app.log");
        let shared = copies.join("web1/app/db.log");
        std::fs::create_dir_all(alone.parent().unwrap()).unwrap();
        std::fs::write(&alone, "a").unwrap();
        std::fs::write(&shared, "b").unwrap();
        let rc = |p: &Path, on: &str| SourceSpec::RemoteCopy { device: "web1".into(), path: on.into(), data_path: p.to_path_buf() };
        let gone = entry(1, vec![rc(&alone, "/app/app.log"), rc(&shared, "/app/db.log")]);
        let keep = vec![entry(2, vec![rc(&shared, "/app/db.log")])];
        assert_eq!(clear(&gone, &keep, &copies, &root.join("archive-cache")), 1);
        assert!(!alone.exists() && shared.exists());
        // Its folders go only once empty, never the copies folder itself.
        assert!(alone.parent().unwrap().exists());
        assert_eq!(clear(&entry(3, vec![rc(&shared, "/app/db.log")]), &[], &copies, &root.join("archive-cache")), 1);
        assert!(!copies.join("web1").exists() && copies.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_shared_archive_entry_stays_in_the_cache() {
        let root = tmp("archive");
        let cache = root.join("archive-cache");
        let archive = root.join("logs.tar.gz");
        std::fs::write(&archive, "not read").unwrap();
        let dir = log_core::archive_cache::dir_of(&cache, &archive).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let a = log_core::archive_cache::entry_path(&dir, "a.log");
        let b = log_core::archive_cache::entry_path(&dir, "b.log");
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let ae = |inner: &str| SourceSpec::ArchiveEntry { archive: archive.clone(), inner: inner.into() };
        // "A" and "B" both have a.log; "A" alone has b.log.
        let gone = entry(1, vec![ae("a.log"), ae("b.log")]);
        let keep = vec![entry(2, vec![ae("a.log")])];
        assert_eq!(clear(&gone, &keep, &root.join("device-copies"), &cache), 1);
        assert!(a.exists() && !b.exists() && archive.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_index_caches_of_the_files_no_one_else_reads_go_with_it() {
        use log_core::index::cache::IndexCache;
        let root = tmp("index");
        let store = IndexCache::new(root.join("index-cache"), 64);
        let (alone, shared) = (root.join("alone.log"), root.join("shared.log"));
        for p in [&alone, &shared] {
            std::fs::write(p, "x").unwrap();
            store.write_encoded(&p.to_string_lossy(), "k", &Default::default(), b"x", 1, &[]).unwrap();
        }
        let gone = entry(1, vec![SourceSpec::Local(alone.clone()), SourceSpec::Local(shared.clone())]);
        let keep = vec![entry(2, vec![SourceSpec::Local(shared.clone())])];
        let files = indexed_files(&gone, &keep, &root.join("archive-cache"));
        assert_eq!(files, vec![alone.clone()]);
        for p in &files {
            crate::index_cache::remove_in(&store.root, p);
        }
        assert!(store.lines_of(&alone.to_string_lossy()).is_none() && store.lines_of(&shared.to_string_lossy()).is_some());
        assert!(alone.exists() && shared.exists(), "the files themselves stay");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_browser_source_has_no_file_to_clear() {
        let root = tmp("browser");
        let copies = root.join("device-copies");
        std::fs::create_dir_all(&copies).unwrap();
        let gone = entry(1, vec![
            SourceSpec::BrowserTab { device: "chrome-dev".into(), url: "http://localhost:3000/cart".into(), last_url: String::new() },
            SourceSpec::UrlPattern { device: "chrome-dev".into(), pattern: "localhost:3000/*".into() },
        ]);
        assert_eq!(clear(&gone, &[], &copies, &root.join("archive-cache")), 0);
        assert!(data_of(&gone.sources[0]).is_none() && data_of(&gone.sources[1]).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn nothing_outside_the_apps_folders_is_deleted() {
        let root = tmp("outside");
        let copies = root.join("device-copies");
        std::fs::create_dir_all(&copies).unwrap();
        let mine = root.join("mine.log");
        std::fs::write(&mine, "x").unwrap();
        let climbs = copies.join("../mine.log");
        let gone = entry(1, vec![
            SourceSpec::Local(mine.clone()),
            SourceSpec::RemoteCopy { device: "web1".into(), path: "/x".into(), data_path: mine.clone() },
            SourceSpec::RemoteCopy { device: "web1".into(), path: "/x".into(), data_path: climbs },
        ]);
        assert_eq!(clear(&gone, &[], &copies, &root.join("archive-cache")), 0);
        assert!(mine.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
