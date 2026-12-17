//! The Remote Cache on disk (openspec changes `remote-local-cache`, task
//! 1.1, and `live-remote-cache`, task 1.3): its segments keep the lines of each Generation in order through
//! appends, lines added above, the Live Window cut and Clear, and read the
//! same after the folder is opened again.

use log_core::remote::cache::{CacheTarget, Checkpoint, RemoteCache, dir_for};

fn target() -> CacheTarget {
    CacheTarget::File { path: "/var/log/app.log".into() }
}

fn lines(range: std::ops::Range<usize>) -> Vec<String> {
    range.map(|i| format!("line {i}")).collect()
}

fn refs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

/// Every line held, top to bottom, with its Generation's first number.
fn held(cache: &RemoteCache) -> Vec<String> {
    cache
        .segment_paths()
        .iter()
        .flat_map(|(_, p)| std::fs::read_to_string(p).unwrap().lines().map(str::to_string).collect::<Vec<_>>())
        .skip(cache.meta().generations.first().and_then(|g| g.segments.first()).map_or(0, |s| s.skip_lines))
        .collect()
}

#[test]
fn appends_roll_over_into_segments_and_read_back_in_order() {
    let root = tempfile::tempdir().unwrap();
    let dir = dir_for(root.path(), "srv-1", &target());
    let mut cache = RemoteCache::open(&dir, "srv-1", target(), 10).unwrap();
    cache.append(&refs(&lines(0..25))).unwrap();
    cache.append(&refs(&lines(25..32))).unwrap();
    assert_eq!(cache.segment_paths().len(), 4, "10 + 10 + 10 + 2 lines");
    assert_eq!(held(&cache), lines(0..32));
    drop(cache);
    // Opened again: the same lines, from meta.json and the segment files.
    let cache = RemoteCache::open(&dir, "srv-1", target(), 10).unwrap();
    assert_eq!(cache.lines(), 32);
    assert_eq!(held(&cache), lines(0..32));
}

#[test]
fn older_lines_go_above_and_number_the_generation_from_them() {
    let root = tempfile::tempdir().unwrap();
    let dir = dir_for(root.path(), "srv-1", &target());
    let mut cache = RemoteCache::open(&dir, "srv-1", target(), 10).unwrap();
    cache.begin_generation(501).unwrap();
    cache.append(&refs(&lines(500..520))).unwrap();
    cache.prepend(0, &refs(&lines(490..500))).unwrap();
    assert_eq!(held(&cache), lines(490..520));
    assert_eq!(cache.meta().generations[0].first_line_no, 491);

    // A Rotated File above, and a new Generation below.
    cache.add_earlier_generation("app.log.1", 1, &refs(&lines(0..3))).unwrap();
    cache.begin_generation(1).unwrap();
    cache.append(&["new 1", "new 2"]).unwrap();
    let gens = &cache.meta().generations;
    assert_eq!(gens.len(), 3);
    assert_eq!(gens[0].rotated_name.as_deref(), Some("app.log.1"));
    assert_eq!(held(&cache).len(), 3 + 30 + 2);
}

#[test]
fn the_live_window_drops_whole_segments_from_the_top() {
    let root = tempfile::tempdir().unwrap();
    let dir = dir_for(root.path(), "srv-1", &target());
    let mut cache = RemoteCache::open(&dir, "srv-1", target(), 10).unwrap();
    cache.append(&refs(&lines(0..55))).unwrap();
    let dropped = cache.trim_to(30).unwrap();
    assert_eq!(dropped, 25, "two whole segments, and five lines of the third");
    assert_eq!(cache.segment_paths().len(), 4);
    assert_eq!(cache.meta().generations[0].first_line_no, 26);
    assert_eq!(cache.trim_to(30).unwrap(), 0);
    // Read from after the lines that left, as one source too.
    let (chain, _) = cache.chain(log_core::index::HandleBudget::shared()).unwrap();
    use log_core::index::ByteSource as _;
    let text = String::from_utf8(chain.read_range(0, chain.len().unwrap() as usize).unwrap()).unwrap();
    assert_eq!(text.lines().map(str::to_string).collect::<Vec<_>>(), lines(25..55));
    drop(cache);
    let cache = RemoteCache::open(&dir, "srv-1", target(), 10).unwrap();
    assert_eq!(cache.lines(), 30, "opened again");
}

