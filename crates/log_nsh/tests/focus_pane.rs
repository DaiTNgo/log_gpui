//! The Focus Tab of the Focus Pane (headless, `nsh-testing`): it lists the
//! lines passing Search and Filter, a stack trace after its line with "_" in
//! the other columns; a click goes to the line; Find paints its hits in the
//! pane, ↓ goes to the next, the funnel keeps only them, the pen switches
//! Search's paint; a Bookmark made here gets the tab's note; "Bookmark all
//! lines", a new Focus Tab with its own Search, and the tabs switching.
//! Its own test binary (the open path is one per process). Needs the
//! `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::time::Duration;

const LOG: &str = "\
2026-12-08 10:00:01.000 INFO api payment started
2026-12-08 10:00:02.000 ERROR api payment timeout from 10.20.8.4
    at pay.Client.call(Client.java:42)
    at pay.Main.run(Main.java:7)
2026-12-08 10:00:03.000 WARN db payment slow 10.20.8.9
2026-12-08 10:00:04.000 ERROR db disk full
2026-12-08 10:00:05.000 INFO api payment done 10.20.8.4
2026-12-08 10:00:06.000 ERROR api payment refused 10.20.8.4
";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

/// A painted stretch of a line (a span, not a view).
fn span(app: &Headless, id: &str) -> bool {
    app.screen().span_style(&format!("id:{id}")).is_ok()
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits until `ok` holds (the lines are worked out off the UI thread).
fn wait_until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if ok(app) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{what}: {:?}", texts(app));
}

/// The rows the pane lists, by line number.
fn listed(app: &Headless) -> Vec<usize> {
    (1..=8).filter(|n| shows(app, &format!("fp-row-{n}"))).collect()
}

fn type_in(app: &mut Headless, id: &str, text: &str) {
    app.clear(id).unwrap();
    if !text.is_empty() {
        app.type_text(id, text).unwrap();
    }
    settle(app, 100);
}

