//! How a Terminal Command runs: its steps expanded (`/name args` into
//! shell commands, `{1}` `{args}` `{device}` filled), then run in order on
//! the Device (`device::Remote::exec`), what they print said into a [`Sink`]:
//! the Terminal's console, or a Commands tab. A shell step no longer wanted
//! ([`Sink::live`] false: Stop, its tab closed, an MCP call's `timeout_s`
//! up) is ended on the Device, not only hidden: no thread or remote
//! process is left behind.

use crate::commands::model::{BUILT, CmdSet, TermCmd};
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
    /// A `!` line typed in the Terminal: run in its own shell on the Device
    /// (`term_shell`) where the [`Sink`] has one, else as [`Step::Shell`].
    Typed(String),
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

/// Why `/name args` cannot run on `dev`: more words typed than the values
/// left there (`full` is the command's whole spec, [`spec_on`] takes out what
/// `dev` fills), so a word would land in no value, or in one the user did not
/// mean. A command whose steps take `{args}` (every word), or `{1}` … `{9}`
/// as far as the words go, takes them. The message names what the Device
/// fills and what to type: "prod-2 fills <service>: type /tail <lines>".
/// `None`: every word has a value to go to.
pub fn extra_words(name: &str, full: &str, dev: Option<&Device>, args: &str, run: &[String]) -> Option<String> {
    let spec = spec_on(full, dev);
    let given = args.split_whitespace().count();
    let room = arg_names(&spec).len().max((1..=9).rev().find(|i| run.iter().any(|s| s.contains(&format!("{{{i}}}")))).unwrap_or(0));
    if given <= room || run.iter().any(|s| s.contains("{args}")) {
        return None;
    }
    let typed = if spec.trim().is_empty() { format!("/{name}") } else { format!("/{name} {}", spec.trim()) };
    let filled: Vec<&str> = full.split_whitespace().filter(|w| arg_names(w).first().is_some_and(|n| dev.is_some_and(|d| d.fills(n)))).collect();
    Some(match dev.filter(|_| !filled.is_empty()) {
        Some(d) => format!("{} fills {}: type {typed} · nothing ran", d.name, filled.join(" ")),
        None if spec.trim().is_empty() => format!("/{name} takes no value: type {typed} · nothing ran"),
        None => format!("/{name} takes only {}: type {typed} · nothing ran", spec.trim()),
    })
}

/// The values of `spec` some of `devs` fill themselves ([`Device::fills`]:
/// a Device Variable of that name), each as `spec` writes it (`<service>`)
/// with the names of the Devices that fill it; a value none fills is left out.
/// Where no Device is known yet (the Commands dock, the form) this says which
/// values are not asked on which Devices.
pub fn filled_by(spec: &str, devs: &[Device]) -> Vec<(String, Vec<String>)> {
    spec.split_whitespace()
        .filter_map(|w| {
            let n = arg_names(w).into_iter().next()?;
            let by: Vec<String> = devs.iter().filter(|d| d.fills(&n)).map(|d| d.name.clone()).collect();
            (!by.is_empty()).then(|| (w.to_string(), by))
        })
        .collect()
}

