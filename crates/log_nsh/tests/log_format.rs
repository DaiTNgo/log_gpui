//! The Log Format a Log Space reads with, and the columns that follow it
//! (headless, `nsh-testing`; ADR-0022): a new Log Space shows every column
//! of its file's format, in its order; "Show all" and its Undo; Add files…
//! on a Log Space of one file keeps its columns and adds SOURCE; a file of
//! another format is marked in the sidebar; "Log Format…" on the three kinds
//! of rows opens the right format, the file row's saying so; changing a
//! file's own format leaves the Log Space as it is; one file left reads with
//! its own; changing the Log Space's format reads every file again with it,
//! keeping the switches by column name. Its own test binary (one test:
//! `LOG_NSH_CONFIG_DIR` is the process's). Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

const API: &str = "\
2026-12-08 10:00:01.000 INFO 42 checkout.Api order placed
2026-12-08 10:00:05.000 ERROR 42 checkout.Api order failed
";

const WORKER: &str = "\
2026-12-08 10:00:03.000 [pool-1] WARN retry 1 of 3
2026-12-08 10:00:04.000 [pool-2] INFO job done
";

const FORMATS: &str = r#"{"formats":[
{"id":"fmt-api","name":"api","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{INT:pid} %{NOTSPACE:module} %{GREEDY:message}","globs":["api*.log"]},
{"id":"fmt-worker","name":"worker","template":"%{TIMESTAMP:timestamp} [%{DATA:thread}] %{LEVEL:level} %{GREEDY:message}","globs":["worker*.log"]}
]}"#;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn wait_until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..80 {
        if ok(app) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{what}: {:?}", texts(app));
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).filter(|l| !l.is_empty() && !l.starts_with('-')).collect()
}

/// The Main View's Column Headers, left to right (MESSAGE last), and the
/// Bottom View's, which must be the same.
fn heads(app: &Headless) -> Vec<String> {
    let keys = ["time", "source", "pid", "level", "module", "thread", "verb", "message"];
    let at = |prefix: &str| {
        let mut v: Vec<(f32, String)> = keys
            .iter()
            .filter_map(|k| {
                let l = app.screen().layout(&format!("id:{prefix}-head-{k}")).ok()??;
                Some((l.bounds.origin.x.0, k.to_string()))
            })
            .collect();
        v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        v.into_iter().map(|(_, k)| k).collect::<Vec<_>>()
    };
    let main = at("columns");
    let bottom = at("fp-columns");
    assert_eq!(main, bottom, "both views draw the same columns in the same order");
    main
}

fn v(s: &[&str]) -> Vec<String> {
    s.iter().map(|x| x.to_string()).collect()
}

fn start() -> Headless {
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1500.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    app
}

/// Shows the first Log Space's tab again (after a Log Format's tab).
fn back(app: &mut Headless) {
    app.press("id:tab-1").unwrap();
    settle(app, 300);
}

