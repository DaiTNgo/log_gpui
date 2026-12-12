//! A Log Space whose files are gone (headless, `nsh-testing`): a file deleted
//! since the space was read opens as "Missing" with the other file's lines
//! shown; Locate… reads it from where it is now, keeping its place and name;
//! an Archive Entry gone from the archive cache is unpacked again from its
//! Archive. Its own test binary: no file comes from the command line. Needs
//! the `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits until `t` shows (files are read off the UI thread).
fn wait_for_text(app: &mut Headless, t: &str) {
    for _ in 0..60 {
        if has(app, t) {
            return;
        }
        settle(app, 50);
    }
    panic!("{t:?} never showed: {:?}", texts(app));
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).collect()
}

#[test]
fn missing_files_are_marked_located_and_archive_entries_unpacked_again() {
    let root = std::env::temp_dir().join(format!("log_nsh_missing_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("payment");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("api.log"), "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n").unwrap();
    std::fs::write(dir.join("worker.log"), "2026-12-08 10:00:03.000 WARN wk two\n").unwrap();
    let cfg = root.join("cfg");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);

    // "payment": api.log and worker.log.
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &format!("{}/", dir.display())).unwrap();
    settle(&mut app, 200);
    app.press("id:pk-file-api.log").unwrap();
    app.press("id:pk-file-worker.log").unwrap();
    settle(&mut app, 200);
    app.press("id:pk-open").unwrap();
    wait_for_text(&mut app, "3 lines");

    // worker.log is deleted while no tab reads the space; opened again, the
    // view shows api.log's lines and worker.log is "Missing", in its place.
    app.press("id:close-tab-1").unwrap();
    settle(&mut app, 200);
    std::fs::remove_file(dir.join("worker.log")).unwrap();
    app.press("id:space-1").unwrap();
    wait_for_text(&mut app, "2 lines");
    assert!(shows(&app, "id:missing-1-1") && has(&app, "Missing"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:missing-1-0"), "{:?}", texts(&app));
    assert!(texts(&app).join("|").contains("api one"), "{:?}", texts(&app));

    // Its menu: Locate… and Remove from Log Space.
    app.right_click("id:space-1-file-1").unwrap();
    settle(&mut app, 100);
    let items = menu(&app);
    assert!(items.iter().any(|l| l == "Locate…") && items.iter().any(|l| l == "Remove from Log Space"), "menu: {items:?}");

    // Locate… picks /…/moved/worker.log: read from there, same place and name.
    let moved = root.join("moved");
    std::fs::create_dir_all(&moved).unwrap();
    std::fs::write(moved.join("worker.log"), "2026-12-08 10:00:03.000 WARN wk two\n2026-12-08 10:00:04.000 INFO wk four\n").unwrap();
    app.on_pick_paths(vec![moved.join("worker.log")]).unwrap();
    app.choose_menu_item("Locate…").unwrap();
    wait_for_text(&mut app, "4 lines");
    assert!(!shows(&app, "id:missing-1-1") && !has(&app, "Missing"), "{:?}", texts(&app));
    assert!(texts(&app).join("|").contains("wk four"), "{:?}", texts(&app));
    let all = texts(&app);
    let joined = all.join("|");
    let (api, worker) = (joined.find("api.log").unwrap(), joined.find("worker.log").unwrap());
    assert!(api < worker && shows(&app, "id:space-1-file-1"), "kept its place: {joined}");

    // An Archive: its entry is unpacked into the archive cache.
    let gz = root.join("batch.log.gz");
    write_gz(&gz, b"2026-12-08 11:00:01.000 INFO batch a\n2026-12-08 11:00:02.000 INFO batch b\n2026-12-08 11:00:03.000 INFO batch c\n");
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &gz.display().to_string()).unwrap();
    settle(&mut app, 200);
    app.submit("id:pk-input").unwrap();
    wait_for_text(&mut app, "3 lines");
    assert!(shows(&app, "id:space-2"), "{:?}", texts(&app));

    // The archive cache is cleared while no tab reads it: opened again, the
    // entry is unpacked again, not "Missing".
    app.press("id:close-tab-2").unwrap();
    settle(&mut app, 200);
    let cache = cfg.join("archive-cache");
    assert!(cache.is_dir());
    std::fs::remove_dir_all(&cache).unwrap();
    app.press("id:space-2").unwrap();
    wait_for_text(&mut app, "3 lines");
    assert!(!shows(&app, "id:missing-2") && !has(&app, "Missing"), "{:?}", texts(&app));
    assert!(texts(&app).join("|").contains("batch b"), "{:?}", texts(&app));

    // The Archive gone too: now the entry is "Missing".
    app.press("id:close-tab-2").unwrap();
    settle(&mut app, 200);
    std::fs::remove_dir_all(&cache).unwrap();
    std::fs::remove_file(&gz).unwrap();
    app.press("id:space-2").unwrap();
    settle(&mut app, 1000);
    assert!(shows(&app, "id:missing-2"), "{:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}

/// A gzip file of `data` written by hand (one stored block): no compression crate needed.
fn write_gz(path: &Path, data: &[u8]) {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    out.push(1);
    let len = data.len() as u16;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(data);
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    out.extend_from_slice(&(!c).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    std::fs::write(path, out).unwrap();
}
