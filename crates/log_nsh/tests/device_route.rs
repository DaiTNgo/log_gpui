//! Route in Device Settings and in the Add Device dialog (add-device-ux 03; headless,
//! `nsh-testing`): a Jump Server menu instead of one chip per Device (None (direct) first, a
//! filter above eight SSH Devices, the Devices that would loop greyed), and a route line made of
//! addresses that says "(host)" while Host is empty. Its own test binary: the config folder and
//! the fake are per process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote};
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

/// `bastion` (deploy@bastion), `inner` through it, and eight more: ten SSH Devices, so the menu has a filter.
fn seed(root: &PathBuf) {
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    let mut servers = ServerStore::default();
    let bastion = Server::new("bastion", "bastion", "deploy", agent.clone());
    let bastion_id = bastion.id.clone();
    servers.save(bastion).unwrap();
    let mut inner = Server::new("inner", "10.1.0.2", "ops", agent.clone());
    inner.jump_server_id = Some(bastion_id);
    servers.save(inner).unwrap();
    for i in 1..=8 {
        servers.save(Server::new(&format!("h{i}"), &format!("h{i}.lan"), "pi", agent.clone())).unwrap();
    }
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
}

#[test]
fn route_menu_and_route_line() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_route_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    device::set_remote(FakeRemote::new() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- The dialog: the line ends in "(host)" while Host is empty, never in nothing.
    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);
    app.press("id:open-files").unwrap();
    until(&mut app, "the dialog", |a| shows(a, "id:add-dialog-add"));
    assert!(shows(&app, "id:set-route") && has(&app, "(host)") && has(&app, "→"), "{:?}", texts(&app));
    assert!(has(&app, "None (direct)") && !shows(&app, "id:set-jump-none"), "the menu is closed, its trigger says None (direct)");

    // ---- The menu: None (direct) first, the Devices by name, a filter (ten SSH Devices).
    app.press("id:set-route-menu").unwrap();
    until(&mut app, "the menu", |a| shows(a, "id:set-jump-none"));
    assert!(shows(&app, "id:set-jump-bastion") && shows(&app, "id:set-jump-inner") && shows(&app, "id:set-route-filter"), "{:?}", texts(&app));
    assert!(has(&app, "deploy@bastion"), "each Device with its user@host: {:?}", texts(&app));
    app.type_text("id:set-route-filter", "bast").unwrap();
    until(&mut app, "the filter narrows", |a| shows(a, "id:set-jump-bastion") && !shows(a, "id:set-jump-h1") && !shows(a, "id:set-jump-none"));

    // ---- Esc closes the menu first, then the dialog.
    app.press_key("escape").unwrap();
    until(&mut app, "the menu closes", |a| !shows(a, "id:set-jump-bastion"));
    assert!(shows(&app, "id:add-dialog-add"), "the dialog stays after the first Esc");

    // ---- Pick one: the line goes through it, the last hop is the Device's own address.
    app.press("id:set-route-menu").unwrap();
    until(&mut app, "the menu", |a| shows(a, "id:set-jump-bastion"));
    app.press("id:set-jump-bastion").unwrap();
    until(&mut app, "the menu closes on a pick", |a| !shows(a, "id:set-jump-inner"));
    app.type_text("id:set-user", "pi").unwrap();
    app.type_text("id:set-host", "10.0.0.5").unwrap();
    until(&mut app, "the route line", |a| has(a, "deploy@bastion") && has(a, "pi@10.0.0.5:22") && !has(a, "(host)"));
    app.press_key("escape").unwrap();
    until(&mut app, "Esc closes the dialog", |a| !shows(a, "id:add-dialog-add"));

    // ---- A saved Device: a Device that goes through it is greyed, the menu stays open on a press of it.
    app.press("id:dev-bastion").unwrap();
    until(&mut app, "its Settings", |a| shows(a, "id:dev-settings"));
    app.press("id:set-route-menu").unwrap();
    until(&mut app, "the menu", |a| shows(a, "id:set-jump-inner"));
    let _ = app.press("id:set-jump-inner");
    settle(&mut app, 200);
    assert!(shows(&app, "id:set-jump-inner"), "a Device that would loop cannot be picked");
    app.press("id:set-jump-h1").unwrap();
    until(&mut app, "a free Device is picked", |a| !shows(a, "id:set-jump-h1"));
    assert!(has(&app, "pi@h1.lan") && has(&app, "deploy@bastion:22"), "{:?}", texts(&app));
}
