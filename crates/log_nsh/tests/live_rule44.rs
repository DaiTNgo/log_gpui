//! Only The Open Tab Reads (rule 44, live-tab-watch group 0), headless over
//! a `FakeRemote`: a Live Log Space whose tab is left stops reading (its
//! sources Paused, its Live Globs looking for nothing) but keeps the
//! connection to its Device; chosen again it catches up, every line once,
//! a rotation while away a Break as usual, without following again (a Warm
//! Tab). A Local Live File catches up from the byte reached. A Live Log
//! Space with a Remote Command reads on while its tab is open, and its tab
//! has no Watch. Its own test binary: the config folder and the fake are
//! per process. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use log_nsh::device::{self, FakeRemote, Store};
use log_core::remote::server::{AuthMethod, Server, ServerStore};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::path::PathBuf;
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

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label).filter(|l| !l.is_empty() && !l.starts_with('-')).collect()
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
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-3", "10.20.4.13", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/var/log/api/".into();
    store.put("prod-2", &p2).unwrap();
    // A Live Glob looks for new files every second.
    std::fs::write(root.join("cfg/settings.tsv"), "globScan\t1\n").unwrap();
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

/// Chooses the tab of Log Space `id`.
fn choose(app: &mut Headless, id: u64) {
    app.press(&format!("id:tab-{id}")).unwrap();
    settle(app, 100);
}

