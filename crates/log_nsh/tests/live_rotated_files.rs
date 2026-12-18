//! Rotated Files in the Open picker (headless, `nsh-testing`, over a
//! `FakeRemote`): Copy whole of app.log offers its Rotated Files in Options
//! (app.log.1, app.log.2, newest first), not ticked; ticked, they are copied
//! with it, and their lines show as the older ones, above app.log's.
//! Followed, app.log offers no such choice (devices-review 13): held from its
//! first line, its newest Rotated File is offered at the top, and Load more
//! reads on into it, then the next, each an earlier Generation above
//! (`SourceEvent::Earlier`, `EarlierAvailable`, sent by the `FakeRemote` with
//! `read_rotated`). The Break between two Generations, and the one at the
//! top, name the file of their own Generation (devices-review 12).
//!
//! The Live Log Space follows one file, so its Row Order (Received) shows its
//! lines as a file's own order, and the older Generations read above it come
//! as one block on top (the same rows as by time).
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

const DIR: &str = "/var/log/api/";

#[test]
fn rotated_files_are_offered_and_read_as_older_lines() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_rotated_files_{}", std::process::id()));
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
    p2.default_logs = DIR.into();
    store.put("prod-2", &p2).unwrap();
    // A Load More Step of 2 lines: one Load more reads one Rotated File.
    std::fs::write(root.join("cfg/settings.tsv"), "loadMore\t2\n").unwrap();

    let fake = FakeRemote::new();
    // The current file and two Generations before it, a day apart.
    fake.put(&format!("{DIR}app.log"), "2026-12-08 10:00:00.000 INFO api today a\n2026-12-08 10:00:01.000 INFO api today b\n");
    fake.put(&format!("{DIR}app.log.1"), "2026-12-07 10:00:00.000 INFO api yesterday a\n2026-12-07 10:00:01.000 INFO api yesterday b\n");
    fake.put(&format!("{DIR}app.log.2"), "2026-12-06 10:00:00.000 INFO api two days ago a\n2026-12-06 10:00:01.000 INFO api two days ago b\n");
    fake.put(&format!("{DIR}worker.log"), "2026-12-08 10:00:02.000 INFO worker\n");
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- ⌘O on app.log, Copy whole: Options offers its Rotated Files, not ticked.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{DIR}app.log")).unwrap();
    until(&mut app, "listed", |a| shows(a, "id:pk-rfile-app.log") && shows(a, "id:pk-rfile-app.log.1") && shows(a, "id:pk-rfile-app.log.2"));
    app.press("id:pk-how").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-how-copy").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "Copy whole") && has(&app, "into a new Static Log Space"), "{:?}", texts(&app));
    app.press("id:pk-options").unwrap();
    until(&mut app, "Options", |a| shows(a, "id:pk-opt-rot"));
    assert!(has(&app, "Also copy rotated files"), "{:?}", texts(&app));
    assert!(has(&app, "app.log.1, app.log.2"), "its Rotated Files, newest first (not worker.log): {:?}", texts(&app));

    // ---- Ticked, Copy reads them with app.log, into one Static Log Space.
    app.press("id:pk-opt-rot").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-follow").unwrap();
    until(&mut app, "the copies open", |a| has(a, "Static · 3 files") && has(a, "6 lines"));
    let got = fake.downloads.lock().unwrap().clone();
    for f in ["app.log", "app.log.1", "app.log.2"] {
        assert!(got.contains(&format!("{DIR}{f}")), "{f} copied: {got:?}");
    }
    assert!(!got.contains(&format!("{DIR}worker.log")), "{got:?}");

    // ---- The older Generations' lines come above the current file's, oldest first.
    let all = texts(&app);
    let pos = |t: &str| all.iter().position(|x| x == t).unwrap_or_else(|| panic!("{t} not shown: {all:?}"));
    let order = ["api two days ago a", "api two days ago b", "api yesterday a", "api yesterday b", "api today a", "api today b"];
    for w in order.windows(2) {
        assert!(pos(w[0]) < pos(w[1]), "{} above {}: {all:?}", w[0], w[1]);
    }

    // ---- Followed, app.log is held from its first line: its newest Rotated File is offered at the top, with Load more.
    fake.read_rotated(true);
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{DIR}app.log")).unwrap();
    until(&mut app, "listed again", |a| shows(a, "id:pk-rfile-app.log"));
    app.press("id:pk-how").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-how-follow").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "Live · prod-2") && has(a, "2 lines"));
    // The Break at the top: the line 1 of `file` held, `next` on the Device.
    let top = |a: &Headless, file: &str, next: &str| {
        let head = format!("prod-2:{DIR}app.log · this is line 1 of {file} — {next} (");
        texts(a).iter().any(|t| t.starts_with(&head) && t.ends_with(") is on prod-2"))
    };
    until(&mut app, "app.log.1 offered", |a| top(a, "app.log", "app.log.1"));
    assert!(shows(&app, "id:live-load-more"), "Load more at the top: {:?}", texts(&app));

    // ---- Load more reads app.log.1 above app.log, an older Generation; the Breaks name their own files.
    app.press("id:live-load-more").unwrap();
    until(&mut app, "app.log.1 read above", |a| has(a, "4 lines") && top(a, "app.log.1", "app.log.2"));
    assert!(fake.told(&format!("{DIR}app.log")).contains(&log_core::live::SourceCommand::SetWindow(4)));
    assert!(has(&app, &format!("prod-2:{DIR}app.log · app.log.1 ends here; the lines below are app.log")), "{:?}", texts(&app));
    let all = texts(&app);
    let pos = |t: &str| all.iter().position(|x| x == t).unwrap_or_else(|| panic!("{t} not shown: {all:?}"));
    for w in ["api yesterday a", "api yesterday b", "api today a", "api today b"].windows(2) {
        assert!(pos(w[0]) < pos(w[1]), "{} above {}: {all:?}", w[0], w[1]);
    }

    // ---- Again: app.log.2 above app.log.1; its Break says the lines below are app.log.1's, not app.log's.
    app.press("id:live-load-more").unwrap();
    until(&mut app, "app.log.2 read above", |a| has(a, &format!("prod-2:{DIR}app.log · app.log.2 ends here; the lines below are app.log.1")));
    assert!(has(&app, "6 lines"), "{:?}", texts(&app));
    assert!(has(&app, &format!("prod-2:{DIR}app.log · app.log.1 ends here; the lines below are app.log")), "{:?}", texts(&app));
    let all = texts(&app);
    let pos = |t: &str| all.iter().position(|x| x == t).unwrap_or_else(|| panic!("{t} not shown: {all:?}"));
    for w in order.windows(2) {
        assert!(pos(w[0]) < pos(w[1]), "{} above {}: {all:?}", w[0], w[1]);
    }
    // No Rotated File older than app.log.2: nothing more is offered.
    until(&mut app, "nothing older", |a| !shows(a, "id:live-top"));

    let _ = std::fs::remove_dir_all(&root);
}