#[test]
fn clear_drops_every_line_and_numbers_on() {
    let root = tempfile::tempdir().unwrap();
    let dir = dir_for(root.path(), "srv-1", &target());
    let mut cache = RemoteCache::open(&dir, "srv-1", target(), 10).unwrap();
    cache.append(&refs(&lines(0..15))).unwrap();
    cache.set_checkpoint(Checkpoint { server_end: 999, ..Checkpoint::default() }).unwrap();
    cache.clear().unwrap();
    assert_eq!(cache.lines(), 0);
    let g = &cache.meta().generations[0];
    assert_eq!(g.first_line_no, 16, "the next line keeps its number");
    assert_eq!(g.checkpoint.server_end, 999, "reading goes on from where it was");
    cache.append(&["after"]).unwrap();
    assert_eq!(held(&cache), ["after"]);
}

#[test]
fn a_segment_written_after_the_last_save_is_counted_again() {
    let root = tempfile::tempdir().unwrap();
    let dir = dir_for(root.path(), "srv-1", &target());
    let mut cache = RemoteCache::open(&dir, "srv-1", target(), 100).unwrap();
    cache.append(&refs(&lines(0..5))).unwrap();
    cache.save().unwrap();
    cache.append(&refs(&lines(5..8))).unwrap();
    // The app stops before saving again.
    std::mem::forget(cache);
    std::fs::remove_file(dir.join("lock")).unwrap();
    let cache = RemoteCache::open(&dir, "srv-1", target(), 100).unwrap();
    assert_eq!(cache.lines(), 8);
}

#[test]
fn a_broken_meta_is_a_cache_with_no_lines() {
    let root = tempfile::tempdir().unwrap();
    let dir = dir_for(root.path(), "srv-1", &target());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("meta.json"), "{ not json").unwrap();
    let cache = RemoteCache::open(&dir, "srv-1", target(), 10).unwrap();
    assert_eq!(cache.lines(), 0);
}

/// The cache's lock file in `dir`, locked as another app window holds it.
fn hold_lock(dir: &std::path::Path) -> std::fs::File {
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lock")).unwrap();
    file.try_lock().unwrap();
    file
}

#[test]
fn another_running_app_holds_the_cache() {
    let root = tempfile::tempdir().unwrap();
    let dir = dir_for(root.path(), "srv-1", &target());
    std::fs::create_dir_all(&dir).unwrap();
    // Another app window holds the cache's lock file.
    let _other = hold_lock(&dir);
    let err = RemoteCache::open(&dir, "srv-1", target(), 10).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::WouldBlock);
}

#[test]
fn files_and_commands_have_their_own_folders() {
    let root = std::path::Path::new("/c");
    let a = dir_for(root, "srv:1", &target());
    let b = dir_for(root, "srv:1", &CacheTarget::Command { command: "kubectl logs -f api".into() });
    assert_ne!(a, b);
    assert!(b.file_name().unwrap().to_string_lossy().starts_with("cmd-"));
    assert_eq!(a.parent().unwrap().file_name().unwrap(), "srv_1");
}

/// The segments read as one source by a Line Index (task 1.2).
#[test]
fn a_line_index_reads_the_segments_end_to_end() {
    use log_core::index::file::IndexedFile;
    use log_core::index::{ByteSource, HandleBudget};
    use std::sync::Arc;
    let root = tempfile::tempdir().unwrap();
    let dir = dir_for(root.path(), "srv-1", &target());
    let mut cache = RemoteCache::open(&dir, "srv-1", target(), 7).unwrap();
    let text: Vec<String> = (0..40).map(|i| format!("2026-09-05 10:00:{:02} [INFO] [api] line {i}", i % 60)).collect();
    cache.begin_generation(101).unwrap();
    cache.append(&refs(&text[20..])).unwrap();
    cache.prepend(0, &refs(&text[..20])).unwrap();
    let (chain, starts) = cache.chain(HandleBudget::shared()).unwrap();
    assert_eq!(starts, [(0, 81)]);
    let file = IndexedFile::index_now(Arc::new(chain) as Arc<dyn ByteSource>, Default::default()).unwrap();
    assert_eq!(file.len(), 40);
    let mut got = Vec::new();
    file.raw_lines(0..40, &mut |_, line, _| got.push(line.to_string()));
    assert_eq!(got, text);
}

// ── Cleanup (tasks 8 and 10.1) ──────────────────────────────────────────────

use log_core::remote::cache;
use std::collections::HashSet;

/// A cache of `n` lines of about 100 bytes for `path`.
fn cache_of(root: &std::path::Path, path: &str, n: usize) -> std::path::PathBuf {
    let target = CacheTarget::File { path: path.into() };
    let dir = dir_for(root, "srv-1", &target);
    let mut c = RemoteCache::open(&dir, "srv-1", target, 1_000).unwrap();
    let l: Vec<String> = (0..n).map(|i| format!("{i:>99}")).collect();
    c.append(&refs(&l)).unwrap();
    dir
}

