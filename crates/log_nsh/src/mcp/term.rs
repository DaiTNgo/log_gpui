//! Terminal Commands over MCP (openspec `agent-group-mcp`, task 6.4;
//! ADR-0025 "No shell text of the agent's own").
//!
//! `run_command` runs a Terminal Command (`terminal./<name>`) by its name
//! only, with the words it takes (`args.args`) on a Device (`args.device`,
//! else the Device the target's Live Log Space follows). It needs Allow
//! devices and the Device's "Agents may use this Device" (`gate`). It runs
//! as the Commands tab runs one ([`crate::commands::engine`]): the Device is
//! connected first if it is not, without its tab or Shell; its steps run in
//! order; what they print and the exit code come back as the call's result.
//! Nothing here takes a shell line: each word an agent sends is checked
//! ([`safe_word`]) before it is put into the command's steps, and goes only
//! where an argument is: a command whose step (as its author wrote it)
//! puts a value where the command it runs is, or a variable's name, is
//! refused ([`agent_steps_on`]); whether a step is another `/command` is read
//! from it as written, so a word cannot make it one. A step only the
//! Terminal has (`/bookmark`, `/clear`, `/help`) is refused, a value the
//! command needs left out runs nothing, and there is no way to type into a
//! Device Shell or the Terminal.

use crate::cmd_args::{Arg, ArgKind};
use crate::commands::engine::{Sink, Step, agent_steps_on, run_steps};
use crate::device::Device;
use crate::devices::Conn;
use crate::mcp::gate::{Level, gate};
use crate::state::{ViewId, Ws};
use crate::terminal::Kind;
use nsh_core::prelude::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// What a Terminal Command takes over MCP (`list_commands` shows it).
pub const TERM_ARGS: &[Arg] = &[
    Arg::optional("device", ArgKind::Text, "The Device to run it on, by name (get_state lists the Devices). Default: the Device the target's Live Log Space follows."),
    Arg::optional("args", ArgKind::Texts, "The words the command takes after its name, one per item (as its `about` and `takes` say). Each word: letters, digits and - _ . : / = @ , + only, not starting with -."),
];

/// How often a run waiting for its Device looks at the connection.
const POLL: Duration = Duration::from_millis(60);

/// The longest word an agent may pass.
const WORD_MAX: usize = 200;

/// The Terminal Command's name in `id` (`terminal./restart` -> `restart`).
pub fn name_of(id: &str) -> Option<&str> {
    id.strip_prefix("terminal./").filter(|n| !n.is_empty())
}

/// A word an agent may put into a Terminal Command: no space, quote, `$`,
/// `;`, `|`, `&`, redirection, glob or backslash can reach the shell, and
/// it does not start with `-` (it cannot add an option the command's author
/// did not write).
pub fn safe_word(word: &str) -> bool {
    !word.is_empty() && word.len() <= WORD_MAX && !word.starts_with('-') && word.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:/=@,+".contains(c))
}

/// The Device a Terminal Command over MCP runs on: `args.device`, else the
/// one the Live Log Space of View `view` follows. `None`: neither.
pub fn device_for(w: Ws, view: ViewId, args: &Value) -> Option<String> {
    if let Some(d) = args.get("device").and_then(Value::as_str).map(str::trim).filter(|d| !d.is_empty()) {
        return Some(d.to_string());
    }
    let id = w.view(view)?.file.with_untracked(|f| f.as_ref().map(|f| f.id))?;
    untracked(|| crate::live::device_of(w, id)).filter(|d| d != crate::os_words::LOCAL_DEVICE)
}

/// Whether a Terminal Command could run over MCP on View `view` now (for
/// `list_commands`): Allow devices on, and a Device to run on that agents
/// may use. Without `args` the Device is the view's own, if any.
pub fn runnable(w: Ws, view: ViewId) -> Result<(), String> {
    gate(w, Level::Devices, None)?;
    match device_for(w, view, &Value::Null) {
        Some(d) => gate(w, Level::Devices, Some(&d)),
        // It can still run with `args.device`.
        None => Ok(()),
    }
}

/// How a run over MCP ends: the call's answer.
pub type Outcome = Signal<Option<Result<Value, String>>>;

