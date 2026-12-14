//! How a Terminal Command runs: its steps expanded (`/name args` into
//! shell commands, `{1}` `{args}` `{device}` filled), then run in order on
//! the Device (`device::Remote::exec`), what they print said into a [`Sink`]:
//! the Terminal's console, or a Commands tab. A shell step no longer wanted
//! ([`Sink::live`] false: Stop, its tab closed, an MCP call's `timeout_s`
//! up) is ended on the Device, not only hidden: no thread or remote
//! process is left behind.

use crate::commands::model::BUILT;
use crate::device::{self, Device, ExecOut};
use crate::state::Ws;
use crate::terminal::Kind;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The most nested `/command` steps followed.
const DEPTH: usize = 4;

/// A step of a command: a built-in, or a shell command on the Device.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
    Built(String, String),
    Shell(String),
    Note(String),
}

/// The names of what a command takes: `<service> [note]` -> `service`, `note`.
pub fn arg_names(spec: &str) -> Vec<String> {
    spec.split_whitespace().map(|w| w.trim_matches(|c| c == '<' || c == '>' || c == '[' || c == ']').to_string()).filter(|w| !w.is_empty()).collect()
}

/// The words after a command's name put into a step: `{args}` all of them,
/// `{1}` … `{9}` one each, and `{service}` the word typed for `<service>`.
fn fill(step: &str, spec: &str, args: &str) -> String {
    let words: Vec<&str> = args.split_whitespace().collect();
    let mut s = step.replace("{args}", args);
    for (i, n) in arg_names(spec).iter().enumerate() {
        s = s.replace(&format!("{{{n}}}"), words.get(i).copied().unwrap_or(""));
    }
    for i in 1..=9 {
        s = s.replace(&format!("{{{i}}}"), words.get(i - 1).copied().unwrap_or(""));
    }
    s
}

/// Whether a command takes a value it cannot run without: a `<name>` in its
/// `args` (`[name]` is one it may be given).
pub fn needs_value(spec: &str) -> bool {
    spec.split_whitespace().any(|w| w.starts_with('<'))
}

/// Why `/name args` cannot run: the first `<value>` of `spec` that `args`
/// gives no word for (the words go to the values in order, as [`fill`] puts
/// them). `None`: every value it needs is there.
pub fn missing_value(name: &str, spec: &str, args: &str) -> Option<String> {
    let given = args.split_whitespace().count();
    let named = spec.split_whitespace().filter(|w| !w.trim_matches(|c| c == '<' || c == '>' || c == '[' || c == ']').is_empty());
    let (_, need) = named.enumerate().find(|(i, w)| w.starts_with('<') && *i >= given)?;
    Some(format!("/{name} needs {need}: /{name} {} · nothing ran", spec.trim()))
}

/// Words that go before the command a shell runs (`if`, `!`, `sudo -n` …):
/// the command is the word after them.
const LEAD: [&str; 16] = ["!", "{", "if", "then", "do", "else", "elif", "while", "until", "time", "exec", "command", "env", "sudo", "nohup", "nice"];