#[test]
fn the_sweep_keeps_only_the_caches_of_open_tabs() {
    let root = tempfile::tempdir().unwrap();
    let kept = cache_of(root.path(), "/a.log", 10);
    let unused = cache_of(root.path(), "/b.log", 10);
    let in_use: HashSet<_> = [kept.clone()].into();
    assert_eq!(cache::sweep(root.path(), &in_use), 1);
    assert!(kept.is_dir() && !unused.exists());
    // No open tab shows any (the app quits): the Server's folder goes too.
    cache::sweep(root.path(), &HashSet::new());
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn a_folder_that_is_not_a_cache_is_never_removed() {
    let root = tempfile::tempdir().unwrap();
    let dir = cache_of(root.path(), "/a.log", 10);
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    assert!(cache::remove(&dir).is_err());
    assert_eq!(cache::sweep(root.path(), &HashSet::new()), 0);
    assert!(dir.join("notes.txt").exists());
}

#[test]
fn a_cache_another_app_window_uses_is_left() {
    let root = tempfile::tempdir().unwrap();
    let dir = cache_of(root.path(), "/a.log", 10);
    // Another app window holds the cache's lock file.
    let _other = hold_lock(&dir);
    assert_eq!(cache::sweep(root.path(), &HashSet::new()), 0);
    assert!(dir.is_dir());
}

#[test]
fn a_cache_with_no_meta_is_listed_and_removed_like_any() {
    let root = tempfile::tempdir().unwrap();
    let dir = cache_of(root.path(), "/a.log", 10);
    std::fs::remove_file(dir.join(cache::META_FILE)).unwrap();
    let found = cache::list(root.path());
    assert_eq!(found.len(), 1);
    assert!(!cache::has_lines(&dir), "read as no cache");
    assert_eq!(cache::sweep(root.path(), &HashSet::new()), 1);
}


/// Every line of `chain`, top to bottom.
fn read_all(chain: &log_core::index::ChainSource) -> Vec<String> {
    use log_core::index::ByteSource as _;
    let text = String::from_utf8(chain.read_range(0, chain.len().unwrap() as usize).unwrap()).unwrap();
    text.lines().map(str::to_string).collect()
}

/// A segment cut away while a reader still holds it open is removed later
/// (Windows refuses to remove an open file), and the lines read from the
/// cache stay right meanwhile (live-remote-cache, Risks).
#[test]
fn a_segment_held_open_while_cut_goes_later_and_reads_stay_right() {
    use log_core::index::{ByteSource as _, DiskSource, HandleBudget};
    let root = tempfile::tempdir().unwrap();
    let dir = dir_for(root.path(), "srv-1", &target());
    let mut cache = RemoteCache::open(&dir, "srv-1", target(), 10).unwrap();
    cache.append(&refs(&lines(0..30))).unwrap();
    let first = cache.segment_paths()[0].1.clone();
    // A reader of the old Line Index has the first segment open.
    let reader = DiskSource::on_demand(first.clone(), HandleBudget::shared());
    assert!(reader.len().unwrap() > 0);
    cache.drop_top(12).unwrap();
    let (chain, _) = cache.chain(HandleBudget::shared()).unwrap();
    assert_eq!(read_all(&chain), lines(12..30));
    // The reader lets go; whatever was left goes now.
    reader.release();
    cache.retry_removals();
    assert_eq!(cache.pending_removals(), 0);
    assert!(!first.exists());
    // New lines never land in a file waiting to go.
    cache.drop_top(18).unwrap();
    cache.append(&refs(&lines(30..33))).unwrap();
    let (chain, _) = cache.chain(HandleBudget::shared()).unwrap();
    assert_eq!(read_all(&chain), lines(30..33));
}

/// Lines after the last Checkpoint are dropped from the bottom, and the
/// cache reads on as before (live-remote-cache decision 5).
#[test]
fn drop_bottom_cuts_across_segments() {
    let root = tempfile::tempdir().unwrap();
    let dir = dir_for(root.path(), "srv-1", &target());
    let mut cache = RemoteCache::open(&dir, "srv-1", target(), 10).unwrap();
    let text = lines(0..25);
    let lens: Vec<u32> = text.iter().map(|l| l.len() as u32 + 1).collect();
    cache.append_with(&refs(&text), &lens).unwrap();
    cache.drop_bottom(7).unwrap();
    assert_eq!(held(&cache), lines(0..18));
    assert_eq!(cache.lens_of(0), lens[..18]);
    cache.append_with(&refs(&lines(18..20)), &lens[18..20]).unwrap();
    assert_eq!(held(&cache), lines(0..20));
    let (chain, _) = cache.chain(log_core::index::HandleBudget::shared()).unwrap();
    assert_eq!(read_all(&chain), lines(0..20));
}
