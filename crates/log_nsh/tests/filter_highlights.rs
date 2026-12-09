//! The Filter and Highlights panels of the right dock (headless, `nsh-testing`):
//! a file of its own, so it sits in its own test binary (the open path is one
//! per process). Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:03.000 INFO api ready\n\
2026-12-08 10:00:05.000 WARN cache miss\n\
2026-12-08 10:00:09.000 ERROR billing charge failed\n\
2026-12-08 10:20:00.000 ERROR billing retry failed\n";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

/// Waits until `t` shows (the Filter and the paints are worked out off the UI thread).
fn wait_for_text(app: &mut Headless, t: &str) {
    for _ in 0..40 {
        if has(app, t) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{t:?} never showed: {:?}", texts(app));
}

fn type_in(app: &mut Headless, id: &str, text: &str) {
    app.clear(id).unwrap();
    if !text.is_empty() {
        app.type_text(id, text).unwrap();
    }
    app.wait(Duration::from_millis(100)).unwrap();
}

fn background(app: &Headless, row: usize) -> Option<u32> {
    app.screen().view_style(&format!("id:row-{row}")).unwrap().and_then(|s| s.background_color)
}

fn wait_for_bg(app: &mut Headless, row: usize, want: u32) {
    for _ in 0..40 {
        if background(app, row) == Some(want) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("row {row}: background {:08X?}, not {want:08X}", background(app, row));
}

const WHITE: u32 = 0xFFFFFFFF;

#[test]
fn filters_by_time_and_level_and_paints_rows_with_highlight_rules() {
    let path = std::env::temp_dir().join(format!("log_nsh_filter_hl_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_cfg_fh_{}", std::process::id()))) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1200.0), height: Points(800.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    println!("START {:?}", texts(&app));
    assert!(has(&app, "5 lines"), "{:?}", texts(&app));
    assert!(has(&app, "No conditions — every line shows"), "{:?}", texts(&app));
    wait_for_text(&mut app, "Focus Pane: every line (5)");

    // Time range: a clock (on the file's day), then -15m back from the newest line (10:20:00).
    type_in(&mut app, "id:time-from", "10:00:04");
    wait_for_text(&mut app, "1 condition on");
    wait_for_text(&mut app, "Focus Pane: 3 of 5 lines");
    type_in(&mut app, "id:time-from", "-15m");
    wait_for_text(&mut app, "Focus Pane: 1 of 5 lines");
    type_in(&mut app, "id:time-from", "2026-12-08 10:00:02");
    type_in(&mut app, "id:time-to", "10:00:06");
    // From and To make one condition, the Time Range.
    wait_for_text(&mut app, "Focus Pane: 2 of 5 lines");
    assert!(has(&app, "1 condition on"), "{:?}", texts(&app));
    type_in(&mut app, "id:time-from", "");
    type_in(&mut app, "id:time-to", "");
    wait_for_text(&mut app, "No conditions — every line shows");
    wait_for_text(&mut app, "Focus Pane: every line (5)");

    // LEVEL: its row summarizes the condition; Show only, then Hide.
    wait_for_text(&mut app, "LEVEL");
    assert_eq!(app.screen().count("id:fsum-level").unwrap(), 1);
    assert!(has(&app, "any"), "{:?}", texts(&app));
    app.press("id:fcol-level").unwrap();
    wait_for_text(&mut app, "Show only");
    println!("LEVEL OPEN {:?}", texts(&app));
    app.press("id:fval-level-error").unwrap();
    wait_for_text(&mut app, "1 condition on");
    wait_for_text(&mut app, "Focus Pane: 2 of 5 lines");
    assert!(has(&app, "ERROR"), "{:?}", texts(&app));
    app.press("id:fmode-level-hide").unwrap();
    wait_for_text(&mut app, "not ERROR");
    wait_for_text(&mut app, "Focus Pane: 3 of 5 lines");
    // The Filter never hides a row of the Parsed View.
    assert!(has(&app, "5 lines"), "{:?}", texts(&app));

    // Dock hidden, Filter still on: the status bar says so and leads back to the panel.
    assert!(app.press("id:filter-chip").is_err(), "no chip while the Filter panel shows");
    app.press("id:hide-right-dock").unwrap();
    wait_for_text(&mut app, "Filter · 1");
    app.press("id:filter-chip").unwrap();
    wait_for_text(&mut app, "1 condition on");
    assert!(!has(&app, "Filter · 1"), "chip gone with the panel up: {:?}", texts(&app));
    // Another panel up: the chip shows too.
    app.press("id:panel-highlights").unwrap();
    wait_for_text(&mut app, "Filter · 1");

    // Highlights: LEVEL = ERROR paints rows 4 and 5 in the first color.
    assert!(has(&app, "0 on"), "{:?}", texts(&app));
    app.press("id:hl-new").unwrap();
    type_in(&mut app, "id:hl-new-input", "LEVEL = ERROR");
    app.press("id:hl-add").unwrap();
    wait_for_text(&mut app, "1 on");
    assert!(has(&app, "LEVEL = ERROR"), "{:?}", texts(&app));
    wait_for_bg(&mut app, 3, 0xFFC98AFF);
    wait_for_bg(&mut app, 4, 0xFFC98AFF);
    assert_eq!(background(&app, 0), Some(WHITE));

    // Words to find, in the fourth color: "cache miss" paints row 3.
    app.press("id:hl-new").unwrap();
    app.press("id:hl-color-3").unwrap();
    type_in(&mut app, "id:hl-new-input", "cache miss");
    app.press("id:hl-add").unwrap();
    wait_for_text(&mut app, "2 on");
    wait_for_bg(&mut app, 2, 0xB9D5F5FF);

    // A rule switched off paints nothing; removed, it leaves the list.
    app.press("id:hl-rule-1").unwrap();
    wait_for_text(&mut app, "1 on");
    wait_for_bg(&mut app, 3, WHITE);
    app.press("id:hl-remove-2").unwrap();
    wait_for_text(&mut app, "0 on");
    wait_for_bg(&mut app, 2, WHITE);
    assert!(!has(&app, "cache miss") || texts(&app).iter().filter(|t| t.contains("cache miss")).count() <= 1, "{:?}", texts(&app));

    // A rule that cannot be read says why.
    app.press("id:hl-new").unwrap();
    type_in(&mut app, "id:hl-new-input", "(open");
    app.press("id:hl-add").unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    assert_eq!(app.screen().count("id:hl-error").unwrap(), 1, "{:?}", texts(&app));
    let _ = std::fs::remove_file(&path);
}
