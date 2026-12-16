//! A Source File's Log Format and "Use ‹format› for every file" (headless,
//! `nsh-testing`; openspec source-file-log-format, ADR-0029): the Log Format
//! on a file row of a Log Space of several files sets what that file reads
//! alone with, ticked, and changes neither what the whole Log Space shows nor
//! the File's Own Log Format; "Open in new Log Space" takes it along; the
//! Log Space's own Log Format asks "Use ‹format› for every file?" only when
//! some file reads alone with another one, "Keep their formats" writes
//! nothing and "Use … for every file" writes it for all (Auto-detect too),
//! one ⌘Z puts back both, a file added later gets nothing; the status bar
//! chip follows the file Shown Alone, and "Use another…" in the editor it
//! opens sets that file's format, not the Log Space's. Its own test binary
//! (one test: `LOG_NSH_CONFIG_DIR` is the process's).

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

const CRON: &str = "\
2026-12-08 10:00:06.000 INFO nightly started
2026-12-08 10:00:07.000 INFO nightly done
";

const FORMATS: &str = r#"{"formats":[
{"id":"fmt-api","name":"api","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{INT:pid} %{NOTSPACE:module} %{GREEDY:message}","globs":["api*.log"]},
{"id":"fmt-worker","name":"worker","template":"%{TIMESTAMP:timestamp} [%{DATA:thread}] %{LEVEL:level} %{WORD:verb} %{GREEDY:message}","globs":["worker*.log"]},
{"id":"fmt-plain","name":"plain","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{GREEDY:message}","globs":[]},
{"id":"fmt-cron","name":"cron","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{WORD:job} %{GREEDY:message}","globs":["cron*.log"]}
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

