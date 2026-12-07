//! Open in full in the real `AppView`, against a local sshd (see
//! `remote_hub_test.rs`): `SSH_TEST_DIR`, `SSH_TEST_PORT`. Skipped when unset.

mod common;

use common::Harness;
use gpui::TestAppContext;
use log_gpui::app::full_read::{Destination, FullReadRequest};
use log_gpui::remote::compress::Compression;
use log_gpui::remote::full_read::GenerationPlan;
use log_gpui::remote::{AuthMethod, Server};
use std::time::{Duration, Instant};

/// Lines a Remote Copy holds, read through its Line Index.
fn held(parsed: &log_gpui::space_view::ParsedFile) -> usize {
    parsed.indexed.as_ref().map_or(0, |f| f.len())
}

fn ssh() -> Option<(String, u16, String)> {
    let dir = std::env::var("SSH_TEST_DIR").ok()?;
    Some((
        format!("{dir}/userkey"),
        std::env::var("SSH_TEST_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(2222),
        std::env::var("USER").ok()?,
    ))
}

fn add_server(h: &mut Harness, name: &str) -> String {
    let (key, port, user) = ssh().unwrap();
    let mut server = Server::new(name, "127.0.0.1", &user, AuthMethod::Key { path: key });
    server.port = port;
    h.view.update(&mut h.cx, |app, _| {
        let id = app.model.sources.remote.servers.save(server).unwrap();
        *app.model.sources.remote.shared_servers.lock().unwrap() = app.model.sources.remote.servers.clone();
        id
    })
}

fn wait_for(h: &mut Harness, mut done: impl FnMut(&log_gpui::app::AppView) -> bool) {
    h.cx.executor().allow_parking();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        h.cx.run_until_parked();
        let finished = h.view.update(&mut h.cx, |app, cx| {
            if let Some(request) = app.model.sources.remote.host_prompts.pop_front() {
                let _ = request.reply.send(true);
            }
            app.pump_live(cx);
            done(app)
        });
        if finished {
            return;
        }
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn stamp(i: u32) -> String {
    format!("2026-10-19 {:02}:{:02}:{:02} INFO line {i}\n", i / 3600, i / 60 % 60, i % 60)
}

fn plan(dir: &std::path::Path, distance: u32, name: &str) -> GenerationPlan {
    let path = dir.join(name);
    let size = std::fs::metadata(&path).unwrap().len();
    GenerationPlan {
        distance,
        name: name.into(),
        path: path.to_string_lossy().to_string(),
        size,
        modified: None,
        compression: Compression::None,
        start_byte: None,
        skip_lines: 0,
        older_dropped: false,
    }
}

#[gpui::test]
fn open_in_full_makes_an_imported_space_with_a_copy_that_opens_again(cx: &mut TestAppContext) {
    if ssh().is_none() {
        return;
    }
    let mut h = common::open_app(cx);
    let server_id = add_server(&mut h, "web1");
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("app.log"), (100..160).map(stamp).collect::<String>()).unwrap();
    std::fs::write(root.path().join("app.log.1"), (0..100).map(stamp).collect::<String>()).unwrap();
    let path = root.path().join("app.log").to_string_lossy().to_string();
    let request = FullReadRequest {
        server_id,
        server_name: "web1".into(),
        path: path.clone(),
        generations: vec![plan(root.path(), 1, "app.log.1"), plan(root.path(), 0, "app.log")],
        start: None,
        to: None,
        start_text: None,
        to_text: None,
        destination: Destination::NewSpace("Checkout (full)".into()),
        limit_lines: 2_000_000,
        replace: None,
    };
    let file_id = h.view.update(&mut h.cx, |app, cx| app.start_full_read(request, cx)).unwrap();
    wait_for(&mut h, |app| app.model.sources.live.copy_reads.is_empty());

    h.view.read_with(&h.cx, |app, _| {
        assert_eq!(app.model.workspace.view.len(), 160);
        assert!(!app.model.sources.live.follow, "opens with Follow off");
        let space = last_space(app);
        assert_eq!(space.name, "Checkout (full)");
        let file = space.file(&file_id).unwrap();
        assert!(file.is_remote_copy() && file.display_name == format!("web1:{path}"));
        assert_eq!(file.generation, 1);
        // The first row is line 1 of `app.log.1`; the file's own first line
        // follows with a Break between.
        assert_eq!(app.rows_snapshot()[0].index, 1);
        assert!(app.rows_snapshot()[100].break_before.is_some());
        assert_eq!(app.rows_snapshot()[100].index, 1);
    });

    // Reopening reads the folder, with no connection involved.
    h.view.update(&mut h.cx, |app, _| {
        app.model.workspace.parsed_files.remove(&file_id);
        let file = last_space(app).file(&file_id).unwrap().clone();
        app.ensure_copy_loaded(&file);
        let parsed = app.model.workspace.parsed_files.get(&file_id).unwrap();
        assert_eq!(held(parsed), 160);
        assert!(parsed.load_error.is_none());
        assert_eq!(last_space(app).file(&file_id).unwrap().generation, 1);
    });
}

#[gpui::test]
fn cancel_keeps_the_lines_and_ends_with_a_break(cx: &mut TestAppContext) {
    if ssh().is_none() {
        return;
    }
    let mut h = common::open_app(cx);
    let server_id = add_server(&mut h, "web1");
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("app.log"), (0..400_000).map(|i| stamp(i % 80_000)).collect::<String>()).unwrap();
    let path = root.path().join("app.log").to_string_lossy().to_string();
    let request = FullReadRequest {
        server_id,
        server_name: "web1".into(),
        path,
        generations: vec![plan(root.path(), 0, "app.log")],
        start: None,
        to: None,
        start_text: None,
        to_text: None,
        destination: Destination::NewSpace("Big (full)".into()),
        limit_lines: 2_000_000,
        replace: None,
    };
    let file_id = h.view.update(&mut h.cx, |app, cx| app.start_full_read(request, cx)).unwrap();
    h.view.update(&mut h.cx, |app, _| app.set_copy_reads_paused_for_test(&file_id, true));
    h.view.update(&mut h.cx, |app, _| {
        app.cancel_copy_read(&file_id);
        app.set_copy_reads_paused_for_test(&file_id, false);
    });
    wait_for(&mut h, |app| app.model.sources.live.copy_reads.is_empty());
    h.view.read_with(&h.cx, |app, _| {
        let parsed = app.model.workspace.parsed_files.get(&file_id).unwrap();
        let last = parsed.indexed.as_ref().and_then(|f| f.len().checked_sub(1).and_then(|n| f.entry(n)));
        if let Some(last) = last {
            let mark = last.break_after.as_ref().expect("a Break below the last line");
            assert_eq!(mark.label, "read cancelled");
        }
        assert!(held(parsed) < 400_000);
    });
}

