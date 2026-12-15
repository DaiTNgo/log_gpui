//! Agent Tabs under rule 44 and Watch (openspec change `live-tab-watch`,
//! group 5; decision 6, ADR-0026), headless (`nsh-testing`) with real HTTP
//! calls on 127.0.0.1, over a `FakeRemote`: an Agent Tab not shown reads
//! nothing between calls, and its next call catches up first (`len` has
//! the lines written meanwhile); `open_tab` with `watch` keeps it reading
//! between calls; the Command `live.watch` turns it off; with 3 tabs on
//! Watch `open_tab` opens without, saying why and naming them; `watch` on a
//! Static Log Space is refused; a Remote Command's Log Space reads between
//! calls with no Watch. After a restart (a Warm Tab Budget of 0), no Agent
//! Tab was kept; one left goes Dormant at once, letting go of a Device no
//! tab of the user's uses, and keeps its Filter and selected row across
//! it. Its own test binary: the config folder, the ports and the fake are
//! per process. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use log_core::live::SourceCommand;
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
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const APP: &str = "/var/log/api/app.log";
const DB: &str = "/var/log/db/db.log";
const C: &str = "/var/log/c/c.log";
const D: &str = "/var/log/d/d.log";
const CMD: &str = "kubectl logs -f worker";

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

fn line(i: usize, level: &str) -> String {
    format!("2026-12-08 10:{:02}:{:02}.000 {level} api line {i}\n", i / 60, i % 60)
}

/// Lines `from..to`, every 50th an ERROR.
fn lines(from: usize, to: usize) -> String {
    (from..to).map(|i| line(i, if i % 50 == 0 { "ERROR" } else { "INFO" })).collect()
}

fn free_port() -> u16 {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port()
}

/// The MCP settings (Allow control and devices on) and two SSH Devices agents may use.
fn seed(cfg: &Path, port: u16, warm_budget: Option<u64>) {
    std::fs::create_dir_all(cfg).unwrap();
    let mut text = format!("mcpServer\ttrue\nmcpPort\t{port}\nmcpControl\ttrue\nmcpDevices\ttrue\n");
    if let Some(mb) = warm_budget {
        text.push_str(&format!("warmBudget\t{mb}\n"));
    }
    std::fs::write(cfg.join("settings.tsv"), text).unwrap();
    if cfg.join("servers.json").exists() {
        return;
    }
    let mut servers = ServerStore::default();
    for (name, host) in [("prod-2", "10.20.4.12"), ("prod-3", "10.20.4.13")] {
        let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
        servers.save(Server::new(name, host, "deploy", agent)).unwrap();
    }
    servers.save_to(&cfg.join("servers.json")).unwrap();
    let mut store = Store::load();
    for name in ["prod-2", "prod-3"] {
        let mut d = store.devices().into_iter().find(|d| d.name == name).unwrap();
        if name == "prod-2" {
            d.default_logs = "/var/log/api/".into();
        }
        d.agents = true;
        store.put(name, &d).unwrap();
    }
}

fn start() -> Headless {
    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);
    app
}