/// The status bar's Log Format chip names `name`.
fn chip(app: &Headless, name: &str) -> bool {
    app.screen().count(&format!("id:log-format >> text:{name}")).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn until(app: &mut Headless, what: &str, ok: impl Fn(&Headless) -> bool) {
    for _ in 0..100 {
        if ok(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("{what} never happened: {:?}", texts(app));
}

/// The labels of the open menu that are ticked.
fn ticked(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().filter(|e| e.checked == Some(true)).map(|e| e.label.to_string()).collect()
}

/// The Main View's Column Headers, left to right.
fn heads(app: &Headless) -> Vec<String> {
    let keys = ["time", "source", "pid", "level", "module", "thread", "verb", "job", "message"];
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

fn open(app: &mut Headless, what: &str) {
    app.press("id:open-files").unwrap();
    settle(app, 200);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", what).unwrap();
    settle(app, 300);
    app.press("id:pk-open").unwrap();
    settle(app, 1500);
}

/// "Log Format > <name>" on the row `row` (a sidebar test id), and the menu it opens.
fn pick(app: &mut Headless, row: &str, name: &str) {
    app.right_click(&format!("id:{row}")).unwrap();
    settle(app, 100);
    app.choose_menu_item(&format!("Log Format > {name}")).unwrap();
    settle(app, 400);
}

/// What the chip reads while file `i` of Log Space 1 is Shown Alone.
fn alone(app: &mut Headless, i: usize, format: &str) {
    app.press(&format!("id:space-1-file-{i}")).unwrap();
    until(app, &format!("file {i} alone reading with {format}"), |a| shows(a, &format!("tab-1-{i}")) && chip(a, format));
}

fn whole(app: &mut Headless) {
    app.press("id:space-1").unwrap();
    until(app, "the whole Log Space", |a| shows(a, "columns-head-source"));
}

#[test]
fn a_source_files_log_format_and_every_file() {
    let root = std::env::temp_dir().join(format!("log_nsh_source_file_set_format_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("checkout");
    let more = root.join("more");
    let cfg = root.join("cfg");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&more).unwrap();
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(cfg.join("log_formats.json"), FORMATS).unwrap();
    std::fs::write(dir.join("api.log"), API).unwrap();
    std::fs::write(dir.join("worker.log"), WORKER).unwrap();
    let cron = more.join("cron.log");
    std::fs::write(&cron, CRON).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1500.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1000);

    // "checkout": api.log and worker.log; the Log Space reads with the first file's own, "api".
    open(&mut app, &format!("{}/*.log", dir.display()));
    until(&mut app, "checkout", |a| has(a, "4 lines") && shows(a, "space-1-file-1") && shows(a, "columns-head-source"));
    assert!(chip(&app, "api"), "{:?}", texts(&app));
    let api_cols = heads(&app);
    assert!(api_cols.contains(&"pid".to_string()) && !api_cols.contains(&"thread".to_string()), "{api_cols:?}");

    // The row of worker.log: "worker" (its own, by glob) is ticked; picking "plain" is its format alone, here.
    app.right_click("id:space-1-file-1").unwrap();
    settle(&mut app, 100);
    assert_eq!(ticked(&app), ["Log Format > worker"], "{:?}", ticked(&app));
    app.close_menu().unwrap();
    pick(&mut app, "space-1-file-1", "plain");
    assert!(!shows(&app, "space-ask"), "a file's own pick asks nothing: {:?}", texts(&app));
    // What the whole Log Space shows does not change.
    assert_eq!(heads(&app), api_cols, "the whole Log Space still reads with api");
    assert!(chip(&app, "api"));
    // The row now ticks "plain".
    app.right_click("id:space-1-file-1").unwrap();
    settle(&mut app, 100);
    assert_eq!(ticked(&app), ["Log Format > plain"], "{:?}", ticked(&app));
    app.close_menu().unwrap();
    // Shown Alone it reads with "plain", and the chip says so; api.log still reads with "api".
    alone(&mut app, 1, "plain");
    until(&mut app, "plain's columns", |a| shows(a, "columns-head-level") && !shows(a, "columns-head-thread"));
    alone(&mut app, 0, "api");

    // File's Own Log Format is not touched: nothing was kept for worker.log.
    let kept = std::fs::read_to_string(cfg.join("log_format_choices.json")).unwrap_or_default();
    assert!(!kept.contains("worker.log"), "File's Own Log Format unchanged: {kept}");

    // Open in new Log Space on worker.log takes the format along.
    app.right_click("id:space-1-file-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Open in new Log Space").unwrap();
    until(&mut app, "worker.log in a Log Space of its own", |a| shows(a, "space-2") && chip(a, "plain") && has(a, "2 lines"));
    assert!(!shows(&app, "columns-head-thread"), "{:?}", heads(&app));
    whole(&mut app);

    // The Log Space's own format: "worker". Both files read alone with another one: the card lists them; Keep writes nothing.
    pick(&mut app, "space-1", "worker");
    until(&mut app, "the card", |a| shows(a, "space-ask"));
    assert!(has(&app, "api.log — api") && has(&app, "worker.log — plain"), "{:?}", texts(&app));
    app.press("id:space-ask-keep").unwrap();
    until(&mut app, "worker for the whole Log Space", |a| !shows(a, "space-ask") && shows(a, "columns-head-thread"));
    alone(&mut app, 1, "plain");
    alone(&mut app, 0, "api");
    whole(&mut app);

    // "plain" for the Log Space: only api.log reads alone with another format; Use … for every file writes it for both.
    pick(&mut app, "space-1", "plain");
    until(&mut app, "the card again", |a| shows(a, "space-ask"));
    assert!(has(&app, "api.log — api") && !shows(&app, "space-ask-file-1"), "worker.log already reads with plain: {:?}", texts(&app));
    app.press("id:space-ask-every").unwrap();
    until(&mut app, "every file with plain", |a| !shows(a, "space-ask") && !shows(a, "columns-head-thread"));
    alone(&mut app, 0, "plain");
    whole(&mut app);
    // One ⌘Z puts back the Log Space's format and every file's: worker for the whole, api alone with api, worker.log with plain.
    app.press_key("mod+z").unwrap();
    until(&mut app, "undone", |a| shows(a, "columns-head-thread"));
    alone(&mut app, 0, "api");
    alone(&mut app, 1, "plain");
    whole(&mut app);

    // Every again, then the same format once more: nothing differs, no card.
    pick(&mut app, "space-1", "plain");
    until(&mut app, "the card a third time", |a| shows(a, "space-ask"));
    app.press("id:space-ask-every").unwrap();
    until(&mut app, "plain everywhere", |a| !shows(a, "space-ask") && !shows(a, "columns-head-thread"));
    pick(&mut app, "space-1", "plain");
    settle(&mut app, 500);
    assert!(!shows(&app, "space-ask"), "every file already reads with plain: {:?}", texts(&app));

    // Auto-detect is written too: worker.log alone reads by Auto-detect, not by its own "worker".
    pick(&mut app, "space-1", "Auto-detect");
    until(&mut app, "the card for Auto-detect", |a| shows(a, "space-ask"));
    app.press("id:space-ask-every").unwrap();
    until(&mut app, "closed", |a| !shows(a, "space-ask"));
    alone(&mut app, 1, "Auto-detect");
    assert!(!chip(&app, "worker"));
    whole(&mut app);

    // A file added later gets nothing: cron.log reads alone with its own "cron".
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Add files…").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &cron.display().to_string()).unwrap();
    settle(&mut app, 300);
    app.submit("id:pk-input").unwrap();
    until(&mut app, "three files", |a| has(a, "6 lines") && shows(a, "space-1-file-2"));
    alone(&mut app, 2, "cron");

    // The chip while cron.log is Shown Alone opens its editor, saying it is this file's; "Use another…" sets this file's format only.
    app.press("id:log-format").unwrap();
    until(&mut app, "the editor", |a| shows(a, "format-origin"));
    assert!(texts(&app).iter().any(|t| t.contains("reads alone with this Log Format in")), "{:?}", texts(&app));
    app.press("id:format-use-another").unwrap();
    settle(&mut app, 200);
    app.choose_menu_item("plain").unwrap();
    until(&mut app, "cron.log alone with plain", |a| chip(a, "plain"));
    whole(&mut app);
    assert!(chip(&app, "Auto-detect"), "the Log Space's format did not change: {:?}", texts(&app));

    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
