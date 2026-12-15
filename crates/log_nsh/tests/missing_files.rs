//! A Log Space whose files are gone (headless, `nsh-testing`): a file deleted
//! since the space was read opens as "Missing" with the other file's lines
//! shown; Locate… reads it from where it is now, keeping its place and name;
//! an Unpacked File deleted since is "Missing" too and is not unpacked again;
//! an Archive Entry saved by an older version is unpacked beside its Archive
//! when its Log Space opens (saved as an Unpacked File), or is "Missing" when
//! the Archive is gone. Its own test binary: no file comes from the command line.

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
fn missing_files_are_marked_located_and_old_archive_entries_become_unpacked_files() {
    let root = std::env::temp_dir().join(format!("log_nsh_missing_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // Canonical: the app compares paths of Archives and their Unpacked Files as the disk names them.
    let root = { std::fs::create_dir_all(&root).unwrap(); std::fs::canonicalize(&root).unwrap() };
    let dir = root.join("payment");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("api.log"), "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n").unwrap();
    std::fs::write(dir.join("worker.log"), "2026-12-08 10:00:03.000 WARN wk two\n").unwrap();
    let cfg = root.join("cfg");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };

    let mut app = start();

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

    // An Archive: unpacked beside itself, its Unpacked File is a local file.
    let gz = root.join("batch.log.gz");
    write_gz(&gz, b"2026-12-08 11:00:01.000 INFO batch a\n2026-12-08 11:00:02.000 INFO batch b\n2026-12-08 11:00:03.000 INFO batch c\n");
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &gz.display().to_string()).unwrap();
    settle(&mut app, 200);
    app.submit("id:pk-input").unwrap();
    wait_for_text(&mut app, "3 lines");
    assert!(shows(&app, "id:space-2"), "{:?}", texts(&app));
    let unpacked = root.join("batch.log");
    assert!(unpacked.is_file(), "unpacked beside the Archive");

    // The Unpacked File is deleted while no tab reads it: it is "Missing" like
    // any local file, and it is not unpacked again.
    app.press("id:close-tab-2").unwrap();
    settle(&mut app, 200);
    std::fs::remove_file(&unpacked).unwrap();
    app.press("id:space-2").unwrap();
    settle(&mut app, 1000);
    assert!(shows(&app, "id:missing-2"), "{:?}", texts(&app));
    assert!(!unpacked.exists() && gz.exists(), "nothing unpacked again, the Archive untouched");
    drop(app);

    // A Log Space saved by an older version holds Archive Entries. Opened, the
    // entry of an Archive that is still there is unpacked beside it and the
    // Log Space is saved with that Unpacked File; the entry of an Archive
    // that is gone is "Missing", still kept as it was.
    let tar = root.join("logs.tar");
    write_tar(&tar, &[("var/log/a.log", b"2026-12-08 12:00:01.000 INFO old one\n2026-12-08 12:00:02.000 INFO old two\n")]);
    let vanished = root.join("vanished.tar.gz");
    let old = |archive: &Path, inner: &str| serde_json::json!({ "ArchiveEntry": { "archive": archive, "inner": inner } });
    let saved = serde_json::json!({
        "version": 1,
        "spaces": [
            { "id": 1, "name": "old", "kind": "Static", "sources": [old(&tar, "var/log/a.log")], "names": ["a.log"] },
            { "id": 2, "name": "lost", "kind": "Static", "sources": [old(&vanished, "b.log")], "names": ["b.log"] }
        ],
        "tabs": [{ "space": 1, "part": null }, { "space": 2, "part": null }],
        "active": 0
    });
    std::fs::write(cfg.join("spaces.json"), saved.to_string()).unwrap();
    let mut app = start();
    wait_for_text(&mut app, "2 lines");
    assert!(!shows(&app, "id:missing-1") && !has(&app, "Missing") && texts(&app).join("|").contains("old two"), "{:?}", texts(&app));
    let unpacked = find(&root.join("logs"), "a.log").expect("a.log unpacked beside logs.tar, in logs/");
    assert_eq!(std::fs::read_to_string(&unpacked).unwrap().lines().count(), 2);
    assert!(tar.exists(), "the Archive is untouched");
    settle(&mut app, 900);
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("spaces.json")).unwrap()).unwrap();
    assert_eq!(v["spaces"][0]["sources"][0]["Local"], unpacked.display().to_string(), "saved as an Unpacked File: {v}");
    assert!(v["spaces"][0]["sources"][0].get("ArchiveEntry").is_none(), "{v}");

    app.press("id:space-2").unwrap();
    settle(&mut app, 1000);
    assert!(shows(&app, "id:missing-2"), "{:?}", texts(&app));
    settle(&mut app, 900);
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cfg.join("spaces.json")).unwrap()).unwrap();
    assert_eq!(v["spaces"][1]["sources"][0]["ArchiveEntry"]["inner"], "b.log", "kept as it was: {v}");

    let _ = std::fs::remove_dir_all(&root);
}

fn start() -> Headless {
    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);
    app
}

/// The first file called `name` below `dir`.
fn find(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find(&p, name) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n == name) {
            return Some(p);
        }
    }
    None
}

/// A tar file of `files`, written by hand (ustar headers).
fn write_tar(path: &Path, files: &[(&str, &[u8])]) {
    let mut out = Vec::new();
    for (name, content) in files {
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[100..108].copy_from_slice(b"0000644\0");
        h[108..116].copy_from_slice(b"0000000\0");
        h[116..124].copy_from_slice(b"0000000\0");
        h[124..136].copy_from_slice(format!("{:011o}\0", content.len()).as_bytes());
        h[136..148].copy_from_slice(b"00000000000\0");
        h[148..156].copy_from_slice(b"        ");
        h[156] = b'0';
        h[257..265].copy_from_slice(b"ustar\x0000");
        let sum: u32 = h.iter().map(|&b| b as u32).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(content);
        out.resize(out.len().next_multiple_of(512), 0);
    }
    out.extend_from_slice(&[0u8; 1024]);
    std::fs::write(path, out).unwrap();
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