#[test]
fn lists_search_and_filter_finds_and_bookmarks() {
    let path = std::env::temp_dir().join(format!("log_nsh_focus_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_fp_cfg_{}", std::process::id()))) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "8 lines"), "{:?}", texts(&app));

    // ⌘J shows the Bottom View on the Focus Tab; nothing narrows it yet: a hint, no lines.
    app.press_key("mod+j").unwrap();
    wait_until(&mut app, "hint", |a| has(a, "Type a Search Expression, or pick a Filter, to list lines here"));
    assert!(listed(&app).is_empty());

    // Search "payment": its lines, line 2's stack trace after it with "_".
    type_in(&mut app, "id:search", "payment");
    wait_until(&mut app, "Search lists", |a| listed(a) == vec![1, 2, 3, 4, 5, 7, 8]);
    assert!(texts(&app).iter().filter(|t| *t == "_").count() >= 6, "'_' in a trace's columns: {:?}", texts(&app));
    assert!(span(&app, "fp-2-hit-0"), "Search paints in the pane (the pen is on)");
    // The view above keeps every line.
    assert!(shows(&app, "row-5"), "the view keeps line 6");

    // Filter LEVEL = ERROR: Search ∩ Filter, the trace still after line 2.
    app.press("id:fcol-level").unwrap();
    wait_until(&mut app, "Filter panel", |a| shows(a, "fval-level-error"));
    app.press("id:fval-level-error").unwrap();
    wait_until(&mut app, "Search ∩ Filter", |a| listed(a) == vec![2, 3, 4, 8]);

    // A click on a line: the view and the Inspector go there.
    app.press("id:fp-row-8").unwrap();
    wait_until(&mut app, "jump", |a| has(a, "8 of 8"));

    // Find "10.20.8.4": its hits painted in the pane only; ↓ goes from hit to hit.
    type_in(&mut app, "id:fp-find", "10.20.8.4");
    wait_until(&mut app, "Find paints", |a| span(a, "fp-2-find-0") && span(a, "fp-8-find-0"));
    assert!(!span(&app, "fp-3-find-0"));
    // (↓ in the field is the field's own key, which headless does not send to an input.)
    app.press("id:fp-find-next").unwrap();
    wait_until(&mut app, "↓ wraps to line 2", |a| has(a, "2 of 8"));
    app.press("id:fp-find-next").unwrap();
    wait_until(&mut app, "↓ to line 8", |a| has(a, "8 of 8"));
    // The funnel keeps only the lines with a hit.
    app.press("id:fp-find-filter").unwrap();
    wait_until(&mut app, "Find Filter", |a| listed(a) == vec![2, 8]);
    // The pen off: Search's matches are not painted, Find's still are.
    app.press("id:fp-pen").unwrap();
    wait_until(&mut app, "pen off", |a| !span(a, "fp-2-hit-0"));
    assert!(span(&app, "fp-2-find-0"), "Find stays yellow");
    app.press("id:fp-pen").unwrap();

    // Right click on the tab: Bookmark all lines makes one Bookmark of what it shows, with the note.
    app.right_click("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    let menu: Vec<String> = app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).collect();
    assert!(["Bookmark all lines", "Split right", "Float", "Open in new window", "Duplicate tab", "Close tab"].iter().all(|l| menu.iter().any(|m| m == l)), "menu: {menu:?}");
    app.choose_menu_item("Bookmark all lines").unwrap();
    wait_until(&mut app, "bookmarked", |a| has(a, "Bookmarked all lines"));

    // The Bookmarks tab: the other tab's content hides.
    app.press("id:fp-bookmarks").unwrap();
    wait_until(&mut app, "Bookmarks tab", |a| shows(a, "bm-card-1"));
    assert!(!shows(&app, "fp-find"), "one tab at a time");
    assert!(has(&app, ": 2–8"), "{:?}", texts(&app));
    assert_eq!(app.screen().input_text("id:bm-1-note").unwrap(), Some("payment · ERROR"));

    // Back to the Focus Tab; ⌘J hides the Bottom View and shows it again on the same tab.
    app.press("id:focus-tab-1").unwrap();
    wait_until(&mut app, "Focus again", |a| shows(a, "fp-find") && !shows(a, "bm-card-1"));
    app.press_key("mod+j").unwrap();
    wait_until(&mut app, "hidden", |a| !shows(a, "fp-find") && !shows(a, "bookmarks"));
    app.press_key("mod+j").unwrap();
    wait_until(&mut app, "open", |a| shows(a, "fp-find"));

    // The gutter in the pane: select line 2, B: the Bookmark gets the tab's note.
    app.press("id:fp-find-filter").unwrap();
    wait_until(&mut app, "funnel off", |a| listed(a) == vec![2, 3, 4, 8]);
    app.press("id:fp-gutter-2").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:fp-gutter-4").unwrap();
    app.hold_keys("shift", false).unwrap();
    app.press_key("b").unwrap();
    wait_until(&mut app, "B", |a| has(a, "Bookmarked"));
    app.press("id:fp-bookmarks").unwrap();
    wait_until(&mut app, "card 2", |a| shows(a, "bm-card-2"));
    assert_eq!(app.screen().input_text("id:bm-2-note").unwrap(), Some("payment · ERROR"));
    assert!(has(&app, ": 2–4"), "{:?}", texts(&app));

    // ⌘⇧F (+ while the group is open): a new Focus Tab with its own, empty, Search; the Filter stays.
    app.press_key("mod+shift+f").unwrap();
    wait_until(&mut app, "tab 2", |a| shows(a, "focus-tab-2") && listed(a) == vec![2, 3, 4, 6, 8]);
    assert_eq!(app.screen().input_text("id:search").unwrap(), Some(""));
    // Tab 1 again: its Search comes back.
    app.press("id:focus-tab-1").unwrap();
    wait_until(&mut app, "tab 1's Search", |a| listed(a) == vec![2, 3, 4, 8]);
    assert_eq!(app.screen().input_text("id:search").unwrap(), Some("payment"));
    // Close tab 2 from its menu.
    app.right_click("id:focus-tab-2").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Close tab").unwrap();
    wait_until(&mut app, "closed", |a| !shows(a, "focus-tab-2"));

    // Copy in the pane's bar: the lines the tab shows.
    app.press("id:fp-copy").unwrap();
    settle(&mut app, 100);
    let clip = app.screen().clipboard().unwrap_or_default().to_string();
    assert_eq!(clip.lines().count(), 4, "{clip:?}");
    assert!(clip.contains("payment refused") && !clip.contains("disk full"), "{clip:?}");
    let _ = std::fs::remove_file(&path);
}
