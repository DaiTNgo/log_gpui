//! The menu of a Device's row in the Devices dock (right click): Duplicate,
//! Copy address, Delete Device…. Headless (`nsh-testing`), over a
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

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).filter(|l| !l.is_empty()).collect()
}

fn names() -> Vec<String> {
    Store::load().devices().into_iter().map(|d| d.name).collect()
}

fn seed(root: &PathBuf) {
    let mut servers = ServerStore::default();
    let mut prod2 = Server::new("prod-2", "10.20.4.12", "deploy", AuthMethod::Password);
    prod2.tags = vec!["prod".into()];
    prod2.remember_secret = true;
    prod2.keepalive_interval_secs = 60;
    servers.save(prod2).unwrap();
    let nas = Server::new("nas", "nas.home", "admin", AuthMethod::Agent { socket: Default::default(), preferred_key: None });
    servers.save(nas).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();

    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/var/log/api/".into();
    store.put("prod-2", &p2).unwrap();
    let mut board = Device::new("board-01", Kind::Serial);
    board.serial_port = "/dev/tty.usbserial-1410".into();
    board.tags = vec!["lab".into()];
    store.put("board-01", &board).unwrap();
}

#[test]
fn device_row_menu() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_row_menu_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let fake = FakeRemote::new();
    fake.put("/var/log/api/app.log", "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api two\n");
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);

    // ---- The menu: exactly Duplicate, Copy address, Delete Device…; no tab opens.
    app.right_click("id:dev-prod-2").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Duplicate", "Copy address", "Delete Device…"]);
    settle(&mut app, 100);
    assert!(!shows(&app, "id:tab-page-device-prod-2") && !shows(&app, "id:dev-settings"), "a right click opens no tab");
    assert!(fake.disconnected.lock().unwrap().is_empty() && fake.following() == 0, "and connects nothing");

    // ---- Copy address: the whole address, and the status bar says so.
    app.choose_menu_item("Copy address").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().clipboard().unwrap_or_default().to_string(), "deploy@10.20.4.12:22");
    assert!(has(&app, "Copied deploy@10.20.4.12:22"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:tab-page-device-prod-2"));

    // ---- Duplicate: the Add Device dialog filled from prod-2; "prod-2 copy" is saved only on Add, with no tab, not connected.
    app.right_click("id:dev-prod-2").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Duplicate").unwrap();
    until(&mut app, "the dialog", |a| shows(a, "id:add-dialog-add"));
    assert!(!shows(&app, "id:dev-prod-2 copy") && !Store::load().devices().iter().any(|d| d.name == "prod-2 copy"), "nothing is saved before Add");
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the copy", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-prod-2 copy"));
    assert!(!shows(&app, "id:tab-page-device-prod-2 copy"), "{:?}", texts(&app));
    let all = Store::load();
    let devs = all.devices();
    let (orig, copy) = (devs.iter().find(|d| d.name == "prod-2").unwrap(), devs.iter().find(|d| d.name == "prod-2 copy").unwrap());
    assert_eq!((copy.kind, &copy.host, &copy.user, copy.port, copy.sign_in, &copy.tags, &copy.default_logs), (orig.kind, &orig.host, &orig.user, orig.port, orig.sign_in, &orig.tags, &orig.default_logs));
    assert!(copy.imported.is_none());
    // The password stays with prod-2: the Keychain keeps it by the Server's id, and the copy remembers none.
    let (s_orig, s_copy) = (all.servers.by_name("prod-2").unwrap(), all.servers.by_name("prod-2 copy").unwrap());
    assert_ne!(s_orig.id, s_copy.id);
    assert_ne!(s_orig.secret_account(), s_copy.secret_account());
    assert!(s_orig.remember_secret && !s_copy.remember_secret);
    assert_eq!(s_copy.keepalive_interval_secs, 60, "the other settings follow");

    // A second Duplicate: another name.
    app.right_click("id:dev-prod-2").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Duplicate").unwrap();
    until(&mut app, "the dialog", |a| shows(a, "id:add-dialog-add"));
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the second copy", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-prod-2 copy 2"));
    assert!(!shows(&app, "id:tab-page-device-prod-2 copy 2"));

    // A Serial Device copies too; its address is its port and speed.
    app.right_click("id:dev-board-01").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Copy address").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().clipboard().unwrap_or_default().to_string(), "/dev/tty.usbserial-1410 115200");
    app.right_click("id:dev-board-01").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Duplicate").unwrap();
    until(&mut app, "the dialog", |a| shows(a, "id:add-dialog-add"));
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "board copy", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-board-01 copy"));
    let b = Store::load().devices().into_iter().find(|d| d.name == "board-01 copy").unwrap();
    assert_eq!((b.kind, b.serial_port.as_str(), b.tags.clone()), (Kind::Serial, "/dev/tty.usbserial-1410", vec!["lab".to_string()]));

    // ---- Delete Device… asks on the row; Esc, a press elsewhere and Cancel keep the Device.
    let ask = |app: &mut Headless, n: &str| {
        app.right_click(&format!("id:dev-{n}")).unwrap();
        settle(app, 100);
        app.choose_menu_item("Delete Device…").unwrap();
        settle(app, 100);
        assert!(shows(app, &format!("id:dev-ask-delete-{n}")), "asks: {:?}", texts(app));
        assert!(has(app, "Delete ") && has(app, n) && has(app, "This cannot be undone."), "{:?}", texts(app));
        assert!(shows(app, "id:dev-delete-go") && shows(app, "id:dev-delete-cancel"));
    };
    ask(&mut app, "nas");
    app.press_key("escape").unwrap();
    settle(&mut app, 100);
    assert!(!shows(&app, "id:dev-ask-delete-nas") && shows(&app, "id:dev-nas"), "Esc cancels");
    ask(&mut app, "nas");
    app.press("id:dev-prod-2 copy").unwrap();
    settle(&mut app, 100);
    assert!(!shows(&app, "id:dev-ask-delete-nas") && shows(&app, "id:dev-nas"), "a press elsewhere cancels");
    ask(&mut app, "nas");
    app.press("id:dev-delete-cancel").unwrap();
    settle(&mut app, 100);
    assert!(!shows(&app, "id:dev-ask-delete-nas") && shows(&app, "id:dev-nas"), "Cancel");
    assert!(names().contains(&"nas".to_string()));

    // ---- Delete: "nas", its tab open, goes from the dock and its tab closes.
    app.press("id:dev-nas").unwrap();
    settle(&mut app, 600);
    assert!(shows(&app, "id:tab-page-device-nas"));
    ask(&mut app, "nas");
    app.press("id:dev-delete-go").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:dev-nas") && !shows(&app, "id:tab-page-device-nas"), "{:?}", texts(&app));
    assert!(has(&app, "Deleted nas"), "{:?}", texts(&app));
    assert!(!names().contains(&"nas".to_string()));

    // The same as from Device Settings: "board-01 copy" deleted there.
    app.press("id:dev-board-01 copy").unwrap();
    settle(&mut app, 300);
    app.press("id:set-delete").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "Delete board-01 copy? This cannot be undone."), "{:?}", texts(&app));
    app.press("id:set-delete-go").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:dev-board-01 copy") && !shows(&app, "id:tab-page-device-board-01 copy"));
    assert!(has(&app, "Deleted board-01 copy"));
    assert!(!names().contains(&"board-01 copy".to_string()));

    // ---- A Live Log Space reading prod-2 keeps its lines when prod-2 is deleted from the menu.
    app.press("id:dev-prod-2").unwrap();
    app.press("id:dev-prod-2").unwrap();
    until(&mut app, "connected", |a| has(a, "Connected · 38 ms"));
    until(&mut app, "listed", |a| shows(a, "id:dev-file-app.log"));
    app.press("id:dev-file-app.log").unwrap();
    settle(&mut app, 150);
    app.press("id:dev-follow").unwrap();
    until(&mut app, "log space", |a| has(a, "2 lines"));
    ask(&mut app, "prod-2");
    app.press("id:dev-delete-go").unwrap();
    settle(&mut app, 400);
    assert!(!shows(&app, "id:dev-prod-2") && !shows(&app, "id:tab-page-device-prod-2"));
    assert!(!names().contains(&"prod-2".to_string()));
    let live_tab = (1..10).map(|i| format!("id:tab-{i}")).find(|t| shows(&app, t)).expect("the Live Log Space's tab");
    app.press(&live_tab).unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "2 lines"), "the Live Log Space keeps its lines: {:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}
