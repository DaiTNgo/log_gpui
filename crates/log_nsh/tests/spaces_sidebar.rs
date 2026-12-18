//! The first-open screen and the Log Spaces sidebar (headless, `nsh-testing`):
//! the start page while nothing is open, a dropped folder opening as one
//! space, rows of names only, the chevron, the merged view against one file
//! alone, names numbered when taken (and a red field for a taken name typed
//! by hand), and the menu of a right-click on the row (Add files… on a
//! Static space's row, open or closed).
//! Its own test binary: no file comes from the command line.
//!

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

fn on(app: &Headless, sel: &str) -> bool {
    app.screen().matches(sel).unwrap()
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label).filter(|l| !l.is_empty() && !l.starts_with('-')).collect()
}

#[test]
fn start_page_then_spaces_sidebar() {
    let root = std::env::temp_dir().join(format!("log_nsh_sidebar_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir: PathBuf = root.join("payments");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.log"), "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n").unwrap();
    std::fs::write(dir.join("gateway.log"), "2026-12-08 10:00:03.000 WARN gw two\n").unwrap();
    let other = root.join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("app.log"), "2026-12-08 11:00:00.000 INFO other one\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);

    // Nothing open: the start page, and the sidebar says so.
    let all = texts(&app);
    for t in ["Open a log to begin", "Drop log files or a folder anywhere in this window", "Open Files…", "Open Folder…", "ON A SERVER", "Quick Connect…", "Add Device…", "Command Palette", "Settings"] {
        assert!(all.iter().any(|x| x == t), "start page has {t}: {all:?}");
    }
    assert!(all.iter().any(|x| x.starts_with("No Log Spaces yet")), "{all:?}");
    assert!(!all.iter().any(|x| x == "TIMESTAMP"), "no log view yet: {all:?}");
    app.press("id:start-open-files").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Browse this Mac…"), "Open Files… shows the picker: {:?}", texts(&app));
    app.press_at("id:picker-backdrop", point(Points(10.0), Points(10.0))).unwrap(); // a corner: the dialog covers the middle
    settle(&mut app, 200);

    // A folder dropped on the window opens every file in it as one space.
    app.drop_files("id:start-page", vec![format!("file://{}", dir.display())]).unwrap();
    settle(&mut app, 1500);
    let all = texts(&app);
    assert!(!all.iter().any(|x| x == "Open a log to begin"), "start page gone: {all:?}");
    assert!(all.iter().any(|x| x == "payments") && all.iter().any(|x| x == "app.log") && all.iter().any(|x| x == "gateway.log"), "{all:?}");
    assert!(!all.iter().any(|x| x == "2 files"), "rows have no counts: {all:?}");
    assert_eq!(all.iter().filter(|x| *x == "This Mac").count(), 2, "each file says its Device: {all:?}");
    assert!(all.iter().any(|x| x == "SOURCE") && all.iter().any(|x| x == "3 lines"), "merged view: {all:?}");

    // A file alone: no SOURCE, only its lines; the space's row shows them merged again.
    app.press("id:space-1-file-1").unwrap();
    settle(&mut app, 800);
    let all = texts(&app);
    assert!(all.iter().any(|x| x == "1 lines" || x == "1 line"), "gateway.log alone: {all:?}");
    assert!(!all.iter().any(|x| x == "SOURCE"), "one file, no SOURCE: {all:?}");
    assert!(!all.join("|").contains("api one"), "{all:?}");
    app.press("id:space-1").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "3 lines") && has(&app, "SOURCE"), "merged again: {:?}", texts(&app));

    // Nothing in a row moves on hover: the ⋯ comes into room kept for it (ticket 16, row 1).
    let bounds = |a: &Headless, sel: &str| a.screen().layout(sel).unwrap().unwrap_or_else(|| panic!("{sel} not on screen")).bounds;
    for (row, more) in [("id:space-1", "id:row-more-1-space"), ("id:space-1-file-0", "id:row-more-1-0")] {
        let before = bounds(&app, row);
        assert!(!on(&app, more), "no ⋯ before hover");
        app.hover(row).unwrap();
        settle(&mut app, 100);
        assert!(on(&app, more), "⋯ on hover: {:?}", texts(&app));
        assert_eq!(bounds(&app, row), before, "{row} keeps its box on hover");
    }

    // Only the chevron collapses and expands.
    app.press("id:chevron-1").unwrap();
    settle(&mut app, 200);
    let all = texts(&app);
    assert!(!on(&app, "id:space-1-file-1"), "collapsed: {all:?}");
    assert!(all.iter().any(|x| x == "3 lines"), "the chevron does not change the view: {all:?}");
    app.press("id:space-1").unwrap();
    settle(&mut app, 200);
    assert!(!on(&app, "id:space-1-file-1"), "a click on the row does not expand: {:?}", texts(&app));
    app.press("id:chevron-1").unwrap();
    settle(&mut app, 200);
    assert!(on(&app, "id:space-1-file-1"), "expanded: {:?}", texts(&app));

    // The picker suggests names, numbered when taken: the folder again is "payments 2".
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("{}/*.log", dir.display())).unwrap();
    settle(&mut app, 300);
    // The names are in Options (⌘.).
    app.press_key("mod+.").unwrap();
    settle(&mut app, 200);
    assert_eq!(app.screen().input_text("id:pk-space-name"), Ok(Some("payments 2")));
    assert!(has(&app, "payments is taken, so it got a number"), "{:?}", texts(&app));
    assert_eq!(app.screen().input_text("id:pk-name-0"), Ok(Some("app.log")));

    // A name typed by hand that is taken: red note, Open is off.
    app.clear("id:pk-space-name").unwrap();
    app.type_text("id:pk-space-name", "payments").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "A Log Space named payments already exists"), "{:?}", texts(&app));
    app.press("id:pk-open").unwrap();
    settle(&mut app, 500);
    assert!(has(&app, "Browse this Mac…") || app.screen().input_text("id:pk-input").is_ok(), "Open did nothing: {:?}", texts(&app));
    assert_eq!(app.screen().input_text("id:pk-space-name"), Ok(Some("payments")), "picker still open");
    // Two files called the same: both taken.
    app.clear("id:pk-space-name").unwrap();
    app.type_text("id:pk-space-name", "pay copy").unwrap();
    app.clear("id:pk-name-1").unwrap();
    app.type_text("id:pk-name-1", "app.log").unwrap();
    settle(&mut app, 200);
    assert_eq!(texts(&app).iter().filter(|x| *x == "taken").count(), 2, "{:?}", texts(&app));
    app.clear("id:pk-name-1").unwrap();
    app.type_text("id:pk-name-1", "gw.log").unwrap();
    settle(&mut app, 200);
    app.press("id:pk-open").unwrap();
    settle(&mut app, 1500);
    // The same files as "payments": that one opens; "Make a new one" keeps the names typed.
    assert!(has(&app, "Opened the existing Log Space payments"), "{:?}", texts(&app));
    app.press("id:toast-action").unwrap();
    settle(&mut app, 1500);
    let all = texts(&app);
    assert!(all.iter().any(|x| x == "pay copy") && all.iter().any(|x| x == "gw.log"), "opened with the typed names: {all:?}");

    // Into payments, the other app.log becomes "app 2.log".
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("{}/app.log", other.display())).unwrap();
    app.press_key("mod+.").unwrap();
    settle(&mut app, 200);
    app.press("id:pk-into").unwrap();
    app.press("id:pk-into-1").unwrap();
    settle(&mut app, 200);
    assert_eq!(app.screen().input_text("id:pk-name-0"), Ok(Some("app 2.log")));
    assert!(has(&app, "app.log is taken"), "{:?}", texts(&app));
    app.press("id:pk-open").unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "app 2.log"), "{:?}", texts(&app));

    // A right-click on the row of the space shown.
    app.press("id:space-1").unwrap();
    settle(&mut app, 300);
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    // Log Format: the Log Space's own (ADR-0022), picked from its submenu.
    assert_eq!(menu(&app), vec!["Add files…", "Log Format > Auto-detect", "Log Format > Spring Boot", "Log Format > logcat", "Log Format > logcat (time)", "Log Format > logcat (brief)", "Log Format > logcat (process)", "Log Format > logcat (tag)", "Log Format > logcat (thread)", "Log Format > logcat (long)", "Log Format > logcat (Android Studio)", "Log Format > syslog", "Log Format > nginx access", "Log Format > JSON lines", "Log Format > Browser Console", "Log Format > OTLP JSON Lines", "Rename…", "Remove Log Space"], "a space of several files");
    // Rename…: the new name shows in the sidebar.
    app.choose_menu_item("Rename…").unwrap();
    settle(&mut app, 200);
    assert_eq!(app.screen().input_text("id:space-ask-input"), Ok(Some("payments")), "{:?}", texts(&app));
    app.clear("id:space-ask-input").unwrap();
    app.type_text("id:space-ask-input", "payments-eu").unwrap();
    app.press("id:space-ask-go").unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "payments-eu") && !on(&app, "id:space-ask"), "{:?}", texts(&app));
    // A file of it: Open in new Log Space, Reveal in Finder, Copy path, Log Format…, Rename…, Remove from Log Space.
    app.press("id:space-1-file-0").unwrap();
    settle(&mut app, 800);
    app.right_click("id:space-1-file-0").unwrap();
    settle(&mut app, 100);
    let items = vec!["Open in new Log Space", "Reveal in Finder", "Copy path", "Log Format > Auto-detect", "Log Format > Spring Boot", "Log Format > logcat", "Log Format > logcat (time)", "Log Format > logcat (brief)", "Log Format > logcat (process)", "Log Format > logcat (tag)", "Log Format > logcat (thread)", "Log Format > logcat (long)", "Log Format > logcat (Android Studio)", "Log Format > syslog", "Log Format > nginx access", "Log Format > JSON lines", "Log Format > Browser Console", "Log Format > OTLP JSON Lines", "Rename…", "Remove from Log Space"];
    assert_eq!(menu(&app), items, "a file of the space shown alone");
    app.choose_menu_item("Open in new Log Space").unwrap();
    settle(&mut app, 1500);
    // A one-file space: one row, no chevron; its menu has no Open in new Log Space.
    let all = texts(&app);
    assert!(on(&app, "id:space-3") && !on(&app, "id:chevron-3") && !on(&app, "id:space-3-file-0"), "one file, one row, no chevron: {all:?}");
    app.right_click("id:space-3").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Add files…", "Reveal in Finder", "Copy path", "Log Format > Auto-detect", "Log Format > Spring Boot", "Log Format > logcat", "Log Format > logcat (time)", "Log Format > logcat (brief)", "Log Format > logcat (process)", "Log Format > logcat (tag)", "Log Format > logcat (thread)", "Log Format > logcat (long)", "Log Format > logcat (Android Studio)", "Log Format > syslog", "Log Format > nginx access", "Log Format > JSON lines", "Log Format > Browser Console", "Log Format > OTLP JSON Lines", "Rename…", "Remove Log Space"]);
    // Remove Log Space asks nothing: it goes, and the note offers Undo.
    app.choose_menu_item("Remove Log Space").unwrap();
    settle(&mut app, 300);
    assert!(!on(&app, "id:space-3") && !on(&app, "id:space-ask"), "removed: {:?}", texts(&app));
    assert!(on(&app, "id:undo"), "{:?}", texts(&app));

    // Add files… on a space's row: Open Files, with that space picked as where the files go.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Add files…").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Browse this Mac…"), "Open Files shows: {:?}", texts(&app));
    assert!(!has(&app, "a new Static Log Space"), "the space is picked, not a new one: {:?}", texts(&app));
    assert!(texts(&app).iter().filter(|x| *x == "payments-eu").count() >= 2, "Open … in payments-eu: {:?}", texts(&app));
    app.press_at("id:picker-backdrop", point(Points(10.0), Points(10.0))).unwrap(); // a corner: the dialog covers the middle
    settle(&mut app, 200);

    // On a space whose tab is closed: the files go into it, and it opens.
    for key in ["1-0", "1-1", "1-2", "1"] {
        if on(&app, &format!("id:close-tab-{key}")) {
            app.press(&format!("id:close-tab-{key}")).unwrap();
            settle(&mut app, 300);
        }
    }
    assert!(!on(&app, "id:tab-1") && on(&app, "id:space-1"), "closed, still in the sidebar: {:?}", texts(&app));
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Add files…", "Rename…", "Remove Log Space"], "a closed Static space");
    app.choose_menu_item("Add files…").unwrap();
    settle(&mut app, 200);
    let extra = root.join("extra.log");
    std::fs::write(&extra, "2026-12-08 12:00:00.000 INFO extra one\n").unwrap();
    app.type_text("id:pk-input", &extra.display().to_string()).unwrap();
    settle(&mut app, 300);
    app.submit("id:pk-input").unwrap();
    settle(&mut app, 1500);
    let all = texts(&app);
    assert!(all.iter().any(|x| x == "extra.log") && on(&app, "id:tab-1"), "added to payments-eu, which opens: {all:?}");
    assert!(all.join("|").contains("extra one"), "{all:?}");
    // A file row of a space of several has no Add files….
    app.right_click("id:space-1-file-0").unwrap();
    settle(&mut app, 100);
    assert!(!menu(&app).iter().any(|x| x == "Add files…"), "{:?}", menu(&app));
    app.close_menu().unwrap();

    // The status bar's line info keeps its box as a line is chosen (ticket 14, row 4).
    let info = bounds(&app, "id:info-slot");
    app.press("id:row-1").unwrap();
    settle(&mut app, 200);
    assert!(texts(&app).iter().any(|x| x.starts_with("2 of ")), "a line chosen: {:?}", texts(&app));
    assert_eq!(bounds(&app, "id:info-slot"), info, "the line info keeps its box");

    let _ = std::fs::remove_dir_all(&root);
}
