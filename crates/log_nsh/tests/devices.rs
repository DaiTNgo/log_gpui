//! The Devices dock and the Device tab (headless, `nsh-testing`), over a
//! `FakeRemote`: no network. Its own test binary: the config folder, the
//! fake and the open path are per process.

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

/// The box of `id` on screen: x, y, width, height.
fn bounds(app: &Headless, id: &str) -> (f32, f32, f32, f32) {
    let b = app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds;
    (b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0)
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
    assert!(has(&app, "tty.usbserial-1410") && has(&app, "USB · R58N123ABC") && has(&app, "10.20.4.12"), "short addresses: {all:?}");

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

    // ---- A click opens the Device's tab on its Settings: nothing connects.
    assert!(shows(&app, "id:statusbar"));
    app.press("id:dev-prod-2").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:dev-settings") && has(&app, "Not connected"), "{:?}", texts(&app));
    assert!(shows(&app, "id:statusbar-device") && !shows(&app, "id:statusbar"), "per-tab status bar");
    assert!(has(&app, "deploy@10.20.4.12"), "address: {:?}", texts(&app));
    // The same section index as the Add Device dialog's, left of the form: the SSH sections, the top one marked, a click marks.
    let marked = |app: &Headless, name: &str| app.screen().accessibility_state(&format!("id:set-index-{name}")).unwrap().selected;
    for name in ["connection", "sign-in", "route", "default-logs", "variables", "tags", "agents"] {
        assert!(shows(&app, &format!("id:set-index-{name}")), "Settings lists {name}: {:?}", texts(&app));
    }
    assert!(bounds(&app, "set-index").0 + bounds(&app, "set-index").2 <= bounds(&app, "dev-settings-body").0 + 0.5, "the index is left of the form");
    assert!(marked(&app, "connection") && !marked(&app, "agents"));
    app.press("id:set-index-agents").unwrap();
    assert!(marked(&app, "agents") && !marked(&app, "connection"), "a click marks its section");
    settle(&mut app, 800);
    app.press("id:set-index-connection").unwrap();
    settle(&mut app, 800);
    // What follows in the status bar holds still through the connection's states (ticket 23, rows 2 and 3).
    let addr = bounds(&app, "dev-addr");
    // Sign in: the notes of ssh-agent and Password are one line each, so Route stays where it is between them; Key file
    // adds its field and pushes it; "asks more" says on the switch's second line that it never reconnects (add-device-ux 04).
    app.press("id:set-signin-ssh-agent").unwrap();
    settle(&mut app, 150);
    let route = bounds(&app, "set-route");
    app.press("id:set-signin-password").unwrap();
    settle(&mut app, 150);
    assert_eq!(bounds(&app, "set-route").1, route.1, "Password note is one line like ssh-agent's");
    app.press("id:set-signin-key-file").unwrap();
    settle(&mut app, 150);
    assert!(bounds(&app, "set-route").1 > route.1, "the Key file field pushes Route: {:?}", bounds(&app, "set-signin-note"));
    app.press("id:set-signin-ssh-agent").unwrap();
    settle(&mut app, 150);
    assert_eq!(bounds(&app, "set-route").1, route.1);
    let said = has_start(&app, "Answers are never stored, so");
    app.press("id:set-asks").unwrap();
    settle(&mut app, 150);
    assert_ne!(has_start(&app, "Answers are never stored, so"), said, "the switch's second line changes with it: {:?}", texts(&app));
    app.press("id:set-asks").unwrap();
    settle(&mut app, 150);
    assert_eq!(has_start(&app, "Answers are never stored, so"), said);
    assert_eq!(bounds(&app, "set-route").1, route.1, "back where it was: {:?}", bounds(&app, "set-asks-line"));
    assert!(!has_start(&app, "After a lost connection it reconnects"), "no sentence for the normal case");
    settle(&mut app, 600);

    // ---- A double click connects; there is no Disconnect (closing the tab is).
    app.press("id:dev-prod-2").unwrap();
    app.press("id:dev-prod-2").unwrap();
    until(&mut app, "connected", |a| has(a, "Connected · 38 ms"));
    assert!(!shows(&app, "id:dev-settings"), "the Shell, not Settings");
    assert_eq!(bounds(&app, "dev-addr").0, addr.0, "the address does not move when connected");
    assert!(!has(&app, "Disconnect") && !shows(&app, "id:dev-conn-btn"), "{:?}", texts(&app));

    // Files lists the Default Logs' folder.
    until(&mut app, "files listed", |a| has(a, "app.log") && has(a, "worker.log") && has(a, "app.log.1"));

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
    // The gear does not move when the show button goes (Settings) and comes back (ticket 23, row 2).
    let gear = bounds(&app, "dev-gear");
    app.press("id:dev-gear").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:dev-settings") && !shows(&app, "id:dev-show-dock"));
    assert_eq!(bounds(&app, "dev-gear"), gear, "the gear does not move");
    app.press("id:dev-gear").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:dev-show-dock") && bounds(&app, "dev-gear") == gear);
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

    // ---- At the top folder, "Up one folder" stays (off): the path field does not move (ticket 23, row 8).
    let (path, list) = (bounds(&app, "dev-path"), bounds(&app, "dev-drop-target"));
    assert!(shows(&app, "id:dev-selection"), "the selection bar is there with nothing ticked (ticket 23, row 6)");
    // The path is a breadcrumb: a click makes it a field.
    app.press("id:dev-path").unwrap();
    settle(&mut app, 200);
    app.clear("id:dev-path").unwrap();
    app.type_text("id:dev-path", "/").unwrap();
    app.submit("id:dev-path").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:dev-up") && bounds(&app, "dev-path") == path, "{:?}", texts(&app));

    // ---- Glob guidance only while a glob is typed; it picks what matches. The list does not move (ticket 23, row 9).
    assert!(!shows(&app, "id:dev-glob-hint"));
    app.press("id:dev-path").unwrap();
    settle(&mut app, 200);
    app.clear("id:dev-path").unwrap();
    app.type_text("id:dev-path", "/var/log/api/*.log").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:dev-glob-hint"), "{:?}", texts(&app));
    // Another folder's glob: Enter goes there.
    app.submit("id:dev-path").unwrap();
    settle(&mut app, 300);
    assert_eq!(bounds(&app, "dev-drop-target"), list, "the list does not move for the glob's line");
    until(&mut app, "glob picks", |a| has(a, "*.log in /var/log/api/ — 2 files now"));

    // The ⋯ menu of a file.
    app.press("id:dev-more-app.log.1").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Follow in a Log Space") && has(&app, "Open a copy") && has(&app, "Download") && has(&app, "Delete…"), "{:?}", texts(&app));
    app.press("id:dev-m-download").unwrap();
    until(&mut app, "downloaded", |_| root.join("downloads/prod-2/app.log.1").exists());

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

    // ---- Select, then Follow: opens the files as a Live Log Space.
    app.press("id:dev-path").unwrap();
    settle(&mut app, 200);
    app.clear("id:dev-path").unwrap();
    app.type_text("id:dev-path", "/var/log/api/").unwrap();
    app.submit("id:dev-path").unwrap();
    settle(&mut app, 300);
    app.press("id:dev-file-app.log").unwrap();
    app.hold_keys("mod", true).unwrap();
    app.press("id:dev-file-worker.log").unwrap();
    app.hold_keys("mod", false).unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "2 selected: app.log, worker.log"), "{:?}", texts(&app));
    assert_eq!(bounds(&app, "dev-drop-target"), list, "the list does not shrink once something is ticked");
    app.press("id:dev-follow").unwrap();
    until(&mut app, "log space", |a| has(a, "3 lines"));
    assert!(shows(&app, "id:statusbar") && !shows(&app, "id:statusbar-device"), "the log tab has the Log Space's status bar");

    // Back to the Device tab.
    app.press("id:tab-page-device-prod-2").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:statusbar-device"));
    assert!(has_start(&app, "Following app.log, worker.log of prod-2"), "{:?}", texts(&app));
    assert_eq!(bounds(&app, "dev-drop-target"), list, "what Follow did lies over the list (ticket 23, row 7)");

    // ---- Lost: the shell ends and the Device cannot be reached; Retry now reconnects.
    let shell = bounds(&app, "dev-shell");
    fake.set_down(true);
    fake.drop_shells();
    until(&mut app, "lost", |a| has(a, "Connection lost · retrying"));
    assert!(shows(&app, "id:dev-lost"));
    assert_eq!(bounds(&app, "dev-shell"), shell, "the banner lies over the Shell (ticket 23, row 1)");
    assert_eq!(bounds(&app, "dev-addr").0, addr.0, "the address does not move when lost");
    fake.set_down(false);
    app.press("id:dev-retry").unwrap();
    until(&mut app, "back", |a| has(a, "Connected · 38 ms") && !shows(a, "id:dev-lost"));

    // ---- Closing the tab disconnects; the Live Log Space reading prod-2 keeps the connection.
    let following = fake.following();
    assert!(following >= 2, "the Live Log Space follows: {following}");
    app.press("id:close-tab-page-device-prod-2").unwrap();
    settle(&mut app, 400);
    assert!(!shows(&app, "id:tab-page-device-prod-2") && !shows(&app, "id:statusbar-device"));
    assert_eq!(fake.following(), following, "the Live Log Space still reads");
    assert!(fake.disconnected.lock().unwrap().is_empty(), "the Live Log Space still uses the connection");
    assert!(shows(&app, "id:dev-dot-prod-2"));

    // Opened again, it starts afresh on its Settings, not connected.
    app.press("id:dev-prod-2").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:dev-settings") && has(&app, "Not connected"), "{:?}", texts(&app));
    // The dock shows whenever it is on, connected or not (ticket 23, row 4).
    app.press("id:dev-gear").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:device-dock") && shows(&app, "id:dev-files-wait"), "{:?}", texts(&app));
    settle(&mut app, 600);
    app.press("id:close-tab-page-device-prod-2").unwrap();
    settle(&mut app, 200);

    // Closing the Live Log Space, the last thing reading prod-2, ends the connection.
    let live_tab = (1..10).map(|i| format!("id:close-tab-{i}")).find(|t| shows(&app, t)).expect("the Live Log Space's tab");
    app.press(&live_tab).unwrap();
    until(&mut app, "prod-2 disconnected", |_| fake.disconnected.lock().unwrap().iter().any(|d| d == "prod-2"));
    assert_eq!(fake.following(), 0, "nothing reads prod-2");

    // ---- A Device that asks a code while signing in.
    app.press("id:dev-stg-db").unwrap();
    app.press("id:dev-stg-db").unwrap();
    // The question is printed in the Shell, as `ssh` asks in a terminal, and answered there.
    let shell_has = |a: &Headless, s: &str| texts(a).iter().any(|t| t.contains(s));
    until(&mut app, "asks", |a| shell_has(a, "Verification code:"));
    assert!(shell_has(&app, "Connecting to stg-db…"), "{:?}", texts(&app));
    app.type_text("id:dev-shell", "123456\n").unwrap();
    until(&mut app, "stg-db connected", |a| has(a, "Connected · 38 ms"));
    assert!(shell_has(&app, "123456") && shell_has(&app, "Connected."), "the code is shown as typed (not a secret): {:?}", texts(&app));

    // Closing its tab ends its connection: nothing else reads stg-db.
    app.press("id:close-tab-page-device-stg-db").unwrap();
    until(&mut app, "stg-db disconnected", |_| fake.disconnected.lock().unwrap().iter().any(|d| d == "stg-db"));
    assert!(!shows(&app, "id:tab-page-device-stg-db"));

    // ---- ADB: listed and set up; a click opens its Settings, the gear its tab (not connected: Connect).
    app.press("id:dev-pixel-7").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Not connected") && !has(&app, "ADB · not built yet"), "{:?}", texts(&app));
    assert!(shows(&app, "id:dev-settings") && has(&app, "Connect with") && has(&app, "Tags") && has(&app, "Default Logs"), "{:?}", texts(&app));
    assert!(!has(&app, "Device Group"));
    app.type_text("id:set-tag-new", "usb").unwrap();
    app.submit("id:set-tag-new").unwrap();
    settle(&mut app, 150);
    app.press("id:set-save").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Saved pixel-7"), "{:?}", texts(&app));
    // A Connection Type not built yet (Serial): its tab is a stub, and the gear closes Settings.
    app.press("id:dev-board-01").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Serial · not built yet"), "{:?}", texts(&app));
    app.press("id:dev-gear").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:dev-unsupported"), "the gear closes Settings");
    app.type_text("id:dev-filter", "usb").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:dev-pixel-7") && !shows(&app, "id:dev-prod-2"), "the new tag is found: {:?}", texts(&app));
    let saved = Store::load().devices().into_iter().find(|d| d.name == "pixel-7").unwrap();
    assert_eq!(saved.tags, vec!["lab", "android", "usb"]);

    // ---- On a Device's own Settings, "Settings › Agents" opens that page; the draft stays.
    app.clear("id:dev-filter").unwrap();
    settle(&mut app, 150);
    app.press("id:dev-prod-2").unwrap();
    settle(&mut app, 300);
    app.type_text("id:set-tag-new", "kept").unwrap();
    app.submit("id:set-tag-new").unwrap();
    settle(&mut app, 150);
    app.press("id:set-agents-link").unwrap();
    until(&mut app, "the Agents page of Settings", |a| has(a, "Allow control") && !shows(a, "id:set-agents-link"));
    app.press("id:dev-prod-2").unwrap();
    until(&mut app, "the draft is still there", |a| shows(a, "id:set-tag-x-kept"));

    let _ = std::fs::remove_dir_all(&root);
}
