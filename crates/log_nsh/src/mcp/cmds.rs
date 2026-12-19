//! The MCP tools `list_commands` and `run_command` (openspec
//! `agent-group-mcp`, design decisions 4, 5, 7 and 8; tasks 6.4, 7.3–7.5).
//!
//! Both read the Command Palette's registry (`w.palette.commands`) on the UI
//! thread through the bridge, for a `target`: an Agent Tab of the caller's
//! group, or `user` (the tab the user is looking at). `run_command` calls
//! the Command's own function on a [`Ctx`] for that View with the `args`
//! sent, as its Shortcut would on that View, its dialog replaced by `args`:
//! the palette does not open or close and the user's Recently used stays as
//! it was. Before anything runs: the level the Command needs is on
//! (`mcp::gate`, with the Device it names for Allow devices), the Command
//! can run on the target (`palette_ui::available`), and `args` fit
//! (`cmd_args::check`). A Terminal Command runs by name on a Device
//! ([`term`]), never a shell line.
//!
//! A Command whose work ends later (a jump on a big log, Load more,
//! connecting a Device, a Transfer, a Terminal Command) is waited for
//! ([`Wait`], `bridge::on_ui_until`) up to `timeout_s`; past it the call says
//! the work is still running, and it goes on. A Terminal Command does not: at
//! `timeout_s` its shell step is ended on the Device and the call answers
//! with what it printed until then (`stopped`); one whose Device was still
//! connecting then is cancelled and runs nothing. An agent has no Stop, so
//! no shell step it starts runs on past its call ([`term`]).
//!
//! What an agent says on the status bar starts with its name
//! (`cmd_ctx::acting`); a change inside an Agent Tab says nothing there.

use crate::cmd_args;
use crate::cmd_ctx::{Ctx, acting};
use crate::live::held::Top;
use crate::mcp::bridge::{BridgeError, WsHandle};
use crate::mcp::gate::{self, Level, gate};
use crate::mcp::target::{MAX_TIMEOUT_S, On, Who, enter, resolve, still_running, timeout_of};
use crate::mcp::term;
use crate::palette_ui::{self, Command};
use crate::state::{ViewId, Ws};
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::cell::Cell;

/// Why `run_command` runs nothing while Allow control is off.
pub use crate::mcp::gate::CONTROL_OFF;

/// The arguments of `run_command`.
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct RunCommand {
    /// The command's `id`, as `list_commands` gives it (for example "navigate.next_error").
    pub id: String,
    /// Where it runs, required: one of your Agent Tabs (its id from open_tab or list_tabs, with `group`), or "user" for the tab the user is looking at (only when the user asked you to act on what they see).
    #[serde(default)]
    pub target: Option<String>,
    /// Your group's code (from open_group): needed when `target` is an Agent Tab.
    #[serde(default)]
    pub group: Option<String>,
    /// The command's arguments by name, as its `args` schema in list_commands says (instead of the dialog it would open).
    #[serde(default)]
    pub args: Option<Value>,
    /// For work that takes a while (a jump on a big log, Load more, connecting a Device, a Transfer, a Terminal Command): how many seconds to wait for it to end. Default 120, at most 600. Past it the call says it is still running; the work goes on. A Terminal Command does not go on: at `timeout_s` it is stopped on the Device and the call answers with what it printed until then (`stopped`).
    #[serde(default)]
    pub timeout_s: Option<u64>,
}

/// The arguments of `list_commands`.
#[derive(Default, serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct ListCommands {
    /// Whose View `on` and `runnable` are worked out for: one of your Agent Tabs (its id), or "user" (default: the tab the user is looking at).
    #[serde(default)]
    pub target: Option<String>,
    /// Your group's code (from open_group), with an Agent Tab as `target`.
    #[serde(default)]
    pub group: Option<String>,
}

/// Ids of Commands that work on a Device: they need Allow devices and the
/// Device's box, whatever they declare, and are waited for.
fn device_work(id: &str) -> bool {
    (id.starts_with("devices.") || id.starts_with("device.")) && ["connect", "transfer", "upload", "download"].iter().any(|w| id.contains(w)) && !id.contains("disconnect")
}

