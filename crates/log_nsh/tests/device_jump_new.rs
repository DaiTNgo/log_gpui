//! "Add new Jump Server…" in the Route menu (headless, `nsh-testing`): a panel under Route that
//! saves a new SSH Device and makes it the form's Jump Server, in the Add Device dialog and on a
//! saved Device's Settings. Its own test binary: the config folder and the fake are per process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::sync::Arc;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has_part(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.contains(t))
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

/// Waits up to 5 s for `f`.
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..100 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

#[test]
fn add_new_jump_server_from_route() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_jump_new_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    // One saved SSH Device, so the Settings tab of a saved Device can be tried too.
    let mut servers = ServerStore::default();
    servers.save(Server::new("box", "box.lan", "pi", AuthMethod::Agent { socket: Default::default(), preferred_key: None })).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    device::set_remote(FakeRemote::new() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- The dialog: the menu offers it, the panel opens under Route, and the menu closes.
    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);
    app.press("id:open-files").unwrap();
    until(&mut app, "the dialog", |a| shows(a, "id:add-dialog-add"));
    assert!(!shows(&app, "id:set-newjump"), "the panel is closed until it is asked for");
    app.press("id:set-route-menu").unwrap();
    until(&mut app, "the menu", |a| shows(a, "id:set-newjump-item"));
    app.press("id:set-newjump-item").unwrap();
    until(&mut app, "the panel", |a| shows(a, "id:set-newjump-host"));
    assert!(!shows(&app, "id:set-newjump-item"), "the menu closes");

    // ---- Nothing typed: it says what is missing, at the field, and saves nothing.
    app.press("id:set-newjump-add").unwrap();
    until(&mut app, "the address is asked", |a| has_part(a, "Enter an address"));
    assert!(Store::load().devices().iter().all(|d| d.name != "gate.lab"));

    // ---- Esc closes the panel first, then the dialog; what was typed in it is gone on a reopen.
    app.type_text("id:set-newjump-host", "gate.lab").unwrap();
    app.press_key("escape").unwrap();
    until(&mut app, "the panel closes", |a| !shows(a, "id:set-newjump-host"));
    assert!(shows(&app, "id:add-dialog-add"), "the dialog stays after the first Esc");
    app.press("id:set-route-menu").unwrap();
    until(&mut app, "the menu", |a| shows(a, "id:set-newjump-item"));
    app.press("id:set-newjump-item").unwrap();
    until(&mut app, "the panel", |a| shows(a, "id:set-newjump-host"));

    // ---- A host and a user: it is saved as a Device and set as the Route.
    app.type_text("id:set-newjump-host", "gate.lab").unwrap();
    app.type_text("id:set-newjump-user", "ops").unwrap();
    // The Port starts as 22 and typing adds to what is there: "22" more makes 2222.
    app.type_text("id:set-newjump-port", "22").unwrap();
    app.press("id:set-newjump-add").unwrap();
    until(&mut app, "the panel closes on Add", |a| !shows(a, "id:set-newjump-host"));
    let gate = Store::load().devices().into_iter().find(|d| d.name == "gate.lab").expect("the Jump Server is saved");
    assert_eq!((gate.host.as_str(), gate.user.as_str(), gate.port), ("gate.lab", "ops", 2222));
    until(&mut app, "the route goes through it", |a| has(a, "gate.lab") && has(a, "ops@gate.lab:2222"));
    assert!(shows(&app, "id:add-dialog-add"), "the dialog stays");

    // ---- Add the Device itself: it goes through the new Jump Server.
    app.type_text("id:set-user", "pi").unwrap();
    app.type_text("id:set-host", "10.0.0.5").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "added", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-10.0.0.5"));
    let inner = Store::load().devices().into_iter().find(|d| d.name == "10.0.0.5").expect("saved");
    assert_eq!(inner.jump.as_deref(), Some("gate.lab"));

    // ---- A saved Device's Settings: the same panel; the Route is a draft until Save.
    app.press("id:dev-box").unwrap();
    until(&mut app, "its Settings", |a| shows(a, "id:dev-settings"));
    app.press("id:set-route-menu").unwrap();
    until(&mut app, "the menu", |a| shows(a, "id:set-newjump-item"));
    app.press("id:set-newjump-item").unwrap();
    until(&mut app, "the panel", |a| shows(a, "id:set-newjump-host"));
    app.type_text("id:set-newjump-host", "gate2.lab").unwrap();
    app.type_text("id:set-newjump-user", "ops").unwrap();
    app.type_text("id:set-newjump-name", "gate-two").unwrap();
    app.press("id:set-newjump-add").unwrap();
    until(&mut app, "the Route follows", |a| !shows(a, "id:set-newjump-host") && has(a, "gate-two"));
    assert!(Store::load().devices().iter().any(|d| d.name == "gate-two"), "the new Device is saved at once");
    assert_eq!(Store::load().devices().into_iter().find(|d| d.name == "box").unwrap().jump, None, "box is not changed until Save");
}
