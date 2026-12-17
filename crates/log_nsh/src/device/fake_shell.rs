//! The Terminal's own shell on a [`FakeRemote`](super::FakeRemote) Device,
//! for tests: it speaks the `term_shell` protocol (the lines of its start,
//! `__lns_<n> '<command>'`, `__lnsc_<n> p|c '<word>'`) and runs a handful of
//! commands against a little state of its own (folder, variables, aliases),
//! as a real shell keeps it from one command to the next:
//! `cd`, `pwd`, `export K=V`, `alias k='v'`, `echo` (with `$K`), `printf`,
//! `true`, `false`, `cat`, `exit [n]`, `tail -f <file>` (until a Stop),
//! `sleep <s>`, `while true; do :; done` (only a kill ends it), joined by
//! `&&` or `;`. Any other command prints `ran: <command>`. Each command is
//! noted in [`FakeRemote::ran`](super::FakeRemote::ran), a `tail -f` a Stop
//! ended in `cancelled`.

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
    pub interrupt: Arc<AtomicBool>,
    pub kill: Arc<AtomicBool>,
}

/// How a command left the shell.
enum Done {
    Code(i32),
    /// `exit`, or killed: the shell is gone.
    Gone,
}

struct Sh {
    s: Shared,
    out: mpsc::UnboundedSender<ExecOut>,
    nonce: String,
    cwd: String,
    env: HashMap<String, String>,
    alias: HashMap<String, String>,
}

/// Starts the shell on a thread of its own: it reads `input` until
/// `ShellIn::Close`, `exit` or a kill, and its `output` ends with it.
pub(super) fn spawn(s: Shared, out: mpsc::UnboundedSender<ExecOut>, mut input: mpsc::UnboundedReceiver<ShellIn>) {
    std::thread::spawn(move || {
        if s.login == "fish" {
            let _ = out.send(ExecOut::Stdout(b"LNS-UNSUPPORTED fish\n".to_vec()));
            return;
        }
        let cwd = s.home.clone();
        let mut sh = Sh { s, out, nonce: String::new(), cwd, env: HashMap::new(), alias: HashMap::new() };
        let mut buf = String::new();
        loop {
            if sh.s.kill.load(Ordering::SeqCst) {
                return;
            }
            match input.try_recv() {
                Ok(ShellIn::Data(b)) => buf.push_str(&String::from_utf8_lossy(&b)),
                Ok(ShellIn::Resize(..)) => {}
                Ok(ShellIn::Close) | Err(mpsc::error::TryRecvError::Disconnected) => return,
                Err(mpsc::error::TryRecvError::Empty) => {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
            }
            while let Some(i) = buf.find('\n') {
                let line: String = buf.drain(..=i).collect();
                if !sh.line(line.trim_end()) {
                    return;
                }
            }
        }
    });
}

impl Sh {
    fn out(&self, t: &str) {
        let _ = self.out.send(ExecOut::Stdout(t.as_bytes().to_vec()));
    }
    fn err(&self, t: &str) {
        let _ = self.out.send(ExecOut::Stderr(t.as_bytes().to_vec()));
    }
    fn mark(&self, what: &str) -> String {
        format!("\u{1e}LNS{}{what}", self.nonce)
    }
    fn end(&self, code: i32) {
        self.out(&format!("\n{} {code} {}\t{}\n", self.mark("E"), self.cwd, self.s.home));
        self.err(&format!("{}\n", self.mark("X")));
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
                self.out(&format!("{}\n", self.mark("G")));
            } else {
                self.cwd = dir;
            }
            return true;
        }
        // The start's last line: `printf '\036LNS<n>R %s\n' "$$"`.
        if line.contains(&format!("\\036LNS{}R", self.nonce)) {
            if !self.s.rc_hangs {
                self.out(&format!("Welcome to {}\n", self.s.name));
                self.err("no job control in this shell\n");
                self.out(&format!("{} {}\n", self.mark("R"), self.s.pid));
                self.err(&format!("{}\n", self.mark("X")));
            }
            return true;
        }
        if let Some(rest) = line.strip_prefix(&format!("__lns_{} ", self.nonce)) {
            let (cmd, _) = unquote(rest);
            self.s.interrupt.store(false, Ordering::SeqCst);
            return match self.run(&cmd) {
                Done::Code(c) => {
                    self.end(c);
                    true
                }
                Done::Gone => false,
            };
        }
        if let Some(rest) = line.strip_prefix(&format!("__lnsc_{} ", self.nonce)) {
            let (kind, rest) = rest.split_once(' ').unwrap_or((rest, ""));
            let (word, _) = unquote(rest);
            let found = if kind == "c" { self.commands(&word) } else { self.paths(&word) };
            for f in found {
                self.out(&format!("{f}\n"));
            }
            self.end(0);
        }
        true
    }

    fn run(&mut self, cmd: &str) -> Done {
        let cmd = cmd.trim();
        self.s.ran.lock().unwrap().push(cmd.to_string());
        if cmd.starts_with("while ") {
            // Nothing a Stop sends ends it: only a kill.
            while !self.s.kill.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
            return Done::Gone;
        }
        let mut code = 0;
        for part in cmd.split(" && ") {
            for one in part.split("; ") {
                match self.one(one.trim()) {
                    Done::Code(c) => code = c,
                    Done::Gone => return Done::Gone,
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
            "" | "true" | ":" | "cat" => Done::Code(0),
            "false" => Done::Code(1),
            "pwd" => {
                self.out(&format!("{}\n", self.cwd));
                Done::Code(0)
            }
            "cd" => {
                let to = if rest.is_empty() { self.s.home.clone() } else { resolve(&self.cwd, &self.s.home, rest) };
                if self.s.gone.lock().unwrap().contains(&to) {
                    self.err(&format!("cd: {rest}: No such file or directory\n"));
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
                self.out(&format!("{}\n", self.expand(rest).replace(['\'', '"'], "")));
                Done::Code(0)
            }
            "printf" => {
                self.out(&self.expand(rest).replace(['\'', '"'], ""));
                Done::Code(0)
            }
            "exit" => Done::Gone,
            "sleep" => self.wait(cmd, false),
            "tail" if rest.starts_with("-f ") => {
                self.out(&format!("following {}\n", rest[3..].trim()));
                self.wait(cmd, true)
            }
            _ => {
                self.out(&format!("ran: {cmd}\n"));
                Done::Code(0)
            }
        }
    }

    /// Runs until a Stop (status 130) or a kill.
    fn wait(&self, cmd: &str, note: bool) -> Done {
        loop {
            if self.s.kill.load(Ordering::SeqCst) {
                return Done::Gone;
            }
            if self.s.interrupt.swap(false, Ordering::SeqCst) {
                if note {
                    self.s.cancelled.lock().unwrap().push(cmd.to_string());
                }
                return Done::Code(130);
            }
            std::thread::sleep(Duration::from_millis(10));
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
