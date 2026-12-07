//! Archive Entries unpacked to disk (openspec change `line-offset-index`,
//! group 10): written once to the archive cache, read like local files,
//! removed with their Log Space and swept at start.

mod common;

use gpui::TestAppContext;
use log_gpui::archive::ArchiveError;
use log_gpui::archive_cache::{dir_of, entry_path};
use log_gpui::workspace::log_space::{ImportSource, LogSpaceKind};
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






#[gpui::test]
fn an_archive_entry_is_read_from_its_unpacked_file_and_goes_with_its_space(cx: &mut TestAppContext) {
    let mut h = common::open_app(cx);
    let archive = h.dir.path().join("logs.tar.gz");
    tar_gz(&archive, &[("app.log", b"2026-09-05 10:00:00 [INFO] [a] one\n2026-09-05 10:00:01 [WARN] [a] two\n")]);
    let source = ImportSource::Entry { archive: archive.to_string_lossy().into_owned(), entry: "app.log".into() };
    h.view.update(&mut h.cx, |app, cx| {
        app.create_log_space("Bundle", LogSpaceKind::Static, &[source], cx);
    });
    h.cx.run_until_parked();
    let (root, space_id) = h.view.read_with(&h.cx, |app, _| {
        assert_eq!(app.model.workspace.view.len(), 2);
        let project = app.model.workspace.workspace_state.active_project().unwrap();
        let space = project.working_set.active_tab().unwrap().target.space_id().unwrap().to_string();
        (app.archive_cache_root_for_test(), space)
    });
    let unpacked = entry_path(&dir_of(&root, &archive).unwrap(), "app.log");
    assert!(unpacked.is_file(), "the entry was unpacked to disk");

    h.view.update(&mut h.cx, |app, cx| {
        app.request_delete_log_space(&space_id, cx);
        app.accept_confirm(cx);
    });
    assert!(!unpacked.exists(), "deleting the Log Space removes the unpacked file");
}


/// The `.part` files in an Archive's folder: entries cut off.
fn parts_in(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| d.filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "part")).count())
}

fn bundle(h: &mut common::Harness, archive: &Path, entries: &[&str]) {
    let sources: Vec<ImportSource> = entries
        .iter()
        .map(|e| ImportSource::Entry { archive: archive.to_string_lossy().into_owned(), entry: (*e).into() })
        .collect();
    h.view.update(&mut h.cx, |app, cx| {
        app.create_log_space("Bundle", LogSpaceKind::Static, &sources, cx);
    });
}

#[gpui::test]
fn archive_entries_are_unpacked_and_read_in_the_background(cx: &mut TestAppContext) {
    let mut h = common::open_app(cx);
    let archive = h.dir.path().join("logs.tar.gz");
    tar_gz(&archive, &[
        ("a.log", b"2026-09-05 10:00:00 [INFO] [a] one\n"),
        ("b.log", b"2026-09-05 10:00:01 [INFO] [b] two\n"),
        ("c.log", b"2026-09-05 10:00:02 [INFO] [c] three\n"),
    ]);
    bundle(&mut h, &archive, &["a.log", "b.log", "c.log"]);
    h.view.read_with(&h.cx, |app, _| {
        assert!(app.is_reading(), "unpacked in the background");
        assert!(app.model.workspace.parsed_files.is_empty(), "nothing read on the UI thread");
        assert!(app.model.workspace.loads.values().all(|l| l.is_unpacking()));
    });
    // Asked again meanwhile: no second unpacking.
    h.view.update(&mut h.cx, |app, cx| app.rebuild_open_view_keeping_position(cx));
    h.view.read_with(&h.cx, |app, _| assert!(app.model.workspace.archive_queue.is_empty()));
    h.cx.run_until_parked();
    h.view.read_with(&h.cx, |app, _| {
        assert_eq!(app.model.workspace.view.len(), 3);
        assert!(!app.is_reading());
        assert!(app.model.workspace.notice.is_none(), "{:?}", app.model.workspace.notice);
    });
}

#[gpui::test]
fn a_damaged_archive_reads_as_empty_with_a_notice(cx: &mut TestAppContext) {
    let mut h = common::open_app(cx);
    let archive = h.dir.path().join("logs.tar.gz");
    std::fs::write(&archive, b"\x1f\x8bnot really gzip").unwrap();
    bundle(&mut h, &archive, &["a.log"]);
    h.cx.run_until_parked();
    h.view.read_with(&h.cx, |app, _| {
        assert_eq!(app.model.workspace.view.len(), 0);
        assert!(app.model.workspace.notice.is_some(), "the failure is told");
        assert!(!app.is_reading());
    });
}

#[gpui::test]
fn leaving_the_tab_stops_the_unpacking(cx: &mut TestAppContext) {
    let mut h = common::open_app(cx);
    let archive = h.dir.path().join("logs.tar.gz");
    tar_gz(&archive, &[("a.log", b"2026-09-05 10:00:00 [INFO] [a] one\n")]);
    bundle(&mut h, &archive, &["a.log"]);
    let other = h.dir.path().join("other.log");
    std::fs::write(&other, "2026-09-05 10:00:00 [INFO] other\n").unwrap();
    let source = ImportSource::Disk(other.to_string_lossy().into_owned());
    h.view.update(&mut h.cx, |app, cx| app.create_log_space("Other", LogSpaceKind::Static, &[source], cx));
    h.view.read_with(&h.cx, |app, _| {
        assert!(app.model.workspace.loads.values().all(|l| !l.is_unpacking()), "the Archive's read went with its tab");
    });
    h.cx.run_until_parked();
    let root = h.view.read_with(&h.cx, |app, _| app.archive_cache_root_for_test());
    assert_eq!(parts_in(&dir_of(&root, &archive).unwrap()), 0, "no part of an entry is left");
}
