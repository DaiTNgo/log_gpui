//! The Terminal's own shell on a Device: every `!` line of a Live Log
//! Space's Terminal on one Device runs in one long-lived shell there, so its
//! folder, variables, `export`, `source`, aliases and functions stay from one
//! command to the next, as in a shell the user keeps open.
//!
//! The shell is the user's login shell, started interactive (so its rc file
//! runs, as over `ssh`) with no terminal, through [`Remote::pipe`]: stdout and
//! stderr stay apart and nothing is echoed. A small protocol tells one
//! command from the next ([`init_block`], [`run_line`], [`Reader`]): each
//! command runs through `eval` in a function of the shell with its input
//! closed, then the shell prints an end mark with the exit status, its
//! folder and `$HOME` on stdout, and another mark on stderr. Every mark
//! starts with `\x1e` and a nonce made once per run of the app, so what a
//! command prints cannot pass for one.
//!
//! - It starts with the first `!` line on that Device in that Log Space,
//!   and ends when the Log Space is closed or goes Dormant
//!   ([`close_space`]), or when the app quits. Nothing of it is written to a
//!   file, on this computer or on the Device (its history file is unset).
//! - What the rc file prints while it starts is dropped.
//! - A shell that died (the connection dropped, `exit`, a kill) is started
//!   again by the next `!` line, in the folder the old one was in, and the
//!   console says the rest was lost.
//! - Stop: the shell's child processes are interrupted; a command that has
//!   not ended 2 s later (a loop run by the shell itself) gets the shell
//!   killed, to be started again.
//! - A login shell that is not POSIX (fish, csh), one that does not start
//!   within 10 s, or a Device that refuses another session: the line runs
//!   on its own, as a Terminal Command's step does (`engine::shell`), and
//!   the console says why.
//!
//! Terminal Commands never run here: a script written once for every Device
//! (rule 52) must not depend on what a user typed before.
//!
//! [`Remote::pipe`]: crate::device::Remote::pipe

use crate::commands::engine::{self, Sink};
use crate::device::{self, Device, ExecOut, ShellIn};
use crate::terminal::Kind;
use nsh_core::prelude::timer;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// How long a shell gets to say it is ready (its rc file included).
const START_WAIT: Duration = Duration::from_secs(10);
/// How long a command gets to end after a Stop interrupted its processes.
const STOP_WAIT: Duration = Duration::from_secs(2);
/// How long a Tab waits for the Device's answer.
pub(crate) const COMPLETE_WAIT: Duration = Duration::from_secs(2);
/// How often a running command looks whether it is still wanted.
const TICK: Duration = Duration::from_millis(200);
/// The most names a Tab offers.
const MOST: usize = 200;

/// What `pipe` runs on the Device: the login shell, interactive, when it is
/// one that speaks the protocol; else a line saying which it is. Written so
/// that any login shell runs it (fish and csh too): an `exec` and one
/// single-quoted string with no `!` in it.
pub(crate) const LAUNCH: &str = r#"exec /bin/sh -c 'S=${SHELL:-/bin/sh}; case "${S##*/}" in bash) exec "$S" --noediting -il;; zsh|sh|dash|ksh|mksh|ash) exec "$S" -il;; *) echo "LNS-UNSUPPORTED ${S##*/}"; exit 97;; esac'"#;

/// The nonce of this run of the app, in every mark.
pub(crate) fn nonce() -> &'static str {
    static N: OnceLock<String> = OnceLock::new();
    N.get_or_init(|| {
        let mut b = [0u8; 6];
        if getrandom::fill(&mut b).is_err() {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()) as u64 ^ u64::from(std::process::id());
            b.copy_from_slice(&t.to_le_bytes()[..6]);
        }
        b.iter().map(|x| format!("{x:02x}")).collect()
    })
}

