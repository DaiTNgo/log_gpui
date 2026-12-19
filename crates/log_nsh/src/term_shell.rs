//! The Terminal's own shell on a Device: every `!` line of a Live Log
//! Space's Terminal on one Device runs in one long-lived shell there, so its
//! folder, variables, `export`, `source`, aliases and functions stay from one
//! command to the next, as in a shell the user keeps open.
//!
//! The shell is the user's login shell, started interactive (so its rc file
//! runs, as over `ssh`) on a pseudo-terminal of its own, as the Device Shell
//! runs ([`Remote::pipe`]): what a command starts sees a terminal (colors,
//! `sudo` asking for a password, `read`), and ⌃C is a real ⌃C. What it
//! prints (stdout, stderr, the terminal's echo, the prompt) comes as one
//! stream. A small protocol tells one command from the next ([`init_block`],
//! [`run_line`], [`Reader`]): each command runs through `eval` in a function
//! of the shell, which then prints an end mark with the exit status, its
//! folder and `$HOME`; the shell's prompt is a mark too, printed whenever it
//! waits for a line again. Every mark starts with `\x1e` and a nonce made
//! once per run of the app, so what a command prints cannot pass for one.
//!
//! - It starts with the first `!` line on that Device in that Log Space,
//!   and ends when the Log Space is closed or goes Dormant
//!   ([`close_space`]), or when the app quits. Nothing of it is written to a
//!   file, on this computer or on the Device (its history file is unset).
//! - What the rc file prints while it starts is dropped.
//! - While a command runs, a line typed in the Terminal is sent to it as its
//!   input ([`input`]); the terminal on the Device echoes it, unless the
//!   program turned echo off (a password).
//! - A shell that died (the connection dropped, `exit`, a kill) is started
//!   again by the next `!` line, in the folder the old one was in, and the
//!   console says the rest was lost.
//! - Stop sends ⌃C; a command whose shell is not back 2 s later (a program
//!   that ignores ⌃C) gets the shell killed, to be started again.
//! - A login shell that is not POSIX (fish, csh), one that does not start
//!   within 10 s, a Device that refuses another session, or a line too long
//!   for a terminal's line: the line runs on its own, as a Terminal
//!   Command's step does (`engine::shell`), and the console says why.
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
/// How long a shell that could not be started is not tried again.
const RETRY: Duration = Duration::from_secs(60);
/// How long a start goes on before the console says it is starting.
const SAY_STARTING: Duration = Duration::from_secs(1);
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

