//! A Dormant Tab of a Live Log Space opens again from its Remote Cache
//! (openspec change `live-remote-cache`, tasks 3.8 and 4.4), headless over a
//! `FakeRemote` with a Warm Tab Budget of 0, so a tab left is Dormant at
//! once: chosen again, the lines it held show from the cache and only what
//! was written meanwhile is read (every line once, not followed again from
//! scratch), its Bookmark still holds its line, Load more reads on above, a
//! rotation while away gives a Break. Leaving keeps the cache folder;
//! closing the last tab removes it; one left by an earlier run goes at
//! start. Its own test binary: the config folder and the fake are per
//! process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

/// How many times the text `t` shows.
fn times(app: &Headless, t: &str) -> usize {
    texts(app).iter().filter(|x| *x == t).count()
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

fn line(i: usize, level: &str) -> String {
    format!("2026-12-08 10:{:02}:{:02}.000 {level} api line {i}\n", i / 60, i % 60)
}

fn lines(from: usize, to: usize) -> String {
    (from..to).map(|i| line(i, "INFO")).collect()
}

fn seed(root: &Path) {
    let mut servers = ServerStore::default();
    for (name, host) in [("prod-2", "10.20.4.12"), ("prod-3", "10.20.4.13")] {
        let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
        servers.save(Server::new(name, host, "deploy", agent)).unwrap();
    }
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/var/log/api/".into();
    store.put("prod-2", &p2).unwrap();
    // A tab left is Dormant at once; a Live Window of 20 lines.
    std::fs::write(root.join("cfg/settings.tsv"), "warmBudget\t0\nliveWindow\t20\nloadMore\t10\nfullRead\t100\n").unwrap();
}

fn open_on(app: &mut Headless, q: &str) {
    app.press_key("mod+o").unwrap();
    settle(app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", q).unwrap();
    settle(app, 250);
}

/// The newest tab's Log Space id.
fn newest_tab(app: &Headless) -> u64 {
    (0..64).rev().find(|n| shows(app, &format!("id:tab-{n}"))).unwrap()
}

fn choose(app: &mut Headless, id: u64) {
    app.press(&format!("id:tab-{id}")).unwrap();
    settle(app, 100);
}

/// The Remote Cache folder of the Live Log Space `id` in this run.
fn space_dir(cache: &Path, id: u64) -> PathBuf {
    cache.join("remote-cache").join(format!("run-{}", std::process::id())).join(id.to_string())
}

#[test]
fn a_dormant_live_tab_opens_again_from_its_remote_cache() {
    let root = std::env::temp_dir().join(format!("log_nsh_dormant_cache_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    seed(&root);
    // The cache folder is the config folder here (no LOG_NSH_CACHE_DIR).
    let cache = root.join("cfg");
    // A Remote Cache left by an earlier run that crashed: it goes at start.
    let stale = cache.join("remote-cache/run-1/7/0123456789abcdef");
    std::fs::create_dir_all(stale.join("gen-0")).unwrap();
    std::fs::write(stale.join("meta.json"), "{}").unwrap();
    std::fs::write(stale.join("gen-0/seg-0.log"), "old\n").unwrap();

    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    const DB: &str = "/var/log/db/db.log";
    fake.put(APP, &lines(0, 30));
    fake.put(DB, &lines(100, 102));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1100.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    assert!(!cache.join("remote-cache/run-1").exists(), "an earlier run's Remote Cache goes at start");

    // ---- Follow app.log: its newest 20 lines (10..30), kept in its Remote Cache.
    open_on(&mut app, "prod-2");
    until(&mut app, "default logs ticked", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following prod-2", |a| has(a, "20 lines") && has(a, "Live · prod-2"));
    let p2 = newest_tab(&app);
    let dir = space_dir(&cache, p2);
    assert!(dir.is_dir(), "its Remote Cache is under the cache folder: {}", dir.display());

    // A Bookmark on api line 25 (row 16).
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);
    app.press("id:gutter-16").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1 >> text:/api line 25$/"), "{:?}", texts(&app));

    // ---- Left for another tab: Dormant. It reads nothing; its cache stays.
    open_on(&mut app, &format!("prod-3:{DB}"));
    until(&mut app, "typed file", |a| has(a, "db.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following prod-3", |a| has(a, "2 lines") && has(a, "Live · prod-3"));
    let p3 = newest_tab(&app);
    until(&mut app, "app.log left stops", |_| !fake.reading(APP));
    assert!(dir.is_dir(), "a Dormant Tab keeps its Remote Cache");

    // ---- Written while Dormant; chosen again: the kept lines and only the new ones, once each.
    let starts = fake.starts.lock().unwrap().iter().filter(|(p, _)| p == APP).count();
    fake.grow(APP, &lines(30, 31));
    settle(&mut app, 300);
    choose(&mut app, p2);
    until(&mut app, "woken", |a| has(a, "21 lines") && has(a, "api line 30") && has(a, "api line 10"));
    for i in 10..31 {
        assert_eq!(times(&app, &format!("api line {i}")), 1, "line {i} once: {:?}", texts(&app));
    }
    assert_eq!(fake.resumed.lock().unwrap().last(), Some(&(APP.to_string(), true)), "read on from its Checkpoint");
    assert_eq!(fake.starts.lock().unwrap().iter().filter(|(p, _)| p == APP).count(), starts, "not followed again from its Starting Time");
    // Its Bookmark still holds api line 25.
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);
    if !shows(&app, "id:bm-card-1") {
        app.press_key("mod+shift+b").unwrap();
        settle(&mut app, 200);
    }
    assert!(shows(&app, "id:bm-card-1 >> text:/api line 25$/"), "the Bookmark holds its line: {:?}", texts(&app));
    assert!(!shows(&app, "id:bm-card-1 >> text:no longer held"), "{:?}", texts(&app));

    // ---- Load more after waking reads on above the oldest line kept.
    app.press("id:live-load-more").unwrap();
    until(&mut app, "older lines read", |a| has(a, "api line 0") && has(a, "31 lines"));
    for i in 0..31 {
        assert_eq!(times(&app, &format!("api line {i}")), 1, "line {i} once after Load more: {:?}", texts(&app));
    }

    // ---- Rotated while Dormant: the kept lines, a Break, then the new file's.
    choose(&mut app, p3);
    until(&mut app, "left again", |_| !fake.reading(APP));
    fake.rotate(APP, &line(50, "INFO"));
    settle(&mut app, 300);
    choose(&mut app, p2);
    until(&mut app, "rotated while away", |a| has(a, "api line 50") && texts(a).iter().any(|t| t.contains("rotated")));
    assert_eq!(times(&app, "api line 50"), 1);
    assert!(has(&app, "api line 30"), "the kept lines stay above: {:?}", texts(&app));
    assert_eq!(fake.resumed.lock().unwrap().last(), Some(&(APP.to_string(), false)));

    // ---- Closing its last tab removes its Remote Cache.
    app.press(&format!("id:close-tab-{p2}")).unwrap();
    until(&mut app, "closed", |a| !shows(a, &format!("id:tab-{p2}")));
    until(&mut app, "its Remote Cache gone", |_| !dir.exists());

    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