/// `s` as one shell word: in single quotes, a `'` as `'\''`.
pub(crate) fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// What the shell is sent once it started: no job control, no history file,
/// no prompt; the functions a command (`__lns_<n>`) and a Tab (`__lnsc_<n>`)
/// run through; the folder to go back to when it is started again; then the
/// mark that says it is ready, with its pid (for Stop).
///
/// A command runs in `__lnsb_<n>` so that a `return` it holds only leaves
/// that, and the end mark is still printed. What only zsh can parse is in
/// an `eval`: dash reads the whole block first.
pub(crate) fn init_block(n: &str, cwd: Option<&str>) -> String {
    let mut s = String::new();
    s.push_str("set +m 2>/dev/null; unset HISTFILE; HISTSIZE=0; SAVEHIST=0\n");
    s.push_str("PS1=; PS2=; PS4=; PROMPT_COMMAND=; RPROMPT=\n");
    s.push_str("if [ -n \"$ZSH_VERSION\" ]; then eval 'precmd_functions=(); preexec_functions=()'; unsetopt zle prompt_sp prompt_cr 2>/dev/null; PROMPT_EOL_MARK=; fi\n");
    let end = format!("printf '\\n\\036LNS{n}E %s %s\\t%s\\n' \"$__lns_s\" \"$PWD\" \"$HOME\"; printf '\\036LNS{n}X\\n' >&2");
    s.push_str(&format!("__lnsb_{n}() {{ eval \"$1\"; }}\n"));
    s.push_str(&format!("__lns_{n}() {{ __lnsb_{n} \"$1\" </dev/null; __lns_s=$?; {end}; return $__lns_s; }}\n"));
    // Tab: names of commands (zsh's tables, bash's compgen, else $PATH)…
    s.push_str(&format!(
        "if [ -n \"$ZSH_VERSION\" ]; then eval '__lnscc_{n}() {{ for __c in ${{(k)commands}} ${{(k)aliases}} ${{(k)functions}} ${{(k)builtins}}; do case \"$__c\" in \"$1\"*) print -r -- \"$__c\";; esac; done; }}'\n\
         elif [ -n \"$BASH_VERSION\" ]; then __lnscc_{n}() {{ compgen -c -- \"$1\"; }}\n\
         else __lnscc_{n}() {{ (IFS=:; for __d in $PATH; do for __c in \"$__d/$1\"*; do [ -x \"$__c\" ] && printf '%s\\n' \"${{__c##*/}}\"; done; done); }}; fi\n"
    ));
    // …and of files: what `<word>*` matches, folders with a `/`.
    s.push_str(&format!(
        "__lnscp_{n}() {{ [ -n \"$ZSH_VERSION\" ] && setopt localoptions nullglob; __w=$1; case \"$__w\" in '~/'*) __w=\"$HOME/${{__w#??}}\";; esac; \
         for __f in \"$__w\"*; do if [ -d \"$__f\" ]; then printf '%s/\\n' \"$__f\"; elif [ -e \"$__f\" ] || [ -L \"$__f\" ]; then printf '%s\\n' \"$__f\"; fi; done; }}\n"
    ));
    s.push_str(&format!(
        "__lnsc_{n}() {{ if [ \"$1\" = c ]; then __lnscc_{n} \"$2\" </dev/null | sort -u | head -n {MOST}; else __lnscp_{n} \"$2\" </dev/null | head -n {MOST}; fi; __lns_s=0; {end}; }}\n"
    ));
    if let Some(dir) = cwd {
        s.push_str(&format!("cd -- {} 2>/dev/null || printf '\\036LNS{n}G\\n'\n", quote(dir)));
    }
    s.push_str(&format!("printf '\\036LNS{n}R %s\\n' \"$$\"; printf '\\036LNS{n}X\\n' >&2\n"));
    s
}

/// The line that runs `cmd` in the shell.
pub(crate) fn run_line(n: &str, cmd: &str) -> String {
    format!("__lns_{n} {}\n", quote(cmd))
}

/// The line that asks the shell what `word` completes to: names of
/// commands (`command`) or of files.
pub(crate) fn complete_line(n: &str, command: bool, word: &str) -> String {
    format!("__lnsc_{n} {} {}\n", if command { 'c' } else { 'p' }, quote(word))
}

/// What a Tab asks a Device with no shell of the Terminal free (one running a
/// command, or none started): the same, run on its own in `cwd`.
pub(crate) fn complete_alone(command: bool, word: &str, cwd: Option<&str>) -> String {
    let go = cwd.map(|d| format!("cd -- {} 2>/dev/null; ", quote(d))).unwrap_or_default();
    let w = quote(word);
    if command {
        format!("{go}{{ compgen -c -- {w} 2>/dev/null || (IFS=:; for __d in $PATH; do for __c in \"$__d/\"{w}*; do [ -x \"$__c\" ] && printf '%s\\n' \"${{__c##*/}}\"; done; done); }} | sort -u | head -n {MOST}")
    } else {
        format!(
            "{go}__w={w}; case \"$__w\" in '~/'*) __w=\"$HOME/${{__w#??}}\";; esac; for __f in \"$__w\"*; do if [ -d \"$__f\" ]; then printf '%s/\\n' \"$__f\"; elif [ -e \"$__f\" ] || [ -L \"$__f\" ]; then printf '%s\\n' \"$__f\"; fi; done | head -n {MOST}; printf '\\036HOME %s\\n' \"$HOME\""
        )
    }
}

/// What Stop sends the Device: interrupt the shell's child processes.
fn stop_command(pid: u32) -> String {
    format!("pkill -INT -P {pid} 2>/dev/null || ps -A -o pid= -o ppid= | awk -v p={pid} '$2==p {{print $1}}' | xargs kill -INT 2>/dev/null")
}

// ----- reading what the shell prints ------------------------------------------------

/// A line of a command's output.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Got {
    Out(String),
    Err(String),
}

/// How a command ended: its status, and the shell's folder and `$HOME` then.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct End {
    pub code: i32,
    pub dir: String,
    pub home: String,
}

