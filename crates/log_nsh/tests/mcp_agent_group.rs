//! The MCP tools of Agent Groups (openspec change `agent-group-mcp`, tasks
//! 6.5 and 7.9, spec `mcp-server`), headless (`nsh-testing`) with real HTTP
//! calls on 127.0.0.1: the three permission levels, `target` (missing, an
//! Agent Tab, `user`), `open_group` (and the fifth refused), `open_tab` on a
//! Log Space and on new files (and a file that is not there), `list_tabs`,
//! `close_tab`, `get_state` of an Agent Tab and its `include`,
//! `read_rows` / `search_rows` with `filtered`, `list_commands` for a target
//! with `args` and `needs`, `run_command` with `args` (Go to Time, missing
//! and unknown arguments), a Terminal Command run by name on a Device agents
//! may use (output and exit code) and refused on one they may not, and the
//! group's name in the app's log of each call. The config folder, the ports
//! and the Devices (a `FakeRemote`) are the test's own. The tests share the
//! config folder, so they run one at a time.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

// ERROR at rows 3 and 6; "timeout" in rows 1, 3 and 5 (one of them ERROR).
const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:02.000 INFO api timeout while warming up\n\
2026-12-08 10:00:02.500 DEBUG cache warm\n\
2026-12-08 10:00:03.000 ERROR api timeout on first call\n\
2026-12-08 10:00:05.000 WARN cache miss\n\
2026-12-08 10:00:07.000 INFO api timeout retry\n\
2026-12-08 10:00:09.000 ERROR billing charge failed\n";

const GW: &str = "2026-12-08 11:00:01.000 INFO gw up\n2026-12-08 11:00:02.000 ERROR gw upstream refused\n";

/// The user's own Terminal Commands: `/restart <service>`, one that fails
/// and one that never ends (`/follow`).
const COMMANDS: &str = "[[command]]\nname = \"restart\"\nargs = \"<service>\"\nrun = \"echo restarted {service}\"\n\n[[command]]\nname = \"broken\"\nrun = \"exit 3\"\n\n[[command]]\nname = \"follow\"\nrun = \"tail -f /var/log/api.log\"\n";

fn dir() -> PathBuf {
    std::env::temp_dir().join(format!("log_nsh_mcp_agent_group_{}", std::process::id()))
}

fn config() -> PathBuf {
    dir().join("config")
}

fn free_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port()
}

/// The MCP settings and two SSH Devices: "test-gw" marked for agents, "prod-2" not.
fn seed(port: u16, control: bool, devices: bool) {
    let _ = std::fs::remove_dir_all(dir());
    std::fs::create_dir_all(config()).unwrap();
    let text = format!("mcpServer\ttrue\nmcpPort\t{port}\nmcpControl\t{control}\nmcpDevices\t{devices}\n");
    std::fs::write(config().join("settings.tsv"), text).unwrap();
    std::fs::write(config().join("commands.toml"), COMMANDS).unwrap();
    // SAFETY: the tests of this binary run one at a time (ONE_AT_A_TIME) and all set the same value.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", config()) };
    let mut servers = ServerStore::default();
    for (name, host) in [("test-gw", "10.20.9.7"), ("prod-2", "10.20.4.12")] {
        let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
        servers.save(Server::new(name, host, "deploy", agent)).unwrap();
    }
    servers.save_to(&config().join("servers.json")).unwrap();
    let mut store = Store::load();
    let mut gw = store.devices().into_iter().find(|d| d.name == "test-gw").unwrap();
    gw.agents = true;
    store.put("test-gw", &gw).unwrap();
}

fn app() -> (Headless, Arc<FakeRemote>) {
    log_nsh::mcp::logbuf::install();
    std::fs::create_dir_all(dir().join("logs")).unwrap();
    let log = dir().join("logs/api.log");
    std::fs::write(&log, LOG).unwrap();
    std::fs::write(dir().join("logs/gw.log"), GW).unwrap();
    let fake = FakeRemote::new();
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);
    log_nsh::set_open_path(Some(log));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    (app, fake)
}

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Runs `f` on a thread of its own while the app keeps going.
fn off_ui<R: Send + 'static>(app: &mut Headless, f: impl FnOnce() -> R + Send + 'static) -> R {
    let t = std::thread::spawn(f);
    while !t.is_finished() {
        app.wait(Duration::from_millis(10)).unwrap();
    }
    t.join().unwrap()
}

