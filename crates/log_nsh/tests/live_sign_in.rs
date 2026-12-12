//! A Live Log Space whose Device wants a password: a dialog asks it over the
//! window (not only in the Device's tab), and the file reads once it is given.
//! Its own test binary: the config folder and the fake are per process.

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

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

#[test]
fn live_file_asks_for_the_password_in_a_dialog() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_sign_in_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let mut servers = ServerStore::default();
    servers.save(Server::new("pw-box", "pw.example", "deploy", AuthMethod::Password)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut d = store.devices().into_iter().find(|d| d.name == "pw-box").unwrap();
    d.default_logs = "/var/log/api/".into();
    store.put("pw-box", &d).unwrap();

    let fake = FakeRemote::new();
    fake.put("/var/log/api/app.log", "2026-12-08 10:00:01.000 INFO api line 1\n");
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", "pw-box").unwrap();
    until(&mut app, "listed", |a| shows(a, "id:pk-rfile-app.log"));
    app.press("id:pk-follow").unwrap();

    // The file cannot read yet: the dialog asks, whichever tab is shown.
    until(&mut app, "dialog", |a| shows(a, "id:live-sign-in"));
    assert!(has(&app, "Connect to pw-box"), "{:?}", texts(&app));
    assert!(shows(&app, "id:dev-ask"), "the password field");
    assert!(!has(&app, "api line 1"));

    app.type_text("id:dev-answer", "secret").unwrap();
    app.submit("id:dev-answer").unwrap();
    until(&mut app, "reads", |a| has(a, "api line 1"));
    assert!(!shows(&app, "id:live-sign-in"), "the dialog closes once connected");
}