/// Reads what the shell prints, a line at a time, telling the command's
/// output from the marks. While it starts, every line but the marks is
/// dropped (the rc file's); then, for each command, the lines until its end
/// mark. The `\n` the end mark starts with is the protocol's: an empty line
/// right before the mark is not the command's.
pub(crate) struct Reader {
    e: String,
    x: String,
    r: String,
    g: String,
    out: Vec<u8>,
    err: Vec<u8>,
    /// An empty stdout line held back: it may be the one before the end mark.
    held: bool,
    starting: bool,
    pub end: Option<End>,
    pub x_seen: bool,
    pub ready: Option<u32>,
    /// The folder to go back to was gone when it started again.
    pub gone: bool,
    /// The login shell does not speak the protocol: its name.
    pub unsupported: Option<String>,
}

impl Reader {
    pub(crate) fn new(n: &str, starting: bool) -> Self {
        let m = |k: &str| format!("\u{1e}LNS{n}{k}");
        Reader { e: m("E "), x: m("X"), r: m("R "), g: m("G"), out: Vec::new(), err: Vec::new(), held: false, starting, end: None, x_seen: false, ready: None, gone: false, unsupported: None }
    }

    /// Both marks came: the shell is ready, or the command ended.
    pub(crate) fn done(&self) -> bool {
        self.x_seen && if self.starting { self.ready.is_some() } else { self.end.is_some() }
    }

    pub(crate) fn stdout(&mut self, b: &[u8]) -> Vec<Got> {
        self.out.extend_from_slice(b);
        let mut got = Vec::new();
        while let Some(i) = self.out.iter().position(|&c| c == b'\n') {
            let raw: Vec<u8> = self.out.drain(..=i).collect();
            let line = String::from_utf8_lossy(&raw[..i]).trim_end_matches('\r').to_string();
            self.out_line(line, &mut got);
        }
        got
    }

    fn out_line(&mut self, line: String, got: &mut Vec<Got>) {
        if self.starting {
            if let Some(p) = line.strip_prefix(&self.r) {
                self.ready = p.trim().parse().ok();
            } else if line.starts_with(&self.g) {
                self.gone = true;
            } else if let Some(name) = line.strip_prefix("LNS-UNSUPPORTED ") {
                self.unsupported = Some(name.trim().to_string());
            } else {
                log::debug!("term shell start: {line}");
            }
            return;
        }
        if self.end.is_some() {
            return;
        }
        if let Some(rest) = line.strip_prefix(&self.e) {
            self.held = false;
            let (code, rest) = rest.split_once(' ').unwrap_or((rest, ""));
            let (dir, home) = rest.split_once('\t').unwrap_or((rest, ""));
            self.end = Some(End { code: code.trim().parse().unwrap_or(-1), dir: dir.to_string(), home: home.to_string() });
        } else if line.is_empty() {
            if self.held {
                got.push(Got::Out(String::new()));
            }
            self.held = true;
        } else {
            if std::mem::take(&mut self.held) {
                got.push(Got::Out(String::new()));
            }
            got.push(Got::Out(line));
        }
    }

    pub(crate) fn stderr(&mut self, b: &[u8]) -> Vec<Got> {
        self.err.extend_from_slice(b);
        let mut got = Vec::new();
        while let Some(i) = self.err.iter().position(|&c| c == b'\n') {
            let raw: Vec<u8> = self.err.drain(..=i).collect();
            let line = String::from_utf8_lossy(&raw[..i]).trim_end_matches('\r').to_string();
            // A command's stderr with no `\n` at its end runs into the mark.
            let (text, mark) = match line.find(&self.x) {
                Some(at) => (&line[..at], true),
                None => (line.as_str(), false),
            };
            if !self.starting && !self.x_seen && !(mark && text.is_empty()) {
                got.push(Got::Err(text.to_string()));
            } else if self.starting && !text.is_empty() {
                log::debug!("term shell start: {text}");
            }
            if mark {
                self.x_seen = true;
            }
        }
        got
    }

    /// The shell died: what it printed without a `\n` at its end.
    pub(crate) fn rest(&mut self) -> Vec<Got> {
        let mut got = Vec::new();
        if self.starting || self.end.is_some() {
            return got;
        }
        if !self.out.is_empty() {
            got.push(Got::Out(String::from_utf8_lossy(&std::mem::take(&mut self.out)).into_owned()));
        }
        if !self.err.is_empty() && !self.x_seen {
            got.push(Got::Err(String::from_utf8_lossy(&std::mem::take(&mut self.err)).into_owned()));
        }
        got
    }
}

// ----- the shells ---------------------------------------------------------------------

/// A Log Space's id and a Device's name.
type Key = (u64, String);

/// A running shell: what it is sent, what it prints, its pid.
struct Live {
    input: mpsc::UnboundedSender<ShellIn>,
    output: mpsc::UnboundedReceiver<ExecOut>,
    pid: u32,
}

/// The Terminal's shell of a Log Space on a Device.
#[derive(Default)]
struct Slot {
    /// There and free (a command or a Tab running takes it out).
    shell: Option<Live>,
    /// One was started before: a new one says the old one's state was lost.
    started: bool,
    /// A command, a Stop or a Tab has the shell.
    busy: bool,
    /// The folder and `$HOME` it was in last.
    cwd: Option<(String, String)>,
}

