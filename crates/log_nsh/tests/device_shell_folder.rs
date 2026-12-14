//! Follow the Shell's folder (headless, `nsh-testing`, over a `FakeRemote`
//! whose Shell says which folder it is in): while the toolbar toggle is on,
//! Files lists the folder the Shell `cd`s to (not the one it starts in);
//! off, Files stays where it is; on again, it goes to the Shell's folder at
//! once. Its own test binary: the config folder and the fake are per process.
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

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to 3 s for `f` (the Shell's folder is asked every 1.5 s).
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

/// Files lists `dir`'s one file `file` (and not the others').
fn lists(app: &Headless, file: &str) -> bool {
    let all = ["app.log", "access.log", "syslog"];
    shows(app, &format!("id:dev-file-{file}")) && all.iter().filter(|f| **f != file).all(|f| !shows(app, &format!("id:dev-file-{f}")))
}

#[test]
fn files_follows_the_shells_folder() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_shell_folder_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/var/log/api/".into();
    store.put("prod-2", &p2).unwrap();

    let fake = FakeRemote::new();
    fake.put("/var/log/api/app.log", "2026-12-08 10:00:01.000 INFO api one\n");
    fake.put("/var/log/nginx/access.log", "2026-12-08 10:00:02.000 INFO GET /\n");
    fake.put("/var/log/syslog", "boot\n");
    // The Shell starts in /var/log/.
    fake.set_cwd("/var/log/");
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
    app.press("id:dev-prod-2").unwrap();
    app.press("id:dev-prod-2").unwrap();
    until(&mut app, "connected", |a| has(a, "Connected · 38 ms"));
    until(&mut app, "the Default Logs listed", |a| lists(a, "app.log"));
    until(&mut app, "the Shell's prompt", |a| texts(a).iter().any(|t| t.contains("deploy@prod-2:~$")));
    assert!(shows(&app, "id:dev-follow-cwd"), "the toggle is in Files' toolbar");

    // ---- The folder the Shell starts in does not move Files away from the Default Logs.
    settle(&mut app, 2000);
    assert!(lists(&app, "app.log"), "still the Default Logs: {:?}", texts(&app));

    // ---- On (as it starts): the Shell `cd`s, Files lists that folder.
    app.type_text("id:dev-shell", "cd /var/log/nginx\n").unwrap();
    fake.set_cwd("/var/log/nginx/");
    until(&mut app, "Files follows to nginx", |a| lists(a, "access.log"));

    // ---- Off: the Shell `cd`s, Files stays where it is.
    app.press("id:dev-follow-cwd").unwrap();
    settle(&mut app, 100);
    app.type_text("id:dev-shell", "cd /var/log\n").unwrap();
    fake.set_cwd("/var/log/");
    settle(&mut app, 3500);
    assert!(lists(&app, "access.log"), "Files did not follow while off: {:?}", texts(&app));

    // ---- On again: Files goes to the Shell's folder at once, and follows on.
    app.press("id:dev-follow-cwd").unwrap();
    until(&mut app, "Files at the Shell's folder", |a| lists(a, "syslog"));
    app.type_text("id:dev-shell", "cd /var/log/api\n").unwrap();
    fake.set_cwd("/var/log/api/");
    until(&mut app, "Files follows to api", |a| lists(a, "app.log"));

    let _ = std::fs::remove_dir_all(&root);
}
