//! The Inspector's block and its Pretty switch (headless, `nsh-testing`): a
//! line of a stack trace shows its whole block with its own row tinted, a
//! one-line block is not tinted; Pretty lays out the JSON of a line, leaves
//! a line with no JSON as it is, copies the stored text (all of it, or the
//! stretch selected), paints a Marker where its bytes are, and is kept
//! across a restart. Its own test binary (the open path is one per
//! process). Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
use std::time::Duration;

const LINES: [&str; 8] = [
    "2026-12-08 10:00:00.100 INFO [API] start",
    "2026-12-08 10:00:01.000 ERROR [API] boom",
    "java.lang.IllegalStateException: bad",
    "    at a.b.C.d(C.java:1)",
    "    at a.b.C.e(C.java:2)",
    r#"2026-12-08 10:00:02.000 INFO [API] req {"user":42,"items":[{"id":1}]}"#,
    "2026-12-08 10:00:03.000 WARN [API] connection timeout {user}",
    r#"2026-12-08 10:00:04.000 INFO [API] got {"id":7,"user":42}"#,
];

/// The width of a character of the Inspector's text, as nsh-testing lays it out.
const ADVANCE: f32 = 12.5 * 0.55;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn count(app: &Headless, sel: &str) -> usize {
    app.screen().count(sel).unwrap_or(0)
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn clipboard(app: &Headless) -> String {
    app.screen().clipboard().unwrap_or_default().to_string()
}

fn tinted(app: &Headless, line: usize) -> bool {
    app.screen().view_style(&format!("id:inspector-row-{line}")).unwrap().expect("the row is shown").background_color.is_some()
}

fn bounds(app: &Headless, id: &str) -> nsh_core::geometry::Bounds<Points> {
    app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds
}

/// Drags from the middle of text `from` (past its end: its end) to `to`
/// (window points), then copies.
fn select_and_copy(app: &mut Headless, from: &str, to: (f32, f32)) -> String {
    let c = bounds(app, from).center();
    app.drag(&format!("id:{from}"), point(Points(to.0 - c.x.0), Points(to.1 - c.y.0)), Default::default()).unwrap();
    settle(app, 100);
    app.press_key("mod+c").unwrap();
    settle(app, 50);
    clipboard(app)
}

/// Selects everything in the Inspector, from the end of its last text up past its first.
fn copy_all(app: &mut Headless, last: &str) -> String {
    let (text, text_w) = (bounds(app, last), bounds(app, "inspector-text").size.width.0);
    assert!(text.size.width.0 > text_w / 2.0 - 70.0, "{last} spans the Inspector: {text:?}");
    select_and_copy(app, last, (-2000.0, -2000.0))
}

fn start(cfg: &Path) -> Headless {
    // SAFETY: set before the engine starts, the same value each time, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", cfg) };
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    // Wide: the middle of a text frame, where a drag starts, is past the end of each line.
    config.viewport = Size { width: Points(2400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "8 lines"), "{:?}", texts(&app));
    app
}

#[test]
fn block_current_row_and_pretty() {
    let root = std::env::temp_dir().join(format!("log_nsh_inspector_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("api.log");
    std::fs::write(&path, LINES.join("\n") + "\n").unwrap();
    let cfg = root.join("cfg");
    log_nsh::set_open_path(Some(path.clone()));
    let mut app = start(&cfg);

    // ---- A line in the middle of a stack trace: the whole block, its own row tinted.
    app.press("id:msg-4").unwrap();
    app.press_key("mod+i").unwrap();
    settle(&mut app, 300);
    for line in 2..=5 {
        assert_eq!(count(&app, &format!("id:inspector-row-{line}")), 1, "line {line} of the block: {:?}", texts(&app));
    }
    assert_eq!(count(&app, "id:inspector-row-1"), 0, "not in the block");
    assert_eq!(count(&app, "id:inspector-row-6"), 0, "not in the block");
    assert!(tinted(&app, 4), "the current line's row is tinted");
    assert!(!tinted(&app, 2) && !tinted(&app, 3) && !tinted(&app, 5), "the others are not");
    // Another line of the same block: the tint moves, the block stays.
    app.press("id:msg-5").unwrap();
    settle(&mut app, 150);
    assert!(tinted(&app, 5) && !tinted(&app, 4));
    assert_eq!(count(&app, "id:inspector-row-2"), 1);
    // Select all and copy: the block as stored, without its line numbers.
    assert_eq!(copy_all(&mut app, "inspector-piece-5-0"), LINES[1..5].join("\n"));

    // ---- A block of one line: not tinted.
    app.press("id:msg-1").unwrap();
    settle(&mut app, 150);
    assert_eq!(count(&app, "id:inspector-row-1"), 1);
    assert!(!tinted(&app, 1), "a one-line block is not tinted");

    // ---- Pretty off: the JSON line is one text.
    app.press("id:msg-6").unwrap();
    settle(&mut app, 150);
    assert_eq!(count(&app, "id:inspector-piece-6-1"), 0);
    let off = copy_all(&mut app, "inspector-piece-6-0");
    assert_eq!(off, LINES[5]);

    // ---- Pretty on: a row per key or element, indented by level.
    app.press("id:inspector-pretty").unwrap();
    settle(&mut app, 200);
    let rows = ["2026-12-08 10:00:02.000 INFO [API] req {", r#""user":42,"#, r#""items":["#, "{", r#""id":1"#, "}", "]", "}"];
    let all = texts(&app);
    assert!(all.windows(rows.len()).any(|w| w == rows), "{all:?}");
    assert_eq!(count(&app, "id:inspector-piece-6-7"), 1);
    let x = |k: usize| bounds(&app, &format!("inspector-piece-6-{k}")).origin.x.0;
    assert!(x(1) > x(0) && x(2) == x(1) && x(3) > x(2) && x(4) > x(3) && x(5) == x(3) && x(7) == x(0), "indented by level");
    // Copying all of it gives the stored line, as with Pretty off.
    assert_eq!(copy_all(&mut app, "inspector-piece-6-7"), off);
    // From the end of `"items":[` back to the start of `"user"`, over two rows: that stretch of the line.
    let user = bounds(&app, "inspector-piece-6-1");
    let part = select_and_copy(&mut app, "inspector-piece-6-2", (user.origin.x.0 + 1.0, user.center().y.0));
    assert_eq!(part, r#""user":42,"items":["#);

    // ---- A line with no JSON shows as with Pretty off.
    app.press("id:msg-7").unwrap();
    settle(&mut app, 150);
    assert_eq!(count(&app, "id:inspector-piece-7-1"), 0);
    assert!(has(&app, LINES[6]), "the whole line, one text: {:?}", texts(&app));

    // ---- A Marker on `42` in the JSON: painted on the row `"user":42`.
    app.press("id:msg-8").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, r#""user":42"#) && count(&app, "id:inspector-piece-8-3") == 1, "{:?}", texts(&app));
    let row = bounds(&app, "inspector-piece-8-2");
    // To where `42` starts (nsh-testing hit-tests a character from a little left of its cell).
    let picked = select_and_copy(&mut app, "inspector-piece-8-2", (row.origin.x.0 + 8.0 * ADVANCE, row.center().y.0));
    assert_eq!(picked, "42");
    app.press_key("m").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Marked"), "{:?}", texts(&app));
    let bg = |app: &Headless, t: &str| app.screen().span_style(&format!("id:inspector-piece-8-2 >> text:{t}")).unwrap().background;
    assert!(bg(&app, "42").is_some(), "the Marker is painted on 42");
    assert!(bg(&app, r#""user":42"#).is_none(), "and not before it");

    // ---- Pretty is kept for the app: on again after a restart.
    let saved = std::fs::read_to_string(cfg.join("settings.tsv")).unwrap_or_default();
    assert!(saved.contains("inspectorPretty\ttrue"), "{saved:?}");
    drop(app);
    let mut app = start(&cfg);
    app.press("id:msg-6").unwrap();
    app.press_key("mod+i").unwrap();
    settle(&mut app, 300);
    if count(&app, "id:inspector-piece-6-0") == 0 {
        // ⌘I hid an Inspector that came back open.
        app.press_key("mod+i").unwrap();
        settle(&mut app, 300);
    }
    assert!(count(&app, "id:inspector-piece-6-1") == 1 && has(&app, r#""user":42,"#), "Pretty is still on: {:?}", texts(&app));

    // ---- "Inspector: Toggle Pretty" in the Command Palette, with no Shortcut: off again.
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pal-input", "toggle pretty").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Inspector: Toggle Pretty"), "{:?}", texts(&app));
    app.press_key("enter").unwrap();
    settle(&mut app, 300);
    assert_eq!(count(&app, "id:inspector-piece-6-1"), 0, "Pretty is off: {:?}", texts(&app));
    assert!(has(&app, LINES[5]));
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
