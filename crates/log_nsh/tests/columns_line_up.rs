//! Columns Line Up (headless, `nsh-testing`; openspec `fewer-views-per-row`,
//! spec parsed-view-fidelity "Các cột thẳng hàng"): in the Parsed View and in
//! the Focus Tab, whatever a cell holds (ASCII, `日本語`, Arabic, an emoji, a
//! long dotted name), every column starts and ends at the same x on every row,
//! sits under its Column Header, and the next cell starts where it ends. The
//! cells clip what is too long for them (`clips`) and are as wide as their
//! header, so a long value cannot push the next cell. The rule of TIMESTAMP
//! (`col-rule-time`) is on the right edge of TIMESTAMP's header, before and
//! after scrolling sideways (the Gutter's edge is the Gutter's own border).
//!
//! A value longer than its column (openspec `column-resize`, spec "Sàn,
//! không trần, cắt bằng …"): MODULE is dragged narrower by its Column Resize
//! Handle, and the long dotted name is cut at the edge of its cell with "…"
//! (one line, an ellipsis at the tail) while the cells after it still start
//! where the header says. Its own test binary (the open path and the config
//! folder are one per process).

use nsh_core::EllipsizeMode;
use nsh_core::element::Root;
use nsh_core::geometry::{Bounds, Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

// Merged by time, one line each: 1 ASCII (and a MESSAGE 700 wide, to scroll
// sideways), 2 CJK, 3 Arabic, 4 emoji, 5 a long dotted name, 6 ASCII again.
fn api1() -> String {
    format!(
        "\
2026-12-08 10:00:01.000 INFO api msg ascii {}
2026-12-08 10:00:03.000 INFO مرحبا msg arabic
2026-12-08 10:00:05.000 INFO checkout.payments.gateway.timeout-handler msg long module
",
        "x".repeat(700)
    )
}

const API2: &str = "\
2026-12-08 10:00:02.000 INFO 日本語 msg wide
2026-12-08 10:00:04.000 WARN 🔥ops msg emoji
2026-12-08 10:00:06.000 INFO worker msg plain
";

const FORMATS: &str = r#"{"formats":[
{"id":"fmt-rows","name":"rows","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{NOTSPACE:module} %{GREEDY:message}","globs":["api*.log"]}
]}"#;

const KEYS: [&str; 5] = ["time", "source", "level", "module", "message"];

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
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
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{what}: {:?}", texts(app));
}

fn bounds(app: &Headless, id: &str) -> Bounds<Points> {
    app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds
}

fn left(b: &Bounds<Points>) -> f32 {
    b.origin.x.0
}

fn right(b: &Bounds<Points>) -> f32 {
    b.origin.x.0 + b.size.width.0
}

fn near(a: f32, b: f32, tol: f32, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} vs {b}");
}

/// One of the two views: where its Column Header, cells and rule are.
struct Side {
    name: &'static str,
    /// The horizontal scroll that holds the header and the rows.
    hscroll: &'static str,
    head: fn(&str) -> String,
    /// The cell of column `key` on line `line` (1-based).
    cell: fn(&str, usize) -> String,
}

const MAIN: Side = Side {
    name: "Parsed View",
    hscroll: "hscroll",
    head: |k| format!("columns-head-{k}"),
    cell: |k, l| if k == "message" { format!("msg-{l}") } else { format!("cell-{k}-{l}") },
};

const PANE: Side = Side {
    name: "Focus Tab",
    hscroll: "fp-hscroll",
    head: |k| format!("fp-columns-head-{k}"),
    cell: |k, l| if k == "message" { format!("fp-msg-{l}") } else { format!("fp-{k}-{l}") },
};

/// The lines of `side` that are mounted, 1..=6.
fn mounted(app: &Headless, side: &Side) -> Vec<usize> {
    (1..=6).filter(|&l| shows(app, &(side.cell)("message", l))).collect()
}

/// The columns of `side` left to right: all five, MESSAGE last.
fn order(app: &Headless, side: &Side) -> Vec<&'static str> {
    let mut v: Vec<(f32, &'static str)> = KEYS.iter().filter(|k| shows(app, &(side.head)(k))).map(|k| (left(&bounds(app, &(side.head)(k))), *k)).collect();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let keys: Vec<&str> = v.into_iter().map(|(_, k)| k).collect();
    assert!(keys.len() == KEYS.len() && keys.last() == Some(&"message"), "{}'s five columns, MESSAGE last: {keys:?}", side.name);
    keys
}

