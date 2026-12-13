//! Archive Entries unpacked to disk (openspec change `line-offset-index`,
//! group 10): written once to the archive cache, removed with their Log Space
//! and swept at start. The plain tests of the old `log_gpui` file of the same
//! name (task 3.2 of migrate-to-native-shell); what needs the app is still there.

use log_core::archive::{ArchiveError, ArchiveKind, detect};
use log_core::archive_cache::{dir_of, entry_path, remove_entry, sweep, unpack};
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

// disk-writes 06: opening every entry lists and unpacks in the same pass.

use log_core::archive::list;
use log_core::archive_cache::{Unpacking, unpack_all, unpack_all_with};
use std::sync::atomic::Ordering;

/// Log lines that do not pack to nothing: the Archive is well over a read buffer.
fn lines(n: usize) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    (0..n)
        .flat_map(|i| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            format!("2026-09-05 10:00:00 [INFO] line {i} {x:016x}\n").into_bytes()
        })
        .collect()
}

fn gz(path: &Path, content: &[u8]) {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(content).unwrap();
    std::fs::write(path, encoder.finish().unwrap()).unwrap();
}

/// The first half of the Archive only: cut off while it was copied.
fn cut(path: &Path, keep: f64) {
    let bytes = std::fs::read(path).unwrap();
    std::fs::write(path, &bytes[..(bytes.len() as f64 * keep) as usize]).unwrap();
}

fn files_in(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| d.count())
}

#[test]
fn a_lone_gz_is_read_once_to_list_and_unpack_it() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("app.log.gz"));
    let content = lines(50_000);
    gz(&archive, &content);
    let size = std::fs::metadata(&archive).unwrap().len();
    assert!(size > 256 * 1024, "{size}");

    let how = Unpacking::default();
    let out = unpack_all_with(&root, &archive, ArchiveKind::Gz, 1 << 30, &how).unwrap();
    assert_eq!(how.read.load(Ordering::Relaxed), size, "the Archive's bytes, once");
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].0, "app.log", "named as `list` names it");
    assert_eq!(out[0].0, list(&archive, ArchiveKind::Gz).unwrap()[0].name);
    assert!(std::fs::read(out[0].1.as_ref().unwrap()).unwrap() == content);

    // Unpacked before: the Archive is not read at all.
    let how = Unpacking::default();
    let again = unpack_all_with(&root, &archive, ArchiveKind::Gz, 1 << 30, &how).unwrap();
    assert_eq!(how.read.load(Ordering::Relaxed), 0);
    assert_eq!(again[0].1.as_ref().unwrap(), out[0].1.as_ref().unwrap());
}

#[test]
fn a_tar_gz_with_several_entries_is_read_once() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("logs.tar.gz"));
    let (a, b) = (lines(30_000), lines(40_000));
    tar_gz(&archive, &[("a.log", &a), ("__MACOSX/._a.log", b"fork"), ("dir/.DS_Store", b"finder"), ("dir/b.log", &b), ("c.log", b"three\n")]);
    let size = std::fs::metadata(&archive).unwrap().len();
    assert!(size > 256 * 1024, "{size}");

    let how = Unpacking::default();
    let out = unpack_all_with(&root, &archive, ArchiveKind::TarGz, 1 << 30, &how).unwrap();
    let read = how.read.load(Ordering::Relaxed);
    // Once: all of it but what may follow the tar's end marker, never twice.
    assert!(read <= size && read + 64 * 1024 >= size, "{read} of {size} bytes read");
    let names: Vec<&str> = out.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["a.log", "dir/b.log", "c.log"]);
    let listed: Vec<String> = list(&archive, ArchiveKind::TarGz).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, listed, "the entries `list` gives, in its order");
    assert!(std::fs::read(out[0].1.as_ref().unwrap()).unwrap() == a);
    assert!(std::fs::read(out[1].1.as_ref().unwrap()).unwrap() == b);
    assert_eq!(std::fs::read(out[2].1.as_ref().unwrap()).unwrap(), b"three\n");
    // Where `unpack` puts them: the picker's ticked entries share the files.
    let dir = dir_of(&root, &archive).unwrap();
    assert_eq!(out[1].1.as_ref().unwrap(), &entry_path(&dir, "dir/b.log"));
    assert_eq!(files_in(&dir), 3);

    // An entry unpacked before is not written again.
    std::fs::write(entry_path(&dir, "a.log"), b"kept\n").unwrap();
    let again = unpack_all(&root, &archive, ArchiveKind::TarGz, 1 << 30).unwrap();
    assert_eq!(std::fs::read(again[0].1.as_ref().unwrap()).unwrap(), b"kept\n");
}

#[test]
fn a_zip_gives_the_entries_list_gives() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("b.zip"));
    zip(&archive, &[("x.log", b"zipped\n"), ("__MACOSX/._x.log", b"fork"), ("dir/y.log", b"too\n")]);
    let out = unpack_all(&root, &archive, ArchiveKind::Zip, 1 << 20).unwrap();
    let names: Vec<&str> = out.iter().map(|(n, _)| n.as_str()).collect();
    let listed: Vec<String> = list(&archive, ArchiveKind::Zip).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, listed);
    assert_eq!(std::fs::read(out[1].1.as_ref().unwrap()).unwrap(), b"too\n");
}

