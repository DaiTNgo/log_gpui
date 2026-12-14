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

/// `{device}` and `{user}` of the Device a step runs on.
fn fill_device(step: &str, dev: Option<&Device>) -> String {
    match dev {
        Some(d) => step.replace("{device}", &d.name).replace("{user}", &d.user),
        None => step.to_string(),
    }
}

/// What `/name args` (or `!cmd`) runs on `dev`, step by step; `Err` says why not.
pub(crate) fn steps_on(w: Ws, line: &str, dev: Option<&Device>, depth: usize) -> Result<Vec<Step>, String> {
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
    let mut out = Vec::new();
    for step in &c.run {
        let s = fill_device(&fill(step, &c.args, args), dev);
        if s.starts_with('/') {
            out.extend(steps_on(w, &s, dev, depth + 1)?);
        } else {
            let cmd = s.strip_prefix('!').unwrap_or(&s).trim().to_string();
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
}
