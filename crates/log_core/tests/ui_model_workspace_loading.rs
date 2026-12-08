//! Local files read in the background (`ui_model::workspace::loading`): from
//! the old `file_load_test.rs` and `reading_tail_test.rs` of `log_gpui`, what
//! does not need the whole app. The cases that go through `create_log_space`
//! and a tab switch stay in the old files until `AppModel` is in the core.

use log_core::index::HandleBudget;
use log_core::index::indexing::{IndexOptions, Indexed};
use log_core::ui_model::workspace::loading::{
    FileLoad, LoadModel, Progress, QueuedLoad, TAIL_ROWS, index_file, read_failure, read_tail_while_indexing,
};
use log_core::workspace::log_space::LogFile;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

fn text(name: &str, lines: usize) -> String {
    (0..lines).map(|i| format!("2026-09-05 10:{:02}:{:02} [INFO] [API] {name} line {i}\n", i / 60 % 60, i % 60)).collect()
}

fn file_at(dir: &Path, name: &str, body: &str) -> LogFile {
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    let mut file = LogFile::new(format!("id-{name}"), name.to_string());
    file.path = Some(path.to_string_lossy().into_owned());
    file
}

fn ids(files: &[&LogFile]) -> HashSet<String> {
    files.iter().map(|f| f.file_id.clone()).collect()
}

/// A read of `file` as `start_queued_loads` starts it: its tail first, when live.
fn load_of(file: &LogFile, live: bool) -> FileLoad {
    let cancel = Arc::new(AtomicBool::new(false));
    let options = IndexOptions::default();
    let tail = live.then(|| read_tail_while_indexing(file.path.as_deref().unwrap(), &options, &cancel, HandleBudget::shared()));
    FileLoad { name: file.display_name.clone(), progress: Progress::Indexed(Arc::new(Indexed::default())), tail, again: false, cancel }
}

#[test]
fn a_file_is_read_through_its_line_index() {
    let dir = tempfile::tempdir().unwrap();
    let file = file_at(dir.path(), "a.log", &text("a", 500));
    let cancel = AtomicBool::new(false);
    let parsed = index_file(file.path.as_deref().unwrap(), IndexOptions::default(), Arc::default(), HandleBudget::shared(), &cancel)
        .expect("not cancelled")
        .expect("readable");
    assert_eq!(parsed.indexed.as_ref().unwrap().len(), 500);
    assert!(parsed.load_error.is_none());
}

#[test]
fn a_cancelled_read_gives_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = file_at(dir.path(), "a.log", &text("a", 500));
    let cancel = AtomicBool::new(true);
    let read = index_file(file.path.as_deref().unwrap(), IndexOptions::default(), Arc::default(), HandleBudget::shared(), &cancel);
    assert!(read.is_none());
}

#[test]
fn a_file_that_cannot_be_read_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone.log");
    let cancel = AtomicBool::new(false);
    let err = index_file(gone.to_str().unwrap(), IndexOptions::default(), Arc::default(), HandleBudget::shared(), &cancel)
        .unwrap()
        .err()
        .expect("missing");
    let mut file = LogFile::new("id".into(), "gone.log".into());
    file.path = Some(gone.to_string_lossy().into_owned());
    let notice = read_failure(&file, &err);
    assert!(notice.ends_with("gone.log was not found"), "{notice}");
    assert!(notice.contains(&*gone.to_string_lossy()), "a file is named by its path");

    let other = std::io::Error::other("disk on fire");
    assert_eq!(read_failure(&file, &other), format!("Could not read {}: disk on fire", gone.display()));
}

#[test]
fn an_archive_entry_is_named_by_its_display_name() {
    let mut file = LogFile::new("id".into(), "app.log".into());
    file.path = Some("/tmp/logs.tar.gz".into());
    file.entry = Some("dir/app.log".into());
    let e = std::io::Error::from(std::io::ErrorKind::NotFound);
    assert_eq!(read_failure(&file, &e), "app.log was not found");
}

#[test]
fn a_load_tells_how_far_it_is_and_stops_when_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let file = file_at(dir.path(), "a.log", &text("a", 10));
    let load = load_of(&file, false);
    assert_eq!(load.percent(), 0, "nothing indexed, size unknown");
    assert_eq!(load.label(), "a.log");
    assert!(!load.is_unpacking());
    let cancel = load.cancel.clone();
    drop(load);
    assert!(cancel.load(Ordering::Acquire), "dropping a read stops it");

    let unpacking = FileLoad {
        name: "b.log".into(),
        progress: Progress::Unpacking { read: Arc::new(5.into()), total: 10 },
        tail: None,
        again: false,
        cancel: Arc::default(),
    };
    assert_eq!(unpacking.percent(), 50);
    assert_eq!(unpacking.label(), "b.log (unpacking)");
    assert!(unpacking.indexed().is_none());
}

