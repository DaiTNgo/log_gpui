//! The Terminal's own shell on a [`FakeRemote`](super::FakeRemote) Device,
//! for tests. It speaks the `term_shell` protocol as a shell on a
//! pseudo-terminal does: every line sent is echoed (`\r\n` ends lines), the
//! prompt mark follows each line once the start set it, and a `\x03` is a
//! ⌃C that cuts the command short (no end mark, then the prompt). It runs a
//! handful of commands against a little state of its own (folder,
//! variables, aliases), as a real shell keeps it from one command to the
//! next: `cd`, `pwd`, `export K=V`, `alias k='v'`, `echo` (with `$K`),
//! `printf`, `true`, `false`, `[ … ]`, `read [-r] K` (a line typed for it),
//! `cat` (echoes the lines typed for it until a ⌃C), `sudo <cmd>` (asks for a
//! password, not echoed), `exit`, `tail -f <file>` and `sleep <s>` and
//! `while …` (until a ⌃C), `trap '' INT` (then a ⌃C is ignored: only a kill
//! ends what runs), joined by `&&` or `;`. Any other command prints `ran:
//! <command>`. Each command is noted in
//! [`FakeRemote::ran`](super::FakeRemote::ran), a `tail -f` a ⌃C ended in
//! `cancelled`.

use super::{ExecOut, ShellIn};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// What a fake shell shares with its [`FakeRemote`](super::FakeRemote).
pub(super) struct Shared {
    pub ran: Arc<Mutex<Vec<String>>>,
    pub cancelled: Arc<Mutex<Vec<String>>>,
    pub files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    pub dirs: Arc<Mutex<Vec<String>>>,
    pub gone: Arc<Mutex<HashSet<String>>>,
    pub login: String,
    pub rc_hangs: bool,
    pub name: String,
    pub home: String,
    pub pid: u32,
    pub kill: Arc<AtomicBool>,
}

/// How a command left the shell.
enum Done {
    Code(i32),
    /// A ⌃C cut it (and the function it ran in) short.
    Cut,
    /// `exit`, killed, or its input closed: the shell is gone.
    Gone,
}

/// What comes on the shell's input while a command waits.
enum Got {
    Line(String),
    CtrlC,
    Closed,
}

struct Sh {
    s: Shared,
    out: mpsc::UnboundedSender<ExecOut>,
    input: mpsc::UnboundedReceiver<ShellIn>,
    pending: String,
    nonce: String,
    /// The start set the prompt: it follows each line.
    prompt: bool,
    cwd: String,
    env: HashMap<String, String>,
    alias: HashMap<String, String>,
    /// `trap '' INT` ran: a ⌃C is ignored.
    deaf: bool,
    last: i32,
}

/// Starts the shell on a thread of its own: it reads `input` until
/// `ShellIn::Close`, `exit` or a kill, and its `output` ends with it.
pub(super) fn spawn(s: Shared, out: mpsc::UnboundedSender<ExecOut>, input: mpsc::UnboundedReceiver<ShellIn>) {
    std::thread::spawn(move || {
        if s.login == "fish" {
            let _ = out.send(ExecOut::Stdout(b"LNS-UNSUPPORTED fish\r\n".to_vec()));
            return;
        }
        let cwd = s.home.clone();
        let mut sh = Sh { s, out, input, pending: String::new(), nonce: String::new(), prompt: false, cwd, env: HashMap::new(), alias: HashMap::new(), deaf: false, last: 0 };
        // The rc file's greeting, and its prompt before ours.
        sh.out(&format!("Welcome to {}\r\n$ ", sh.s.name));
        loop {
            match sh.next(true) {
                Got::Line(l) => {
                    if !sh.line(&l) {
                        return;
                    }
                }
                Got::CtrlC => {
                    sh.out("^C\r\n");
                    sh.show_prompt();
                }
                Got::Closed => return,
            }
        }
    });
}

