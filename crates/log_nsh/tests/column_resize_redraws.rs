//! What a column's resize draws again (headless, `nsh-testing`; openspec
//! `column-resize`, "Cập nhật mượt khi có rất nhiều dòng"): while a Column
//! Resize Handle is dragged no row is built (only a guide line moves), and
//! Esc builds none either; letting go builds the rows that are on screen,
//! once each, in the Main View and in the Bottom View, and no row of the
//! rest of the file; a double click on the handle (Auto-fit) the same; and
//! none of them reads a line again (`log_nsh::probe`). Its own test binary
//! (one test: `LOG_NSH_CONFIG_DIR` is the process's).

use nsh_core::element::Root;
use nsh_core::geometry::{Point, Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::{DragOptions, Headless};
use std::collections::BTreeSet;
use std::time::Duration;

/// Lines in the file: more than any view mounts.
const LINES: usize = 300;

const FORMATS: &str = r#"{"formats":[
{"id":"fmt-redraw","name":"redraw","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{NOTSPACE:module} %{GREEDY:message}","globs":["redraw*.log"]}
]}"#;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn wait_until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..80 {
        if ok(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("{what}: {:?}", texts(app));
}

fn set(v: &[usize]) -> BTreeSet<usize> {
    v.iter().copied().collect()
}

fn width(app: &Headless, id: &str) -> f32 {
    app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds.size.width.0
}

/// The rows of the Main View that are mounted (`row-N`, N from 0).
fn main_mounted(app: &Headless) -> BTreeSet<usize> {
    (0..LINES).filter(|i| shows(app, &format!("row-{i}"))).collect()
}

/// The rows of the Bottom View that are mounted (`fp-row-N` is the line N, 1-based: the row N - 1).
fn pane_mounted(app: &Headless) -> BTreeSet<usize> {
    (1..=LINES).filter(|n| shows(app, &format!("fp-row-{n}"))).map(|n| n - 1).collect()
}

fn pointer(dx: f32) -> Point<Points> {
    Point { x: Points(dx), y: Points(0.0) }
}

fn hold(app: &mut Headless, id: &str, dx: f32) {
    app.drag_and_hold(&format!("id:{id}"), pointer(dx), DragOptions::default()).unwrap();
    settle(app, 300);
}

fn release(app: &mut Headless) {
    app.drop_held().unwrap();
    settle(app, 500);
}

/// A row built once at most, nothing read: what the probe counted since the last `take`.
fn built_once(c: &log_nsh::probe::Counts, what: &str) {
    assert_eq!(c.main_rows.len(), set(&c.main_rows).len(), "{what}: a Main View row built twice: {:?}", c.main_rows);
    assert_eq!(c.focus_rows.len(), set(&c.focus_rows).len(), "{what}: a Bottom View row built twice: {:?}", c.focus_rows);
    assert_eq!(c.parsed, 0, "{what}: lines read again");
}