/// Starts the Terminal Command `id` on the UI thread with `args`, for View
/// `view`. `Err`: refused, nothing ran. Else `out` (made by the caller, it
/// may go before the run ends: it is written with `try_set`) gets what it
/// printed and its exit code once it is done. The run goes on whatever
/// happens to the call.
pub fn start(w: Ws, view: ViewId, id: &str, args: &Value, out: Outcome) -> Result<(), String> {
    let Some(name) = name_of(id) else { return Err(format!("\"{id}\" is not a Terminal Command")) };
    // The switch first: an agent learns nothing of Devices it may not use.
    gate(w, Level::Devices, None)?;
    let Some(cmd) = untracked(|| crate::terminal::all(w)).into_iter().find(|c| c.name == name) else {
        return Err(format!("there is no Terminal Command /{name} now (list_commands gives them)"));
    };
    // "Ask before running" is the user's question: an agent cannot answer it (commands-review 03).
    if cmd.ask || untracked(|| w.term.loaded.with(|l| l.asks(name))) {
        return Err(format!("/{name} asks the user before it runs: an agent cannot answer that, so the user must run it in the app"));
    }
    let words: Vec<String> = match args.get("args") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().map(|v| v.as_str().unwrap_or_default().trim().to_string()).collect(),
        Some(_) => return Err("`args.args` must be a list of words".into()),
    };
    if let Some(bad) = words.iter().find(|w| !safe_word(w)) {
        return Err(format!("the word \"{bad}\" cannot be passed to a Terminal Command: each word may hold letters, digits and - _ . : / = @ , + only, and not start with - (no spaces, quotes, shell signs or options)"));
    }
    let Some(device) = device_for(w, view, args) else {
        return Err(format!("/{name} needs a Device: give `args.device` (get_state lists the Devices), or a target whose Live Log Space follows one"));
    };
    gate(w, Level::Devices, Some(&device))?;
    let Some(d) = untracked(|| w.dev.get(&device)) else { return Err(format!("there is no Device \"{device}\"")) };
    let line = if words.is_empty() { format!("/{name}") } else { format!("/{name} {}", words.join(" ")) };
    // A value it needs left out, or a step that would take an agent's word
    // as the command it runs (or a variable's name), runs nothing.
    let steps = untracked(|| agent_steps_on(w, &line, Some(&d)))?;
    if let Some(Step::Built(b, _)) = steps.iter().find(|s| matches!(s, Step::Built(..))) {
        return Err(format!("/{name} uses /{b}, which only the Terminal of a Log Space has: the user can run it there"));
    }
    log::info!("MCP terminal command /{} on {device}", cmd.name);
    let conn = untracked(|| w.dev.rt_of(&device));
    if conn.conn == Conn::On {
        run(w, name.to_string(), d, steps, out);
    } else {
        if conn.conn != Conn::Connecting {
            crate::devices::connect_quiet(w, &device);
        }
        wait(w, name.to_string(), d, steps, out, conn.retries);
    }
    Ok(())
}

/// Waits for the Device to be connected, then runs; a connection that fails
/// (or a question the user must answer) ends the call with why.
fn wait(w: Ws, name: String, d: Device, steps: Vec<Step>, out: Outcome, retries: u32) {
    w.root.run(|| {
        set_timeout(POLL, move || {
            let rt = w.dev.rt_of(&d.name);
            match rt.conn {
                Conn::On => run(w, name, d, steps, out),
                Conn::Off => {
                    let why = if rt.error.is_empty() { "cancelled".to_string() } else { rt.error.clone() };
                    out.try_set(Some(Err(format!("Could not connect to {}: {why}", d.name))));
                }
                Conn::Lost if rt.retries > retries => {
                    out.try_set(Some(Err(format!("Could not connect to {}: {}", d.name, rt.error))));
                }
                _ if rt.ask.is_some() || rt.host_key.is_some() => {
                    // Signing in asks the user something: only they answer (in its Device tab).
                    out.try_set(Some(Err(format!("{} asks a question to sign in (a code, a password or a new host key): the user must answer it in the app, then call again", d.name))));
                }
                _ => wait(w, name, d, steps, out, retries),
            }
        });
    });
}

/// What the steps print, kept for the call's answer.
struct Capture(RefCell<Vec<(Kind, String)>>);

