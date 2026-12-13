//! When the overview ruler is made again (headless, `nsh-testing`, over a
//! `FakeRemote`): a Live batch that changes no stretch's mark makes none of
//! its Error / Warn marks or Match ticks again, and a Search makes only the
//! Match ticks again (`log_nsh::probe`). Its own test binary: the config
//! folder and the fake are per process. Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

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

/// Line `i`: the first an error, the rest INFO. However the file grows, the
/// first stretch holds the error and no other stretch holds one.
fn line(i: usize) -> String {
    let level = if i == 0 { "ERROR" } else { "INFO" };
    format!("2026-12-08 10:{:02}:{:02}.000 {level} api line {i}\n", i / 60 % 60, i % 60)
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
fn the_ruler_is_made_again_only_when_its_marks_change() {
    let root = std::env::temp_dir().join(format!("log_nsh_ruler_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    // More lines than the ruler has stretches for Matches (144): every one of them holds a Match.
    fake.put(APP, &(0..200).map(line).collect::<String>());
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
    until(&mut app, "following", |a| has(a, "200 lines") && shows(a, "row-199"));
    settle(&mut app, 400);
    assert_eq!(app.screen().count("id:ruler").unwrap(), 1);

    // A Search makes the Match ticks again, not the Error / Warn marks.
    log_nsh::probe::take();
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    app.clear("id:search").unwrap();
    app.type_text("id:search", "line").unwrap();
    until(&mut app, "the Matches", |a| a.screen().count("id:ruler-match").unwrap_or(0) == 144);
    settle(&mut app, 400);
    let c = log_nsh::probe::take();
    assert!(c.ruler_match_builds >= 1, "Search: Match ticks made {} times", c.ruler_match_builds);
    assert_eq!(c.ruler_mark_builds, 0, "Search: Error / Warn marks made again");
    if shows(&app, "live-follow") {
        app.press("id:live-follow").unwrap();
    }
    until(&mut app, "following again", |a| shows(a, "live-following") && shows(a, "row-199"));
    settle(&mut app, 400);

    // Batches that change no stretch's mark: nothing of the ruler is made again.
    for batch in 0..3 {
        let from = 200 + batch * 3;
        log_nsh::probe::take();
        fake.grow(APP, &(from..from + 3).map(line).collect::<String>());
        let total = format!("{} lines", from + 3);
        until(&mut app, "the batch shown", |a| has(a, &total) && shows(a, &format!("row-{}", from + 2)));
        settle(&mut app, 600);
        let c = log_nsh::probe::take();
        assert!(!c.main_rows.is_empty(), "batch {batch}: the new rows were drawn");
        assert_eq!((c.ruler_mark_builds, c.ruler_match_builds), (0, 0), "batch {batch}: ruler made again ({} marks, {} ticks)", c.ruler_marks, c.ruler_matches);
        assert_eq!(app.screen().count("id:ruler-match").unwrap(), 144);
    }

    // A batch with an error at its end marks the last stretch: the marks are made again, the ticks not.
    log_nsh::probe::take();
    fake.grow(APP, "2026-12-08 10:59:59.000 ERROR api line boom\n");
    until(&mut app, "the error shown", |a| has(a, "210 lines"));
    settle(&mut app, 600);
    let c = log_nsh::probe::take();
    assert_eq!(c.ruler_mark_builds, 1, "a new error: marks made {} times", c.ruler_mark_builds);
    assert_eq!(c.ruler_marks, 2, "the first stretch's error and the last's");
    assert_eq!(c.ruler_match_builds, 0, "a new error: Match ticks made again");
    let _ = std::fs::remove_dir_all(&root);
}