/// What Command `c` needs turned on over MCP: Allow control at least,
/// Allow devices for a Terminal Command or a Command on a Device.
fn needs_of(c: &Command) -> Level {
    if crate::terminal::is_terminal_command(&c.id) || c.device_arg.is_some() || device_work(&c.id) { Level::Devices } else { c.needs.max(Level::Control) }
}

/// The Device a call names in its `args`: the argument the Command
/// declares (`Command::device_arg`), else `device` or `name`.
fn device_arg(c: &Command, args: &Value) -> Option<String> {
    let keys: &[&str] = match &c.device_arg {
        Some(k) => std::slice::from_ref(k),
        None => &["device", "name"],
    };
    keys.iter().find_map(|k| args.get(*k).and_then(Value::as_str)).map(str::trim).filter(|d| !d.is_empty()).map(str::to_string)
}

/// A Log Terminal is the user's: no Command that opens, focuses or sizes it
/// runs over MCP, and ⌃` (`terminal.toggle`) does not when it would reach one
/// (openspec `terminal-log-space`, task 5.3).
fn log_terminal_refusal(w: Ws, id: &str) -> Result<(), String> {
    if crate::live::terminal::is_log_terminal_command(id) || (id == "terminal.toggle" && crate::live::terminal_ui::is_here(w)) {
        return Err(crate::live::terminal::NOT_FOR_AGENTS.to_string());
    }
    Ok(())
}

/// Whether `c` can run over MCP on View `view` now; `Err` says why not:
/// its level is off, it does not work there, or (a Terminal Command) it
/// asks before running, which only the user answers.
fn runnable(w: Ws, view: ViewId, c: &Command) -> Result<(), String> {
    log_terminal_refusal(w, &c.id)?;
    if crate::terminal::is_terminal_command(&c.id) {
        return term::runnable(w, view, term::name_of(&c.id).unwrap_or_default());
    }
    gate(w, needs_of(c), None)?;
    palette_ui::available(w, view, c).map_err(str::to_string)
}

/// One Command as `list_commands` gives it, for View `view`.
fn describe(w: Ws, view: ViewId, c: &Command) -> Value {
    let (stroke, _) = w.palette.key_of(c);
    let mut o = json!({
        "id": c.id.to_string(),
        "name": c.name(),
        "shortcut": if stroke.is_empty() { Value::Null } else { Value::String(stroke) },
        "needs": needs_of(c).word(),
    });
    // `on` is the window's: only for the View it shows.
    if let Some(on) = c.on.filter(|_| w.shown.get_untracked() == view) {
        o["on"] = Value::Bool(on(w));
    }
    let args = if crate::terminal::is_terminal_command(&c.id) { term::TERM_ARGS } else { c.args };
    if let Some(schema) = cmd_args::schema(args) {
        o["args"] = schema;
    }
    if !c.palette {
        o["agents_only"] = Value::Bool(true);
    }
    match runnable(w, view, c) {
        Ok(()) => o["runnable"] = Value::Bool(true),
        Err(why) => {
            o["runnable"] = Value::Bool(false);
            o["reason"] = Value::String(why);
        }
    }
    o
}

/// The registry now, each Command with whether it can run on the target.
fn list_on_ui(w: Ws, a: ListCommands) -> Result<Value, String> {
    let view = match a.target.as_deref() {
        None => w.shown.get_untracked(),
        Some(t) => resolve(w, Some(t), a.group.as_deref(), false)?.view,
    };
    let cmds: Vec<Command> = w.palette.commands.get_untracked();
    // The Log Terminal's own Commands are not listed: an agent never sees them.
    let list: Vec<Value> = cmds.iter().filter(|c| !crate::live::terminal::is_log_terminal_command(&c.id)).map(|c| describe(w, view, c)).collect();
    Ok(json!({ "commands": list }))
}

/// What `run_command` waits for once the Command ran, before it answers.
enum Wait {
    /// Nothing: the Command's work is done.
    Now,
    /// A jump (Navigate): the View's selected line moves, or the Command
    /// says it found nothing (`Ctx::note`, kept in `Groups::said`), or
    /// [`LINE_WAIT`] went by (a jump to the line already selected moves
    /// nothing and says nothing).
    Line { before: Option<usize>, said: u64, over: Signal<bool> },
    /// Load more: the Live Log Space's files read their older lines.
    LoadMore { space: u64, held: usize, seen: Cell<bool> },
    /// Connecting a Device: connected, or failed.
    Connect { device: String, seen: Cell<bool> },
    /// Transfers on a Device started by the Command: all ended.
    Transfer { device: String, from: u64 },
    /// A Terminal Command: its output and exit code.
    Terminal(term::Outcome),
}

