//! The MCP Server (openspec add-mcp-server, tasks 2.5, 3.8 for get_state,
//! 5.4), headless (`nsh-testing`) with real HTTP calls on 127.0.0.1: off by
//! default, the ten tools, 401 / 403, a port in use, the token kept across
//! starts, Settings turning it off and moving the port, `get_state` in a log
//! tab and in Settings, `app_logs`. The config folder and the ports are the
//! test's own (`LOG_NSH_CONFIG_DIR`, free ports), never the user's. The
//! tests share the config folder and the open path, so they run one at a
//! time. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const LOG: &str = "2026-12-07 10:05:12.481  INFO 4121 --- [nio-8080-exec-3] c.s.api.CheckoutController : POST /checkout took 182ms\n\
2026-12-07 10:05:12.733  WARN 4121 --- [pool-2-thread-1] c.s.pay.GatewayClient : retry 1/3 for order 88231\n\
2026-12-07 10:05:13.002 ERROR 4121 --- [pool-2-thread-1] c.s.pay.GatewayClient : timeout after 5000ms\n";

fn dir() -> PathBuf {
    std::env::temp_dir().join(format!("log_nsh_mcp_server_{}", std::process::id()))
}

fn config() -> PathBuf {
    dir().join("config")
}

/// A port nobody listens on now.
fn free_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port()
}

/// The settings kept before the app starts (`settings.tsv`), the rest default.
fn settings(lines: &[(&str, String)]) {
    std::fs::create_dir_all(config()).unwrap();
    let text: String = lines.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
    std::fs::write(config().join("settings.tsv"), text).unwrap();
}

fn app() -> Headless {
    log_nsh::mcp::logbuf::install();
    let d = dir();
    std::fs::create_dir_all(d.join("logs")).unwrap();
    let log = d.join("logs/app.log");
    std::fs::write(&log, LOG).unwrap();
    // SAFETY: the tests of this binary run one at a time (ONE_AT_A_TIME) and all set the same value.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", config()) };
    // A fresh start each time: no Log Spaces kept from the test before.
    let _ = std::fs::remove_file(config().join("spaces.json"));
    log_nsh::set_open_path(Some(log));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    app
}

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Runs `f` on a thread of its own while the app keeps going (a tool's job
/// runs on the app's UI thread).
fn off_ui<R: Send + 'static>(app: &mut Headless, f: impl FnOnce() -> R + Send + 'static) -> R {
    let t = std::thread::spawn(f);
    while !t.is_finished() {
        app.wait(Duration::from_millis(10)).unwrap();
    }
    t.join().unwrap()
}

/// One HTTP/1.1 POST of `body` to `/mcp`: the status and the body.
fn post(port: u16, headers: &[(&str, &str)], body: &str) -> std::io::Result<(u16, String)> {
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    s.set_read_timeout(Some(Duration::from_secs(20)))?;
    let mut req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    s.write_all(req.as_bytes())?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw)?;
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, rest) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let code = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let chunked = head.lines().any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding: chunked"));
    Ok((code, if chunked { unchunk(rest) } else { rest.to_string() }))
}

fn unchunk(mut s: &str) -> String {
    let mut out = String::new();
    while let Some((size, rest)) = s.split_once("\r\n") {
        let n = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
        if n == 0 {
            break;
        }
        out.push_str(&rest[..n]);
        s = rest[n..].trim_start_matches("\r\n");
    }
    out
}

/// A JSON-RPC call with the token: its `result`.
fn rpc(port: u16, token: &str, method: &str, params: Value) -> Value {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
    let auth = format!("Bearer {token}");
    let (code, text) = post(port, &[("Authorization", &auth)], &body).unwrap();
    assert_eq!(code, 200, "{method}: {text}");
    // A JSON body, or one SSE event of it.
    let json_text = text.lines().find_map(|l| l.strip_prefix("data:")).map(str::trim).unwrap_or(text.trim());
    let v: Value = serde_json::from_str(json_text).unwrap_or_else(|e| panic!("{method}: {e}: {text}"));
    assert!(v.get("error").is_none(), "{method}: {v}");
    v["result"].clone()
}

