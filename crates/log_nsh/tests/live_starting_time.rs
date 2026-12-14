//! Starting Time (headless, `nsh-testing`, over a `FakeRemote` that reads a
//! Remote File from the Starting Time it is given, as the real source does):
//! in the Open picker, "from the last hour" reads from the line an hour
//! before the newest one, and "a time…" (typed in Options) from that time
//! on the file's clock; a Live Log Space opened again reads from its
//! Starting Time again. Its own test binary: the config folder and the fake
//! are per process. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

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

const APP: &str = "/var/log/api/app.log";
/// The times of app.log's lines, oldest first; the newest is 11:00.
const TIMES: [&str; 6] = ["08:00", "09:00", "09:30", "10:00", "10:30", "11:00"];

fn app_log() -> String {
    TIMES.iter().map(|t| format!("2026-12-08 {t}:00.000 INFO api at {t}\n")).collect()
}

/// The lines shown are exactly those from `from` on.
fn shown_from(app: &Headless, from: &str) -> bool {
    let i = TIMES.iter().position(|t| *t == from).unwrap();
    has(app, &format!("{} lines", TIMES.len() - i)) && TIMES[i..].iter().all(|t| has(app, &format!("api at {t}"))) && TIMES[..i].iter().all(|t| !has(app, &format!("api at {t}")))
}

/// The sidebar row of the Log Space opened last.
fn newest_row(app: &Headless) -> String {
    (0..64).rev().map(|n| format!("id:space-{n}")).find(|r| shows(app, r)).unwrap()
}

/// ⌘O on app.log of prod-2, once its folder is listed.
fn pick_app_log(app: &mut Headless) {
    app.press_key("mod+o").unwrap();
    settle(app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{APP}")).unwrap();
    until(app, "listed", |a| shows(a, "id:pk-rfile-app.log") && has(a, "the newest lines"));
}

#[test]
fn live_reads_from_its_starting_time() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_starting_time_{}", std::process::id()));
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
    fake.put(APP, &app_log());
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- From the last hour: the hour before the newest line (11:00), from 10:00 on.
    pick_app_log(&mut app);
    app.press("id:pk-from").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:pk-from-menu"), "{:?}", texts(&app));
    app.press("id:pk-from-1h").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "the last hour") && !has(&app, "the newest lines"), "{:?}", texts(&app));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "read from 10:00", |a| has(a, "Live · prod-2") && shown_from(a, "10:00"));
    assert_eq!(fake.starts.lock().unwrap().last(), Some(&(APP.to_string(), Some("1h".to_string()))));
    let hour = newest_row(&app);

    // ---- From a time typed in Options, on the file's clock: from 09:30 on.
    pick_app_log(&mut app);
    app.press("id:pk-from").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-from-time").unwrap();
    until(&mut app, "the time field in Options", |a| shows(a, "id:pk-opt-at"));
    app.type_text("id:pk-opt-at", "09:30").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "09:30") && !has(&app, "a time…"), "the sentence says the time: {:?}", texts(&app));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "read from 09:30", |a| has(a, "Live · prod-2") && shown_from(a, "09:30"));
    assert_eq!(fake.starts.lock().unwrap().last(), Some(&(APP.to_string(), Some("09:30".to_string()))));
    assert_ne!(newest_row(&app), hour, "a Live Log Space of its own");

    // ---- The last-hour Log Space, closed and opened again, reads from its Starting Time again.
    let id = hour.trim_start_matches("id:space-").to_string();
    app.press(&hour).unwrap();
    until(&mut app, "the last-hour space shows", |a| shown_from(a, "10:00"));
    app.press(&format!("id:close-tab-{id}")).unwrap();
    until(&mut app, "closed", |a| !shows(a, &format!("id:tab-{id}")));
    app.press(&hour).unwrap();
    until(&mut app, "read again from 10:00", |a| shows(a, &format!("id:tab-{id}")) && has(a, "Live · prod-2") && shown_from(a, "10:00"));
    assert_eq!(fake.starts.lock().unwrap().last(), Some(&(APP.to_string(), Some("1h".to_string()))), "its Starting Time is kept");

    let _ = std::fs::remove_dir_all(&root);
}
