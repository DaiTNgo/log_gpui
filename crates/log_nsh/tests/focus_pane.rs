//! The Focus Tab of the Focus Pane (headless, `nsh-testing`): it lists the
//! lines passing Search and Filter, a stack trace after its line with "_" in
//! the other columns; a click goes to the line; Find paints its hits in the
//! pane, ↓ goes to the next, the funnel keeps only them (and marks the tab's
//! name); the bar's count; the three empty states; ⌘F where the keyboard is;
//! no pen: Search Highlight is switched in Settings; a Bookmark made here
//! gets the tab's note; "Bookmark all lines"; Search shared by every Focus
//! Tab, each with its own Find and Find Filter; the tabs' numbers, Duplicate
//! and Close; ⌘W closes the Log Space's tab, not a Focus Tab.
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
    wait_until(&mut app, "hint", |a| has(a, "Search above or add a Filter to list lines here"));
    assert!(listed(&app).is_empty());
    assert!(!shows(&app, "fp-find-filter-off"));
    // The Find bar: no pen (Search Highlight is a Setting).
    assert!(!shows(&app, "fp-pen"), "no Search Highlight switch in the Find bar");

    // Search for what no line has: not the hint, the second sentence.
    type_in(&mut app, "id:search", "zzzz");
    wait_until(&mut app, "none passes", |a| has(a, "No line passes the Filter and Search"));

    // Search "payment": its lines, line 2's stack trace after it with "_".
    type_in(&mut app, "id:search", "payment");
    wait_until(&mut app, "Search lists", |a| listed(a) == vec![1, 2, 3, 4, 5, 7, 8]);
    // No Find: the bar says how many lines the tab lists (the trace's included).
    wait_until(&mut app, "count", |a| has(a, "7 lines"));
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
    wait_until(&mut app, "count", |a| has(a, "4 lines"));

    // ⌘F with the keyboard in the Bottom View (a row was just clicked): the Find field.
    app.press_key("mod+f").unwrap();
    settle(&mut app, 150);
    app.press_key("q").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().input_text("id:fp-find").unwrap(), Some("q"), "the keyboard is in the Find field");
    assert_eq!(app.screen().input_text("id:search").unwrap(), Some("payment"));
    // ⌘F there again keeps the keyboard there (and selects the text, which
    // headless does not apply to an input's typing).
    app.press_key("mod+f").unwrap();
    settle(&mut app, 150);
    app.press_key("z").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().input_text("id:fp-find").unwrap(), Some("qz"));
    type_in(&mut app, "id:fp-find", "");
    // A line of the Main View clicked: ⌘F goes to Search.
    app.press("id:row-0").unwrap();
    settle(&mut app, 100);
    app.press_key("mod+f").unwrap();
    settle(&mut app, 150);
    app.press_key("q").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().input_text("id:search").unwrap(), Some("paymentq"), "the keyboard is in Search");
    assert_eq!(app.screen().input_text("id:fp-find").unwrap(), Some(""));
    type_in(&mut app, "id:search", "payment");
    wait_until(&mut app, "Search ∩ Filter again", |a| listed(a) == vec![2, 3, 4, 8]);
    app.press("id:fp-row-8").unwrap();
    wait_until(&mut app, "jump", |a| has(a, "8 of 8"));

    // Find "10.20.8.4": its hits painted in the pane only; ↓ goes from hit to hit.
    type_in(&mut app, "id:fp-find", "10.20.8.4");
    wait_until(&mut app, "Find paints", |a| span(a, "fp-2-find-0") && span(a, "fp-8-find-0"));
    assert!(!span(&app, "fp-3-find-0"));
    // (↓ in the field is the field's own key, which headless does not send to an input.)
    // Find, the Find Filter off: the find it is on among all of them (line 8 is the second).
    wait_until(&mut app, "find count", |a| has(a, "2 of 2"));
    app.press("id:fp-find-next").unwrap();
    wait_until(&mut app, "↓ wraps to line 2", |a| has(a, "2 of 8") && has(a, "1 of 2"));
    app.press("id:fp-find-next").unwrap();
    wait_until(&mut app, "↓ to line 8", |a| has(a, "8 of 8") && has(a, "2 of 2"));
    // The funnel keeps only the lines with a hit; the bar says how many of the listed.
    assert!(!shows(&app, "focus-tab-1-funnel"));
    app.press("id:fp-find-filter").unwrap();
    wait_until(&mut app, "Find Filter", |a| listed(a) == vec![2, 8]);
    wait_until(&mut app, "kept count", |a| has(a, "2 of 4 lines"));
    // ...and the tab's name has a funnel.
    assert!(shows(&app, "focus-tab-1-funnel"), "funnel on the tab's name");

    // The Find Filter keeps none: the third sentence, and its button turns the funnel off.
    type_in(&mut app, "id:fp-find", "zzzz");
    wait_until(&mut app, "Find keeps none", |a| has(a, "Find matches none of the 4 lines") && shows(a, "fp-find-filter-off"));
    app.press("id:fp-find-filter-off").unwrap();
    wait_until(&mut app, "funnel off", |a| listed(a) == vec![2, 3, 4, 8] && !shows(a, "fp-notice"));
    assert!(!shows(&app, "focus-tab-1-funnel"));
    type_in(&mut app, "id:fp-find", "10.20.8.4");
    app.press("id:fp-find-filter").unwrap();
    wait_until(&mut app, "Find Filter again", |a| listed(a) == vec![2, 8]);
    // Typed fast, with no pause between: only the last Find scans and
    // counts; the one before ("zzzz", which keeps none) never replaces it.
    app.clear("id:fp-find").unwrap();
    app.type_text("id:fp-find", "zzzz").unwrap();
    app.clear("id:fp-find").unwrap();
    app.type_text("id:fp-find", "timeout").unwrap();
    wait_until(&mut app, "last Find wins", |a| listed(a) == vec![2]);
    settle(&mut app, 400);
    assert_eq!(listed(&app), vec![2], "a stale Find replaced the last one");
    assert!(!shows(&app, "fp-notice"), "{:?}", texts(&app));
    type_in(&mut app, "id:fp-find", "10.20.8.4");
    wait_until(&mut app, "Find Filter again", |a| listed(a) == vec![2, 8]);
    // A wrong Find typed before the pause (an open bracket) stops nothing:
    // the valid Find typed just before still scans and counts.
    app.clear("id:fp-find").unwrap();
    app.type_text("id:fp-find", "timeout (").unwrap();
    wait_until(&mut app, "the valid Find before the wrong one", |a| listed(a) == vec![2]);
    type_in(&mut app, "id:fp-find", "10.20.8.4");
    wait_until(&mut app, "Find Filter again", |a| listed(a) == vec![2, 8]);

    // Search Highlight off in Settings › Log view: Search's matches are not
    // painted in the pane, Find's still are.
    assert!(span(&app, "fp-2-hit-0"), "Search paints in the pane");
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    app.press("id:set-page-log").unwrap();
    settle(&mut app, 200);
    app.press("id:set-searchHighlight").unwrap();
    settle(&mut app, 200);
    app.press("id:close-tab-page-settings").unwrap();
    wait_until(&mut app, "Search Highlight off", |a| shows(a, "fp-find") && !span(a, "fp-2-hit-0"));
    assert!(span(&app, "fp-2-find-0"), "Find stays yellow");
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    app.press("id:set-page-log").unwrap();
    settle(&mut app, 200);
    app.press("id:set-searchHighlight").unwrap();
    settle(&mut app, 200);
    app.press("id:close-tab-page-settings").unwrap();
    wait_until(&mut app, "Search Highlight on", |a| span(a, "fp-2-hit-0"));

    // Right click on the tab: Bookmark all lines makes one Bookmark of what it shows, with the note.
    app.right_click("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    let menu: Vec<String> = app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).collect();
    assert!(["Bookmark all lines", "Export lines…", "Left", "Right", "Open in new window", "Duplicate tab", "Close tab"].iter().all(|l| menu.iter().any(|m| m == l)), "menu: {menu:?}");
    assert!(!menu.iter().any(|m| m.contains("Float") || m == "Back to tab" || m == "Open in new tab"), "menu: {menu:?}");
    app.choose_menu_item("Bookmark all lines").unwrap();
    wait_until(&mut app, "bookmarked", |a| has(a, "Bookmarked all lines"));

    // The Bookmarks tab: the other tab's content hides.
    app.press("id:fp-bookmarks").unwrap();
    wait_until(&mut app, "Bookmarks tab", |a| shows(a, "bm-card-1"));
    assert!(!shows(&app, "fp-find"), "one tab at a time");
    assert!(has(&app, ": 2–8"), "{:?}", texts(&app));
    // Made with the Find Filter on: Search · the tab's Find · Filter.
    assert_eq!(app.screen().input_text("id:bm-1-note").unwrap(), Some("payment · 10.20.8.4 · ERROR"));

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
    // The Find Filter off: the Find is left out with its " · ".
    assert_eq!(app.screen().input_text("id:bm-2-note").unwrap(), Some("payment · ERROR"));
    assert!(has(&app, ": 2–4"), "{:?}", texts(&app));

    // With the Find Filter on, the tab's Find goes into the note, between Search and Filter.
    app.press("id:focus-tab-1").unwrap();
    wait_until(&mut app, "Focus again", |a| shows(a, "fp-find"));
    app.press("id:fp-find-filter").unwrap();
    wait_until(&mut app, "funnel on", |a| listed(a) == vec![2, 8]);
    app.press("id:fp-gutter-8").unwrap();
    app.press_key("b").unwrap();
    app.press("id:fp-bookmarks").unwrap();
    wait_until(&mut app, "card 3", |a| shows(a, "bm-card-3"));
    assert_eq!(app.screen().input_text("id:bm-3-note").unwrap(), Some("payment · 10.20.8.4 · ERROR"));
    app.press("id:focus-tab-1").unwrap();
    wait_until(&mut app, "Focus again", |a| shows(a, "fp-find"));

    // One Focus Tab: numbered too, so a second one never widens it.
    assert!(has(&app, "Focus Tab 1") && !has(&app, "Focus Tab 2"), "{:?}", texts(&app));

    // ⌘⇧F: a new Focus Tab, numbered with the first; its Find is empty and its
    // Find Filter off, so it lists what Search and Filter let through. Search
    // is the Log Space's: the field and the view's Matches stay.
    app.press_key("mod+shift+f").unwrap();
    wait_until(&mut app, "tab 2", |a| shows(a, "focus-tab-2") && listed(a) == vec![2, 3, 4, 8]);
    assert!(has(&app, "Focus Tab 1") && has(&app, "Focus Tab 2"), "{:?}", texts(&app));
    assert_eq!(app.screen().input_text("id:fp-find").unwrap(), Some(""));
    assert_eq!(app.screen().input_text("id:search").unwrap(), Some("payment"));
    assert!(span(&app, "hit-0-0"), "the view still paints Search's Matches");
    // Tab 1 is narrowed by its Find Filter, tab 2 is not.
    assert!(shows(&app, "focus-tab-1-funnel") && !shows(&app, "focus-tab-2-funnel"));
    // Tab 2's Find Filter on with no Find narrows nothing: no funnel.
    app.press("id:fp-find-filter").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "focus-tab-2-funnel"));
    app.press("id:fp-find-filter").unwrap();
    // Two tabs, two Finds with the Find Filter on: each lists its own on the same Search.
    type_in(&mut app, "id:fp-find", "refused");
    app.press("id:fp-find-filter").unwrap();
    wait_until(&mut app, "tab 2's Find Filter", |a| listed(a) == vec![8]);
    assert!(shows(&app, "focus-tab-1-funnel") && shows(&app, "focus-tab-2-funnel"));
    app.press("id:focus-tab-1").unwrap();
    wait_until(&mut app, "tab 1's Find Filter", |a| listed(a) == vec![2, 8]);
    assert_eq!(app.screen().input_text("id:fp-find").unwrap(), Some("10.20.8.4"));
    // Switching tabs leaves Search and the view's Matches as they were.
    assert_eq!(app.screen().input_text("id:search").unwrap(), Some("payment"));
    assert!(span(&app, "hit-0-0"), "the view still paints Search's Matches");
    // Search changed: every tab lists from the new one.
    type_in(&mut app, "id:search", "refused");
    wait_until(&mut app, "tab 1 on the new Search", |a| listed(a) == vec![8]);
    app.press("id:focus-tab-2").unwrap();
    wait_until(&mut app, "tab 2 on the new Search", |a| listed(a) == vec![8]);
    type_in(&mut app, "id:search", "payment");
    wait_until(&mut app, "tab 2 on payment again", |a| listed(a) == vec![8]);

    // Duplicate tab (tab 1): its Find, Regex and Find Filter come along as tab 3.
    app.right_click("id:focus-tab-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Duplicate tab").unwrap();
    wait_until(&mut app, "tab 3", |a| shows(a, "focus-tab-3") && listed(a) == vec![2, 8]);
    assert_eq!(app.screen().input_text("id:fp-find").unwrap(), Some("10.20.8.4"));
    assert!(has(&app, "Focus Tab 3"), "{:?}", texts(&app));

    // Close tabs 2 and 3 (from their menus): the one left has no number again,
    // and the next one made is 2.
    for n in [2, 3] {
        app.right_click(&format!("id:focus-tab-{n}")).unwrap();
        settle(&mut app, 100);
        app.choose_menu_item("Close tab").unwrap();
        wait_until(&mut app, "closed", |a| !shows(a, &format!("focus-tab-{n}")));
    }
    assert!(has(&app, "Focus Tab 1") && !has(&app, "Focus Tab 2"), "{:?}", texts(&app));
    app.press("id:focus-tab-1").unwrap();
    wait_until(&mut app, "tab 1", |a| listed(a) == vec![2, 8]);
    app.press("id:fp-find-filter").unwrap();
    wait_until(&mut app, "funnel off", |a| listed(a) == vec![2, 3, 4, 8]);

    // Copy in the pane's bar: the lines the tab shows.
    app.press("id:fp-copy").unwrap();
    settle(&mut app, 100);
    let clip = app.screen().clipboard().unwrap_or_default().to_string();
    assert_eq!(clip.lines().count(), 4, "{clip:?}");
    assert!(clip.contains("payment refused") && !clip.contains("disk full"), "{clip:?}");

    // ⌘W with the keyboard in the Bottom View closes the Log Space's tab, not a Focus Tab.
    app.press("id:fp-row-8").unwrap();
    settle(&mut app, 100);
    app.press_key("mod+w").unwrap();
    wait_until(&mut app, "the Log Space's tab closed", |a| !shows(a, "fp-find") && !shows(a, "row-0"));
    let _ = std::fs::remove_file(&path);
}
