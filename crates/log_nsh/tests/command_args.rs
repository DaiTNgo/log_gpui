//! Commands run on a Ctx (openspec change `agent-group-mcp`, tasks 4.3,
//! 4.4, 4.8), headless (`nsh-testing`): Navigate, Search and Bookmark
//! Commands on an Agent Tab in the background move only that tab; a
//! Command on the window is refused there; and every Command of the
//! registry that asks takes `args` (task 4.8: it names those that do not,
//! and fails until the Workspace, Devices, Theme, Log Format, Diagnostics,
//! Commands and Live ones that ask take theirs, task 4.5). Its own test
//! binary (the open path is one per process). Needs the `[patch]` of
//! `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use log_nsh::view_testing::{self as vt, Seen};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::{Value, json};
use std::io::Write;
use std::time::Duration;

// ERROR at rows 3 and 5 (0-based).
const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting payment service\n\
2026-12-08 10:00:02.000 WARN api payment timeout on gateway\n\
2026-12-08 10:00:03.000 INFO api checkout ok\n\
2026-12-08 10:00:04.000 ERROR billing payment refused\n\
2026-12-08 10:00:05.000 INFO api timeout talking to cache\n\
2026-12-08 10:00:06.000 ERROR billing code 503 from upstream\n";

/// Runs `f` on a tokio runtime in its own thread while the test thread keeps
/// the headless app going (as the MCP Server's handlers run).
fn off_ui<R: Send + 'static>(app: &mut Headless, f: impl Future<Output = R> + Send + 'static) -> R {
    let t = std::thread::spawn(move || tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f));
    while !t.is_finished() {
        app.wait(Duration::from_millis(20)).unwrap();
    }
    t.join().unwrap()
}

fn seen(app: &mut Headless, view: Option<u32>) -> Seen {
    off_ui(app, vt::seen(view))
}

/// Waits until View `view` holds what `done` asks for, and gives it.
fn wait_seen(app: &mut Headless, view: Option<u32>, done: impl Fn(&Seen) -> bool) -> Seen {
    let mut last = seen(app, view);
    for _ in 0..80 {
        if done(&last) {
            return last;
        }
        app.wait(Duration::from_millis(50)).unwrap();
        last = seen(app, view);
    }
    panic!("View {view:?} never got there: {last:?}");
}

fn run(app: &mut Headless, view: Option<u32>, id: &str, args: Value) -> Result<Value, String> {
    let id = id.to_string();
    off_ui(app, async move { vt::run_command(view, &id, args).await })
}

#[test]
fn commands_run_on_the_view_they_are_given() {
    let path = std::env::temp_dir().join(format!("log_nsh_command_args_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_cfg_command_args_{}", std::process::id()))) };
    log_nsh::set_open_path(Some(path.clone()));
    vt::enable();
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    let space = off_ui(&mut app, vt::shown_space()).expect("a log tab shows");
    let agent = Some(off_ui(&mut app, vt::open_agent_tab(1, space)).expect("an Agent Tab"));
    wait_seen(&mut app, agent, |s| s.space == Some(space));

    // The user is on row 1; the Agent Tab, in the background, on row 0.
    off_ui(&mut app, vt::select(None, 1));
    off_ui(&mut app, vt::select(agent, 0));

    // Next Error on the Agent Tab: its row 3; the user's stays.
    run(&mut app, agent, "navigate.next_error", Value::Null).unwrap();
    wait_seen(&mut app, agent, |s| s.selected == Some(3));
    run(&mut app, agent, "navigate.next_error", Value::Null).unwrap();
    wait_seen(&mut app, agent, |s| s.selected == Some(5));
    // None after: said back, nothing moves.
    run(&mut app, agent, "navigate.next_error", Value::Null).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(seen(&mut app, agent).selected, Some(5));
    assert_eq!(seen(&mut app, None).selected, Some(1), "the user's line stays");

    // Go to Time with `time`; without it, refused (it would ask the user).
    let out = run(&mut app, agent, "navigate.go_to_time", json!({ "time": "10:00:05" })).unwrap();
    assert!(out["time"].is_string(), "{out}");
    wait_seen(&mut app, agent, |s| s.selected == Some(4));
    let err = run(&mut app, agent, "navigate.go_to_time", Value::Null).unwrap_err();
    assert!(err.contains("missing `time`"), "{err}");
    let err = run(&mut app, agent, "navigate.go_to_time", json!({ "time": "nope" })).unwrap_err();
    assert!(err.contains("not a time"), "{err}");
    assert_eq!(seen(&mut app, None).selected, Some(1), "the user's line stays");

    // Previous Bookmark with none: said back as the result.
    let out = run(&mut app, agent, "navigate.prev_bookmark", Value::Null).unwrap();
    assert_eq!(out["message"], "No Bookmark before this line", "{out}");

    // Find in Log with `text`: the Agent Tab's Search, worked out there; the user's empty.
    run(&mut app, agent, "search.find", json!({ "text": "payment" })).unwrap();
    let s = wait_seen(&mut app, agent, |s| !s.searching && s.matches == vec![0, 1, 3]);
    assert_eq!(s.query, "payment");
    assert_eq!(seen(&mut app, None).query, "");
    let out = run(&mut app, agent, "search.regex", Value::Null).unwrap();
    assert_eq!(out["on"], true, "{out}");
    assert!(seen(&mut app, agent).regex && !seen(&mut app, None).regex);

    // A Bookmark on the Agent Tab's line; then Next Bookmark from row 0 finds it.
    let out = run(&mut app, agent, "bookmark.add_lines", Value::Null).unwrap();
    assert_eq!(out["row"], 4, "{out}");
    off_ui(&mut app, vt::select(agent, 0));
    run(&mut app, agent, "navigate.next_bookmark", Value::Null).unwrap();
    wait_seen(&mut app, agent, |s| s.selected == Some(4));

    // On the window: refused for the Agent Tab in the background, as is one not moved yet.
    let err = run(&mut app, agent, "panel.filter", Value::Null).unwrap_err();
    assert!(err.contains("only on the tab shown"), "{err}");
    let err = run(&mut app, agent, "highlight.color", json!({ "color": "Green" })).unwrap_err();
    assert!(err.contains("only on the tab shown"), "{err}");
    let err = run(&mut app, agent, "workspace.close_all_tabs", Value::Null).unwrap_err();
    assert!(err.contains("only on the tab shown"), "{err}");
    assert_eq!(off_ui(&mut app, vt::tabs()).len(), 2, "nothing closed");

    // The user's tab: Next Error runs as from the Command Palette.
    run(&mut app, None, "navigate.next_error", Value::Null).unwrap();
    wait_seen(&mut app, None, |s| s.selected == Some(3));
    assert_eq!(seen(&mut app, agent).selected, Some(4), "the Agent Tab's line stays");

    // Task 4.8: every Command that asks takes `args` (the ids that do not, named).
    let bad = off_ui(&mut app, vt::asking_without_args());
    assert!(bad.is_empty(), "Commands that ask but take no args: {}", bad.join(", "));
}