/// The longest a jump is waited for before the call answers with the
/// View as it is (the jump may still land after).
const LINE_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// A Command run, waiting to answer.
struct Started {
    out: Value,
    view: ViewId,
    wait: Wait,
}

/// What Command `id` is waited for, worked out before it runs.
fn wait_for(w: Ws, id: &str, view: ViewId, device: Option<&str>) -> Wait {
    if id.starts_with("navigate.") {
        let before = w.view(view).and_then(|v| v.selected.get_untracked());
        // Made under the call's wait; the timer under the window (it may outlive it).
        let over = signal(false);
        w.root.run(|| set_timeout(LINE_WAIT, move || {
            over.try_set(true);
        }));
        return Wait::Line { before, said: w.groups.said.with_untracked(|s| s.0), over };
    }
    if id == "live.load_more" {
        let Some(space) = w.view(view).and_then(|v| v.file.with_untracked(|f| f.as_ref().map(|f| f.id))) else { return Wait::Now };
        let info = w.live.info.with_untracked(|m| m.get(&space).map(|i| (i.can_load_more, i.files.iter().map(|f| f.held).sum::<usize>())));
        return match info {
            Some((true, held)) => Wait::LoadMore { space, held, seen: Cell::new(false) },
            _ => Wait::Now,
        };
    }
    if let Some(device) = device.filter(|_| device_work(id)) {
        if id.contains("connect") {
            return Wait::Connect { device: device.to_string(), seen: Cell::new(false) };
        }
        return Wait::Transfer { device: device.to_string(), from: w.dev.next_transfer.get_untracked() };
    }
    Wait::Now
}

/// The settings and the Device box only the user changes (ADR-0025): a
/// Command that changes a setting or edits a Device is refused for them
/// before it runs, whatever it checks itself.
fn user_only(id: &str, args: &Value) -> Result<(), String> {
    if id.starts_with("settings.") || id.starts_with("setting.") {
        for k in ["key", "setting"] {
            if let Some(key) = args.get(k).and_then(Value::as_str) {
                gate::pref_change_allowed(key.trim())?;
            }
        }
    }
    if id.starts_with("devices.") || id.starts_with("device.") {
        if let Some(f) = gate::BLOCKED_DEVICE_FIELDS.iter().find(|f| args.get(**f).is_some_and(|v| !v.is_null())) {
            return Err(format!("`{f}` (\"Agents may use this Device\"): {}", gate::USER_ONLY));
        }
    }
    Ok(())
}

/// After a call changed an Agent Tab: it shows while its group follows.
fn touched(w: Ws, on: &On) {
    if let (false, Some(g)) = (on.user, on.group) {
        w.root.run(|| w.agent_touched(g, on.view));
    }
}

