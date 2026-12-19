//! The error and warning counts of the status bar follow the Filter (headless,
//! `nsh-testing`; spec `overview-ruler`, "Level theo Filter"): with none they are
//! of every row; with a Time Range on they are of the rows it lets through, and
//! "go to the next error" goes to one of those. Its own test binary (the open
//! path is one per process).

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::time::Duration;

/// Errors on lines 4, 5 and 7, warns on 3 and 6 (the numbers the gutter shows are not these counts).
const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:03.000 INFO api ready\n\
2026-12-08 10:00:05.000 WARN cache miss\n\
2026-12-08 10:00:09.000 ERROR billing charge failed\n\
2026-12-08 10:20:00.000 ERROR billing retry failed\n\
2026-12-08 10:20:05.000 WARN cache miss\n\
2026-12-08 10:20:09.000 ERROR billing gave up\n";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

/// Whether the status bar's `id` ("errors" or "warnings") says `n`.
fn says(app: &Headless, id: &str, n: usize) -> bool {
    app.screen().count(&format!("id:{id} >> text:{n}")).unwrap_or(0) > 0
}

fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if f(app) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("never: {what}: {:?}", texts(app));
}

fn type_in(app: &mut Headless, id: &str, text: &str) {
    app.clear(id).unwrap();
    if !text.is_empty() {
        app.type_text(id, text).unwrap();
    }
    app.wait(Duration::from_millis(100)).unwrap();
}

#[test]
fn the_counts_of_the_status_bar_are_of_the_rows_the_filter_lets_through() {
    let path = std::env::temp_dir().join(format!("log_nsh_level_counts_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    let cfg = std::env::temp_dir().join(format!("log_nsh_cfg_lc_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cfg);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1200.0), height: Points(800.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();

    // No Filter: every row.
    assert!(says(&app, "errors", 3) && says(&app, "warnings", 2), "{:?}", texts(&app));

    // The Filter panel's Time Range 10:00:02 to 10:00:06: lines 3 (WARN) only.
    app.press_key("mod+j").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    // The Filter chip opens the panel when it is closed.
    if app.press("id:filter-chip").is_ok() {
        app.wait(Duration::from_millis(200)).unwrap();
    }
    type_in(&mut app, "id:time-from", "2026-12-08 10:00:02");
    type_in(&mut app, "id:time-to", "10:00:06");
    until(&mut app, "the counts of the Filter's rows", |a| says(a, "errors", 0) && says(a, "warnings", 1));

    // The other half of the log: lines 5 to 7 (errors on 5 and 7, a warn on 6).
    type_in(&mut app, "id:time-from", "2026-12-08 10:10:00");
    type_in(&mut app, "id:time-to", "");
    until(&mut app, "the later half", |a| says(a, "errors", 2) && says(a, "warnings", 1));

    // "Go to the next error" goes to one the Filter lets through: line 5, not line 4 outside it.
    app.press("id:errors").unwrap();
    until(&mut app, "the first error of the Filter's rows", |a| texts(a).iter().any(|t| t == "5 of 7"));
    app.press("id:errors").unwrap();
    until(&mut app, "the next one", |a| texts(a).iter().any(|t| t == "7 of 7"));

    // The ruler's Level lane follows the same rows: with only the INFO lines 1 and 2 let through it
    // has no stretch with an error or a warn (the marks made last: none); without a Filter it has.
    // (Only the upper bound is typed, after the lower one is cleared: every value it passes through
    // lets through a part of the two INFO lines, never an error.)
    type_in(&mut app, "id:time-from", "");
    until(&mut app, "every row again", |a| says(a, "errors", 3));
    app.wait(Duration::from_millis(300)).unwrap();
    log_nsh::probe::take();
    type_in(&mut app, "id:time-to", "10:00:04");
    until(&mut app, "no error nor warn in the Filter's rows", |a| says(a, "errors", 0) && says(a, "warnings", 0));
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(log_nsh::probe::take().ruler_marks, 0, "the Level lane draws nothing");

    // Cleared: every row again.
    log_nsh::probe::take();
    app.press("id:time-clear").unwrap();
    until(&mut app, "every row", |a| says(a, "errors", 3) && says(a, "warnings", 2));
    app.wait(Duration::from_millis(300)).unwrap();
    assert!(log_nsh::probe::take().ruler_marks > 0, "the Level lane draws the errors and warns again");
    let _ = std::fs::remove_file(&path);
}
