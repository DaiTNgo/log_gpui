//! The MCP tools that read rows, `read_rows` and `search_rows` (openspec
//! add-mcp-server, task 3.8), headless (`nsh-testing`): a slice with source
//! and line, every row while a Filter is on, past the end, a Log Space no tab
//! reads, a Search Expression, a bad regex, paging with `from_row`, and the
//! user's Search left as it was. Its own test binary (the open path is one
//! per process). Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use log_nsh::mcp::rows::{ReadRows, SearchRows, testing};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::Value;
use std::io::Write;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting payment service\n\
2026-12-08 10:00:02.000 WARN api payment timeout on gateway\n\
2026-12-08 10:00:03.000 INFO api checkout ok\n\
2026-12-08 10:00:04.000 ERROR billing payment refused\n\
2026-12-08 10:00:05.000 INFO api timeout talking to cache\n\
2026-12-08 10:00:06.000 ERROR billing code 503 from upstream\n";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn wait_for_text(app: &mut Headless, t: &str) {
    for _ in 0..60 {
        if has(app, t) {
            return;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("{t:?} never showed: {:?}", texts(app));
}

/// Runs `f` on a tokio runtime in its own thread while the test thread keeps
/// the headless app going (as the server's handlers run).
fn off_ui<R: Send + 'static>(app: &mut Headless, f: impl Future<Output = R> + Send + 'static) -> R {
    let t = std::thread::spawn(move || tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f));
    while !t.is_finished() {
        app.wait(Duration::from_millis(20)).unwrap();
    }
    t.join().unwrap()
}

fn read(app: &mut Headless, space: Option<u64>, from_row: u64, count: u64) -> Result<Value, String> {
    off_ui(app, testing::read_rows(ReadRows { space, from_row, count, ..Default::default() }))
}

fn find(app: &mut Headless, query: &str, regex: bool, from_row: u64, limit: u64) -> Result<Value, String> {
    let a = SearchRows { space: None, query: query.to_string(), regex, from_row, limit, ..Default::default() };
    off_ui(app, testing::search_rows(a))
}

fn rows_of(v: &Value) -> Vec<u64> {
    v["rows"].as_array().unwrap().iter().map(|r| r["row"].as_u64().unwrap()).collect()
}

