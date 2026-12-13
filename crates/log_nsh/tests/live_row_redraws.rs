//! What a Live batch draws again (headless, `nsh-testing`, over a
//! `FakeRemote`): only its new rows, in the Main View and in the Focus Pane,
//! while Search paints; the rows kept are not read again
//! (`log_nsh::probe`). Its own test binary: the config folder and the fake
//! are per process. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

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

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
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
    assert!(Store::load().devices().iter().any(|d| d.name == "prod-2"));
}

#[test]
fn a_live_batch_draws_only_its_new_rows() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_rows_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    fake.put(APP, &(0..100).map(line).collect::<String>());
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{APP}")).unwrap();
    until(&mut app, "typed file", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "100 lines") && shows(a, "row-99"));

    // Search paints every line, and the Focus Pane lists them (at its end).
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    app.clear("id:search").unwrap();
    app.type_text("id:search", "line").unwrap();
    until(&mut app, "Focus Pane lists", |a| shows(a, "fp-row-100"));
    settle(&mut app, 400);
    // The Main View at its newest line again (the Search moved it).
    if shows(&app, "live-follow") {
        app.press("id:live-follow").unwrap();
    }
    until(&mut app, "following again", |a| shows(a, "live-following") && shows(a, "row-99"));
    settle(&mut app, 400);

    for batch in 0..3 {
        let from = 100 + batch * 3;
        log_nsh::probe::take();
        fake.grow(APP, &(from..from + 3).map(line).collect::<String>());
        let total = format!("{} lines", from + 3);
        until(&mut app, "the batch shown", |a| has(a, &total) && shows(a, &format!("row-{}", from + 2)) && shows(a, &format!("fp-row-{}", from + 3)));
        settle(&mut app, 600);
        let c = log_nsh::probe::take();
        let new: Vec<usize> = (from..from + 3).collect();
        assert!(!c.main_rows.is_empty() && c.main_rows.iter().all(|n| new.contains(n)), "batch {batch}: Main View rows built {:?}", c.main_rows);
        assert!(c.focus_rows.iter().all(|n| new.contains(n)), "batch {batch}: Focus Pane rows built {:?}", c.focus_rows);
        // What is read: the block the new rows end (Main View), their lines
        // (Focus Pane), and the rows of the count's clocks (the newest, the
        // Contents dock's 6 labels), not the rows kept on screen.
        assert!(c.parsed <= 2 + 1 + 6, "batch {batch}: {} reads", c.parsed);
    }
    let _ = std::fs::remove_dir_all(&root);
}
