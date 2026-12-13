//! Open a copy of files whose Remote Copies a Static Log Space already
//! reads (headless, `nsh-testing`, over a `FakeRemote`: no network): the
//! files are not read from the Device again, the app goes to that Log Space
//! and says so, in whatever order they are picked; when only some are open,
//! the others are read and all open as a new Log Space; once the Log Space
//! is removed and its Undo gone, the file is read again. Its own test
//! binary: the config folder and the fake are per process. Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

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
    for f in files {
        app.press(&format!("id:dev-file-{f}")).unwrap();
    }
    settle(app, 150);
    assert!(has(app, &format!("{} to read: {}", files.len(), files.join(", "))), "ticked in this order: {:?}", texts(app));
    app.press("id:dev-copy").unwrap();
}

fn remove(app: &mut Headless, id: u64) {
    if !shows(app, &format!("id:space-{id}")) {
        app.press("id:dock-spaces").unwrap();
        settle(app, 150);
    }
    app.right_click(&format!("id:space-{id}")).unwrap();
    settle(app, 100);
    app.choose_menu_item("Remove Log Space").unwrap();
    settle(app, 300);
}

#[test]
fn open_a_copy_of_files_already_open_goes_to_their_log_space() {
    let root = std::env::temp_dir().join(format!("log_nsh_open_a_copy_again_{}", std::process::id()));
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

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- Open a copy of app.log: read once, a new Static Log Space.
    open_a_copy(&mut app, &["app.log"]);
    until(&mut app, "the copy opens", |a| has(a, "2 lines") && has(a, "Static · 1 file") && shows(a, "id:tab-1"));
    assert_eq!(read(APP), 1);
    assert_eq!(std::fs::read_to_string(copies.join("app.log")).unwrap(), first);

    // ---- Again, while that Log Space reads the copy (the file grew on the Device meanwhile):
    // no transfer, the Log Space shows, and the note names it.
    fake.put(APP, &format!("{first}{}", line(4, "api")));
    open_a_copy(&mut app, &["app.log"]);
    const ALREADY: &str = "A copy of app.log of prod-2 was already open in the Log Space ";
    until(&mut app, "the note", |a| note(a, ALREADY).is_some());
    let said = note(&app, ALREADY).unwrap();
    assert!(said.ends_with(": not read again.") && said.len() > ALREADY.len() + ": not read again.".len(), "with the Log Space's name: {said}");
    until(&mut app, "its Log Space shows", |a| has(a, "2 lines") && has(a, "Static · 1 file"));
    assert_eq!(read(APP), 1, "not read from the Device again");
    assert_eq!(std::fs::read_to_string(copies.join("app.log")).unwrap(), first, "the copy it reads is not written");
    assert!(shows(&app, "id:tab-1") && !shows(&app, "id:tab-2"), "no second Log Space: {:?}", texts(&app));
    // In the Device tab: one transfer only, and the Done line says the same.
    app.press("id:tab-page-device-prod-2").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, &said) && shows(&app, "id:dev-done-open"), "{:?}", texts(&app));
    app.press("id:dev-panel-transfers").unwrap();
    until(&mut app, "one transfer", |a| has(a, "0 running · 1 done"));
    app.press("id:dev-panel-files").unwrap();
    settle(&mut app, 150);

    // ---- Partly open: worker.log is read, app.log is not, and both open as a new Log Space.
    open_a_copy(&mut app, &["worker.log", "app.log"]);
    until(&mut app, "a new Log Space of both", |a| has(a, "3 lines") && has(a, "Static · 2 files") && shows(a, "id:tab-2"));
    assert_eq!((read(APP), read(WORKER)), (1, 1), "only the file not held yet is read");
    assert_eq!(std::fs::read_to_string(copies.join("app.log")).unwrap(), first, "the copy an open Log Space reads is not written");
    app.press("id:tab-page-device-prod-2").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Opened a copy of worker.log, app.log of prod-2 in a new Static Log Space; app.log already open in a Log Space, not read again."), "{:?}", texts(&app));

    // ---- The same two files picked in the other order: the same Log Space, nothing read.
    open_a_copy(&mut app, &["app.log", "worker.log"]);
    const BOTH: &str = "Copies of app.log, worker.log of prod-2 were already open in the Log Space ";
    until(&mut app, "the note of both", |a| note(a, BOTH).is_some());
    until(&mut app, "the Log Space of both shows", |a| has(a, "3 lines") && has(a, "Static · 2 files"));
    assert_eq!((read(APP), read(WORKER)), (1, 1));
    assert!(!shows(&app, "id:tab-3"), "no third Log Space: {:?}", texts(&app));

    // ---- Both Log Spaces removed and their Undo gone: the copies go, and Open a copy reads the file again.
    remove(&mut app, 2);
    remove(&mut app, 1);
    settle(&mut app, 6500);
    assert!(!shows(&app, "id:undo") && !copies.join("app.log").exists(), "{:?}", texts(&app));
    open_a_copy(&mut app, &["app.log"]);
    until(&mut app, "read again, as it is on the Device now", |a| has(a, "3 lines") && has(a, "Static · 1 file"));
    assert_eq!(read(APP), 2);
    assert!(note(&app, ALREADY).is_none(), "{:?}", texts(&app));

    // ---- Removed, its Undo still there: the copy Undo would show again is not written either.
    fake.put(APP, &first);
    remove(&mut app, 3);
    assert!(shows(&app, "id:undo"), "{:?}", texts(&app));
    open_a_copy(&mut app, &["app.log"]);
    until(&mut app, "opened from the copy that is there", |a| has(a, "3 lines") && has(a, "Static · 1 file"));
    assert_eq!(read(APP), 2, "not read while Undo could bring its Log Space back");
    settle(&mut app, 6500);
    assert!(copies.join("app.log").exists(), "the new Log Space reads it");

    let _ = std::fs::remove_dir_all(&root);
}
