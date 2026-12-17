//! Reload on a Remote Copy (headless, `nsh-testing`, over a `FakeRemote`:
//! no network): its Log Space's menu and its file row's menu offer it; the
//! file is read again from the Device and the Log Space shows the new
//! lines, in place; a read that fails keeps the copy and its lines; a
//! Device not connected is connected quietly for it (no tab opens) and let
//! go afterwards. Its own test binary: the config folder and the fake are
//! per process. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::PathBuf;
use std::sync::Arc;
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

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).collect()
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to 3 s for `f`.
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

fn line(i: usize, who: &str) -> String {
    format!("2026-12-08 10:00:{i:02}.000 INFO {who} line {i}\n")
}

fn seed(root: &PathBuf) {
    let mut servers = ServerStore::default();
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", AuthMethod::Agent { socket: Default::default(), preferred_key: None })).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut d = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    d.default_logs = "/var/log/api/".into();
    store.put("prod-2", &d).unwrap();
}

/// In the Device tab of prod-2: ticks `files` in this order, then Open a copy.
fn open_a_copy(app: &mut Headless, files: &[&str]) {
    if !shows(app, "id:dev-prod-2") {
        app.press("id:dock-devices").unwrap();
        settle(app, 150);
    }
    if shows(app, "id:tab-page-device-prod-2") {
        app.press("id:tab-page-device-prod-2").unwrap();
    } else {
        app.press("id:dev-prod-2").unwrap();
        app.press("id:dev-prod-2").unwrap();
    }
    until(app, "files listed", |a| has(a, "Connected · 38 ms") && shows(a, "id:dev-file-app.log"));
    // A click selects the first, Cmd-click adds the others.
    for (i, f) in files.iter().enumerate() {
        if i == 1 {
            app.hold_keys("mod", true).unwrap();
        }
        app.press(&format!("id:dev-file-{f}")).unwrap();
    }
    app.hold_keys("mod", false).unwrap();
    settle(app, 150);
    assert!(has(app, &format!("{} selected: {}", files.len(), files.join(", "))), "selected in this order: {:?}", texts(app));
    app.press("id:dev-copy").unwrap();
}

/// Right-clicks the row `row` (`space-1`, `space-2-file-0`) in the Log
/// Spaces sidebar: Reload is in its menu, and is chosen.
fn reload(app: &mut Headless, row: &str) {
    if !shows(app, &format!("id:{row}")) {
        app.press("id:dock-spaces").unwrap();
        settle(app, 150);
    }
    app.right_click(&format!("id:{row}")).unwrap();
    settle(app, 100);
    let items = menu(app);
    assert!(items.iter().any(|l| l == "Reload"), "Reload in the menu of {row}: {items:?}");
    app.choose_menu_item("Reload").unwrap();
}

