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
fn opens_a_file_and_shows_rows_raw_then_parsed() {
    let mut app = app();
    let all = texts(&app);
    println!("RAW {all:?}");
    // Shell placeholders and the info line.
    assert!(all.iter().any(|t| t == "Projects"), "{all:?}");
    assert!(all.iter().any(|t| t == "log4j_ttcc.log"), "tab title: {all:?}");
    assert!(all.iter().any(|t| t.starts_with("lines=4 mode=raw")), "{all:?}");
    // Raw rows: gutter numbers 1..4 and the text of the line (Syntax Color splits it into pieces).
    for n in ["1", "2", "3", "4"] {
        assert!(all.iter().any(|t| t == n), "row number {n}: {all:?}");
    }
    let joined = all.join("");
    assert!(joined.contains("card declined"), "{all:?}");
    assert!(joined.contains("starting up"), "{all:?}");

    app.press("id:parsed").unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    let all = texts(&app);
    println!("PARSED {all:?}");
    assert!(all.iter().any(|t| t.starts_with("lines=4 mode=parsed")), "{all:?}");
    // This TTCC fixture needs a Log Format to split into cells (Auto-detect leaves the whole
    // line as the message); the cell split itself is tested in `file::tests`.
    assert!(all.iter().any(|t| t.ends_with("card declined")), "message cell: {all:?}");
    assert!(all.iter().any(|t| t == "4"), "row number: {all:?}");
}