/// Whether a step as written lets the words typed after a command's name
/// pick what the shell runs: one of `{args}`, `{1}` … `{9}` or a value of
/// `spec` stands where the command is (at the step's start, or after `;`
/// `&&` `||` `|` `(` or a backquote, past `NAME=value`s and `sudo`-like
/// words), or where a variable's name is (`{1}=x`), or `{args}` (many
/// words) stands in one of the `NAME=value`s or words before the command.
/// A `/` step is looked at in the same way: its command's name is its first word.
pub(crate) fn value_at_head(step: &str, spec: &str) -> bool {
    let mut holes: Vec<String> = arg_names(spec).iter().map(|n| format!("{{{n}}}")).collect();
    holes.extend((1..=9).map(|i| format!("{{{i}}}")));
    holes.push("{args}".to_string());
    let filled = |word: &str| holes.iter().any(|h| word.contains(h.as_str()));
    let step = step.trim_start();
    let step = step.strip_prefix('!').or_else(|| step.strip_prefix('/')).unwrap_or(step);
    step.split(|c: char| ";&|()`\n".contains(c)).any(|part| {
        let mut lead = false;
        for word in part.split_whitespace() {
            let assigns = word.split_once('=').is_some_and(|(n, _)| !n.is_empty() && !n.starts_with(|c: char| c.is_ascii_digit()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
            if assigns || LEAD.contains(&word) || (lead && word.starts_with('-')) {
                if word.contains("{args}") {
                    return true;
                }
                lead |= LEAD.contains(&word);
                continue;
            }
            return filled(word);
        }
        false
    })
}

/// `{device}` and `{user}` of the Device a step runs on, then each of its
/// Device Variables (`{log_dir}`).
fn fill_device(step: &str, dev: Option<&Device>) -> String {
    let Some(d) = dev else { return step.to_string() };
    let mut s = step.replace("{device}", &d.name).replace("{user}", &d.user);
    for (n, v) in &d.variables {
        s = s.replace(&format!("{{{n}}}"), v);
    }
    s
}

/// What a command takes (`<service> <log_dir>`) when it runs on `dev`:
/// without the names that Device fills itself ([`Device::fills`]: its
/// Device Variables, `{device}`, `{user}`). The rule: a `{name}` of a
/// script is asked unless it is a Device Variable of the Device it runs
/// on; there the Device's value is used and nothing typed takes its place.
/// The words typed go, in order, to the names left.
pub fn spec_on(spec: &str, dev: Option<&Device>) -> String {
    let Some(d) = dev else { return spec.to_string() };
    spec.split_whitespace().filter(|w| arg_names(w).first().is_none_or(|n| !d.fills(n))).collect::<Vec<_>>().join(" ")
}

/// What `/name args` (or `!cmd`) runs on `dev`, step by step; `Err` says why not.
pub(crate) fn steps_on(w: Ws, line: &str, dev: Option<&Device>, depth: usize) -> Result<Vec<Step>, String> {
    expand(w, line, dev, depth, false)
}

/// [`steps_on`] for words an agent passes (over MCP): a command whose step
/// puts a word typed after its name where the shell takes the command it
/// runs (or a variable's name) is refused, so an agent's word can only be an
/// argument (ticket commands-review 08).
pub(crate) fn agent_steps_on(w: Ws, line: &str, dev: Option<&Device>) -> Result<Vec<Step>, String> {
    expand(w, line, dev, 0, true)
}

/// An agent's word cannot run there: why.
fn at_head(name: &str, step: &str) -> String {
    format!("/{name} cannot run for an agent: its step \"{}\" puts a value where the command it runs is, and an agent's word may only be an argument (the user can run it in the Terminal)", step.trim())
}

fn expand(w: Ws, line: &str, dev: Option<&Device>, depth: usize, agent: bool) -> Result<Vec<Step>, String> {
    if let Some(cmd) = line.strip_prefix('!') {
        let cmd = cmd.trim();
        return if cmd.is_empty() { Err("Type a shell command after !".into()) } else { Ok(vec![Step::Shell(cmd.to_string())]) };
    }
    let Some(rest) = line.strip_prefix('/') else {
        return Err("Type / for a command, or ! to run a shell command".into());
    };
    let (name, args) = rest.split_once(' ').map_or((rest, ""), |(n, a)| (n, a.trim()));
    if name == "launch" {
        if args.is_empty() {
            return Err("Which screen? /launch <screen>".into());
        }
        let Some(tpl) = w.term.loaded.with(|l| l.launch.clone()) else {
            return Err("No launch command: add launch = \"…{screen}…\" to .logviewer/commands.toml".into());
        };
        if agent && value_at_head(&tpl, "<screen>") {
            return Err(at_head("launch", &tpl));
        }
        return Ok(vec![Step::Shell(fill_device(&tpl.replace("{screen}", args), dev)), Step::Note(format!("▸ Opened {args} on the test device"))]);
    }
    if BUILT.iter().any(|b| b.0 == name) {
        return Ok(vec![Step::Built(name.to_string(), args.to_string())]);
    }
    let Some(c) = w.term.loaded.with(|l| l.cmds.iter().find(|c| c.name == name).cloned()) else {
        return Err(format!("No command /{name} · /help lists them"));
    };
    if depth >= DEPTH {
        return Err(format!("/{name} runs commands too deep"));
    }
    // A Set chosen for some Devices runs only there.
    if let Some(set) = w.term.loaded.with(|l| l.set_of(&c.from).cloned()) {
        if !set.runs_on(dev) {
            return Err(format!("{} runs only on {}: not on {}", set.label(), set.scope(), dev.map_or("this Device".to_string(), |d| d.name.clone())));
        }
    }
    // A command runs only on the Connection Types it names (commands-review 03).
    if let Some(d) = dev.filter(|d| !c.runs_on_kind(d.kind)) {
        return Err(c.nowhere_error().unwrap_or_else(|| format!("/{name} runs only on {} Devices: {} is {}", c.types_text(), d.name, d.kind.label())));
    }
    // What the Device fills itself (its Device Variables) is not asked.
    let spec = spec_on(&c.args, dev);
    if let Some(why) = missing_value(name, &spec, args) {
        return Err(why);
    }
    let mut out = Vec::new();
    for step in &c.run {
        // What a step is, a nested `/command` or a shell command, is read
        // from it as written: a value put in cannot make it another.
        let raw = step.trim_start();
        if agent && value_at_head(raw, &spec) {
            return Err(at_head(name, step));
        }
        // The Device's own values go in first; what is typed fills what is left.
        let s = fill(&fill_device(raw, dev), &spec, args);
        if raw.starts_with('/') {
            out.extend(expand(w, &s, dev, depth + 1, agent)?);
        } else {
            let cmd = (if raw.starts_with('!') { s.strip_prefix('!').unwrap_or(&s) } else { s.as_str() }).trim().to_string();
            out.push(Step::Note(format!("runs {cmd}")));
            out.push(Step::Shell(cmd));
        }
    }
    Ok(out)
}

/// Where the steps of a command say what they do and print: the Terminal's
/// console, or the result view of a Commands tab.
pub(crate) trait Sink {
    fn say(&self, kind: Kind, text: String);
    /// A built-in step (`/bookmark`, `/clear`, `/help`).
    fn built(&self, name: &str, args: &str);
    /// Still wanted: after a Stop, what comes is dropped and no step follows.
    fn live(&self) -> bool {
        true
    }
}

/// Runs `steps` in order on `dev`, saying each into `sink`; a step that
/// fails stops the rest. Whether all ended well, and the Device a shell
/// step ran on.
pub(crate) async fn run_steps(steps: Vec<Step>, dev: Option<Device>, sink: Rc<dyn Sink>) -> (bool, Option<String>) {
    let mut on: Option<String> = None;
    for step in steps {
        if !sink.live() {
            return (false, on);
        }
        match step {
            Step::Note(n) => sink.say(Kind::Note, n),
            Step::Built(name, args) => sink.built(&name, &args),
            Step::Shell(cmd) => {
                let Some(d) = dev.clone() else {
                    sink.say(Kind::Err, "No Device to run on: follow files on a Device first".into());
                    return (false, on);
                };
                on = Some(d.name.clone());
                if !shell(sink.clone(), d, cmd).await {
                    return (false, on);
                }
            }
        }
    }
    (true, on)
}

/// How often a running shell step looks whether it is still wanted
/// ([`Sink::live`]) while the command prints nothing.
const TICK: Duration = Duration::from_millis(200);

/// Turns `stop` on when dropped: however [`shell`] ends (the command ended,
/// a Stop, its task dropped), the command does not run on without it.
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Runs `cmd` on `d`, its output streamed into `sink`. `true` when it ended
/// well. Once `sink` is no longer [`Sink::live`] (a Stop, its tab closed, an
/// MCP call over) the command is ended on the Device and its thread ends.
async fn shell(sink: Rc<dyn Sink>, d: Device, cmd: String) -> bool {
    enum Ev {
        Out(ExecOut),
        End(Result<Option<u32>, String>),
        /// Nothing came for a [`TICK`]: a chance to see a Stop.
        Tick,
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Ev>();
    let device = d.name.clone();
    let t = std::time::Instant::now();
    let stop = Arc::new(AtomicBool::new(false));
    let _stop = StopOnDrop(stop.clone());
    std::thread::spawn(move || {
        let r = device::remote();
        let tx2 = tx.clone();
        let end = r.exec(&d, &cmd, &stop, &mut |o| {
            let _ = tx2.send(Ev::Out(o));
        });
        let _ = tx.send(Ev::End(end));
    });
    // Output comes in pieces: a line shows once it ends (or the command does).
    let mut part = [String::new(), String::new()];
    // A color a line leaves on goes on to the next lines of the same stream.
    let mut carry = [crate::ansi::Carry::default(), crate::ansi::Carry::default()];
    let flush = |part: &mut String, carry: &mut crate::ansi::Carry, kind: Kind, all: bool| {
        while let Some(i) = part.find('\n') {
            let l: String = part.drain(..=i).collect();
            sink.say(kind, carry.carry(l.trim_end_matches(['\n', '\r'])));
        }
        if all && !part.is_empty() {
            sink.say(kind, carry.carry(&std::mem::take(part)));
        }
    };
    loop {
        // A Stop is seen while the command prints nothing too.
        let ev = tokio::select! {
            biased;
            ev = rx.recv() => ev,
            _ = nsh_core::prelude::timer(TICK) => Some(Ev::Tick),
        };
        let Some(ev) = ev else { break };
        if !sink.live() {
            // `_stop` drops here: the command is ended on the Device.
            log::info!("shell step on {device}: stopped after {:.2?}", t.elapsed());
            return false;
        }
        match ev {
            Ev::Tick => {}
            Ev::Out(ExecOut::Stdout(b)) => {
                part[0].push_str(&String::from_utf8_lossy(&b));
                flush(&mut part[0], &mut carry[0], Kind::Out, false);
            }
            Ev::Out(ExecOut::Stderr(b)) => {
                part[1].push_str(&String::from_utf8_lossy(&b));
                flush(&mut part[1], &mut carry[1], Kind::Err, false);
            }
            Ev::End(end) => {
                flush(&mut part[0], &mut carry[0], Kind::Out, true);
                flush(&mut part[1], &mut carry[1], Kind::Err, true);
                // The command's text is not logged: it may hold a secret.
                match &end {
                    Ok(Some(code)) => log::info!("shell step on {device}: exit {code} in {:.2?}", t.elapsed()),
                    Ok(None) => log::warn!("run shell step failed: ended without an exit status (Device {device}) after {:.2?}", t.elapsed()),
                    Err(e) => log::warn!("run shell step failed: could not run (Device {device}): {e}"),
                }
                return match end {
                    Ok(Some(0)) => true,
                    Ok(Some(code)) => {
                        sink.say(Kind::Err, format!("exit {code}"));
                        false
                    }
                    Ok(None) => {
                        sink.say(Kind::Err, "ended without an exit status".into());
                        false
                    }
                    Err(e) => {
                        sink.say(Kind::Err, e);
                        false
                    }
                };
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_args() {
        assert_eq!(fill("curl -d order={1} {2}", "", "8816 eu"), "curl -d order=8816 eu");
        assert_eq!(fill("say {args}", "", "a b"), "say a b");
        assert_eq!(fill("systemctl restart {service} {n}", "<service> [n]", "api 5"), "systemctl restart api 5");
    }

    #[test]
    fn a_needed_value_left_out_is_named() {
        assert!(needs_value("<service>"));
        assert!(needs_value("[note] <order>"));
        assert!(!needs_value("[n]"));
        assert!(!needs_value(""));
        assert_eq!(missing_value("logs", "<service>", ""), Some("/logs needs <service>: /logs <service> · nothing ran".to_string()));
        assert_eq!(missing_value("logs", "<service>", "api"), None);
        assert_eq!(missing_value("tail", "<service> [n]", "api"), None);
        assert_eq!(missing_value("tail", "[n]", ""), None);
        assert_eq!(missing_value("", "", ""), None);
        // The words go to the values in order: one word is `[note]`'s.
        assert!(missing_value("ship", "[note] <order>", "rush").is_some_and(|m| m.starts_with("/ship needs <order>")));
        assert_eq!(missing_value("ship", "[note] <order>", "rush 8816"), None);
    }

    #[test]
    fn a_value_where_the_command_is_is_found() {
        // Where the command is: at the start, after a separator, past NAME=value and sudo.
        for head in ["{1}", "{args}", "{cmd} --status", "!{1} x", "/{1}", "cd /x && {1}", "ls | {2}", "a; {args}", "FOO=1 {1}", "sudo {1}", "sudo -n {service}", "$({1})", "if {1}; then x; fi"] {
            assert!(value_at_head(head, "<cmd> <service>"), "{head}");
        }
        // Where a variable's name is, or many words before the command.
        for head in ["{1}=x ls", "LD_{1}=x ls", "FOO={args} ls", "{1}"] {
            assert!(value_at_head(head, ""), "{head}");
        }
        // Only arguments.
        for arg in ["systemctl restart {service}", "echo {args}", "/other {1}", "!grep {1} /var/log/x", "curl -d order={1} {2}", "FOO={1} ls", "ls {device}", "{device} {1}", "sudo systemctl restart {service}", "cd {1}", "x | grep {1}"] {
            assert!(!value_at_head(arg, "<service>"), "{arg}");
        }
        // `{name}` is a value only when the command takes it.
        assert!(!value_at_head("{other} x", "<service>"));
        assert!(value_at_head("{other} x", "<other>"));
    }

    fn prod() -> Device {
        let mut d = Device::new("prod-2", device::Kind::Ssh);
        d.user = "deploy".into();
        d.variables = vec![("log_dir".into(), "/srv/api/logs".into()), ("unit".into(), "api.service".into())];
        d
    }

    #[test]
    fn fills_device_variables() {
        let d = prod();
        assert_eq!(fill_device("tail {log_dir}/app.log on {device} as {user}", Some(&d)), "tail /srv/api/logs/app.log on prod-2 as deploy");
        assert_eq!(fill_device("systemctl status {unit} {other}", Some(&d)), "systemctl status api.service {other}");
        assert_eq!(fill_device("tail {log_dir}", None), "tail {log_dir}");
    }

    #[test]
    fn device_variables_are_not_asked() {
        let d = prod();
        // `<log_dir>` comes first in the spec, yet the words typed go to `<service>` and `[n]`.
        let spec = spec_on("<log_dir> <service> [n]", Some(&d));
        assert_eq!(spec, "<service> [n]");
        assert_eq!(fill(&fill_device("grep {service} {log_dir}/*.log | tail -{n}", Some(&d)), &spec, "api 5"), "grep api /srv/api/logs/*.log | tail -5");
        // Only what is left is needed: one word is enough here.
        assert_eq!(missing_value("tail", &spec, "api"), None);
        assert!(!needs_value(&spec_on("<log_dir>", Some(&d))));
        // Only the Device's own names go: another Device asks for them.
        assert_eq!(spec_on("<log_dir> <service>", Some(&Device::new("lab", device::Kind::Ssh))), "<log_dir> <service>");
        assert_eq!(spec_on("<log_dir> <user>", None), "<log_dir> <user>");
        assert_eq!(spec_on("<user> <service>", Some(&d)), "<service>");
        // A Device Variable is the user's value, not a word an agent passes.
        assert!(!value_at_head("{log_dir}/run.sh", &spec_on("<log_dir>", Some(&d))));
    }

    #[test]
    fn a_typed_value_does_not_take_a_variables_place() {
        let d = prod();
        let spec = spec_on("<log_dir>", Some(&d));
        assert_eq!(fill(&fill_device("ls {log_dir}", Some(&d)), &spec, "/tmp"), "ls /srv/api/logs");
    }
}
