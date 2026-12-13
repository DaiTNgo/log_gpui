//! Rows as shipped carry no test ids (ticket 01 of `.scratch/row-draw-cost`):
//! with `probe::without_row_ids` (what a build without `testing` does), a
//! Main View row and a Focus Pane row with Search Matches send the platform
//! no id: not the row's, its gutter's or its cells', and not a Match's. The
//! Matches are still painted. Its own test binary: the switch is for the
//! whole process. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::time::Duration;

const LOG: &str = "\
2026-12-08 10:00:01.000 INFO api payment started
2026-12-08 10:00:02.000 ERROR api payment zebra timeout
2026-12-08 10:00:03.000 WARN db disk slow
";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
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

/// The parts of a row a test build names, as `<prefix>N`.
const ROW_PARTS: [&str; 12] = ["row-", "gutter-", "cell-", "msg-", "bm-add-", "fp-row-", "fp-gutter-", "fp-add-", "fp-msg-", "fp-time-", "fp-level-", "fp-module-"];

#[test]
fn rows_with_matches_send_no_test_ids() {
    log_nsh::probe::without_row_ids();
    let path = std::env::temp_dir().join(format!("log_nsh_shipped_ids_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_cfg_shipped_ids_{}", std::process::id()))) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    assert!(has(&app, "3 lines"), "{:?}", texts(&app));

    // A Search with Matches in two rows, and the Focus Pane listing them.
    app.press_key("mod+j").unwrap();
    wait_until(&mut app, "the Focus Pane", |a| has(a, "Focus Tab 1"));
    app.type_text("id:search", "payment || zebra").unwrap();
    wait_until(&mut app, "Search", |a| has(a, "2 matches"));
    wait_until(&mut app, "the Focus Pane lists", |a| has(a, "2 lines"));

    // The Matches are painted, in both places.
    let main = app.screen().span_style("id:grid >> text:zebra").unwrap();
    assert!(main.background.is_some(), "a Match in the Main View: {main:?}");
    let pane = app.screen().span_style("id:fp-list >> text:zebra").unwrap();
    assert!(pane.background.is_some(), "a Match in the Focus Pane: {pane:?}");

    // No view of a row has a test id.
    let named: Vec<String> = app.screen().layout_nodes().into_iter().filter_map(|n| n.test_id.map(|t| t.to_string())).collect();
    let of_rows: Vec<&String> = named.iter().filter(|t| ROW_PARTS.iter().any(|p| t.strip_prefix(p).is_some_and(|rest| rest.ends_with(|c: char| c.is_ascii_digit())))).collect();
    assert!(of_rows.is_empty(), "row test ids sent: {of_rows:?}");
    // Nor a painted Match (`hit-<row>-<k>`, `hit-<row>-<cell>-<k>`, `fp-<line>-hit-<k>`).
    for id in ["hit-0-0", "hit-1-0", "hit-1-1", "hit-0-level-0", "fp-1-hit-0", "fp-2-hit-0", "fp-2-hit-1"] {
        assert!(app.screen().span_style(&format!("id:{id}")).is_err(), "a Match named {id}");
    }
    let _ = std::fs::remove_file(&path);
}
