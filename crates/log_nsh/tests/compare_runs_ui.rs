//! Compare (spec `log-compare`), headless (`nsh-testing`): "Compare…" on a
//! Log Space's row opens the picker; the Start Keyword cuts the log into
//! Runs, the right side is the latest Run with an ERROR and the left the
//! latest without; Compare opens a tab with the two Runs side by side, N goes
//! to the difference and says "1 / 1", ⏎ opens the line in the Log Space's
//! tab and the Compare tab stays; removing the Log Space closes the tab and
//! Undo brings it back. Its own test binary: no file comes from the command line.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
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

fn until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..100 {
        if ok(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("{what} never happened: {:?}", texts(app));
}

fn open(app: &mut Headless, what: &str) {
    app.press("id:open-files").unwrap();
    settle(app, 200);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", what).unwrap();
    settle(app, 300);
    app.press("id:pk-open").unwrap();
    settle(app, 1500);
}

const LOG: &str = "\
2026-12-08 10:00:00.000 INFO START checkout
2026-12-08 10:00:01.000 INFO cart loaded items=3
2026-12-08 10:00:02.000 INFO payment ok
2026-12-08 10:01:00.000 INFO START checkout
2026-12-08 10:01:01.000 INFO cart loaded items=3
2026-12-08 10:01:02.000 INFO payment ok
2026-12-08 10:02:00.000 INFO START checkout
2026-12-08 10:02:01.000 INFO cart loaded items=5
2026-12-08 10:02:03.000 ERROR vnpay timeout
";

#[test]
fn compare_two_runs_of_a_log() {
    let root = std::env::temp_dir().join(format!("log_nsh_compare_runs_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("checkout.log");
    std::fs::write(&file, LOG).unwrap();
    let cfg = root.join("cfg");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);

    open(&mut app, &file.display().to_string());
    until(&mut app, "checkout.log", |a| has(a, "9 lines") && shows(a, "id:tab-1"));

    // Compare… on the Log Space's row opens the picker, with the Log Space on both sides.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Compare…").unwrap();
    until(&mut app, "the picker", |a| shows(a, "id:compare-card"));
    assert!(has(&app, "Type a Start Keyword: a Run starts at each line that contains it"), "{:?}", texts(&app));

    // A keyword nothing contains says so; the right side follows the left's keyword.
    app.type_text("id:compare-left-keyword", "no such line").unwrap();
    until(&mut app, "no match", |a| has(a, "No line contains \"no such line\""));
    app.clear("id:compare-left-keyword").unwrap();
    app.type_text("id:compare-left-keyword", "START checkout").unwrap();
    until(&mut app, "three Runs", |a| shows(a, "id:compare-left-run-3") && shows(a, "id:compare-right-run-3") && !shows(a, "id:compare-left-run-4"));
    // The ERROR mark is on the third Run only.
    let all = texts(&app);
    let card = &all[all.iter().position(|t| t == "Compare Runs").unwrap()..];
    assert_eq!(card.iter().filter(|t| *t == "ERROR").count(), 2, "one mark in each list: {all:?}");

    app.press("id:compare-open").unwrap();
    until(&mut app, "the Compare tab", |a| shows(a, "id:compare-summary"));
    // The tab sits after the Log Space's, named by the two Runs (the defaults: #2 and #3).
    assert!(has(&app, "#2 \u{2194} #3"), "{:?}", texts(&app));
    let summary = texts(&app).into_iter().find(|t| t.starts_with("Differs from")).unwrap_or_else(|| panic!("{:?}", texts(&app)));
    assert!(summary.starts_with("Differs from +"), "{summary}");
    assert!(has(&app, "Run #2 · 2026-12-08 10:01:00.000 · 3 lines") || texts(&app).iter().any(|t| t.contains("Run #2")), "{:?}", texts(&app));
    assert!(shows(&app, "id:compare-legend"));

    // N chooses the difference and counts it.
    app.press_key("n").unwrap();
    until(&mut app, "1 / 1", |a| has(a, "1 / 1"));
    // ⏎ opens the line in the Log Space's tab; the Compare tab stays.
    app.press_key("enter").unwrap();
    until(&mut app, "the Log Space's tab", |a| !shows(a, "id:compare-summary"));
    assert!(shows(&app, "id:tab-1"), "{:?}", texts(&app));
    // The line of the difference (Run #2's "payment ok", line 6) is the selected one.
    until(&mut app, "line 6 selected", |a| has(a, "6 of 9"));
    let compare_tab = (0..20).map(|i| format!("id:tab-page-compare-{i}")).find(|s| shows(&app, s)).expect("the Compare tab stays");
    // Pressing its tab shows the comparison again, as it was.
    app.press(&compare_tab).unwrap();
    until(&mut app, "back on the Compare tab", |a| shows(a, "id:compare-summary") && has(a, "1 / 1"));

    // Swap sides: the Runs change places.
    app.press("id:compare-swap").unwrap();
    until(&mut app, "swapped", |a| has(a, "#3 \u{2194} #2"));

    // Removing the Log Space closes the tab; Undo brings it back.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Remove Log Space").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, &compare_tab), "the Compare tab closes with the Log Space: {:?}", texts(&app));
    app.press("id:undo").unwrap();
    until(&mut app, "the tab is back", |a| shows(a, &compare_tab));

    // A Run of more than 10,000 lines is cut, and the side says so.
    let big = root.join("big.log");
    let mut text = String::from("2026-12-08 12:00:00.000 INFO START big\n");
    for i in 0..10_050 {
        text += &format!("2026-12-08 12:00:01.000 INFO tick {i}\n");
    }
    text += "2026-12-08 12:00:02.000 INFO START big\n2026-12-08 12:00:03.000 INFO tick 1\n";
    std::fs::write(&big, text).unwrap();
    open(&mut app, &big.display().to_string());
    // The Compare tab took an id of the counter the Log Spaces share: the new row is the next one.
    until(&mut app, "big.log", |a| (2..10).any(|i| shows(a, &format!("id:space-{i}"))));
    let big_row = (2..10).map(|i| format!("id:space-{i}")).find(|s| shows(&app, s)).unwrap();
    app.right_click(&big_row).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Compare…").unwrap();
    until(&mut app, "the picker", |a| shows(a, "id:compare-card"));
    app.type_text("id:compare-left-keyword", "START big").unwrap();
    until(&mut app, "two Runs", |a| shows(a, "id:compare-left-run-2") && shows(a, "id:compare-right-run-2"));
    app.press("id:compare-left-run-1").unwrap();
    app.press("id:compare-right-run-2").unwrap();
    app.press("id:compare-open").unwrap();
    until(&mut app, "the cut notice", |a| has(a, "Cut at 10,000 lines — narrow the Filter"));
    assert!(shows(&app, "id:compare-cut-left") && !shows(&app, "id:compare-cut-right"), "{:?}", texts(&app));
    let _ = std::fs::remove_dir_all(&root);
}
