//! Archive Entries unpacked to disk (openspec change `line-offset-index`,
//! group 10): written once to the archive cache, removed with their Log Space
//! and swept at start. The plain tests of the old `log_gpui` file of the same
//! name (task 3.2 of migrate-to-native-shell); what needs the app is still there.

use log_core::archive::{ArchiveError, ArchiveKind, detect};
use log_core::archive_cache::{Room, Unpacking, dir_of, entry_path, is_no_space, last_use, make_room, remove_entry, set_last_use, size, sweep, touch, unpack, unpack_within};
use std::collections::HashMap;
use std::collections::HashSet;
use std::io::Write;
use std::path::Path;

fn tar_gz(path: &Path, files: &[(&str, &[u8])]) {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, content) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, name, *content).unwrap();
    }
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&builder.into_inner().unwrap()).unwrap();
    std::fs::write(path, encoder.finish().unwrap()).unwrap();
}

fn zip(path: &Path, files: &[(&str, &[u8])]) {
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, content) in files {
        writer.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap();
}

#[test]
fn entries_unpack_in_one_pass_and_once() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("logs.tar.gz"));
    tar_gz(&archive, &[("a.log", b"one\n"), ("dir/b.log", b"two\n"), ("c.log", b"three\n")]);
    let kind = detect(&archive).unwrap();
    let out = unpack(&root, &archive, kind, &["a.log", "dir/b.log", "missing.log"], 1 << 20).unwrap();
    let a = out["a.log"].as_ref().unwrap();
    assert_eq!(std::fs::read(a).unwrap(), b"one\n");
    assert_eq!(std::fs::read(out["dir/b.log"].as_ref().unwrap()).unwrap(), b"two\n");
    assert!(matches!(out["missing.log"], Err(ArchiveError::NotFound)));
    assert!(!dir_of(&root, &archive).unwrap().join("c.log").exists(), "only what was asked for");

    // Asked again, the file on disk is the answer: nothing is unpacked.
    std::fs::write(a, b"kept\n").unwrap();
    let again = unpack(&root, &archive, kind, &["a.log"], 1 << 20).unwrap();
    assert_eq!(std::fs::read(again["a.log"].as_ref().unwrap()).unwrap(), b"kept\n");
}

#[test]
fn zip_and_a_lone_gz_unpack_too() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("cache");
    let z = d.path().join("b.zip");
    zip(&z, &[("x.log", b"zipped\n")]);
    let out = unpack(&root, &z, ArchiveKind::Zip, &["x.log"], 1 << 20).unwrap();
    assert_eq!(std::fs::read(out["x.log"].as_ref().unwrap()).unwrap(), b"zipped\n");

    let gz = d.path().join("app.log.gz");
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(b"gzipped\n").unwrap();
    std::fs::write(&gz, encoder.finish().unwrap()).unwrap();
    let out = unpack(&root, &gz, ArchiveKind::Gz, &["app.log"], 1 << 20).unwrap();
    assert_eq!(std::fs::read(out["app.log"].as_ref().unwrap()).unwrap(), b"gzipped\n");
}

#[test]
fn an_entry_over_the_limit_leaves_nothing() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("big.tar.gz"));
    tar_gz(&archive, &[("big.log", &[b'x'; 4096])]);
    let out = unpack(&root, &archive, ArchiveKind::TarGz, &["big.log"], 1024).unwrap();
    assert!(matches!(out["big.log"], Err(ArchiveError::TooLarge)));
    let dir = dir_of(&root, &archive).unwrap();
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "no file, not even a part");
}

#[test]
fn a_changed_archive_unpacks_again() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("logs.tar.gz"));
    tar_gz(&archive, &[("a.log", b"old\n")]);
    let before = dir_of(&root, &archive).unwrap();
    unpack(&root, &archive, ArchiveKind::TarGz, &["a.log"], 1 << 20).unwrap();
    tar_gz(&archive, &[("a.log", b"newer content\n")]);
    assert_ne!(dir_of(&root, &archive).unwrap(), before);
    let out = unpack(&root, &archive, ArchiveKind::TarGz, &["a.log"], 1 << 20).unwrap();
    assert_eq!(std::fs::read(out["a.log"].as_ref().unwrap()).unwrap(), b"newer content\n");
}

#[test]
fn the_sweep_clears_cut_off_entries_and_unused_folders() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("logs.tar.gz"));
    tar_gz(&archive, &[("a.log", b"one\n")]);
    unpack(&root, &archive, ArchiveKind::TarGz, &["a.log"], 1 << 20).unwrap();
    let dir = dir_of(&root, &archive).unwrap();
    // The app closed while an entry was being written, and an old folder
    // no Log Space uses.
    std::fs::write(dir.join("0000000000000000.part"), b"cut").unwrap();
    std::fs::create_dir_all(root.join("ffffffffffffffff")).unwrap();
    let in_use: HashSet<_> = [dir.clone()].into();
    assert_eq!(sweep(&root, &in_use), 2);
    assert!(entry_path(&dir, "a.log").exists(), "a whole entry in use stays");
    assert!(!root.join("ffffffffffffffff").exists());
    remove_entry(&root, &archive, "a.log");
    assert!(!dir.exists(), "the folder goes with its last entry");
}

