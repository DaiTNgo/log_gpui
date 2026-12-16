//! `log_space.set_format` with `every` and `file` on a Log Space of several
//! files (openspec change `source-file-log-format`, task 7.2; ADR-0029),
//! headless (`nsh-testing`): `every` true writes the Log Format as every
//! file's Source File's Log Format, so each file Shown Alone reads with it;
//! `every` false or left out leaves their formats; `file` sets that one
//! file's Source File's Log Format only; none of them asks with a card
//! (`space-ask`). Its own test binary: `LOG_NSH_CONFIG_DIR` is the process's.

use log_nsh::view_testing as vt;
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::{Value, json};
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
{"id":"fmt-worker","name":"worker","template":"%{TIMESTAMP:timestamp} [%{DATA:thread}] %{LEVEL:level} %{WORD:verb} %{GREEDY:message}","globs":["worker*.log"]}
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

/// Runs `f` on a tokio runtime in its own thread while the test thread keeps
/// the headless app going (as the MCP Server's handlers run).
fn off_ui<R: Send + 'static>(app: &mut Headless, f: impl Future<Output = R> + Send + 'static) -> R {
    let t = std::thread::spawn(move || tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f));
    while !t.is_finished() {
        app.wait(Duration::from_millis(20)).unwrap();
    }
    t.join().unwrap()
}

/// `log_space.set_format` on Log Space 1, as the user's View.
fn set_format(app: &mut Headless, args: Value) -> Result<Value, String> {
    off_ui(app, async move { vt::run_command(None, "log_space.set_format", args).await })
}

/// Shows file `i` of Log Space 1 alone (the Log Space first, so it is read
/// again whatever was shown) and waits until its columns are on screen:
/// `want` is the column that tells the format it reads with, `not` the one
/// of the other format that must be gone.
fn alone_reads(app: &mut Headless, i: usize, want: &str, not: &str) {
    app.press("id:space-1").unwrap();
    settle(app, 400);
    app.press(&format!("id:space-1-file-{i}")).unwrap();
    wait_until(app, &format!("file {i} alone shows {want}"), |a| shows(a, &format!("columns-head-{want}")));
    assert!(!shows(app, &format!("columns-head-{not}")), "file {i} alone shows {not}: {:?}", texts(app));
}

/// No question (card) is on the window.
fn no_card(app: &mut Headless) {
    settle(app, 400);
    assert!(!shows(app, "space-ask"), "a card opened: {:?}", texts(app));
}

#[test]
fn set_format_every_and_file_write_source_file_log_formats_without_a_card() {
    let root = std::env::temp_dir().join(format!("log_nsh_mcp_set_format_every_{}", std::process::id()));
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
    vt::enable();
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1500.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    wait_until(&mut app, "read", |a| has(a, "2 lines"));

    // "Checkout": api.log and worker.log, the Log Space reading with "api".
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Add files…").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &worker.display().to_string()).unwrap();
    settle(&mut app, 300);
    app.submit("id:pk-input").unwrap();
    wait_until(&mut app, "two files", |a| has(a, "4 lines") && shows(a, "space-1-file-1"));
    wait_until(&mut app, "read with api", |a| shows(a, "columns-head-pid"));

    // Nothing written yet: each file Shown Alone reads with its File's Own Log Format.
    alone_reads(&mut app, 1, "thread", "pid");
    alone_reads(&mut app, 0, "pid", "thread");

    // `every` left out: the Log Space reads with "worker", the files keep theirs.
    let out = set_format(&mut app, json!({ "space": 1, "format": "worker" })).unwrap();
    assert_eq!(out["format"], "worker", "{out}");
    assert_eq!(out["every"], false, "{out}");
    app.press("id:space-1").unwrap();
    wait_until(&mut app, "the Log Space reads with worker", |a| shows(a, "columns-head-thread") && !shows(a, "columns-head-pid"));
    no_card(&mut app);
    alone_reads(&mut app, 0, "pid", "thread");
    alone_reads(&mut app, 1, "thread", "pid");
    // `every` false says the same.
    set_format(&mut app, json!({ "space": 1, "format": "worker", "every": false })).unwrap();
    no_card(&mut app);
    alone_reads(&mut app, 0, "pid", "thread");

    // `every` true: "api" is the Log Space's and every file's Source File's Log Format.
    let out = set_format(&mut app, json!({ "space": 1, "format": "api", "every": true })).unwrap();
    assert_eq!(out["format"], "api", "{out}");
    assert_eq!(out["every"], true, "{out}");
    no_card(&mut app);
    app.press("id:space-1").unwrap();
    wait_until(&mut app, "the Log Space reads with api", |a| shows(a, "columns-head-pid") && !shows(a, "columns-head-thread"));
    alone_reads(&mut app, 1, "pid", "thread");
    alone_reads(&mut app, 0, "pid", "thread");
    no_card(&mut app);

    // `file`: only that file's Source File's Log Format, the Log Space and the other file stay.
    let out = set_format(&mut app, json!({ "space": 1, "format": "worker", "file": 1 })).unwrap();
    assert_eq!(out["file"], 1, "{out}");
    no_card(&mut app);
    alone_reads(&mut app, 1, "thread", "pid");
    alone_reads(&mut app, 0, "pid", "thread");
    app.press("id:space-1").unwrap();
    wait_until(&mut app, "the Log Space still reads with api", |a| shows(a, "columns-head-pid") && !shows(a, "columns-head-thread"));
    // `every` only goes with the Log Space's own Log Format: with `file` it changes nothing more.
    set_format(&mut app, json!({ "space": 1, "format": "worker", "file": 0, "every": true })).unwrap();
    no_card(&mut app);
    alone_reads(&mut app, 0, "thread", "pid");
    alone_reads(&mut app, 1, "thread", "pid");

    // A file out of range is refused as before.
    let err = set_format(&mut app, json!({ "space": 1, "format": "api", "file": 9 })).unwrap_err();
    assert!(err.contains("has 2 files"), "{err}");
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