/// Starts `run_command` on the UI thread: the Command ran (or its work
/// started), or why nothing ran.
fn start_run(w: Ws, a: RunCommand) -> Result<Started, String> {
    let id = a.id.trim().to_string();
    let args = a.args.unwrap_or(Value::Null);
    gate(w, Level::Control, None)?;
    user_only(&id, &args)?;
    let on = resolve(w, a.target.as_deref(), a.group.as_deref(), true)?;
    let Some(c) = w.palette.commands.with_untracked(|v| v.iter().find(|c| *c.id == *id).cloned()) else {
        return Err(format!("there is no command with id \"{id}\" (list_commands gives the ids)"));
    };
    log_terminal_refusal(w, &id)?;
    if crate::terminal::is_terminal_command(&id) {
        gate(w, Level::Devices, None)?;
        cmd_args::check(Some(&args), term::TERM_ARGS).map_err(|why| format!("\"{id}\": {why}"))?;
        let out = term::Outcome::new();
        term::start(w, on.view, &id, &args, out)?;
        // At `timeout_s` the run is stopped on the Device and answers with
        // what it printed so far. Under the call's wait: it goes with it.
        set_timeout(timeout_of(a.timeout_s), move || {
            out.over.try_set(true);
        });
        touched(w, &on);
        return Ok(Started { out: json!({ "id": id, "ran": true }), view: on.view, wait: Wait::Terminal(out) });
    }
    let needs = needs_of(&c);
    let device = (needs == Level::Devices).then(|| device_arg(&c, &args).or_else(|| term::device_for(w, on.view, &Value::Null))).flatten();
    gate(w, needs, device.as_deref())?;
    palette_ui::available(w, on.view, &c).map_err(|why| format!("\"{id}\" cannot run on this target: {why}"))?;
    cmd_args::check(Some(&args), c.args).map_err(|why| format!("\"{id}\": {why}"))?;
    let wait = wait_for(w, &id, on.view, device.as_deref());
    let seq = toast_seq(w);
    let cx = Ctx::on(w, on.view, args, Some(on.actor.clone()));
    // Under the window's owner, as from a Shortcut: what it leaves running
    // (a task, a timer) outlives this call.
    let done = w.root.run(|| acting(Some(&on.actor), || c.call(&cx))).map_err(|why| format!("\"{id}\": {why}"))?;
    let mut out = json!({ "id": id, "ran": true });
    // What it did, as it says (a row, a message).
    if let Value::Object(m) = done {
        for (k, v) in m {
            out[k.as_str()] = v;
        }
    }
    if let Some(on_fn) = c.on.filter(|_| w.shown.get_untracked() == on.view) {
        out["on"] = Value::Bool(on_fn(w));
    }
    // The status bar's note, when this run said one (a new note, or the same text said again).
    if toast_seq(w) != seq && out.get("message").is_none() {
        if let Some(text) = w.toast.with_untracked(|t| t.as_ref().map(|t| t.text.clone())) {
            out["message"] = Value::String(text);
        }
    }
    touched(w, &on);
    Ok(Started { out, view: on.view, wait })
}

/// The answer: what the Command said, with the View after it (its selected
/// row, its rows and those passing its Filter) and `message` if given.
fn answer(w: Ws, s: &Started, message: Option<String>) -> Value {
    untracked(|| {
        let mut out = s.out.clone();
        if let Some(m) = message.filter(|_| out.get("message").is_none()) {
            out["message"] = Value::String(m);
        }
        if let Some(v) = w.view(s.view) {
            let rows = v.file.with_untracked(|f| f.as_ref().map(|f| f.space.len()));
            out["view"] = json!({
                "selected_row": v.selected.get_untracked(),
                "rows": rows,
                "passing": crate::mcp::state::passing_count(&v),
            });
        }
        out
    })
}

/// Whether `run_command`'s work is done (run in an effect: what it reads it
/// waits on): the answer, or None to wait on.
fn run_done(w: Ws, s: &Result<Started, String>) -> Option<Result<Value, String>> {
    let s = match s {
        Err(e) => return Some(Err(e.clone())),
        Ok(s) => s,
    };
    match &s.wait {
        Wait::Now => Some(Ok(answer(w, s, None))),
        Wait::Line { before, said, over } => {
            let Some(v) = w.view(s.view) else { return Some(Err("The Agent Tab was closed.".into())) };
            if v.selected.get() != *before || over.get() {
                return Some(Ok(answer(w, s, None)));
            }
            let (seq, view, text) = w.groups.said.get();
            (seq > *said && view == s.view).then(|| Ok(answer(w, s, Some(text))))
        }
        Wait::LoadMore { space, held, seen } => {
            let (loading, now) = w.live.info.with(|m| m.get(space).map(|i| (i.files.iter().any(|f| matches!(f.top, Top::Loading { .. })), i.files.iter().map(|f| f.held).sum::<usize>()))).unwrap_or((false, *held));
            if loading {
                seen.set(true);
                return None;
            }
            (seen.get() || now != *held).then(|| Ok(answer(w, s, None)))
        }
        Wait::Connect { device, seen } => {
            let rt = w.dev.rt.with(|m| m.get(device).cloned()).unwrap_or_default();
            match rt.conn {
                crate::devices::Conn::On => {
                    let mut out = answer(w, s, None);
                    out["connected"] = Value::Bool(true);
                    Some(Ok(out))
                }
                crate::devices::Conn::Connecting if rt.ask.is_some() || rt.host_key.is_some() => {
                    Some(Err(format!("{device} asks a question to sign in (a code, a password or a new host key): the user must answer it in the app; get_state shows when it is connected")))
                }
                crate::devices::Conn::Connecting => {
                    seen.set(true);
                    None
                }
                _ if seen.get() => Some(Err(format!("Could not connect to {device}: {}", if rt.error.is_empty() { "cancelled" } else { &rt.error }))),
                _ => None,
            }
        }
        Wait::Transfer { device, from } => {
            let ts: Vec<crate::devices::Transfer> = w.dev.rt.with(|m| m.get(device).map(|r| r.transfers.iter().filter(|t| t.id >= *from && !t.editing).cloned().collect())).unwrap_or_default();
            if ts.is_empty() || ts.iter().any(|t| !t.finished) {
                return None;
            }
            let list: Vec<Value> = ts.iter().map(|t| json!({ "what": t.what, "up": t.up, "bytes": t.done, "error": t.error, "saved": t.saved.as_ref().map(|p| p.display().to_string()) })).collect();
            match ts.iter().find_map(|t| t.error.clone()) {
                Some(e) => Some(Err(format!("A Transfer on {device} failed: {e}"))),
                None => {
                    let mut out = answer(w, s, None);
                    out["transfers"] = Value::Array(list);
                    Some(Ok(out))
                }
            }
        }
        Wait::Terminal(out) => out.get(),
    }
}

