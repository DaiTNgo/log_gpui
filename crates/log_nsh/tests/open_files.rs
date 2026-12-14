//! Open Files… (headless, `nsh-testing`): the ⌘O picker lists a folder on this
//! machine, ticked files open as one Static Log Space merged by timestamp, a
//! glob opens every match, Recent opens a set again, and files can go into an
//! open space. Closing a tab keeps its Log Space in the sidebar; a click there
//! opens it again with the same files. Its own test binary: no file comes from the command line.
//! Needs the `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::PathBuf;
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

#[test]
fn opens_ticked_files_as_one_space_then_a_glob_then_recent() {
    let root = std::env::temp_dir().join(format!("log_nsh_open_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir: PathBuf = root.join("payments");
    std::fs::create_dir_all(dir.join("old")).unwrap();
    std::fs::write(dir.join("app.log"), "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n").unwrap();
    std::fs::write(dir.join("gateway.log"), "2026-12-08 10:00:03.000 WARN gw two\n").unwrap();
    std::fs::write(dir.join("notes.txt"), "not a log\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);
    assert!(has(&app, "No Log Space"), "{:?}", texts(&app));
    // Nothing open: the status bar has only the docks, the title names no space.
    for id in ["id:errors", "id:warnings", "id:info", "id:log-format", "id:bottom-view", "id:dock-right", "id:space", "id:hide-right-dock"] {
        assert!(app.press(id).is_err(), "{id} on the start page: {:?}", texts(&app));
    }
    assert!(!has(&app, "static") && !has(&app, "Auto-detect") && !has(&app, "0 lines"), "{:?}", texts(&app));

    // Open Files… shows the picker; its start lists this Mac.
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Browse this Mac…"), "start: {:?}", texts(&app));

    // Type the folder: its folders first, then its files, to tick.
    let folder = format!("{}/", dir.display());
    app.type_text("id:pk-input", &folder).unwrap();
    settle(&mut app, 200);
    let all = texts(&app);
    println!("LIST {all:?}");
    assert!(all.iter().any(|t| t == "old/") && all.iter().any(|t| t == "app.log") && all.iter().any(|t| t == "notes.txt"), "{all:?}");
    app.press("id:pk-file-app.log").unwrap();
    app.press("id:pk-file-gateway.log").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "2 ticked") && has(&app, "2 files") && has(&app, "a new Static Log Space"), "{:?}", texts(&app));
    app.press("id:pk-open").unwrap();
    settle(&mut app, 1500);

    // One Static Log Space named after the folder, merged by timestamp, with SOURCE.
    let all = texts(&app);
    println!("SPACE {all:?}");
    assert!(!all.iter().any(|t| t == "Browse this Mac…"), "picker closed: {all:?}");
    assert!(all.iter().any(|t| t == "payments") && all.iter().any(|t| t == "gateway.log"), "tree: {all:?}");
    assert!(all.iter().any(|t| t == "SOURCE"), "SOURCE column: {all:?}");
    assert!(all.iter().any(|t| t == "Static · 2 files") && all.iter().any(|t| t == "3 lines"), "{all:?}");
    let joined = all.join("|");
    let (one, two, three) = (joined.find("api one").unwrap(), joined.find("gw two").unwrap(), joined.find("api three").unwrap());
    assert!(one < two && two < three, "merged by time: {joined}");

    // A glob of the same files opens "payments" again; "Make a new one"
    // makes a second space ("payments 2"); a tab each.
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &format!("{}/*.log", dir.display())).unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "all 2 matching files"), "{:?}", texts(&app));
    app.submit("id:pk-input").unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "Opened the existing Log Space payments") && has(&app, "Make a new one"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:space-2") && !shows(&app, "id:tab-2"), "no second space: {:?}", texts(&app));
    app.press("id:toast-action").unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "payments 2"), "second space: {:?}", texts(&app));
    app.press("id:tab-1").unwrap();
    settle(&mut app, 200);
    app.press("id:close-tab-2").unwrap();
    settle(&mut app, 200);
    // The tab closed; the Log Space stays in the sidebar.
    assert!(!shows(&app, "id:tab-2") && shows(&app, "id:tab-1"), "tab closed: {:?}", texts(&app));
    assert!(shows(&app, "id:space-2") && has(&app, "payments 2"), "still in the sidebar: {:?}", texts(&app));
    // A click on it in the sidebar opens it again in a tab, with the same files.
    app.press("id:space-2").unwrap();
    settle(&mut app, 1500);
    let all = texts(&app);
    assert!(shows(&app, "id:tab-2") && all.iter().any(|t| t == "Static · 2 files") && all.iter().any(|t| t == "3 lines"), "opened again: {all:?}");
    app.press("id:close-tab-2").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:tab-2") && shows(&app, "id:space-2"), "{:?}", texts(&app));

    // Recent opens the set again; the backdrop closes the picker.
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Recent — one click opens it again"), "{:?}", texts(&app));
    app.press_at("id:picker-backdrop", point(Points(10.0), Points(10.0))).unwrap(); // a corner: the dialog covers the middle
    settle(&mut app, 200);
    assert!(!has(&app, "Browse this Mac…"), "backdrop closes: {:?}", texts(&app));

    // Into an open space: a third file joins "payments".
    std::fs::write(dir.join("worker.log"), "2026-12-08 10:00:04.000 INFO wk mid\n").unwrap();
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &format!("{}/worker.log", dir.display())).unwrap();
    settle(&mut app, 200);
    app.press("id:pk-into").unwrap();
    app.press("id:pk-into-1").unwrap();
    settle(&mut app, 200);
    app.press("id:pk-open").unwrap();
    settle(&mut app, 1500);
    let all = texts(&app);
    assert!(all.iter().any(|t| t == "Static · 3 files") && all.iter().any(|t| t == "4 lines"), "into payments: {all:?}");
    assert!(!shows(&app, "id:space-3"), "no new space: {all:?}");

    let _ = std::fs::remove_dir_all(&root);
}