// memory-budget, group 5: unpacked in the background, counted, cancellable.

#[test]
fn an_unpacking_counts_the_archive_read_and_stops_when_cancelled() {
    use log_core::archive_cache::{Unpacking, unpack_with};
    use std::sync::atomic::Ordering;
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("logs.tar.gz"));
    let big: Vec<u8> = (0..200_000).flat_map(|i| format!("2026-09-05 10:00:00 [INFO] line {i}\n").into_bytes()).collect();
    tar_gz(&archive, &[("a.log", &big), ("b.log", b"two\n")]);

    let how = Unpacking::default();
    unpack_with(&root, &archive, ArchiveKind::TarGz, &["a.log"], 1 << 30, &how).unwrap();
    let size = std::fs::metadata(&archive).unwrap().len();
    let read = how.read.load(Ordering::Relaxed);
    assert!(read > 0 && read <= size + 64 * 1024, "{read} of {size} bytes read");

    // Cancelled: nothing of it is kept, no `.part` left.
    let how = Unpacking::default();
    how.cancel.store(true, Ordering::Release);
    let out = unpack_with(&root, &archive, ArchiveKind::TarGz, &["b.log"], 1 << 30, &how);
    assert!(matches!(out, Err(ArchiveError::Cancelled)));
    let dir = dir_of(&root, &archive).unwrap();
    assert_eq!(parts_in(&dir), 0);
    assert!(!entry_path(&dir, "b.log").exists());

    // An entry unpacked before needs no read of the Archive at all.
    let how = Unpacking::default();
    unpack_with(&root, &archive, ArchiveKind::TarGz, &["a.log"], 1 << 30, &how).unwrap();
    assert_eq!(how.read.load(Ordering::Relaxed), 0);
}

/// The `.part` files in an Archive's folder: entries cut off.
fn parts_in(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| d.filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "part")).count())
}

/// Every file below `dir`, however deep.
fn files_below(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().is_dir() {
            out.extend(files_below(&e.path()));
        } else {
            out.push(e.path());
        }
    }
    out
}

fn gz(path: &Path, content: &[u8]) {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(content).unwrap();
    std::fs::write(path, encoder.finish().unwrap()).unwrap();
}

#[test]
fn entries_larger_than_the_free_space_are_refused_and_nothing_is_written() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("logs.zip"));
    zip(&archive, &[("a.log", &[b'a'; 3000]), ("b.log", &[b'b'; 3000])]);
    let declared = HashMap::from([("a.log".to_string(), 3000u64), ("b.log".to_string(), 3000u64)]);
    // 5 KB free: either entry fits, the two do not.
    let free = |_: &Path| Some(5000u64);
    let room = Room { declared: &declared, free: &free, floor: 0, check_every: 1 << 20 };
    let e = unpack_within(&root, &archive, ArchiveKind::Zip, &["a.log", "b.log"], 1 << 20, &Unpacking::default(), &room).unwrap_err();
    assert!(is_no_space(&e), "{e}");
    let note = e.to_string();
    assert!(note.contains("5.9 KB needed") && note.contains("4.9 KB free"), "{note}");
    assert!(files_below(&root).is_empty() && !root.exists(), "nothing is written");

    // With room for both, they unpack.
    let free = |_: &Path| Some(6000u64);
    let room = Room { declared: &declared, free: &free, floor: 0, check_every: 1 << 20 };
    let out = unpack_within(&root, &archive, ArchiveKind::Zip, &["a.log", "b.log"], 1 << 20, &Unpacking::default(), &room).unwrap();
    assert!(out.values().all(|r| r.is_ok()));
}

#[test]
fn the_floor_is_left_free() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("logs.zip"));
    zip(&archive, &[("a.log", &[b'a'; 3000])]);
    let declared = HashMap::from([("a.log".to_string(), 3000u64)]);
    let free = |_: &Path| Some(4000u64);
    let room = Room { declared: &declared, free: &free, floor: 2048, check_every: 1 << 20 };
    let e = unpack_within(&root, &archive, ArchiveKind::Zip, &["a.log"], 1 << 20, &Unpacking::default(), &room).unwrap_err();
    assert!(is_no_space(&e) && e.to_string().contains("2.0 KB is left free"), "{e}");
}