#[test]
fn a_column_resized_draws_the_rows_on_screen_once_and_reads_nothing() {
    let root = std::env::temp_dir().join(format!("log_nsh_column_resize_redraws_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    std::fs::write(root.join("cfg/log_formats.json"), FORMATS).unwrap();
    let path = root.join("redraw1.log");
    // The MODULE of line 0 is long: MODULE is wide enough to be made narrower.
    let log: String = (0..LINES)
        .map(|i| format!("2026-12-08 10:{:02}:{:02}.000 INFO {} line {i}\n", i / 60, i % 60, if i == 0 { "com.example.payments.gateway" } else { "api" }))
        .collect();
    std::fs::write(&path, log).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    wait_until(&mut app, "rows", |a| shows(a, "row-0") && shows(a, "columns-resize-module"));

    // The Bottom View lists every line (Search "line"); it stays at its end, the Main View at its start.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    app.clear("id:search").unwrap();
    app.type_text("id:search", "line").unwrap();
    wait_until(&mut app, "the Bottom View lists", |a| shows(a, &format!("fp-row-{LINES}")) && shows(a, "fp-columns-resize-module"));
    settle(&mut app, 500);
    let main = main_mounted(&app);
    let pane = pane_mounted(&app);
    assert!(main.len() >= 10 && main.len() < LINES / 2, "the Main View mounts some of the rows: {main:?}");
    assert!(pane.len() >= 5 && pane.len() < LINES / 2, "the Bottom View mounts some of the rows: {pane:?}");
    let module0 = width(&app, "columns-head-module");
    assert!(module0 > 150.0, "MODULE is wide: {module0}");
    let init = log_nsh::probe::take();
    // The list mounts more rows than `row-N` shows (a few beyond the screen): the rows built
    // when the file was opened are the window it mounts, and a resize may build those again.
    let window_main = set(&init.main_rows);
    let window_pane = set(&init.focus_rows);
    assert!(window_main.len() < LINES / 2 && window_pane.len() < LINES / 2, "the views mount some of the rows: {window_main:?} / {window_pane:?}");

    // ---- A drag builds no row: only the guide line moves.
    hold(&mut app, "columns-resize-module", -60.0);
    let c = log_nsh::probe::take();
    assert!(c.main_rows.is_empty(), "Main View rows built during the drag: {:?}", c.main_rows);
    assert!(c.focus_rows.is_empty(), "Bottom View rows built during the drag: {:?}", c.focus_rows);
    assert_eq!(c.parsed, 0, "lines read during the drag");
    assert_eq!(main_mounted(&app), main, "the same rows are mounted");

    // ---- Let go: the rows on screen, once each, nothing read, none of the rest of the file.
    release(&mut app);
    assert!((width(&app, "columns-head-module") - (module0 - 60.0)).abs() < 2.0, "MODULE set: {}", width(&app, "columns-head-module"));
    let c = log_nsh::probe::take();
    built_once(&c, "let go in the Main View");
    let main_now: BTreeSet<usize> = main.union(&main_mounted(&app)).chain(&window_main).copied().collect();
    let pane_now: BTreeSet<usize> = pane.union(&pane_mounted(&app)).chain(&window_pane).copied().collect();
    assert!(c.main_rows.len() >= 10 && set(&c.main_rows).is_subset(&main_now), "Main View rows built: {:?} (mounted {main_now:?})", c.main_rows);
    assert!(c.focus_rows.len() >= 5 && set(&c.focus_rows).is_subset(&pane_now), "Bottom View rows built: {:?} (mounted {pane_now:?})", c.focus_rows);

    // ---- Esc during a drag builds no row either.
    hold(&mut app, "columns-resize-module", -30.0);
    app.press_key("escape").unwrap();
    settle(&mut app, 200);
    release(&mut app);
    let c = log_nsh::probe::take();
    assert!(c.main_rows.is_empty() && c.focus_rows.is_empty(), "rows built by a drag cancelled: {:?} / {:?}", c.main_rows, c.focus_rows);
    assert_eq!(c.parsed, 0, "lines read by a drag cancelled");
    assert!((width(&app, "columns-head-module") - (module0 - 60.0)).abs() < 2.0, "MODULE as it was: {}", width(&app, "columns-head-module"));

    // ---- Let go in the Bottom View: the same.
    log_nsh::probe::take();
    hold(&mut app, "fp-columns-resize-module", 40.0);
    let c = log_nsh::probe::take();
    assert!(c.main_rows.is_empty() && c.focus_rows.is_empty(), "rows built during the drag in the Bottom View: {:?} / {:?}", c.main_rows, c.focus_rows);
    release(&mut app);
    let c = log_nsh::probe::take();
    built_once(&c, "let go in the Bottom View");
    let main_now: BTreeSet<usize> = main.union(&main_mounted(&app)).chain(&window_main).copied().collect();
    let pane_now: BTreeSet<usize> = pane.union(&pane_mounted(&app)).chain(&window_pane).copied().collect();
    assert!(c.main_rows.len() >= 10 && set(&c.main_rows).is_subset(&main_now), "Main View rows built: {:?} (mounted {main_now:?})", c.main_rows);
    assert!(c.focus_rows.len() >= 5 && set(&c.focus_rows).is_subset(&pane_now), "Bottom View rows built: {:?} (mounted {pane_now:?})", c.focus_rows);

    // ---- Auto-fit (a double click on the handle): the rows on screen, nothing read.
    log_nsh::probe::take();
    app.press("id:columns-resize-module").unwrap();
    app.press("id:columns-resize-module").unwrap();
    settle(&mut app, 500);
    assert!((width(&app, "columns-head-module") - module0).abs() < 1.0, "MODULE is Auto-fit: {}", width(&app, "columns-head-module"));
    let c = log_nsh::probe::take();
    assert_eq!(c.parsed, 0, "Auto-fit read lines");
    let main_now: BTreeSet<usize> = main.union(&main_mounted(&app)).chain(&window_main).copied().collect();
    let pane_now: BTreeSet<usize> = pane.union(&pane_mounted(&app)).chain(&window_pane).copied().collect();
    assert!(c.main_rows.len() >= 10 && set(&c.main_rows).is_subset(&main_now), "Main View rows built by Auto-fit: {:?} (mounted {main_now:?})", c.main_rows);
    assert!(set(&c.focus_rows).is_subset(&pane_now), "Bottom View rows built by Auto-fit: {:?} (mounted {pane_now:?})", c.focus_rows);
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