#[test]
fn a_damaged_archive_fails_and_leaves_no_entry() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("cache");

    let archive = d.path().join("app.log.gz");
    gz(&archive, &lines(50_000));
    cut(&archive, 0.5);
    let out = unpack_all(&root, &archive, ArchiveKind::Gz, 1 << 30);
    assert!(matches!(out, Err(ArchiveError::Damaged(_))), "{out:?}");
    assert_eq!(files_in(&dir_of(&root, &archive).unwrap()), 0, "no file, not even a part");

    // Cut in its second entry: the first one, whole, goes too.
    let archive = d.path().join("logs.tar.gz");
    tar_gz(&archive, &[("a.log", &lines(2_000)), ("b.log", &lines(50_000))]);
    cut(&archive, 0.75);
    assert_eq!(detect(&archive), Some(ArchiveKind::TarGz));
    let out = unpack_all(&root, &archive, ArchiveKind::TarGz, 1 << 30);
    assert!(matches!(out, Err(ArchiveError::Damaged(_))), "{out:?}");
    assert_eq!(files_in(&dir_of(&root, &archive).unwrap()), 0);
}

#[test]
fn an_archive_with_no_files_gives_no_entry() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("empty.tar.gz"));
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Directory);
    header.set_size(0);
    header.set_mode(0o755);
    header.set_cksum();
    builder.append_data(&mut header, "logs/", &[][..]).unwrap();
    gz(&archive, &builder.into_inner().unwrap());
    assert_eq!(detect(&archive), Some(ArchiveKind::TarGz));
    assert!(unpack_all(&root, &archive, ArchiveKind::TarGz, 1 << 20).unwrap().is_empty());
    assert_eq!(files_in(&root), 0);
}

#[test]
fn unpacking_every_entry_keeps_the_limit_and_stops_when_cancelled() {
    let d = tempfile::tempdir().unwrap();
    let (root, archive) = (d.path().join("cache"), d.path().join("logs.tar.gz"));
    tar_gz(&archive, &[("big.log", &[b'x'; 4096]), ("b.log", b"two\n")]);
    let dir = dir_of(&root, &archive).unwrap();

    let how = Unpacking::default();
    how.cancel.store(true, Ordering::Release);
    assert!(matches!(unpack_all_with(&root, &archive, ArchiveKind::TarGz, 1 << 20, &how), Err(ArchiveError::Cancelled)));
    assert_eq!(files_in(&dir), 0);

    // Over the limit: that entry alone fails, nothing of it is kept.
    let out = unpack_all(&root, &archive, ArchiveKind::TarGz, 1024).unwrap();
    assert!(matches!(out[0].1, Err(ArchiveError::TooLarge)));
    assert_eq!(std::fs::read(out[1].1.as_ref().unwrap()).unwrap(), b"two\n");
    assert_eq!(files_in(&dir), 1);
}

/// disk-writes 06: opening every entry of a compressed log of ~300 MB, the
/// old way (`list`, then `unpack`) and in one pass (`unpack_all`).
/// `cargo test --release -p log_core --test archive_cache_test one_pass_probe -- --ignored --nocapture`
#[test]
#[ignore]
fn one_pass_probe() {
    use std::time::Instant;
    let d = tempfile::tempdir().unwrap();
    let content = lines(5_000_000);
    let (gz_path, tgz_path) = (d.path().join("big.log.gz"), d.path().join("big.tar.gz"));
    gz(&gz_path, &content);
    let half = content.len() / 2;
    tar_gz(&tgz_path, &[("a.log", &content[..half]), ("b.log", &content[half..])]);
    for (archive, kind) in [(&gz_path, ArchiveKind::Gz), (&tgz_path, ArchiveKind::TarGz)] {
        let size = std::fs::metadata(archive).unwrap().len();
        let mut times = Vec::new();
        for run in 0..3 {
            let root = d.path().join(format!("two-{run}"));
            let t = Instant::now();
            let entries = list(archive, kind).unwrap();
            let listed = t.elapsed();
            let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
            unpack(&root, archive, kind, &names, 8 << 30).unwrap();
            let two = t.elapsed();
            std::fs::remove_dir_all(&root).unwrap();
            let root = d.path().join(format!("one-{run}"));
            let t = Instant::now();
            let out = unpack_all(&root, archive, kind, 8 << 30).unwrap();
            let one = t.elapsed();
            assert_eq!(out.len(), names.len());
            std::fs::remove_dir_all(&root).unwrap();
            times.push((two, listed, one));
        }
        let (two, listed, one) = times.into_iter().min_by_key(|t| t.2).unwrap();
        println!(
            "{}: {:.0} MB packed, {:.0} MB unpacked; list then unpack {two:.2?} (list alone {listed:.2?}); one pass {one:.2?}",
            archive.file_name().unwrap().to_string_lossy(),
            size as f64 / 1e6,
            content.len() as f64 / 1e6,
        );
    }
}