impl Sink for Capture {
    fn say(&self, kind: Kind, text: String) {
        self.0.borrow_mut().push((kind, text));
    }
    fn built(&self, _name: &str, _args: &str) {}
}

/// Runs `steps` on `d` (connected): `out` gets the output and exit code.
fn run(w: Ws, name: String, d: Device, steps: Vec<Step>, out: Outcome) {
    let cap = Rc::new(Capture(RefCell::new(Vec::new())));
    let sink = cap.clone();
    w.root.run(|| {
        spawn(async move {
            let device = d.name.clone();
            let (ok, _) = run_steps(steps, Some(d), sink).await;
            let lines = std::mem::take(&mut *cap.0.borrow_mut());
            let (output, exit) = outcome(ok, &lines);
            log::info!("MCP terminal command /{name} on {device}: {}", exit.map_or("no exit status".to_string(), |c| format!("exit {c}")));
            out.try_set(Some(Ok(json!({ "command": format!("/{name}"), "device": device, "ok": ok, "exit_code": exit, "output": output }))));
        })
    });
}

/// What a run printed (its notes left out, colors taken off) and its exit
/// code: 0 when every step ended well, else the failing step's (`exit N`),
/// None when it had none (it could not run, or ended without one).
fn outcome(ok: bool, lines: &[(Kind, String)]) -> (String, Option<u32>) {
    let mut kept: Vec<&(Kind, String)> = lines.iter().filter(|(k, _)| matches!(k, Kind::Out | Kind::Err)).collect();
    let exit = if ok {
        Some(0)
    } else {
        match kept.last().filter(|(k, _)| *k == Kind::Err).and_then(|(_, t)| t.strip_prefix("exit ")?.trim().parse().ok()) {
            Some(code) => {
                kept.pop();
                Some(code)
            }
            None => None,
        }
    };
    let text = kept.iter().map(|(_, t)| crate::ansi::strip(t)).collect::<Vec<_>>().join("\n");
    (text, exit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_words_pass() {
        for ok in ["api", "worker-2", "v1.2.3", "eu:west", "/var/log/api", "a=b", "x@y", "1,2", "+5"] {
            assert!(safe_word(ok), "{ok}");
        }
        for bad in ["", "a b", "a;b", "$(id)", "`id`", "a|b", "a&b", "a>b", "*", "~", "'a'", "\"a\"", "a\\b", "-", "-n", "--lines=20", "\n"] {
            assert!(!safe_word(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_plain_word_is_never_the_command_a_step_runs() {
        use crate::commands::engine::value_at_head;
        // These pass `safe_word`: where a step puts them decides what they can do.
        for word in ["LD_PRELOAD=/tmp/x.so", "/other", "/bin/sh"] {
            assert!(safe_word(word), "{word}");
        }
        // A step that starts with a value would run the word (or set a variable): refused for an agent.
        for step in ["{1}", "{cmd} --status", "{args}", "!{1}", "/{1} x", "{1} ls", "cd /tmp && {1}"] {
            assert!(value_at_head(step, "<cmd>"), "{step}");
        }
        // A value as an argument is the author's command with the agent's word after it.
        for step in ["systemctl restart {service}", "journalctl -u {1} -n 50", "/logs {1}", "echo {args}"] {
            assert!(!value_at_head(step, "<service>"), "{step}");
        }
    }

    #[test]
    fn the_exit_code_is_read_from_the_failing_step() {
        let lines = vec![(Kind::Note, "runs echo a".to_string()), (Kind::Out, "a".to_string()), (Kind::Err, "exiting".to_string()), (Kind::Err, "exit 3".to_string())];
        assert_eq!(outcome(false, &lines), ("a\nexiting".to_string(), Some(3)));
        assert_eq!(outcome(true, &lines[..2]), ("a".to_string(), Some(0)));
        let unreachable = vec![(Kind::Err, "Network is unreachable".to_string())];
        assert_eq!(outcome(false, &unreachable), ("Network is unreachable".to_string(), None));
    }

    #[test]
    fn terminal_ids_name_their_command() {
        assert_eq!(name_of("terminal./restart"), Some("restart"));
        assert_eq!(name_of("terminal.toggle"), None);
        assert_eq!(name_of("terminal./"), None);
    }
}