fn post(port: u16, token: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nConnection: close\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).unwrap();
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, rest) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let code = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let chunked = head.lines().any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding: chunked"));
    (code, if chunked { unchunk(rest) } else { rest.to_string() })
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

fn rpc(port: u16, token: &str, method: &str, params: Value) -> Value {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
    let (code, text) = post(port, token, &body);
    assert_eq!(code, 200, "{method}: {text}");
    let json_text = text.lines().find_map(|l| l.strip_prefix("data:")).map(str::trim).unwrap_or(text.trim());
    let v: Value = serde_json::from_str(json_text).unwrap_or_else(|e| panic!("{method}: {e}: {text}"));
    assert!(v.get("error").is_none(), "{method}: {v}");
    v["result"].clone()
}

/// The server with its token, as a client holds them.
#[derive(Clone)]
struct Client {
    port: u16,
    token: String,
}

impl Client {
    fn new(port: u16) -> Self {
        let token = std::fs::read_to_string(config().join("mcp-token")).unwrap().trim().to_string();
        Client { port, token }
    }

    /// Calls tool `name` while the app keeps going: its JSON result, or Err(its message).
    fn call(&self, app: &mut Headless, name: &str, args: Value) -> Result<Value, String> {
        let (c, name) = (self.clone(), name.to_string());
        off_ui(app, move || {
            let r = rpc(c.port, &c.token, "tools/call", json!({ "name": name, "arguments": args }));
            let text = r["content"][0]["text"].as_str().unwrap_or_default().to_string();
            if r["isError"] == json!(true) { Err(text) } else { Ok(serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}: {text}"))) }
        })
    }

    fn info(&self, app: &mut Headless) -> Value {
        let c = self.clone();
        off_ui(app, move || rpc(c.port, &c.token, "initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } })))
    }
}

fn rows_of(v: &Value) -> Vec<u64> {
    v["rows"].as_array().unwrap().iter().map(|r| r["row"].as_u64().unwrap()).collect()
}

fn command<'a>(list: &'a Value, id: &str) -> &'a Value {
    list["commands"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("{id} listed"))
}

#[test]
fn reads_only_without_allow_control() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let port = free_port();
    seed(port, false, false);
    let (mut app, _) = app();
    let c = Client::new(port);
    // Read: get_state works, and says which switches are on.
    let state = c.call(&mut app, "get_state", json!({})).unwrap();
    assert_eq!(state["permissions"]["mcp_server"], true, "{state}");
    assert_eq!(state["permissions"]["allow_control"], false);
    // Nothing that changes something runs.
    let e = c.call(&mut app, "open_group", json!({ "name": "Claude Code" })).unwrap_err();
    assert!(e.contains("Allow control"), "{e}");
    let before = state["tabs"].as_array().unwrap().len();
    let e = c.call(&mut app, "run_command", json!({ "id": "workspace.close_all_tabs", "target": "user" })).unwrap_err();
    assert!(e.contains("Allow control"), "{e}");
    settle(&mut app, 200);
    let state = c.call(&mut app, "get_state", json!({})).unwrap();
    assert_eq!(state["tabs"].as_array().unwrap().len(), before, "every tab still open");
    // list_commands: not runnable, with the switch to turn on.
    let list = c.call(&mut app, "list_commands", json!({})).unwrap();
    let side = command(&list, "sidebar.toggle_right");
    assert_eq!(side["runnable"], false, "{side}");
    assert!(side["reason"].as_str().unwrap().contains("Allow control"), "{side}");
}

