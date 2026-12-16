//! Log Spaces kept across restarts (headless, `nsh-testing`): the sidebar
//! and the tabs come back in order, the tab shown at quit shows again and
//! is read, the others are Dormant (read only when shown); a File View tab
//! comes back as a File View. Search lives for the session only: kept
//! while another tab shows, gone with a closed tab or a restart; the Filter
//! stays. A column width set by hand (Column Resize) comes back with its Log
//! Space, and the others stay Auto-fit. A `spaces.json` that does not read is kept as
//! `spaces.json.bad` and the app starts with no Log Space. Its own test
//! binary (one test: `LOG_NSH_CONFIG_DIR` is the process's).

use nsh_core::element::Root;
use nsh_core::geometry::{Point, Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::{DragOptions, Headless};
use std::path::Path;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn has_part(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.contains(t))
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn wait_for_text(app: &mut Headless, t: &str) {
    for _ in 0..60 {
        if has(app, t) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{t:?} never showed: {:?}", texts(app));
}

fn start() -> Headless {
    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(800)).unwrap();
    app
}

fn open(app: &mut Headless, what: &str) {
    app.press("id:open-files").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.type_text("id:pk-input", what).unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.submit("id:pk-input").unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
}

fn lines(n: usize, word: &str) -> String {
    (0..n).map(|i| format!("2026-12-08 10:00:{:02}.000 INFO {word} line {i}\n", i + 1)).collect()
}

fn saved(cfg: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(cfg.join("spaces.json")).unwrap()).unwrap()
}

