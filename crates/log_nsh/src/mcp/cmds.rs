//! The MCP tools `list_commands` and `run_command` (design, decisions 4 and 5).
//!
//! Both read the Command Palette's registry (`w.palette.commands`) on the UI
//! thread through the bridge. `run_command` calls the Command's own function,
//! not `palette_ui::run`: the palette does not open or close, and the user's
//! Recently used stays as it was. It refuses Terminal Commands (they run shell
//! commands on a Device) and any Command the palette would not list on the
//! tab shown (`palette_ui::available`), and runs nothing while the Allow
//! control setting is off (`mcp::gate`).

use crate::mcp::bridge::WsHandle;
use crate::cmd_ctx::Ctx;
use crate::palette_ui::{self, Command};
use crate::state::Ws;
use serde_json::{json, Value};

/// Why `run_command` never runs a Terminal Command (and `list_commands` says so).
pub const TERMINAL_REASON: &str = "Terminal Commands run shell commands on a Device and cannot be run over MCP";

/// Why `run_command` runs nothing while Allow control is off.
pub use crate::mcp::gate::CONTROL_OFF;

/// The arguments of `run_command`.
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct RunCommand {
    /// The command's `id`, as `list_commands` gives it (for example "sidebar.toggle_right").
    pub id: String,
}

/// Whether `c` can run over MCP on the tab shown; `Err` says why not.
// The View is the tab shown until `run_command` takes `target` (task 7.4).
fn runnable(w: Ws, c: &Command) -> Result<(), &'static str> {
    if crate::terminal::is_terminal_command(&c.id) {
        return Err(TERMINAL_REASON);
    }
    palette_ui::available(w, w.shown.get_untracked(), c)
}

/// One Command as `list_commands` gives it.
fn describe(w: Ws, c: &Command) -> Value {
    let (stroke, _) = w.palette.key_of(c);
    let mut o = json!({
        "id": c.id.to_string(),
        "name": c.name(),
        "shortcut": if stroke.is_empty() { Value::Null } else { Value::String(stroke) },
    });
    if let Some(on) = c.on {
        o["on"] = Value::Bool(on(w));
    }
    match runnable(w, c) {
        Ok(()) => o["runnable"] = Value::Bool(true),
        Err(why) => {
            o["runnable"] = Value::Bool(false);
            o["reason"] = Value::String(why.to_string());
        }
    }
    o
}

/// The registry now, each Command with whether it can run on the tab shown.
fn list_on_ui(w: Ws) -> Value {
    let cmds: Vec<Command> = w.palette.commands.get_untracked();
    let list: Vec<Value> = cmds.iter().map(|c| describe(w, c)).collect();
    json!({ "commands": list })
}

/// Runs the Command `id` on the UI thread, or says why not.
fn run_on_ui(w: Ws, id: &str) -> Result<Value, String> {
    let Some(c) = w.palette.commands.with_untracked(|v| v.iter().find(|c| *c.id == *id).cloned()) else {
        crate::mcp::gate(w, crate::mcp::Level::Control, None)?;
        return Err(format!("there is no command with id \"{id}\" (list_commands gives the ids)"));
    };
    crate::mcp::gate(w, c.needs.max(crate::mcp::Level::Control), None)?;
    runnable(w, &c).map_err(|why| format!("\"{id}\" cannot run now: {why}"))?;
    // No `args` yet (task 7.4): a Command that needs one would ask the user, so it is refused.
    crate::cmd_args::check(None, c.args).map_err(|why| format!("\"{id}\": {why}"))?;
    let seq = toast_seq(w);
    let done = c.call(&Ctx::shown(w)).map_err(|why| format!("\"{id}\": {why}"))?;
    let mut out = json!({ "id": c.id.to_string(), "ran": true });
    // What it did, as it says (a row, a message).
    if let Value::Object(m) = done {
        for (k, v) in m {
            out[k.as_str()] = v;
        }
    }
    if let Some(on) = c.on {
        out["on"] = Value::Bool(on(w));
    }
    // The status bar's note, when this run said one (a new note, or the same text said again).
    if toast_seq(w) != seq && out.get("message").is_none() {
        if let Some(text) = w.toast.with_untracked(|t| t.as_ref().map(|t| t.text.clone())) {
            out["message"] = Value::String(text);
        }
    }
    Ok(out)
}

