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
//!
//! A run never outlives its call (commands-review 01): an agent has no
//! Stop, so a step that never ends (`journalctl -f`) must not run on.
//! At the call's `timeout_s` ([`Outcome::over`]) the shell step is ended on
//! the Device (asked to stop, its SSH channel closed) and the call answers
//! with what it printed until then, `stopped` saying so. If the call goes
//! first (the bridge stops, the client leaves) the run is ended the same.
//! The output kept for the answer is bounded: its last `KEEP_BYTES`
//! (each line at most `LINE_BYTES`), the answer saying how many lines
//! were cut before.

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
use std::collections::VecDeque;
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
/// one Device the Live Log Space of View `view` follows files on that has a
/// shell (this computer's files are none). `None`: neither, or several (then
/// the agent says which with `device`).
pub fn device_for(w: Ws, view: ViewId, args: &Value) -> Option<String> {
    if let Some(d) = args.get("device").and_then(Value::as_str).map(str::trim).filter(|d| !d.is_empty()) {
        return Some(d.to_string());
    }
    let id = w.view(view)?.file.with_untracked(|f| f.as_ref().map(|f| f.id))?;
    let shells: Vec<String> = untracked(|| crate::live::devices_of(w, id)).into_iter().filter_map(|d| w.dev.list.with_untracked(|l| crate::terminal::shell_device(&d, l))).collect();
    match shells.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// Why an agent never runs `/name`: it asks before running (itself, or a
/// command its steps run), and only the user answers that (commands-review
/// 03, 15). `None`: it does not ask.
pub fn asks_user(w: Ws, name: &str) -> Option<String> {
    let asker = untracked(|| w.term.loaded.with(|l| l.asker(name)))?;
    let via = if asker == name { String::new() } else { format!(" (via /{asker})") };
    Some(format!("/{name} asks before running{via}: only the user runs it"))
}

/// Whether the Terminal Command `/name` could run over MCP on View `view`
/// now (for `list_commands`): it does not ask before running, Allow devices
/// is on, and a Device to run on that agents may use. Without `args` the
/// Device is the view's own, if any.
pub fn runnable(w: Ws, view: ViewId, name: &str) -> Result<(), String> {
    // Whatever is switched on, an agent never runs it: said first.
    if let Some(why) = asks_user(w, name) {
        return Err(why);
    }
    gate(w, Level::Devices, None)?;
    match device_for(w, view, &Value::Null) {
        Some(d) => gate(w, Level::Devices, Some(&d)),
        // It can still run with `args.device`.
        None => Ok(()),
    }
}

/// How a run over MCP ends: the call's answer, and whether the call's wait
/// (`timeout_s`) is up. Both are made by the caller under the call's wait
/// and go with it: once they are gone, or `over` is set, the run is not
/// wanted any more and its shell step is ended on the Device.
#[derive(Clone, Copy)]
pub struct Outcome {
    /// The answer, once the run ended.
    pub done: Signal<Option<Result<Value, String>>>,
    /// Set when `timeout_s` is up: the run stops and answers with what it printed so far.
    pub over: Signal<bool>,
}

impl Outcome {
    /// Made under the call's wait (on the UI thread).
    pub fn new() -> Self {
        Outcome { done: signal(None), over: signal(false) }
    }

    /// The answer, read by the call's wait.
    pub fn get(&self) -> Option<Result<Value, String>> {
        self.done.get()
    }

    /// Writes the answer; nothing once the call stopped waiting.
    fn try_set(&self, v: Option<Result<Value, String>>) -> bool {
        self.done.try_set(v)
    }

    /// Still wanted: the call waits for it and its `timeout_s` is not up.
    fn wanted(&self) -> bool {
        untracked(|| self.done.try_get().is_some_and(|d| d.is_none()) && self.over.try_get() == Some(false))
    }
}

impl Default for Outcome {
    fn default() -> Self {
        Self::new()
    }
}

/// Starts the Terminal Command `id` on the UI thread with `args`, for View
/// `view`. `Err`: refused, nothing ran. Else `out` (made by the caller, it
/// may go before the run ends: it is written with `try_set`) gets what it
/// printed and its exit code once it is done. The run does not outlive the
/// call: once `out.over` is set (the call's `timeout_s` is up) its shell
/// step is ended on the Device and `out` gets what it printed so far, with
/// `stopped`; once `out` is gone (the call ended, the bridge stopped) it is
/// ended the same, answering no one.
pub fn start(w: Ws, view: ViewId, id: &str, args: &Value, out: Outcome) -> Result<(), String> {
    let Some(name) = name_of(id) else { return Err(format!("\"{id}\" is not a Terminal Command")) };
    // The switch first: an agent learns nothing of Devices it may not use.
    gate(w, Level::Devices, None)?;
    let Some(cmd) = untracked(|| crate::terminal::all(w)).into_iter().find(|c| c.name == name) else {
        return Err(format!("there is no Terminal Command /{name} now (list_commands gives them)"));
    };
    // "Ask before running" is the user's question: an agent cannot answer it (commands-review 03).
    if cmd.ask || asks_user(w, name).is_some() {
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

/// The most bytes of output a run keeps for its answer: past it the oldest
/// lines go (the answer says how many).
const KEEP_BYTES: usize = 256 * 1024;

/// The most bytes of one line kept: a longer one keeps its end.
const LINE_BYTES: usize = 16 * 1024;

/// What the steps printed, kept for the call's answer: the last `max`
/// bytes of it (a line counts its length and one), and how many lines went before.
#[derive(Default)]
struct Kept {
    lines: VecDeque<(Kind, String)>,
    bytes: usize,
    cut: usize,
}

impl Kept {
    /// Keeps `text` (at most [`LINE_BYTES`] of it), dropping the oldest
    /// lines past `max` bytes; the newest line always stays.
    fn keep(&mut self, kind: Kind, text: String, max: usize) {
        let text = tail_of(text, LINE_BYTES);
        self.bytes += text.len() + 1;
        self.lines.push_back((kind, text));
        while self.bytes > max && self.lines.len() > 1 {
            let Some((_, old)) = self.lines.pop_front() else { break };
            self.bytes -= old.len() + 1;
            self.cut += 1;
        }
    }
}

/// Where the steps of a run over MCP print: [`Kept`] for the answer, and
/// still [`Sink::live`] while the call waits for it.
struct Capture {
    kept: RefCell<Kept>,
    out: Outcome,
}

/// The last `max` bytes of `text` (on a character boundary), `…` before them when cut.
fn tail_of(text: String, max: usize) -> String {
    if text.len() <= max {
        return text;
    }
    let mut at = text.len() - max;
    while !text.is_char_boundary(at) {
        at += 1;
    }
    format!("…{}", &text[at..])
}

impl Sink for Capture {
    fn say(&self, kind: Kind, text: String) {
        self.kept.borrow_mut().keep(kind, text, KEEP_BYTES);
    }
    fn built(&self, _name: &str, _args: &str) {}
    fn live(&self) -> bool {
        self.out.wanted()
    }
}

/// Runs `steps` on `d` (connected): `out` gets the output and exit code.
fn run(w: Ws, name: String, d: Device, steps: Vec<Step>, out: Outcome) {
    let cap = Rc::new(Capture { kept: RefCell::new(Kept::default()), out });
    let sink = cap.clone();
    w.root.run(|| {
        spawn(async move {
            let device = d.name.clone();
            let (ok, _) = run_steps(steps, Some(d), sink).await;
            let kept = std::mem::take(&mut *cap.kept.borrow_mut());
            let lines: Vec<(Kind, String)> = kept.lines.into();
            let (mut output, exit) = outcome(ok, &lines);
            let cut = kept.cut;
            if cut > 0 {
                output = format!("[{cut} earlier lines cut: only the last {} KiB are kept]\n{output}", KEEP_BYTES / 1024);
            }
            // `timeout_s` was up: what it printed so far.
            let stopped = untracked(|| out.over.try_get()) == Some(true);
            log::info!("MCP terminal command /{name} on {device}: {}", if stopped { "stopped at the call's timeout".to_string() } else { exit.map_or("no exit status".to_string(), |c| format!("exit {c}")) });
            let mut answer = json!({ "command": format!("/{name}"), "device": device, "ok": ok, "exit_code": exit, "output": output });
            if stopped {
                answer["stopped"] = Value::String("It ran past the call's `timeout_s`: it was stopped on the Device. `output` is what it printed until then.".into());
            }
            out.try_set(Some(Ok(answer)));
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
    fn the_output_kept_is_bounded() {
        let mut k = Kept::default();
        for i in 0..100 {
            k.keep(Kind::Out, format!("line {i:03}"), 50);
        }
        // "line 099" and its newline: 9 bytes a line, 5 lines fit in 50.
        assert_eq!(k.lines.len(), 5);
        assert_eq!(k.cut, 95);
        assert_eq!(k.lines.back().map(|(_, t)| t.as_str()), Some("line 099"));
        assert!(k.bytes <= 50);
        // A line longer than LINE_BYTES keeps its end; the newest line stays even past `max`.
        k.keep(Kind::Err, format!("{}end", "é".repeat(LINE_BYTES)), 50);
        let (_, last) = k.lines.back().unwrap();
        assert!(last.starts_with('…') && last.ends_with("end") && last.len() <= LINE_BYTES + '…'.len_utf8(), "{}", last.len());
        assert_eq!(k.lines.len(), 1);
        assert_eq!(tail_of("short".into(), 10), "short");
    }

    #[test]
    fn terminal_ids_name_their_command() {
        assert_eq!(name_of("terminal./restart"), Some("restart"));
        assert_eq!(name_of("terminal.toggle"), None);
        assert_eq!(name_of("terminal./"), None);
    }
}
