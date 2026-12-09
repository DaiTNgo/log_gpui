//! The Devices dock and the Device tab (headless, `nsh-testing`), over a
//! `FakeRemote`: no network. Its own test binary: the config folder, the
//! fake and the open path are per process. Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, Device, FakeRemote, Kind, Store};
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

fn has_start(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.starts_with(t))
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

fn seed(root: &PathBuf) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    let mut prod2 = Server::new("prod-2", "10.20.4.12", "deploy", agent.clone());
    prod2.tags = vec!["prod".into(), "api".into()];
    servers.save(prod2).unwrap();
    let mut stg = Server::new("stg-db", "stg-db.ask.internal", "dev", AuthMethod::KeyboardInteractive);
    stg.needs_sign_in_prompt = true;
    stg.tags = vec!["staging".into(), "db".into()];
    servers.save(stg).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();

    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/var/log/api/".into();
    store.put("prod-2", &p2).unwrap();
    let mut pixel = Device::new("pixel-7", Kind::Adb);
    pixel.adb_serial = "R58N123ABC".into();
    pixel.tags = vec!["lab".into(), "android".into()];
    store.put("pixel-7", &pixel).unwrap();
    let mut board = Device::new("board-01", Kind::Serial);
    board.serial_port = "/dev/tty.usbserial-1410".into();
    board.tags = vec!["lab".into()];
    store.put("board-01", &board).unwrap();
}