/// Which note the status bar shows (0: none).
fn toast_seq(w: Ws) -> u64 {
    w.toast.with_untracked(|t| t.as_ref().map_or(0, |t| t.seq))
}

/// `list_commands`: every Command of the Command Palette's registry.
pub async fn list_commands(ui: &WsHandle) -> Result<Value, String> {
    ui.on_ui(list_on_ui).await.map_err(|e| e.to_string())
}

/// `run_command`: runs one Command, as its shortcut would.
pub async fn run_command(ui: &WsHandle, a: RunCommand) -> Result<Value, String> {
    ui.on_ui(move |w| run_on_ui(w, &a.id)).await.map_err(|e| e.to_string())?
}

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

    const RESTART: &str = "[[command]]\nname = \"restart\"\nrun = \"echo restarted\"\n";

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
        let v = off_ui(app, async { list_commands(&ui()).await }).unwrap();
        v["commands"].as_array().unwrap().clone()
    }

    fn entry(app: &mut Headless, id: &str) -> Value {
        list(app).into_iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("{id} listed"))
    }

    fn run(app: &mut Headless, id: &str) -> Result<Value, String> {
        let id = id.to_string();
        off_ui(app, async move { run_command(&ui(), RunCommand { id }).await })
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
        std::fs::write(root.join(".logviewer").join("commands.toml"), RESTART).unwrap();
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

        // list_commands: names as the palette writes them, `on`, shortcuts.
        let side = entry(&mut app, "sidebar.toggle_right");
        assert_eq!(side["name"], "Dock: Right Sidebar");
        assert!(side["on"].is_boolean() && side["runnable"] == true && side.get("reason").is_none(), "{side}");
        let next = entry(&mut app, "navigate.next_error");
        assert_eq!(next["runnable"], true, "{next}");
        assert!(next.get("on").is_none());
        let pal = entry(&mut app, "command_palette.toggle");
        assert!(pal["shortcut"].is_string(), "{pal}");
        // The Terminal Command: listed, never runnable.
        let restart = entry(&mut app, "terminal./restart");
        assert_eq!(restart["runnable"], false);
        assert_eq!(restart["reason"], TERMINAL_REASON);

        // Allow control off: refused, nothing changes.
        set_control(&mut app, false);
        let before = seen(&mut app);
        let err = run(&mut app, "sidebar.toggle_right").unwrap_err();
        assert!(err.contains("Allow control"), "{err}");
        settle(&mut app, 100);
        assert_eq!(seen(&mut app), before);

        // On: the dock toggles and `on` says so; Recently used and the palette stay.
        set_control(&mut app, true);
        let was = before.side;
        let out = run(&mut app, "sidebar.toggle_right").unwrap();
        assert_eq!(out["on"], !was, "{out}");
        let now = seen(&mut app);
        assert_eq!(now.side, !was);
        assert_eq!(now.recent, before.recent);
        assert!(!now.palette_open);
        let out = run(&mut app, "sidebar.toggle_right").unwrap();
        assert_eq!(out["on"], was, "{out}");

        // Next Error moves the selected row: 0 -> 3 -> 6.
        read(&mut app, |w| w.show_line(0));
        let out = run(&mut app, "navigate.next_error").unwrap();
        assert!(out.get("on").is_none(), "{out}");
        settle(&mut app, 300);
        assert_eq!(seen(&mut app).selected, Some(3));
        run(&mut app, "navigate.next_error").unwrap();
        settle(&mut app, 300);
        assert_eq!(seen(&mut app).selected, Some(6));
        assert_eq!(seen(&mut app).recent, before.recent, "Recently used unchanged");

        // A note said by a run comes back as `message`.
        read(&mut app, |w| w.palette.add(Command::window("test.say", "Test", "Say", |w| w.say("hello from test".into()))));
        let out = run(&mut app, "test.say").unwrap();
        assert_eq!(out["message"], "hello from test", "{out}");
        let out = run(&mut app, "sidebar.toggle_right").unwrap();
        assert!(out.get("message").is_none(), "an old note is not new: {out}");
        run(&mut app, "sidebar.toggle_right").unwrap();

        // Terminal Command and an unknown id: refused.
        let err = run(&mut app, "terminal./restart").unwrap_err();
        assert!(err.contains(TERMINAL_REASON), "{err}");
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
    }
}