thread_local! {
    static SLOTS: RefCell<HashMap<Key, Slot>> = RefCell::new(HashMap::new());
    /// The Devices whose login shell does not speak the protocol, by name,
    /// for this run of the app.
    static UNSUPPORTED: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

fn with_slot<R>(key: &Key, f: impl FnOnce(&mut Slot) -> R) -> R {
    SLOTS.with(|s| f(s.borrow_mut().entry(key.clone()).or_default()))
}

/// The shell went: the next line starts another.
fn died(key: &Key) {
    with_slot(key, |s| {
        s.shell = None;
        s.started = true;
        s.busy = false;
    });
}

fn put_back(key: &Key, live: Live, end: Option<&End>) {
    with_slot(key, |s| {
        s.shell = Some(live);
        s.busy = false;
        if let Some(e) = end {
            s.cwd = Some((e.dir.clone(), e.home.clone()));
        }
    });
}

/// The free shell, if there is one still alive; what it printed between
/// commands is dropped.
fn take(key: &Key) -> Option<Live> {
    let mut live = with_slot(key, |s| s.shell.take())?;
    loop {
        match live.output.try_recv() {
            Ok(_) => {}
            Err(mpsc::error::TryRecvError::Empty) => return Some(live),
            Err(mpsc::error::TryRecvError::Disconnected) => {
                died(key);
                return None;
            }
        }
    }
}

/// Runs on a thread of its own and is not waited for.
fn exec_alone(d: &Device, cmd: String) {
    let d = d.clone();
    std::thread::spawn(move || {
        let _ = device::remote().exec(&d, &cmd, &AtomicBool::new(false), &mut |_| {});
    });
}

/// The next thing the shell prints; `Some(None)` once it ended, `None`
/// when nothing came for `wait`.
async fn next(output: &mut mpsc::UnboundedReceiver<ExecOut>, wait: Duration) -> Option<Option<ExecOut>> {
    tokio::select! {
        biased;
        ev = output.recv() => Some(ev),
        _ = timer(wait) => None,
    }
}

/// Starts the shell of `key` on `d`. `None`: it cannot be had, and the
/// console said why (the line then runs on its own).
async fn start(sink: &Rc<dyn Sink>, key: &Key, d: &Device) -> Option<Live> {
    let (restart, cwd) = with_slot(key, |s| (s.started, s.cwd.clone()));
    let (tx, mut rx) = mpsc::unbounded_channel();
    let dev = d.clone();
    std::thread::spawn(move || {
        let _ = tx.send(device::remote().pipe(&dev, LAUNCH));
    });
    let opened = tokio::select! {
        biased;
        r = rx.recv() => r,
        _ = timer(START_WAIT) => None,
    };
    let pipe = match opened {
        Some(Ok(p)) => p,
        Some(Err(e)) => {
            log::warn!("start terminal shell failed: no session (Device {}): {e}", d.name);
            sink.say(Kind::Note, format!("Could not open a shell on {} ({e}); this command ran on its own", d.name));
            return None;
        }
        None => {
            log::warn!("start terminal shell failed: no session after {START_WAIT:?} (Device {})", d.name);
            sink.say(Kind::Note, format!("The shell on {} did not start; this command ran on its own", d.name));
            return None;
        }
    };
    let n = nonce();
    let _ = pipe.input.send(ShellIn::Data(init_block(n, cwd.as_ref().map(|c| c.0.as_str())).into_bytes()));
    let mut rd = Reader::new(n, true);
    let mut output = pipe.output;
    let until = Instant::now() + START_WAIT;
    let t = Instant::now();
    while !rd.done() {
        if Instant::now() >= until {
            let _ = pipe.input.send(ShellIn::Close);
            log::warn!("start terminal shell failed: not ready after {START_WAIT:?} (Device {})", d.name);
            sink.say(Kind::Note, format!("The shell on {} did not start (its rc file may be waiting for input); this command ran on its own", d.name));
            return None;
        }
        match next(&mut output, TICK).await {
            Some(Some(ExecOut::Stdout(b))) => drop(rd.stdout(&b)),
            Some(Some(ExecOut::Stderr(b))) => drop(rd.stderr(&b)),
            Some(None) => {
                if let Some(name) = rd.unsupported.take() {
                    log::info!("terminal shell: {name} on {} is not supported; each line runs on its own", d.name);
                    sink.say(Kind::Note, format!("{}'s shell ({name}) is not supported; each command runs on its own and nothing is kept", d.name));
                    UNSUPPORTED.with(|u| u.borrow_mut().insert(d.name.clone(), name));
                } else {
                    log::warn!("start terminal shell failed: it ended while starting (Device {})", d.name);
                    sink.say(Kind::Note, format!("The shell on {} did not start; this command ran on its own", d.name));
                }
                return None;
            }
            None => {}
        }
    }
    log::info!("terminal shell started on {} in {:.2?}{}", d.name, t.elapsed(), if restart { " (again)" } else { "" });
    if restart {
        let mut text = format!("Shell restarted on {}; variables and aliases were lost", d.name);
        if let (true, Some((dir, _))) = (rd.gone, &cwd) {
            text.push_str(&format!("; {dir} no longer exists, started in the login folder"));
        }
        sink.say(Kind::Note, text);
    }
    with_slot(key, |s| s.started = true);
    Some(Live { input: pipe.input, output, pid: rd.ready.unwrap_or(0) })
}

/// Waits while a Stop or a Tab still has the shell of `key`.
async fn wait_free(key: &Key) {
    while with_slot(key, |s| s.busy) {
        timer(Duration::from_millis(30)).await;
    }
}

/// Runs the `!` line `cmd` in the Terminal's shell of Log Space `space` on
/// `d`, what it prints said into `sink`. `true` when it ended well. Where
/// the shell cannot be had, it runs on its own (`engine::shell`).
pub(crate) async fn run(sink: Rc<dyn Sink>, space: u64, d: Device, cmd: String) -> bool {
    if UNSUPPORTED.with(|u| u.borrow().contains_key(&d.name)) {
        return engine::shell(sink, d, cmd).await;
    }
    let key: Key = (space, d.name.clone());
    wait_free(&key).await;
    if !sink.live() {
        return false;
    }
    with_slot(&key, |s| s.busy = true);
    let live = match take(&key) {
        Some(l) => Some(l),
        None => start(&sink, &key, &d).await,
    };
    let Some(mut live) = live else {
        with_slot(&key, |s| s.busy = false);
        return engine::shell(sink, d, cmd).await;
    };
    let n = nonce();
    let mut rd = Reader::new(n, false);
    let _ = live.input.send(ShellIn::Data(run_line(n, &cmd).into_bytes()));
    let t = Instant::now();
    let mut carry = [crate::ansi::Carry::default(), crate::ansi::Carry::default()];
    let say = |got: Vec<Got>, carry: &mut [crate::ansi::Carry; 2]| {
        for g in got {
            match g {
                Got::Out(l) => sink.say(Kind::Out, carry[0].carry(&l)),
                Got::Err(l) => sink.say(Kind::Err, carry[1].carry(&l)),
            }
        }
    };
    loop {
        let ev = next(&mut live.output, TICK).await;
        if !sink.live() {
            log::info!("terminal shell command on {}: stopped after {:.2?}", d.name, t.elapsed());
            stop(&sink, &d, live, rd, &key).await;
            return false;
        }
        match ev {
            Some(Some(ExecOut::Stdout(b))) => say(rd.stdout(&b), &mut carry),
            Some(Some(ExecOut::Stderr(b))) => say(rd.stderr(&b), &mut carry),
            Some(None) => {
                say(rd.rest(), &mut carry);
                died(&key);
                // The command's text is not logged: it may hold a secret.
                log::warn!("run terminal shell command failed: the shell ended (Device {}) after {:.2?}", d.name, t.elapsed());
                sink.say(Kind::Err, "ended without an exit status".into());
                return false;
            }
            None => {}
        }
        if rd.done() {
            let end = rd.end.clone().expect("done means ended");
            put_back(&key, live, Some(&end));
            sink.cwd(&d.name, &end.dir, &end.home);
            log::info!("terminal shell command on {}: exit {} in {:.2?}", d.name, end.code, t.elapsed());
            return if end.code == 0 {
                true
            } else {
                sink.say(Kind::Err, format!("exit {}", end.code));
                false
            };
        }
    }
}

/// A Stop: the shell's child processes are interrupted; when the command
/// has not ended [`STOP_WAIT`] later, the shell is killed.
async fn stop(sink: &Rc<dyn Sink>, d: &Device, mut live: Live, mut rd: Reader, key: &Key) {
    let pid = live.pid;
    exec_alone(d, stop_command(pid));
    let until = Instant::now() + STOP_WAIT;
    while Instant::now() < until {
        match next(&mut live.output, Duration::from_millis(50)).await {
            Some(Some(ExecOut::Stdout(b))) => drop(rd.stdout(&b)),
            Some(Some(ExecOut::Stderr(b))) => drop(rd.stderr(&b)),
            Some(None) => return died(key),
            None => {}
        }
        if rd.done() {
            let end = rd.end.clone();
            if let Some(e) = &end {
                sink.cwd(&d.name, &e.dir, &e.home);
            }
            return put_back(key, live, end.as_ref());
        }
    }
    log::info!("terminal shell on {}: the command did not end after a Stop; the shell is killed", d.name);
    exec_alone(d, format!("kill -KILL {pid}"));
    let _ = live.input.send(ShellIn::Close);
    died(key);
}

/// What `word` completes to on `d`, asked in the Terminal's shell of
/// `space` when it is free (its aliases, functions, `PATH` and folder
/// count), else on its own in the folder it was last in. The names (as the
/// shell writes them: the folder typed, then the name; folders with a `/`)
/// and the Device's `$HOME`. `None`: no answer (the caller drops one that
/// comes after [`COMPLETE_WAIT`]).
pub(crate) async fn complete(space: u64, d: Device, command: bool, word: String) -> Option<(Vec<String>, Option<String>)> {
    if UNSUPPORTED.with(|u| u.borrow().contains_key(&d.name)) {
        return None;
    }
    let key: Key = (space, d.name.clone());
    let free = with_slot(&key, |s| !s.busy && s.shell.is_some());
    let live = if free { take(&key) } else { None };
    let Some(mut live) = live else {
        return complete_alone_on(&key, d, command, word).await;
    };
    with_slot(&key, |s| s.busy = true);
    let n = nonce();
    let mut rd = Reader::new(n, false);
    let _ = live.input.send(ShellIn::Data(complete_line(n, command, &word).into_bytes()));
    let mut names = Vec::new();
    // Read until its end mark, however late: the caller drops a late
    // answer, and the shell must not be given another line before.
    loop {
        match next(&mut live.output, TICK).await {
            Some(Some(ExecOut::Stdout(b))) => names.extend(rd.stdout(&b).into_iter().filter_map(|g| if let Got::Out(l) = g { Some(l) } else { None })),
            Some(Some(ExecOut::Stderr(b))) => drop(rd.stderr(&b)),
            Some(None) => {
                died(&key);
                return None;
            }
            None => {}
        }
        if rd.done() {
            let home = rd.end.as_ref().map(|e| e.home.clone());
            put_back(&key, live, None);
            names.retain(|l| !l.is_empty());
            return Some((names, home));
        }
    }
}

/// [`complete`] with no shell free: a command of its own, in the folder the
/// shell was last in.
async fn complete_alone_on(key: &Key, d: Device, command: bool, word: String) -> Option<(Vec<String>, Option<String>)> {
    let cwd = with_slot(key, |s| s.cwd.clone());
    let script = complete_alone(command, &word, cwd.as_ref().map(|c| c.0.as_str()));
    let (tx, mut rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let r = device::remote().exec(&d, &script, &AtomicBool::new(false), &mut |o| {
            if let ExecOut::Stdout(b) = o {
                out.extend_from_slice(&b);
            }
        });
        let _ = tx.send(r.map(|_| out));
    });
    let got = tokio::select! {
        biased;
        r = rx.recv() => r,
        _ = timer(COMPLETE_WAIT) => None,
    };
    let text = String::from_utf8_lossy(&got?.ok()?).into_owned();
    let mut home = cwd.map(|c| c.1).filter(|h| !h.is_empty());
    let mut names = Vec::new();
    for l in text.lines() {
        match l.strip_prefix("\u{1e}HOME ") {
            Some(h) => home = Some(h.to_string()),
            None if !l.is_empty() => names.push(l.to_string()),
            None => {}
        }
    }
    Some((names, home))
}