/// What the shell is sent once it started, a line at a time (each shorter
/// than a terminal's line, 1024 bytes on some systems): no job control, no
/// line editing, no history file, pagers that do not wait for a key; the
/// functions a command (`__lns_<n>`), the end of a command a ⌃C cut short
/// (`__lnse_<n>`) and a Tab (`__lnsc_<n>`) run through; the folder to go back
/// to when it is started again; the mark that says it is ready, with its pid
/// (for a Stop that must kill it); last, the prompt as a mark.
///
/// A command runs in `__lnsb_<n>` so that a `return` it holds only leaves
/// that, and the end mark is still printed. What only zsh can parse is in
/// an `eval`: dash reads a whole line first.
pub(crate) fn init_block(n: &str, cwd: Option<&str>) -> String {
    let mut s = String::new();
    s.push_str("set +m 2>/dev/null; set +o emacs +o vi 2>/dev/null; unset HISTFILE; HISTSIZE=0; SAVEHIST=0; PS2=; PS4=; PROMPT_COMMAND=; RPROMPT=\n");
    s.push_str("if [ -n \"$ZSH_VERSION\" ]; then eval 'precmd_functions=(); preexec_functions=()'; unsetopt zle prompt_sp prompt_cr prompt_subst 2>/dev/null; PROMPT_EOL_MARK=; fi\n");
    s.push_str("export PAGER=cat GIT_PAGER=cat SYSTEMD_PAGER=cat MANPAGER=cat\n");
    let end = format!("printf '\\n\\036LNS{n}E %s %s\\t%s\\n' \"$__lns_s\" \"$PWD\" \"$HOME\"");
    s.push_str(&format!("__lnsb_{n}() {{ eval \"$1\"; }}\n"));
    s.push_str(&format!("__lns_{n}() {{ __lnsb_{n} \"$1\"; __lns_s=$?; {end}; return $__lns_s; }}\n"));
    s.push_str(&format!("__lnse_{n}() {{ __lns_s=$?; {end}; return $__lns_s; }}\n"));
    // Tab: names of commands (zsh's tables, bash's compgen, else $PATH)…
    s.push_str(&format!(
        "if [ -n \"$ZSH_VERSION\" ]; then eval '__lnscc_{n}() {{ for __c in ${{(k)commands}} ${{(k)aliases}} ${{(k)functions}} ${{(k)builtins}}; do case \"$__c\" in \"$1\"*) print -r -- \"$__c\";; esac; done; }}'; \
         elif [ -n \"$BASH_VERSION\" ]; then __lnscc_{n}() {{ compgen -c -- \"$1\"; }}; \
         else __lnscc_{n}() {{ (IFS=:; for __d in $PATH; do for __c in \"$__d/$1\"*; do [ -x \"$__c\" ] && printf '%s\\n' \"${{__c##*/}}\"; done; done); }}; fi\n"
    ));
    // …and of files: what `<word>*` matches, folders with a `/`.
    s.push_str(&format!(
        "__lnscp_{n}() {{ [ -n \"$ZSH_VERSION\" ] && setopt localoptions nullglob; __w=$1; case \"$__w\" in '~/'*) __w=\"$HOME/${{__w#??}}\";; esac; \
         for __f in \"$__w\"*; do if [ -d \"$__f\" ]; then printf '%s/\\n' \"$__f\"; elif [ -e \"$__f\" ] || [ -L \"$__f\" ]; then printf '%s\\n' \"$__f\"; fi; done; }}\n"
    ));
    // A Tab leaves `$?` as it was.
    s.push_str(&format!(
        "__lnsc_{n}() {{ __lns_k=$?; if [ \"$1\" = c ]; then __lnscc_{n} \"$2\" </dev/null | sort -u | head -n {MOST}; else __lnscp_{n} \"$2\" </dev/null | head -n {MOST}; fi; __lns_s=0; {end}; return $__lns_k; }}\n"
    ));
    if let Some(dir) = cwd {
        s.push_str(&format!("cd -- {} 2>/dev/null || printf '\\036LNS{n}G\\n'\n", quote(dir)));
    }
    // The prompt: a line of its own, written with no `\` or `$` or `%` in it
    // (bash, zsh and dash all print it as it is).
    s.push_str(&format!("printf '\\036LNS{n}R %s\\n' \"$$\"; __lnsn=$(printf '\\nx'); PS1=\"${{__lnsn%x}}$(printf '\\036')LNS{n}P${{__lnsn%x}}\"\n"));
    s
}

/// The line that runs `cmd` in the shell.
pub(crate) fn run_line(n: &str, cmd: &str) -> String {
    format!("__lns_{n} {}\n", quote(cmd))
}

/// The longest line the shell is sent: a terminal takes 4095 bytes on a line
/// (Linux); a longer one runs on its own.
pub(crate) const LONGEST: usize = 4000;

/// The line that asks the shell where a command a ⌃C cut short left it.
fn end_line(n: &str) -> String {
    format!("__lnse_{n}\n")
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

// ----- reading what the shell prints ------------------------------------------------

/// How a command ended: its status, and the shell's folder and `$HOME` then.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct End {
    pub code: i32,
    pub dir: String,
    pub home: String,
}

