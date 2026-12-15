//! Edit… on a Remote File and a Live Glob, and Stop watching / Resume
//! watching a Live Glob (headless, `nsh-testing`) over a `FakeRemote`: a
//! file edited to another path keeps its row and its File View, its lines
//! (and their Bookmark) go; a new Starting Time reads the same file again
//! and its Bookmark stays; a glob edited to a narrower one previews
//! `+0 files · −1 file · 2 kept`, keeps the files still matching untouched
//! and removes the other; a stopped glob adds no new file until it is
//! resumed, and stays stopped when its Log Space opens again, following
//! only the files it had (a file that came meanwhile joins on Resume
//! watching, devices-review 14). Its own test
//! binary: the config folder and the fake are per process. Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use log_core::live::SourceCommand;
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
    // Globs look for new files every second.
    std::fs::write(root.join("cfg/settings.tsv"), "liveWindow\t20\nloadMore\t10\nfullRead\t35\nglobScan\t1\n").unwrap();
}

fn open_on(app: &mut Headless, q: &str) {
    app.press_key("mod+o").unwrap();
    settle(app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", q).unwrap();
    settle(app, 250);
}

/// Opens the menu of `row` and picks `item`.
fn pick(app: &mut Headless, row: &str, item: &str) {
    app.right_click(row).unwrap();
    settle(app, 100);
    assert!(menu(app).iter().any(|x| x == item), "{item} in {:?}", menu(app));
    app.choose_menu_item(item).unwrap();
    settle(app, 200);
}

#[test]
fn edit_remote_files_and_live_globs() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_edit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    const WORKER: &str = "/var/log/api/worker.log";
    const DB: &str = "/var/log/api/db.log";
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

    // app.log and worker.log of prod-2, each added by its path: rows app 1, 2, 3, then worker 4.
    open_on(&mut app, "prod-2");
    until(&mut app, "default logs ticked", |a| has(a, "app.log, worker.log"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "4 lines") && has(a, "Live · prod-2"));
    // db.log comes later: in the folder from the start, the Default Logs would tick it too.
    fake.put(DB, &line(30, "INFO"));
    // Bookmark 1 on app's first line, Bookmark 2 on worker's line.
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);
    app.press("id:gutter-1").unwrap();
    app.press_key("b").unwrap();
    app.press("id:gutter-4").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1") && shows(&app, "id:bm-card-2"), "{:?}", texts(&app));

    // ---- Edit… worker.log into db.log: the same row, its File View stays open on the new file.
    app.press("id:space-1-file-1").unwrap();
    until(&mut app, "worker's File View", |a| has(a, "1 lines") && has(a, "api line 3"));
    pick(&mut app, "id:space-1-file-1", "Edit…");
    until(&mut app, "the dialog", |a| shows(a, "id:live-edit"));
    assert_eq!(app.screen().input_text("id:live-edit-path"), Ok(Some(WORKER)));
    assert!(shows(&app, "id:live-edit-same"), "nothing changed yet: {:?}", texts(&app));
    app.clear("id:live-edit-path").unwrap();
    app.type_text("id:live-edit-path", DB).unwrap();
    until(&mut app, "db.log listed", |a| has(a, "db.log is there") && shows(a, "id:live-edit-warn"));
    app.press("id:live-edit-save").unwrap();
    until(&mut app, "edited", |a| !shows(a, "id:live-edit") && has(a, "api line 30") && has(a, "1 lines"));
    assert!(!has(&app, "api line 3"), "worker's line went: {:?}", texts(&app));
    assert!(fake.told(WORKER).contains(&SourceCommand::Close), "worker.log is no longer followed");
    assert!(shows(&app, "id:space-1-file-1") && has(&app, "db.log") && !has(&app, "worker.log"), "db.log in worker's row: {:?}", texts(&app));
    // The whole space: app's lines and db's, Bookmark 1 still there, worker's Bookmark gone with its line.
    app.press("id:space-1").unwrap();
    until(&mut app, "the whole space", |a| has(a, "4 lines") && has(a, "api line 0") && has(a, "api line 30"));
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1") && !shows(&app, "id:bm-card-2"), "{:?}", texts(&app));

    // ---- Edit… app.log's Starting Time: the same file read again; its Bookmark stays.
    pick(&mut app, "id:space-1-file-0", "Edit…");
    until(&mut app, "the dialog", |a| shows(a, "id:live-edit"));
    app.press("id:live-edit-1h").unwrap();
    until(&mut app, "read again", |a| shows(a, "id:live-edit-note") && !shows(a, "id:live-edit-warn"));
    app.press("id:live-edit-save").unwrap();
    until(&mut app, "saved", |a| !shows(a, "id:live-edit"));
    assert_eq!(fake.starts.lock().unwrap().last(), Some(&(APP.to_string(), Some("1h".to_string()))), "read from its new Starting Time");
    until(&mut app, "lines back", |a| has(a, "4 lines") && has(a, "api line 0"));
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1"), "a new Starting Time keeps the Bookmark: {:?}", texts(&app));

    // ---- A Live Glob on prod-3, edited to a narrower one: a preview first, then the file that stops matching goes.
    const G: &str = "/var/log/glob/";
    fake.put(&format!("{G}app-1.log"), &line(60, "INFO"));
    fake.put(&format!("{G}app-2.log"), &line(61, "INFO"));
    fake.put(&format!("{G}worker.log"), &line(62, "WARN"));
    open_on(&mut app, "prod-3:/var/log/glob/*.log");
    until(&mut app, "glob typed", |a| has(a, "*.log — 3 files now"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "glob space", |a| has(a, "api line 60") && has(a, "api line 61") && has(a, "api line 62") && has(a, "Live · prod-3"));
    let id = (0..64).rev().find(|n| shows(&app, &format!("id:tab-{n}"))).unwrap();
    let row = format!("id:space-{id}");
    app.right_click(&row).unwrap();
    settle(&mut app, 100);
    let items = menu(&app);
    assert!(items.iter().any(|x| x == "Edit glob…") && items.iter().any(|x| x == "Stop watching"), "{items:?}");
    app.close_menu().unwrap();
    pick(&mut app, &row, "Edit glob…");
    until(&mut app, "the glob dialog", |a| shows(a, "id:live-edit"));
    assert_eq!(app.screen().input_text("id:live-edit-folder"), Ok(Some(G)));
    assert_eq!(app.screen().input_text("id:live-edit-pattern"), Ok(Some("*.log")));
    let app_1_told = fake.told(&format!("{G}app-1.log")).len();
    app.clear("id:live-edit-pattern").unwrap();
    app.type_text("id:live-edit-pattern", "app-*.log").unwrap();
    until(&mut app, "the preview", |a| has(a, "+0 files · −1 file · 2 kept"));
    app.press("id:live-edit-save").unwrap();
    until(&mut app, "glob edited", |a| !shows(a, "id:live-edit") && !has(a, "api line 62") && has(a, "api line 60") && has(a, "api line 61"));
    assert!(fake.told(&format!("{G}worker.log")).contains(&SourceCommand::Close), "worker.log is removed");
    assert_eq!(fake.told(&format!("{G}app-1.log")).len(), app_1_told, "app-1.log goes on untouched");

    // ---- Stop watching: a new matching file is not added; Resume watching adds it at once.
    pick(&mut app, &row, "Stop watching");
    fake.put(&format!("{G}app-3.log"), &line(63, "INFO"));
    settle(&mut app, 2500);
    assert!(!has(&app, "api line 63"), "stopped: {:?}", texts(&app));
    assert!(has(&app, "api line 60"), "its files keep reading");
    pick(&mut app, &row, "Resume watching");
    until(&mut app, "resumed", |a| has(a, "api line 63"));

    // ---- Stopped, it stays so when its Log Space opens again, and follows only the files it had.
    pick(&mut app, &row, "Stop watching");
    app.press(&format!("id:close-tab-{id}")).unwrap();
    until(&mut app, "closed", |a| !shows(a, &format!("id:tab-{id}")));
    // app-4.log comes while it is closed: it matches, but the glob is stopped.
    fake.put(&format!("{G}app-4.log"), &line(64, "INFO"));
    app.right_click(&row).unwrap();
    settle(&mut app, 100);
    let items = menu(&app);
    assert!(items.iter().any(|x| x == "Resume watching") && !items.iter().any(|x| x.starts_with("Edit")), "{items:?}");
    app.close_menu().unwrap();
    app.press(&row).unwrap();
    until(&mut app, "open again", |a| shows(a, &format!("id:tab-{id}")) && has(a, "api line 60") && has(a, "api line 61") && has(a, "api line 63"));
    fake.put(&format!("{G}app-5.log"), &line(65, "INFO"));
    settle(&mut app, 2500);
    assert!(!has(&app, "api line 64"), "opened again, a stopped glob reads only the files it had: {:?}", texts(&app));
    assert!(!has(&app, "api line 65"), "still stopped: {:?}", texts(&app));
    app.right_click(&row).unwrap();
    settle(&mut app, 100);
    assert!(menu(&app).iter().any(|x| x == "Resume watching"), "{:?}", menu(&app));
    app.close_menu().unwrap();
    // Resumed, the files that came meanwhile join at once.
    pick(&mut app, &row, "Resume watching");
    until(&mut app, "resumed after opening again", |a| has(a, "api line 64") && has(a, "api line 65"));

    let _ = std::fs::remove_dir_all(&root);
}