fn last_space(app: &log_gpui::app::AppView) -> &log_gpui::workspace::log_space::LogSpace {
    app.model.workspace.workspace_state.active_project().unwrap().log_spaces.last().unwrap()
}

#[gpui::test]
fn removing_the_copy_deletes_its_folder_and_orphans_are_swept(cx: &mut TestAppContext) {
    if ssh().is_none() {
        return;
    }
    let mut h = common::open_app(cx);
    let server_id = add_server(&mut h, "web1");
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("app.log"), (0..50).map(stamp).collect::<String>()).unwrap();
    let request = FullReadRequest {
        server_id,
        server_name: "web1".into(),
        path: root.path().join("app.log").to_string_lossy().to_string(),
        generations: vec![plan(root.path(), 0, "app.log")],
        start: None,
        to: None,
        start_text: None,
        to_text: None,
        destination: Destination::NewSpace("Copy".into()),
        limit_lines: 2_000_000,
        replace: None,
    };
    let file_id = h.view.update(&mut h.cx, |app, cx| app.start_full_read(request, cx)).unwrap();
    wait_for(&mut h, |app| app.model.sources.live.copy_reads.is_empty());
    let (space_id, dir) = h.view.read_with(&h.cx, |app, _| {
        let space = last_space(app);
        (space.id.clone(), std::path::PathBuf::from(space.file(&file_id).unwrap().copy.clone().unwrap()))
    });
    assert!(dir.join("gen-0.log").exists());
    // A folder nobody holds is swept.
    let orphan = log_gpui::remote::copy::create_dir(dir.parent().unwrap()).unwrap();
    let swept = h.view.read_with(&h.cx, |app, _| log_gpui::remote::copy::sweep(&app.copies_root_for_test(), &app.copy_dirs_in_use_for_test()));
    assert_eq!(swept, 1);
    assert!(!orphan.exists() && dir.exists());
    h.view.update(&mut h.cx, |app, cx| app.remove_file_from_space(&space_id, &file_id, cx));
    assert!(!dir.exists());
}

