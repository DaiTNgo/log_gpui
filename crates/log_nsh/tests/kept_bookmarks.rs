//! Bookmarks kept for a restart (headless, `nsh-testing`): made in two
//! Bookmarks lists, they are in `bookmarks.tsv` by file and line; the app
//! started again on the same file brings both back, each in its list. Its
//! own test binary: the config folder and the open path are per process.
//! Needs the `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh`
//! first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:02.000 WARN api slow request\n\
2026-12-08 10:00:03.000 ERROR api first failure\n";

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

fn start(log: &Path) -> Headless {
    log_nsh::set_open_path(Some(log.to_path_buf()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "3 lines"), "{:?}", texts(&app));
    app
}

#[test]
fn bookmarks_come_back_after_a_restart() {
    let root = std::env::temp_dir().join(format!("log_nsh_kept_bm_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let log = root.join("api.log");
    std::fs::write(&log, LOG).unwrap();
    let cfg = root.join("cfg");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };

    let mut app = start(&log);
    // Line 1 into Bookmarks, line 3 into a new list, Bookmarks 2.
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);
    app.press("id:gutter-1").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1"), "{:?}", texts(&app));
    app.press("id:new-bookmarks").unwrap();
    settle(&mut app, 200);
    app.press("id:gutter-3").unwrap();
    app.press_key("b").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1") && has(&app, "Bookmarks 2"), "{:?}", texts(&app));
    let kept = std::fs::read_to_string(cfg.join("bookmarks.tsv")).unwrap_or_default();
    let file = format!("file\t{}\n", log.display());
    assert_eq!(kept, format!("bookmark\t1\t\n{file}line\t0\t0\nbookmark\t2\t\n{file}line\t0\t2\n"));
    drop(app);

    // Started again on the same file: both are back, each in its list.
    let mut app = start(&log);
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);
    app.press("id:fp-bookmarks").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1") && !shows(&app, "id:bm-card-2"), "list 1: {:?}", texts(&app));
    assert!(texts(&app).iter().any(|t| t.contains("api starting")), "{:?}", texts(&app));
    app.press("id:fp-bookmarks-2").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:bm-card-1") && texts(&app).iter().any(|t| t.contains("api first failure")), "list 2: {:?}", texts(&app));
    // Still kept as they were.
    assert_eq!(std::fs::read_to_string(cfg.join("bookmarks.tsv")).unwrap_or_default(), kept);

    let _ = std::fs::remove_dir_all(&root);
}
