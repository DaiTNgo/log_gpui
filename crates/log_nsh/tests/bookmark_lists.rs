//! Bookmarks lists and cards (headless, `nsh-testing`): a list is renamed in
//! place (double click on its tab, or "Rename…"; Enter keeps, Esc cancels,
//! empty is the default name) and keeps its name over a restart; a card's
//! right click moves it to another list ("Move to ▸", not there with one
//! list), ⌘Z puts it back; Close list moves the Bookmarks of the list to the
//! first list left, ⌘Z opens it again; the card's Δt; a click on a card's
//! line goes there; the lines stay as stored whatever columns show; ⋯ has
//! Copy as Markdown and Export lines… only. Its own test binary: the config
//! folder and the open path are per process. Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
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

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).collect()
}

/// Twelve lines a second apart; line 2 at 10:00:12.500 and line 4 at 10:00:14.900.
fn log() -> String {
    (1..=12)
        .map(|i| {
            let ms = match i {
                2 => 500,
                4 => 900,
                _ => 0,
            };
            format!("2026-12-08 10:00:{:02}.{ms:03} INFO api step {i}\n", 10 + i)
        })
        .collect()
}

fn start(log: &Path) -> Headless {
    log_nsh::set_open_path(Some(log.to_path_buf()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "12 lines"), "{:?}", texts(&app));
    app
}

/// Renames list `id` (its tab's test id) to `name` from its right-click menu, with Enter.
fn rename(app: &mut Headless, id: &str, name: &str) {
    app.right_click(&format!("id:{id}")).unwrap();
    settle(app, 100);
    app.choose_menu_item("Rename…").unwrap();
    settle(app, 150);
    let field = format!("id:{id}-rename");
    assert!(shows(app, &field), "{:?}", texts(app));
    app.clear(&field).unwrap();
    if !name.is_empty() {
        app.type_text(&field, name).unwrap();
    }
    app.submit(&field).unwrap();
    settle(app, 150);
}