/// Reads what the shell prints, a line at a time, telling a command's
/// output from the marks. While it starts, every line but the marks is
/// dropped (the rc file's, the echo of the start block); then, for a line
/// sent, the terminal's echo of it is dropped, and the lines until the
/// prompt mark are its output, the end mark among them. The `\n` the end
/// mark starts with is the protocol's: an empty line right before a mark is
/// not the command's. A line ending in `\r\n` loses its `\r`; one with a
/// `\r` inside (a progress bar) keeps what is after the last.
pub(crate) struct Reader {
    e: String,
    r: String,
    g: String,
    p: String,
    buf: Vec<u8>,
    /// The line sent, whose echo comes first.
    sent: Option<String>,
    /// An empty line held back: it may be the one before a mark.
    held: bool,
    starting: bool,
    pub end: Option<End>,
    /// The prompt came: the shell waits for a line again.
    pub prompt: bool,
    pub ready: Option<u32>,
    /// The folder to go back to was gone when it started again.
    pub gone: bool,
    /// The login shell does not speak the protocol: its name.
    pub unsupported: Option<String>,
}

impl Reader {
    /// A reader of the shell's start (`sent: None`), or of the line `sent`.
    pub(crate) fn new(n: &str, sent: Option<&str>) -> Self {
        let m = |k: &str| format!("\u{1e}LNS{n}{k}");
        Reader {
            e: m("E "),
            r: m("R "),
            g: m("G"),
            p: m("P"),
            buf: Vec::new(),
            sent: sent.map(|l| l.trim_end_matches('\n').to_string()),
            held: false,
            starting: sent.is_none(),
            end: None,
            prompt: false,
            ready: None,
            gone: false,
            unsupported: None,
        }
    }

    /// The shell is ready, or the line sent is done (the prompt came; a
    /// command a ⌃C cut short has no end mark).
    pub(crate) fn done(&self) -> bool {
        self.prompt && (!self.starting || self.ready.is_some())
    }

    /// The lines of a command's output in `b` (none while it starts).
    pub(crate) fn feed(&mut self, b: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(b);
        let mut got = Vec::new();
        while let Some(i) = self.buf.iter().position(|&c| c == b'\n') {
            let raw: Vec<u8> = self.buf.drain(..=i).collect();
            let text = String::from_utf8_lossy(&raw[..i]);
            let text = text.trim_end_matches('\r');
            let line = text.rsplit('\r').next().unwrap_or("").to_string();
            self.line(line, &mut got);
        }
        got
    }

    fn line(&mut self, line: String, got: &mut Vec<String>) {
        if self.prompt {
            return;
        }
        // While it starts, a mark may follow the rc file's own prompt on the
        // same line: the start block came all at once (over a network), so
        // the shell printed its prompt before each line's output.
        if self.starting {
            if let Some(at) = line.find(&self.r) {
                self.ready = line[at + self.r.len()..].trim().parse().ok();
            } else if line.contains(&self.g) {
                self.gone = true;
            } else if line.contains(&self.p) {
                self.prompt = self.ready.is_some();
            } else if let Some(at) = line.find("LNS-UNSUPPORTED ") {
                self.unsupported = Some(line[at + 16..].trim().to_string());
            } else {
                log::debug!("term shell start: {line}");
            }
            return;
        }
        // The terminal's echo of the line sent comes first, when it echoes.
        if let Some(sent) = self.sent.take() {
            if line == sent {
                return;
            }
        }
        if line.starts_with(&self.p) {
            self.held = false;
            self.prompt = true;
        } else if self.end.is_some() {
        } else if let Some(rest) = line.strip_prefix(&self.e) {
            self.held = false;
            let (code, rest) = rest.split_once(' ').unwrap_or((rest, ""));
            let (dir, home) = rest.split_once('\t').unwrap_or((rest, ""));
            self.end = Some(End { code: code.trim().parse().unwrap_or(-1), dir: dir.to_string(), home: home.to_string() });
        } else if line.is_empty() {
            if self.held {
                got.push(String::new());
            }
            self.held = true;
        } else {
            if std::mem::take(&mut self.held) {
                got.push(String::new());
            }
            got.push(line);
        }
    }