fn red() -> log_gpui::palette::HighlightColor {
    log_gpui::palette::HighlightColor::palette(log_gpui::palette::Hue::Red, log_gpui::palette::Shade::Medium)
}

#[gpui::test]
fn reload_replaces_the_copy_and_keeps_only_markers_on_unchanged_lines(cx: &mut TestAppContext) {
    if ssh().is_none() {
        return;
    }
    let mut h = common::open_app(cx);
    let server_id = add_server(&mut h, "web1");
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("app.log");
    std::fs::write(&file, (0..100).map(stamp).collect::<String>()).unwrap();
    let request = FullReadRequest {
        server_id,
        server_name: "web1".into(),
        path: file.to_string_lossy().to_string(),
        generations: vec![plan(root.path(), 0, "app.log")],
        start: None,
        to: None,
        start_text: None,
        to_text: None,
        destination: Destination::NewSpace("Again".into()),
        limit_lines: 2_000_000,
        replace: None,
    };
    let file_id = h.view.update(&mut h.cx, |app, cx| app.start_full_read(request, cx)).unwrap();
    wait_for(&mut h, |app| app.model.sources.live.copy_reads.is_empty());
    // Markers on line 5 (will stay the same) and line 50 (will change).
    let old_dir = h.view.update(&mut h.cx, |app, _| {
        let project = app.model.workspace.workspace_state.active_project_mut().unwrap();
        let space = project.log_spaces.last_mut().unwrap();
        let f = space.file_mut(&file_id).unwrap();
        let (l5, l50) = (stamp(4).trim_end().to_string(), stamp(49).trim_end().to_string());
        assert!(f.paint_marker(5, &l5, 0..4, red()));
        assert!(f.paint_marker(50, &l50, 0..4, red()));
        f.copy.clone().unwrap()
    });
    // The server file grows by 20 lines and line 50 changes.
    let mut text: Vec<String> = (0..100).map(|i| stamp(i).trim_end().to_string()).collect();
    text[49] = "2026-10-19 00:00:49 WARN something else".into();
    text.extend((100..120).map(|i| stamp(i).trim_end().to_string()));
    std::fs::write(&file, text.join("\n") + "\n").unwrap();
    h.view.update(&mut h.cx, |app, cx| app.reload_copy(&file_id, cx));
    wait_for(&mut h, |app| app.model.sources.live.copy_reads.is_empty() && app.model.workspace.parsed_files.get(&file_id).is_some_and(|p| held(p) == 120));
    h.view.read_with(&h.cx, |app, _| {
        let f = last_space(app).file(&file_id).unwrap();
        let new_dir = f.copy.clone().unwrap();
        assert_ne!(new_dir, old_dir);
        assert!(!std::path::Path::new(&old_dir).exists());
        assert!(std::path::Path::new(&new_dir).join("gen-0.log").exists());
        let lines: Vec<usize> = f.markers.iter().map(|m| m.line).collect();
        assert_eq!(lines, [5]);
        assert_eq!(app.model.workspace.notice.as_deref(), Some("1 Marker no longer matches the file"));
    });
}