/// The Log Space `id` was closed or went Dormant: its shells end.
pub(crate) fn close_space(id: u64) {
    SLOTS.with(|s| {
        s.borrow_mut().retain(|(space, _), slot| {
            if *space != id {
                return true;
            }
            if let Some(l) = slot.shell.take() {
                let _ = l.input.send(ShellIn::Close);
            }
            false
        })
    });
}

// ----- Tab ------------------------------------------------------------------------------

/// The words after which a word names a command again.
const LEADS: [&str; 5] = ["sudo", "env", "time", "nohup", "watch"];

/// The last word of the `!` line `line` and where it starts (a byte index),
/// and whether it is where a command's name goes: the first word, the first
/// after `|`, `;`, `&&`, `||` or one of [`LEADS`]. A word holding a `/` is a
/// file's. `None`: not a `!` line.
pub(crate) fn last_word(line: &str) -> Option<(usize, String, bool)> {
    let body = line.strip_prefix('!')?;
    // The last space not escaped with `\`.
    let mut start = 0;
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b' ' | b'\t' | b'|' | b';' | b'&' => start = i + 1,
            _ => {}
        }
        i += 1;
    }
    let raw = &body[start..];
    let word = unescape(raw);
    let before: Vec<&str> = body[..start].split_whitespace().collect();
    let joined = body[..start].trim_end();
    let at_command = before.is_empty() || joined.ends_with('|') || joined.ends_with(';') || joined.ends_with('&') || before.last().is_some_and(|w| LEADS.contains(w));
    Some((start + 1, word.clone(), at_command && !word.contains('/')))
}

