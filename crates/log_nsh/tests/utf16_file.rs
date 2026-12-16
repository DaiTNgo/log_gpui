//! A UTF-16 file (this-computer 4.8; headless, `nsh-testing`): its row in the
//! sidebar says "This file is UTF-16" (where "Missing" stands for a file that
//! is not there), with how to write it as UTF-8 in its tooltip, and it has no
//! lines. Its own test binary: no file comes from the command line.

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

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits until `t` shows (files are read off the UI thread).
fn wait_for_text(app: &mut Headless, t: &str) {
    for _ in 0..60 {
        if has(app, t) {
            return;
        }
        settle(app, 50);
    }
    panic!("{t:?} never showed: {:?}", texts(app));
}

#[test]
fn a_utf16_file_says_it_is_utf16_and_has_no_lines() {
    let root = std::env::temp_dir().join(format!("log_nsh_utf16_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(&root).unwrap();
    // As Windows PowerShell 5.1 writes `prog > app.log`.
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend("2026-12-08 10:00:01.000 INFO api one\r\n".encode_utf16().flat_map(u16::to_le_bytes));
    let log = root.join("app.log");
    std::fs::write(&log, bytes).unwrap();
    std::fs::write(root.join("ok.log"), "2026-12-08 10:00:01.000 INFO api one\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };

    let mut app = start();
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &log.display().to_string()).unwrap();
    settle(&mut app, 200);
    app.submit("id:pk-input").unwrap();
    wait_for_text(&mut app, "This file is UTF-16");
    assert!(shows(&app, "id:utf16-1"), "{:?}", texts(&app));
    assert!(!has(&app, "Missing"), "{:?}", texts(&app));
    assert!(!texts(&app).join("|").contains("api one"), "no line shows: {:?}", texts(&app));

    // A UTF-8 file opened beside it is read as always.
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &root.join("ok.log").display().to_string()).unwrap();
    settle(&mut app, 200);
    app.submit("id:pk-input").unwrap();
    for _ in 0..60 {
        if has(&app, "1 line") || has(&app, "1 lines") {
            break;
        }
        settle(&mut app, 50);
    }
    assert!(has(&app, "1 line") || has(&app, "1 lines"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:utf16-2"), "{:?}", texts(&app));

    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}

fn start() -> Headless {
    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);
    app
}
