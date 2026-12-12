//! No two Static Log Spaces of the same files (headless, `nsh-testing`):
//! dropping files a Static Log Space already has (in any order) opens that
//! one again, even with no tab, and the toast's "Make a new one" makes a
//! new one anyway. Files that are not exactly the same make a new one. Its
//! own test binary: no file comes from the command line. Needs the `[patch]`
//! of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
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

fn drop_on(app: &mut Headless, at: &str, files: &[&Path]) {
    app.drop_files(at, files.iter().map(|f| format!("file://{}", f.display())).collect()).unwrap();
    settle(app, 1500);
}

#[test]
fn dropping_the_same_files_opens_the_existing_space() {
    let root = std::env::temp_dir().join(format!("log_nsh_no_dup_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("payments");
    std::fs::create_dir_all(&dir).unwrap();
    let api = dir.join("api.log");
    let worker = dir.join("worker.log");
    std::fs::write(&api, "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n").unwrap();
    std::fs::write(&worker, "2026-12-08 10:00:03.000 WARN wk two\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);

    // Two files dropped: a new Static Log Space "payments".
    drop_on(&mut app, "id:start-page", &[&api, &worker]);
    assert!(shows(&app, "id:space-1") && has(&app, "3 lines"), "{:?}", texts(&app));
    assert!(!has(&app, "Make a new one"), "a new one says nothing: {:?}", texts(&app));

    // Its tab closed; the same files dropped in the other order: "payments" opens again.
    app.press("id:close-tab-1").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:tab-1"), "{:?}", texts(&app));
    drop_on(&mut app, "id:start-page", &[&worker, &api]);
    let all = texts(&app);
    assert!(all.iter().any(|t| t == "Opened the existing Log Space payments") && all.iter().any(|t| t == "Make a new one"), "{all:?}");
    assert!(shows(&app, "id:tab-1") && !shows(&app, "id:space-2") && has(&app, "3 lines"), "{all:?}");

    // "Make a new one": a second space of the same files, "payments 2".
    app.press("id:toast-action").unwrap();
    settle(&mut app, 1500);
    assert!(shows(&app, "id:space-2") && has(&app, "payments 2"), "{:?}", texts(&app));
    assert!(!has(&app, "Make a new one"), "the toast is gone: {:?}", texts(&app));

    // One of the two files is not the same files: a new space.
    drop_on(&mut app, "id:space-1", &[&api]);
    assert!(shows(&app, "id:space-3") && !has(&app, "Make a new one"), "{:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}