/// Which note the status bar shows (0: none).
fn toast_seq(w: Ws) -> u64 {
    w.toast.with_untracked(|t| t.as_ref().map_or(0, |t| t.seq))
}

/// `list_commands`: every Command of the Command Palette's registry.
pub async fn list_commands(ui: &WsHandle, a: ListCommands, who: &Who) -> Result<Value, String> {
    let _busy = enter(ui, a.group.clone(), a.target.clone(), who).await?;
    ui.on_ui(move |w| list_on_ui(w, a)).await.map_err(|e| e.to_string())?
}

/// `run_command`: runs one Command on its target, as its Shortcut would,
/// and answers once its work is done.
pub async fn run_command(ui: &WsHandle, a: RunCommand, who: &Who) -> Result<Value, String> {
    let terminal = crate::terminal::is_terminal_command(a.id.trim());
    // A Terminal Command answers by itself at `timeout_s` (stopped, with
    // what it printed): the wait is a little longer, for that answer.
    let timeout = timeout_of(a.timeout_s) + if terminal { TERMINAL_GRACE } else { std::time::Duration::ZERO };
    let what = format!("\"{}\"", a.id.trim());
    let _busy = enter(ui, a.group.clone(), a.target.clone(), who).await?;
    match ui.on_ui_until(move |w| start_run(w, a), run_done, timeout).await {
        Ok(r) => r,
        // Still connecting to its Device: once the wait goes the run is not wanted, and runs nothing.
        Err(BridgeError::StillRunning) if terminal => Err(format!("{what} did not start within `timeout_s` (its Device was still connecting): it was cancelled and runs nothing. Call again, with a longer `timeout_s` if needed (at most {MAX_TIMEOUT_S}).")),
        Err(BridgeError::StillRunning) => Err(still_running(&what)),
        Err(e) => Err(e.to_string()),
    }
}

/// How much longer than `timeout_s` a call waits for a Terminal Command,
/// which is stopped at `timeout_s` and then answers.
const TERMINAL_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// Test hook: the running App's bridge, from `App` (unit tests only).
#[cfg(test)]
pub(crate) mod testing {
    use crate::mcp::bridge::{self, WsHandle};
    use crate::state::Ws;
    use std::sync::Mutex;

    pub static HANDLE: Mutex<Option<WsHandle>> = Mutex::new(None);

