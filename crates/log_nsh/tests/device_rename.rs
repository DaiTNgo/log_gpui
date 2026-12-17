//! Rename… in the ⋯ menu of a file in Device Files: a name field, Enter
//! renames and the list shows the new name, Esc or Cancel leaves it; a name
//! already there is an error the note shows, and nothing is overwritten.
//! Headless (`nsh-testing`), over a `FakeRemote`: no network. Its own test
//! binary: the config folder, the fake and the open path are per process.
//! Needs the `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, Device, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const APP: &str = "2026-12-08 10:00:01.000 INFO api one\n";
const WORKER: &str = "2026-12-08 10:00:03.000 WARN worker three\n";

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
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/var/log/api/".into();
    store.put("prod-2", &p2).unwrap();
}

/// What the Device holds at `path`, if anything.
fn read(fake: &FakeRemote, d: &Device, path: &str) -> Option<String> {
    let mut out = Vec::new();
    device::Remote::read_file(fake, d, path, &mut out, &|_: u64, _: u64| {}).ok()?;
    Some(String::from_utf8(out).unwrap())
}

/// Rename… from the ⋯ menu of `file`: the name field shows, holding the old name.
fn start_rename(app: &mut Headless, file: &str) {
    app.press(&format!("id:dev-more-{file}")).unwrap();
    settle(app, 150);
    assert!(has(app, "Rename…"), "{:?}", texts(app));
    app.press("id:dev-m-rename").unwrap();
    until(app, "the name field", |a| shows(a, "id:dev-rename-name"));
}

#[test]
fn device_rename() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_rename_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let fake = FakeRemote::new();
    fake.put("/var/log/api/app.log", APP);
    fake.put("/var/log/api/worker.log", WORKER);
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);
    let d = Store::load().devices().into_iter().find(|d| d.name == "prod-2").unwrap();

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
    until(&mut app, "listed", |a| shows(a, "id:dev-file-app.log") && shows(a, "id:dev-file-worker.log"));

    // ---- Rename: the name on its row becomes a field; Enter renames, the bytes come along.
    start_rename(&mut app, "app.log");
    assert!(!shows(&app, "id:dev-file-app.log"), "the field stands in the row: {:?}", texts(&app));
    app.clear("id:dev-rename-name").unwrap();
    app.type_text("id:dev-rename-name", "api.log").unwrap();
    app.submit("id:dev-rename-name").unwrap();
    until(&mut app, "renamed", |a| shows(a, "id:dev-file-api.log") && !shows(a, "id:dev-file-app.log"));
    assert!(!shows(&app, "id:dev-rename-name"), "the field goes");
    assert!(has_start(&app, "Renamed app.log to api.log"), "{:?}", texts(&app));
    assert!(has(&app, "1 selected: api.log"), "the row renamed is selected: {:?}", texts(&app));
    assert_eq!(read(&fake, &d, "/var/log/api/api.log").as_deref(), Some(APP));
    assert_eq!(read(&fake, &d, "/var/log/api/app.log"), None);

    // ---- Esc leaves the file as it was.
    start_rename(&mut app, "api.log");
    app.clear("id:dev-rename-name").unwrap();
    app.type_text("id:dev-rename-name", "other.log").unwrap();
    app.press_key("escape").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:dev-rename-name"), "Esc cancels");
    assert!(shows(&app, "id:dev-file-api.log") && !shows(&app, "id:dev-file-other.log"));
    assert_eq!(read(&fake, &d, "/var/log/api/other.log"), None);

    // ---- A click elsewhere saves the new name.
    start_rename(&mut app, "api.log");
    app.clear("id:dev-rename-name").unwrap();
    app.type_text("id:dev-rename-name", "other.log").unwrap();
    app.press("id:dev-file-worker.log").unwrap();
    until(&mut app, "saved on a click elsewhere", |a| shows(a, "id:dev-file-other.log") && !shows(a, "id:dev-file-api.log"));
    assert_eq!(read(&fake, &d, "/var/log/api/other.log").as_deref(), Some(APP));

    // ---- A name already there: said under the field, which stays; both files stay as they were.
    start_rename(&mut app, "other.log");
    app.clear("id:dev-rename-name").unwrap();
    app.type_text("id:dev-rename-name", "worker.log").unwrap();
    app.submit("id:dev-rename-name").unwrap();
    until(&mut app, "the error", |a| shows(a, "id:dev-edit-error"));
    assert!(has(&app, "worker.log already exists"), "{:?}", texts(&app));
    assert!(shows(&app, "id:dev-rename-name"), "the field stays");
    assert_eq!(read(&fake, &d, "/var/log/api/other.log").as_deref(), Some(APP), "nothing moved");
    assert_eq!(read(&fake, &d, "/var/log/api/worker.log").as_deref(), Some(WORKER), "nothing overwritten");
    app.press_key("escape").unwrap();
    until(&mut app, "Esc", |a| !shows(a, "id:dev-rename-name") && shows(a, "id:dev-file-other.log"));

    let _ = std::fs::remove_dir_all(&root);
}
