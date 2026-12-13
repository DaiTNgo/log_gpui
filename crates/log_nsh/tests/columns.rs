//! Columns (headless, `nsh-testing`): one switch per column for the Main
//! View and the Bottom View both; TIMESTAMP and MESSAGE always show; hiding
//! a column changes no Filter or Highlight Rule; "+N hidden" at the end of
//! both Column Headers opens Columns; a right click on a Column Header hides
//! its column, with an Undo; a Detected Field switched on shows in both
//! views; each Log Space keeps its columns, across a restart too. Its own
//! test binary (one test: `LOG_NSH_CONFIG_DIR` is the process's). Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

const LOG: &str = "\
2026-12-08 10:00:01.000 INFO api payment started
2026-12-08 10:00:02.000 ERROR db payment timeout
2026-12-08 10:00:03.000 WARN db payment slow
2026-12-08 10:00:04.000 ERROR api payment refused
";

const JSON: &str = r#"{"time":"2026-12-08T10:00:01.000Z","level":"INFO","logger":"api","msg":"order placed","region":"eu"}
{"time":"2026-12-08T10:00:02.000Z","level":"ERROR","logger":"api","msg":"order failed","region":"us","user":"bo"}
"#;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn count(app: &Headless, t: &str) -> usize {
    texts(app).iter().filter(|x| *x == t).count()
}

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits until `ok` holds (lines are read, and the Filter worked out, off the UI thread).
fn wait_until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if ok(app) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{what}: {:?}", texts(app));
}

/// The rows the Focus Tab lists, by line number.
fn listed(app: &Headless) -> Vec<usize> {
    (1..=4).filter(|n| shows(app, &format!("fp-row-{n}"))).collect()
}

/// The texts that are only a number, sorted.
fn numbers(app: &Headless) -> Vec<String> {
    let mut v: Vec<String> = texts(app).into_iter().filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == ' ')).collect();
    v.sort();
    v
}

fn y(app: &Headless, sel: &str) -> f32 {
    app.screen().layout(sel).unwrap().unwrap_or_else(|| panic!("{sel} not shown")).bounds.origin.y.0
}

fn background(app: &Headless, row: usize) -> Option<u32> {
    app.screen().view_style(&format!("id:row-{row}")).unwrap().and_then(|s| s.background_color)
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).collect()
}

/// A column shows in both views: its header in the Main View's and the Bottom View's Column Header.
fn in_both(app: &Headless, key: &str) -> (bool, bool) {
    (shows(app, &format!("columns-head-{key}")), shows(app, &format!("fp-columns-head-{key}")))
}

fn start() -> Headless {
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    app
}

