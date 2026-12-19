//! What the app made for a removed Log Space, cleared once its Undo is gone:
//! its Remote Copies (in the Device copies folder) that no other Log Space
//! uses. An Unpacked File (the file an Archive was unpacked to, beside it or
//! under `Extracted/`) is the user's: it is never deleted, with or without
//! another Log Space reading it.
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
    let index = crate::index_cache::root();
    for e in &ended {
        let indexed = indexed_files(e, &keep);
        clear(e, &keep, &copies);
        for p in &indexed {
            crate::index_cache::remove_in(&index, p);
        }
    }
}

/// The files of the removed Log Space `gone` that none of `keep` reads,
/// whose Index Caches go with it: its local files (Unpacked Files too: they
/// stay, only what the app kept of them goes) and Remote Copies.
pub fn indexed_files(gone: &SpaceEntry, keep: &[SpaceEntry]) -> Vec<PathBuf> {
    let used = |s: &SourceSpec| keep.iter().any(|e| e.sources.iter().any(|k| same_data(k, s)));
    gone.sources.iter().filter(|s| !used(s)).filter_map(data_of).collect()
}

/// Deletes the Remote Copies (under `copies`) of the removed Log Space
/// `gone` that none of `keep` uses. How many files went. A local file is
/// never deleted, an Unpacked File included (whether beside its Archive or
/// under `Extracted/`).
pub fn clear(gone: &SpaceEntry, keep: &[SpaceEntry], copies: &Path) -> usize {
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
            // An old Archive Entry read the archive cache, which the start-up sweep clears.
            SourceSpec::Local(_) | SourceSpec::ArchiveEntry { .. } | SourceSpec::RemoteFile { .. } | SourceSpec::RemoteCommand { .. } | SourceSpec::LiveGlob { .. } | SourceSpec::BrowserTab { .. } | SourceSpec::UrlPattern { .. } | SourceSpec::Logcat { .. } | SourceSpec::Terminal { .. } => {}
        }
    }
    deleted
}

/// Whether `a` and `b` read the same data the app keeps (a Remote Copy); a
/// plain local path of that data counts too.
fn same_data(a: &SourceSpec, b: &SourceSpec) -> bool {
    matches!((data_of(a), data_of(b)), (Some(x), Some(y)) if x == y)
}

fn data_of(s: &SourceSpec) -> Option<PathBuf> {
    match s {
        SourceSpec::Local(p) => Some(p.clone()),
        SourceSpec::RemoteCopy { data_path, .. } => Some(data_path.clone()),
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
        assert_eq!(clear(&gone, &keep, &copies), 1);
        assert!(!alone.exists() && shared.exists());
        // Its folders go only once empty, never the copies folder itself.
        assert!(alone.parent().unwrap().exists());
        assert_eq!(clear(&entry(3, vec![rc(&shared, "/app/db.log")]), &[], &copies), 1);
        assert!(!copies.join("web1").exists() && copies.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_unpacked_file_is_never_deleted_beside_its_archive_or_under_extracted() {
        let root = tmp("unpacked");
        // The cache folder holds the copies, the old archive cache and `Extracted/`.
        let copies = root.join("device-copies");
        std::fs::create_dir_all(&copies).unwrap();
        let beside = root.join("Downloads/bundle/var/log/app.log");
        let extracted = root.join("Extracted/bundle/app.log");
        let shared = root.join("Downloads/bundle/other.log");
        for p in [&beside, &extracted, &shared] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        // And an Archive Entry of an older version: it has nothing the app deletes either.
        let old = SourceSpec::ArchiveEntry { archive: root.join("Downloads/bundle.zip"), inner: "var/log/app.log".into() };
        let gone = entry(1, vec![SourceSpec::Local(beside.clone()), SourceSpec::Local(extracted.clone()), SourceSpec::Local(shared.clone()), old]);
        // Whether another Log Space reads one or none does.
        assert_eq!(clear(&gone, &[], &copies), 0);
        assert_eq!(clear(&gone, &[entry(2, vec![SourceSpec::Local(shared.clone())])], &copies), 0);
        assert!(beside.exists() && extracted.exists() && shared.exists());
        assert!(beside.parent().unwrap().exists() && root.join("Extracted").exists(), "and no folder");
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
        let files = indexed_files(&gone, &keep);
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
        assert_eq!(clear(&gone, &[], &copies), 0);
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
        assert_eq!(clear(&gone, &[], &copies), 0);
        assert!(mine.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