fn unescape(w: &str) -> String {
    let mut out = String::new();
    let mut it = w.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            if let Some(n) = it.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// `name` as typed in a line: a space or a character the shell reads
/// itself has a `\` before it.
pub(crate) fn escape(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if " \t'\"\\$`!&|;<>()[]{}*?#~".contains(c) && !(c == '~' && out.is_empty()) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The longest start all of `names` share.
pub(crate) fn common(names: &[String]) -> String {
    let Some(first) = names.first() else { return String::new() };
    let mut end = first.len();
    for n in &names[1..] {
        end = end.min(first.bytes().zip(n.bytes()).take_while(|(a, b)| a == b).count());
    }
    while !first.is_char_boundary(end) {
        end -= 1;
    }
    first[..end].to_string()
}

/// A name the Device gave for a word typed with `~/`: back to `~/`.
pub(crate) fn tilde(name: &str, typed: &str, home: Option<&str>) -> String {
    match home.filter(|_| typed.starts_with("~/")) {
        Some(h) if name.starts_with(&format!("{h}/")) => format!("~/{}", &name[h.len() + 1..]),
        _ => name.to_string(),
    }
}

/// `line` with its last word (at `at`) put as `name`: escaped, then a `/`
/// for a folder (already in `name`) or a space when it is `whole` (the one
/// answer).
pub(crate) fn put_word(line: &str, at: usize, name: &str, whole: bool) -> String {
    let mut s = line[..at].to_string();
    s.push_str(&escape(name));
    if whole && !name.ends_with('/') {
        s.push(' ');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_a_word() {
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(run_line("ab", "cd /var/log"), "__lns_ab 'cd /var/log'\n");
    }

    #[test]
    fn the_start_goes_back_to_the_folder() {
        let s = init_block("ab", Some("/var/log"));
        assert!(s.contains("cd -- '/var/log' 2>/dev/null || printf '\\036LNSabG\\n'\n"));
        assert!(s.ends_with("printf '\\036LNSabR %s\\n' \"$$\"; printf '\\036LNSabX\\n' >&2\n"));
        assert!(!init_block("ab", None).contains("cd --"));
    }

    fn outs(g: Vec<Got>) -> Vec<String> {
        g.into_iter().map(|g| match g {
            Got::Out(l) => format!("o:{l}"),
            Got::Err(l) => format!("e:{l}"),
        }).collect()
    }

    #[test]
    fn the_start_drops_the_rc_files_lines() {
        let mut r = Reader::new("ab", true);
        assert!(outs(r.stdout(b"Welcome\n\x1eLNSabR 77\n")).is_empty());
        assert!(!r.done());
        assert!(outs(r.stderr(b"no job control\n\x1eLNSabX\n")).is_empty());
        assert!(r.done());
        assert_eq!(r.ready, Some(77));
    }

    #[test]
    fn the_newline_before_the_end_mark_is_the_protocols() {
        let mut r = Reader::new("ab", false);
        assert_eq!(outs(r.stdout(b"/var/log\n\n\x1eLNSabE 0 /var/log\t/home/u\n")), vec!["o:/var/log"]);
        assert!(!r.done(), "stderr's mark not in yet");
        assert!(outs(r.stderr(b"\x1eLNSabX\n")).is_empty());
        assert!(r.done());
        assert_eq!(r.end, Some(End { code: 0, dir: "/var/log".into(), home: "/home/u".into() }));
        // No `\n` at the end of the output: the mark's `\n` ends its line.
        let mut r = Reader::new("ab", false);
        assert_eq!(outs(r.stdout(b"abc\n\x1eLNSabE 3 /\t/h\n")), vec!["o:abc"]);
        assert_eq!(r.end.as_ref().map(|e| e.code), Some(3));
        // An empty line the command printed stays.
        let mut r = Reader::new("ab", false);
        assert_eq!(outs(r.stdout(b"a\n\n\n\x1eLNSabE 0 /\t/h\n")), vec!["o:a", "o:"]);
    }

    #[test]
    fn output_comes_in_pieces() {
        let mut r = Reader::new("ab", false);
        assert_eq!(outs(r.stdout(b"hel")), Vec::<String>::new());
        assert_eq!(outs(r.stdout(b"lo\nwor")), vec!["o:hello"]);
        assert_eq!(outs(r.stdout(b"ld\n\n\x1eLNSab")), vec!["o:world"]);
        assert_eq!(outs(r.stdout(b"E 1 /tmp\t/h\n")), Vec::<String>::new());
        assert_eq!(outs(r.stderr(b"oops\nno newline\x1eLNSabX\n")), vec!["e:oops", "e:no newline"]);
        assert!(r.done());
    }

    #[test]
    fn a_shell_that_died_gives_what_it_held() {
        let mut r = Reader::new("ab", false);
        assert_eq!(outs(r.stdout(b"part")), Vec::<String>::new());
        assert_eq!(outs(r.rest()), vec!["o:part"]);
    }

    #[test]
    fn an_unsupported_shell_says_so() {
        let mut r = Reader::new("ab", true);
        r.stdout(b"LNS-UNSUPPORTED fish\n");
        assert_eq!(r.unsupported.as_deref(), Some("fish"));
    }

    /// The start block and the functions, in the shells found on this
    /// computer (without their rc files): state kept from one command to the
    /// next, the end marks, and a Tab's names.
    #[cfg(unix)]
    #[test]
    fn real_shells_speak_the_protocol() {
        use std::io::{Read, Write};
        use std::process::{Command, Stdio};
        let dir = std::env::temp_dir().join(format!("lns-shell-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("logs/nginx")).unwrap();
        std::fs::write(dir.join("logs/nginx-access.log"), "").unwrap();
        std::fs::write(dir.join("logs/nginx-error.log"), "").unwrap();
        // A Mac's temp folder is a link (/var → /private/var): the shell's $PWD is the real one.
        let dir = std::fs::canonicalize(&dir).unwrap();
        let shells: [(&str, &[&str]); 3] = [("/bin/bash", &["--noediting", "--norc", "--noprofile", "-i"]), ("/bin/zsh", &["-f", "-i"]), ("/bin/dash", &["-i"])];
        let n = "t1";
        for (exe, args) in shells {
            if !std::path::Path::new(exe).exists() {
                continue;
            }
            let mut c = Command::new(exe).args(args).env("HOME", &dir).env("PWD", &dir).current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            let mut input = c.stdin.take().unwrap();
            input.write_all(init_block(n, Some(dir.join("gone").to_str().unwrap())).as_bytes()).unwrap();
            for cmd in ["cd logs", "export LEVEL=debug", "alias ll='echo ALIAS'", "f() { echo FN; }"] {
                input.write_all(run_line(n, cmd).as_bytes()).unwrap();
            }
            input.write_all(run_line(n, "echo \"[$LEVEL]\"; ll; f; pwd; cat; printf 'no newline'").as_bytes()).unwrap();
            input.write_all(run_line(n, "return 3").as_bytes()).unwrap();
            input.write_all(complete_line(n, false, "ngi").as_bytes()).unwrap();
            input.write_all(complete_line(n, true, "ll").as_bytes()).unwrap();
            drop(input);
            let mut out = Vec::new();
            let mut err = Vec::new();
            c.stdout.take().unwrap().read_to_end(&mut out).unwrap();
            c.stderr.take().unwrap().read_to_end(&mut err).unwrap();
            let _ = c.wait();
            let mut start = Reader::new(n, true);
            let i = out.windows(6).position(|w| w == b"LNSt1R".as_slice()).unwrap();
            let ready_end = out[i..].iter().position(|&b| b == b'\n').unwrap() + i + 1;
            start.stdout(&out[..ready_end]);
            let xi = err.windows(6).position(|w| w == "\u{1e}LNSt1".as_bytes()).unwrap();
            start.stderr(&err[..xi + 8]);
            assert!(start.done() && start.gone, "{exe}: ready, and the folder to go back to is gone");
            // The rest, command by command.
            let (mut o, mut e) = (&out[ready_end..], &err[xi + 8..]);
            let mut results = Vec::new();
            for _ in 0..8 {
                let mut r = Reader::new(n, false);
                let mut got = Vec::new();
                let oe = o.windows(6).position(|w| w == "\u{1e}LNSt1".as_bytes()).unwrap();
                let oend = o[oe..].iter().position(|&b| b == b'\n').unwrap() + oe + 1;
                got.extend(r.stdout(&o[..oend]));
                let xe = e.windows(6).position(|w| w == "\u{1e}LNSt1".as_bytes()).unwrap();
                let xend = e[xe..].iter().position(|&b| b == b'\n').unwrap() + xe + 1;
                got.extend(r.stderr(&e[..xend]));
                assert!(r.done(), "{exe}");
                results.push((r.end.clone().unwrap(), outs(got)));
                o = &o[oend..];
                e = &e[xend..];
            }
            let logs = dir.join("logs");
            let logs = std::fs::canonicalize(&logs).unwrap().to_string_lossy().into_owned();
            assert_eq!(results[3].0.dir, logs.trim_end_matches('/'), "{exe}: cd kept");
            assert_eq!(results[4].1, vec!["o:[debug]".to_string(), "o:ALIAS".into(), "o:FN".into(), format!("o:{logs}"), "o:no newline".into()], "{exe}");
            assert_eq!(results[5].0.code, 3, "{exe}: return");
            assert_eq!(results[6].1, vec!["o:nginx/", "o:nginx-access.log", "o:nginx-error.log"], "{exe}: files");
            if !exe.ends_with("dash") {
                assert!(results[7].1.contains(&"o:ll".to_string()), "{exe}: an alias is a command: {:?}", results[7].1);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_the_last_word() {
        assert_eq!(last_word("!tail -f /var/lo"), Some((9, "/var/lo".into(), false)));
        assert_eq!(last_word("!journalc"), Some((1, "journalc".into(), true)));
        assert_eq!(last_word("!ls | gr"), Some((6, "gr".into(), true)));
        assert_eq!(last_word("!sudo syst"), Some((6, "syst".into(), true)));
        assert_eq!(last_word("!cd && le"), Some((7, "le".into(), true)));
        assert_eq!(last_word("!less my\\ fi"), Some((6, "my fi".into(), false)));
        assert_eq!(last_word("!./run"), Some((1, "./run".into(), false)));
        assert_eq!(last_word("!ls "), Some((4, String::new(), false)));
        assert_eq!(last_word("/restart"), None);
    }

    #[test]
    fn puts_the_answer() {
        assert_eq!(put_word("!tail -f /var/lo", 9, "/var/log/", true), "!tail -f /var/log/");
        assert_eq!(put_word("!less sys", 6, "syslog", true), "!less syslog ");
        assert_eq!(put_word("!less ng", 6, "nginx-", false), "!less nginx-");
        assert_eq!(put_word("!less my", 6, "my file.log", true), "!less my\\ file.log ");
        assert_eq!(common(&["nginx-access.log".into(), "nginx-error.log".into()]), "nginx-");
        assert_eq!(tilde("/home/u/app/", "~/ap", Some("/home/u")), "~/app/");
        assert_eq!(tilde("/home/u/app/", "/home/u/ap", Some("/home/u")), "/home/u/app/");
    }
}
