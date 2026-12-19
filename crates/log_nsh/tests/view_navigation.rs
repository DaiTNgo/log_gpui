//! Moving through the Main View (headless, `nsh-testing`): a Static Log
//! Space opens at line 1 with no current line, a click or the start of a
//! text selection in a row makes it the current line, Next / Previous
//! Bookmark stop at the first line of each Bookmark, `u` / ⇧U, `w` / ⇧W go
//! the same way by key (not while typing in Search), the Break commands are
//! not listed on a Static Log Space, and the Time Gap mark: over its
//! threshold, not across a stack trace, never copied, gone at once when the
//! setting changes. Its own test binary (one open path per process).

use nsh_core::element::Root;
use nsh_core::geometry::{Point, Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::{DragOptions, Headless};
use std::io::Write;
use std::time::Duration;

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

/// Runs the palette's command `id` after typing `q`.
fn run(app: &mut Headless, q: &str, id: &str) {
    app.press_key("mod+k").unwrap();
    settle(app, 150);
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", q).unwrap();
    settle(app, 150);
    assert!(shows(app, id), "{id}: {:?}", texts(app));
    app.press(&format!("id:{id}")).unwrap();
    settle(app, 200);
}

/// Line 2 comes 12.4 s after line 1; line 4 has a stack trace (5–7) and
/// line 8 comes 20 s after it; then a line a second, lines 15 and 22 WARN.
fn log() -> String {
    let mut s = String::new();
    s.push_str("2026-12-08 10:00:00.100 INFO api first\n");
    s.push_str("2026-12-08 10:00:12.500 INFO api after a pause\n");
    s.push_str("2026-12-08 10:00:13.000 INFO api right after\n");
    s.push_str("2026-12-08 10:00:14.000 ERROR api boom\n");
    for i in 0..3 {
        s.push_str(&format!("    at com.shop.Api.call{i}(Api.java:{i})\n"));
    }
    for i in 0..23 {
        let level = if i == 7 || i == 14 { "WARN" } else { "INFO" };
        s.push_str(&format!("2026-12-08 10:00:{:02}.000 {level} api step {i}\n", 34 + i));
    }
    s
}

#[test]
fn moves_by_landmarks_and_marks_time_gaps() {
    let root = std::env::temp_dir().join(format!("log_nsh_view_nav_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("api.log");
    std::fs::File::create(&path).unwrap().write_all(log().as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);

    // ---- A Static Log Space opens at line 1, with no current line.
    assert!(has(&app, "30 lines"), "no current line: {:?}", texts(&app));
    assert!(shows(&app, "row-0") && has(&app, "api first"), "line 1 on top: {:?}", texts(&app));

    // ---- Time Gaps: line 2 (+12.4 s), none on 3, none on the stack trace, line 8 (+20.0 s).
    assert!(shows(&app, "gap-2") && has(&app, "+12.4 s"), "{:?}", texts(&app));
    assert!(!shows(&app, "gap-1") && !shows(&app, "gap-3") && !shows(&app, "gap-4"), "under the threshold");
    for n in 5..=7 {
        assert!(!shows(&app, &format!("gap-{n}")), "a Continuation Line has none: {n}");
    }
    assert!(shows(&app, "gap-8") && has(&app, "+20.0 s"), "measured past the stack trace: {:?}", texts(&app));
    assert!(!shows(&app, "gap-9"));
    assert!(has(&app, "30 lines"), "a mark is no row");
    let h = |app: &Headless, id: &str| app.screen().layout(id).unwrap().unwrap().bounds.size.height;
    assert_eq!(h(&app, "id:row-1"), h(&app, "id:row-2"), "a row with a mark is as tall as one without");

    // ---- Copy lines over a mark: the two lines as stored, no label.
    app.press("id:gutter-1").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:gutter-2").unwrap();
    app.hold_keys("shift", false).unwrap();
    app.right_click("id:row-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Copy 2 lines").unwrap();
    settle(&mut app, 100);
    let clip = app.screen().clipboard().unwrap_or_default().to_string();
    assert_eq!(clip, "2026-12-08 10:00:00.100 INFO api first\n2026-12-08 10:00:12.500 INFO api after a pause");

    // ---- A click on the MESSAGE text makes the line current; the Inspector shows it.
    // Esc first: with a Line Selection the status bar shows its Δt, not the current line.
    app.press_key("escape").unwrap();
    settle(&mut app, 50);
    app.press("id:msg-3").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "3 of 30"), "{:?}", texts(&app));
    app.press_key("mod+i").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "inspector") && has(&app, "2026-12-08 10:00:13.000 INFO api right after"), "{:?}", texts(&app));

    // ---- The Bottom View's Focus Tab lists line 2 with no Time Gap: the one mark is the Main View's.
    app.press("id:focus-tab-1").unwrap();
    app.type_text("id:search", "pause").unwrap();
    settle(&mut app, 500);
    assert!(shows(&app, "fp-row-2"), "{:?}", texts(&app));
    assert_eq!(app.screen().count("id:gap-2").unwrap(), 1);
    assert_eq!(texts(&app).iter().filter(|t| *t == "+12.4 s").count(), 1);
    app.clear("id:search").unwrap();
    settle(&mut app, 300);

    // ---- Starting a text selection in a cell makes its line current too.
    app.drag("id:msg-10", Point { x: Points(-1000.0), y: Points(0.0) }, DragOptions::default()).unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "10 of 30"), "selecting text in line 10: {:?}", texts(&app));

    // ---- Bookmarks of lines 10–12 and 20; Next stops at 10, then 20 (the whole run in one go), then says so.
    app.press("id:gutter-10").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:gutter-12").unwrap();
    app.hold_keys("shift", false).unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 150);
    app.press("id:gutter-20").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 150);
    app.press("id:gutter-1").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "1 of 30"));
    run(&mut app, "next bookmark", "pal-navigate-next_bookmark");
    assert!(has(&app, "10 of 30"), "{:?}", texts(&app));
    run(&mut app, "next bookmark", "pal-navigate-next_bookmark");
    assert!(has(&app, "20 of 30"), "not 11: {:?}", texts(&app));
    run(&mut app, "next bookmark", "pal-navigate-next_bookmark");
    assert!(has(&app, "20 of 30") && has(&app, "No Bookmark after this line"), "{:?}", texts(&app));
    run(&mut app, "previous bookmark", "pal-navigate-prev_bookmark");
    assert!(has(&app, "10 of 30"), "{:?}", texts(&app));

    // ---- `u` and ⇧U do the same by key, in the Main View; a `u` typed in Search stays in the field.
    app.press("id:gutter-1").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "1 of 30"), "{:?}", texts(&app));
    app.type_text("id:search", "u").unwrap();
    settle(&mut app, 150);
    assert!(!has(&app, "10 of 30") && !has(&app, "20 of 30"), "a u typed in Search moves nothing: {:?}", texts(&app));
    app.clear("id:search").unwrap();
    app.press("id:gutter-1").unwrap();
    settle(&mut app, 100);
    app.press_key("u").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "10 of 30"), "u: {:?}", texts(&app));
    app.press_key("u").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "20 of 30"), "u, the whole run in one go: {:?}", texts(&app));
    app.press_key("u").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "20 of 30") && has(&app, "No Bookmark after this line"), "{:?}", texts(&app));
    app.press_key("shift+u").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "10 of 30"), "⇧U: {:?}", texts(&app));

    // ---- `w` and ⇧W: the lines with LEVEL WARN (15 and 22), no wrap.
    app.press_key("w").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "15 of 30"), "w: {:?}", texts(&app));
    app.press_key("w").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "22 of 30"), "{:?}", texts(&app));
    app.press_key("w").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "22 of 30") && has(&app, "No warning after this line"), "{:?}", texts(&app));
    app.press_key("shift+w").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "15 of 30"), "⇧W: {:?}", texts(&app));
    app.press_key("shift+w").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "15 of 30") && has(&app, "No warning before this line"), "{:?}", texts(&app));
    // Back to the line the next steps expect.
    app.press_key("shift+u").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "10 of 30"), "{:?}", texts(&app));

    // ---- The Break commands are not listed on a Static Log Space, and `r` does nothing there.
    app.press_key("r").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "10 of 30"), "r on a Static Log Space: {:?}", texts(&app));
    app.press_key("mod+k").unwrap();
    settle(&mut app, 150);
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", "break").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "pal-navigate-next_break") && !shows(&app, "pal-navigate-prev_break"), "{:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 100);

    // ---- A static file written to: no Follow, the view stays.
    std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"2026-12-08 10:01:00.000 INFO api later\n").unwrap();
    settle(&mut app, 800);
    assert!(!shows(&app, "live-following") && has(&app, "10 of 30"), "{:?}", texts(&app));

    // ---- Time Gap at 30 s: the mark of line 2 (12.4 s) goes at once; at 0 every mark goes.
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    assert!(has(&app, "Time Gap"), "on the Log view page: {:?}", texts(&app));
    app.clear("id:set-timeGap-input").unwrap();
    app.type_text("id:set-timeGap-input", "15").unwrap();
    app.submit("id:set-timeGap-input").unwrap();
    settle(&mut app, 200);
    app.press("id:tab-1").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "gap-2") && shows(&app, "gap-8"), "15 s: {:?}", texts(&app));
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    app.clear("id:set-timeGap-input").unwrap();
    app.type_text("id:set-timeGap-input", "0").unwrap();
    app.submit("id:set-timeGap-input").unwrap();
    settle(&mut app, 200);
    app.press("id:tab-1").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "gap-2") && !shows(&app, "gap-8"), "0 turns it off: {:?}", texts(&app));
}