/// Every column of every mounted line starts at its header's left edge and,
/// but for MESSAGE (which takes what is left), is as wide as it; the next
/// cell starts where the one before ends; non-MESSAGE cells clip.
fn check_columns(app: &Headless, side: &Side, lines: &[usize]) {
    let keys = order(app, side);
    let nodes = app.screen().layout_nodes();
    for &l in lines {
        for (i, k) in keys.iter().enumerate() {
            let head = bounds(app, &(side.head)(k));
            let id = (side.cell)(k, l);
            let cell = bounds(app, &id);
            let at = format!("{}: {id} against {}", side.name, (side.head)(k));
            near(left(&cell), left(&head), 1.0, &format!("{at}, left edge"));
            if *k != "message" {
                near(cell.size.width.0, head.size.width.0, 1.0, &format!("{at}, width"));
                let node = nodes.iter().find(|n| n.test_id.as_deref() == Some(id.as_str())).unwrap();
                assert!(node.clips, "{id} clips what is too long for it");
            }
            if let Some(next) = keys.get(i + 1) {
                let after = bounds(app, &(side.cell)(next, l));
                near(right(&cell), left(&after), 1.0, &format!("{}: {id} ends where the next cell starts", side.name));
            }
        }
    }
}

/// Whether the text of cell `id` is cut at its edge with "…": one line with an
/// ellipsis at its tail, and more text than the room it was laid out in. (The
/// headless screen keeps the whole string: the ellipsis is the text's setting.)
fn is_cut(app: &Headless, id: &str) -> bool {
    let nodes = app.screen().layout_nodes();
    let node = nodes.iter().find(|n| n.test_id.as_deref() == Some(id)).unwrap_or_else(|| panic!("{id} is not shown"));
    let t = node.text.as_ref().unwrap_or_else(|| panic!("{id} is a text"));
    // Plex Mono: 7.3 pt a character at 12 pt (`font::MONO_CHAR_W`); these values are ASCII.
    let wanted = t.text.text.chars().count() as f32 * 7.3;
    t.text.max_lines == 1 && matches!(t.text.ellipsize, EllipsizeMode::Tail) && wanted > t.content.size.width.0 + 1.0
}

/// The rule of TIMESTAMP ends where its header ends and starts at the top of the rows.
fn check_rules(app: &Headless, side: &Side) {
    let time = bounds(app, &(side.head)("time"));
    let rules: Vec<(&str, f32)> = vec![("col-rule-time", right(&time))];
    let first = (side.cell)("time", 1);
    let top = bounds(app, &first).origin.y.0;
    for (id, edge) in rules {
        let nodes = app.screen().layout_nodes();
        // The Main View and the Focus Tab each have their own: the one inside this view's scroll.
        let scroll = nodes.iter().find(|n| n.test_id.as_deref() == Some(side.hscroll)).unwrap().id;
        let found: Vec<_> = nodes
            .iter()
            .filter(|n| n.test_id.as_deref() == Some(id))
            .filter(|n| {
                let mut p = n.parent;
                while let Some(parent) = nodes.iter().find(|m| m.id == p) {
                    if parent.id == scroll {
                        return true;
                    }
                    p = parent.parent;
                }
                false
            })
            .collect();
        assert_eq!(found.len(), 1, "{}: one {id}", side.name);
        let b = found[0].bounds;
        near(right(&b), edge, 2.0, &format!("{}: right edge of {id}", side.name));
        assert!(b.origin.y.0 <= top + 1.0 && b.size.height.0 >= 20.0, "{}: {id} covers the rows from their top: {b:?}, first row at {top}", side.name);
    }
}

