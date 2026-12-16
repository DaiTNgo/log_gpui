//! The Filter and Highlights panels of the right dock (headless, `nsh-testing`);
//! Highlight Rules edited in place, recolored, reordered (the rule on top
//! wins), undone, and shared by every Log Space of the Project across a restart:
//! a file of its own, so it sits in its own test binary (the open path is one
//! per process).

use log_core::palette::{HighlightColor, Hue, Shade, Tone};
use nsh_core::color::rgb;
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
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

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

/// The rows the Focus Tab lists, by line number.
fn listed(app: &Headless) -> Vec<usize> {
    (1..=5).filter(|n| shows(app, &format!("fp-row-{n}"))).collect()
}

fn wait_listed(app: &mut Headless, want: &[usize]) {
    for _ in 0..60 {
        if listed(app) == want {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("listed {:?}, not {want:?}: {:?}", listed(app), texts(app));
}

/// The Filter panel's head says "paused" (and nothing else while the Filter runs).
fn says_paused(app: &Headless) -> bool {
    has(app, "paused")
}

/// The texts that are only a number.
fn numbers(app: &Headless) -> Vec<String> {
    let mut v: Vec<String> = texts(app).into_iter().filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == ' ')).collect();
    v.sort();
    v
}

/// No count of conditions or of lines in the Filter panel.
fn no_counts(app: &Headless) {
    let t = texts(app);
    assert!(!t.iter().any(|x| x.contains("condition") || x.starts_with("Focus Pane:")), "{t:?}");
}

fn y(app: &Headless, sel: &str) -> f32 {
    app.screen().layout(sel).unwrap().unwrap_or_else(|| panic!("{sel} not shown")).bounds.origin.y.0
}

