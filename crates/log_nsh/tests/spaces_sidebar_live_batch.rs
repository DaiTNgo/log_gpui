//! A Live batch does not make the Log Spaces tree again (headless,
//! `nsh-testing`, over a `FakeRemote`): two Log Spaces, one Static and one
//! Live; while lines come in, the ⋯ of the hovered Static row and the green
//! dot of the Live row keep their views (reactive-overlay-close 03). Its own
//! test binary: the config folder and the fake are per process. Needs the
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
fn a_live_batch_keeps_the_sidebar_rows() {
    let root = std::env::temp_dir().join(format!("log_nsh_sidebar_batch_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let dir = root.join("payments");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.log"), "2026-12-08 10:00:01.000 INFO api one\n").unwrap();
    std::fs::write(dir.join("gateway.log"), "2026-12-08 10:00:03.000 WARN gw two\n").unwrap();
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    fake.put(APP, &(0..20).map(line).collect::<String>());
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // A Static Log Space (a dropped folder), then a Live one.
    app.drop_files("id:start-page", vec![format!("file://{}", dir.display())]).unwrap();
    until(&mut app, "static space", |a| shows(a, "space-1"));
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{APP}")).unwrap();
    until(&mut app, "typed file", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "20 lines"));
    let live = (2..64).find(|n| shows(&app, &format!("space-{n}-connected"))).expect("a connected Live Log Space");
    let dot = format!("id:space-{live}-connected");

    // The pointer on the Static row: its ⋯ shows.
    app.hover("id:space-1").unwrap();
    until(&mut app, "⋯ on hover", |a| shows(a, "row-more-1-space"));
    let more_before = app.screen().id("id:row-more-1-space").unwrap();
    let dot_before = app.screen().id(&dot).unwrap();

    for batch in 0..3 {
        let from = 20 + batch * 3;
        fake.grow(APP, &(from..from + 3).map(line).collect::<String>());
        let total = format!("{} lines", from + 3);
        until(&mut app, "the batch shown", |a| has(a, &total));
        settle(&mut app, 300);
        assert_eq!(app.screen().id("id:row-more-1-space").unwrap(), more_before, "batch {batch}: the Static row's ⋯ is kept");
        assert_eq!(app.screen().id(&dot).unwrap(), dot_before, "batch {batch}: the Live row's dot is kept");
    }
    let _ = std::fs::remove_dir_all(&root);
}