#[test]
fn only_the_open_tab_reads() {
    let root = std::env::temp_dir().join(format!("log_nsh_rule44_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    const DB: &str = "/var/log/db/db.log";
    const CMD: &str = "kubectl logs -f worker";
    fake.put(APP, &lines(0, 3));
    fake.put(DB, &lines(100, 102));
    fake.put("/var/log/glob/a.log", &line(60, "INFO"));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- Two Live Log Spaces, on prod-2 and prod-3: the one shown reads, the other not.
    open_on(&mut app, "prod-2");
    until(&mut app, "default logs ticked", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following prod-2", |a| has(a, "3 lines") && has(a, "Live · prod-2"));
    let p2 = newest_tab(&app);
    assert!(fake.reading(APP));
    open_on(&mut app, &format!("prod-3:{DB}"));
    until(&mut app, "typed file", |a| has(a, "db.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following prod-3", |a| has(a, "2 lines") && has(a, "Live · prod-3"));
    let p3 = newest_tab(&app);
    assert_ne!(p2, p3, "its own Log Space");
    until(&mut app, "prod-2 left stops reading", |_| !fake.reading(APP));
    assert!(fake.reading(DB), "the tab shown reads");
    // Its connection stays.
    assert!(!fake.disconnected.lock().unwrap().iter().any(|d| d == "prod-2"), "the connection to prod-2 stays");

    // ---- Written while away: nothing comes in; back, every line once, without following again.
    let starts = fake.starts.lock().unwrap().iter().filter(|(p, _)| p == APP).count();
    fake.grow(APP, &lines(3, 6));
    settle(&mut app, 400);
    choose(&mut app, p2);
    until(&mut app, "caught up", |a| has(a, "6 lines") && has(a, "api line 5"));
    assert!(fake.reading(APP) && !fake.reading(DB), "prod-2 reads, prod-3 left stops");
    for i in 0..6 {
        assert_eq!(times(&app, &format!("api line {i}")), 1, "line {i} once: {:?}", texts(&app));
    }
    assert_eq!(fake.starts.lock().unwrap().iter().filter(|(p, _)| p == APP).count(), starts, "a Warm Tab: not followed again");
    // New lines come while it shows.
    fake.grow(APP, &line(6, "INFO"));
    until(&mut app, "reading on", |a| has(a, "7 lines") && has(a, "api line 6"));

    // ---- Rotated while away: a Break as usual, its lines once.
    choose(&mut app, p3);
    until(&mut app, "left again", |_| !fake.reading(APP));
    fake.rotate(APP, &line(10, "INFO"));
    settle(&mut app, 300);
    choose(&mut app, p2);
    until(&mut app, "rotated while away", |a| has(a, "api line 10") && texts(a).iter().any(|t| t.contains("rotated")));
    assert_eq!(times(&app, "api line 10"), 1);

    // ---- A Live Glob left looks for no new file; back, it looks at once.
    open_on(&mut app, "prod-3:/var/log/glob/*.log");
    until(&mut app, "glob typed", |a| has(a, "*.log — 1 file now") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "glob space", |a| has(a, "api line 60") && has(a, "Live · prod-3"));
    let glob = newest_tab(&app);
    choose(&mut app, p2);
    until(&mut app, "glob left", |_| !fake.reading("/var/log/glob/a.log"));
    fake.put("/var/log/glob/b.log", &line(61, "WARN"));
    // Two scans' time: it looks for nothing while left.
    settle(&mut app, 2500);
    assert!(!texts(&app).iter().any(|t| t.contains("of /var/log/glob/*.log joined")), "no scan while left: {:?}", texts(&app));
    assert!(!fake.reading("/var/log/glob/b.log") && fake.told("/var/log/glob/b.log").is_empty(), "b.log not followed while left");
    choose(&mut app, glob);
    until(&mut app, "b.log joins on return", |a| has(a, "api line 61") && has(a, "api line 60"));

    // ---- A Remote Command reads on while its tab is open, and its tab has no Watch.
    choose(&mut app, p3);
    open_on(&mut app, &format!("prod-2$ {CMD}"));
    until(&mut app, "command", |a| has(a, CMD) && !has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "command space", |a| has(a, "Live · prod-2") && has(a, "0 lines"));
    let cmd = newest_tab(&app);
    choose(&mut app, p3);
    settle(&mut app, 200);
    assert!(fake.reading(CMD), "a Remote Command is not paused when its tab is left");
    for i in 0..50 {
        fake.grow(CMD, &line(200 + i, if i % 10 == 0 { "ERROR" } else { "INFO" }));
    }
    // Its tab says it reads, with the ERRORs it took in.
    until(&mut app, "counted while left", |a| shows(a, "label:/reads while its tab is open \\(Remote Command\\) · 5 new ERRORs/"));
    choose(&mut app, cmd);
    until(&mut app, "all 50 lines", |a| has(a, "50 lines"));
    assert!(!shows(&app, "id:live-watch"), "no Watch button on a Remote Command");
    app.right_click(&format!("id:tab-{cmd}")).unwrap();
    settle(&mut app, 100);
    let items = menu(&app);
    assert!(!items.iter().any(|x| x == "Watch") && items.iter().any(|x| x == "Close Tab"), "{items:?}");
    app.close_menu().unwrap();

    // ---- Closing the last tab of a Live Log Space ends its connection when nothing else uses the Device.
    let let_go = fake.disconnected.lock().unwrap().iter().filter(|d| *d == "prod-3").count();
    app.press(&format!("id:close-tab-{glob}")).unwrap();
    until(&mut app, "glob closed", |a| !shows(a, &format!("id:tab-{glob}")));
    assert_eq!(fake.disconnected.lock().unwrap().iter().filter(|d| *d == "prod-3").count(), let_go, "prod-3 still has db.log's tab");
    app.press(&format!("id:close-tab-{p3}")).unwrap();
    until(&mut app, "prod-3 closed", |a| !shows(a, &format!("id:tab-{p3}")));
    until(&mut app, "prod-3 let go", |_| fake.disconnected.lock().unwrap().iter().filter(|d| *d == "prod-3").count() == let_go + 1);

    // ---- A Local Live File: left, it reads nothing; back, it reads on from the byte it reached.
    let here = root.join("here.log");
    std::fs::write(&here, lines(300, 302)).unwrap();
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("{}/", root.display())).unwrap();
    until(&mut app, "listed here", |a| shows(a, "id:pk-file-here.log"));
    app.press("id:pk-file-here.log").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-lhow").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-lhow-follow").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-open").unwrap();
    until(&mut app, "following here.log", |a| has(a, "Live · This Mac") && has(a, "api line 301"));
    let local = newest_tab(&app);
    choose(&mut app, p2);
    settle(&mut app, 300);
    std::fs::OpenOptions::new().append(true).open(&here).unwrap().write_all(lines(302, 305).as_bytes()).unwrap();
    // Longer than the local source's poll: it would have read them by now.
    settle(&mut app, 1200);
    choose(&mut app, local);
    until(&mut app, "local caught up", |a| has(a, "5 lines") && has(a, "api line 304"));
    for i in 300..305 {
        assert_eq!(times(&app, &format!("api line {i}")), 1, "line {i} once: {:?}", texts(&app));
    }

    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