#[test]
fn columns_start_at_the_same_place_on_every_row_whatever_the_text() {
    let root = std::env::temp_dir().join(format!("log_nsh_columns_line_up_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("logs");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    std::fs::write(root.join("cfg/log_formats.json"), FORMATS).unwrap();
    let (first, second) = (dir.join("api1.log"), dir.join("api2.log"));
    std::fs::write(&first, api1()).unwrap();
    std::fs::write(&second, API2).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(first));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    wait_until(&mut app, "read", |a| has(a, "3 lines"));

    // The second file joins the Log Space: SOURCE shows, so the columns are TIMESTAMP, SOURCE, LEVEL, MODULE, MESSAGE.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Add files…").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &second.display().to_string()).unwrap();
    settle(&mut app, 300);
    app.submit("id:pk-input").unwrap();
    wait_until(&mut app, "two files", |a| has(a, "6 lines") && shows(a, "columns-head-source") && shows(a, "cell-module-6"));
    // The values are in their cells.
    for t in ["日本語", "مرحبا", "api", "worker"] {
        assert!(has(&app, t), "{t} is a MODULE: {:?}", texts(&app));
    }
    settle(&mut app, 200);

    // ---- The Parsed View: all six lines are shown.
    assert_eq!(mounted(&app, &MAIN), vec![1, 2, 3, 4, 5, 6]);
    check_columns(&app, &MAIN, &[1, 2, 3, 4, 5, 6]);
    // The scenario: the row with `日本語` (line 2) and the row with `api` (line 1).
    let (wide, ascii) = (bounds(&app, "msg-2"), bounds(&app, "msg-1"));
    near(left(&wide), left(&ascii), 0.5, "MESSAGE starts at the same x after 日本語 and after api");
    near(left(&wide), left(&bounds(&app, "columns-head-message")), 1.0, "...under the MESSAGE header");
    check_rules(&app, &MAIN);
    // Sideways: the header, the cells and the rules go together.
    let before = left(&bounds(&app, "columns-head-time"));
    app.wheel("id:hscroll", point(Points(400.0), Points(0.0))).unwrap();
    settle(&mut app, 200);
    assert!(left(&bounds(&app, "columns-head-time")) < before - 100.0, "the Parsed View scrolled sideways");
    check_columns(&app, &MAIN, &[1, 2, 3, 4, 5, 6]);
    check_rules(&app, &MAIN);

    // ---- The Focus Tab: every line passes a Search for "msg".
    app.press_key("mod+j").unwrap();
    wait_until(&mut app, "the Focus Tab", |a| has(a, "Focus Tab 1"));
    app.type_text("id:search", "msg").unwrap();
    wait_until(&mut app, "the Focus Tab lists", |a| shows(a, "fp-msg-1") && shows(a, "fp-msg-4") && shows(a, "fp-module-4"));
    settle(&mut app, 200);
    let lines = mounted(&app, &PANE);
    assert!(lines.len() >= 4 && lines[..4] == [1, 2, 3, 4], "the pane shows the first lines: {lines:?}");
    check_columns(&app, &PANE, &lines);
    let (wide, ascii) = (bounds(&app, "fp-msg-2"), bounds(&app, "fp-msg-1"));
    near(left(&wide), left(&ascii), 0.5, "the Focus Tab: MESSAGE starts at the same x after 日本語 and after api");
    check_rules(&app, &PANE);
    // The Parsed View is as it was, with the Bottom View open.
    check_columns(&app, &MAIN, &[1, 2, 3, 4, 5, 6]);
    let before = left(&bounds(&app, "fp-columns-head-time"));
    app.wheel("id:fp-hscroll", point(Points(400.0), Points(0.0))).unwrap();
    settle(&mut app, 200);
    assert!(left(&bounds(&app, "fp-columns-head-time")) < before - 100.0, "the Focus Tab scrolled sideways");
    check_columns(&app, &PANE, &lines);
    check_rules(&app, &PANE);

    // ---- A value longer than its column: MODULE dragged 200 px narrower, in the Parsed View.
    app.wheel("id:hscroll", point(Points(-400.0), Points(0.0))).unwrap();
    settle(&mut app, 200);
    let long = "cell-module-5";
    assert!(!is_cut(&app, long), "the long name fits its column before: Auto-fit");
    let wide = bounds(&app, "columns-head-module").size.width.0;
    app.drag("id:columns-resize-module", point(Points(-200.0), Points(0.0)), Default::default()).unwrap();
    settle(&mut app, 300);
    near(bounds(&app, "columns-head-module").size.width.0, wide - 200.0, 3.0, "MODULE is 200 px narrower");
    // Cut with "…", and the cells go on where their headers are: in both views.
    assert!(is_cut(&app, long), "the long name is cut at the edge of its column");
    assert!(!is_cut(&app, "cell-module-1"), "a short value is not cut");
    check_columns(&app, &MAIN, &[1, 2, 3, 4, 5, 6]);
    check_columns(&app, &PANE, &lines);
    if lines.contains(&5) {
        assert!(is_cut(&app, "fp-module-5"), "the Focus Tab cuts it as well");
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
