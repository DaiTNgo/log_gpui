//! A host key never seen (headless, `nsh-testing`, over a `FakeRemote`
//! whose hosts with `newkey` in them show one): the Device tab asks in its
//! Shell, as `ssh` does; `no` ends connecting with why, Enter tries again,
//! `yes` connects. The Open picker asks with Trust / Don't trust: Don't
//! trust ends connecting with why and Try again; Trust connects and lists.
//! Its own test binary: the config folder and the fake are per process.
//! Needs the `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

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

/// Some text on screen holds `t` (the Shell's lines).
fn shell_has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.contains(t))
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

#[test]
fn a_new_host_key_is_asked() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_host_key_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let mut servers = ServerStore::default();
    for (name, host) in [("keybox", "newkey.example"), ("keybox2", "newkey2.example")] {
        let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
        servers.save(Server::new(name, host, "deploy", agent)).unwrap();
    }
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    for name in ["keybox", "keybox2"] {
        let mut d = store.devices().into_iter().find(|d| d.name == name).unwrap();
        d.default_logs = "/var/log/api/".into();
        store.put(name, &d).unwrap();
    }
    let fake = FakeRemote::new();
    fake.put("/var/log/api/app.log", "2026-12-08 10:00:01.000 INFO api one\n");
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- The Device tab: the key is shown in the Shell, with a yes/no question.
    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);
    app.press("id:dev-keybox").unwrap();
    app.press("id:dev-keybox").unwrap();
    until(&mut app, "the key asked in the Shell", |a| shell_has(a, "Trust it and connect? (yes/no):"));
    assert!(shell_has(&app, "The key of keybox has not been seen before:") && shell_has(&app, "SHA256:fake-newkey.example"), "{:?}", texts(&app));
    assert!(!has(&app, "Connected · 38 ms"), "not connected while it asks");

    // Don't trust: connecting ends, and the Shell says why.
    app.type_text("id:dev-shell", "no\n").unwrap();
    until(&mut app, "not trusted", |a| shell_has(a, "Could not connect: Host key not trusted"));
    assert!(shell_has(&app, "Not trusted.") && shell_has(&app, "Press Enter to try again."), "{:?}", texts(&app));
    settle(&mut app, 300);
    assert!(!has(&app, "Connected · 38 ms"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:dev-file-app.log"), "Files lists nothing: {:?}", texts(&app));

    // Enter tries again: the same key is asked again (it was not trusted).
    app.type_text("id:dev-shell", "\n").unwrap();
    until(&mut app, "asked again", |a| shell_has(a, "Trust it and connect? (yes/no):") && !shell_has(a, "Not trusted."));

    // Trust: it connects, and Files lists.
    app.type_text("id:dev-shell", "yes\n").unwrap();
    until(&mut app, "connected", |a| has(a, "Connected · 38 ms"));
    assert!(shell_has(&app, "Connected."), "{:?}", texts(&app));
    until(&mut app, "files listed", |a| shows(a, "id:dev-file-app.log"));

    // ---- The Open picker: the key in place of the folder, with Trust and Don't trust.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", "keybox2").unwrap();
    until(&mut app, "the key asked in the picker", |a| shows(a, "id:pk-connecting") && shows(a, "id:dev-host-key"));
    assert!(has(&app, "First time on keybox2: is this its key?") && has(&app, "SHA256:fake-newkey2.example"), "{:?}", texts(&app));
    assert!(shows(&app, "id:dev-trust") && shows(&app, "id:dev-distrust"));
    assert!(!shows(&app, "id:pk-rfile-app.log"), "nothing listed before the key is trusted");

    // Don't trust: connecting ends with why, and Try again.
    app.press("id:dev-distrust").unwrap();
    until(&mut app, "not trusted in the picker", |a| has(a, "Could not connect: Host key not trusted"));
    assert!(shows(&app, "id:pk-connect-error") && shows(&app, "id:pk-connect-again") && !shows(&app, "id:dev-host-key"), "{:?}", texts(&app));
    settle(&mut app, 300);
    assert!(!shows(&app, "id:pk-rfile-app.log"), "{:?}", texts(&app));

    // Try again asks again; Trust connects, and the folder lists.
    app.press("id:pk-connect-again").unwrap();
    until(&mut app, "asked again in the picker", |a| shows(a, "id:dev-host-key"));
    app.press("id:dev-trust").unwrap();
    until(&mut app, "listed", |a| shows(a, "id:pk-rfile-app.log"));
    assert!(!shows(&app, "id:pk-connecting"), "{:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}
