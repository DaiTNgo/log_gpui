//! Watch and the Warm Tab Budget (live-tab-watch groups 0 and 3), headless
//! over a `FakeRemote`, with a Warm Tab Budget of 0: a tab left goes Dormant
//! at once (a Live one's sources close, the connection to its Device stays;
//! chosen again, it follows again; a Static one is read again). Watch, from
//! a tab's menu or the status bar, keeps a tab reading while another shows
//! (never Dormant), and its tab counts the new ERRORs since it last showed;
//! 3 at most; it goes with its tab; `spaces.json` keeps it, and after a
//! restart a tab on Watch reads at once while the others stay Dormant. Its
//! own test binary: the config folder and the fake are per process.

use log_core::live::SourceCommand;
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
    // A tab left goes Dormant at once.
    std::fs::write(root.join("cfg/settings.tsv"), "warmBudget\t0\n").unwrap();
}

fn start() -> Headless {
    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    app
}

fn open_on(app: &mut Headless, q: &str) {
    app.press_key("mod+o").unwrap();
    settle(app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", q).unwrap();
    settle(app, 250);
}

/// Follows the file `path` of prod-3 in a Live Log Space of its own (the
/// tab shown is prod-2's); its id.
fn follow_prod3(app: &mut Headless, path: &str, shown: &str) -> u64 {
    open_on(app, &format!("prod-3:{path}"));
    until(app, "typed file", |a| has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(app, "following", |a| has(a, "Live · prod-3") && has(a, shown));
    newest_tab(app)
}

/// The newest tab's Log Space id.
fn newest_tab(app: &Headless) -> u64 {
    (0..64).rev().find(|n| shows(app, &format!("id:tab-{n}"))).unwrap()
}

fn choose(app: &mut Headless, id: u64) {
    app.press(&format!("id:tab-{id}")).unwrap();
    settle(app, 150);
}

/// Whether the Watch item of the tab of Log Space `id`'s menu is checked (None: no Watch item).
fn watch_item(app: &mut Headless, id: u64) -> Option<bool> {
    app.right_click(&format!("id:tab-{id}")).unwrap();
    settle(app, 100);
    let item = app.menu().unwrap_or_default().into_iter().find(|e| e.label == "Watch").map(|e| e.checked.unwrap_or(false));
    app.close_menu().unwrap();
    item
}

fn starts(fake: &FakeRemote, path: &str) -> usize {
    fake.starts.lock().unwrap().iter().filter(|(p, _)| p == path).count()
}

fn saved(cfg: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(cfg.join("spaces.json")).unwrap()).unwrap()
}

#[test]
fn watch_and_the_warm_tab_budget() {
    let root = std::env::temp_dir().join(format!("log_nsh_watch_{}", std::process::id()));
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
    const C: &str = "/var/log/db/c.log";
    const D: &str = "/var/log/db/d.log";
    fake.put(APP, &lines(0, 3));
    fake.put(DB, &lines(100, 102));
    fake.put(C, &lines(200, 201));
    fake.put(D, &lines(300, 304));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);
    let mut app = start();

    // ---- A Warm Tab Budget of 0: prod-2's tab left goes Dormant at once; its connection stays.
    open_on(&mut app, "prod-2");
    until(&mut app, "default logs ticked", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following prod-2", |a| has(a, "3 lines") && has(a, "Live · prod-2"));
    let a = newest_tab(&app);
    let b = follow_prod3(&mut app, DB, "2 lines");
    until(&mut app, "prod-2 Dormant", |_| fake.told(APP).contains(&SourceCommand::Close));
    assert!(!fake.reading(APP));
    assert!(!fake.disconnected.lock().unwrap().iter().any(|d| d == "prod-2"), "the connection to prod-2 stays while its tab is open");
    // Chosen again, it follows again.
    let before = starts(&fake, APP);
    fake.grow(APP, &line(3, "INFO"));
    choose(&mut app, a);
    until(&mut app, "prod-2 read again", |a| has(a, "4 lines") && has(a, "api line 3"));
    assert_eq!(starts(&fake, APP), before, "read on from its Remote Cache, not started over");
    assert!(fake.resumed.lock().unwrap().iter().any(|(p, same)| p == APP && *same), "resumed from its checkpoint");
    until(&mut app, "prod-3 Dormant", |_| fake.told(DB).contains(&SourceCommand::Close));

    // ---- Watch from the tab's menu: it reads on while another shows, and counts its new ERRORs.
    assert_eq!(watch_item(&mut app, a), Some(false));
    app.right_click(&format!("id:tab-{a}")).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Watch").unwrap();
    settle(&mut app, 150);
    assert_eq!(watch_item(&mut app, a), Some(true));
    assert!(shows(&app, "label:/^prod-2 — on Watch$/"), "{:?}", texts(&app));
    let closes = |f: &FakeRemote| f.told(APP).iter().filter(|c| **c == SourceCommand::Close).count();
    let closed = closes(&fake);
    choose(&mut app, b);
    until(&mut app, "prod-3 shows", |a| has(a, "Live · prod-3"));
    settle(&mut app, 300);
    assert!(fake.reading(APP), "a tab on Watch reads while another shows");
    assert_eq!(closes(&fake), closed, "never Dormant");
    fake.grow(APP, &(line(4, "ERROR") + &line(5, "INFO") + &line(6, "ERROR") + &line(7, "ERROR")));
    until(&mut app, "3 new ERRORs", |a| shows(a, "label:prod-2 — on Watch · 3 new ERRORs"));
    // Shown: its count goes; left again, it counts from there.
    choose(&mut app, a);
    until(&mut app, "seen", |a| has(a, "8 lines") && shows(a, "label:prod-2 — on Watch"));
    choose(&mut app, b);
    settle(&mut app, 200);
    assert!(shows(&app, "label:prod-2 — on Watch"), "nothing new yet: {:?}", texts(&app));
    fake.grow(APP, &line(8, "ERROR"));
    until(&mut app, "1 new ERROR", |a| shows(a, "label:prod-2 — on Watch · 1 new ERROR"));

    // ---- Watch from the status bar, up to 3; a fourth is refused with a note.
    assert!(shows(&app, "id:live-watch"), "{:?}", texts(&app));
    app.press("id:live-watch").unwrap();
    settle(&mut app, 150);
    assert_eq!(watch_item(&mut app, b), Some(true));
    choose(&mut app, a);
    let c = follow_prod3(&mut app, C, "1 lines");
    app.press("id:live-watch").unwrap();
    settle(&mut app, 150);
    choose(&mut app, a);
    let d = follow_prod3(&mut app, D, "4 lines");
    app.press("id:live-watch").unwrap();
    until(&mut app, "the limit's note", |a| texts(a).iter().any(|t| t.contains("Already 3 tabs on Watch")));
    assert_eq!(watch_item(&mut app, d), Some(false), "a fourth stays off");
    assert!(fake.reading(DB) && fake.reading(C), "both on Watch read while d.log shows");
    // Written within half a second of the last change.
    settle(&mut app, 900);
    let v = saved(&root.join("cfg"));
    let watched: Vec<u64> = v["tabs"].as_array().unwrap().iter().filter(|t| t["watch"] == true).map(|t| t["space"].as_u64().unwrap()).collect();
    assert_eq!(watched, vec![a, b, c], "{v}");

    // ---- Watch goes with its tab: closed and opened again, c.log is not on Watch, and Dormant once left.
    app.press(&format!("id:close-tab-{c}")).unwrap();
    until(&mut app, "c closed", |a| !shows(a, &format!("id:tab-{c}")));
    app.press(&format!("id:space-{c}")).unwrap();
    until(&mut app, "c again", |a| shows(a, &format!("id:tab-{c}")) && has(a, "api line 200"));
    assert_eq!(watch_item(&mut app, c), Some(false));
    choose(&mut app, d);
    until(&mut app, "c Dormant", |_| !fake.reading(C));

    // ---- A Static Log Space left goes Dormant too; chosen again, it is read again.
    let here = root.join("here.log");
    std::fs::write(&here, lines(400, 403)).unwrap();
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &here.display().to_string()).unwrap();
    settle(&mut app, 200);
    app.submit("id:pk-input").unwrap();
    until(&mut app, "static", |a| has(a, "3 lines") && has(a, "api line 402"));
    let s = newest_tab(&app);
    assert_eq!(watch_item(&mut app, s), None, "no Watch on a Static Log Space");
    assert!(!shows(&app, "id:live-watch"));
    choose(&mut app, d);
    settle(&mut app, 200);
    choose(&mut app, s);
    until(&mut app, "static read again", |a| has(a, "3 lines") && has(a, "api line 402"));
    // d.log shown at quit.
    choose(&mut app, d);
    settle(&mut app, 900);

    // ---- A restart: the tab shown and those on Watch read; the others stay Dormant until chosen.
    let (app_n, db_n, c_n, d_n) = (starts(&fake, APP), starts(&fake, DB), starts(&fake, C), starts(&fake, D));
    drop(app);
    let mut app = start();
    until(&mut app, "d.log shown", |a| has(a, "api line 303"));
    until(&mut app, "on Watch read at start", |_| starts(&fake, APP) == app_n + 1 && starts(&fake, DB) == db_n + 1);
    assert_eq!(starts(&fake, D), d_n + 1, "the tab shown at quit");
    assert_eq!(starts(&fake, C), c_n, "c.log stays Dormant");
    assert!(fake.reading(APP) && fake.reading(DB));
    assert_eq!(watch_item(&mut app, a), Some(true), "kept across the restart");
    fake.grow(APP, &line(9, "FATAL"));
    until(&mut app, "counted after the restart", |a| shows(a, "label:prod-2 — on Watch · 1 new ERROR"));
    choose(&mut app, c);
    until(&mut app, "c read when chosen", |a| has(a, "api line 200"));
    assert_eq!(starts(&fake, C), c_n + 1);

    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