#[test]
fn entries_of_unknown_size_are_refused_when_reached_and_nothing_stays() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("logs.tar.gz"));
    tar_gz(&archive, &[("a.log", &[b'a'; 3000]), ("b.log", &[b'b'; 3000])]);
    // The caller knows no size: each entry is checked when the pass reaches
    // it. The disk has 5 KB less what the cache holds.
    let none = HashMap::new();
    let held = root.clone();
    let free = move |_: &Path| Some(5000u64.saturating_sub(files_below(&held).iter().map(|f| std::fs::metadata(f).map_or(0, |m| m.len())).sum()));
    let room = Room { declared: &none, free: &free, floor: 0, check_every: 1 << 20 };
    let e = unpack_within(&root, &archive, ArchiveKind::TarGz, &["a.log", "b.log"], 1 << 20, &Unpacking::default(), &room).unwrap_err();
    assert!(is_no_space(&e), "{e}");
    let note = e.to_string();
    assert!(note.contains("5.9 KB needed") && note.contains("4.9 KB free"), "{note}");
    assert!(files_below(&root).is_empty(), "the entry that did fit goes too: {:?}", files_below(&root));
}

#[test]
fn a_lone_packed_file_larger_than_the_free_space_stops_and_leaves_nothing() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("app.log.gz"));
    // 1 MB of text packs to a few KB: its size is not known before.
    gz(&archive, &vec![b'x'; 1 << 20]);
    let none = HashMap::new();
    let held = root.clone();
    // A disk of 600 KB, less what the cache holds (the part being written too).
    let free = move |_: &Path| Some((600u64 << 10).saturating_sub(files_below(&held).iter().map(|f| std::fs::metadata(f).map_or(0, |m| m.len())).sum()));
    let room = Room { declared: &none, free: &free, floor: 100 << 10, check_every: 64 << 10 };
    let e = unpack_within(&root, &archive, ArchiveKind::Gz, &["app.log"], 8 << 30, &Unpacking::default(), &room).unwrap_err();
    assert!(is_no_space(&e), "{e}");
    let note = e.to_string();
    assert!(note.contains("not enough disk space: more than") && note.contains("needed, 600 KB free"), "{note}");
    assert!(files_below(&root).is_empty(), "no part of it is left: {:?}", files_below(&root));

    // A file that fits is not stopped.
    let small = d.path().join("small.log.gz");
    gz(&small, &vec![b'y'; 200 << 10]);
    let out = unpack_within(&root, &small, ArchiveKind::Gz, &["small.log"], 8 << 30, &Unpacking::default(), &room).unwrap();
    assert_eq!(std::fs::metadata(out["small.log"].as_ref().unwrap()).unwrap().len(), 200 << 10);
}

/// An entry of `len` bytes in the cache, last used `ago` seconds ago.
fn held(root: &Path, archive: &str, entry: &str, len: usize, ago: u64) -> std::path::PathBuf {
    let path = entry_path(&root.join(archive), entry);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, vec![b'x'; len]).unwrap();
    set_last_use(&path, std::time::SystemTime::now() - std::time::Duration::from_secs(ago));
    path
}

#[test]
fn past_the_limit_entries_go_oldest_use_first_and_what_is_read_stays() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("cache");
    let oldest = held(&root, "a1", "x.log", 1000, 4000);
    let read = held(&root, "a1", "y.log", 1000, 3000);
    let older = held(&root, "a2", "x.log", 1000, 2000);
    let newer = held(&root, "a3", "x.log", 1000, 1000);
    let opened = held(&root, "a4", "x.log", 1000, 0);
    assert_eq!(size(&root), 5000);

    // Within the limit: nothing goes.
    assert!(make_room(&root, 5000, 0, &|_| false).is_empty());

    // 1500 more to come under a limit of 5000: two entries must go. The one
    // a Log Space reads and the Archive just opened stay, though one is old.
    let keep = |p: &Path| p == read || p.starts_with(root.join("a4"));
    let gone = make_room(&root, 5000, 1500, &keep);
    assert_eq!(gone, vec![oldest.clone(), older.clone()]);
    assert!(read.exists() && newer.exists() && opened.exists());
    assert!(!root.join("a2").exists(), "an empty folder goes");
    assert!(root.join("a1").exists());

    // A limit nothing fits in: all that is not kept goes, what is kept stays.
    assert_eq!(make_room(&root, 0, 0, &keep), vec![newer]);
    assert!(read.exists() && opened.exists());
    assert_eq!(size(&root), 2000);
}

#[test]
fn an_entry_used_again_goes_last() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("cache");
    let first = held(&root, "a1", "x.log", 1000, 3000);
    let second = held(&root, "a2", "x.log", 1000, 2000);
    let written = std::fs::metadata(&first).unwrap().modified().unwrap();
    touch(&first);
    assert!(last_use(&first).unwrap() > last_use(&second).unwrap());
    assert_eq!(std::fs::metadata(&first).unwrap().modified().unwrap(), written, "the time it was written is left alone");
    assert_eq!(make_room(&root, 1000, 0, &|_| false), vec![second]);
    assert!(first.exists());
}

#[test]
fn a_file_being_written_is_counted_and_never_taken() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("cache");
    let whole = held(&root, "a1", "x.log", 1000, 100);
    let part = root.join("a1/0123.log.Xy1.part");
    std::fs::write(&part, vec![b'x'; 500]).unwrap();
    assert_eq!(size(&root), 1500);
    assert_eq!(make_room(&root, 0, 0, &|_| false), vec![whole]);
    assert!(part.exists());
}
