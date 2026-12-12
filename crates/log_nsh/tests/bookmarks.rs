//! Line selection and Bookmarks (headless, `nsh-testing`): the gutter selects
//! lines (Shift-click a range, ⌘-click one more), B bookmarks them, ⇧B adds
//! to the last Bookmark, the gutter's + bookmarks one line, and the
//! Bookmarks tab of the Focus Pane shows the cards: a click on a line goes
//! there, "⋯" shows the lines in between, "↓ More below" adds the next line,
//! "+ Add lines" makes B add to the card, and ⌘Z takes every change back.
//! Its own test binary (the open path is one per process). Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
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

#[test]
fn selects_lines_bookmarks_them_and_undoes() {
    let mut log = String::new();
    for i in 1..=12 {
        log.push_str(&format!("2026-12-08 10:00:{i:02}.000 INFO api step {i}\n"));
    }
    let path = std::env::temp_dir().join(format!("log_nsh_bookmarks_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(log.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_bm_cfg_{}", std::process::id()))) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "12 lines"), "{:?}", texts(&app));

    // The Bookmarks tab (⇧⌘B opens the Bottom View on it), empty: a hint.
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "bm-empty"), "empty hint: {:?}", texts(&app));

    // Click line 2, Shift-click line 4, B: one Bookmark of lines 2–4.
    app.press("id:gutter-2").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:gutter-4").unwrap();
    app.hold_keys("shift", false).unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    let all = texts(&app);
    assert!(all.iter().any(|t| t == ": 2–4"), "B on 2..4: {all:?}");
    assert!(all.iter().any(|t| t == "Bookmarked"), "toast: {all:?}");
    assert!(shows(&app, "undo"), "the toast has Undo");
    assert!(!shows(&app, "bm-empty"));

    // ⌘-click picks lines apart: 6 and 9 make two more Bookmarks (each run is one).
    app.press("id:gutter-6").unwrap();
    app.hold_keys("mod", true).unwrap();
    app.press("id:gutter-9").unwrap();
    app.hold_keys("mod", false).unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "bm-card-2") && shows(&app, "bm-card-3"), "{:?}", texts(&app));
    // ⌘Z takes both back at once (one change).
    app.press_key("mod+z").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "bm-card-2"), "undone: {:?}", texts(&app));

    // Line 7, then ⇧B: added to the last Bookmark (1), with a "⋯" for 5–6.
    app.press("id:gutter-7").unwrap();
    app.press_key("shift+b").unwrap();
    settle(&mut app, 200);
    let all = texts(&app);
    assert!(all.iter().any(|t| t == ": 2–7"), "⇧B: {all:?}");
    assert!(all.iter().any(|t| t == "Added to bookmark 1"), "{all:?}");
    assert!(!shows(&app, "bm-1-line-5"), "5 is left out");
    app.press("id:bm-1-gap-3").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "bm-1-line-5") && shows(&app, "bm-1-line-6"), "the gap opens: {:?}", texts(&app));

    // ↓ More below adds line 8.
    app.press("id:bm-1-below").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, ": 2–8"), "more below: {:?}", texts(&app));

    // A click on a line of the card goes there (the Inspector too).
    app.press("id:bm-1-line-3").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "3 of 12"), "jump: {:?}", texts(&app));
    // The Inspector's tab (⌘I) says the line; ⇧⌘B goes back to Bookmarks.
    app.press_key("mod+i").unwrap();
    settle(&mut app, 150);
    assert!(texts(&app).iter().any(|t| t.ends_with(" · line 3")), "Inspector: {:?}", texts(&app));
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 150);

    // A click on a line's text changes the Inspector's line only: line 10 stays selected for B.
    app.press("id:gutter-10").unwrap();
    app.press("id:msg-11").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "11 of 12"), "{:?}", texts(&app));
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "bm-card-2") && has(&app, ": 10"), "B after a text click: {:?}", texts(&app));

    // ⌘Z, three times: line 10's Bookmark, More below, ⇧B.
    for (want, card2) in [(": 2–8", false), (": 2–7", false), (": 2–4", false)] {
        app.press_key("mod+z").unwrap();
        settle(&mut app, 150);
        assert!(has(&app, want) && shows(&app, "bm-card-2") == card2, "undo to {want}: {:?}", texts(&app));
    }

    // A drag down the gutter selects the lines it passes: 7 to 9.
    app.drag("id:gutter-7", nsh_core::geometry::point(Points(0.0), Points(2.0 * log_nsh::ROW_H)), Default::default()).unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, ": 7–9"), "drag: {:?}", texts(&app));
    app.press_key("mod+z").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "bm-card-2"));

    // Text selected in a cell is for color: M marks it.
    app.press_key("m").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "Select some text in a line first, then press M"), "{:?}", texts(&app));
    app.drag("id:msg-3", nsh_core::geometry::point(Points(-1000.0), Points(0.0)), Default::default()).unwrap();
    app.press_key("m").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "Marked"), "M: {:?}", texts(&app));
    app.press_key("mod+z").unwrap();
    settle(&mut app, 100);

    // The gutter's + on hover bookmarks that one line.
    app.hover("id:gutter-11").unwrap();
    settle(&mut app, 100);
    app.press("id:bm-add-11").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "bm-card-2") && has(&app, ": 11"), "+: {:?}", texts(&app));

    // "+ Add lines" on card 1: the blue strip, and B adds there until Esc.
    app.press("id:bm-1-target").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "target-strip") && has(&app, "Adding to"), "{:?}", texts(&app));
    app.press("id:gutter-5").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, ": 2–5") && has(&app, "Added to bookmark 1"), "B adds to the target: {:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 100);
    assert!(!shows(&app, "target-strip"), "Esc ends it");

    // A right click on a line offers Bookmark, and adding to each Bookmark in a submenu.
    app.right_click("id:gutter-12").unwrap();
    settle(&mut app, 100);
    let menu: Vec<String> = app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).collect();
    assert!(menu.iter().any(|l| l == "Bookmark  B") && menu.iter().any(|l| l.starts_with("Add to Bookmark > Bookmark 1")), "menu: {menu:?}");
    app.choose_menu_item("Bookmark  B").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "bm-card-3") && has(&app, ": 12"), "{:?}", texts(&app));

    // × removes a card; ⌘Z brings it back.
    app.press("id:bm-3-remove").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "bm-card-3") && has(&app, "Bookmark removed"));
    app.press("id:undo").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "bm-card-3"), "restored: {:?}", texts(&app));
    let _ = std::fs::remove_file(&path);
}