/// Why `c`, of Command Set `set`, does not run on `dev`: its Set runs only on
/// other Devices, or it only on other Connection Types. `None`: it runs there.
/// The one rule wherever it is run or listed (the Terminal's `/` list, its
/// pins and `/help` show such a command greyed, with this as the reason).
pub(crate) fn not_on(set: Option<&CmdSet>, c: &TermCmd, dev: Option<&Device>) -> Option<String> {
    if let Some(set) = set.filter(|s| !s.runs_on(dev)) {
        return Some(format!("{} runs only on {}: not on {}", set.label(), set.scope(), dev.map_or("this Device".to_string(), |d| d.name.clone())));
    }
    // A command runs only on the Connection Types it names (commands-review 03).
    let d = dev.filter(|d| !c.runs_on_kind(d.kind))?;
    Some(c.nowhere_error().unwrap_or_else(|| format!("/{} runs only on {} Devices: {} is {}", c.name, c.types_text(), d.name, d.kind.label())))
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

/// Shell words a command stands after (`if`, `!`, `time` …): the command is
/// the word after them.
const KEYWORDS: [&str; 11] = ["!", "{", "if", "then", "do", "else", "elif", "while", "until", "time", "command"];

/// Whether `word` sets a variable before the command (`NAME=value`).
fn assigns(word: &str) -> bool {
    word.split_once('=').is_some_and(|(n, _)| !n.is_empty() && !n.starts_with(|c: char| c.is_ascii_digit()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

/// The words of a step as a shell roughly splits them, in parts: a part
/// ends at `;` `&` `|` `(` `)` a backquote or a line's end, a word at a
/// space; quoted text (`'…'`, `"…"`) stays in its word, quotes and all.
fn shell_parts(step: &str) -> Vec<Vec<String>> {
    let mut parts: Vec<Vec<String>> = Vec::new();
    let mut part: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    for c in step.chars() {
        if let Some(q) = quote {
            word.push(c);
            if c == q {
                quote = None;
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
            word.push(c);
        } else if ";&|()`\n".contains(c) || c.is_whitespace() {
            if !word.is_empty() {
                part.push(std::mem::take(&mut word));
            }
            if (!c.is_whitespace() || c == '\n') && !part.is_empty() {
                parts.push(std::mem::take(&mut part));
            }
        } else {
            word.push(c);
        }
    }
    if !word.is_empty() {
        part.push(word);
    }
    if !part.is_empty() {
        parts.push(part);
    }
    parts
}

/// Whether option `opt` of `runner` takes the next word as its value
/// (`sudo -u root`, `ssh -p 2222`), so that word is not the command.
fn takes_value(runner: &str, opt: &str) -> bool {
    let with: &[&str] = match runner {
        "sudo" => &["-u", "-g", "-C", "-D", "-h", "-p", "-r", "-t", "-T", "-U"],
        "xargs" => &["-a", "-d", "-E", "-I", "-L", "-n", "-P", "-s"],
        "env" => &["-u", "-C", "-S"],
        "exec" => &["-a"],
        "watch" => &["-n"],
        "ssh" => &["-B", "-b", "-c", "-D", "-E", "-e", "-F", "-I", "-i", "-J", "-L", "-l", "-m", "-O", "-o", "-p", "-Q", "-R", "-S", "-W", "-w"],
        "sh" | "bash" | "zsh" | "dash" | "ksh" => &["-o"],
        _ => &[],
    };
    with.contains(&opt)
}

/// Past the options of `runner` from word `j` (and the value of those that
/// take one, and `--`): where its next word is.
fn past_options(words: &[String], mut j: usize, runner: &str) -> usize {
    while let Some(w) = words.get(j) {
        if w == "--" {
            return j + 1;
        }
        if !w.starts_with('-') || w.len() < 2 {
            break;
        }
        j += if takes_value(runner, w) { 2 } else { 1 };
    }
    j
}

/// In one part of a step (its words): the value (`hole_in` names it) a
/// shell runs as a command, and what it goes after (`sh -c`, `sudo`,
/// `ssh prod-2` …). Only there: a value as an argument, or passed to
/// `sh -c '…'` as `$1`, is not one.
fn runs_value(words: &[String], hole_in: &dyn Fn(&str) -> Option<String>) -> Option<(String, String)> {
    let mut i = 0;
    loop {
        while words.get(i).is_some_and(|w| assigns(w) || KEYWORDS.contains(&w.as_str())) {
            i += 1;
        }
        let cmd = words.get(i)?.as_str();
        let base = cmd.rsplit('/').next().unwrap_or(cmd);
        match base {
            // `sh -c '…'`: the word after the options is shell code.
            "sh" | "bash" | "zsh" | "dash" | "ksh" => {
                let j = past_options(words, i + 1, base);
                let c = words[i + 1..j.min(words.len())].iter().any(|w| w.starts_with('-') && !w.starts_with("--") && w[1..].contains('c'));
                if !c {
                    return None;
                }
                let hole = hole_in(words.get(j)?.as_str())?;
                return Some((hole, format!("{base} -c")));
            }
            // Every word after `eval` is shell code.
            "eval" => {
                let hole = words[i + 1..].iter().find_map(|w| hole_in(w.as_str()))?;
                return Some((hole, "eval".to_string()));
            }
            // The word after these (past options and `NAME=value`s) is a command they run.
            "sudo" | "xargs" | "env" | "exec" | "nohup" | "watch" | "ssh" => {
                let mut j = past_options(words, i + 1, base);
                let mut runner = base.to_string();
                if base == "ssh" {
                    runner = format!("ssh {}", words.get(j)?);
                    j = past_options(words, j + 1, base);
                }
                while words.get(j).is_some_and(|w| assigns(w)) {
                    j += 1;
                }
                if let Some(hole) = hole_in(words.get(j)?.as_str()) {
                    return Some((hole, runner));
                }
                // The command it runs may run one too (`sudo sh -c '{1}'`).
                i = j;
            }
            _ => return None,
        }
    }
}

/// What the Terminal Command form says under a step that puts a value
/// (`{1}`, `{args}`, a `{name}` of `spec`) where a shell runs it as a
/// command: after `sh -c`, `bash -c`, `zsh -c`, `eval`, `sudo`, `xargs`,
/// `env`, `exec`, `nohup`, `watch`, or as the command of `ssh <host>`
/// ("{1} goes after `sh -c`: a value typed there runs as a command").
/// Only a warning to the author: nothing is refused (commands-review 17).
/// `None`: no value is there. A `/` step is another command's: its words
/// are that command's values.
pub fn shell_runs_value(step: &str, spec: &str) -> Option<String> {
    let mut holes: Vec<String> = arg_names(spec).iter().map(|n| format!("{{{n}}}")).collect();
    holes.extend((1..=9).map(|i| format!("{{{i}}}")));
    holes.push("{args}".to_string());
    let hole_in = |word: &str| holes.iter().find(|h| word.contains(h.as_str())).cloned();
    let step = step.trim_start();
    if step.starts_with('/') {
        return None;
    }
    let step = step.strip_prefix('!').unwrap_or(step);
    let (hole, runner) = shell_parts(step).iter().find_map(|words| runs_value(words, &hole_in))?;
    Some(format!("{hole} goes after `{runner}`: a value typed there runs as a command"))
}

/// `{device}` and `{user}` of the Device a step runs on, then each of its
/// Device Variables (`{log_dir}`).
fn fill_device(step: &str, dev: Option<&Device>) -> String {
    let Some(d) = dev else { return step.to_string() };
    let mut s = step.replace("{device}", &d.name).replace("{user}", &d.user);
    for (n, v) in &d.variables {
        if n == crate::device::APP_VAR {
            // `{package}` is one app: the first of the several a Device may
            // hold; with none it stays, and the step says it has no package.
            if let Some(first) = d.first_app() {
                s = s.replace(&format!("{{{n}}}"), &first);
            }
            continue;
        }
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
        return if cmd.is_empty() { Err("Type a shell command after !".into()) } else { Ok(vec![Step::Typed(cmd.to_string())]) };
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
    // A Set chosen for some Devices runs only there; a command only on the
    // Connection Types it names.
    let set = w.term.loaded.with(|l| l.set_of(&c.from).cloned());
    if let Some(why) = not_on(set.as_ref(), &c, dev) {
        return Err(why);
    }
    // What the Device fills itself (its Device Variables) is not asked, and
    // a word typed does not take its place (commands-review 11).
    let spec = spec_on(&c.args, dev);
    if let Some(why) = missing_value(name, &spec, args).or_else(|| extra_words(name, &c.args, dev, args, &c.run)) {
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
        // The Android commands take the app from the Device (its Logcat's app).
        if let Some(d) = dev.filter(|_| s.contains("{package}")) {
            return Err(super::android::no_package(&d.name));
        }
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
    /// The Log Space whose Terminal's own shell runs a `!` line
    /// ([`Step::Typed`]); `None`: it runs on its own.
    fn shell_space(&self) -> Option<u64> {
        None
    }
    /// That shell on `device` ended a command in `dir`, its home `home`.
    fn cwd(&self, device: &str, dir: &str, home: &str) {
        let _ = (device, dir, home);
    }
    /// A command runs in that shell now, the program it starts named
    /// `what`, and a line typed goes to it as its input; `None`: no more.
    fn feeding(&self, what: Option<&str>) {
        let _ = what;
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
            Step::Shell(cmd) | Step::Typed(cmd) if dev.is_none() => {
                let _ = cmd;
                sink.say(Kind::Err, "No Device to run on: follow files on a Device first".into());
                return (false, on);
            }
            Step::Shell(cmd) => {
                let d = dev.clone().expect("a Device");
                on = Some(d.name.clone());
                if !shell(sink.clone(), d, cmd).await {
                    return (false, on);
                }
            }
            Step::Typed(cmd) => {
                let d = dev.clone().expect("a Device");
                on = Some(d.name.clone());
                let ok = match sink.shell_space() {
                    Some(space) => crate::term_shell::run(sink.clone(), space, d, cmd).await,
                    None => shell(sink.clone(), d, cmd).await,
                };
                if !ok {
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
pub(crate) async fn shell(sink: Rc<dyn Sink>, d: Device, cmd: String) -> bool {
    enum Ev {
        Out(ExecOut),
        End(Result<Option<u32>, String>),
        /// Nothing came for a [`TICK`]: a chance to see a Stop.
        Tick,
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Ev>();
    let device = d.name.clone();
    // An Android device older than shell protocol v2 gives no exit status: a step ends as done.
    let no_status = d.kind == crate::device::Kind::Adb && device::remote().adb_info(&d).is_some_and(|i| !i.v2);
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
                    Ok(None) if no_status => {
                        if said_no_status(&device) {
                            sink.say(Kind::Out, format!("{device} gives no exit status: each step is taken as done"));
                        }
                        true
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

/// True the first time `device` is named here: its "gives no exit status" is said once.
fn said_no_status(device: &str) -> bool {
    static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap();
    if said.iter().any(|d| d == device) {
        return false;
    }
    said.push(device.to_string());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_exit_status_is_said_once_per_device() {
        assert!(said_no_status("old-phone-a"));
        assert!(!said_no_status("old-phone-a"));
        assert!(said_no_status("old-phone-b"));
    }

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

    #[test]
    fn a_value_a_shell_runs_as_a_command_is_warned() {
        let warn = |step: &str| shell_runs_value(step, "<service>");
        assert_eq!(warn("sh -c {1}").as_deref(), Some("{1} goes after `sh -c`: a value typed there runs as a command"));
        assert_eq!(warn("bash -lc 'systemctl restart {service}'").as_deref(), Some("{service} goes after `bash -c`: a value typed there runs as a command"));
        for (step, runner) in [
            ("zsh -c \"{args}\"", "zsh -c"),
            // A shell by its path is written with `!` (a step starting `/` is a nested command).
            ("!/bin/sh -c {1}", "sh -c"),
            ("bash -o pipefail -c '{1} | head'", "bash -c"),
            ("eval {1}", "eval"),
            ("eval echo {service}", "eval"),
            ("sudo {1}", "sudo"),
            ("sudo -u root {1}", "sudo"),
            ("ls | xargs {1}", "xargs"),
            ("env FOO=1 {1}", "env"),
            ("exec {service}", "exec"),
            ("nohup {1} &", "nohup"),
            ("watch -n 5 {1}", "watch"),
            ("ssh prod-2 {1}", "ssh prod-2"),
            ("ssh -p 2222 prod-2 {1} --now", "ssh prod-2"),
            ("sudo sh -c '{1}'", "sh -c"),
            ("cd /tmp && bash -c \"x; {1}\"", "bash -c"),
            ("!sh -c {1}", "sh -c"),
            ("if true; then sudo {1}; fi", "sudo"),
        ] {
            let w = warn(step).unwrap_or_else(|| panic!("no warning: {step}"));
            assert!(w.contains(&format!("after `{runner}`")), "{step}: {w}");
        }
        // A value as an argument, or passed to the shell as `$1`: nothing said.
        for step in [
            "systemctl restart {service}",
            "sudo systemctl restart {service}",
            "sh -c 'echo $1' _ {1}",
            "sh -c uptime {1}",
            "sh {1}",
            "sudo -u {1} ls",
            "ssh {1} uptime",
            "env FOO={1} ls",
            "watch -n {1} uptime",
            "echo sh -c {1}",
            "xargs -I {} sh -c 'echo {}'",
            "sh -c 'echo {other}'",
            "/restart {1}",
            "{1}",
            "",
        ] {
            assert_eq!(warn(step), None, "{step}");
        }
    }

    #[test]
    fn a_step_splits_as_a_shell_reads_it() {
        let parts = shell_parts("a 'b; c' && d \"e f\"|g");
        assert_eq!(parts, vec![vec!["a".to_string(), "'b; c'".to_string()], vec!["d".to_string(), "\"e f\"".to_string()], vec!["g".to_string()]]);
        assert!(shell_parts("  ").is_empty());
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
    fn package_is_the_first_of_several_apps() {
        let mut d = Device::new("pixel-7", device::Kind::Adb);
        d.set_app("com.a, com.b");
        assert_eq!(fill_device("am force-stop {package}", Some(&d)), "am force-stop com.a");
        d.set_app("com.only");
        assert_eq!(fill_device("am force-stop {package}", Some(&d)), "am force-stop com.only");
        // None: it stays, and the step says the Device has no package.
        d.set_app("");
        assert_eq!(fill_device("am force-stop {package}", Some(&d)), "am force-stop {package}");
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

    #[test]
    fn a_word_more_than_the_values_left_is_refused() {
        let d = prod();
        let full = "<log_dir> <service> <lines>";
        let run = vec!["grep {service} {log_dir}/app.log | tail -{lines}".to_string()];
        // prod-2 fills <log_dir>: the two words typed go to <service> and <lines>.
        assert_eq!(extra_words("tail", full, Some(&d), "api 50", &run), None);
        assert_eq!(extra_words("tail", full, Some(&d), "api", &run), None);
        // A word more (typed as the full spec reads): refused, naming what prod-2 fills.
        assert_eq!(extra_words("tail", full, Some(&d), "/tmp api 50", &run), Some("prod-2 fills <log_dir>: type /tail <service> <lines> · nothing ran".to_string()));
        // On a Device without the variable the same words are its values.
        assert_eq!(extra_words("tail", full, Some(&Device::new("lab", device::Kind::Ssh)), "/tmp api 50", &run), None);
        // Everything filled by the Device: nothing to type.
        assert_eq!(extra_words("ls", "<log_dir>", Some(&d), "/tmp", &["ls {log_dir}".to_string()]), Some("prod-2 fills <log_dir>: type /ls · nothing ran".to_string()));
        // `{args}` takes every word; `{1}` … `{9}` as far as they go.
        assert_eq!(extra_words("say", "", Some(&d), "a b c", &["echo {args}".to_string()]), None);
        assert_eq!(extra_words("ship", "<order>", None, "8816 eu", &["curl -d order={1} {2}".to_string()]), None);
        assert!(extra_words("ship", "<order>", None, "8816 eu x", &["curl -d order={1} {2}".to_string()]).is_some());
        // No Device fills a value: what the command takes.
        assert_eq!(extra_words("logs", "<service>", None, "api web", &["echo {service}".to_string()]), Some("/logs takes only <service>: type /logs <service> · nothing ran".to_string()));
        assert_eq!(extra_words("disk", "", Some(&d), "x", &["df -h".to_string()]), Some("/disk takes no value: type /disk · nothing ran".to_string()));
        assert_eq!(extra_words("disk", "", Some(&d), "", &["df -h".to_string()]), None);
        // Optional values take a word each too.
        assert_eq!(extra_words("tail", "<service> [n]", Some(&d), "api 5", &["tail -{n} {service}".to_string()]), None);
    }

    #[test]
    fn the_values_saved_devices_fill_are_named() {
        let mut p1 = prod();
        p1.name = "prod-1".into();
        let devs = vec![p1, Device::new("lab", device::Kind::Ssh), prod()];
        assert_eq!(filled_by("<log_dir> <service> [n]", &devs), vec![("<log_dir>".to_string(), vec!["prod-1".to_string(), "prod-2".to_string()])]);
        assert!(filled_by("<service>", &devs).is_empty());
        assert!(filled_by("", &devs).is_empty());
        assert_eq!(filled_by("[unit]", &devs[2..]), vec![("[unit]".to_string(), vec!["prod-2".to_string()])]);
    }

    #[test]
    fn a_command_not_for_this_device_says_why() {
        use crate::commands::model::{SetKind, Source};
        let d = prod();
        let c = |types: Vec<device::Kind>| TermCmd { name: "pull".into(), args: String::new(), about: String::new(), run: Vec::new(), key: String::new(), types, ask: false, from: Source::Built };
        assert_eq!(not_on(None, &c(vec![device::Kind::Telnet]), Some(&d)), Some("/pull runs nowhere: its Connection Types (Telnet) cannot run commands".to_string()));
        // ADB runs commands: a command for ADB only is not for this SSH Device, and says so.
        assert_eq!(not_on(None, &c(vec![device::Kind::Adb]), Some(&d)), Some("/pull runs only on ADB Devices: prod-2 is SSH".to_string()));
        // One with no type is for SSH and ADB, never for Serial, Telnet or Browser.
        for k in [device::Kind::Serial, device::Kind::Telnet, device::Kind::Browser] {
            assert!(not_on(None, &c(Vec::new()), Some(&Device::new("x", k))).is_some(), "{k:?}");
        }
        assert_eq!(not_on(None, &c(Vec::new()), Some(&Device::new("x", device::Kind::Adb))), None);
        assert_eq!(not_on(None, &c(vec![device::Kind::Ssh]), Some(&d)), None);
        assert_eq!(not_on(None, &c(Vec::new()), Some(&d)), None);
        let set = CmdSet { name: "ops".into(), file: "ops.toml".into(), kind: SetKind::Named, projects: Vec::new(), devices: vec!["prod-1".into()], here: true, cmds: Vec::new() };
        assert_eq!(not_on(Some(&set), &c(Vec::new()), Some(&d)), Some("ops runs only on prod-1: not on prod-2".to_string()));
        let every = CmdSet { devices: Vec::new(), ..set };
        assert_eq!(not_on(Some(&every), &c(Vec::new()), Some(&d)), None);
    }
}