    /// The shell died: what it printed without a `\n` at its end.
    pub(crate) fn rest(&mut self) -> Vec<String> {
        if self.starting || self.end.is_some() || self.prompt || self.buf.is_empty() {
            return Vec::new();
        }
        vec![String::from_utf8_lossy(&std::mem::take(&mut self.buf)).into_owned()]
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

impl Live {
    fn send(&self, line: &str) {
        let _ = self.input.send(ShellIn::Data(line.as_bytes().to_vec()));
    }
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
    /// A command runs in it: where a line typed for it goes.
    feeding: Option<mpsc::UnboundedSender<ShellIn>>,
    /// The folder and `$HOME` it was in last.
    cwd: Option<(String, String)>,
    /// When it last could not be started: lines run on their own, with no
    /// wait, for [`RETRY`] after.
    failed: Option<Instant>,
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
        s.feeding = None;
    });
}

fn put_back(key: &Key, live: Live, end: Option<&End>) {
    with_slot(key, |s| {
        s.shell = Some(live);
        s.busy = false;
        s.feeding = None;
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

/// The next bytes the shell prints; `Some(None)` once it ended, `None`
/// when nothing came for `wait`.
async fn next(output: &mut mpsc::UnboundedReceiver<ExecOut>, wait: Duration) -> Option<Option<Vec<u8>>> {
    tokio::select! {
        biased;
        ev = output.recv() => Some(ev.map(|o| match o {
            ExecOut::Stdout(b) | ExecOut::Stderr(b) => b,
        })),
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
            sink.say(Kind::Note, format!("Could not open a shell on {} ({e}); commands run on their own for a minute", d.name));
            return None;
        }
        None => {
            log::warn!("start terminal shell failed: no session after {START_WAIT:?} (Device {})", d.name);
            sink.say(Kind::Note, format!("The shell on {} did not start; commands run on their own for a minute", d.name));
            return None;
        }
    };
    let n = nonce();
    let _ = pipe.input.send(ShellIn::Data(init_block(n, cwd.as_ref().map(|c| c.0.as_str())).into_bytes()));
    let mut rd = Reader::new(n, None);
    let mut output = pipe.output;
    let until = Instant::now() + START_WAIT;
    let t = Instant::now();
    let mut said = false;
    while !rd.done() {
        if !said && t.elapsed() >= SAY_STARTING {
            said = true;
            sink.say(Kind::Note, format!("Starting a shell on {}…", d.name));
        }
        if Instant::now() >= until {
            let _ = pipe.input.send(ShellIn::Close);
            log::warn!("start terminal shell failed: not ready after {START_WAIT:?} (Device {})", d.name);
            sink.say(Kind::Note, format!("The shell on {} did not start (its rc file may be waiting for input); commands run on their own for a minute", d.name));
            return None;
        }
        match next(&mut output, TICK).await {
            Some(Some(b)) => drop(rd.feed(&b)),
            Some(None) => {
                if let Some(name) = rd.unsupported.take() {
                    log::info!("terminal shell: {name} on {} is not supported; each line runs on its own", d.name);
                    sink.say(Kind::Note, format!("{}'s shell ({name}) is not supported; each command runs on its own and nothing is kept", d.name));
                    UNSUPPORTED.with(|u| u.borrow_mut().insert(d.name.clone(), name));
                } else {
                    log::warn!("start terminal shell failed: it ended while starting (Device {})", d.name);
                    sink.say(Kind::Note, format!("The shell on {} did not start; commands run on their own for a minute", d.name));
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
    let n = nonce();
    let line = run_line(n, &cmd);
    if line.len() > LONGEST {
        sink.say(Kind::Note, format!("This command is too long for a line of the shell on {}; it ran on its own", d.name));
        return engine::shell(sink, d, cmd).await;
    }
    let key: Key = (space, d.name.clone());
    if with_slot(&key, |s| s.failed.is_some_and(|t| t.elapsed() < RETRY)) {
        return engine::shell(sink, d, cmd).await;
    }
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
        with_slot(&key, |s| {
            s.busy = false;
            s.failed = Some(Instant::now());
        });
        return engine::shell(sink, d, cmd).await;
    };
    with_slot(&key, |s| s.failed = None);
    let mut rd = Reader::new(n, Some(&line));
    live.send(&line);
    with_slot(&key, |s| s.feeding = Some(live.input.clone()));
    sink.feeding(Some(&program(&cmd)));
    let t = Instant::now();
    let mut carry = crate::ansi::Carry::default();
    let say = |got: Vec<String>, carry: &mut crate::ansi::Carry| {
        for l in got {
            sink.say(Kind::Out, carry.carry(&l));
        }
    };
    loop {
        let ev = next(&mut live.output, TICK).await;
        if !sink.live() {
            log::info!("terminal shell command on {}: stopped after {:.2?}", d.name, t.elapsed());
            sink.feeding(None);
            stop(&sink, &d, live, rd, &key).await;
            return false;
        }
        match ev {
            Some(Some(b)) => say(rd.feed(&b), &mut carry),
            Some(None) => {
                say(rd.rest(), &mut carry);
                died(&key);
                sink.feeding(None);
                // The command's text is not logged: it may hold a secret.
                log::warn!("run terminal shell command failed: the shell ended (Device {}) after {:.2?}", d.name, t.elapsed());
                sink.say(Kind::Err, "ended without an exit status".into());
                return false;
            }
            None => {}
        }
        if rd.done() {
            sink.feeding(None);
            // Cut short with no end mark (a ⌃C typed for it): ask where it is.
            let Some(end) = rd.end.clone() else {
                return ask_end(live, &key, &d, &sink).await == Some(0);
            };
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

/// A command ended with no end mark (a ⌃C cut it and the function it ran
/// in short): asks the shell for its status and folder. Its exit status,
/// `None` when the shell is gone.
async fn ask_end(mut live: Live, key: &Key, d: &Device, sink: &Rc<dyn Sink>) -> Option<i32> {
    let n = nonce();
    let line = end_line(n);
    let mut rd = Reader::new(n, Some(&line));
    live.send(&line);
    let until = Instant::now() + STOP_WAIT;
    while Instant::now() < until {
        match next(&mut live.output, Duration::from_millis(50)).await {
            Some(Some(b)) => drop(rd.feed(&b)),
            Some(None) => {
                died(key);
                return None;
            }
            None => {}
        }
        if rd.done() {
            break;
        }
    }
    let end = rd.end.clone();
    if let Some(e) = &end {
        sink.cwd(&d.name, &e.dir, &e.home);
    }
    put_back(key, live, end.as_ref());
    end.map(|e| e.code)
}

/// A Stop: ⌃C on the shell's terminal. When the shell is not back
/// [`STOP_WAIT`] later (a program that ignores ⌃C), it is killed.
async fn stop(sink: &Rc<dyn Sink>, d: &Device, mut live: Live, mut rd: Reader, key: &Key) {
    let pid = live.pid;
    live.send("\u{3}");
    let until = Instant::now() + STOP_WAIT;
    while Instant::now() < until {
        match next(&mut live.output, Duration::from_millis(50)).await {
            Some(Some(b)) => drop(rd.feed(&b)),
            Some(None) => return died(key),
            None => {}
        }
        if rd.done() {
            match rd.end.clone() {
                Some(e) => {
                    sink.cwd(&d.name, &e.dir, &e.home);
                    put_back(key, live, Some(&e));
                }
                None => drop(ask_end(live, key, d, sink).await),
            }
            return;
        }
    }
    log::info!("terminal shell on {}: the command did not end after a Stop; the shell is killed", d.name);
    exec_alone(d, format!("kill -KILL {pid}"));
    let _ = live.input.send(ShellIn::Close);
    died(key);
}

/// The program a command starts, for the prompt while it runs: its first
/// word after `VAR=value`s and `sudo`, its folder left out ("docker").
pub(crate) fn program(cmd: &str) -> String {
    let word = cmd.split_whitespace().find(|w| !w.contains('=') && *w != "sudo" && *w != "exec").unwrap_or("");
    let word = word.rsplit('/').next().unwrap_or(word);
    let word: String = word.chars().take(24).collect();
    if word.is_empty() { "input".to_string() } else { word }
}

/// A line typed in the Terminal of Log Space `space` while a `!` line runs
/// in one of its shells: sent to that command as its input. `false`: no
/// command of a shell of `space` runs.
pub(crate) fn input(space: u64, line: &str) -> bool {
    let to = SLOTS.with(|s| s.borrow().iter().find(|((sp, _), slot)| *sp == space && slot.feeding.is_some()).and_then(|(_, slot)| slot.feeding.clone()));
    match to {
        Some(tx) => tx.send(ShellIn::Data(format!("{line}\n").into_bytes())).is_ok(),
        None => false,
    }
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
    let n = nonce();
    let line = complete_line(n, command, &word);
    let free = with_slot(&key, |s| !s.busy && s.shell.is_some()) && line.len() <= LONGEST;
    let live = if free { take(&key) } else { None };
    let Some(mut live) = live else {
        return complete_alone_on(&key, d, command, word).await;
    };
    with_slot(&key, |s| s.busy = true);
    let mut rd = Reader::new(n, Some(&line));
    live.send(&line);
    let mut names = Vec::new();
    // Read until its prompt, however late: the caller drops a late answer,
    // and the shell must not be given another line before.
    loop {
        match next(&mut live.output, TICK).await {
            Some(Some(b)) => names.extend(rd.feed(&b)),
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

/// What `word` completes to for a Log Terminal (this computer): its own
/// command in `cwd`, the folder the shell is in ([`complete_alone`]); the
/// names and `$HOME`. `None`: no answer within [`COMPLETE_WAIT`].
pub(crate) async fn complete_local(cwd: String, command: bool, word: String) -> Option<(Vec<String>, Option<String>)> {
    let script = complete_alone(command, &word, Some(&cwd));
    let (tx, mut rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let r = std::process::Command::new("/bin/sh").arg("-c").arg(script).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output();
        let _ = tx.send(r.ok().map(|o| o.stdout));
    });
    let got = tokio::select! {
        biased;
        r = rx.recv() => r.flatten(),
        _ = timer(COMPLETE_WAIT) => None,
    };
    let text = String::from_utf8_lossy(&got?).into_owned();
    let mut home = None;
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
        assert!(s.ends_with("PS1=\"${__lnsn%x}$(printf '\\036')LNSabP${__lnsn%x}\"\n"));
        assert!(!init_block("ab", None).contains("cd --"));
        assert!(s.lines().all(|l| l.len() < 1000), "each line fits a terminal's line");
        assert!(!s.contains("</dev/null; __lns_s"), "a command reads its terminal");
    }

    #[test]
    fn the_start_drops_the_rc_files_lines() {
        let mut r = Reader::new("ab", None);
        assert!(r.feed(b"Welcome\r\nset +m 2>/dev/null\r\n\x1eLNSabR 77\r\n").is_empty());
        assert!(!r.done(), "the prompt not in yet");
        assert!(r.feed(b"\r\n\x1eLNSabP\r\n").is_empty());
        assert!(r.done());
        assert_eq!(r.ready, Some(77));
        // A prompt of the rc file's before ours is not ready.
        let mut r = Reader::new("ab", None);
        r.feed(b"\x1eLNSabP\r\n");
        assert!(!r.done());
    }

    #[test]
    fn the_marks_may_follow_the_rc_files_prompt() {
        // The start block came at once: the rc file's prompt is printed
        // before each line's output, on the same line.
        let mut r = Reader::new("ab", None);
        r.feed(b"deploy@phungthi:~$ deploy@phungthi:~$ \x1eLNSabG\r\n");
        r.feed(b"deploy@phungthi:~$ \x1eLNSabR 4242\r\n\r\n\x1eLNSabP\r\n");
        assert!(r.done() && r.gone);
        assert_eq!(r.ready, Some(4242));
        let mut r = Reader::new("ab", None);
        r.feed(b"% LNS-UNSUPPORTED fish\r\n");
        assert_eq!(r.unsupported.as_deref(), Some("fish"));
    }

    #[test]
    fn a_command_ends_at_the_prompt() {
        let sent = run_line("ab", "pwd");
        let mut r = Reader::new("ab", Some(&sent));
        assert_eq!(r.feed(b"__lns_ab 'pwd'\r\n/var/log\r\n\r\n\x1eLNSabE 0 /var/log\t/home/u\r\n"), vec!["/var/log"]);
        assert!(!r.done(), "the prompt not in yet");
        assert!(r.feed(b"\r\n\x1eLNSabP\r\n").is_empty());
        assert!(r.done());
        assert_eq!(r.end, Some(End { code: 0, dir: "/var/log".into(), home: "/home/u".into() }));
        // No `\n` at the end of the output: the mark's `\n` ends its line.
        let mut r = Reader::new("ab", Some("x"));
        assert_eq!(r.feed(b"x\r\nabc\r\n\x1eLNSabE 3 /\t/h\r\n\r\n\x1eLNSabP\r\n"), vec!["abc"]);
        assert_eq!(r.end.as_ref().map(|e| e.code), Some(3));
        // An empty line the command printed stays.
        let mut r = Reader::new("ab", Some("x"));
        assert_eq!(r.feed(b"x\r\na\r\n\r\n\r\n\x1eLNSabE 0 /\t/h\r\n"), vec!["a", ""]);
    }

    #[test]
    fn the_echo_and_a_progress_bar() {
        // No echo (an rc file turned it off): the first line is output.
        let mut r = Reader::new("ab", Some("x"));
        assert_eq!(r.feed(b"out\r\n"), vec!["out"]);
        // A line typed for the command is echoed by the terminal: output.
        let mut r = Reader::new("ab", Some("x"));
        assert_eq!(r.feed(b"x\r\nName? hello\r\ngot:hello\r\n"), vec!["Name? hello", "got:hello"]);
        // `\r` inside a line: what is after the last.
        assert_eq!(r.feed(b" 10%\r 50%\r100%\r\n"), vec!["100%"]);
    }

    #[test]
    fn a_ctrl_c_leaves_no_end_mark() {
        let mut r = Reader::new("ab", Some("x"));
        assert_eq!(r.feed(b"x\r\nfollowing\r\n^C\r\n\r\n\x1eLNSabP\r\n"), vec!["following", "^C"]);
        assert!(r.done() && r.end.is_none());
    }

    #[test]
    fn output_comes_in_pieces() {
        let mut r = Reader::new("ab", Some("x"));
        assert!(r.feed(b"x\r\nhel").is_empty());
        assert_eq!(r.feed(b"lo\r\nwor"), vec!["hello"]);
        assert_eq!(r.feed(b"ld\r\n\r\n\x1eLNSab"), vec!["world"]);
        assert!(r.feed(b"E 1 /tmp\t/h\r\n\r\n\x1eLN").is_empty());
        assert!(!r.done());
        r.feed(b"SabP\r\n");
        assert!(r.done());
    }

    #[test]
    fn a_shell_that_died_gives_what_it_held() {
        let mut r = Reader::new("ab", Some("x"));
        assert!(r.feed(b"x\r\npart").is_empty());
        assert_eq!(r.rest(), vec!["part"]);
    }

    #[test]
    fn an_unsupported_shell_says_so() {
        let mut r = Reader::new("ab", None);
        r.feed(b"LNS-UNSUPPORTED fish\r\n");
        assert_eq!(r.unsupported.as_deref(), Some("fish"));
    }

    /// The start block and the functions, in the shells found on this
    /// computer (without their rc files), each on a pseudo-terminal of its
    /// own (`script`): state kept from one command to the next, the marks,
    /// the echo, a command reading its terminal, a Tab's names.
    #[cfg(unix)]
    #[test]
    fn real_shells_speak_the_protocol() {
        use std::io::{Read, Write};
        use std::process::{Command, Stdio};
        if !std::path::Path::new("/usr/bin/script").exists() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("lns-shell-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("logs/nginx")).unwrap();
        std::fs::write(dir.join("logs/nginx-access.log"), "").unwrap();
        std::fs::write(dir.join("logs/nginx-error.log"), "").unwrap();
        // A Mac's temp folder is a link (/var → /private/var): the shell's $PWD is the real one.
        let dir = std::fs::canonicalize(&dir).unwrap();
        let shells: [(&str, &str); 3] = [("/bin/bash", "--noediting --norc --noprofile -i"), ("/bin/zsh", "-f -i"), ("/bin/dash", "-i")];
        let n = "t1";
        for (exe, args) in shells {
            if !std::path::Path::new(exe).exists() {
                continue;
            }
            let mut cmd = Command::new("/usr/bin/script");
            if cfg!(target_os = "macos") {
                cmd.arg("-q").arg("/dev/null").arg(exe).args(args.split(' '));
            } else {
                cmd.arg("-qfec").arg(format!("{exe} {args}")).arg("/dev/null");
            }
            let mut c = cmd.env("HOME", &dir).env("PWD", &dir).env("TERM", "xterm-256color").current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
            let mut input = c.stdin.take().unwrap();
            let mut stdout = c.stdout.take().unwrap();
            let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
            std::thread::spawn(move || {
                let mut b = [0u8; 4096];
                while let Ok(k) = stdout.read(&mut b) {
                    if k == 0 || tx.send(b[..k].to_vec()).is_err() {
                        break;
                    }
                }
            });
            // Reads until `r` is done (or 5 s): the lines it gave.
            let read = |r: &mut Reader| {
                let mut got = Vec::new();
                let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
                while !r.done() && std::time::Instant::now() < until {
                    if let Ok(b) = rx.recv_timeout(std::time::Duration::from_millis(50)) {
                        got.extend(r.feed(&b));
                    }
                }
                assert!(r.done(), "{exe}: no prompt; got {got:?}");
                got
            };
            for l in init_block(n, Some(dir.join("gone").to_str().unwrap())).lines() {
                input.write_all(format!("{l}\n").as_bytes()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let mut start = Reader::new(n, None);
            read(&mut start);
            assert!(start.gone && start.ready.is_some(), "{exe}: ready, and the folder to go back to is gone");
            let mut send = |line: String, typed: Option<&str>| {
                let mut r = Reader::new(n, Some(&line));
                input.write_all(line.as_bytes()).unwrap();
                if let Some(t) = typed {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    input.write_all(format!("{t}\n").as_bytes()).unwrap();
                }
                let got = read(&mut r);
                (r.end, got)
            };
            for c in ["cd logs", "export LEVEL=debug", "alias ll='echo ALIAS'", "f() { echo FN; }"] {
                send(run_line(n, c), None);
            }
            let logs = std::fs::canonicalize(dir.join("logs")).unwrap().to_string_lossy().into_owned();
            let (end, got) = send(run_line(n, "echo \"[$LEVEL]\"; ll; f; pwd; [ -t 0 ] && [ -t 1 ] && echo TTY; printf 'no newline'"), None);
            assert_eq!(got, vec!["[debug]".to_string(), "ALIAS".into(), "FN".into(), logs.clone(), "TTY".into(), "no newline".into()], "{exe}");
            assert_eq!(end.unwrap().dir, logs, "{exe}: cd kept");
            let (_, got) = send(run_line(n, "read x; echo \"got:$x\""), Some("hello"));
            assert_eq!(got, vec!["hello", "got:hello"], "{exe}: the terminal echoes what is typed for it");
            let (end, _) = send(run_line(n, "return 3"), None);
            assert_eq!(end.unwrap().code, 3, "{exe}: return");
            let (end, _) = send(end_line(n), None);
            assert_eq!(end.unwrap().dir, logs, "{exe}: where a cut command left it");
            let (_, got) = send(complete_line(n, false, "ngi"), None);
            assert_eq!(got, vec!["nginx/", "nginx-access.log", "nginx-error.log"], "{exe}: files");
            if !exe.ends_with("dash") {
                let (_, got) = send(complete_line(n, true, "ll"), None);
                assert!(got.contains(&"ll".to_string()), "{exe}: an alias is a command: {got:?}");
            }
            drop(input);
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_the_program() {
        assert_eq!(program("docker exec -it b7 sh"), "docker");
        assert_eq!(program("LANG=C sudo /usr/bin/journalctl -f"), "journalctl");
        assert_eq!(program("read -r x; echo got:$x"), "read");
        assert_eq!(program("  "), "input");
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
