//! The Log Terminal on Windows, end to end on a real PowerShell in ConPTY
//! (openspec change `terminal-log-space`, tasks 1.4 and 1.8): the marks, the
//! command line with the C mark, the keys straight to the shell, a long line
//! staying one log line, Stop, what the screen shows, and the Job Object
//! ending what the shell started.
//!
//! Written without a Windows machine and NOT YET RUN: run it on the Windows
//! Cloud PC with `cargo test --test terminal_windows -- --test-threads=1` and
//! read each failure as a finding (the first one to look at is
//! `a_long_line_is_one_log_line`: ConPTY may break lines at the pty's width).
//! Each test runs once for PowerShell 7 (`pwsh.exe`) and once for Windows
//! PowerShell 5.1 (`powershell.exe`), whichever is on the PATH.
#![cfg(windows)]

use log_core::terminal::{Control, DisplayCursor, Terminal, TerminalConfig, TerminalEvent};
use std::time::{Duration, Instant};

/// PowerShell takes seconds to start (profile, PSReadLine, ConPTY).
const WAIT: Duration = Duration::from_secs(60);

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
}

/// The shells to try: each that is installed.
fn shells() -> Vec<&'static str> {
    ["pwsh.exe", "powershell.exe"].into_iter().filter(|s| on_path(s)).collect()
}

struct Session {
    term: Terminal,
    seen: Vec<TerminalEvent>,
    shell: &'static str,
    _dir: tempfile::TempDir,
}

fn session(shell: &'static str) -> Session {
    let dir = tempfile::tempdir().unwrap();
    let term = Terminal::start(TerminalConfig {
        shell: shell.into(),
        folder: dir.path().to_path_buf(),
        support_dir: dir.path().join("support"),
        cols: 100,
        rows: 8,
        start_now: true,
    });
    Session { term, seen: Vec::new(), shell, _dir: dir }
}

impl Session {
    fn wait(&mut self, what: &str, until: impl Fn(&TerminalEvent) -> bool) -> TerminalEvent {
        let deadline = Instant::now() + WAIT;
        loop {
            assert!(Instant::now() < deadline, "[{}] timed out waiting for {what}; saw {:?}", self.shell, self.seen);
            match self.term.events.try_recv() {
                Ok(e) => {
                    self.seen.push(e.clone());
                    if until(&e) {
                        return e;
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    /// Types `line` key by key, then Enter, as the screen's terminal sends it.
    fn type_line(&self, line: &str) {
        for c in line.chars() {
            self.term.send(Control::Keys(c.to_string().into_bytes()));
        }
        self.term.send(Control::Keys(b"\r".to_vec()));
    }

    /// Runs `line`; its command text, its lines and how it ended.
    fn run(&mut self, line: &str) -> (String, Vec<String>, Option<i32>) {
        self.type_line(line);
        let command = match self.wait("the run to start", |e| matches!(e, TerminalEvent::RunStarted { .. })) {
            TerminalEvent::RunStarted { command, .. } => command,
            _ => unreachable!(),
        };
        let mut lines = Vec::new();
        loop {
            match self.wait("the run to end", |e| matches!(e, TerminalEvent::Lines { .. } | TerminalEvent::RunEnded { .. })) {
                TerminalEvent::Lines { lines: l, .. } => lines.extend(l),
                TerminalEvent::RunEnded { code, .. } => return (command, lines, code),
                _ => unreachable!(),
            }
        }
    }
}

#[test]
fn powershell_gives_marks_the_command_line_and_the_output() {
    for shell in shells() {
        let mut s = session(shell);
        s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
        assert!(!s.term.state().no_marks, "[{shell}] the integration script sent marks");
        let (command, lines, code) = s.run("Write-Output marker-$((1+2))");
        assert_eq!(command, "Write-Output marker-$((1+2))", "[{shell}] the line comes with the C mark");
        assert_eq!(lines, ["marker-3"], "[{shell}] the output is exactly the command's: no prompt, no echo");
        assert_eq!(code, Some(0), "[{shell}]");
        // A failing command: a non-zero code at D.
        let (_, _, code) = s.run("cmd /c exit 3");
        assert_eq!(code, Some(3), "[{shell}]");
    }
}

#[test]
fn a_long_line_is_one_log_line() {
    for shell in shells() {
        let mut s = session(shell);
        s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
        // Wider than the pty (100 columns): ConPTY must not cut it into rows.
        let (_, lines, _) = s.run("Write-Output ('x' * 300)");
        assert_eq!(lines, ["x".repeat(300)], "[{shell}] one line of 300 characters, not rows of the pty's width");
    }
}

#[test]
fn stop_ends_a_running_command_and_the_shell_stays() {
    for shell in shells() {
        let mut s = session(shell);
        s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
        s.type_line("Start-Sleep -Seconds 60");
        s.wait("the run", |e| matches!(e, TerminalEvent::RunStarted { .. }));
        std::thread::sleep(Duration::from_millis(500));
        s.term.send(Control::Stop);
        let ended = s.wait("the end", |e| matches!(e, TerminalEvent::RunEnded { .. }));
        assert!(matches!(ended, TerminalEvent::RunEnded { stopped: true, .. }), "[{shell}] {ended:?}");
        // The shell took the next line (or was started again, with a note).
        let (_, lines, _) = s.run("Write-Output after-stop");
        assert_eq!(lines, ["after-stop"], "[{shell}]");
    }
}

#[test]
fn the_screen_has_the_prompt_and_never_the_output() {
    for shell in shells() {
        let mut s = session(shell);
        s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
        let mut cursor = DisplayCursor::default();
        let _ = s.term.link().read_display(&mut cursor);
        let _ = s.run("Write-Output marker-$((1+2))");
        std::thread::sleep(Duration::from_millis(800));
        let screen = String::from_utf8_lossy(&s.term.link().read_display(&mut cursor)).into_owned();
        assert!(!screen.contains("marker-3"), "[{shell}] the output is the log, not the screen: {screen:?}");
        assert!(screen.contains("PS ") || screen.contains('>'), "[{shell}] the shell's own prompt is on the screen: {screen:?}");
    }
}

#[test]
fn quitting_ends_what_the_shell_started() {
    // `ping` is a native program the Job Object must end with the shell.
    for shell in shells() {
        let mut s = session(shell);
        s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
        s.type_line("ping -n 200 127.0.0.1");
        s.wait("the run", |e| matches!(e, TerminalEvent::RunStarted { .. }));
        s.wait("a line of ping", |e| matches!(e, TerminalEvent::Lines { .. }));
        assert!(ping_running(), "[{shell}] ping runs");
        assert!(s.term.link().stop_now(Duration::from_secs(5)), "[{shell}] the session ended");
        let deadline = Instant::now() + Duration::from_secs(15);
        while ping_running() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(!ping_running(), "[{shell}] the Job Object ended ping with the shell");
    }
}

fn ping_running() -> bool {
    std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq PING.EXE", "/NH"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("ping.exe"))
        .unwrap_or(false)
}

#[test]
fn a_dead_process_is_not_alive_and_ours_is() {
    assert!(log_core::terminal::pty::process_alive(std::process::id()));
    // A process that has ended.
    let mut child = std::process::Command::new("cmd").args(["/c", "exit 0"]).spawn().unwrap();
    let id = child.id();
    child.wait().unwrap();
    assert!(!log_core::terminal::pty::process_alive(id));
}
