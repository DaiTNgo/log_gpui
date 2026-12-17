//! Workspace, Log Space, Settings and Devices Commands with `args`
//! (openspec change `agent-group-mcp`, tasks 4.5, 4.8, 5.8–5.10, 5.11),
//! headless (`nsh-testing`), over a `FakeRemote` (no network): run as an
//! agent ("test") on a hidden Agent Tab and on `user`. Every Command that
//! asks, or is only for agents, takes `args`; a Command on a Device names
//! it and needs Allow devices; an agent never changes the Agents page's
//! switches nor a Device's "Agents may use this Device" box. Its own test
//! binary (the open path, the config and downloads folders and the fake
//! are per process).

use log_nsh::device::{self, FakeRemote};
use log_nsh::view_testing::{self as vt, Seen, SpaceSeen};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting payment service\n\
2026-12-08 10:00:02.000 WARN api payment timeout on gateway\n\
2026-12-08 10:00:03.000 ERROR billing payment refused\n";

/// Runs `f` on a tokio runtime in its own thread while the test thread keeps
/// the headless app going (as the MCP Server's handlers run).
fn off_ui<R: Send + 'static>(app: &mut Headless, f: impl Future<Output = R> + Send + 'static) -> R {
    let t = std::thread::spawn(move || tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap().block_on(f));
    while !t.is_finished() {
        app.wait(Duration::from_millis(20)).unwrap();
    }
    t.join().unwrap()
}

fn run(app: &mut Headless, view: Option<u32>, id: &str, args: Value) -> Result<Value, String> {
    let id = id.to_string();
    off_ui(app, async move { vt::run_command(view, &id, args).await })
}

fn seen(app: &mut Headless, view: Option<u32>) -> Seen {
    off_ui(app, vt::seen(view))
}

/// Waits up to 4 s until `f` gives something, and gives it.
fn until<T>(app: &mut Headless, what: &str, f: impl Fn(&mut Headless) -> Option<T>) -> T {
    for _ in 0..80 {
        if let Some(t) = f(app) {
            return t;
        }
        app.wait(Duration::from_millis(50)).unwrap();
    }
    panic!("never: {what}");
}

fn space(app: &mut Headless, id: u64) -> Option<SpaceSeen> {
    off_ui(app, vt::spaces()).into_iter().find(|s| s.id == id)
}

fn device_named(app: &mut Headless, name: &str) -> Option<vt::DeviceSeen> {
    off_ui(app, vt::devices()).into_iter().find(|d| d.name == name)
}

fn write(dir: &Path, name: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, LOG).unwrap();
    p.display().to_string()
}

