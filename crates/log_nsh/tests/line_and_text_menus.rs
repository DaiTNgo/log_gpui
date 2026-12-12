//! The Line Menu and the Selection Menu (headless, `nsh-testing`): a right
//! click on a line opens the Line Menu on it, or on the lines selected in
//! the gutter when it is one of them (Copy line / Copy N lines, Bookmark,
//! "Add to Bookmark ▸" once there is one, no Log Format…); text can be
//! selected in any cell and painted there (M), the Inspector painting the
//! same characters; ⌘C copies the selected text, else the selected lines.
//! Its own test binary (the open path is one per process). Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::time::Duration;

fn line(i: usize) -> String {
    let level = if i == 4 { "error" } else { "info" };
    format!(r#"{{"ts":"2026-12-08T10:00:{i:02}Z","level":"{level}","msg":"api step {i}","user":"bob{i}"}}"#)
}

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).collect()
}

fn clipboard(app: &Headless) -> String {
    app.screen().clipboard().unwrap_or_default().to_string()
}

/// Selects text in a cell: from its middle back to its start.
fn select_in(app: &mut Headless, id: &str) -> String {
    app.drag(&format!("id:{id}"), point(Points(-1000.0), Points(0.0)), Default::default()).unwrap();
    settle(app, 100);
    app.press_key("mod+c").unwrap();
    settle(app, 50);
    clipboard(app)
}

#[test]
fn line_menu_selection_menu_and_copy() {
    let log: String = (1..=12).map(|i| line(i) + "\n").collect();
    let path = std::env::temp_dir().join(format!("log_nsh_menus_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(log.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_menus_cfg_{}", std::process::id()))) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "12 lines"), "{:?}", texts(&app));

    // Nothing selected, no Bookmark yet: Copy line and Bookmark, on the line clicked.
    app.right_click("id:msg-7").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Copy line", "Bookmark  B"]);
    app.choose_menu_item("Copy line").unwrap();
    settle(&mut app, 100);
    assert_eq!(clipboard(&app), line(7));

    // Lines 2–4 selected, a right click on 3: the menu is on all three.
    app.press("id:gutter-2").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:gutter-4").unwrap();
    app.hold_keys("shift", false).unwrap();
    app.right_click("id:msg-3").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app)[0], "Copy 3 lines");
    app.choose_menu_item("Copy 3 lines").unwrap();
    settle(&mut app, 100);
    assert_eq!(clipboard(&app), [line(2), line(3), line(4)].join("\n"));

    // A right click outside them: the selection becomes that line alone.
    app.right_click("id:msg-9").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app)[0], "Copy line");
    app.choose_menu_item("Bookmark  B").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Bookmarked"), "{:?}", texts(&app));

    // Now "Add to Bookmark ▸": the last used first, with ⇧B; no Log Format….
    app.press("id:gutter-2").unwrap();
    app.right_click("id:msg-2").unwrap();
    settle(&mut app, 100);
    let m = menu(&app);
    assert_eq!(m, vec!["Copy line", "Bookmark  B", "Add to Bookmark > Bookmark 1  ⇧B"]);
    assert!(!m.iter().any(|l| l.contains("Log Format")), "{m:?}");
    app.choose_menu_item("Add to Bookmark > Bookmark 1  ⇧B").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Added to bookmark 1"), "{:?}", texts(&app));
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);
    assert!(texts(&app).iter().any(|t| t.starts_with(": 2") && t.ends_with('9')), "line 2 joined Bookmark 1: {:?}", texts(&app));

    // ⌘C on lines picked apart: those two only.
    app.press("id:gutter-4").unwrap();
    app.hold_keys("mod", true).unwrap();
    app.press("id:gutter-6").unwrap();
    app.hold_keys("mod", false).unwrap();
    app.press_key("mod+c").unwrap();
    settle(&mut app, 100);
    assert_eq!(clipboard(&app), [line(4), line(6)].join("\n"));

    // A click without a drag in a narrow cell makes its line the current one, selecting no text.
    app.press("id:cell-level-9").unwrap();
    settle(&mut app, 100);
    // The Line Selection stays, so the status bar shows its Δt (line-time-deltas).
    assert!(texts(&app).iter().any(|t| t.starts_with("2 lines · Δt")), "{:?}", texts(&app));
    app.press_key("mod+c").unwrap();
    settle(&mut app, 50);
    assert_eq!(clipboard(&app), [line(4), line(6)].join("\n"), "no text was selected: ⌘C still copies the lines");
    // Esc ends the Line Selection: the status bar names the current line, the one clicked.
    app.press_key("escape").unwrap();
    settle(&mut app, 50);
    assert!(has(&app, "9 of 12"), "{:?}", texts(&app));

    // Text selected in a cell wins over the selected lines.
    let picked = select_in(&mut app, "msg-10");
    assert!(!picked.is_empty() && !picked.contains('\n') && line(10).contains(&picked), "{picked:?}");

    // Text in the LEVEL cell: M paints a Marker there, and the Inspector paints the same characters.
    let picked = select_in(&mut app, "cell-level-4");
    assert!(!picked.is_empty() && "error".starts_with(&picked), "{picked:?}");
    app.press_key("m").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Marked"), "M in LEVEL: {:?}", texts(&app));
    app.press("id:gutter-4").unwrap();
    app.press_key("mod+i").unwrap();
    settle(&mut app, 200);
    // The Inspector's text alone has the whole line: what starts at the Marker is painted, what follows it is not.
    let raw = line(4);
    let at = raw.find("error").unwrap();
    let bg = |app: &Headless, from: usize| app.screen().span_style(&format!("text:{}", &raw[from..])).unwrap().background;
    assert!(bg(&app, at).is_some(), "the Inspector paints the Marker");
    assert!(bg(&app, at + picked.len()).is_none(), "only on {picked:?}");
    assert!(bg(&app, at - 4).is_none(), "not before it");

    // A field of the line as a column: its text is painted where it is in the line.
    app.press("id:panel-columns").unwrap();
    settle(&mut app, 200);
    app.press("id:col-det-user").unwrap();
    settle(&mut app, 200);
    let picked = select_in(&mut app, "cell-user-4");
    assert!(!picked.is_empty() && "bob4".starts_with(&picked), "{picked:?}");
    app.press_key("m").unwrap();
    settle(&mut app, 200);
    let at = raw.find("bob4").unwrap();
    assert!(bg(&app, at).is_some(), "the Inspector paints the field's Marker: {:?}", texts(&app));
    assert!(bg(&app, at + picked.len()).is_none(), "only on {picked:?}");
    let _ = std::fs::remove_file(&path);
}