#[test]
fn one_switch_per_column_for_both_views_kept_per_log_space() {
    let root = std::env::temp_dir().join(format!("log_nsh_columns_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("pay.log");
    let json = root.join("orders.log");
    std::fs::write(&path, LOG).unwrap();
    std::fs::write(&json, JSON).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut app = start();
    wait_until(&mut app, "read", |a| has(a, "4 lines"));

    // The Bottom View lists the lines of a Search.
    app.press_key("mod+j").unwrap();
    app.type_text("id:search", "payment").unwrap();
    wait_until(&mut app, "Search lists", |a| listed(a) == vec![1, 2, 3, 4]);
    assert_eq!(in_both(&app, "level"), (true, true));
    assert_eq!(in_both(&app, "module"), (true, true));
    assert!(!shows(&app, "columns-hidden") && !shows(&app, "fp-columns-hidden"), "nothing hidden: {:?}", texts(&app));

    // Columns: TIMESTAMP and MESSAGE listed, with a note and no switch.
    app.press("id:panel-columns").unwrap();
    wait_until(&mut app, "Columns", |a| shows(a, "col-message"));
    // No count in Columns: its head says nothing next to its name.
    assert!(!texts(&app).iter().any(|t| t.ends_with(" shown") && t != "always shown"), "{:?}", texts(&app));
    // No column is pinned: TIMESTAMP is "always shown" like MESSAGE.
    assert!(shows(&app, "col-time") && !has(&app, "pinned") && texts(&app).iter().filter(|t| *t == "always shown").count() == 2, "{:?}", texts(&app));
    assert!(shows(&app, "col-level") && shows(&app, "col-module"));
    assert!(app.press("id:col-message").is_err() && app.press("id:col-time").is_err(), "no switch for TIMESTAMP or MESSAGE");

    // Filter LEVEL = ERROR, and a Highlight Rule on LEVEL: the same lines, painted the same, with LEVEL and MODULE hidden.
    app.press("id:panel-filter").unwrap();
    wait_until(&mut app, "Filter panel", |a| shows(a, "fcol-level"));
    app.press("id:fcol-level").unwrap();
    wait_until(&mut app, "LEVEL values", |a| shows(a, "fval-level-error"));
    app.press("id:fval-level-error").unwrap();
    wait_until(&mut app, "Filter", |a| listed(a) == vec![2, 4]);
    app.press("id:panel-highlights").unwrap();
    app.press("id:hl-new").unwrap();
    app.type_text("id:hl-new-input", "LEVEL = WARN").unwrap();
    app.press("id:hl-add").unwrap();
    wait_until(&mut app, "painted", |a| background(a, 2).is_some_and(|c| c != 0xFFFFFFFF));
    let painted: Vec<_> = (0..4).map(|r| background(&app, r)).collect();

    app.press("id:panel-columns").unwrap();
    wait_until(&mut app, "Columns", |a| shows(a, "col-level"));
    app.press("id:col-level").unwrap();
    wait_until(&mut app, "LEVEL hidden", |a| in_both(a, "level") == (false, false));
    assert_eq!(count(&app, "+1 hidden"), 2, "in both Column Headers: {:?}", texts(&app));
    assert!(!texts(&app).iter().any(|t| t.ends_with(" shown") && t != "always shown"), "{:?}", texts(&app));
    app.press("id:col-module").unwrap();
    wait_until(&mut app, "MODULE hidden", |a| in_both(a, "module") == (false, false));
    assert_eq!(count(&app, "+2 hidden"), 2, "{:?}", texts(&app));
    settle(&mut app, 300);
    assert_eq!(listed(&app), vec![2, 4], "the Filter keeps its lines");
    assert_eq!((0..4).map(|r| background(&app, r)).collect::<Vec<_>>(), painted, "the Highlight Rule paints the same rows");
    // Every switchable column off: TIMESTAMP and MESSAGE still show in both views.
    assert_eq!(in_both(&app, "time"), (true, true));
    assert_eq!(in_both(&app, "message"), (true, true));
    // Back on: in both views again.
    app.press("id:col-module").unwrap();
    wait_until(&mut app, "MODULE back", |a| in_both(a, "module") == (true, true));
    assert_eq!(count(&app, "+1 hidden"), 2, "{:?}", texts(&app));

    // "+1 hidden" opens Columns, the right dock hidden or on another panel.
    app.press("id:hide-right-dock").unwrap();
    wait_until(&mut app, "dock hidden", |a| !shows(a, "right-dock"));
    app.press("id:columns-hidden").unwrap();
    wait_until(&mut app, "Columns from +1 hidden", |a| shows(a, "col-level"));
    app.press("id:panel-filter").unwrap();
    wait_until(&mut app, "Filter panel", |a| !shows(a, "col-level"));
    app.press("id:fp-columns-hidden").unwrap();
    wait_until(&mut app, "Columns from the Bottom View's", |a| shows(a, "col-level"));

    // A right click on a Column Header: Hide column, then ⌘Z brings it back.
    app.right_click("id:fp-columns-head-module").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Hide column", "Columns…"]);
    app.choose_menu_item("Hide column").unwrap();
    wait_until(&mut app, "hidden from the header", |a| in_both(a, "module") == (false, false));
    assert_eq!(count(&app, "+2 hidden"), 2, "{:?}", texts(&app));
    app.press_key("mod+z").unwrap();
    wait_until(&mut app, "Undo", |a| in_both(a, "module") == (true, true));
    assert_eq!(count(&app, "+1 hidden"), 2, "{:?}", texts(&app));
    // MESSAGE and TIMESTAMP: only Columns….
    app.right_click("id:columns-head-message").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Columns…"]);
    app.choose_menu_item("Columns…").unwrap();
    app.right_click("id:columns-head-time").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Columns…"]);
    app.choose_menu_item("Columns…").unwrap();
    settle(&mut app, 300);

    // A new Log Space: LEVEL and MODULE show, nothing hidden; a Detected Field switched on shows in both views.
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &json.display().to_string()).unwrap();
    settle(&mut app, 200);
    app.submit("id:pk-input").unwrap();
    wait_until(&mut app, "JSON read", |a| has(a, "2 lines"));
    println!("JSON {:?}", texts(&app));
    assert_eq!(in_both(&app, "level").0, true, "{:?}", texts(&app));
    assert!(shows(&app, "columns-head-module") && !shows(&app, "columns-hidden"), "{:?}", texts(&app));
    app.press("id:panel-columns").unwrap();
    wait_until(&mut app, "Detected", |a| shows(a, "col-det-region") && shows(a, "col-det-user"));
    // A Detected Field is its name and a switch, no line count; the one more lines hold on top.
    let with_columns = numbers(&app);
    app.press("id:panel-highlights").unwrap();
    settle(&mut app, 100);
    assert_eq!(numbers(&app), with_columns, "no count by a Detected Field: {:?}", texts(&app));
    app.press("id:panel-columns").unwrap();
    wait_until(&mut app, "Detected", |a| shows(a, "col-det-region"));
    assert!(y(&app, "id:col-det-region") < y(&app, "id:col-det-user"), "region (2 lines) above user (1)");
    assert!(!shows(&app, "columns-head-region"), "Detected Fields start off");
    app.type_text("id:search", "order").unwrap();
    wait_until(&mut app, "Search lists", |a| shows(a, "fp-row-1"));
    app.press("id:col-det-region").unwrap();
    wait_until(&mut app, "region in both views", |a| in_both(a, "region") == (true, true));
    assert!(has(&app, "eu") && has(&app, "us"), "{:?}", texts(&app));
    assert!(!shows(&app, "columns-hidden"), "a Detected Field is not a hidden column");
    // As wide in both views: its values ("eu", "us") are shorter than its
    // header ("region" and "detected"), so the header sets the width.
    let width = |id: &str| app.screen().layout(&format!("id:{id}")).unwrap().unwrap().bounds.size.width.0;
    // Padding 2 × 8, six 11 pt caps of 7.2, the 4 pt gap, "detected" (8 × 0.55 em at 10.5 pt).
    let header = (16.0 + 6.0 * 7.2 + 4.0 + 8.0 * 0.55 * 10.5_f32).ceil();
    assert!((width("columns-head-region") - header).abs() < 1.0 && (width("fp-columns-head-region") - header).abs() < 1.0, "region {} / {}", width("columns-head-region"), width("fp-columns-head-region"));

    // Back to the first Log Space: LEVEL still hidden there.
    app.press("id:tab-1").unwrap();
    wait_until(&mut app, "first Log Space", |a| has(a, "4 lines"));
    assert!(!shows(&app, "columns-head-level") && shows(&app, "columns-head-module"), "{:?}", texts(&app));
    assert!(has(&app, "+1 hidden"), "{:?}", texts(&app));
    // Written within half a second of the last change.
    settle(&mut app, 900);
    drop(app);

    // Restart: each Log Space has its columns back.
    log_nsh::set_open_path(None);
    let mut app = start();
    wait_until(&mut app, "first Log Space back", |a| has(a, "4 lines"));
    assert!(!shows(&app, "columns-head-level") && shows(&app, "columns-head-module"), "{:?}", texts(&app));
    assert!(has(&app, "+1 hidden"), "{:?}", texts(&app));
    app.press("id:tab-2").unwrap();
    wait_until(&mut app, "second Log Space", |a| has(a, "2 lines"));
    wait_until(&mut app, "region kept", |a| shows(a, "columns-head-region"));
    assert!(shows(&app, "columns-head-level") && !has(&app, "+1 hidden"), "{:?}", texts(&app));
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