#[test]
fn a_file_is_queued_once_unless_it_is_read_or_being_read() {
    let dir = tempfile::tempdir().unwrap();
    let file = file_at(dir.path(), "a.log", &text("a", 3));
    let mut loads = LoadModel::default();
    loads.queue_file_load(&file, false);
    loads.queue_file_load(&file, false);
    assert_eq!(loads.queue.len(), 1);
    assert!(loads.is_queued_or_read(&file.file_id));

    let read = file_at(dir.path(), "b.log", &text("b", 3));
    loads.queue_file_load(&read, true);
    assert!(!loads.is_queued_or_read(&read.file_id), "a parsed file is not read again");

    let mut no_path = LogFile::new("np".into(), "np".into());
    no_path.path = None;
    loads.queue_file_load(&no_path, false);
    assert_eq!(loads.queue.len(), 1, "a file with no path on disk is not queued");
}

#[test]
fn archive_entries_are_unpacked_in_one_pass_per_archive() {
    let entry = |id: &str, archive: &str| {
        let mut f = LogFile::new(id.into(), id.into());
        f.path = Some(archive.into());
        f.entry = Some(id.into());
        f
    };
    let mut loads = LoadModel::default();
    loads.queue_archive_entry(&entry("a", "x.tar.gz"), false);
    loads.queue_archive_entry(&entry("b", "x.tar.gz"), false);
    loads.queue_archive_entry(&entry("c", "y.zip"), false);
    loads.queue_archive_entry(&entry("a", "x.tar.gz"), false);
    assert_eq!(loads.archive_queue.len(), 2);
    assert_eq!(loads.archive_queue[0].1.len(), 2, "a.tar.gz's entries go together, none twice");
    assert!(loads.is_queued_or_read("c"));
}

#[test]
fn reading_again_replaces_a_read_under_way() {
    let dir = tempfile::tempdir().unwrap();
    let file = file_at(dir.path(), "a.log", &text("a", 3));
    let mut loads = LoadModel::default();
    let load = load_of(&file, false);
    let cancel = load.cancel.clone();
    loads.insert(file.file_id.clone(), load);
    loads.queue.push(QueuedLoad { file: file.clone(), read_path: "old".into() });
    loads.queue_read_again(&file);
    assert!(cancel.load(Ordering::Acquire), "the read under way stops");
    assert!(loads.is_empty());
    assert_eq!(loads.queue.len(), 1);
    assert_eq!(loads.queue[0].read_path, file.path.clone().unwrap());
}

#[test]
fn only_what_the_open_tab_shows_counts_as_reading() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (file_at(dir.path(), "a.log", &text("a", 3)), file_at(dir.path(), "b.log", &text("b", 3)));
    let mut loads = LoadModel::default();
    loads.insert(a.file_id.clone(), load_of(&a, false));
    loads.insert(b.file_id.clone(), load_of(&b, false));
    assert!(loads.is_reading(&ids(&[&a])));
    assert!(!loads.is_reading(&HashSet::new()));
    assert_eq!(loads.reading(&ids(&[&a, &b])), [("a.log".to_string(), 0), ("b.log".to_string(), 0)], "by name");
    assert_eq!(loads.filter_read_so_far(true, &ids(&[&a])), Some(0));
    assert_eq!(loads.filter_read_so_far(false, &ids(&[&a])), None, "the rows show");

    // The other tab is shown: the reads of files it does not show stop.
    loads.queue.push(QueuedLoad { file: b.clone(), read_path: "b".into() });
    loads.archive_queue.push(("x.zip".into(), vec![b.clone()]));
    loads.drop_dormant(&ids(&[&a]));
    assert_eq!(loads.keys().collect::<Vec<_>>(), [&a.file_id]);
    assert!(loads.queue.is_empty() && loads.archive_queue.is_empty());
}

#[test]
fn a_live_file_shows_its_last_lines_while_it_is_indexed() {
    let dir = tempfile::tempdir().unwrap();
    let file = file_at(dir.path(), "big.log", &text("a", 3000));
    let mut loads = LoadModel::default();
    loads.insert(file.file_id.clone(), load_of(&file, true));
    let shown = ids(&[&file]);
    let tail = loads.reading_tail(true, &shown);
    assert!(!tail.is_empty() && tail.len() <= TAIL_ROWS);
    assert_eq!(tail.last().unwrap().raw_line.as_str(), "2026-09-05 10:49:59 [INFO] [API] a line 2999");
    assert!(tail.windows(2).all(|w| w[0].timestamp <= w[1].timestamp));
    assert!(loads.reading_tail(false, &shown).is_empty(), "the rows show once the file is read");
}

#[test]
fn the_last_lines_of_several_files_show_by_time_with_their_file() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (file_at(dir.path(), "a.log", &text("a", 100)), file_at(dir.path(), "b.log", &text("b", 50)));
    let mut loads = LoadModel::default();
    loads.insert(a.file_id.clone(), load_of(&a, true));
    loads.insert(b.file_id.clone(), load_of(&b, true));
    let tail = loads.reading_tail(true, &ids(&[&a, &b]));
    assert_eq!(tail.len(), 150);
    assert!(tail.windows(2).all(|w| w[0].timestamp <= w[1].timestamp));
    assert_eq!(tail.last().unwrap().source.as_deref(), Some("a.log"));
}

#[test]
fn a_static_file_shows_no_last_lines() {
    let dir = tempfile::tempdir().unwrap();
    let file = file_at(dir.path(), "big.log", &text("a", 3000));
    let mut loads = LoadModel::default();
    loads.insert(file.file_id.clone(), load_of(&file, false));
    assert!(loads.reading_tail(true, &ids(&[&file])).is_empty());
}