    /// Starts a bridge for `w` (kept for the life of the process).
    pub fn hook(w: Ws) {
        let b = bridge::start(w);
        *HANDLE.lock().unwrap() = Some(b.handle());
        std::mem::forget(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Page;
    use nsh_core::element::Root;
    use nsh_core::geometry::{Points, Size};
    use nsh_core::platform::{Environment, Idiom, Os};
    use nsh_engine::EngineConfig;
    use nsh_testing::Headless;
    use std::future::Future;
    use std::io::Write;
    use std::time::Duration;

    // ERROR at lines 3 and 6 (0-based).
    const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:02.000 INFO api ready\n\
2026-12-08 10:00:02.500 DEBUG cache warm\n\
2026-12-08 10:00:03.000 ERROR api first failure\n\
2026-12-08 10:00:05.000 WARN cache miss\n\
2026-12-08 10:00:07.000 INFO api retry\n\
2026-12-08 10:00:09.000 ERROR billing charge failed\n";

    // /deploy asks before running; /ship runs /deploy, so it asks too.
    const COMMANDS: &str = "[[command]]\nname = \"restart\"\nrun = \"echo restarted\"\n\n\
[[command]]\nname = \"deploy\"\nrun = \"echo deployed\"\nask = true\n\n\
[[command]]\nname = \"ship\"\nrun = [\"/deploy\", \"echo shipped\"]\n";

    fn settle(app: &mut Headless, ms: u64) {
        app.wait(Duration::from_millis(ms)).unwrap();
    }

    /// Runs `f` on a tokio runtime in its own thread while the headless app goes on.
    fn off_ui<R: Send + 'static>(app: &mut Headless, f: impl Future<Output = R> + Send + 'static) -> R {
        let t = std::thread::spawn(move || tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f));
        while !t.is_finished() {
            settle(app, 10);
        }
        t.join().unwrap()
    }

    fn ui() -> WsHandle {
        testing::HANDLE.lock().unwrap().clone().expect("the App ran")
    }

    fn list(app: &mut Headless) -> Vec<Value> {
        let v = off_ui(app, async { list_commands(&ui(), ListCommands::default(), &Who::default()).await }).unwrap();
        v["commands"].as_array().unwrap().clone()
    }