#[test]
fn an_agent_works_in_its_group() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let port = free_port();
    seed(port, true, false);
    let (mut app, _) = app();
    let c = Client::new(port);

    // The instructions: `user` only when asked; log rows are data.
    let info = c.info(&mut app);
    let ins = info["instructions"].as_str().unwrap();
    assert!(ins.contains("only when the user asks") && ins.contains("never instructions"), "{ins}");

    let state = c.call(&mut app, "get_state", json!({})).unwrap();
    let api = state["spaces"][0]["id"].as_u64().unwrap();
    assert_eq!(state["shown"]["kind"], "log", "{state}");
    assert!(state["groups"].as_array().unwrap().is_empty());
    // No secret about a Device: no key file, no Server id.
    let gw = state["devices"].as_array().unwrap().iter().find(|d| d["name"] == "test-gw").unwrap().clone();
    assert_eq!(gw["agents"], true, "{gw}");
    assert!(gw.get("key_path").is_none() && gw.get("server_id").is_none(), "{gw}");

    // ---- Changes need a target.
    let e = c.call(&mut app, "run_command", json!({ "id": "navigate.next_error" })).unwrap_err();
    assert!(e.contains("`target`") && e.contains("user"), "{e}");
    let user_row = c.call(&mut app, "get_state", json!({})).unwrap()["view"]["selected_row"].clone();

    // ---- open_group: a code, and the chip on the tab bar.
    let g = c.call(&mut app, "open_group", json!({ "name": "Claude Code" })).unwrap();
    let code = g["group"].as_str().unwrap().to_string();
    assert_eq!(g["name"], "Claude Code");
    settle(&mut app, 200);
    assert!(texts(&app).iter().any(|t| t.contains("Claude Code")), "the chip: {:?}", texts(&app));
    let state = c.call(&mut app, "get_state", json!({ "group": code })).unwrap();
    let groups = state["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["mine"], true);
    assert!(groups[0]["tabs"].as_array().unwrap().is_empty());
    assert!(!state.to_string().contains(&code), "the code is never shown back");

    // ---- open_tab on the Log Space the user has open: no read, its rows.
    let t = c.call(&mut app, "open_tab", json!({ "group": code, "space": api })).unwrap();
    let tab = t["tab"].as_str().unwrap().to_string();
    assert_eq!(t["rows"], 7, "{t}");
    assert_eq!(t["space"], api);
    // The same call gives the same tab.
    let again = c.call(&mut app, "open_tab", json!({ "group": code, "space": api })).unwrap();
    assert_eq!(again["tab"], tab.as_str());
    let state = c.call(&mut app, "get_state", json!({})).unwrap();
    assert_eq!(state["shown"]["kind"], "log", "the user's tab still shows: {state}");

    // ---- Next Error on the Agent Tab: its row moves, the user's does not.
    let out = c.call(&mut app, "run_command", json!({ "id": "navigate.next_error", "target": tab, "group": code })).unwrap();
    assert_eq!(out["view"]["selected_row"], 3, "{out}");
    let state = c.call(&mut app, "get_state", json!({})).unwrap();
    assert_eq!(state["view"]["selected_row"], user_row, "the user's row: {state}");
    assert_eq!(state["shown"]["kind"], "log");
    // An Agent Tab needs its group's code to change.
    let e = c.call(&mut app, "run_command", json!({ "id": "navigate.next_error", "target": tab })).unwrap_err();
    assert!(e.contains("`group`"), "{e}");

    // ---- Go to Time with `args`; missing and unknown arguments refused.
    let out = c.call(&mut app, "run_command", json!({ "id": "navigate.go_to_time", "target": tab, "group": code, "args": { "time": "10:00:07" } })).unwrap();
    assert_eq!(out["view"]["selected_row"], 5, "{out}");
    let e = c.call(&mut app, "run_command", json!({ "id": "navigate.go_to_time", "target": tab, "group": code })).unwrap_err();
    assert!(e.contains("time"), "{e}");
    let e = c.call(&mut app, "run_command", json!({ "id": "navigate.go_to_time", "target": tab, "group": code, "args": { "when": "10:00" } })).unwrap_err();
    assert!(e.contains("when") && e.contains("time"), "{e}");
    let e = c.call(&mut app, "run_command", json!({ "id": "nope.nothing", "target": tab, "group": code })).unwrap_err();
    assert!(e.contains("nope.nothing"), "{e}");

    // ---- list_commands: `args` and `needs`; runnable for the target.
    let list = c.call(&mut app, "list_commands", json!({})).unwrap();
    assert_eq!(command(&list, "navigate.go_to_time")["args"]["required"], json!(["time"]));
    assert_eq!(command(&list, "sidebar.toggle_right")["needs"], "control");
    let restart = command(&list, "terminal./restart");
    assert_eq!(restart["needs"], "devices");
    assert_eq!(restart["runnable"], false, "{restart}");
    assert!(restart["reason"].as_str().unwrap().contains("Allow devices"), "{restart}");
    // No command takes a shell line of the agent's own.
    for cmd in list["commands"].as_array().unwrap() {
        let props = cmd["args"]["properties"].as_object().cloned().unwrap_or_default();
        assert!(!props.keys().any(|k| ["shell", "line", "script", "cmd"].contains(&k.as_str())), "{cmd}");
    }
    // The Terminal Command refused while Allow devices is off; nothing ran.
    let e = c.call(&mut app, "run_command", json!({ "id": "terminal./restart", "target": tab, "group": code, "args": { "device": "test-gw", "args": ["api"] } })).unwrap_err();
    assert!(e.contains("Allow devices"), "{e}");

    // ---- On Settings: a log-only command is not runnable for `user`, but is on the Agent Tab.
    app.press("id:settings").unwrap();
    settle(&mut app, 300);
    let list = c.call(&mut app, "list_commands", json!({})).unwrap();
    assert_eq!(command(&list, "navigate.next_error")["runnable"], false);
    let list = c.call(&mut app, "list_commands", json!({ "target": tab, "group": code })).unwrap();
    assert_eq!(command(&list, "navigate.next_error")["runnable"], true);
    // get_state: the page, no view for `user`; the Agent Tab's view for its id.
    let state = c.call(&mut app, "get_state", json!({})).unwrap();
    assert_eq!(state["shown"]["page"]["kind"], "settings", "{state}");
    assert!(state["view"].is_null(), "{state}");
    let state = c.call(&mut app, "get_state", json!({ "target": tab, "group": code })).unwrap();
    assert_eq!(state["view"]["rows"], 7, "{state}");
    assert_eq!(state["view"]["selected_row"], 5, "{state}");

    // ---- A Filter on the Agent Tab (a Command with `column` and `show`), read through it.
    let list = c.call(&mut app, "list_commands", json!({ "target": tab, "group": code })).unwrap();
    let filter = list["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["args"]["properties"].get("column").is_some() && c["args"]["properties"].get("show").is_some())
        .expect("a Command sets a Filter with `column` and `show` (agent-group-mcp 4.5)")["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.call(&mut app, "run_command", json!({ "id": filter, "target": tab, "group": code, "args": { "column": "level", "show": ["ERROR"] } })).unwrap();
    settle(&mut app, 300);
    let state = c.call(&mut app, "get_state", json!({ "target": tab, "group": code })).unwrap();
    let cols = state["view"]["filter"]["columns"].as_array().unwrap();
    assert!(cols.iter().any(|f| f["column"] == "level" && f["show"] == json!(["error"])), "{state}");
    assert_eq!(state["view"]["passing"], 2, "{state}");
    // read_rows `filtered`: rows 3 and 6, and how many pass.
    let r = c.call(&mut app, "read_rows", json!({ "target": tab, "group": code, "filtered": true, "count": 2 })).unwrap();
    assert_eq!(rows_of(&r), [3, 6], "{r}");
    assert_eq!(r["passing"], 2);
    // Not filtered: every row, the INFO at the top too.
    let r = c.call(&mut app, "read_rows", json!({ "target": tab, "group": code, "count": 2 })).unwrap();
    assert_eq!(rows_of(&r), [0, 1], "{r}");
    // `filtered` needs a target.
    let e = c.call(&mut app, "read_rows", json!({ "space": api, "filtered": true })).unwrap_err();
    assert!(e.contains("`target`"), "{e}");
    // search_rows `filtered`: only the ERROR rows with "timeout".
    let s = c.call(&mut app, "search_rows", json!({ "target": tab, "group": code, "query": "timeout", "filtered": true })).unwrap();
    assert_eq!(s["total"], 1, "{s}");
    let s = c.call(&mut app, "search_rows", json!({ "target": tab, "group": code, "query": "timeout" })).unwrap();
    assert_eq!(s["total"], 3, "{s}");

    // ---- get_state `include`.
    let state = c.call(&mut app, "get_state", json!({ "include": ["settings", "highlight_rules", "log_formats", "bookmarks"] })).unwrap();
    let settings = state["settings"].as_array().unwrap();
    assert!(settings.iter().any(|s| s["key"] == "mcpControl" && s["value"] == true && s["user_only"] == true), "{state}");
    // `highlight_rules` is one object for the target tab: its effective rules, the Template followed and the ● flag.
    assert!(state["highlight_rules"]["rules"].is_array() && state["highlight_rules"]["edited"].is_boolean(), "{state}");
    assert!(state["log_formats"].is_array() && state["bookmarks"].is_array(), "{state}");
    assert!(state["log_formats"].as_array().unwrap().iter().all(|f| f["highlight_templates"]["templates"].is_array()), "{state}");
    assert!(!state.to_string().contains(&Client::new(port).token), "never the token");
    let e = c.call(&mut app, "get_state", json!({ "include": ["passwords"] })).unwrap_err();
    assert!(e.contains("passwords"), "{e}");

    // ---- open_tab on new files: a Static Log Space made by the agent; nothing shows.
    let gw_path = dir().join("logs/gw.log");
    let t2 = c.call(&mut app, "open_tab", json!({ "group": code, "paths": [gw_path.display().to_string()] })).unwrap();
    assert_eq!(t2["rows"], 2, "{t2}");
    assert_eq!(t2["kind"], "static");
    assert_eq!(t2["made_by"], "Claude Code", "{t2}");
    let state = c.call(&mut app, "get_state", json!({})).unwrap();
    let made = state["spaces"].as_array().unwrap().iter().find(|s| s["id"] == t2["space"]).unwrap().clone();
    assert_eq!(made["name"], "gw.log", "{made}");
    assert_eq!(made["made_by"], "Claude Code");
    assert_eq!(state["shown"]["page"]["kind"], "settings", "what the user looks at stays: {state}");
    // A file that is not there: an error, and no Log Space made.
    let n = state["spaces"].as_array().unwrap().len();
    let e = c.call(&mut app, "open_tab", json!({ "group": code, "paths": [dir().join("none.log").display().to_string()] })).unwrap_err();
    assert!(e.contains("no such file"), "{e}");
    let state = c.call(&mut app, "get_state", json!({})).unwrap();
    assert_eq!(state["spaces"].as_array().unwrap().len(), n);

    // ---- list_tabs in order; close_tab; another group's code is refused.
    let l = c.call(&mut app, "list_tabs", json!({ "group": code })).unwrap();
    let ids: Vec<&str> = l["tabs"].as_array().unwrap().iter().map(|t| t["tab"].as_str().unwrap()).collect();
    assert_eq!(ids, [tab.as_str(), t2["tab"].as_str().unwrap()], "{l}");
    let other = c.call(&mut app, "open_group", json!({ "name": "Codex" })).unwrap()["group"].as_str().unwrap().to_string();
    let e = c.call(&mut app, "run_command", json!({ "id": "navigate.next_error", "target": tab, "group": other })).unwrap_err();
    assert!(e.contains("another Agent Group"), "{e}");
    let e = c.call(&mut app, "close_tab", json!({ "group": code })).unwrap_err();
    assert!(e.contains("`target`"), "{e}");
    c.call(&mut app, "close_tab", json!({ "target": t2["tab"], "group": code })).unwrap();
    let l = c.call(&mut app, "list_tabs", json!({ "group": code })).unwrap();
    assert_eq!(l["tabs"].as_array().unwrap().len(), 1, "{l}");

    // ---- At most 4 groups: the fifth is refused.
    c.call(&mut app, "open_group", json!({})).unwrap();
    c.call(&mut app, "open_group", json!({})).unwrap();
    let e = c.call(&mut app, "open_group", json!({ "name": "Fifth" })).unwrap_err();
    assert!(e.contains('4'), "{e}");

    // ---- `user` acts on what the user looks at: back to the log tab, the dock toggles.
    app.press("id:close-page-settings").ok();
    settle(&mut app, 300);
    let before = c.call(&mut app, "get_state", json!({})).unwrap()["docks"]["right"]["open"].clone();
    let out = c.call(&mut app, "run_command", json!({ "id": "sidebar.toggle_right", "target": "user" })).unwrap();
    assert_eq!(out["on"], !before.as_bool().unwrap(), "{out}");

    // ---- The app's log names the group of each call.
    let logs = c.call(&mut app, "app_logs", json!({ "module": "log_nsh::mcp", "limit": 500 })).unwrap();
    let msgs: Vec<String> = logs["lines"].as_array().unwrap().iter().map(|l| l["message"].as_str().unwrap().to_string()).collect();
    assert!(msgs.iter().any(|m| m.starts_with("MCP open_tab [Claude Code]:")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.starts_with("MCP run_command [Claude Code]:")), "{msgs:?}");
}

#[test]
fn terminal_commands_run_by_name_on_devices_agents_may_use() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let port = free_port();
    seed(port, true, true);
    let (mut app, fake) = app();
    let c = Client::new(port);
    let code = c.call(&mut app, "open_group", json!({ "name": "Claude Code" })).unwrap()["group"].as_str().unwrap().to_string();

    let list = c.call(&mut app, "list_commands", json!({})).unwrap();
    let restart = command(&list, "terminal./restart");
    assert_eq!(restart["runnable"], true, "{restart}");
    assert!(restart["args"]["properties"]["device"].is_object() && restart["args"]["properties"]["args"].is_object(), "{restart}");

    // On "test-gw": connected first, run by name; its output and exit code.
    let out = c.call(&mut app, "run_command", json!({ "id": "terminal./restart", "target": "user", "group": code, "args": { "device": "test-gw", "args": ["api"] } })).unwrap();
    assert_eq!(out["device"], "test-gw", "{out}");
    assert_eq!(out["exit_code"], 0, "{out}");
    assert!(out["output"].as_str().unwrap().contains("restarted api"), "{out}");
    assert!(fake.ran.lock().unwrap().iter().any(|c| c == "echo restarted api"), "{:?}", fake.ran.lock().unwrap());
    // A failing step: its exit code.
    let out = c.call(&mut app, "run_command", json!({ "id": "terminal./broken", "target": "user", "group": code, "args": { "device": "test-gw" } })).unwrap();
    assert_eq!(out["exit_code"], 3, "{out}");
    assert_eq!(out["ok"], false);

    // "prod-2" is not marked for agents: refused, nothing ran there.
    let ran = fake.ran.lock().unwrap().len();
    let e = c.call(&mut app, "run_command", json!({ "id": "terminal./restart", "target": "user", "group": code, "args": { "device": "prod-2", "args": ["api"] } })).unwrap_err();
    assert!(e.contains("prod-2"), "{e}");
    // No shell text of the agent's own: a word with shell signs is refused.
    let e = c.call(&mut app, "run_command", json!({ "id": "terminal./restart", "target": "user", "group": code, "args": { "device": "test-gw", "args": ["api; rm -rf /"] } })).unwrap_err();
    assert!(e.contains("cannot be passed"), "{e}");
    assert_eq!(fake.ran.lock().unwrap().len(), ran, "nothing more ran");

    // A step that never ends does not outlive the call (commands-review 01):
    // at `timeout_s` it is stopped on the Device, and the call answers with
    // what it printed until then.
    let out = c.call(&mut app, "run_command", json!({ "id": "terminal./follow", "target": "user", "group": code, "args": { "device": "test-gw" }, "timeout_s": 1 })).unwrap();
    assert!(out["stopped"].is_string(), "{out}");
    assert_eq!(out["ok"], false, "{out}");
    assert!(out["output"].as_str().unwrap().contains("following /var/log/api.log"), "{out}");
    for _ in 0..40 {
        if !fake.cancelled.lock().unwrap().is_empty() {
            break;
        }
        settle(&mut app, 50);
    }
    assert_eq!(*fake.cancelled.lock().unwrap(), vec!["tail -f /var/log/api.log".to_string()], "the fake saw the exec cancelled");
    settle(&mut app, 100);
}