#[test]
fn read_rows_and_search_rows() {
    let path = std::env::temp_dir().join(format!("log_nsh_mcp_rows_{}.log", std::process::id()));
    std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", std::env::temp_dir().join(format!("log_nsh_cfg_mcp_rows_{}", std::process::id()))) };
    log_nsh::set_open_path(Some(path.clone()));
    testing::enable();
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    assert!(has(&app, "6 lines"), "{:?}", texts(&app));
    let id = off_ui(&mut app, testing::shown_space()).expect("a log tab shows");
    let name = path.file_name().unwrap().to_str().unwrap().to_string();

    // A slice: rows 1..3, each with its time, level, message, Source File and line.
    let v = read(&mut app, Some(id), 1, 3).unwrap();
    assert_eq!(v["len"], 6);
    assert_eq!(rows_of(&v), [1, 2, 3]);
    let r = &v["rows"][0];
    assert_eq!(r["level"], "WARN", "{r}");
    assert!(r["time"].as_str().unwrap().contains("10:00:02"), "{r}");
    assert!(r["message"].as_str().unwrap().contains("payment timeout on gateway"), "{r}");
    assert_eq!(r["source"], name.as_str(), "{r}");
    assert_eq!(r["line"], 2, "{r}");
    assert!(r["fields"].is_object(), "{r}");
    assert!(r.get("level_color").is_none(), "no colors: {r}");
    // `space` left out: the Log Space of the log tab shown.
    assert_eq!(read(&mut app, None, 1, 3).unwrap(), v);
    // `count` over 500 is cut, not an error.
    assert_eq!(rows_of(&read(&mut app, None, 0, 100_000).unwrap()), [0, 1, 2, 3, 4, 5]);

    // Past the end: no rows, and `len`.
    let v = read(&mut app, None, 6, 10).unwrap();
    assert_eq!((v["len"].as_u64(), rows_of(&v).len()), (Some(6), 0));
    let v = read(&mut app, None, u64::MAX, 10).unwrap();
    assert_eq!((v["len"].as_u64(), rows_of(&v).len()), (Some(6), 0));

    // The user's Search: "timeout", 2 Matches.
    app.clear("id:search").unwrap();
    app.type_text("id:search", "timeout").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(has(&app, "2 matches"), "{:?}", texts(&app));

    // search_rows: a Search Expression, as the app's Search finds it.
    let v = find(&mut app, "payment", false, 0, 50).unwrap();
    assert_eq!((v["total"].as_u64(), v["len"].as_u64()), (Some(3), Some(6)));
    assert_eq!(rows_of(&v), [0, 1, 3]);
    assert_eq!(v["rows"][2]["message"].as_str().map(|m| m.contains("refused")), Some(true), "{v}");
    let v = find(&mut app, "PAYMENT && timeout", false, 0, 50).unwrap();
    assert_eq!(rows_of(&v), [1]);
    // Regex, case-insensitive.
    let v = find(&mut app, r"5\d\d|REFUSED", true, 0, 50).unwrap();
    assert_eq!(rows_of(&v), [3, 5]);
    // Paging: `limit`, then on from the row after the last one.
    let v = find(&mut app, "payment || timeout", false, 0, 2).unwrap();
    assert_eq!((v["total"].as_u64(), rows_of(&v)), (Some(4), vec![0, 1]));
    let v = find(&mut app, "payment || timeout", false, 2, 2).unwrap();
    assert_eq!((v["total"].as_u64(), rows_of(&v)), (Some(4), vec![3, 4]));
    let v = find(&mut app, "payment || timeout", false, 5, 2).unwrap();
    assert_eq!((v["total"].as_u64(), rows_of(&v).len()), (Some(4), 0));
    // A bad regex: the reason, as the Search field gives it.
    let e = find(&mut app, "(abc", true, 0, 10).unwrap_err();
    assert!(e.starts_with("Not a valid regex"), "{e}");
    let e = find(&mut app, "payment &&", false, 0, 10).unwrap_err();
    assert!(!e.is_empty(), "a bad Search Expression: {e}");
    assert!(find(&mut app, "  ", false, 0, 10).is_err(), "an empty query");

    // The user's Search is as it was: the field, its Matches, no error shown.
    app.wait(Duration::from_millis(400)).unwrap();
    assert_eq!(app.screen().input_text("id:search"), Ok(Some("timeout")));
    assert!(has(&app, "2 matches"), "the Matches stay: {:?}", texts(&app));
    assert_eq!(app.screen().count("id:search-wrong").unwrap(), 0, "no error in the field");

    // A Filter on (ERROR only): read_rows still gives every row.
    app.press("id:fcol-level").unwrap();
    for _ in 0..60 {
        if app.screen().count("id:fval-level-error").unwrap_or(0) > 0 {
            break;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    app.press("id:fval-level-error").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    let v = read(&mut app, None, 0, 10).unwrap();
    assert_eq!(rows_of(&v), [0, 1, 2, 3, 4, 5]);
    assert_eq!(v["rows"][0]["level"], "INFO", "the INFO row at the top: {v}");
    assert_eq!(find(&mut app, "api", false, 0, 50).unwrap()["total"], 4, "search_rows too");

    // No such Log Space.
    let e = read(&mut app, Some(id + 1000), 0, 10).unwrap_err();
    assert!(e.contains("not found"), "{e}");
    // Its tab closed: the Log Space stays in the sidebar, not read; no tab opens.
    app.press(&format!("id:close-tab-{id}")).unwrap();
    app.wait(Duration::from_millis(300)).unwrap();
    assert_eq!(off_ui(&mut app, testing::shown_space()), None);
    let e = read(&mut app, Some(id), 0, 10).unwrap_err();
    assert!(e.contains("not opened") && e.contains("open_tab"), "{e}");
    let e = off_ui(&mut app, testing::search_rows(SearchRows { space: Some(id), query: "api".into(), regex: false, from_row: 0, limit: 5, ..Default::default() })).unwrap_err();
    assert!(e.contains("not opened"), "{e}");
    assert_eq!(off_ui(&mut app, testing::shown_space()), None, "the tool opened no tab");
    // No log tab: `space` left out is an error.
    let e = read(&mut app, None, 0, 10).unwrap_err();
    assert!(e.contains("No log tab"), "{e}");

    let _ = std::fs::remove_file(&path);
}