#[test]
fn bookmark_lists_and_cards() {
    let root = std::env::temp_dir().join(format!("log_nsh_bm_lists_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("api.log");
    std::fs::write(&path, log()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    let mut app = start(&path);
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);

    // Lines 2–4: one card, its Δt after its time. Line 6 alone: no Δt.
    app.press("id:gutter-2").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:gutter-4").unwrap();
    app.hold_keys("shift", false).unwrap();
    app.press_key("b").unwrap();
    app.press("id:gutter-6").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, ": 2–4") && has(&app, ": 6"), "{:?}", texts(&app));
    assert!(has(&app, "10:00:12 · 2.4 s"), "Δt: {:?}", texts(&app));
    assert!(has(&app, "10:00:16") && !texts(&app).iter().any(|t| t.starts_with("10:00:16 ·")), "one line, no Δt: {:?}", texts(&app));

    // A click on a line of a card goes to it; there is no separate jump button.
    app.press("id:bm-1-line-3").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "3 of 12"), "{:?}", texts(&app));
    assert!(!shows(&app, "label:Go to this line in the view"));

    // The lines of a card are as stored: hiding LEVEL leaves "INFO" in them.
    assert!(shows(&app, "id:bm-1-line-3 >> text:/INFO api step 3/"), "{:?}", texts(&app));
    app.right_click("id:columns-head-level").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Hide column").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:columns-head-level"), "hidden");
    assert!(shows(&app, "id:bm-1-line-3 >> text:/INFO api step 3/"), "{:?}", texts(&app));
    app.press_key("mod+z").unwrap();
    settle(&mut app, 200);

    // ⋯: Copy as Markdown and Export lines…, no Open in new tab.
    app.press("id:bm-more").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Copy as Markdown", "Export lines…"]);
    app.close_menu().unwrap();

    // One list: a card's right click has no Move to; Close list is dimmed.
    app.right_click("id:bm-card-1 >> nth=0").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Remove bookmark"]);
    app.close_menu().unwrap();
    app.right_click("id:fp-bookmarks").unwrap();
    settle(&mut app, 100);
    let entries = app.menu().unwrap_or_default();
    assert!(entries.iter().any(|e| e.label == "Close list" && e.disabled), "{:?}", menu(&app));
    app.close_menu().unwrap();

    // A second list; a double click on its tab name edits it, Enter keeps it.
    app.press("id:new-bookmarks").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Bookmarks 2") && shows(&app, "id:bm-empty"), "{:?}", texts(&app));
    app.press("id:fp-bookmarks-2").unwrap();
    app.press("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:fp-bookmarks-2-rename"), "double click: {:?}", texts(&app));
    app.clear("id:fp-bookmarks-2-rename").unwrap();
    app.type_text("id:fp-bookmarks-2-rename", "db timeout").unwrap();
    app.submit("id:fp-bookmarks-2-rename").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "db timeout") && !has(&app, "Bookmarks 2") && !shows(&app, "id:fp-bookmarks-2-rename"), "{:?}", texts(&app));
    // Esc: the name stays.
    app.right_click("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Rename…").unwrap();
    settle(&mut app, 150);
    app.clear("id:fp-bookmarks-2-rename").unwrap();
    app.type_text("id:fp-bookmarks-2-rename", "abc").unwrap();
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "db timeout") && !has(&app, "abc") && !shows(&app, "id:fp-bookmarks-2-rename"), "Esc: {:?}", texts(&app));
    // Empty: the default name.
    rename(&mut app, "fp-bookmarks-2", "");
    assert!(has(&app, "Bookmarks 2") && !has(&app, "db timeout"), "{:?}", texts(&app));
    rename(&mut app, "fp-bookmarks-2", "db timeout");
    assert!(has(&app, "db timeout"), "{:?}", texts(&app));

    // Move to ▸ db timeout: the card goes to the end of that list; ⌘Z puts it back.
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 150);
    app.right_click("id:bm-card-1 >> nth=0").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Move to > db timeout", "Remove bookmark"]);
    app.choose_menu_item("Move to > db timeout").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Moved to db timeout") && has(&app, ": 6") && !has(&app, ": 2–4") && !shows(&app, "id:bm-card-2"), "{:?}", texts(&app));
    app.press_key("mod+z").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, ": 2–4") && shows(&app, "id:bm-card-2"), "back in its place: {:?}", texts(&app));
    assert!(has(&app, "10:00:12 · 2.4 s"), "card 1 again: {:?}", texts(&app));
    // Both to db timeout, in order.
    for _ in 0..2 {
        app.right_click("id:bm-card-1 >> nth=0").unwrap();
        settle(&mut app, 100);
        app.choose_menu_item("Move to > db timeout").unwrap();
        settle(&mut app, 200);
    }
    assert!(shows(&app, "id:bm-empty"), "{:?}", texts(&app));
    app.press("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, ": 2–4") && has(&app, ": 6") && shows(&app, "id:bm-card-2"), "{:?}", texts(&app));

    // Close list on db timeout: its two Bookmarks go to the end of Bookmarks.
    app.right_click("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Close list").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Moved 2 bookmarks to Bookmarks") && !shows(&app, "id:fp-bookmarks-2"), "{:?}", texts(&app));
    assert!(has(&app, ": 2–4") && has(&app, ": 6") && shows(&app, "id:bm-card-2"), "in Bookmarks: {:?}", texts(&app));
    // ⌘Z opens it again, with its name and its Bookmarks.
    app.press_key("mod+z").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:fp-bookmarks-2") && has(&app, "db timeout"), "{:?}", texts(&app));
    app.press("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, ": 2–4") && has(&app, ": 6"), "{:?}", texts(&app));
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:bm-empty"), "{:?}", texts(&app));

    // An empty list closes at once.
    app.press("id:new-bookmarks").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:fp-bookmarks-3"), "{:?}", texts(&app));
    app.hover("id:fp-bookmarks-3").unwrap();
    settle(&mut app, 100);
    app.press("id:bm-list-3-close").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:fp-bookmarks-3") && has(&app, "Bookmarks list closed"), "{:?}", texts(&app));

    // The name is kept over a restart.
    drop(app);
    let mut app = start(&path);
    if !shows(&app, "id:fp-bookmarks-2") {
        app.press_key("mod+shift+b").unwrap();
        settle(&mut app, 200);
    }
    assert!(shows(&app, "id:fp-bookmarks-2") && has(&app, "db timeout"), "kept: {:?}", texts(&app));
    let kept = std::fs::read_to_string(root.join("cfg/bottom_tabs.tsv")).unwrap_or_default();
    assert!(kept.contains("name\t2\tdb timeout"), "{kept}");

    let _ = std::fs::remove_dir_all(&root);
}
