//! Log Format on the rows of a Live Log Space (headless, `nsh-testing`): the
//! menu of a Live row has "Log Format" as a Static one does, a submenu of
//! Auto-detect and the formats, the one the file reads with checked; picking
//! one reads the Live file's held lines again with it and its columns
//! follow. A Local Live File, so no Device is needed. Its own test binary:
//! `LOG_NSH_CONFIG_DIR` is the process's.

use log_nsh::device::{self, FakeRemote};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::sync::Arc;
use std::time::Duration;

const API: &str = "\
2026-12-08 10:00:01.000 INFO 42 checkout.Api order placed
2026-12-08 10:00:05.000 ERROR 42 checkout.Api order failed
";

const FORMATS: &str = r#"{"formats":[
{"id":"fmt-api","name":"api","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{INT:pid} %{NOTSPACE:module} %{GREEDY:message}","globs":["api*.log"]},
{"id":"fmt-worker","name":"worker","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{INT:thread} %{NOTSPACE:verb} %{GREEDY:message}","globs":["worker*.log"]}
]}"#;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label).filter(|l| !l.is_empty() && !l.starts_with('-')).collect()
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

/// The Main View's Column Headers, left to right.
fn heads(app: &Headless) -> Vec<String> {
    let keys = ["time", "source", "pid", "level", "module", "thread", "verb", "message"];
    let mut v: Vec<(f32, String)> = keys
        .iter()
        .filter_map(|k| {
            let l = app.screen().layout(&format!("id:columns-head-{k}")).ok()??;
            Some((l.bounds.origin.x.0, k.to_string()))
        })
        .collect();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    v.into_iter().map(|(_, k)| k).collect()
}

/// The newest tab's Log Space id.
fn newest_tab(app: &Headless) -> u64 {
    (0..64).rev().find(|n| shows(app, &format!("id:tab-{n}"))).unwrap()
}

#[test]
fn a_live_log_space_has_log_format_on_its_menu() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_log_format_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    std::fs::write(root.join("cfg/log_formats.json"), FORMATS).unwrap();
    let api = root.join("api.log");
    std::fs::write(&api, API).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    device::set_remote(FakeRemote::new() as Arc<dyn device::Remote>);

    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1500.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);

    // api.log followed: a Live Log Space of one file.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("{}/", root.display())).unwrap();
    until(&mut app, "listed", |a| shows(a, "id:pk-file-api.log"));
    app.press("id:pk-file-api.log").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-lhow").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-lhow-follow").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-open").unwrap();
    until(&mut app, "following api.log", |a| has(a, "Live · This Mac") && has(a, "order failed"));
    let row = format!("id:space-{}", newest_tab(&app));
    until(&mut app, "api's columns", |a| shows(a, "columns-head-pid"));
    assert_eq!(heads(&app), vec!["time", "level", "pid", "module", "message"]);

    // Its menu: Log Format, the formats to pick from, "api" (the glob's) checked.
    app.right_click(&row).unwrap();
    settle(&mut app, 100);
    let items = menu(&app);
    for f in ["Auto-detect", "api", "worker"] {
        assert!(items.contains(&format!("Log Format > {f}")), "{f}: {items:?}");
    }
    let (rename, log_format) = (items.iter().position(|x| x == "Rename…").unwrap(), items.iter().position(|x| x == "Log Format > Auto-detect").unwrap());
    assert!(log_format < rename, "Log Format comes before Rename…: {items:?}");

    // Picking "worker": the lines held are read again with it, the columns follow.
    app.choose_menu_item("Log Format > worker").unwrap();
    until(&mut app, "worker's columns", |a| shows(a, "columns-head-thread"));
    assert_eq!(heads(&app), vec!["time", "level", "thread", "verb", "message"]);
    until(&mut app, "the status bar names it", |a| has(a, "worker"));

    // Back to "api".
    app.right_click(&row).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Log Format > api").unwrap();
    until(&mut app, "api's columns again", |a| shows(a, "columns-head-pid") && !shows(a, "columns-head-thread"));
    assert_eq!(heads(&app), vec!["time", "level", "pid", "module", "message"]);

    let _ = std::fs::remove_dir_all(&root);
}
