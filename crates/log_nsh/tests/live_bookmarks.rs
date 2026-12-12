//! Bookmarks of a Live Log Space (headless, `nsh-testing`) over a
//! `FakeRemote`: a line that leaves the Live Window stays in its Bookmark as
//! "no longer held" (Copy as Markdown passes over it), a Bookmark whose
//! lines all left stays with its note, and one of a file removed from the
//! Log Space goes. Its own test binary: the config folder and the fake are
//! per process. Needs the `[patch]` of `.cargo/config.toml`: run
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

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn count(app: &Headless, sel: &str) -> usize {
    app.screen().count(sel).unwrap_or(0)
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

fn line(i: usize, level: &str) -> String {
    format!("2026-12-08 10:{:02}:{:02}.000 {level} api line {i}\n", i / 60, i % 60)
}

fn lines(from: usize, to: usize) -> String {
    (from..to).map(|i| line(i, "INFO")).collect()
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
    // A Live Window of 20 lines, so lines leave it with few.
    std::fs::write(root.join("cfg/settings.tsv"), "liveWindow\t20\nloadMore\t10\nfullRead\t35\n").unwrap();
}

#[test]
fn live_bookmarks_keep_lines_no_longer_held() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_bm_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    seed(&root);
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    const WORKER: &str = "/var/log/api/worker.log";
    fake.put(APP, &lines(0, 3));
    fake.put(WORKER, &line(3, "WARN"));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // Follow app.log and worker.log of prod-2: rows app 0, 1, 2, then worker 3.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.type_text("id:pk-input", "prod-2").unwrap();
    until(&mut app, "default logs ticked", |a| has(a, "app.log, worker.log"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "4 lines") && has(a, "Live · prod-2"));

    // One more line of app.log (api line 4, row 5).
    fake.grow(APP, &line(4, "INFO"));
    until(&mut app, "5 lines", |a| has(a, "5 lines"));
    // Bookmark 1: app's lines "api line 2" and "api line 4", with a note. Bookmark 2: the worker's line.
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);
    app.press("id:gutter-3").unwrap();
    app.press_key("b").unwrap();
    app.press("id:gutter-5").unwrap();
    app.press_key("shift+b").unwrap();
    app.press("id:gutter-4").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1") && shows(&app, "id:bm-card-2"), "{:?}", texts(&app));
    // One letter: each letter typed builds the cards again (headless loses the rest).
    app.type_text("id:bm-1-note", "z").unwrap();
    settle(&mut app, 100);

    // 19 more lines: app holds 23, more than its Live Window (20) allows, so
    // its three oldest (api line 0, 1, 2) leave.
    fake.grow(APP, &lines(5, 24));
    until(&mut app, "grown", |a| has(a, "4 of 21") && shows(a, "id:bm-1-gone-3"));
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-1-gone-3") && count(&app, "id:bm-card-1 >> text:no longer held") == 1, "api line 2 no longer held: {:?}", texts(&app));
    assert!(shows(&app, "id:bm-card-1 >> text:/api line 4$/"), "api line 4 still has its text: {:?}", texts(&app));
    assert!(shows(&app, "id:bm-card-2 >> text:/api line 3$/"), "{:?}", texts(&app));

    // Copy as Markdown: the note and api line 4; nothing for api line 2.
    app.press("id:bm-more").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Copy as Markdown").unwrap();
    settle(&mut app, 100);
    let md = app.screen().clipboard().unwrap_or_default().to_string();
    assert!(md.contains("— z") && md.contains("api line 4\n") && !md.contains("api line 2\n"), "{md}");
    // Copy: the lines held only.
    app.press("id:bm-copy").unwrap();
    settle(&mut app, 100);
    let copied = app.screen().clipboard().unwrap_or_default().to_string();
    assert!(copied.contains("api line 4") && !copied.contains("api line 2"), "{copied}");

    // Three more lines: api line 4 leaves too; the card stays, with its note and two rows no longer held.
    fake.grow(APP, &lines(24, 27));
    until(&mut app, "api line 4 left", |a| count(a, "id:bm-card-1 >> text:no longer held") == 2);
    assert!(shows(&app, "id:bm-card-1") && !shows(&app, "id:bm-card-1 >> text:/api line 4$/"), "{:?}", texts(&app));
    assert_eq!(app.screen().input_text("id:bm-1-note").ok().flatten(), Some("z"));

    // worker.log removed from the Log Space: its Bookmark goes; the other stays.
    app.right_click("id:space-1-file-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Remove from Log Space").unwrap();
    until(&mut app, "worker removed", |a| !shows(a, "id:space-1-file-1"));
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1") && !shows(&app, "id:bm-card-2"), "{:?}", texts(&app));
    assert_eq!(count(&app, "id:bm-card-1 >> text:no longer held"), 2);

    let _ = std::fs::remove_dir_all(&root);
}