#[gpui::test]
fn a_remote_copy_does_not_follow_the_server_until_reloaded(cx: &mut TestAppContext) {
    if ssh().is_none() {
        return;
    }
    let mut h = common::open_app(cx);
    let server_id = add_server(&mut h, "web1");
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("app.log");
    std::fs::write(&file, (0..50).map(stamp).collect::<String>()).unwrap();
    let request = FullReadRequest {
        server_id,
        server_name: "web1".into(),
        path: file.to_string_lossy().to_string(),
        generations: vec![plan(root.path(), 0, "app.log")],
        start: None,
        to: None,
        start_text: None,
        to_text: None,
        destination: Destination::NewSpace("Copy".into()),
        limit_lines: 2_000_000,
        replace: None,
    };
    let file_id = h.view.update(&mut h.cx, |app, cx| app.start_full_read(request, cx)).unwrap();
    wait_for(&mut h, |app| app.model.sources.live.copy_reads.is_empty());
    std::fs::write(&file, (0..100).map(stamp).collect::<String>()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    wait_for(&mut h, |_| Instant::now() > deadline);
    h.view.read_with(&h.cx, |app, _| {
        assert!(app.model.sources.live.sources.is_empty(), "nothing follows the server");
        assert!(!app.active_space_is_live());
        assert_eq!(held(&app.model.workspace.parsed_files[&file_id]), 50);
    });
    h.view.update(&mut h.cx, |app, cx| app.reload_copy(&file_id, cx));
    wait_for(&mut h, |app| app.model.sources.live.copy_reads.is_empty() && app.model.workspace.parsed_files.get(&file_id).is_some_and(|p| held(p) == 100));
}

fn estimate_ready(app: &log_gpui::app::AppView) -> bool {
    app.model.sources.remote
        .full_dialog
        .as_ref()
        .is_some_and(|d| matches!(d.estimate, log_gpui::app::open_in_full::EstimateState::Ready { .. }))
}

fn remote_space(h: &mut Harness, server_id: &str, path: &str) -> String {
    let (sid, path) = (server_id.to_string(), path.to_string());
    h.view
        .update(&mut h.cx, |app, cx| {
            app.create_remote_log_space("Checkout", vec![(sid, "web1".into(), path)], vec![], vec![], cx)
        })
        .unwrap()
}

#[gpui::test]
fn the_dialog_lists_rotated_files_estimates_and_opens_the_ticked_ones(cx: &mut TestAppContext) {
    if ssh().is_none() {
        return;
    }
    let mut h = common::open_app(cx);
    let server_id = add_server(&mut h, "web1");
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("app.log"), (100..160).map(stamp).collect::<String>()).unwrap();
    std::fs::write(root.path().join("app.log.1"), (0..100).map(stamp).collect::<String>()).unwrap();
    let path = root.path().join("app.log").to_string_lossy().to_string();
    let space_id = remote_space(&mut h, &server_id, &path);
    h.view.update(&mut h.cx, |app, cx| app.open_in_full_space(&space_id, cx));
    wait_for(&mut h, estimate_ready);
    h.view.read_with(&h.cx, |app, _| {
        let d = app.model.sources.remote.full_dialog.as_ref().unwrap();
        assert_eq!(d.files.len(), 1);
        assert_eq!(d.files[0].rotated.len(), 1);
        assert_eq!(d.files[0].rotated[0].name, "app.log.1");
        // Nothing but the file itself is ticked.
        assert_eq!(d.files[0].ticked, [false]);
        assert_eq!(d.new_name, "Checkout (full)");
    });
    h.view.update(&mut h.cx, |app, cx| app.toggle_full_rotated(0, 0, cx));
    wait_for(&mut h, estimate_ready);
    h.view.update(&mut h.cx, |app, cx| app.confirm_open_in_full(cx));
    wait_for(&mut h, |app| app.model.sources.live.copy_reads.is_empty() && app.model.workspace.view.len() == 160);
    h.view.read_with(&h.cx, |app, _| {
        assert!(app.model.sources.remote.full_dialog.is_none());
        let space = last_space(app);
        assert_eq!(space.name, "Checkout (full)");
        assert_eq!(space.kind, log_gpui::workspace::log_space::LogSpaceKind::Static);
        assert_eq!(space.files.len(), 1);
    });
}