#[test]
fn reload_reads_a_remote_copy_again_in_place() {
    let root = std::env::temp_dir().join(format!("log_nsh_remote_copy_reload_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    const APP: &str = "/var/log/api/app.log";
    const WORKER: &str = "/var/log/api/worker.log";
    let first = format!("{}{}", line(1, "api"), line(2, "api"));
    let fake = FakeRemote::new();
    fake.put(APP, &first);
    fake.put(WORKER, &line(3, "worker"));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);
    let copies = root.join("cfg/device-copies/prod-2/var/log/api");
    let read = |path: &str| fake.downloads.lock().unwrap().iter().filter(|p| *p == path).count();
    let note = |a: &Headless, start: &str| texts(a).into_iter().find(|t| t.starts_with(start));
    let parts = || std::fs::read_dir(&copies).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().ends_with(".part")).count();

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- Open a copy of app.log: a Static Log Space of its 2 lines.
    open_a_copy(&mut app, &["app.log"]);
    until(&mut app, "the copy opens", |a| has(a, "2 lines") && has(a, "Static · 1 file") && shows(a, "id:tab-1"));
    assert_eq!(read(APP), 1);

    // ---- The file grew on the Device; Reload in its Log Space's menu: read
    // again, the new line shows in the same Log Space.
    fake.grow(APP, &line(4, "api"));
    reload(&mut app, "space-1");
    until(&mut app, "the new line shows", |a| has(a, "3 lines") && has(a, "Static · 1 file"));
    assert_eq!(read(APP), 2, "read again from the Device");
    assert_eq!(std::fs::read_to_string(copies.join("app.log")).unwrap(), format!("{first}{}", line(4, "api")));
    until(&mut app, "the note", |a| note(a, "Reloaded app.log from prod-2").is_some());
    assert!(shows(&app, "id:tab-1") && !shows(&app, "id:tab-2"), "the same Log Space: {:?}", texts(&app));
    // A download in the Device's Transfers, like Download.
    app.press("id:tab-page-device-prod-2").unwrap();
    settle(&mut app, 200);
    app.press("id:dev-panel-transfers").unwrap();
    until(&mut app, "the Reload's transfer", |a| has(a, "0 running · 2 done"));
    app.press("id:dev-panel-files").unwrap();
    settle(&mut app, 150);
    app.press("id:tab-1").unwrap();
    settle(&mut app, 200);

    // ---- A read that fails halfway: the copy and its lines stay, no part file is left.
    let kept = std::fs::read_to_string(copies.join("app.log")).unwrap();
    fake.grow(APP, &line(5, "api"));
    fake.cut_reads(true);
    reload(&mut app, "space-1");
    const FAILED: &str = "Could not reload app.log: ";
    until(&mut app, "the failure is said", |a| note(a, FAILED).is_some());
    let said = note(&app, FAILED).unwrap();
    assert!(said.ends_with("the copy it had stays"), "{said}");
    assert_eq!(std::fs::read_to_string(copies.join("app.log")).unwrap(), kept, "the old copy stays");
    assert_eq!(parts(), 0, "no part file left");
    assert!(has(&app, "3 lines") && has(&app, "Static · 1 file"), "the old lines stay: {:?}", texts(&app));
    fake.cut_reads(false);

    // ---- The Device not connected (its tab closed): Reload connects it
    // quietly (no tab opens), reads, and lets it go.
    app.press("id:close-tab-page-device-prod-2").unwrap();
    settle(&mut app, 200);
    let gone = || fake.disconnected.lock().unwrap().iter().filter(|d| *d == "prod-2").count();
    until(&mut app, "the tab's connection ends", |_| gone() == 1);
    reload(&mut app, "space-1");
    until(&mut app, "read over a quiet connection", |a| has(a, "4 lines") && has(a, "Static · 1 file"));
    assert_eq!(read(APP), 3);
    assert!(!shows(&app, "id:tab-page-device-prod-2"), "no Device tab opens: {:?}", texts(&app));
    until(&mut app, "the quiet connection is let go", |_| gone() == 2);

    // ---- A Log Space of two copies: Reload in its menu reads both; a file
    // row's menu reads that file only.
    open_a_copy(&mut app, &["worker.log", "app.log"]);
    until(&mut app, "a Log Space of both", |a| has(a, "5 lines") && has(a, "Static · 2 files") && shows(a, "id:tab-2"));
    let (app_reads, worker_reads) = (read(APP), read(WORKER));
    fake.grow(WORKER, &line(6, "worker"));
    reload(&mut app, "space-2");
    until(&mut app, "both read again", |a| has(a, "6 lines") && has(a, "Static · 2 files"));
    assert_eq!((read(APP), read(WORKER)), (app_reads + 1, worker_reads + 1));
    until(&mut app, "the note of both", |a| note(a, "Reloaded worker.log, app.log from prod-2").is_some() || note(a, "Reloaded app.log, worker.log from prod-2").is_some());

    fake.grow(APP, &line(7, "api"));
    fake.grow(WORKER, &line(8, "worker"));
    let before = read(APP) + read(WORKER);
    reload(&mut app, "space-2-file-0");
    until(&mut app, "one file read again", |a| has(a, "7 lines") && has(a, "Static · 2 files"));
    assert_eq!(read(APP) + read(WORKER), before + 1, "only the file of the row");
    assert!(shows(&app, "id:tab-2") && !shows(&app, "id:tab-3"), "the same Log Space: {:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}
