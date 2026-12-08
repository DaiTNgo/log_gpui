//! Smoke test (headless, `nsh-testing`, no GPU): open a fixture file from the
//! path the command line would give, see the shell and its rows, switch to the
//! Parsed view. These need the `[patch]` of `.cargo/config.toml` (nsh-engine
//! pulls QuickJS, whose `rsa` requirement conflicts with russh's): run
//! `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::PathBuf;
use std::time::Duration;

/// The log4j fixture of the GPUI app's tests (it moves with them when `log_gpui` goes).
fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../log_gpui/tests/fixtures/formats/log4j_ttcc.log")
}

fn app() -> Headless {
    log_nsh::set_open_path(Some(fixture()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1200.0), height: Points(800.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    app
}

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

#[test]
fn opens_a_file_in_the_workspace_and_toggles_the_docks() {
    let mut app = app();
    let all = texts(&app);
    println!("WORKSPACE {all:?}");
    // Left dock (Log Spaces): the Static Log Space and its file; tab and status bar.
    assert!(all.iter().any(|t| t == "Open Files…"), "{all:?}");
    assert!(all.iter().filter(|t| *t == "log4j_ttcc.log").count() >= 2, "tree row and tab: {all:?}");
    assert!(all.iter().any(|t| t == "4 lines"), "{all:?}");
    assert!(all.iter().any(|t| t == "MESSAGE"), "column header: {all:?}");
    // Parsed rows: gutter numbers 1..4 and the message cell (Syntax Color splits it into pieces).
    for n in ["1", "2", "3", "4"] {
        assert!(all.iter().any(|t| t == n), "row number {n}: {all:?}");
    }
    let joined = all.join("");
    assert!(joined.contains("card declined"), "{all:?}");
    assert!(joined.contains("starting up"), "{all:?}");
    // The Focus dock is open by default, the right dock is not.
    assert!(all.iter().any(|t| t == "Bookmarks"), "{all:?}");
    assert!(!all.iter().any(|t| t == "INSPECTOR"), "{all:?}");

    app.press("id:dock-filter").unwrap();
    app.press("id:dock-focus").unwrap();
    app.press("id:dock-servers").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let all = texts(&app);
    println!("DOCKS {all:?}");
    assert!(all.iter().any(|t| t == "INSPECTOR"), "right dock: {all:?}");
    assert!(!all.iter().any(|t| t == "Bookmarks"), "Focus dock closed: {all:?}");
    assert!(all.iter().any(|t| t == "Add Server"), "Servers panel: {all:?}");
}