#[test]
fn devices_dock_and_device_tab() {
    let root = std::env::temp_dir().join(format!("log_nsh_devices_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let fake = FakeRemote::new();
    fake.put("/var/log/api/app.log", "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api two\n");
    fake.put("/var/log/api/worker.log", "2026-12-08 10:00:03.000 WARN worker three\n");
    fake.put("/var/log/api/app.log.1", "old\n");
    fake.put("/var/log/syslog", "boot\n");
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- The Devices dock: one flat list sorted by name, with a filter.
    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);
    let all = texts(&app);
    let pos = |n: &str| all.iter().position(|t| t == n).unwrap_or_else(|| panic!("{n} missing: {all:?}"));
    assert!(pos("board-01") < pos("pixel-7") && pos("pixel-7") < pos("prod-2") && pos("prod-2") < pos("stg-db"), "sorted by name: {all:?}");
    assert!(has(&app, "115200") && has(&app, "USB") && has(&app, "idle"), "short labels: {all:?}");

    app.type_text("id:dev-filter", "lab adb").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "pixel-7") && !has(&app, "board-01") && !has(&app, "prod-2"), "lab adb: {:?}", texts(&app));
    app.clear("id:dev-filter").unwrap();
    app.type_text("id:dev-filter", "10.20.4").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "prod-2") && !has(&app, "stg-db"), "by address: {:?}", texts(&app));
    app.clear("id:dev-filter").unwrap();
    app.type_text("id:dev-filter", "zzz").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "No Device matches “zzz”"), "{:?}", texts(&app));
    app.clear("id:dev-filter").unwrap();
    settle(&mut app, 150);

    // ---- A click opens the Device's tab and connects; its status bar replaces the Log Space's.
    assert!(shows(&app, "id:statusbar"));
    app.press("id:dev-prod-2").unwrap();
    until(&mut app, "connected", |a| has(a, "Connected · 38 ms"));
    assert!(shows(&app, "id:statusbar-device") && !shows(&app, "id:statusbar"), "per-tab status bar");
    assert!(has(&app, "deploy@10.20.4.12"), "address: {:?}", texts(&app));
    assert!(has(&app, "Disconnect"));
    assert!(has(&app, "38 ms"), "the dock row says the latency: {:?}", texts(&app));

    // Files lists the Default Logs' folder.
    until(&mut app, "files listed", |a| has(a, "app.log") && has(a, "worker.log") && has(a, "rotated"));

    // The dock's footer: Files, Transfers, hide; while hidden, the show button is in the status bar.
    assert!(shows(&app, "id:dev-panel-files") && shows(&app, "id:dev-panel-transfers") && shows(&app, "id:dev-hide-dock"));
    assert!(!shows(&app, "id:dev-show-dock"), "one right-dock button at a time");
    app.press("id:dev-panel-transfers").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "No transfers yet. Upload, download or drop files in Files."), "{:?}", texts(&app));
    app.press("id:dev-panel-files").unwrap();
    settle(&mut app, 150);
    app.press("id:dev-hide-dock").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:device-dock") && shows(&app, "id:dev-show-dock"), "hidden");
    app.press("id:dev-show-dock").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:device-dock") && !shows(&app, "id:dev-show-dock"), "shown again");

    // ---- The Shell: a terminal on the login shell (the fake prints a prompt); right-click: Clear, New Shell.
    until(&mut app, "prompt", |a| texts(a).iter().any(|t| t.contains("deploy@prod-2:~$")));
    app.right_click("id:dev-shell").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Clear") && has(&app, "New Shell"), "shell menu: {:?}", texts(&app));
    app.press("id:dev-shell-new").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:dev-shell-menu"));

    // ---- Glob guidance only while a glob is typed; it picks what matches.
    assert!(!shows(&app, "id:dev-glob-hint"));
    app.clear("id:dev-path").unwrap();
    app.type_text("id:dev-path", "/var/log/api/*.log").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:dev-glob-hint"), "{:?}", texts(&app));
    until(&mut app, "glob picks", |a| has(a, "*.log in /var/log/api/ — 2 files now"));

    // The ⋯ menu of a file.
    app.press("id:dev-more-app.log.1").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Follow in a Log Space") && has(&app, "Open a copy") && has(&app, "Download") && has(&app, "Delete…"), "{:?}", texts(&app));
    app.press("id:dev-m-download").unwrap();
    until(&mut app, "downloaded", |_| root.join("downloads/app.log.1").exists());

    // ---- Dropping a file uploads it; Transfers does not take over the dock, the status bar says it.
    let local = root.join("build.tar.gz");
    std::fs::write(&local, vec![7u8; 5000]).unwrap();
    fake.set_upload_ms(1500);
    app.drop_files("id:dev-drop-target", vec![format!("file://{}", local.display())]).unwrap();
    until(&mut app, "chip", |a| has(a, "↑↓ 1 transfer"));
    assert!(shows(&app, "id:dev-files-panel"), "Files still shows");
    assert!(shows(&app, "id:dev-xdot"), "the Transfers button has a dot while one runs");
    app.press("id:dev-xchip").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "1 running · 1 done"), "{:?}", texts(&app));
    assert!(!has(&app, "↑↓ 1 transfer"), "no chip while Transfers shows");
    until(&mut app, "uploaded", |a| has(a, "Uploaded") && has(a, "0 running · 2 done"));
    app.press("id:dev-panel-files").unwrap();
    until(&mut app, "listed after upload", |a| has(a, "build.tar.gz"));

    // ---- Tick then Follow: copies the files and opens them as a Log Space (live reading is not built).
    app.clear("id:dev-path").unwrap();
    app.type_text("id:dev-path", "/var/log/api/").unwrap();
    settle(&mut app, 300);
    app.press("id:dev-file-app.log").unwrap();
    app.press("id:dev-file-worker.log").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "2 to read: app.log, worker.log"), "{:?}", texts(&app));
    app.press("id:dev-follow").unwrap();
    until(&mut app, "log space", |a| has(a, "3 lines"));
    assert!(shows(&app, "id:statusbar") && !shows(&app, "id:statusbar-device"), "the log tab has the Log Space's status bar");

    // Back to the Device tab.
    app.press("id:tab-page-device-prod-2").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:statusbar-device"));
    assert!(has_start(&app, "Opened app.log, worker.log of prod-2"), "{:?}", texts(&app));

    // ---- Lost: the shell ends and the Device cannot be reached; Retry now reconnects.
    fake.set_down(true);
    fake.drop_shells();
    until(&mut app, "lost", |a| has(a, "Connection lost · retrying"));
    assert!(shows(&app, "id:dev-lost"));
    fake.set_down(false);
    app.press("id:dev-retry").unwrap();
    until(&mut app, "back", |a| has(a, "Connected · 38 ms") && !shows(a, "id:dev-lost"));

    // ---- Disconnect.
    app.press("id:dev-conn-btn").unwrap();
    until(&mut app, "off", |a| has(a, "Not connected"));
    assert!(!shows(&app, "id:device-dock"), "no Files while not connected");

    // ---- A Device that asks a code while signing in.
    app.press("id:dev-stg-db").unwrap();
    until(&mut app, "asks", |a| shows(a, "id:dev-ask"));
    assert!(has(&app, "Verification code (asked by stg-db)"), "{:?}", texts(&app));
    app.type_text("id:dev-answer", "123456").unwrap();
    app.press("id:dev-answer-go").unwrap();
    until(&mut app, "stg-db connected", |a| has(a, "Connected · 38 ms"));

    // ---- ADB: listed and set up, its tab is a stub; the gear opens and closes Device Settings.
    app.press("id:dev-pixel-7").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:dev-unsupported") && has(&app, "ADB · not built yet"), "{:?}", texts(&app));
    app.press("id:dev-gear").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:dev-settings") && has(&app, "Connect with") && has(&app, "Tags") && has(&app, "Default Logs"), "{:?}", texts(&app));
    assert!(!has(&app, "Device Group"));
    app.type_text("id:set-tag-new", "usb").unwrap();
    app.submit("id:set-tag-new").unwrap();
    settle(&mut app, 150);
    app.press("id:set-save").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Saved pixel-7"), "{:?}", texts(&app));
    app.press("id:dev-gear").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:dev-unsupported"), "the gear closes Settings");
    app.type_text("id:dev-filter", "usb").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:dev-pixel-7") && !shows(&app, "id:dev-prod-2"), "the new tag is found: {:?}", texts(&app));
    let saved = Store::load().devices().into_iter().find(|d| d.name == "pixel-7").unwrap();
    assert_eq!(saved.tags, vec!["lab", "android", "usb"]);

    let _ = std::fs::remove_dir_all(&root);
}