#[test]
fn log_spaces_and_tabs_come_back_after_a_restart() {
    let root = std::env::temp_dir().join(format!("log_nsh_persist_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("pay")).unwrap();
    let cfg = root.join("cfg");
    std::fs::write(root.join("pay/api.log"), lines(3, "api")).unwrap();
    std::fs::write(root.join("pay/db.log"), lines(2, "db")).unwrap();
    std::fs::write(root.join("jobs.log"), lines(6, "jobs")).unwrap();
    std::fs::write(root.join("worker.log"), lines(4, "worker")).unwrap();
    std::fs::write(root.join("auth.log"), lines(3, "auth")).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };

    let mut app = start();
    // No Log Space yet: nothing is written.
    app.wait(Duration::from_millis(700)).unwrap();
    assert!(!cfg.join("spaces.json").exists());

    // "pay" (two files) and its File View of db.log in a tab of its own; "jobs"; "worker",
    // whose tab is closed; "auth", shown, with a Search.
    open(&mut app, &root.join("pay/*.log").display().to_string());
    wait_for_text(&mut app, "5 lines");
    app.press("id:space-1-file-1").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let file_view = texts(&app);
    open(&mut app, &root.join("jobs.log").display().to_string());
    wait_for_text(&mut app, "6 lines");
    open(&mut app, &root.join("worker.log").display().to_string());
    wait_for_text(&mut app, "4 lines");
    open(&mut app, &root.join("auth.log").display().to_string());
    wait_for_text(&mut app, "3 lines");
    app.press("id:close-tab-3").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.type_text("id:search", "login").unwrap();
    // A Filter on "auth" (LEVEL = INFO): kept over a restart, unlike Search.
    app.press("id:fcol-level").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.press("id:fval-level-info").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    // To "jobs" and back: "auth" keeps its Search in the session; "jobs" has none.
    app.press("id:tab-2").unwrap();
    wait_for_text(&mut app, "6 lines");
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("")), "{:?}", texts(&app));
    app.press("id:tab-4").unwrap();
    wait_for_text(&mut app, "3 lines");
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("login")), "{:?}", texts(&app));
    // Its tab closed and opened again from the sidebar: no Search, its Filter still there.
    app.press("id:close-tab-4").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.press("id:space-4").unwrap();
    wait_for_text(&mut app, "3 lines");
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("")), "{:?}", texts(&app));
    app.type_text("id:search", "login").unwrap();
    // Written within half a second of the last change.
    app.wait(Duration::from_millis(900)).unwrap();
    let v = saved(&cfg);
    assert_eq!(v["version"], 2);
    assert_eq!(v["spaces"].as_array().unwrap().len(), 4, "{v}");
    let tabs: Vec<(u64, serde_json::Value)> = v["tabs"].as_array().unwrap().iter().map(|t| (t["space"].as_u64().unwrap(), t["part"].clone())).collect();
    assert_eq!(tabs, vec![(1, serde_json::Value::Null), (1, serde_json::json!(1)), (2, serde_json::Value::Null), (4, serde_json::Value::Null)], "{v}");
    assert_eq!(v["active"], 3);
    assert!(v["spaces"][0].get("loaded").is_none());
    // Search, the Focus Tabs, the Filter and the Time Range are not written (the Filter lives while the app runs).
    let view = v["spaces"][3]["view"].as_object().unwrap();
    assert!(!view.contains_key("query") && !view.contains_key("focus_tabs"), "{v}");
    assert!(!view.contains_key("filter") && !view.contains_key("time_from") && !view.contains_key("time_to"), "the Filter is not written: {v}");
    drop(app);

    // Restart: the same sidebar and tabs; "auth" shows, read, with no Search.
    let mut app = start();
    wait_for_text(&mut app, "3 lines");
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("")), "{:?}", texts(&app));
    assert!(saved(&cfg)["spaces"][3]["view"].get("filter").is_none(), "the Filter did not come back");
    for id in 1..=4 {
        assert!(shows(&app, &format!("id:space-{id}")), "space {id}: {:?}", texts(&app));
    }
    assert!(shows(&app, "id:tab-1") && shows(&app, "id:tab-1-1") && shows(&app, "id:tab-2") && shows(&app, "id:tab-4") && !shows(&app, "id:tab-3"), "{:?}", texts(&app));
    assert_eq!(saved(&cfg)["tabs"].as_array().unwrap().len(), 4);

    // "jobs" was not read at start: lines added now show when its tab opens.
    std::fs::write(root.join("jobs.log"), lines(7, "jobs")).unwrap();
    app.press("id:tab-2").unwrap();
    wait_for_text(&mut app, "7 lines");
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("")), "{:?}", texts(&app));
    // "pay"'s File View of db.log comes back as its own tab.
    app.press("id:tab-1-1").unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    assert_eq!(texts(&app).iter().filter(|t| t.contains("lines")).collect::<Vec<_>>(), file_view.iter().filter(|t| t.contains("lines")).collect::<Vec<_>>(), "{:?}", texts(&app));
    assert!(!has(&app, "5 lines"), "{:?}", texts(&app));
    // A column width set by hand in "auth" (a drag of MODULE's handle, 80 px wider): kept in its own Log Space only.
    app.press("id:tab-4").unwrap();
    wait_for_text(&mut app, "3 lines");
    app.wait(Duration::from_millis(300)).unwrap();
    let width = |app: &Headless, id: &str| app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds.size.width.0;
    let auto = width(&app, "columns-head-module");
    app.drag_and_hold("id:columns-resize-module", Point { x: Points(80.0), y: Points(0.0) }, DragOptions::default()).unwrap();
    app.drop_held().unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let set = width(&app, "columns-head-module");
    assert!((set - auto - 80.0).abs() < 2.0, "MODULE is 80 px wider: {auto} → {set}");
    app.press("id:tab-2").unwrap();
    wait_for_text(&mut app, "7 lines");
    app.wait(Duration::from_millis(300)).unwrap();
    assert!((width(&app, "columns-head-module") - auto).abs() < 2.0, "\"jobs\" keeps Auto-fit: {} against {auto}", width(&app, "columns-head-module"));
    app.press("id:tab-4").unwrap();
    wait_for_text(&mut app, "3 lines");
    // Written within half a second of the last change.
    app.wait(Duration::from_millis(900)).unwrap();
    drop(app);

    // Restart: "auth" shows again with its MODULE as wide as it was set, "jobs" is Auto-fit.
    let mut app = start();
    wait_for_text(&mut app, "3 lines");
    app.wait(Duration::from_millis(500)).unwrap();
    assert!((width(&app, "columns-head-module") - set).abs() < 1.0, "the width of MODULE comes back: {} against {set}", width(&app, "columns-head-module"));
    app.press("id:tab-2").unwrap();
    wait_for_text(&mut app, "7 lines");
    app.wait(Duration::from_millis(300)).unwrap();
    assert!((width(&app, "columns-head-module") - auto).abs() < 2.0, "\"jobs\" is still Auto-fit: {} against {auto}", width(&app, "columns-head-module"));
    app.wait(Duration::from_millis(700)).unwrap();
    drop(app);

    // A spaces.json that does not read: kept aside, no Log Space, said once.
    std::fs::write(cfg.join("spaces.json"), "{not json").unwrap();
    let app = start();
    assert!(has_part(&app, "spaces.json.bad"), "{:?}", texts(&app));
    assert_eq!(std::fs::read_to_string(cfg.join("spaces.json.bad")).unwrap(), "{not json");
    assert!(!shows(&app, "id:space-1") && !shows(&app, "id:tab-1"), "{:?}", texts(&app));
    assert!(shows(&app, "id:spaces-empty"), "{:?}", texts(&app));
    drop(app);

    let _ = std::fs::remove_dir_all(&root);
}
