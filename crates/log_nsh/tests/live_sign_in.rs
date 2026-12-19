//! A Device that wants a password: picked in the Open picker, the picker asks
//! it in place of the folder, which lists once it is given. A Live Log Space
//! that reads before anyone signed in (here one opened again from Recent,
//! without the picker) asks in a dialog over the window, and reads once given.
//! Its own test binary: the config folder and the fake are per process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use log_nsh::picker::{Recent, Verb};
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
    servers.save(Server::new("pw-recent", "pw.recent", "deploy", AuthMethod::Password)).unwrap();
    servers.save(Server::new("pw-closed", "pw.closed", "deploy", AuthMethod::Password)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut d = store.devices().into_iter().find(|d| d.name == "pw-box").unwrap();
    d.default_logs = "/var/log/api/".into();
    store.put("pw-box", &d).unwrap();

    // Followed before: one click in Recent follows it again, without listing first.
    let again = Recent { name: "pw-recent".into(), paths: vec!["/var/log/api/app.log".into()], device: Some("pw-recent".into()), verb: Verb::Follow, ..Default::default() };
    let shut = Recent { name: "pw-closed".into(), paths: vec!["/var/log/api/app.log".into()], device: Some("pw-closed".into()), verb: Verb::Follow, ..Default::default() };
    let mut recents = Vec::new();
    log_nsh::picker::remember(&mut recents, shut);
    log_nsh::picker::remember(&mut recents, again);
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

    // Opened again from Recent: the file cannot read yet, so the dialog asks, whichever tab is shown.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.press("id:recent-0").unwrap();
    until(&mut app, "dialog", |a| shows(a, "id:live-sign-in"));
    assert!(has(&app, "Connect to pw-recent"), "{:?}", texts(&app));
    assert!(shows(&app, "id:dev-ask"), "the password field");
    assert!(!has(&app, "api line 1"));
    app.type_text("id:dev-answer", "secret").unwrap();
    app.submit("id:dev-answer").unwrap();
    until(&mut app, "reads", |a| has(a, "api line 1"));
    assert!(!shows(&app, "id:live-sign-in"), "the dialog closes once connected");

    // The dialog is open for a Live Log Space, and its tab is closed: the question is
    // cancelled with it, the dialog does not stay over the window.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.press("id:recent-1").unwrap();
    until(&mut app, "dialog of the one to close", |a| shows(a, "id:live-sign-in") && has(a, "Connect to pw-closed"));
    app.press_key("mod+w").unwrap();
    until(&mut app, "dialog gone with its tab", |a| !shows(a, "id:live-sign-in"));

    // Picked in the Open picker: it asks in place of the folder; then it lists.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", "pw-box").unwrap();
    until(&mut app, "asked in the picker", |a| shows(a, "id:pk-connecting") && shows(a, "id:dev-answer"));
    assert!(has(&app, "Connecting to pw-box") && !shows(&app, "id:live-sign-in"), "{:?}", texts(&app));
    app.type_text("id:dev-answer", "secret").unwrap();
    app.submit("id:dev-answer").unwrap();
    until(&mut app, "listed", |a| shows(a, "id:pk-rfile-app.log"));
    app.press("id:pk-follow").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:live-sign-in") && !shows(&app, "id:picker"), "signed in already: no dialog: {:?}", texts(&app));
}
