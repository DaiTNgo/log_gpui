//! The Inspector's Time band on a Live Log Space (headless, `nsh-testing`,
//! over a `FakeRemote`): no "Since first line"; no fourth row before any
//! Break; "Since last Break" once a lost connection is back. Its own test
//! binary: the config folder and the fake are per process. Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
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

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

fn says(app: &Headless, id: &str, value: &str) -> bool {
    app.screen().count(&format!("id:{id} >> text:{value}")).unwrap_or(0) > 0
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

fn line(i: usize) -> String {
    format!("2026-12-08 10:{:02}:{:02}.000 INFO api line {i}\n", i / 60, i % 60)
}

fn seed(root: &PathBuf) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let store = Store::load();
    assert!(store.devices().iter().any(|d| d.name == "prod-2"));
}

#[test]
fn since_last_break_on_a_live_log_space() {
    let root = std::env::temp_dir().join(format!("log_nsh_time_live_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    fake.put(APP, &(0..3).map(line).collect::<String>());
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
    app.type_text("id:pk-input", &format!("prod-2:{APP}")).unwrap();
    until(&mut app, "typed file", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "3 lines") && has(a, "Live · prod-2"));

    // No Break yet: since the previous line; the Break's row says "—"; never "Since first line".
    app.press_key("mod+i").unwrap();
    settle(&mut app, 150);
    app.press("id:msg-3").unwrap();
    until(&mut app, "the band", |a| says(a, "time-prev", "+1 s"));
    assert!(!shows(&app, "time-first") && says(&app, "time-break", "—"), "the fourth row kept: {:?}", texts(&app));

    // A lost connection, back: a Break above the next line (10:00:40).
    fake.lose(APP);
    until(&mut app, "reconnecting", |a| has_start(a, "Reconnecting prod-2 · try 1 in"));
    fake.restore(APP);
    app.press("id:live-retry").unwrap();
    fake.grow(APP, &line(40));
    until(&mut app, "back", |a| has(a, "3 of 4") && has(a, "Live · prod-2") && shows(a, "live-break-3"));
    fake.grow(APP, &line(80));
    until(&mut app, "a line after it", |a| has(a, "3 of 5") && has(a, "api line 80"));

    // The line 40 s after the Break's line: since the last Break.
    app.press("id:msg-5").unwrap();
    until(&mut app, "since the Break", |a| says(a, "time-break", "+40 s"));
    assert!(has(&app, "Since last Break") && !shows(&app, "time-first"), "{:?}", texts(&app));
    let _ = std::fs::remove_dir_all(&root);
}
