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

/// The log4j fixture (it lived in `crates/log_gpui/tests/fixtures/formats/`, gone with that crate): written
/// into a scratch folder under its old name.
fn fixture() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("log_nsh_smoke_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("log4j_ttcc.log");
    std::fs::write(
        &path,
        "0 [main] INFO com.example.App  - starting up\n\
         12 [main] DEBUG com.example.db.Pool  - opened 4 connections\n\
         358 [http-nio-8080-exec-1] WARN com.example.api.OrderController  - slow request: 812ms\n\
         1204 [worker-2] ERROR com.example.billing.Charge NDC1 - card declined\n",
    )
    .unwrap();
    path
}

fn app() -> Headless {
    // Recent goes to a scratch folder, not the user's.
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_cfg_{}", std::process::id()))) };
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
    // Left dock (Log Spaces): the Static Log Space and its file (no line count there); status bar line count.
    assert!(all.iter().any(|t| t == "Open Files…"), "{all:?}");
    assert!(all.iter().any(|t| t == "log4j_ttcc.log"), "tree row: {all:?}");
    assert!(all.iter().any(|t| t == "4 lines"), "{all:?}");
    assert_eq!(all.iter().filter(|t| t.ends_with(" lines")).count(), 1, "only the status bar counts lines: {all:?}");
    assert!(all.iter().any(|t| t == "MESSAGE"), "column header: {all:?}");
    // Parsed rows: gutter numbers 1..4 and the message cell (Syntax Color splits it into pieces).
    for n in ["1", "2", "3", "4"] {
        assert!(all.iter().any(|t| t == n), "row number {n}: {all:?}");
    }
    let joined = all.join("");
    assert!(joined.contains("card declined"), "{all:?}");
    assert!(joined.contains("starting up"), "{all:?}");
    // The Filter panel is open by default; the Bottom View (Focus Tabs, Bookmarks, Inspector) is hidden.
    assert!(all.iter().any(|t| t == "Filter by column"), "{all:?}");
    assert!(!all.iter().any(|t| t == "Inspector"), "{all:?}");
    assert_eq!(app.screen().count("id:focus-tab-1").unwrap(), 0, "no Focus Tab yet: {all:?}");

    // Columns: switch MODULE off; Devices panel; show the Bottom View.
    app.press("id:panel-columns").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    app.press("id:col-module").unwrap();
    app.press("id:dock-devices").unwrap();
    app.press("id:bottom-view").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let all = texts(&app);
    println!("DOCKS {all:?}");
    assert!(app.screen().count("id:col-module").unwrap() == 1 && !all.iter().any(|t| t.ends_with(" shown") && t != "always shown"), "Columns, no count: {all:?}");
    assert!(all.iter().any(|t| t == "Inspector") && app.screen().count("id:focus-tab-1").unwrap() == 1, "the Bottom View shows: {all:?}");
    assert!(all.iter().any(|t| t == "Add Device"), "Devices panel: {all:?}");

    // Right dock: pressing the footer button of the panel that shows keeps it;
    // the footer's hide button closes the dock, the status bar's toggle brings it back.
    app.press("id:panel-columns").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(app.screen().count("id:col-module").unwrap() == 1, "Columns stays: {:?}", texts(&app));
    // One right-dock button in that corner: while the dock shows, only the footer's hide button.
    assert!(app.press("id:dock-right").is_err(), "status bar has no dock button while the dock shows");
    app.press("id:hide-right-dock").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(!texts(&app).iter().any(|t| t == "Columns"), "dock hidden: {:?}", texts(&app));
    app.press("id:dock-right").unwrap();
    app.press("id:panel-highlights").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    let all = texts(&app);
    assert!(all.iter().any(|t| t == "Highlights") && all.iter().any(|t| t == "0 on"), "Highlights: {all:?}");

    // The gear opens Settings in its own tab, over the space; the space's tab brings the log back.
    app.press("id:settings").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    let all = texts(&app);
    assert!(all.iter().any(|t| t == "Log view") && all.iter().any(|t| t == "Syntax Color"), "Settings page: {all:?}");
    app.press("id:tab-1").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(texts(&app).iter().any(|t| t == "MESSAGE"), "back to the log: {:?}", texts(&app));
    app.press("id:close-tab-page-settings").unwrap();
    app.wait(Duration::from_millis(200)).unwrap();
    assert!(app.press("id:tab-page-settings").is_err(), "Settings tab closed");
}
