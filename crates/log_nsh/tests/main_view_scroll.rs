//! The Main View's scrolling (headless, `nsh-testing`): no column is pinned
//! (the TIMESTAMP header has no "pinned"); each column is as wide as its
//! longest value, so nothing is cut; the header and the rows scroll
//! sideways together, as wide as the widest MESSAGE; the vertical bar over
//! the overview ruler and the horizontal one over the rows' bottom show
//! while the view scrolls, to drag. Its
//! own test binary (one test: `LOG_NSH_CONFIG_DIR` is the process's).

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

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
    for _ in 0..60 {
        if ok(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("{what}: {:?}", texts(app));
}

/// Where view `id` is: its left edge and its width.
fn x_w(app: &Headless, id: &str) -> (f32, f32) {
    let b = app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("no {id}")).bounds;
    (b.origin.x.0, b.size.width.0)
}

#[test]
fn header_and_rows_scroll_sideways_with_bars_to_drag() {
    let root = std::env::temp_dir().join(format!("log_nsh_main_scroll_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("wide.log");
    let mut log = String::new();
    for i in 0..200 {
        let tail = if i == 5 { "x".repeat(3000) } else { String::new() };
        log.push_str(&format!("2026-12-08 10:{:02}:{:02}.000 INFO api line {i} {tail}\n", i / 60, i % 60));
    }
    std::fs::write(&path, log).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    wait_until(&mut app, "read", |a| texts(a).iter().any(|t| t == "200 lines"));

    // No column is pinned.
    assert!(shows(&app, "columns-head-time"));
    assert!(!texts(&app).iter().any(|t| t == "pinned"), "{:?}", texts(&app));

    // The overview ruler starts where the rows do, under the Column Header.
    let top = |id: &str| app.screen().layout(&format!("id:{id}")).unwrap().unwrap().bounds;
    let (head, ruler) = (top("columns"), top("ruler"));
    assert!((ruler.origin.y.0 - (head.origin.y.0 + head.size.height.0)).abs() < 1.0, "ruler at {:?}, header {:?}", ruler, head);

    // Both bars are there, over what they scroll: no band of their own.
    assert!(shows(&app, "vbar") && shows(&app, "hbar"));
    let (_, view_w) = x_w(&app, "hscroll");
    let (_, header_w) = x_w(&app, "columns");
    // Each column as wide as its longest value, so nothing is cut ("…"):
    // TIMESTAMP fits its 23 characters, LEVEL "INFO", and the empty MODULE
    // is as wide as its header; a row's cells as wide as the header's.
    let width = |id: &str| x_w(&app, id).1;
    let fit = |chars: f32| (16.0 + (chars + 1.0) * 7.3_f32).ceil();
    assert!((width("columns-head-time") - fit(23.0)).abs() < 1.0, "TIMESTAMP {}", width("columns-head-time"));
    assert!((width("columns-head-level") - fit(4.0)).abs() < 1.0, "LEVEL {}", width("columns-head-level"));
    assert!((width("columns-head-module") - (16.0 + 6.0 * 7.2_f32).ceil()).abs() < 1.0, "MODULE {}", width("columns-head-module"));
    assert!((width("cell-time-1") - width("columns-head-time")).abs() < 1.0 && (width("cell-level-1") - width("columns-head-level")).abs() < 1.0);
    // MESSAGE as wide as the widest one ("api line 5 " and 3000 x's, 3011
    // characters), not as the whole line with its time and level.
    let fixed = 80.0 + width("columns-head-time") + width("columns-head-level") + width("columns-head-module");
    let tight = fixed + 16.0 + 3012.0 * 7.3;
    assert!(header_w > view_w + 3000.0 && (header_w - tight).abs() < 2.0, "header {header_w} (tight {tight}) in a view of {view_w}");

    // That long MESSAGE is drawn in pieces of 512 bytes side by side, all of it: the
    // renderer draws each text as a picture as wide as the text, and pieces out of sight not at all.
    let msg: String = format!("api line 5 {}", "x".repeat(3000));
    let pieces: Vec<String> = texts(&app).into_iter().filter(|t| t.starts_with("api line 5 ") || (t.len() <= 512 && !t.is_empty() && t.chars().all(|c| c == 'x'))).collect();
    assert_eq!(pieces.len(), 6, "3011 bytes in pieces of 512: {:?}", pieces.iter().map(String::len).collect::<Vec<_>>());
    assert_eq!(pieces.concat(), msg, "every character, in order");
    assert!(!texts(&app).iter().any(|t| *t == msg), "never one text of the whole line");
    // A short MESSAGE is one text, as before.
    assert!(texts(&app).iter().any(|t| t == "api line 4"), "one text");

    // A sideways scroll moves the header and the rows together.
    let (head_x, _) = x_w(&app, "columns-head-time");
    let (row_x, _) = x_w(&app, "row-0");
    app.wheel("id:hscroll", point(Points(400.0), Points(0.0))).unwrap();
    settle(&mut app, 200);
    let (head_x2, _) = x_w(&app, "columns-head-time");
    let (row_x2, _) = x_w(&app, "row-0");
    assert!(head_x2 < head_x - 100.0, "header moved: {head_x} -> {head_x2}");
    assert!((head_x - head_x2 - (row_x - row_x2)).abs() < 1.0, "rows moved as the header: {row_x} -> {row_x2}");

    // The bar shows while the view scrolls: dragging it to the right scrolls further.
    app.drag("label:Scroll sideways", point(Points(300.0), Points(0.0)), Default::default()).unwrap();
    settle(&mut app, 200);
    let (head_x3, _) = x_w(&app, "columns-head-time");
    assert!(head_x3 < head_x2 - 100.0, "the bar's drag scrolled: {head_x2} -> {head_x3}");

    // Scrolling the rows shows the vertical bar: dragging it down scrolls them, the first row out of sight.
    app.wheel("id:grid", point(Points(0.0), Points(20.0))).unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "row-0"));
    app.drag("label:Scroll lines", point(Points(0.0), Points(400.0)), Default::default()).unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "row-0") || app.screen().layout("id:row-0").unwrap().is_some_and(|l| l.clipped), "row 1 scrolled away");
}