    fn entry(app: &mut Headless, id: &str) -> Value {
        list(app).into_iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("{id} listed"))
    }

    fn run(app: &mut Headless, id: &str) -> Result<Value, String> {
        let a = RunCommand { id: id.to_string(), target: Some("user".into()), group: None, args: None, timeout_s: Some(10) };
        off_ui(app, async move { run_command(&ui(), a, &Who::default()).await })
    }

    /// Reads the window's state on the UI thread.
    fn read<T: Send + 'static>(app: &mut Headless, f: impl FnOnce(Ws) -> T + Send + 'static) -> T {
        off_ui(app, async move { ui().on_ui(f).await.unwrap() })
    }

    #[derive(Debug, PartialEq)]
    struct Seen {
        side: bool,
        selected: Option<usize>,
        recent: Vec<String>,
        palette_open: bool,
        page: bool,
    }

    fn seen(app: &mut Headless) -> Seen {
        read(app, |w| Seen {
            side: w.side.get_untracked(),
            selected: w.selected.get_untracked(),
            recent: w.palette.recent.get_untracked(),
            palette_open: w.palette.open.get_untracked(),
            page: w.page.with_untracked(|p| p.is_some()),
        })
    }

    fn set_control(app: &mut Headless, on: bool) {
        read(app, move |w| w.set.prefs.update(|p| p.set(crate::prefs::MCP_CONTROL, on.to_string())));
    }

    #[test]
    fn list_and_run_commands() {
        let root = std::env::temp_dir().join(format!("log_nsh_mcp_cmds_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("cfg")).unwrap();
        let path = root.join("api.log");
        std::fs::File::create(&path).unwrap().write_all(LOG.as_bytes()).unwrap();
        // A Terminal Command, from the Project's commands.toml (the log's folder).
        std::fs::create_dir_all(root.join(".logviewer")).unwrap();
        std::fs::write(root.join(".logviewer").join("commands.toml"), COMMANDS).unwrap();
        // SAFETY: set before the engine starts; this binary's only App test.
        unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
        crate::set_open_path(Some(path.clone()));
        let mut config = EngineConfig::new(Root::of::<crate::App>());
        config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
        config.viewport = Size { width: Points(1300.0), height: Points(860.0) };
        config.environment.window = config.viewport;
        let mut app = Headless::start(config).unwrap();
        settle(&mut app, 1500);
        assert_eq!(read(&mut app, |w| w.stats.get_untracked().is_some()), true, "the log opened");

        // Recently used starts with one command in it (from the palette).
        read(&mut app, |w| w.palette.recent.set(vec!["workspace.open".into()]));

        // Allow control off: nothing is runnable, and nothing runs.
        set_control(&mut app, false);
        let side = entry(&mut app, "sidebar.toggle_right");
        assert_eq!(side["runnable"], false, "{side}");
        assert!(side["reason"].as_str().unwrap().contains("Allow control"), "{side}");
        let before = seen(&mut app);
        let err = run(&mut app, "sidebar.toggle_right").unwrap_err();
        assert!(err.contains("Allow control"), "{err}");
        settle(&mut app, 100);
        assert_eq!(seen(&mut app), before);

        // list_commands: names as the palette writes them, `on`, shortcuts, `needs`.
        set_control(&mut app, true);
        let side = entry(&mut app, "sidebar.toggle_right");
        assert_eq!(side["name"], "Dock: Right Sidebar");
        assert_eq!(side["needs"], "control");
        assert!(side["on"].is_boolean() && side["runnable"] == true && side.get("reason").is_none(), "{side}");
        let next = entry(&mut app, "navigate.next_error");
        assert_eq!(next["runnable"], true, "{next}");
        assert!(next.get("on").is_none());
        let pal = entry(&mut app, "command_palette.toggle");
        assert!(pal["shortcut"].is_string(), "{pal}");
        // Go to Time takes `time`.
        let go = entry(&mut app, "navigate.go_to_time");
        assert_eq!(go["args"]["required"], serde_json::json!(["time"]), "{go}");
        // The Terminal Command: needs Allow devices, takes a Device and words.
        let restart = entry(&mut app, "terminal./restart");
        assert_eq!(restart["needs"], "devices");
        assert_eq!(restart["runnable"], false);
        assert!(restart["reason"].as_str().unwrap().contains("Allow devices"), "{restart}");
        assert!(restart["args"]["properties"]["device"].is_object(), "{restart}");
        // One that asks before running, or runs one that does: listed, never runnable by an agent.
        let deploy = entry(&mut app, "terminal./deploy");
        assert_eq!(deploy["runnable"], false, "{deploy}");
        assert_eq!(deploy["reason"], "/deploy asks before running: only the user runs it", "{deploy}");
        let ship = entry(&mut app, "terminal./ship");
        assert_eq!(ship["runnable"], false, "{ship}");
        assert_eq!(ship["reason"], "/ship asks before running (via /deploy): only the user runs it", "{ship}");

        // On: the dock toggles and `on` says so; Recently used and the palette stay.
        let was = before.side;
        let out = run(&mut app, "sidebar.toggle_right").unwrap();
        assert_eq!(out["on"], !was, "{out}");
        let now = seen(&mut app);
        assert_eq!(now.side, !was);
        assert_eq!(now.recent, before.recent);
        assert!(!now.palette_open);
        let out = run(&mut app, "sidebar.toggle_right").unwrap();
        assert_eq!(out["on"], was, "{out}");

        // Next Error moves the selected row: 0 -> 3 -> 6; the call answers once it moved.
        read(&mut app, |w| w.show_line(0));
        let out = run(&mut app, "navigate.next_error").unwrap();
        assert!(out.get("on").is_none(), "{out}");
        assert_eq!(out["view"]["selected_row"], 3, "{out}");
        assert_eq!(seen(&mut app).selected, Some(3));
        let out = run(&mut app, "navigate.next_error").unwrap();
        assert_eq!(out["view"]["selected_row"], 6, "{out}");
        assert_eq!(seen(&mut app).selected, Some(6));
        // None after it: the call answers with what the Command said.
        let out = run(&mut app, "navigate.next_error").unwrap();
        assert!(out["message"].as_str().unwrap().contains("No error after"), "{out}");
        assert_eq!(seen(&mut app).recent, before.recent, "Recently used unchanged");

        // A note said by a run comes back as `message`, with the agent's name first.
        read(&mut app, |w| w.palette.add(Command::window("test.say", "Test", "Say", |w| w.say("hello from test".into()))));
        let out = run(&mut app, "test.say").unwrap();
        assert_eq!(out["message"], "Agent: hello from test", "{out}");
        let out = run(&mut app, "sidebar.toggle_right").unwrap();
        assert!(out.get("message").is_none(), "an old note is not new: {out}");
        run(&mut app, "sidebar.toggle_right").unwrap();

        // No target: refused, nothing moves.
        let a = RunCommand { id: "navigate.next_error".into(), target: None, group: None, args: None, timeout_s: None };
        let err = off_ui(&mut app, async move { run_command(&ui(), a, &Who::default()).await }).unwrap_err();
        assert!(err.contains("`target`") && err.contains("user"), "{err}");
        assert_eq!(seen(&mut app).selected, Some(6));

        // Terminal Command with Allow devices off, and an unknown id: refused.
        let err = run(&mut app, "terminal./restart").unwrap_err();
        assert!(err.contains("Allow devices"), "{err}");
        let err = run(&mut app, "nope.nothing").unwrap_err();
        assert!(err.contains("no command") && err.contains("nope.nothing"), "{err}");

        // On the Settings tab, a log-only command is not runnable, and refused.
        read(&mut app, |w| w.show_page(Page::Settings));
        settle(&mut app, 200);
        let next = entry(&mut app, "navigate.next_error");
        assert_eq!(next["runnable"], false);
        assert_eq!(next["reason"], "only in a log tab");
        let sel = seen(&mut app).selected;
        let err = run(&mut app, "navigate.next_error").unwrap_err();
        assert!(err.contains("only in a log tab"), "{err}");
        settle(&mut app, 300);
        assert_eq!(seen(&mut app).selected, sel);
        assert_eq!(seen(&mut app).recent, before.recent);

        // ---- A Log Terminal is the user's (terminal-log-space, task 5.3): no Command reaches it over MCP.
        read(&mut app, |w| w.close_page(&Page::Settings));
        assert!(read(&mut app, |w| crate::live::terminal::make(w).is_some()), "a Terminal Log Space opened");
        settle(&mut app, 600);
        assert!(read(&mut app, crate::live::terminal_ui::is_here), "the Terminal Log Space shows");
        let registered: Vec<String> = read(&mut app, |w| w.palette.commands.with_untracked(|v| v.iter().map(|c| c.id.to_string()).filter(|id| crate::live::terminal::is_log_terminal_command(id)).collect()));
        let mut want: Vec<String> = crate::live::terminal::COMMANDS.iter().map(|s| s.to_string()).collect();
        let mut got = registered;
        want.sort();
        got.sort();
        assert_eq!(got, want, "every Command with the `log_terminal.` prefix is in terminal::COMMANDS, and the other way round");
        // Never listed.
        let listed: Vec<String> = list(&mut app).iter().map(|c| c["id"].as_str().unwrap().to_string()).collect();
        assert!(listed.iter().all(|id| !crate::live::terminal::is_log_terminal_command(id)), "{listed:?}");
        // Never run, ⌃`'s command included while it would open the Log Terminal: refused, and the panel does not move.
        let open_before = read(&mut app, |w| w.live.terminal.open.get_untracked());
        let sent_before = read(&mut app, |w| crate::live::terminal::link_of(crate::live::shown(w).unwrap().0).map(|l| l.state()));
        for id in crate::live::terminal::COMMANDS.iter().copied().chain(["terminal.toggle"]) {
            let err = run(&mut app, id).unwrap_err();
            assert!(err.contains("Log Terminal is the user's"), "{id}: {err}");
        }
        settle(&mut app, 200);
        assert_eq!(read(&mut app, |w| w.live.terminal.open.get_untracked()), open_before);
        let sent_after = read(&mut app, |w| crate::live::terminal::link_of(crate::live::shown(w).unwrap().0).map(|l| l.state()));
        assert_eq!(sent_before.map(|s| (s.phase, s.command)), sent_after.map(|s| (s.phase, s.command)), "nothing reached the shell");
        // The user's own run of the same Command works.
        read(&mut app, |w| w.live.terminal.open.set(false));
        read(&mut app, |w| w.palette.commands.with_untracked(|v| v.iter().find(|c| &*c.id == "log_terminal.toggle").cloned()).map(|c| palette_ui::run(w, &c)));
        settle(&mut app, 100);
        assert!(read(&mut app, |w| w.live.terminal.open.get_untracked()), "the user's Show / Hide opens the panel");
    }
}