#[test]
fn a_log_space_reads_with_one_log_format_and_its_columns_follow_it() {
    let root = std::env::temp_dir().join(format!("log_nsh_log_format_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("checkout");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    std::fs::write(root.join("cfg/log_formats.json"), FORMATS).unwrap();
    let api = dir.join("api.log");
    let worker = dir.join("worker.log");
    std::fs::write(&api, API).unwrap();
    std::fs::write(&worker, WORKER).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(api.clone()));
    let mut app = start();
    wait_until(&mut app, "read", |a| has(a, "2 lines"));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 300);

    // A new Log Space: every column of "api", in its order, nothing hidden.
    assert_eq!(heads(&app), v(&["time", "level", "pid", "module", "message"]));
    assert!(!shows(&app, "columns-hidden"), "{:?}", texts(&app));
    assert!(has(&app, "api"), "the status bar names the format: {:?}", texts(&app));
    app.press("id:panel-columns").unwrap();
    wait_until(&mut app, "Columns", |a| shows(a, "col-pid"));
    assert!(has(&app, "PID") && !texts(&app).iter().any(|t| t.ends_with(" shown") && t != "always shown") && !shows(&app, "col-thread") && !shows(&app, "cols-show-all"), "{:?}", texts(&app));

    // Show all: on while a column is off; it puts LEVEL back, ⌘Z takes it back.
    app.press("id:col-level").unwrap();
    wait_until(&mut app, "LEVEL off", |a| shows(a, "cols-show-all") && shows(a, "columns-hidden"));
    app.press("id:cols-show-all").unwrap();
    wait_until(&mut app, "all shown", |a| !shows(a, "cols-show-all") && !shows(a, "columns-hidden"));
    assert_eq!(heads(&app), v(&["time", "level", "pid", "module", "message"]));
    app.press_key("mod+z").unwrap();
    wait_until(&mut app, "Undo", |a| shows(a, "columns-hidden") && !shows(a, "columns-head-level"));

    // Add files… into the Log Space of one file: its columns stay, SOURCE comes after TIMESTAMP.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Add files…").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &worker.display().to_string()).unwrap();
    settle(&mut app, 300);
    app.submit("id:pk-input").unwrap();
    wait_until(&mut app, "two files", |a| has(a, "4 lines") && shows(a, "columns-head-source"));
    assert_eq!(heads(&app), v(&["time", "source", "pid", "module", "message"]), "LEVEL still off");
    // worker.log is read with "api", which matches none of its lines: marked in the sidebar.
    wait_until(&mut app, "worker marked", |a| shows(a, "mismatch-1-1"));
    assert!(!shows(&app, "mismatch-1-0"));
    assert!(has(&app, "retry 1 of 3") || texts(&app).join("|").contains("retry 1 of 3"), "its lines are rows: {:?}", texts(&app));

    // "Log Format…" on the Log Space of several files: the Log Space's format, saying so.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), v(&["Add files…", "Log Format…", "Rename…", "Remove Log Space"]));
    app.choose_menu_item("Log Format…").unwrap();
    wait_until(&mut app, "api's editor", |a| shows(a, "format-origin"));
    assert!(shows(&app, "tab-page-format-api") && shows(&app, "format-use-another"), "{:?}", texts(&app));
    assert!(has(&app, "api.log reads all its files with this Log Format."), "{:?}", texts(&app));

    // "Log Format…" on worker.log's row: its own format, used when it is opened on its own.
    app.right_click("id:space-1-file-1").unwrap();
    settle(&mut app, 100);
    assert!(menu(&app).contains(&"Log Format…".to_string()), "{:?}", menu(&app));
    app.choose_menu_item("Log Format…").unwrap();
    wait_until(&mut app, "worker's editor", |a| shows(a, "tab-page-format-worker"));
    let note = texts(&app).into_iter().find(|t| t.starts_with("Used when this file is opened on its own")).unwrap_or_default();
    assert_eq!(note, "Used when this file is opened on its own. api.log uses its own Log Format.");
    assert!(shows(&app, "format-space-link"));
    // Its preview reads worker.log's own lines.
    assert!(texts(&app).iter().any(|t| t.contains("pool-1")), "{:?}", texts(&app));

    // Changing worker's own format changes nothing in the Log Space.
    let good = app.screen().input_text("id:format-template").unwrap().unwrap().to_string();
    app.clear("id:format-template").unwrap();
    app.type_text("id:format-template", &good.replace("%{LEVEL:level} %{GREEDY:message}", "%{LEVEL:level} %{WORD:verb} %{GREEDY:message}")).unwrap();
    settle(&mut app, 200);
    app.press("id:format-save").unwrap();
    // Saved, and no open file reads with it (the Log Space reads with "api").
    wait_until(&mut app, "saved", |a| has(a, "Saved · used by 0 open files"));
    back(&mut app);
    assert_eq!(heads(&app), v(&["time", "source", "pid", "module", "message"]));

    // One file left: worker.log reads with its own format again.
    app.right_click("id:space-1-file-0").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Remove from Log Space").unwrap();
    wait_until(&mut app, "one file", |a| has(a, "2 lines") && !shows(a, "columns-head-source"));
    wait_until(&mut app, "worker's columns", |a| shows(a, "columns-head-thread"));
    assert_eq!(heads(&app), v(&["time", "thread", "verb", "message"]), "LEVEL still off; PID and MODULE gone");
    assert!(has(&app, "worker"), "the status bar names it: {:?}", texts(&app));

    // Add api.log back: the Log Space takes worker's format, so the columns stay.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Add files…").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &api.display().to_string()).unwrap();
    settle(&mut app, 300);
    app.submit("id:pk-input").unwrap();
    wait_until(&mut app, "two files again", |a| has(a, "4 lines") && shows(a, "columns-head-source"));
    assert_eq!(heads(&app), v(&["time", "source", "thread", "verb", "message"]));

    // Its own format becomes "api": every file read again with it; LEVEL is still off, PID and MODULE show.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Log Format…").unwrap();
    wait_until(&mut app, "worker's editor for the Log Space", |a| shows(a, "format-use-another"));
    app.press("id:format-use-another").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), v(&["Auto-detect", "Spring Boot", "logcat", "syslog", "nginx access", "JSON lines", "api", "worker"]));
    app.choose_menu_item("api").unwrap();
    back(&mut app);
    wait_until(&mut app, "read with api", |a| shows(a, "columns-head-pid"));
    assert_eq!(heads(&app), v(&["time", "source", "pid", "module", "message"]));
    assert!(shows(&app, "columns-hidden"), "LEVEL still off: {:?}", texts(&app));
    let files = texts(&app);
    assert!(files.iter().any(|t| t == "api"), "the status bar: {files:?}");

    // Open in new Log Space on worker.log: it reads with its own format.
    let worker_row = if shows(&app, "mismatch-1-0") { 0 } else { 1 };
    app.right_click(&format!("id:space-1-file-{worker_row}")).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Open in new Log Space").unwrap();
    wait_until(&mut app, "worker alone", |a| has(a, "2 lines") && shows(a, "columns-head-thread"));
    // A new Log Space opens with its Bottom View hidden: ⌘J shows it.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    assert_eq!(heads(&app), v(&["time", "thread", "level", "verb", "message"]), "a new Log Space: every column on");
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
