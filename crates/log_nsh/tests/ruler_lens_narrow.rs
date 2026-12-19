//! The Ruler Lens over a short file draws one strip per row (headless,
//! `nsh-testing`; spec `ruler-lens`, "Chế độ hẹp"): a window of 300 rows or
//! fewer is the Narrow picture, not the ruler's lanes. A file of its own: the
//! open path is one per process.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::time::Duration;

/// 200 rows, an error on row 100: the whole file is one window of fewer than 300 rows.
fn log() -> String {
    (0..200).map(|i| format!("2026-12-08 10:{:02}:{:02}.000 {} api line {i}\n", i / 60, i % 60, if i == 100 { "ERROR" } else { "INFO" })).collect()
}

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

#[test]
fn a_short_file_opens_the_narrow_picture_with_the_first_error() {
    let path = std::env::temp_dir().join(format!("log_nsh_lens_narrow_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(log().as_bytes()).unwrap();
    let cfg = std::env::temp_dir().join(format!("log_nsh_cfg_ln_{}", std::process::id()));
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

    assert!(!shows(&app, "ruler-lens"));
    app.hover("id:ruler").unwrap();
    for _ in 0..40 {
        if shows(&app, "ruler-lens") {
            break;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    assert!(shows(&app, "ruler-lens-narrow") && !shows(&app, "ruler-lens-wide"), "300 rows or fewer: a strip per row");
    assert!(shows(&app, "ruler-lens-error"), "the error of the window, with its time");
    // 10:01:40 is row 100 (the error): the first of the window.
    assert!(app.screen().texts().iter().any(|t| *t == "10:01:40"), "{:?}", app.screen().texts());
    let _ = std::fs::remove_file(&path);
}
