//! The menu of an Unpacked File (headless, `nsh-testing`): a file that was
//! unpacked from `bundle.zip` is a plain local file in a Static Log Space
//! named "bundle" (ADR-0028), so its menu is any local file's, without
//! "Extract this file…", and Copy path copies the Unpacked File's own path.
//! The Log Space is built from local files, no archive code is run.
//! Its own test binary: it sets the config folder before the engine starts.
//!

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label).filter(|l| !l.is_empty() && !l.starts_with('-')).collect()
}

#[test]
fn an_unpacked_file_has_the_menu_of_a_local_file_without_extract() {
    let root = std::env::temp_dir().join(format!("log_nsh_unpacked_menu_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // What opening ~/Downloads/bundle.zip leaves beside it: bundle/var/log/*.
    let logs = root.join("bundle").join("var").join("log");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("app.log"), "2026-12-08 10:00:01.000 INFO api one\n2026-12-08 10:00:05.000 ERROR api three\n").unwrap();
    std::fs::write(logs.join("worker.log"), "2026-12-08 10:00:03.000 WARN worker two\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);

    // A Static Log Space "bundle" of the two files.
    app.press("id:start-open-files").unwrap();
    settle(&mut app, 200);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("{}/*.log", logs.display())).unwrap();
    settle(&mut app, 300);
    app.press_key("mod+.").unwrap();
    settle(&mut app, 200);
    app.clear("id:pk-space-name").unwrap();
    app.type_text("id:pk-space-name", "bundle").unwrap();
    settle(&mut app, 200);
    app.press("id:pk-open").unwrap();
    settle(&mut app, 1500);
    let all = texts(&app);
    assert!(all.iter().any(|x| x == "bundle") && all.iter().any(|x| x == "app.log") && all.iter().any(|x| x == "worker.log"), "{all:?}");

    // The menu of app.log: a local file's, no Extract.
    app.press("id:space-1-file-0").unwrap();
    settle(&mut app, 800);
    app.right_click("id:space-1-file-0").unwrap();
    settle(&mut app, 100);
    let items = vec!["Open in new Log Space", "Reveal in Finder", "Copy path", "Log Format > Auto-detect", "Log Format > Spring Boot", "Log Format > logcat", "Log Format > logcat (time)", "Log Format > logcat (brief)", "Log Format > logcat (process)", "Log Format > logcat (tag)", "Log Format > logcat (thread)", "Log Format > logcat (long)", "Log Format > logcat (Android Studio)", "Log Format > syslog", "Log Format > nginx access", "Log Format > JSON lines", "Log Format > Browser Console", "Log Format > OTLP JSON Lines", "Rename…", "Remove from Log Space"];
    assert_eq!(menu(&app), items, "an Unpacked File");
    assert!(!menu(&app).iter().any(|l| l.contains("Extract")), "no Extract: {:?}", menu(&app));

    // Copy path: the Unpacked File's own path.
    app.choose_menu_item("Copy path").unwrap();
    settle(&mut app, 200);
    let clip = app.screen().clipboard().unwrap_or_default().to_string();
    assert!(clip.ends_with("bundle/var/log/app.log"), "{clip}");
    assert!(!clip.contains(".zip"), "{clip}");
}
