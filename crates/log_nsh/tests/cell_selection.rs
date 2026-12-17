//! Text selected in a cell of the Main View and of the Focus Pane (headless,
//! `nsh-testing`): ⌘C copies what is selected, M puts a Marker on it, H a
//! Text Highlight. The cells' selection handlers find the text when a
//! selection comes (ticket row-draw-cost/03): what they hand on is what the
//! cell shows. (The Selection Menu reads the same selection as M and H;
//! nsh-testing does not show a selectable view's menu.) Its own test
//! binary (the open path is one per process).

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

const LOG: &str = "\
2026-12-08 10:00:01.000 INFO api payment started
2026-12-08 10:00:02.000 ERROR api payment timeout from 10.20.8.4
2026-12-08 10:00:03.000 WARN db payment slow
";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn wait_until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if ok(app) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{what}: {:?}", texts(app));
}

fn bounds(app: &Headless, id: &str) -> nsh_core::geometry::Bounds<Points> {
    app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds
}

/// Selects text of cell `id` and copies it. A narrow cell: from its middle
/// back past its start, the first part of its text. A MESSAGE cell, as wide
/// as its text: from its middle on past its end, the last part.
fn select_and_copy(app: &mut Headless, id: &str) -> String {
    let b = bounds(app, id);
    let c = b.center();
    let to = if id.contains("msg") { b.origin.x.0 + b.size.width.0 + 20.0 } else { b.origin.x.0 + 1.0 };
    app.drag(&format!("id:{id}"), point(Points(to - c.x.0), Points(0.0)), Default::default()).unwrap();
    settle(app, 100);
    app.press_key("mod+c").unwrap();
    settle(app, 50);
    app.screen().clipboard().unwrap_or_default().to_string()
}

#[test]
fn text_selected_in_a_cell_is_copied_marked_and_highlighted() {
    let root = std::env::temp_dir().join(format!("log_nsh_cell_sel_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("api.log");
    std::fs::write(&path, LOG).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(2400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "3 lines"), "{:?}", texts(&app));

    // ---- The Main View: LEVEL, then MESSAGE.
    // A narrow cell: from its middle, the first part of its text.
    let level = select_and_copy(&mut app, "cell-level-2");
    assert!(!level.is_empty() && "ERROR".starts_with(&level), "{level:?}");
    let msg = select_and_copy(&mut app, "msg-2");
    // (Headless measures a text's box a little narrower than its characters:
    // a drag past the box's end stops a few characters short of the text's.)
    assert!(msg.len() > 5 && "api payment timeout from 10.20.8.4".contains(&msg), "{msg:?}");
    let msg1 = select_and_copy(&mut app, "msg-1");
    assert!(msg1.len() > 3 && "api payment started".contains(&msg1), "{msg1:?}");
    // M: a Marker on it.
    assert_eq!(select_and_copy(&mut app, "msg-2"), msg);
    app.press_key("m").unwrap();
    wait_until(&mut app, "Marked", |a| has(a, "Marked"));
    // Painted on the whole MESSAGE, where it is in the line: one stretch.
    settle(&mut app, 100);
    let bg = app.screen().span_style(&format!("id:msg-2 >> text:{msg}")).unwrap().background;
    assert!(bg.is_some(), "the Marker is painted on the MESSAGE");
    // H on the level of another row: a Text Highlight.
    let warn = select_and_copy(&mut app, "cell-level-3");
    assert!(!warn.is_empty() && "WARN".starts_with(&warn), "{warn:?}");
    app.press_key("h").unwrap();
    wait_until(&mut app, "Highlighted", |a| has(a, "Highlighted everywhere"));

    // ---- The Focus Pane: its lines' cells, the same.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    app.type_text("id:search", "payment").unwrap();
    wait_until(&mut app, "Search lists", |a| a.screen().count("id:fp-msg-2").unwrap_or(0) > 0);
    // The keyboard out of the Search field, into the pane (a click on a line).
    app.press("id:fp-row-3").unwrap();
    settle(&mut app, 150);
    assert_eq!(select_and_copy(&mut app, "fp-level-2"), level);
    assert_eq!(select_and_copy(&mut app, "fp-msg-2"), msg);
    assert_eq!(select_and_copy(&mut app, "fp-msg-1"), msg1);
    app.press_key("m").unwrap();
    wait_until(&mut app, "Marked in the pane", |a| has(a, "Marked"));
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