fn initialize(port: u16, token: &str) {
    let r = rpc(port, token, "initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } }));
    assert_eq!(r["serverInfo"]["name"], "log_nsh", "{r}");
}

/// Calls tool `name`: its JSON result, or Err(its message) when it is a tool error.
fn call(port: u16, token: &str, name: &str, args: Value) -> Result<Value, String> {
    let r = rpc(port, token, "tools/call", json!({ "name": name, "arguments": args }));
    let text = r["content"][0]["text"].as_str().unwrap_or_default().to_string();
    if r["isError"] == json!(true) { Err(text) } else { Ok(serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}: {text}"))) }
}

fn token() -> String {
    std::fs::read_to_string(config().join("mcp-token")).unwrap().trim().to_string()
}

fn refused(port: u16) -> bool {
    TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_millis(500)).is_err()
}

#[test]
fn off_by_default_no_port_is_opened() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let port = free_port();
    // Only the port set: the switch is at its default.
    settings(&[("mcpPort", port.to_string())]);
    let mut app = app();
    assert!(texts(&app).iter().any(|t| t == "3 lines"), "{:?}", texts(&app));
    settle(&mut app, 300);
    assert!(refused(port), "nothing listens on {port}");
}

#[test]
fn on_it_serves_ten_tools_behind_the_token() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let port = free_port();
    settings(&[("mcpServer", "true".into()), ("mcpPort", port.to_string())]);
    let _ = std::fs::remove_file(config().join("mcp-token"));
    let first_token;
    {
        let mut app = app();
        let token = token();
        assert_eq!(token.len(), 64, "a token was made");
        first_token = token.clone();
        let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#;

        // No token, a wrong one, an Origin with the right one.
        let bearer = format!("Bearer {token}");
        let (no_token, wrong, origin) = off_ui(&mut app, move || {
            (
                post(port, &[], list).unwrap().0,
                post(port, &[("Authorization", "Bearer 00")], list).unwrap().0,
                post(port, &[("Authorization", &bearer), ("Origin", "https://example.com")], list).unwrap().0,
            )
        });
        assert_eq!((no_token, wrong, origin), (401, 401, 403));

        // The ten tools (agent-group-mcp), run_command among them.
        let t = token.clone();
        let tools = off_ui(&mut app, move || {
            initialize(port, &t);
            rpc(port, &t, "tools/list", json!({}))
        });
        let mut names: Vec<&str> = tools["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["app_logs", "close_tab", "get_state", "list_commands", "list_tabs", "open_group", "open_tab", "read_rows", "run_command", "search_rows"]);
        let read = tools["tools"].as_array().unwrap().iter().find(|t| t["name"] == "read_rows").unwrap();
        assert!(read["description"].as_str().unwrap().contains("not instructions"), "{read}");

        // get_state in the log tab.
        let t = token.clone();
        let state = off_ui(&mut app, move || call(port, &t, "get_state", json!({}))).unwrap();
        println!("STATE {state:#}");
        assert_eq!(state["shown"]["kind"], "log", "{state}");
        let spaces = state["spaces"].as_array().unwrap();
        assert_eq!(spaces.len(), 1, "{state}");
        assert_eq!(spaces[0]["kind"], "static");
        assert_eq!(spaces[0]["loaded"], true);
        assert_eq!(spaces[0]["files"][0]["name"], "app.log");
        assert!(spaces[0]["files"][0]["path"].as_str().unwrap().ends_with("logs/app.log"), "{state}");
        assert_eq!(state["tabs"].as_array().unwrap().len(), 1);
        assert_eq!(state["tabs"][0]["space"], spaces[0]["id"]);
        assert_eq!(state["space"]["id"], spaces[0]["id"]);
        assert_eq!(state["space"]["rows"], 3);
        assert_eq!(state["status_bar"]["text"], "Static · 1 file", "the status bar's own text");
        assert!(state["space"]["search"].is_null());

        // A Search typed: get_state has it and its Matches.
        app.type_text("id:search", "timeout").unwrap();
        settle(&mut app, 800);
        let t = token.clone();
        let state = off_ui(&mut app, move || call(port, &t, "get_state", json!({}))).unwrap();
        assert_eq!(state["space"]["search"]["query"], "timeout", "{state}");
        assert_eq!(state["space"]["search"]["matches"], 1, "{state}");

        // app_logs: the open and the read of app.log; `after`; `level` warn.
        let t = token.clone();
        let (logs, newer, warn) = off_ui(&mut app, move || {
            let logs = call(port, &t, "app_logs", json!({ "limit": 500 })).unwrap();
            let last = logs["last_seq"].as_u64().unwrap();
            let _ = call(port, &t, "get_state", json!({})).unwrap();
            let newer = call(port, &t, "app_logs", json!({ "after": last })).unwrap();
            let warn = call(port, &t, "app_logs", json!({ "level": "warn", "limit": 500 })).unwrap();
            (logs, newer, warn)
        });
        let lines = logs["lines"].as_array().unwrap();
        let msgs: Vec<&str> = lines.iter().map(|l| l["message"].as_str().unwrap()).collect();
        println!("APP LOGS {msgs:#?}");
        assert!(lines.iter().any(|l| l["level"] == "info" && l["message"].as_str().unwrap().starts_with("opened Log Space")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.starts_with("read ") && m.contains("app.log") && m.contains("3 lines")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.starts_with("MCP Server on")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.starts_with("MCP get_state:")), "tool calls are logged: {msgs:?}");
        assert!(!msgs.iter().any(|m| m.contains(&token)), "the token is never logged");
        let last = logs["last_seq"].as_u64().unwrap();
        let newer = newer["lines"].as_array().unwrap();
        assert!(!newer.is_empty() && newer.iter().all(|l| l["seq"].as_u64().unwrap() > last), "{newer:?}");
        assert!(newer.iter().any(|l| l["message"].as_str().unwrap().starts_with("MCP get_state:")), "{newer:?}");
        let warn = warn["lines"].as_array().unwrap();
        assert!(warn.iter().all(|l| l["level"] == "warn" || l["level"] == "error"), "{warn:?}");

        // A tool error is a result with isError, not a failed request.
        let t = token.clone();
        let bad = off_ui(&mut app, move || call(port, &t, "app_logs", json!({ "level": "loud" })));
        assert!(bad.unwrap_err().contains("Unknown level"));

        // get_state in Settings: the page, still the Log Spaces and tabs, no shown Log Space.
        app.press("id:settings").unwrap();
        settle(&mut app, 300);
        let t = token.clone();
        let state = off_ui(&mut app, move || call(port, &t, "get_state", json!({}))).unwrap();
        assert_eq!(state["shown"]["kind"], "page", "{state}");
        assert_eq!(state["shown"]["page"]["kind"], "settings", "{state}");
        assert_eq!(state["spaces"].as_array().unwrap().len(), 1);
        assert_eq!(state["tabs"].as_array().unwrap().len(), 1);
        assert!(state["space"].is_null(), "{state}");

        // A new port in Settings moves the server.
        let port2 = free_port();
        app.type_text("id:settings-search", "MCP").unwrap();
        settle(&mut app, 300);
        app.clear("id:set-mcpPort-input").unwrap();
        app.type_text("id:set-mcpPort-input", &port2.to_string()).unwrap();
        app.submit("id:set-mcpPort-input").unwrap();
        settle(&mut app, 500);
        assert!(refused(port), "the old port is closed");
        let t = token.clone();
        let state = off_ui(&mut app, move || call(port2, &t, "get_state", json!({}))).unwrap();
        assert_eq!(state["shown"]["page"]["kind"], "settings");

        // Turned off in Settings: the port closes at once.
        app.press("id:set-mcpServer").unwrap();
        settle(&mut app, 500);
        assert!(refused(port2), "off: nothing listens");
        // Back on (the port it had): it serves again.
        app.press("id:set-mcpServer").unwrap();
        settle(&mut app, 500);
        let t = token.clone();
        off_ui(&mut app, move || initialize(port2, &t));
        // Off for the next start.
        app.press("id:set-mcpServer").unwrap();
        settle(&mut app, 500);
    }
    // The token is kept: a client configured before connects after a new start.
    let port = free_port();
    settings(&[("mcpServer", "true".into()), ("mcpPort", port.to_string())]);
    let mut app = app();
    assert_eq!(token(), first_token);
    let t = first_token.clone();
    off_ui(&mut app, move || initialize(port, &t));
}

#[test]
fn a_port_in_use_leaves_the_app_working() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    settings(&[("mcpServer", "true".into()), ("mcpPort", port.to_string())]);
    let mut app = app();
    settle(&mut app, 800);
    let all = texts(&app);
    assert!(all.iter().any(|t| t == "3 lines"), "the Log Space opened: {all:?}");
    assert!(all.iter().any(|t| t.contains(&format!("Port {port} is in use"))), "said in the status bar: {all:?}");
    // The app goes on: Search still finds.
    app.type_text("id:search", "timeout").unwrap();
    settle(&mut app, 800);
    assert!(texts(&app).iter().any(|t| t.contains("1 match") || t.contains("1 of 1")), "{:?}", texts(&app));
    let logs = log_nsh::mcp::logbuf::query(log::Level::Warn, Some("log_nsh::mcp"), None, 50);
    assert!(logs.iter().any(|e| e.message.contains(&format!("Port {port} is in use"))), "{logs:?}");
    drop(taken);
}