fn open_on(app: &mut Headless, q: &str) {
    app.press_key("mod+o").unwrap();
    settle(app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", q).unwrap();
    settle(app, 250);
}

/// The newest tab's Log Space id.
fn newest_tab(app: &Headless) -> u64 {
    (0..64).rev().find(|n| shows(app, &format!("id:tab-{n}"))).unwrap()
}

/// Follows the file `path` on `device` in a Live Log Space of its own,
/// which shows (`shown`: its line count); its id.
fn follow(app: &mut Headless, device: &str, path: &str, shown: &str) -> u64 {
    open_on(app, &format!("{device}:{path}"));
    until(app, "typed file", |a| has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(app, "following", |a| has(a, &format!("Live · {device}")) && has(a, shown));
    newest_tab(app)
}

fn choose(app: &mut Headless, id: u64) {
    app.press(&format!("id:tab-{id}")).unwrap();
    settle(app, 150);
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
    fn new(cfg: &Path, port: u16) -> Self {
        let token = std::fs::read_to_string(cfg.join("mcp-token")).unwrap().trim().to_string();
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

    /// The row count of Agent Tab `tab` as get_state lists it, without a
    /// call on it (`target` is the user's tab: nothing is caught up).
    fn rows_of(&self, app: &mut Headless, code: &str, tab: &str) -> Option<u64> {
        let state = self.call(app, "get_state", json!({ "group": code })).unwrap();
        let tabs = state["groups"].as_array().unwrap().iter().find(|g| g["mine"] == true).unwrap()["tabs"].clone();
        tabs.as_array().unwrap().iter().find(|t| t["tab"] == tab).and_then(|t| t["rows"].as_u64())
    }
}

/// Waits up to 3 s for `f`, calling the server meanwhile.
fn until_call(app: &mut Headless, what: &str, mut f: impl FnMut(&mut Headless) -> bool) {
    for _ in 0..30 {
        if f(app) {
            return;
        }
        settle(app, 100);
    }
    panic!("never: {what}");
}

fn closes(fake: &FakeRemote, path: &str) -> usize {
    fake.told(path).iter().filter(|c| **c == SourceCommand::Close).count()
}

fn saved(cfg: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(cfg.join("spaces.json")).unwrap()).unwrap()
}

#[test]
fn agent_tabs_read_when_called_or_on_watch() {
    let root: PathBuf = std::env::temp_dir().join(format!("log_nsh_agent_watch_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cfg = root.join("cfg");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg);
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let port = free_port();
    seed(&cfg, port, None);
    let fake = FakeRemote::new();
    fake.put(APP, &lines(1, 4));
    fake.put(DB, &lines(100, 102));
    fake.put(C, &lines(200, 201));
    fake.put(D, &lines(300, 301));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);
    let mut app = start();
    let c = Client::new(&cfg, port);

    // ---- The user follows app.log on prod-2 and db.log on prod-3, and looks at app.log.
    open_on(&mut app, "prod-2");
    until(&mut app, "default logs ticked", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following prod-2", |a| has(a, "3 lines") && has(a, "Live · prod-2"));
    let a = newest_tab(&app);
    let b = follow(&mut app, "prod-3", DB, "2 lines");
    choose(&mut app, a);
    until(&mut app, "db.log left", |_| !fake.reading(DB));

    // ---- An Agent Tab on db.log: it reads while the call runs, nothing once it ended.
    let g = c.call(&mut app, "open_group", json!({ "name": "Claude Code" })).unwrap();
    let code = g["group"].as_str().unwrap().to_string();
    let t = c.call(&mut app, "open_tab", json!({ "group": code, "space": b })).unwrap();
    let tb = t["tab"].as_str().unwrap().to_string();
    assert_eq!(t["rows"], 2, "{t}");
    assert_eq!(t["watch"], false, "{t}");
    until(&mut app, "nothing reads db.log after the call", |_| !fake.reading(DB));
    // The user's tab of it closes: the Agent Tab alone does not keep it reading.
    app.press(&format!("id:close-tab-{b}")).unwrap();
    until(&mut app, "user's db.log tab closed", |a| !shows(a, &format!("id:tab-{b}")));
    settle(&mut app, 300);
    assert!(!fake.reading(DB), "an Agent Tab not shown and not on Watch reads nothing between calls");

    // ---- Between two calls: 200 lines written, none read.
    fake.grow(DB, &lines(102, 302));
    settle(&mut app, 600);
    assert!(!fake.reading(DB));
    assert_eq!(c.rows_of(&mut app, &code, &tb), Some(2), "nothing read between calls");

    // ---- The next call catches up first: `len` has the 200 new lines.
    let r = c.call(&mut app, "read_rows", json!({ "target": tb, "group": code, "from_row": 200, "count": 5 })).unwrap();
    assert_eq!(r["len"], 202, "{r}");
    assert_eq!(r["rows"].as_array().unwrap().len(), 2, "{r}");
    until(&mut app, "stops again after the call", |_| !fake.reading(DB));

    // ---- `watch` on open_tab (the tab it has): it reads on between calls.
    let t = c.call(&mut app, "open_tab", json!({ "group": code, "space": b, "watch": true })).unwrap();
    assert_eq!(t["tab"], tb.as_str());
    assert_eq!(t["watch"], true, "{t}");
    assert!(t.get("watch_refused").is_none(), "{t}");
    settle(&mut app, 400);
    assert!(fake.reading(DB), "an Agent Tab on Watch reads between calls");
    fake.grow(DB, &lines(302, 307));
    until_call(&mut app, "read on Watch, no call on it", |app| c.rows_of(app, &code, &tb) == Some(207));
    let l = c.call(&mut app, "list_tabs", json!({ "group": code })).unwrap();
    assert_eq!(l["tabs"][0]["watch"], true, "{l}");
    let state = c.call(&mut app, "get_state", json!({ "group": code })).unwrap();
    let mine = state["groups"].as_array().unwrap().iter().find(|g| g["mine"] == true).unwrap().clone();
    assert_eq!(mine["tabs"][0]["watch"], true, "{state}");

    // ---- The Command `live.watch` turns it off: it stops reading when no call runs.
    let out = c.call(&mut app, "run_command", json!({ "id": "live.watch", "target": tb, "group": code, "args": { "on": false } })).unwrap();
    assert_eq!(out["watch"], false, "{out}");
    until(&mut app, "off Watch, it stops", |_| !fake.reading(DB));
    assert_eq!(c.call(&mut app, "list_tabs", json!({ "group": code })).unwrap()["tabs"][0]["watch"], false);

    // ---- 3 of the user's tabs on Watch: open_tab opens without, says why and names them.
    let cc = follow(&mut app, "prod-2", C, "1 lines");
    app.press("id:live-watch").unwrap();
    settle(&mut app, 150);
    let dd = follow(&mut app, "prod-2", D, "1 lines");
    app.press("id:live-watch").unwrap();
    settle(&mut app, 150);
    choose(&mut app, a);
    until(&mut app, "app.log shows", |a| has(a, "3 lines"));
    app.press("id:live-watch").unwrap();
    settle(&mut app, 150);
    let state = c.call(&mut app, "get_state", json!({})).unwrap();
    let watched: Vec<u64> = state["tabs"].as_array().unwrap().iter().filter(|t| t["watch"] == true).map(|t| t["space"].as_u64().unwrap()).collect();
    assert_eq!(watched.len(), 3, "{state}");
    for id in [a, cc, dd] {
        assert!(watched.contains(&id), "{state}");
    }
    let names: Vec<String> = [a, cc, dd].iter().map(|id| state["spaces"].as_array().unwrap().iter().find(|s| s["id"] == *id).unwrap()["name"].as_str().unwrap().to_string()).collect();
    let t = c.call(&mut app, "open_tab", json!({ "group": code, "space": b, "watch": true })).unwrap();
    assert_eq!(t["tab"], tb.as_str(), "the tab still opens: {t}");
    assert_eq!(t["watch"], false, "{t}");
    let why = t["watch_refused"].as_str().unwrap_or_default().to_string();
    assert!(why.contains("Already 3 tabs on Watch"), "{why}");
    for n in &names {
        assert!(why.contains(n.as_str()), "{n} named: {why}");
    }
    until(&mut app, "not on Watch: it stops after the call", |_| !fake.reading(DB));

    // ---- `watch` on a Static Log Space is refused.
    let here = root.join("here.log");
    std::fs::write(&here, lines(400, 403)).unwrap();
    let e = c.call(&mut app, "open_tab", json!({ "group": code, "paths": [here.display().to_string()], "watch": true })).unwrap_err();
    assert!(e.contains("`watch`") && e.contains("live"), "{e}");

    // ---- A Remote Command's Log Space reads between calls, with no Watch.
    open_on(&mut app, &format!("prod-2$ {CMD}"));
    until(&mut app, "command", |a| has(a, CMD) && !has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "command space", |a| has(a, "Live · prod-2") && has(a, "0 lines"));
    let cmd = newest_tab(&app);
    let t = c.call(&mut app, "open_tab", json!({ "group": code, "space": cmd })).unwrap();
    let tc = t["tab"].as_str().unwrap().to_string();
    app.press(&format!("id:close-tab-{cmd}")).unwrap();
    until(&mut app, "user's command tab closed", |a| !shows(a, &format!("id:tab-{cmd}")));
    choose(&mut app, a);
    settle(&mut app, 300);
    assert!(fake.reading(CMD), "a Remote Command reads while a tab of it is open, an Agent Tab's too");
    fake.grow(CMD, &lines(500, 503));
    until_call(&mut app, "the command's lines read between calls", |app| c.rows_of(app, &code, &tc) == Some(3));
    assert!(!fake.reading(DB), "db.log still reads nothing");

    // ---- Quit with app.log shown: no Agent Tab is kept, so neither is its Watch.
    choose(&mut app, a);
    settle(&mut app, 900);
    let v = saved(&cfg);
    let kept: Vec<u64> = v["tabs"].as_array().unwrap().iter().map(|t| t["space"].as_u64().unwrap()).collect();
    assert!(!kept.contains(&b) && !kept.contains(&cmd), "Agent Tabs are not kept: {v}");
    drop(app);

    // ---- After a restart, a Warm Tab Budget of 0: an Agent Tab left goes Dormant at once.
    let port = free_port();
    seed(&cfg, port, Some(0));
    let mut app = start();
    let c = Client::new(&cfg, port);
    until(&mut app, "app.log shown", |a| has(a, "api line 3"));
    let g = c.call(&mut app, "open_group", json!({ "name": "Claude Code" })).unwrap();
    let code = g["group"].as_str().unwrap().to_string();
    // Taken before the call: it may go Dormant as soon as the call ends.
    let closed = closes(&fake, DB);
    let let_go = fake.disconnected.lock().unwrap().iter().filter(|d| *d == "prod-3").count();
    let t = c.call(&mut app, "open_tab", json!({ "group": code, "space": b })).unwrap();
    let tb = t["tab"].as_str().unwrap().to_string();
    assert_eq!(t["rows"], 207, "{t}");
    assert_eq!(t["watch"], false, "no Watch kept across the restart: {t}");
    until(&mut app, "Dormant after the call", |_| closes(&fake, DB) > closed);
    assert!(!fake.reading(DB));
    // Only db.log used prod-3: an Agent Tab alone does not keep the connection.
    until(&mut app, "prod-3 let go", |_| fake.disconnected.lock().unwrap().iter().filter(|d| *d == "prod-3").count() > let_go);

    // ---- Its View is kept across Dormant: a Filter and the selected row.
    let list = c.call(&mut app, "list_commands", json!({ "target": tb, "group": code })).unwrap();
    let filter = list["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["args"]["properties"].get("column").is_some() && c["args"]["properties"].get("show").is_some())
        .expect("a Command sets a Filter with `column` and `show`")["id"]
        .as_str()
        .unwrap()
        .to_string();
    c.call(&mut app, "run_command", json!({ "id": filter, "target": tb, "group": code, "args": { "column": "level", "show": ["ERROR"] } })).unwrap();
    let closed = closes(&fake, DB);
    let out = c.call(&mut app, "run_command", json!({ "id": "navigate.next_error", "target": tb, "group": code })).unwrap();
    let row = out["view"]["selected_row"].as_u64().expect("an ERROR row selected");
    until(&mut app, "Dormant again", |_| closes(&fake, DB) > closed);
    assert!(!fake.reading(DB), "Dormant reads nothing");
    let state = c.call(&mut app, "get_state", json!({ "target": tb, "group": code })).unwrap();
    let cols = state["view"]["filter"]["columns"].as_array().unwrap();
    assert!(cols.iter().any(|f| f["column"] == "level" && f["show"] == json!(["error"])), "{state}");
    assert_eq!(state["view"]["selected_row"], row, "{state}");
    assert_eq!(state["view"]["rows"], 207, "{state}");
    // ERROR every 50th line of 100..307: 100, 150, 200, 250, 300.
    assert_eq!(state["view"]["passing"], 5, "{state}");

    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
