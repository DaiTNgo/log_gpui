//! The tab's sign (live-tab-watch groups 2 and 4), headless over a
//! `FakeRemote`: a Live tab left, whose file grows, shows the New Lines
//! Sign within a round of 5 s while it reads nothing (only the file's size
//! is asked, one batch for its Device); shown, the sign goes and the Live
//! dot shows. A file rotated or written over while away counts too (its
//! size, or its time). Watch beats New Lines, and shows its new ERRORs; a
//! Live Log Space with a Remote Command shows the Watch sign. The tab's
//! width never changes for a sign. Its own test binary: the config folder
//! and the fake are per process. Needs the `[patch]` of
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

/// Waits up to 8 s for `f`: more than a round of the New Lines Sign (5 s).
fn until_round(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..160 {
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
    settle(app, 150);
}

/// The width of the tab of Log Space `id`.
fn tab_w(app: &Headless, id: u64) -> f32 {
    app.screen().layout(&format!("id:tab-{id}")).unwrap().unwrap_or_else(|| panic!("tab {id} not on screen: {:?}", texts(app))).bounds.size.width.0
}

/// Whether the tab of Log Space `id` shows the New Lines Sign.
fn new_lines(app: &Headless, id: u64) -> bool {
    shows(app, &format!("id:tab-new-lines-{id}"))
}

/// Leaves prod-2's tab (shown) for the tab of Log Space `to`, and waits
/// until what its files are then has been noted (prod-2 asked once more).
fn leave(app: &mut Headless, fake: &FakeRemote, to: u64) {
    let asked = fake.stat_calls("prod-2");
    choose(app, to);
    until(app, "sizes noted when left", |_| fake.stat_calls("prod-2") > asked);
    // Taken in on the UI thread.
    settle(app, 300);
}

#[test]
fn a_tab_shows_one_sign() {
    let root = std::env::temp_dir().join(format!("log_nsh_tab_signs_{}", std::process::id()));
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
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- Two Live Log Spaces, on prod-2 and prod-3; the one shown has the Live dot.
    open_on(&mut app, "prod-2");
    until(&mut app, "default logs ticked", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following prod-2", |a| has(a, "3 lines") && has(a, "Live · prod-2"));
    let p2 = newest_tab(&app);
    until(&mut app, "the Live dot", |a| shows(a, &format!("id:tab-live-{p2}")));
    let asked = fake.stat_calls("prod-2");
    open_on(&mut app, &format!("prod-3:{DB}"));
    until(&mut app, "typed file", |a| has(a, "db.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following prod-3", |a| has(a, "2 lines") && has(a, "Live · prod-3"));
    let p3 = newest_tab(&app);
    assert_ne!(p2, p3);
    until(&mut app, "prod-2 left stops reading", |_| !fake.reading(APP));
    until(&mut app, "sizes noted when left", |_| fake.stat_calls("prod-2") > asked);
    settle(&mut app, 300);
    assert!(!new_lines(&app, p2), "nothing new yet");
    assert!(!shows(&app, &format!("id:tab-live-{p2}")), "the Live dot is the shown tab's");
    assert!(shows(&app, &format!("id:tab-sign-{p2}")));
    let width = tab_w(&app, p2);

    // ---- Its file grows while left: the sign within a round, nothing read.
    let downloads = fake.downloads.lock().unwrap().len();
    fake.grow(APP, &lines(3, 6));
    until_round(&mut app, "the New Lines Sign", |a| new_lines(a, p2));
    assert!(!fake.reading(APP), "the sign reads no line: the source stays Paused");
    assert_eq!(fake.downloads.lock().unwrap().len(), downloads, "no file read");
    {
        let stats = fake.stats.lock().unwrap();
        let (_, paths) = stats.iter().rev().find(|(d, _)| d == "prod-2").unwrap();
        assert_eq!(paths, &vec![APP.to_string()], "one batch for the Device, sizes only");
    }
    assert!(shows(&app, "label:prod-2 — new lines since you left this tab"), "{:?}", texts(&app));
    assert_eq!(tab_w(&app, p2), width, "the sign does not widen the tab");
    assert!(!new_lines(&app, p3), "the tab shown has no New Lines Sign");

    // ---- Shown: the sign goes, the lines come in once, the Live dot shows.
    choose(&mut app, p2);
    until(&mut app, "caught up", |a| has(a, "6 lines") && has(a, "api line 5"));
    assert!(!new_lines(&app, p2));
    until(&mut app, "the Live dot again", |a| shows(a, &format!("id:tab-live-{p2}")));

    // ---- Rotated while away (shorter than when left): the sign.
    leave(&mut app, &fake, p3);
    assert!(!new_lines(&app, p2));
    fake.rotate(APP, &line(10, "INFO"));
    until_round(&mut app, "the sign for a rotated file", |a| new_lines(a, p2));
    choose(&mut app, p2);
    until(&mut app, "rotated read", |a| has(a, "api line 10"));
    assert!(!new_lines(&app, p2));

    // ---- Written over with as many bytes while away: its time says so.
    leave(&mut app, &fake, p3);
    fake.put(APP, &line(11, "INFO"));
    until_round(&mut app, "the sign for a file written over", |a| new_lines(a, p2));
    choose(&mut app, p2);
    settle(&mut app, 200);
    assert!(!new_lines(&app, p2));

    // ---- Watch beats New Lines: the eye, with the new ERRORs over it; never the New Lines dot.
    app.right_click(&format!("id:tab-{p2}")).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Watch").unwrap();
    settle(&mut app, 150);
    until(&mut app, "the Watch eye", |a| shows(a, &format!("id:tab-watch-{p2}")));
    choose(&mut app, p3);
    settle(&mut app, 300);
    assert!(fake.reading(APP), "on Watch, it reads while another shows");
    fake.grow(APP, &(line(12, "ERROR") + &line(13, "INFO") + &line(14, "ERROR")));
    until(&mut app, "2 new ERRORs", |a| shows(a, &format!("id:tab-errors-{p2}")) && shows(a, "label:prod-2 — on Watch · 2 new ERRORs"));
    assert!(has(&app, "2"), "the count: {:?}", texts(&app));
    // A whole round: still no New Lines Sign.
    settle(&mut app, 5500);
    assert!(!new_lines(&app, p2), "Watch beats New Lines");
    assert!(shows(&app, &format!("id:tab-watch-{p2}")));
    assert_eq!(tab_w(&app, p2), width, "the eye and its count do not widen the tab");
    // Off Watch again.
    app.right_click(&format!("id:tab-{p2}")).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Watch").unwrap();
    settle(&mut app, 150);
    until(&mut app, "the eye goes", |a| !shows(a, &format!("id:tab-watch-{p2}")));

    // ---- A Live Log Space with a Remote Command shows the Watch sign, shown or not.
    open_on(&mut app, &format!("prod-2$ {CMD}"));
    until(&mut app, "command", |a| has(a, CMD) && !has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "command space", |a| has(a, "Live · prod-2") && has(a, "0 lines"));
    let cmd = newest_tab(&app);
    until(&mut app, "the Watch eye of a Remote Command", |a| shows(a, &format!("id:tab-watch-{cmd}")));
    assert!(!shows(&app, &format!("id:tab-live-{cmd}")), "Watch beats the Live dot");
    choose(&mut app, p3);
    settle(&mut app, 300);
    assert!(fake.reading(CMD), "it reads while its tab is open");
    assert!(shows(&app, &format!("id:tab-watch-{cmd}")));
    assert!(!new_lines(&app, cmd));

    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
