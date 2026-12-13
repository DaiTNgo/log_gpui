//! Time deltas on a Static Log Space (headless, `nsh-testing`): the status
//! bar's "N lines · Δt …" for a Line Selection (a run, lines apart, one line,
//! Esc), and the Inspector's Time band (its rows, a row pressed goes to its
//! line, the first line has the same rows with "—", the band is not selectable text). Its own
//! test binary (the open path is one per process). Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:00.100 INFO [DB] open pool\n\
2026-12-08 10:00:02.484 INFO [API] request\n\
2026-12-08 10:00:02.496 INFO [DB] query\n\
2026-12-08 10:03:20.100 WARN [API] slow\n";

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

/// Waits up to 3 s for `f`.
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

/// Whether the band's row `id` says `value`.
fn says(app: &Headless, id: &str, value: &str) -> bool {
    app.screen().count(&format!("id:{id} >> text:{value}")).unwrap_or(0) > 0
}

#[test]
fn selection_delta_and_the_time_band() {
    let root = std::env::temp_dir().join(format!("log_nsh_time_deltas_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("api.log");
    std::fs::write(&path, LOG).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "4 lines"), "{:?}", texts(&app));

    // ---- The status bar: two lines next to each other.
    app.press("id:gutter-1").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:gutter-2").unwrap();
    app.hold_keys("shift", false).unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "2 lines · Δt 2.4 s"), "{:?}", texts(&app));
    // A run of lines.
    app.hold_keys("shift", true).unwrap();
    app.press("id:gutter-4").unwrap();
    app.hold_keys("shift", false).unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "4 lines · Δt 3 m 20 s"), "{:?}", texts(&app));
    // Lines apart, the later one picked first: never negative.
    app.press("id:gutter-4").unwrap();
    app.hold_keys("mod", true).unwrap();
    app.press("id:gutter-1").unwrap();
    app.hold_keys("mod", false).unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "2 lines · Δt 3 m 20 s"), "{:?}", texts(&app));
    // Esc lets go of the selection: the count of the view again.
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "1 of 4") && !texts(&app).iter().any(|t| t.contains("Δt")), "{:?}", texts(&app));
    // One line: no Δt.
    app.press("id:gutter-2").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "2 of 4") && !texts(&app).iter().any(|t| t.contains("Δt")), "{:?}", texts(&app));

    // ---- The Inspector's Time band of line 3 (DB).
    app.press_key("mod+i").unwrap();
    settle(&mut app, 150);
    app.press("id:msg-3").unwrap();
    until(&mut app, "the band", |a| says(a, "time-module", "+2.4 s"));
    assert!(has(&app, "Since previous line") && has(&app, "Since previous DB line") && has(&app, "Since first line"), "{:?}", texts(&app));
    assert!(says(&app, "time-prev", "+12 ms"), "{:?}", texts(&app));
    assert!(says(&app, "time-first", "+2.4 s"), "{:?}", texts(&app));
    assert!(!shows(&app, "time-file") && !shows(&app, "time-break"), "one file, static: {:?}", texts(&app));
    // The band is not part of the text that is selected and copied; the line is.
    assert_eq!(app.screen().in_selectable_view("id:time-band"), Ok(false));
    assert_eq!(app.screen().in_selectable_view("id:inspector-text"), Ok(true));

    // On the Right, the Inspector keeps its band (every place shows the same body).
    app.press("id:insp-place").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Right").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "split-insp") && says(&app, "time-module", "+2.4 s"), "{:?}", texts(&app));
    let band_h = |a: &Headless| a.screen().layout("id:time-band").unwrap().expect("the band").bounds.size.height.0;
    let full = band_h(&app);

    // ---- A row pressed: its line is the current line, and the band is its.
    app.press("id:time-module").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "1 of 4"), "{:?}", texts(&app));
    // The first line has nothing to measure from: the same rows, "—" in each,
    // so the text under the band does not move.
    assert!(says(&app, "time-prev", "—") && says(&app, "time-module", "—") && says(&app, "time-first", "—"), "{:?}", texts(&app));
    assert_eq!(band_h(&app), full, "the band keeps its height");
    // Line 4 (API): since the API line above (line 2), and since the first line.
    app.press("id:msg-4").unwrap();
    until(&mut app, "line 4's band", |a| says(a, "time-module", "+3 m 17 s"));
    assert!(has(&app, "Since previous API line"), "{:?}", texts(&app));
    app.press("id:time-first").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "1 of 4"), "{:?}", texts(&app));
    let _ = std::fs::remove_dir_all(&root);
}