impl Sh {
    fn out(&self, t: &str) {
        let _ = self.out.send(ExecOut::Stdout(t.as_bytes().to_vec()));
    }
    fn mark(&self, what: &str) -> String {
        format!("\u{1e}LNS{}{what}", self.nonce)
    }
    fn end(&self, code: i32) {
        self.out(&format!("\r\n{} {code} {}\t{}\r\n", self.mark("E"), self.cwd, self.s.home));
    }
    fn show_prompt(&self) {
        if self.prompt {
            self.out(&format!("\r\n{}\r\n", self.mark("P")));
        }
    }

    /// The next line (echoed when `echo`, as a terminal does) or ⌃C typed;
    /// waits for one.
    fn next(&mut self, echo: bool) -> Got {
        loop {
            if self.s.kill.load(Ordering::SeqCst) {
                return Got::Closed;
            }
            if let Some(i) = self.pending.find(['\n', '\u{3}']) {
                let c = self.pending.as_bytes()[i];
                let line: String = self.pending.drain(..=i).collect();
                if c == 3 {
                    return Got::CtrlC;
                }
                let line = line.trim_end_matches('\n').to_string();
                if echo {
                    self.out(&format!("{line}\r\n"));
                }
                return Got::Line(line);
            }
            match self.input.try_recv() {
                Ok(ShellIn::Data(b)) => self.pending.push_str(&String::from_utf8_lossy(&b)),
                Ok(ShellIn::Resize(..)) => {}
                Ok(ShellIn::Close) | Err(mpsc::error::TryRecvError::Disconnected) => return Got::Closed,
                Err(mpsc::error::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    /// One line sent to the shell. `false`: it is gone.
    fn line(&mut self, line: &str) -> bool {
        if let Some(rest) = line.strip_prefix("__lnsb_") {
            self.nonce = rest.split("()").next().unwrap_or("").to_string();
            return true;
        }
        if self.nonce.is_empty() {
            return true;
        }
        if let Some(rest) = line.strip_prefix("cd -- ") {
            let (dir, _) = unquote(rest);
            if self.s.gone.lock().unwrap().contains(&dir) {
                self.out(&format!("{}\r\n", self.mark("G")));
            } else {
                self.cwd = dir;
            }
            return true;
        }
        // The start's last line: the ready mark, then the prompt is ours.
        if line.contains(&format!("\\036LNS{}R", self.nonce)) {
            if !self.s.rc_hangs {
                self.out(&format!("{} {}\r\n", self.mark("R"), self.s.pid));
                self.prompt = true;
                self.show_prompt();
            }
            return true;
        }
        if line == format!("__lnse_{}", self.nonce) {
            self.end(self.last);
            self.show_prompt();
            return true;
        }
        if let Some(rest) = line.strip_prefix(&format!("__lns_{} ", self.nonce)) {
            // A block of several lines: its quotes go on to the closing one.
            let mut rest = rest.to_string();
            while (rest.matches('\'').count() - rest.matches("\\'").count()) % 2 == 1 {
                match self.next(true) {
                    Got::Line(l) => {
                        rest.push('\n');
                        rest.push_str(&l);
                    }
                    Got::CtrlC => {
                        self.out("^C\r\n");
                        self.show_prompt();
                        return true;
                    }
                    Got::Closed => return false,
                }
            }
            let (cmd, _) = unquote(&rest);
            match self.run(&cmd) {
                Done::Code(c) => {
                    self.last = c;
                    self.end(c);
                }
                Done::Cut => {
                    self.last = 130;
                    self.out("^C\r\n");
                }
                Done::Gone => return false,
            }
            self.show_prompt();
            return true;
        }
        if let Some(rest) = line.strip_prefix(&format!("__lnsc_{} ", self.nonce)) {
            let (kind, rest) = rest.split_once(' ').unwrap_or((rest, ""));
            let (word, _) = unquote(rest);
            let found = if kind == "c" { self.commands(&word) } else { self.paths(&word) };
            for f in found {
                self.out(&format!("{f}\r\n"));
            }
            self.end(0);
        }
        self.show_prompt();
        true
    }

    fn run(&mut self, cmd: &str) -> Done {
        let cmd = cmd.trim();
        self.s.ran.lock().unwrap().push(cmd.to_string());
        // The lines of a block run one after the other.
        let joined = cmd.replace('\n', "; ");
        let cmd = joined.as_str();
        if cmd.starts_with("while ") {
            return self.wait(cmd, false);
        }
        let mut code = 0;
        for part in cmd.split(" && ") {
            for one in part.split("; ") {
                match self.one(one.trim()) {
                    Done::Code(c) => code = c,
                    other => return other,
                }
            }
            if code != 0 {
                break;
            }
        }
        Done::Code(code)
    }

    fn one(&mut self, cmd: &str) -> Done {
        let (head, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
        if let Some(a) = self.alias.get(head).cloned() {
            return self.one(&format!("{a} {rest}").trim().to_string());
        }
        match head {
            "" | "true" | ":" | "[" => Done::Code(0),
            "false" => Done::Code(1),
            "trap" => {
                self.deaf = rest.starts_with("''") && rest.ends_with("INT");
                Done::Code(0)
            }
            "pwd" => {
                self.out(&format!("{}\r\n", self.cwd));
                Done::Code(0)
            }
            "cd" => {
                let to = if rest.is_empty() { self.s.home.clone() } else { resolve(&self.cwd, &self.s.home, rest) };
                if self.s.gone.lock().unwrap().contains(&to) {
                    self.out(&format!("cd: {rest}: No such file or directory\r\n"));
                    return Done::Code(1);
                }
                self.cwd = to;
                Done::Code(0)
            }
            "export" => {
                if let Some((k, v)) = rest.split_once('=') {
                    self.env.insert(k.to_string(), self.expand(v).replace(['\'', '"'], ""));
                }
                Done::Code(0)
            }
            "alias" => {
                if let Some((k, v)) = rest.split_once('=') {
                    self.alias.insert(k.to_string(), unquote(v).0);
                }
                Done::Code(0)
            }
            "echo" => {
                self.out(&format!("{}\r\n", self.expand(rest).replace(['\'', '"'], "")));
                Done::Code(0)
            }
            "printf" => {
                self.out(&self.expand(rest).replace(['\'', '"'], ""));
                Done::Code(0)
            }
            "read" => {
                let name = rest.trim_start_matches("-r").trim().to_string();
                match self.read_line(true) {
                    Ok(l) => {
                        self.env.insert(name, l);
                        Done::Code(0)
                    }
                    Err(d) => d,
                }
            }
            "cat" => loop {
                match self.read_line(true) {
                    Ok(l) => self.out(&format!("{l}\r\n")),
                    Err(d) => return d,
                }
            },
            "sudo" => {
                self.out(&format!("[sudo] password for {}: ", self.s.home.rsplit('/').next().unwrap_or("")));
                match self.read_line(false) {
                    Ok(_) => {
                        self.out("\r\n");
                        self.one(rest)
                    }
                    Err(d) => d,
                }
            }
            "exit" => Done::Gone,
            "sleep" => self.wait(cmd, false),
            "tail" if rest.starts_with("-f ") => {
                self.out(&format!("following {}\r\n", rest[3..].trim()));
                self.wait(cmd, true)
            }
            _ => {
                self.out(&format!("ran: {cmd}\r\n"));
                Done::Code(0)
            }
        }
    }

    /// A line typed for the command running (echoed when `echo`); a ⌃C
    /// (unless ignored) cuts it short.
    fn read_line(&mut self, echo: bool) -> Result<String, Done> {
        loop {
            match self.next(echo) {
                Got::Line(l) => return Ok(l),
                Got::CtrlC if self.deaf => {}
                Got::CtrlC => return Err(Done::Cut),
                Got::Closed => return Err(Done::Gone),
            }
        }
    }

    /// Runs until a ⌃C (unless ignored) or a kill; lines typed meanwhile
    /// are echoed and dropped.
    fn wait(&mut self, cmd: &str, note: bool) -> Done {
        match self.read_line(true).map(|_| ()) {
            Ok(()) => self.wait(cmd, note),
            Err(Done::Cut) => {
                if note {
                    self.s.cancelled.lock().unwrap().push(cmd.to_string());
                }
                Done::Cut
            }
            Err(d) => d,
        }
    }

    /// `$NAME` replaced by its value (nothing when unset).
    fn expand(&self, t: &str) -> String {
        let mut out = String::new();
        let mut it = t.chars().peekable();
        while let Some(c) = it.next() {
            if c != '$' {
                out.push(c);
                continue;
            }
            let mut name = String::new();
            while let Some(&n) = it.peek() {
                if n.is_ascii_alphanumeric() || n == '_' {
                    name.push(n);
                    it.next();
                } else {
                    break;
                }
            }
            out.push_str(self.env.get(&name).map_or("", String::as_str));
        }
        out
    }

    /// What `<word>*` matches, as a shell's glob gives it: the folder typed,
    /// then each name (folders with `/`); hidden ones only for a word whose
    /// last part starts with `.`; `~/` is the home folder.
    fn paths(&self, word: &str) -> Vec<String> {
        let word = match word.strip_prefix("~/") {
            Some(r) => format!("{}/{r}", self.s.home),
            None => word.to_string(),
        };
        let (typed, prefix) = match word.rfind('/') {
            Some(i) => (word[..=i].to_string(), word[i + 1..].to_string()),
            None => (String::new(), word.clone()),
        };
        let base = if typed.is_empty() { self.cwd.clone() } else { resolve(&self.cwd, &self.s.home, &typed) };
        let base = base.trim_end_matches('/').to_string();
        let mut found: Vec<String> = Vec::new();
        let mut add = |path: &str, dir: bool| {
            let p = path.trim_end_matches('/');
            let Some(i) = p.rfind('/') else { return };
            let (parent, name) = (&p[..i], &p[i + 1..]);
            if parent != base || !name.starts_with(&prefix) || (name.starts_with('.') && !prefix.starts_with('.')) {
                return;
            }
            let f = format!("{typed}{name}{}", if dir { "/" } else { "" });
            if !found.contains(&f) {
                found.push(f);
            }
        };
        for d in self.s.dirs.lock().unwrap().iter() {
            add(d, true);
        }
        for f in self.s.files.lock().unwrap().keys() {
            add(f, false);
        }
        found.sort();
        found
    }

    /// The commands, aliases and builtins whose name starts with `word`.
    fn commands(&self, word: &str) -> Vec<String> {
        let mut v: Vec<String> = ["cat", "cd", "echo", "grep", "journalctl", "less", "ls", "pwd", "tail"].iter().map(|s| s.to_string()).chain(self.alias.keys().cloned()).filter(|c| c.starts_with(word)).collect();
        v.sort();
        v.dedup();
        v
    }
}

/// `cd`'s place for `to` from `cwd`: absolute, `~`, or relative (`..` goes up).
fn resolve(cwd: &str, home: &str, to: &str) -> String {
    let to = to.trim();
    let start = if to == "~" || to.starts_with("~/") {
        format!("{home}/{}", to.trim_start_matches('~').trim_start_matches('/'))
    } else if to.starts_with('/') {
        to.to_string()
    } else {
        format!("{cwd}/{to}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for p in start.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    format!("/{}", parts.join("/"))
}

/// The first shell word of `t` (quoted with `'…'`, `\x` or bare), and what follows it.
pub(super) fn unquote(t: &str) -> (String, &str) {
    let mut out = String::new();
    let mut chars = t.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\'' => {
                for (_, q) in chars.by_ref() {
                    if q == '\'' {
                        break;
                    }
                    out.push(q);
                }
            }
            '\\' => {
                if let Some((_, n)) = chars.next() {
                    out.push(n);
                }
            }
            ' ' => return (out, &t[i + 1..]),
            c => out.push(c),
        }
    }
    (out, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unquotes_a_word() {
        assert_eq!(unquote("'it'\\''s' rest"), ("it's".to_string(), "rest"));
        assert_eq!(unquote("'a b'"), ("a b".to_string(), ""));
    }

    #[test]
    fn resolves_paths() {
        assert_eq!(resolve("/var/log", "/home/u", "nginx"), "/var/log/nginx");
        assert_eq!(resolve("/var/log", "/home/u", ".."), "/var");
        assert_eq!(resolve("/var/log", "/home/u", "~/app"), "/home/u/app");
        assert_eq!(resolve("/var/log", "/home/u", "/tmp/"), "/tmp");
    }
}
