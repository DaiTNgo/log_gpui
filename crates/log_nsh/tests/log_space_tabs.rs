//! Log Spaces apart from tabs (headless, `nsh-testing`): each Log Space keeps
//! its own view. A Filter and a Search on "payment.log" do not follow to
//! "auth.log", and are there again back on "payment.log"; closing every tab
//! keeps both Log Spaces in the sidebar. Its own test binary: no file comes
//! from the command line. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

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

/// Waits until `t` shows (the Filter is worked out off the UI thread).
fn wait_for_text(app: &mut Headless, t: &str) {
    for _ in 0..60 {
        if has(app, t) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{t:?} never showed: {:?}", texts(app));
}

/// Waits until the Filter panel shows no condition: no "Clear all".
fn wait_no_filter(app: &mut Headless) {
    for _ in 0..60 {
        if !shows(app, "id:filter-clear-all") {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("a condition is still on: {:?}", texts(app));
}

/// Waits until the Filter panel shows a condition on: its "Clear all".
fn wait_for_filter(app: &mut Headless) {
    for _ in 0..40 {
        if shows(app, "id:filter-clear-all") {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("no Filter condition: {:?}", texts(app));
}

fn open(app: &mut Headless, path: &std::path::Path) {
    app.press("id:open-files").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.type_text("id:pk-input", &path.display().to_string()).unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.submit("id:pk-input").unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
}

#[test]
fn each_log_space_keeps_its_view_and_closing_tabs_keeps_the_spaces() {
    let root = std::env::temp_dir().join(format!("log_nsh_space_tabs_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let payment = root.join("payment.log");
    let auth = root.join("auth.log");
    std::fs::write(
        &payment,
        "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:03.000 INFO api ready\n\
2026-12-08 10:00:05.000 WARN cache miss\n\
2026-12-08 10:00:09.000 ERROR billing charge failed\n\
2026-12-08 10:20:00.000 ERROR billing retry failed\n",
    )
    .unwrap();
    std::fs::write(&auth, "2026-12-08 11:00:01.000 INFO auth login\n2026-12-08 11:00:02.000 INFO auth token\n2026-12-08 11:00:03.000 WARN auth slow\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(800)).unwrap();

    // "payment.log": Filter LEVEL = ERROR, and a Search.
    open(&mut app, &payment);
    wait_for_text(&mut app, "5 lines");
    wait_for_text(&mut app, "LEVEL");
    app.press("id:fcol-level").unwrap();
    for _ in 0..60 {
        if app.screen().count("id:fval-level-error").unwrap_or(0) > 0 {
            break;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    app.press("id:fval-level-error").unwrap();
    wait_for_filter(&mut app);
    app.type_text("id:search", "billing").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();

    // "auth.log": a new Log Space shows every line, no Search.
    open(&mut app, &auth);
    wait_for_text(&mut app, "3 lines");
    wait_no_filter(&mut app);
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("")), "{:?}", texts(&app));
    assert!(shows(&app, "id:tab-1") && shows(&app, "id:tab-2"));

    // Back on "payment.log": its Filter and Search are there again.
    app.press("id:tab-1").unwrap();
    wait_for_text(&mut app, "5 lines");
    wait_for_filter(&mut app);
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("billing")), "{:?}", texts(&app));
    // And on "auth.log" again: still none.
    app.press("id:tab-2").unwrap();
    wait_for_text(&mut app, "3 lines");
    wait_no_filter(&mut app);

    // Closing both tabs keeps both Log Spaces in the sidebar.
    app.press("id:close-tab-2").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.press("id:close-tab-1").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(!shows(&app, "id:tab-1") && !shows(&app, "id:tab-2"), "{:?}", texts(&app));
    assert!(shows(&app, "id:space-1") && shows(&app, "id:space-2"), "{:?}", texts(&app));

    // Opened again from the sidebar: read again, its Filter kept.
    app.press("id:space-1").unwrap();
    wait_for_text(&mut app, "5 lines");
    wait_for_filter(&mut app);
    assert!(shows(&app, "id:tab-1") && !shows(&app, "id:tab-2"), "{:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}