fn bounds(app: &Headless, sel: &str) -> (f32, f32, f32, f32) {
    let b = app.screen().layout(sel).unwrap().unwrap_or_else(|| panic!("{sel} not shown")).bounds;
    (b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0)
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

// A painted row shows its rule's Highlight Palette swatch at `filter_hl::ROW_ALPHA` (45%) over white.
const WHITE: u32 = 0xFFFFFFFF;

fn row_paint(hue: Hue) -> u32 {
    let swatch = HighlightColor::palette(hue, Shade::Medium).rgb(Tone::Light);
    ((u32::from(rgb(0xFFFFFF).blend(rgb(swatch).alpha(0.45))) >> 8) << 8) | 0xFF
}

/// A JSON log with LEVEL, and a field (region) the first log has not.
const JSON: &str = r#"{"time":"2026-12-08T10:00:01.000Z","level":"INFO","msg":"order placed","region":"eu"}
{"time":"2026-12-08T10:00:02.000Z","level":"ERROR","msg":"order failed","region":"us"}
"#;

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

fn start() -> Headless {
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1200.0), height: Points(800.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    app
}

/// A double click on a rule's condition.
fn double_click(app: &mut Headless, id: &str) {
    app.press(id).unwrap();
    app.press(id).unwrap();
    settle(app, 100);
}

#[test]
fn filters_by_time_and_level_and_paints_rows_with_highlight_rules() {
    let path = std::env::temp_dir().join(format!("log_nsh_filter_hl_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    let cfg = std::env::temp_dir().join(format!("log_nsh_cfg_fh_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cfg);
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut app = start();
    println!("START {:?}", texts(&app));
    assert!(has(&app, "5 lines"), "{:?}", texts(&app));
    // No Filter: no hint, no "Clear all", no ×, nothing in the head, no count at the end.
    assert!(!has(&app, "No conditions") && !has(&app, "any"), "{:?}", texts(&app));
    assert!(!shows(&app, "filter-clear-all") && !shows(&app, "time-clear") && !shows(&app, "filter-pass"), "{:?}", texts(&app));
    assert!(!says_paused(&app), "{:?}", texts(&app));
    // The lines that pass are read in the Bottom View (it lists none while no Filter and no Search is on).
    app.press_key("mod+j").unwrap();
    wait_listed(&mut app, &[]);

    // Where things are before the first condition: nothing below moves when it comes (ticket 18).
    let (by_column, time_to) = (y(&app, "id:filter-by-column"), bounds(&app, "id:time-to"));

    // Time range: a clock (on the file's day), then -15m back from the newest line (10:20:00).
    type_in(&mut app, "id:time-from", "10:00:04");
    wait_listed(&mut app, &[3, 4, 5]);
    no_counts(&app);
    assert!(shows(&app, "filter-clear-all") && shows(&app, "time-clear"), "{:?}", texts(&app));
    assert_eq!(y(&app, "id:filter-by-column"), by_column, "nothing below moves");
    assert_eq!(bounds(&app, "id:time-to"), time_to, "the × of the Time Range does not narrow the fields");
    type_in(&mut app, "id:time-from", "-15m");
    wait_listed(&mut app, &[5]);
    type_in(&mut app, "id:time-from", "2026-12-08 10:00:02");
    type_in(&mut app, "id:time-to", "10:00:06");
    wait_listed(&mut app, &[2, 3]);
    no_counts(&app);
    // × of the Time Range: both fields empty, every line; ⌘Z puts it back.
    app.press("id:time-clear").unwrap();
    wait_listed(&mut app, &[]);
    assert_eq!(app.screen().input_text("id:time-from"), Ok(Some("")));
    assert_eq!(app.screen().input_text("id:time-to"), Ok(Some("")));
    assert!(!shows(&app, "time-clear") && !shows(&app, "filter-clear-all"), "{:?}", texts(&app));
    wait_until(&mut app, "no condition", |a| !shows(a, "filter-clear-all"));
    app.press_key("mod+z").unwrap();
    wait_listed(&mut app, &[2, 3]);
    assert_eq!(app.screen().input_text("id:time-from"), Ok(Some("2026-12-08 10:00:02")));
    assert_eq!(app.screen().input_text("id:time-to"), Ok(Some("10:00:06")));
    // Only To: the × still shows, and clears it.
    type_in(&mut app, "id:time-from", "");
    assert!(shows(&app, "time-clear"), "{:?}", texts(&app));
    app.press("id:time-clear").unwrap();
    wait_listed(&mut app, &[]);
    assert_eq!(app.screen().input_text("id:time-to"), Ok(Some("")));

    // LEVEL: its values are a checkbox and text, no count.
    wait_for_text(&mut app, "LEVEL");
    assert_eq!(app.screen().count("id:fsum-level").unwrap(), 0, "no summary text on the row");
    assert!(!has(&app, "any"), "no hint while nothing is ticked: {:?}", texts(&app));
    let before = numbers(&app);
    app.press("id:fcol-level").unwrap();
    wait_until(&mut app, "LEVEL open", |a| shows(a, "fval-level-error"));
    println!("LEVEL OPEN {:?}", texts(&app));
    assert_eq!(numbers(&app), before, "no count by a value: {:?}", texts(&app));
    assert!(!texts(&app).iter().any(|t| t.ends_with(" values")), "{:?}", texts(&app));
    // Most frequent first: INFO and ERROR (2 lines each) above WARN (1).
    assert!(y(&app, "id:fval-level-warn") > y(&app, "id:fval-level-info") && y(&app, "id:fval-level-warn") > y(&app, "id:fval-level-error"));
    app.press("id:fval-level-error").unwrap();
    wait_listed(&mut app, &[4, 5]);
    assert!(has(&app, "ERROR"), "{:?}", texts(&app));
    no_counts(&app);
    // A second press hides the value instead: the other lines.
    app.press("id:fval-level-error").unwrap();
    wait_listed(&mut app, &[1, 2, 3]);
    // The Filter never hides a row of the Parsed View.
    assert!(has(&app, "5 lines"), "{:?}", texts(&app));

    // Paused: the head says "paused", every line passes; Resume.
    app.press("id:filter-pause").unwrap();
    wait_for_text(&mut app, "paused");
    app.press("id:filter-pause").unwrap();
    wait_listed(&mut app, &[1, 2, 3]);
    assert!(!says_paused(&app), "{:?}", texts(&app));

    // Clear all: every condition and the Time Range go, the columns stay, ⌘Z puts it back.
    type_in(&mut app, "id:time-from", "10:00:02");
    wait_listed(&mut app, &[2, 3]);
    app.press("id:filter-clear-all").unwrap();
    wait_listed(&mut app, &[]);
    assert_eq!(app.screen().input_text("id:time-from"), Ok(Some("")));
    assert!(shows(&app, "fcol-level"), "the column stays: {:?}", texts(&app));
    assert!(!shows(&app, "fval-level-error"), "folded: {:?}", texts(&app));
    assert!(!has(&app, "any") && !has(&app, "not ERROR"), "nothing ticked: {:?}", texts(&app));
    assert!(!shows(&app, "filter-clear-all"), "{:?}", texts(&app));
    app.press_key("mod+z").unwrap();
    wait_listed(&mut app, &[2, 3]);
    assert_eq!(app.screen().input_text("id:time-from"), Ok(Some("10:00:02")));
    type_in(&mut app, "id:time-from", "");
    wait_listed(&mut app, &[1, 2, 3]);

    // Dock hidden, Filter still on: the status bar says "Filter", no number, and leads back to the panel.
    assert!(app.press("id:filter-chip").is_err(), "no chip while the Filter panel shows");
    app.press("id:hide-right-dock").unwrap();
    wait_for_text(&mut app, "Filter");
    assert!(!texts(&app).iter().any(|t| t.starts_with("Filter ·")), "{:?}", texts(&app));
    app.press("id:filter-chip").unwrap();
    wait_for_text(&mut app, "Time");
    assert!(!shows(&app, "filter-chip"), "chip gone with the panel up: {:?}", texts(&app));
    // Paused: "Filter paused".
    app.press("id:filter-pause").unwrap();
    app.press("id:panel-highlights").unwrap();
    wait_for_text(&mut app, "Filter paused");
    app.press("id:panel-filter").unwrap();
    app.press("id:filter-pause").unwrap();
    // Another panel up: the chip shows too.
    app.press("id:panel-highlights").unwrap();
    wait_for_text(&mut app, "Filter");
    assert!(shows(&app, "filter-chip") && !has(&app, "Filter paused"), "{:?}", texts(&app));

    let (orange, green, blue, purple) = (row_paint(Hue::Orange), row_paint(Hue::Green), row_paint(Hue::Blue), row_paint(Hue::Purple));
    // Highlights: LEVEL = ERROR paints rows 4 and 5 in the first color.
    assert!(has(&app, "0 on"), "{:?}", texts(&app));
    app.press("id:hl-new").unwrap();
    type_in(&mut app, "id:hl-new-input", "LEVEL = ERROR");
    app.press("id:hl-add").unwrap();
    wait_for_text(&mut app, "1 on");
    assert!(has(&app, "LEVEL = ERROR"), "{:?}", texts(&app));
    wait_for_bg(&mut app, 3, orange);
    wait_for_bg(&mut app, 4, orange);
    assert_eq!(background(&app, 0), Some(WHITE));

    // Words to find, in the fourth color: "cache miss" paints row 3.
    app.press("id:hl-new").unwrap();
    app.press("id:hl-color-3").unwrap();
    type_in(&mut app, "id:hl-new-input", "cache miss");
    app.press("id:hl-add").unwrap();
    wait_for_text(&mut app, "2 on");
    wait_for_bg(&mut app, 2, blue);

    // A rule switched off paints nothing; removed, it leaves the list.
    app.press("id:hl-rule-1").unwrap();
    wait_for_text(&mut app, "1 on");
    wait_for_bg(&mut app, 3, WHITE);
    app.press("id:hl-remove-2").unwrap();
    wait_for_text(&mut app, "0 on");
    wait_for_bg(&mut app, 2, WHITE);
    assert!(!shows(&app, "hl-rule-2"), "{:?}", texts(&app));

    // A rule that cannot be read says why.
    app.press("id:hl-new").unwrap();
    type_in(&mut app, "id:hl-new-input", "(open");
    let first_rule = y(&app, "id:hl-row-1");
    app.press("id:hl-add").unwrap();
    app.wait(Duration::from_millis(100)).unwrap();
    assert_eq!(app.screen().count("id:hl-error").unwrap(), 1, "{:?}", texts(&app));
    assert_eq!(y(&app, "id:hl-row-1"), first_rule, "the error takes the room kept for it");
    app.press("id:hl-new").unwrap();

    // ---- Order: two rules match rows 4 and 5; the one on top wins.
    let no_rule_numbers = numbers(&app);
    app.press("id:hl-rule-1").unwrap();
    wait_for_bg(&mut app, 3, orange);
    app.press("id:hl-new").unwrap();
    app.press("id:hl-color-3").unwrap();
    type_in(&mut app, "id:hl-new-input", "failed");
    app.press("id:hl-add").unwrap();
    wait_for_text(&mut app, "failed");
    // The new rule is last in the list.
    assert!(y(&app, "id:hl-row-3") > y(&app, "id:hl-row-1"));
    settle(&mut app, 300);
    assert_eq!(background(&app, 3), Some(orange));
    assert_eq!(background(&app, 4), Some(orange));
    // No count by a rule.
    assert_eq!(numbers(&app), no_rule_numbers, "no count: {:?}", texts(&app));
    // Held over the first rule: shows drop line + native drag preview (nsh 0.10.0); Esc cancels.
    app.drag_and_hold("id:hl-grip-3", point(Points(0.0), Points(-26.0)), Default::default()).unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "hl-drop-1") && shows(&app, "hl-drag-preview"), "drop line and preview while dragging: {:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 100);
    assert!(!shows(&app, "hl-drop-1") && !shows(&app, "hl-drag-preview"), "Esc cancels rule drag");
    app.drop_held().unwrap();
    settle(&mut app, 100);
    assert!(y(&app, "id:hl-row-3") > y(&app, "id:hl-row-1"), "order unchanged after Esc");

    // Dragged above the first: it wins; ⌘Z puts the order back.
    app.drag("id:hl-grip-3", point(Points(0.0), Points(-26.0)), Default::default()).unwrap();
    wait_for_bg(&mut app, 3, blue);
    wait_for_bg(&mut app, 4, blue);
    assert!(y(&app, "id:hl-row-3") < y(&app, "id:hl-row-1"));
    app.press_key("mod+z").unwrap();
    wait_for_bg(&mut app, 3, orange);
    assert!(y(&app, "id:hl-row-3") > y(&app, "id:hl-row-1"));
    // A drag from the switch moves nothing.
    app.drag("id:hl-rule-3", point(Points(0.0), Points(-26.0)), Default::default()).unwrap();
    settle(&mut app, 200);
    assert!(y(&app, "id:hl-row-3") > y(&app, "id:hl-row-1"));

    // ---- Color: the rule's swatch shows the colors; one picked repaints its rows; ⌘Z.
    app.press("id:hl-swatch-1").unwrap();
    wait_until(&mut app, "swatches", |a| shows(a, "hl-recolor-1-4"));
    app.press("id:hl-recolor-1-4").unwrap();
    wait_for_bg(&mut app, 3, purple);
    assert!(!shows(&app, "hl-recolor-1"), "closed once picked");
    app.press_key("mod+z").unwrap();
    wait_for_bg(&mut app, 3, orange);
    // Esc closes the swatches.
    app.press("id:hl-swatch-1").unwrap();
    wait_until(&mut app, "swatches", |a| shows(a, "hl-recolor-1"));
    app.press_key("escape").unwrap();
    wait_until(&mut app, "swatches closed", |a| !shows(a, "hl-recolor-1"));

    // ---- Editing in place: a double click opens the condition in a field.
    assert_eq!(app.screen().count("label:Double-click to edit").unwrap(), 2);
    double_click(&mut app, "id:hl-text-1");
    wait_until(&mut app, "field", |a| shows(a, "hl-edit-input"));
    assert_eq!(app.screen().input_text("id:hl-edit-input"), Ok(Some("LEVEL = ERROR")));
    type_in(&mut app, "id:hl-edit-input", "LEVEL = WARN");
    app.submit("id:hl-edit-input").unwrap();
    wait_for_text(&mut app, "LEVEL = WARN");
    assert!(!shows(&app, "hl-edit-input") && !has(&app, "LEVEL = ERROR"), "{:?}", texts(&app));
    // Same place, same color; WARN painted, the ERROR rows now the second rule's.
    assert!(y(&app, "id:hl-row-1") < y(&app, "id:hl-row-3"));
    wait_for_bg(&mut app, 2, orange);
    wait_for_bg(&mut app, 3, blue);
    app.press_key("mod+z").unwrap();
    wait_for_text(&mut app, "LEVEL = ERROR");
    wait_for_bg(&mut app, 3, orange);
    wait_for_bg(&mut app, 2, WHITE);
    // Esc leaves the rule as it was.
    double_click(&mut app, "id:hl-text-1");
    wait_until(&mut app, "field", |a| shows(a, "hl-edit-input"));
    type_in(&mut app, "id:hl-edit-input", "LEVEL = INFO");
    app.press_key("escape").unwrap();
    wait_until(&mut app, "field closed", |a| !shows(a, "hl-edit-input"));
    assert!(has(&app, "LEVEL = ERROR") && !has(&app, "LEVEL = INFO"), "{:?}", texts(&app));
    // Emptied: the field stays open and says why; the rule is unchanged.
    double_click(&mut app, "id:hl-text-1");
    wait_until(&mut app, "field", |a| shows(a, "hl-edit-input"));
    type_in(&mut app, "id:hl-edit-input", "");
    let next_rule = y(&app, "id:hl-row-3");
    app.submit("id:hl-edit-input").unwrap();
    wait_until(&mut app, "why", |a| shows(a, "hl-edit-error"));
    assert_eq!(y(&app, "id:hl-row-3"), next_rule, "the error takes the room kept for it");
    assert!(shows(&app, "hl-edit-input") && shows(&app, "hl-row-1"), "{:?}", texts(&app));
    app.press_key("escape").unwrap();
    wait_until(&mut app, "field closed", |a| !shows(a, "hl-edit-input"));
    assert!(has(&app, "LEVEL = ERROR"), "{:?}", texts(&app));
    wait_for_bg(&mut app, 3, orange);

    // ---- Removed with the ×: ⌘Z brings it back at its place.
    app.press("id:hl-remove-3").unwrap();
    wait_until(&mut app, "removed", |a| !shows(a, "hl-row-3"));
    app.press_key("mod+z").unwrap();
    wait_until(&mut app, "back", |a| shows(a, "hl-row-3"));
    assert!(y(&app, "id:hl-row-3") > y(&app, "id:hl-row-1"));

    // ---- Another Log Space: it starts with no rules (no Template to follow); the first keeps its own.
    let json = std::env::temp_dir().join(format!("log_nsh_filter_hl_{}.json.log", std::process::id()));
    std::fs::write(&json, JSON).unwrap();
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &json.display().to_string()).unwrap();
    settle(&mut app, 200);
    app.submit("id:pk-input").unwrap();
    wait_for_text(&mut app, "2 lines");
    app.press("id:panel-highlights").unwrap();
    wait_for_text(&mut app, "0 on");
    assert!(!has(&app, "LEVEL = ERROR") && !has(&app, "failed"), "{:?}", texts(&app));
    assert_eq!(background(&app, 1), Some(WHITE));
    // Its own rules: ERROR in the first color, then a rule on region, a field of these lines only.
    app.press("id:hl-new").unwrap();
    app.press("id:hl-color-0").unwrap();
    type_in(&mut app, "id:hl-new-input", "LEVEL = ERROR");
    app.press("id:hl-add").unwrap();
    wait_for_text(&mut app, "LEVEL = ERROR");
    wait_for_bg(&mut app, 1, orange);
    app.press("id:hl-new").unwrap();
    app.press("id:hl-color-2").unwrap();
    type_in(&mut app, "id:hl-new-input", "region = eu");
    app.press("id:hl-add").unwrap();
    wait_for_bg(&mut app, 0, green);
    assert!(app.screen().count("label:This Log Space has no column region").unwrap() == 0, "{:?}", texts(&app));
    // ---- The first Log Space keeps its rules and has none of the second's.
    app.press("id:tab-1").unwrap();
    wait_for_text(&mut app, "5 lines");
    wait_for_text(&mut app, "failed");
    assert!(!has(&app, "region = eu"), "{:?}", texts(&app));
    wait_for_bg(&mut app, 3, orange);
    assert_eq!(background(&app, 0), Some(WHITE));
    settle(&mut app, 900);
    drop(app);

    // ---- Reopened: each Log Space has its own rules back, in their order.
    log_nsh::set_open_path(None);
    let mut app = start();
    wait_for_text(&mut app, "5 lines");
    app.press("id:panel-highlights").unwrap();
    wait_for_text(&mut app, "failed");
    assert!(!has(&app, "region = eu"), "{:?}", texts(&app));
    wait_for_bg(&mut app, 3, orange);
    app.press("id:tab-2").unwrap();
    wait_for_text(&mut app, "2 lines");
    wait_for_text(&mut app, "region = eu");
    wait_for_bg(&mut app, 1, orange);
    wait_for_bg(&mut app, 0, green);
    drop(app);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&json);
    let _ = std::fs::remove_dir_all(&cfg);
}