#[gpui::test]
fn above_the_limit_the_dialog_waits_for_a_choice_and_newest_reads_less(cx: &mut TestAppContext) {
    if ssh().is_none() {
        return;
    }
    let mut h = common::open_app(cx);
    let server_id = add_server(&mut h, "web1");
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("app.log"), (0..5_000).map(stamp).collect::<String>()).unwrap();
    let path = root.path().join("app.log").to_string_lossy().to_string();
    let space_id = remote_space(&mut h, &server_id, &path);
    h.view.update(&mut h.cx, |app, _| app.model.sources.live.full_read_limit = 1_000);
    h.view.update(&mut h.cx, |app, cx| app.open_in_full_space(&space_id, cx));
    wait_for(&mut h, estimate_ready);
    h.view.read_with(&h.cx, |app, _| {
        assert!(app.model.sources.remote.full_dialog.as_ref().unwrap().over_limit(app.model.sources.live.full_read_limit));
    });
    // Open does nothing while over the limit.
    h.view.update(&mut h.cx, |app, cx| app.confirm_open_in_full(cx));
    h.view.read_with(&h.cx, |app, _| assert!(app.model.sources.remote.full_dialog.is_some()));
    h.view.update(&mut h.cx, |app, cx| app.full_read_newest(cx));
    wait_for(&mut h, |app| app.model.sources.live.copy_reads.is_empty() && !app.model.workspace.view.is_empty());
    h.view.read_with(&h.cx, |app, _| {
        assert!(app.model.workspace.view.len() <= 1_000 && app.model.workspace.view.len() > 800, "{}", app.model.workspace.view.len());
        let first = &app.rows_snapshot()[0];
        let top = first.break_before.as_ref().expect("a Break saying older lines were not read");
        assert_eq!(top.kind, log_gpui::live::BreakKind::OlderNotRead);
        // The numbers are the real ones in the file: the end of 5,000 lines.
        assert_eq!(app.rows_snapshot().last().unwrap().index, 5_000);
    });
}

#[gpui::test]
fn download_offers_rotated_files_keeps_them_compressed_and_opens_them_as_archives(cx: &mut TestAppContext) {
    use std::io::Write;
    if ssh().is_none() {
        return;
    }
    let mut h = common::open_app(cx);
    let server_id = add_server(&mut h, "web1");
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("app.log"), (10..20).map(stamp).collect::<String>()).unwrap();
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all((0..10).map(stamp).collect::<String>().as_bytes()).unwrap();
    std::fs::write(root.path().join("app.log.1.gz"), enc.finish().unwrap()).unwrap();
    let path = root.path().join("app.log").to_string_lossy().to_string();
    let space_id = remote_space(&mut h, &server_id, &path);
    let file_id = h.view.read_with(&h.cx, |app, _| {
        app.model.workspace.workspace_state.active_project().unwrap().log_space(&space_id).unwrap().files[0].file_id.clone()
    });
    h.view.update(&mut h.cx, |app, cx| app.download_file(&space_id, &file_id, cx));
    wait_for(&mut h, |app| app.model.sources.remote.download_options.is_some());
    h.view.read_with(&h.cx, |app, _| {
        let o = app.model.sources.remote.download_options.as_ref().unwrap();
        assert_eq!(o.rotated[0].len(), 1);
        assert_eq!(o.rotated[0][0].name, "app.log.1.gz");
        assert_eq!(o.ticked[0], [false]);
    });
    h.view.update(&mut h.cx, |app, cx| app.toggle_download_rotated(0, 0, cx));
    // Skip the folder dialog: start the download as the confirm would.
    let (files, extras) = h.view.update(&mut h.cx, |app, _| {
        let o = app.model.sources.remote.download_options.take().unwrap();
        let folder = log_gpui::remote::browse::dirname(&path);
        let extras = vec![(o.files[0].remote.as_ref().unwrap().server_id.clone(), log_gpui::remote::browse::join(&folder, &o.rotated[0][0].name))];
        (o.files, extras)
    });
    let target = tempfile::tempdir().unwrap();
    let dir = target.path().to_path_buf();
    h.view.update(&mut h.cx, |app, cx| app.start_download("Checkout".into(), files, extras, dir.clone(), cx));
    wait_for(&mut h, |app| app.model.sources.remote.download.as_ref().is_some_and(|d| d.outcome.is_some()));
    assert!(dir.join("app.log").exists());
    // Kept compressed, not unpacked.
    let kept = std::fs::read(dir.join("app.log.1.gz")).unwrap();
    assert_eq!(&kept[..2], &[0x1f, 0x8b]);
    h.view.update(&mut h.cx, |app, cx| app.finish_download(true, cx));
    h.view.read_with(&h.cx, |app, _| {
        let space = last_space(app);
        assert_eq!(space.files.len(), 2);
        let gz = space.files.iter().find(|f| f.entry.is_some()).expect("the .gz is an Archive Entry");
        assert_eq!(gz.entry.as_deref(), Some("app.log.1"));
    });
}
