//! A Live Log Space that follows files on two Devices (headless, `nsh-testing`,
//! over a `FakeRemote`): each Device has its own connection and state. When
//! one drops, only its files reconnect: the status bar says "Reconnecting
//! prod-2" (not prod-1), the Break "connection lost" is drawn for prod-2's file
//! alone, and prod-1's file keeps receiving lines the whole time (multi-device-live-space 3.1, 3.2).
//!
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

const API: &str = "/var/log/api/app.log";
const PAYMENT: &str = "/srv/payment/app.log";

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

fn api_line(i: usize) -> String {
    format!("2026-12-08 10:00:{:02}.000 INFO api line {i}\n", i % 60)
}

fn payment_line(i: usize) -> String {
    format!("2026-12-08 10:00:{:02}.500 INFO payment line {i}\n", i % 60)
}

fn open_on(app: &mut Headless, q: &str) {
    app.press_key("mod+o").unwrap();
    settle(app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", q).unwrap();
    settle(app, 250);
}

#[test]
fn a_device_that_drops_leaves_the_other_devices_files_reading() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_two_devices_drop_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let mut servers = ServerStore::default();
    for (name, host) in [("prod-1", "10.20.4.11"), ("prod-2", "10.20.4.12")] {
        let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
        servers.save(Server::new(name, host, "deploy", agent)).unwrap();
    }
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    // Load the Devices once, so they exist when the app starts.
    let _ = Store::load();

    let fake = FakeRemote::new();
    fake.put(API, &format!("{}{}", api_line(0), api_line(1)));
    fake.put(PAYMENT, &format!("{}{}", payment_line(0), payment_line(1)));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- prod-1's file opens a Live Log Space; prod-2's file joins it.
    open_on(&mut app, &format!("prod-1:{API}"));
    until(&mut app, "prod-1 file listed", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following prod-1", |a| has(a, "api line 1") && has(a, "Live · prod-1"));
    open_on(&mut app, &format!("prod-2:{PAYMENT}"));
    until(&mut app, "prod-2 file listed", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-live-into").unwrap();
    settle(&mut app, 150);
    app.press("id:pk-live-into-1").unwrap();
    settle(&mut app, 150);
    app.press("id:pk-follow").unwrap();
    until(&mut app, "both Devices on one timeline", |a| has(a, "api line 1") && has(a, "payment line 1"));
    assert!(!has_start(&app, "Reconnecting"), "{:?}", texts(&app));
    // One connection each, and one source each.
    assert_eq!(fake.following(), 2);

    // ---- prod-2 drops: its file reconnects, prod-1's keeps receiving lines.
    fake.lose_device("prod-2");
    until(&mut app, "prod-2 reconnecting", |a| has_start(a, "Reconnecting prod-2 · try 1 in"));
    assert!(shows(&app, "id:live-lost"), "{:?}", texts(&app));
    assert!(!has_start(&app, "Reconnecting prod-1"), "only prod-2 dropped: {:?}", texts(&app));
    fake.grow(API, &api_line(2));
    until(&mut app, "prod-1 reads on while prod-2 is down", |a| has(a, "api line 2"));
    assert!(has_start(&app, "Reconnecting prod-2"), "prod-2 is still down: {:?}", texts(&app));
    fake.retry_device_fails("prod-2");
    until(&mut app, "try 2", |a| has_start(a, "Reconnecting prod-2 · try 2 in"));
    fake.grow(API, &api_line(3));
    until(&mut app, "prod-1 reads on at try 2", |a| has(a, "api line 3"));

    // ---- prod-2 is back: its file reads on, with a Break above its next line; prod-1's file has none.
    fake.restore_device("prod-2");
    fake.grow(PAYMENT, &payment_line(2));
    until(&mut app, "prod-2 back", |a| has(a, "payment line 2") && !has_start(a, "Reconnecting"));
    assert!(!shows(&app, "id:live-lost"));
    assert!(texts(&app).iter().any(|t| t.starts_with("prod-2 · connection lost")), "a Break for prod-2: {:?}", texts(&app));
    assert!(!texts(&app).iter().any(|t| t.starts_with("prod-1 · connection lost")), "none for prod-1: {:?}", texts(&app));
    assert!(has(&app, "api line 3") && has(&app, "payment line 1"), "nothing lost: {:?}", texts(&app));
}