#[test]
fn workspace_log_space_settings_and_devices_commands_take_args() {
    let root = std::env::temp_dir().join(format!("log_nsh_agent_commands_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let logs = root.join("logs");
    let downloads = root.join("downloads");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::create_dir_all(&downloads).unwrap();
    let first = PathBuf::from(write(&logs, "first.log"));
    let (b, c, d) = (write(&logs, "b.log"), write(&logs, "c.log"), write(&logs, "d.log"));
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", &downloads);
    }
    let fake = FakeRemote::new();
    fake.put("/var/log/api/app.log", LOG);
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);
    log_nsh::set_open_path(Some(first.clone()));
    vt::enable();
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    app.wait(Duration::from_millis(1500)).unwrap();
    let first_space = off_ui(&mut app, vt::shown_space()).expect("a log tab shows");
    let agent = Some(off_ui(&mut app, vt::open_agent_tab(1, first_space)).expect("an Agent Tab"));
    until(&mut app, "the Agent Tab reads its Log Space", |a| (seen(a, agent).space == Some(first_space)).then_some(()));

    // ---- Task 4.8, extended: what asks, and what only agents run, takes `args`;
    // a Command on a Device names it (a required argument) and needs Allow devices.
    let reg = off_ui(&mut app, vt::registry());
    let bad: Vec<&str> = reg.iter().filter(|c| c.asks && c.args.is_empty()).map(|c| c.id.as_str()).collect();
    assert!(bad.is_empty(), "Commands that ask but take no args: {}", bad.join(", "));
    let hidden: Vec<&str> = reg.iter().filter(|c| !c.palette && c.args.is_empty()).map(|c| c.id.as_str()).collect();
    assert!(hidden.is_empty(), "Commands out of the palette that take no args: {}", hidden.join(", "));
    for c in reg.iter().filter(|c| c.device_arg.is_some()) {
        let a = c.device_arg.unwrap();
        assert!(c.args.contains(&(a, true)), "{}: `{a}` is not a required argument", c.id);
        assert_eq!(c.needs, "devices", "{}", c.id);
    }
    for id in ["devices.connect", "devices.disconnect", "devices.transfer", "devices.open_browser", "devices.follow_browser"] {
        let c = reg.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no {id}"));
        assert_eq!(c.device_arg, Some("device"), "{id}");
    }
    // Nothing a browser is sent to runs script in a page: no Command takes JavaScript.
    assert!(reg.iter().all(|c| c.args.iter().all(|(n, _)| !matches!(*n, "javascript" | "js" | "expression" | "script" | "code"))), "a Command that takes script");
    for id in ["settings.set", "settings.set_shortcut", "log_space.remove_file", "log_space.set_format", "devices.edit", "devices.delete", "devices.connect"] {
        assert!(reg.iter().any(|c| c.id == id && !c.palette), "{id} is for agents only");
    }
    // No Command takes a shell line of the agent's.
    assert!(reg.iter().all(|c| c.args.iter().all(|(n, _)| !matches!(*n, "shell" | "line" | "script"))), "a free shell line");

    // ---- Open Files… with `paths` (from the hidden Agent Tab: the app's, whatever the View).
    let err = run(&mut app, agent, "workspace.open", Value::Null).unwrap_err();
    assert!(err.contains("missing `paths`"), "{err}");
    let err = run(&mut app, agent, "workspace.open", json!({ "paths": [logs.join("none.log").display().to_string()] })).unwrap_err();
    assert!(err.contains("no file at"), "{err}");
    let before: Vec<u64> = off_ui(&mut app, vt::space_ids());
    let out = run(&mut app, agent, "workspace.open", json!({ "paths": [b, c], "name": "pair" })).unwrap();
    assert_eq!(out["kind"], "static", "{out}");
    let pair = until(&mut app, "the new Log Space reads", |a| off_ui(a, vt::spaces()).into_iter().find(|s| !before.contains(&s.id) && s.loaded && s.files.len() == 2).map(|s| s.id));
    assert_eq!(space(&mut app, pair).unwrap().name, "pair");

    // ---- Log Space Commands on a hidden Agent Tab on it (task 5.8).
    let on_pair = Some(off_ui(&mut app, vt::open_agent_tab(1, pair)).expect("an Agent Tab on pair"));
    until(&mut app, "the Agent Tab reads pair", |a| (seen(a, on_pair).space == Some(pair)).then_some(()));
    let shown = off_ui(&mut app, vt::shown_view());
    run(&mut app, on_pair, "log_space.rename", json!({ "name": "renamed" })).unwrap();
    until(&mut app, "renamed", |a| (space(a, pair)?.name == "renamed").then_some(()));
    run(&mut app, on_pair, "log_space.rename", json!({ "file": 1, "name": "second.log" })).unwrap();
    until(&mut app, "its file renamed", |a| (space(a, pair)?.files.get(1)? == "second.log").then_some(()));
    let err = run(&mut app, on_pair, "log_space.rename", json!({ "file": 7, "name": "x" })).unwrap_err();
    assert!(err.contains("has 2 files"), "{err}");
    let out = run(&mut app, on_pair, "log_space.add_files", json!({ "paths": [d] })).unwrap();
    assert_eq!(out["space"], pair, "{out}");
    until(&mut app, "a third file", |a| (space(a, pair)?.files.len() == 3).then_some(()));
    let out = run(&mut app, on_pair, "log_space.remove_file", json!({ "file": 2 })).unwrap();
    assert_eq!(out["removed"], "d.log", "{out}");
    until(&mut app, "two files again", |a| (space(a, pair)?.files.len() == 2).then_some(()));
    let err = run(&mut app, on_pair, "log_space.remove_file", Value::Null).unwrap_err();
    assert!(err.contains("missing `file`"), "{err}");
    let err = run(&mut app, on_pair, "log_space.set_format", json!({ "format": "nope" })).unwrap_err();
    assert!(err.contains("no Log Format"), "{err}");
    let out = run(&mut app, on_pair, "log_space.set_format", json!({ "format": "auto-detect" })).unwrap();
    assert_eq!(out["format"], "Auto-detect", "{out}");
    run(&mut app, on_pair, "log_space.reload", Value::Null).unwrap();
    until(&mut app, "read again", |a| space(a, pair).filter(|s| s.loaded && s.files.len() == 2).map(|_| ()));
    assert_eq!(off_ui(&mut app, vt::shown_view()), shown, "the hidden Agent Tab stays hidden");
    // On `user`, with `space`: the same.
    run(&mut app, None, "log_space.rename", json!({ "space": pair, "name": "pair2" })).unwrap();
    until(&mut app, "renamed from user", |a| (space(a, pair)?.name == "pair2").then_some(()));
    let err = run(&mut app, None, "log_space.remove_file", json!({ "space": first_space, "file": 0 })).unwrap_err();
    assert!(err.contains("one file"), "{err}");
    let err = run(&mut app, None, "log_space.rename", json!({ "space": 999_999, "name": "x" })).unwrap_err();
    assert!(err.contains("no Log Space 999999"), "{err}");

    // ---- Settings (task 5.9): by key, on the hidden Agent Tab and on `user`.
    let out = run(&mut app, agent, "settings.set", json!({ "key": "syntaxColor", "value": false })).unwrap();
    assert_eq!(out["value"], false, "{out}");
    assert_eq!(off_ui(&mut app, vt::setting("syntaxColor")), json!(false));
    run(&mut app, None, "settings.set", json!({ "key": "density", "value": "Compact" })).unwrap();
    assert_eq!(off_ui(&mut app, vt::setting("density")), json!("compact"));
    run(&mut app, None, "settings.set", json!({ "key": "timeGap", "value": 9 })).unwrap();
    assert_eq!(off_ui(&mut app, vt::setting("timeGap")), json!(9));
    let err = run(&mut app, None, "settings.set", json!({ "key": "timeGap", "value": "soon" })).unwrap_err();
    assert!(err.contains("whole number"), "{err}");
    let err = run(&mut app, None, "settings.set", json!({ "key": "nope", "value": 1 })).unwrap_err();
    assert!(err.contains("no setting"), "{err}");
    run(&mut app, agent, "settings.set", json!({ "key": "syntaxColor", "reset": true })).unwrap();
    assert_eq!(off_ui(&mut app, vt::setting("syntaxColor")), json!(true));
    // The Agents page's keys: never by an agent, whatever the value.
    for (key, value) in [("mcpServer", json!(false)), ("mcpControl", json!(true)), ("mcpDevices", json!(true)), ("mcpPort", json!(40000))] {
        let was = off_ui(&mut app, vt::setting(key));
        let err = run(&mut app, agent, "settings.set", json!({ "key": key, "value": value })).unwrap_err();
        assert!(err.contains("only the user"), "{key}: {err}");
        let err = run(&mut app, None, "settings.set", json!({ "key": key, "reset": true })).unwrap_err();
        assert!(err.contains("only the user"), "{key}: {err}");
        assert_eq!(off_ui(&mut app, vt::setting(key)), was, "{key} unchanged");
    }
    // A Shortcut.
    let out = run(&mut app, agent, "settings.set_shortcut", json!({ "command": "navigate.next_error", "shortcut": "cmd-alt-e" })).unwrap();
    assert!(out["message"].as_str().is_some_and(|m| m.contains("now runs")), "{out}");
    assert!(off_ui(&mut app, vt::shortcuts("navigate.next_error")).contains(&"mod+alt+e".to_string()), "bound");
    let err = run(&mut app, None, "settings.set_shortcut", json!({ "command": "navigate.next_error", "shortcut": "escape" })).unwrap_err();
    assert!(err.contains("Fixed Key"), "{err}");
    let err = run(&mut app, None, "settings.set_shortcut", json!({ "command": "nope.nothing", "shortcut": "cmd-alt-j" })).unwrap_err();
    assert!(err.contains("no Shortcut"), "{err}");
    // Theme: Select… with `name`.
    let err = run(&mut app, agent, "theme.select", json!({ "name": "No Such Theme" })).unwrap_err();
    assert!(err.contains("no theme"), "{err}");
    let out = run(&mut app, agent, "theme.select", json!({ "name": "log_nsh light" })).unwrap();
    assert_eq!(out["theme"], "log_nsh Light", "{out}");

    // ---- Devices (task 5.10): add, edit, Quick Connect; the box is the user's.
    let out = run(&mut app, agent, "devices.add", json!({ "name": "test-gw", "host": "10.0.0.9", "user": "deploy", "tags": ["lab"] })).unwrap();
    assert!(out["message"].as_str().is_some_and(|m| m.contains("test-gw")), "{out}");
    let gw = device_named(&mut app, "test-gw").expect("added");
    assert_eq!((gw.host.as_str(), gw.user.as_str(), gw.port, gw.agents), ("10.0.0.9", "deploy", 22, false));
    assert_eq!(gw.tags, ["lab"]);
    let err = run(&mut app, agent, "devices.add", json!({ "name": "test-gw" })).unwrap_err();
    assert!(err.contains("already called"), "{err}");
    let err = run(&mut app, agent, "devices.add", json!({ "name": "sneaky", "host": "10.0.0.8", "agents": true })).unwrap_err();
    assert!(err.contains("no argument `agents`"), "{err}");
    assert!(device_named(&mut app, "sneaky").is_none());
    // Serial and Telnet are not built yet (devices-review 04): no new Device, no Device turned into one.
    let err = run(&mut app, agent, "devices.add", json!({ "name": "test-board", "kind": "serial" })).unwrap_err();
    assert!(err.contains("Serial Devices are not built yet"), "{err}");
    assert!(device_named(&mut app, "test-board").is_none());
    // ADB is (openspec adb-logcat).
    run(&mut app, agent, "devices.add", json!({ "name": "test-phone", "kind": "adb", "adb_serial": "R58N" })).unwrap();
    assert!(device_named(&mut app, "test-phone").is_some());
    let err = run(&mut app, None, "devices.edit", json!({ "device": "test-gw", "kind": "telnet" })).unwrap_err();
    assert!(err.contains("Telnet Devices are not built yet"), "{err}");
    run(&mut app, None, "devices.edit", json!({ "device": "test-gw", "port": 2222 })).unwrap();
    assert_eq!(device_named(&mut app, "test-gw").unwrap().port, 2222);
    let err = run(&mut app, agent, "devices.edit", json!({ "device": "test-gw", "agents": true })).unwrap_err();
    assert!(err.contains("no argument `agents`"), "{err}");
    assert!(!device_named(&mut app, "test-gw").unwrap().agents);
    run(&mut app, agent, "devices.edit", json!({ "device": "test-gw", "port": 22 })).unwrap();
    let out = run(&mut app, agent, "workspace.quick_connect", json!({ "address": "ops@10.0.9.14" })).unwrap();
    let quick = out["device"].as_str().expect("a Device").to_string();
    assert!(device_named(&mut app, &quick).is_some_and(|d| !d.agents && !d.connected), "saved, not connected");

    // ---- Connect, Transfer, Disconnect: Allow control, Allow devices, and the Device's box.
    let err = run(&mut app, agent, "devices.connect", json!({ "device": "test-gw" })).unwrap_err();
    assert!(err.contains("Allow control"), "{err}");
    off_ui(&mut app, vt::set_setting("mcpControl", "true"));
    let err = run(&mut app, agent, "devices.connect", json!({ "device": "test-gw" })).unwrap_err();
    assert!(err.contains("Allow devices"), "{err}");
    // A Device Browser's Commands need the same: Allow devices, then the Device's box (browser-console 6.1).
    for id in ["devices.open_browser", "devices.follow_browser"] {
        let err = run(&mut app, agent, id, json!({ "device": "test-gw" })).unwrap_err();
        assert!(err.contains("Allow devices"), "{id}: {err}");
    }
    // Device Variables fill a Terminal Command's steps: Allow devices, as running one (commands-review 16).
    let err = run(&mut app, agent, "devices.edit", json!({ "device": "test-gw", "variables": "log_dir = /srv/api/logs" })).unwrap_err();
    assert!(err.contains("Allow devices"), "{err}");
    assert!(device_named(&mut app, "test-gw").unwrap().variables.is_empty(), "nothing saved");
    off_ui(&mut app, vt::set_setting("mcpDevices", "true"));
    run(&mut app, agent, "devices.edit", json!({ "device": "test-gw", "variables": "log_dir = /srv/api/logs\nservice = api" })).unwrap();
    let vars = |a: &mut Headless| device_named(a, "test-gw").unwrap().variables;
    assert_eq!(vars(&mut app), [("log_dir".to_string(), "/srv/api/logs".to_string()), ("service".to_string(), "api".to_string())]);
    // A line the Settings field would not keep (here a reserved name): refused, nothing changes.
    let err = run(&mut app, agent, "devices.edit", json!({ "device": "test-gw", "variables": "service = billing\nuser = root" })).unwrap_err();
    assert!(err.contains("`user = root`") && err.contains("the Device's own"), "{err}");
    assert_eq!(vars(&mut app).len(), 2);
    // All of them: they replace those it has.
    run(&mut app, agent, "devices.edit", json!({ "device": "test-gw", "variables": "service = billing" })).unwrap();
    assert_eq!(vars(&mut app), [("service".to_string(), "billing".to_string())]);
    let err = run(&mut app, agent, "devices.connect", json!({ "device": "test-gw" })).unwrap_err();
    assert!(err.contains("not allowed for agents"), "{err}");
    assert!(!device_named(&mut app, "test-gw").unwrap().connected, "nothing connected");
    for id in ["devices.open_browser", "devices.follow_browser"] {
        let err = run(&mut app, agent, id, json!({ "device": "test-gw" })).unwrap_err();
        assert!(err.contains("not allowed for agents"), "{id}: {err}");
    }
    off_ui(&mut app, vt::let_agents_use("test-gw", true));
    let err = run(&mut app, agent, "devices.transfer", json!({ "device": "test-gw", "direction": "download", "files": ["/var/log/api/app.log"] })).unwrap_err();
    assert!(err.contains("not connected"), "{err}");
    run(&mut app, agent, "devices.connect", json!({ "device": "test-gw" })).unwrap();
    until(&mut app, "connected", |a| device_named(a, "test-gw").filter(|d| d.connected).map(|_| ()));
    let out = run(&mut app, agent, "devices.transfer", json!({ "device": "test-gw", "direction": "download", "files": ["/var/log/api/app.log"] })).unwrap();
    assert_eq!(out["downloading"], json!(["/var/log/api/app.log"]), "{out}");
    let saved = downloads.join("app.log");
    until(&mut app, "downloaded", |_| std::fs::read_to_string(&saved).ok().filter(|t| t == LOG).map(|_| ()));
    let out = run(&mut app, agent, "devices.transfer", json!({ "device": "test-gw", "direction": "upload", "files": [first.display().to_string()], "to": "/tmp/up" })).unwrap();
    assert_eq!(out["to"], "/tmp/up/", "{out}");
    let err = run(&mut app, agent, "devices.transfer", json!({ "device": "test-gw", "direction": "upload", "files": [logs.join("none.log").display().to_string()] })).unwrap_err();
    assert!(err.contains("no file at"), "{err}");
    let err = run(&mut app, agent, "devices.connect", json!({ "device": &quick })).unwrap_err();
    assert!(err.contains("not allowed for agents"), "{err}");
    run(&mut app, agent, "devices.disconnect", json!({ "device": "test-gw" })).unwrap();
    until(&mut app, "disconnected", |a| device_named(a, "test-gw").filter(|d| !d.connected).map(|_| ()));
    // The user unticks the box: refused again at once.
    off_ui(&mut app, vt::let_agents_use("test-gw", false));
    let err = run(&mut app, agent, "devices.connect", json!({ "device": "test-gw" })).unwrap_err();
    assert!(err.contains("not allowed for agents"), "{err}");

    // ---- Delete.
    run(&mut app, agent, "devices.delete", json!({ "device": &quick })).unwrap();
    assert!(device_named(&mut app, &quick).is_none());
    let err = run(&mut app, agent, "devices.delete", json!({ "device": &quick })).unwrap_err();
    assert!(err.contains("no Device"), "{err}");

    let _ = std::fs::remove_dir_all(&root);
}
