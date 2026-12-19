//! The Log Terminal's shells, driven for real in a pty: shell integration
//! (OSC 133, OSC 7) as the app injects it, the stream filter on what comes
//! back, ⌃C, raw keys and the alternate screen. Spike tasks 1.1, 1.2, 1.5, 1.6
//! and 1.7 of the openspec change `terminal-log-space`, on Unix.
//!
//! Each shell runs with a fresh HOME that holds only the rc file the test
//! writes, so the user's own rc files cannot change the outcome.
#![cfg(unix)]

use log_core::terminal::filter::{FilterEvent, StreamFilter};
use log_core::terminal::integration::{self, ShellKind};
use log_core::terminal::pty::PtyProcess;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct Harness {
    pty: PtyProcess,
    filter: StreamFilter,
    events: Vec<FilterEvent>,
    seen: usize,
    _home: tempfile::TempDir,
}

impl Harness {
    /// `rc` is the user's rc file for the shell (`.zshrc` / `.bashrc`).
    fn start(shell: &str, rc: &str) -> Option<Harness> {
        if !Path::new(shell).exists() {
            eprintln!("{shell} is not installed: skipped");
            return None;
        }
        let home = tempfile::tempdir().unwrap();
        let name = match ShellKind::of(shell) {
            ShellKind::Zsh => ".zshrc",
            ShellKind::Bash => ".bash_profile",
            _ => panic!("not a shell this test drives"),
        };
        std::fs::write(home.path().join(name), rc).unwrap();
        let support = home.path().join("support");
        let mut launch = integration::launch(shell, &support).unwrap();
        launch.env.push(("HOME".into(), home.path().to_string_lossy().into_owned()));
        // The user's own ZDOTDIR would hide the test's rc.
        let launch_env_zdotdir = launch.env.iter().any(|(k, _)| k == "LOG_USER_ZDOTDIR");
        assert!(!launch_env_zdotdir, "run this test without ZDOTDIR set");
        let pty = PtyProcess::spawn(&launch, home.path(), 120, 40).unwrap();
        Some(Harness { pty, filter: StreamFilter::new(), events: Vec::new(), seen: 0, _home: home })
    }

    /// The shell with the user's own HOME and rc files, as the app starts it.
    /// Only when `LOG_SPIKE_REAL_HOME` is set: it reads their rc files (and
    /// writes no history: `HISTFILE` is `/dev/null`).
    fn start_real(shell: &str) -> Option<Harness> {
        std::env::var_os("LOG_SPIKE_REAL_HOME")?;
        let home = tempfile::tempdir().unwrap();
        let mut launch = integration::launch(shell, &home.path().join("support")).unwrap();
        launch.env.push(("HISTFILE".into(), "/dev/null".into()));
        let pty = PtyProcess::spawn(&launch, home.path(), 120, 40).unwrap();
        Some(Harness { pty, filter: StreamFilter::new(), events: Vec::new(), seen: 0, _home: home })
    }

    fn pump(&mut self, until: impl Fn(&[FilterEvent]) -> bool, what: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if until(&self.events[self.seen..]) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}; events: {:?}", &self.events[self.seen..]);
            match self.pty.output().try_recv() {
                Ok(bytes) => self.filter.feed(&bytes, &mut self.events),
                Err(async_channel::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(5)),
                Err(async_channel::TryRecvError::Closed) => panic!("the shell ended while waiting for {what}: {:?}", self.events),
            }
        }
    }

    fn wait_prompt(&mut self) {
        self.pump(|e| e.contains(&FilterEvent::PromptStart), "the first prompt");
        self.seen = self.events.len();
    }

    /// Type a line, wait for the command to end; the lines and the exit code.
    fn run(&mut self, line: &str) -> (Vec<String>, Option<i32>) {
        self.seen = self.events.len();
        self.pty.write(format!("{line}\r").as_bytes()).unwrap();
        self.finish()
    }

    fn finish(&mut self) -> (Vec<String>, Option<i32>) {
        self.pump(|e| e.iter().any(|e| matches!(e, FilterEvent::CommandEnd(_))), "the end of the command");
        // The prompt that follows the end.
        self.pump(|e| e.contains(&FilterEvent::PromptStart), "the next prompt");
        let from = self.seen;
        self.seen = self.events.len();
        let new = &self.events[from..];
        let lines = new
            .iter()
            .filter_map(|e| match e {
                FilterEvent::Line(l) => Some(l.clone()),
                _ => None,
            })
            .collect();
        let code = new.iter().find_map(|e| match e {
            FilterEvent::CommandEnd(c) => Some(*c),
            _ => None,
        });
        (lines, code.flatten())
    }
}

fn shells() -> Vec<(&'static str, &'static str)> {
    vec![
        ("/bin/zsh", "PROMPT='%n@%m %~ %# '\nprecmd() { true }\nexport FROM_RC=1\n"),
        // The macOS /bin/bash is 3.2 and gives no marks; Homebrew's or a Linux bash does.
        ("/opt/homebrew/bin/bash", "PS1='\\u@\\h \\w \\$ '\nPROMPT_COMMAND='true'\nexport FROM_RC=1\n"),
        ("/usr/local/bin/bash", "PS1='\\u@\\h \\w \\$ '\nPROMPT_COMMAND='true'\nexport FROM_RC=1\n"),
        ("/usr/bin/bash", "PS1='\\u@\\h \\w \\$ '\nPROMPT_COMMAND='true'\nexport FROM_RC=1\n"),
    ]
}

fn each_shell(test: impl Fn(&str, &mut Harness)) {
    let mut ran = 0;
    for (shell, rc) in shells() {
        if ShellKind::of(shell) == ShellKind::Bash && !bash_has_ps0(shell) {
            continue;
        }
        if let Some(mut h) = Harness::start(shell, rc) {
            h.wait_prompt();
            test(shell, &mut h);
            ran += 1;
        }
    }
    assert!(ran > 0, "no shell to drive");
}

fn bash_has_ps0(shell: &str) -> bool {
    if !Path::new(shell).exists() {
        return false;
    }
    let out = std::process::Command::new(shell).args(["-c", r#"echo "${BASH_VERSINFO[0]} ${BASH_VERSINFO[1]}""#]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.split_whitespace().map(|n| n.parse::<u32>().unwrap_or(0));
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    (major, minor) >= (4, 4)
}

#[test]
fn echo_is_one_line_with_no_prompt_and_no_typed_line() {
    each_shell(|shell, h| {
        let (lines, code) = h.run("echo hi");
        assert_eq!(lines, ["hi"], "{shell}");
        assert_eq!(code, Some(0), "{shell}");
    });
}

#[test]
fn the_rc_file_ran() {
    each_shell(|shell, h| {
        let (lines, _) = h.run("echo rc=$FROM_RC");
        assert_eq!(lines, ["rc=1"], "{shell}");
    });
}

#[test]
fn a_progress_bar_is_its_last_form_and_colours_are_gone() {
    each_shell(|shell, h| {
        let (lines, _) = h.run(r"printf '10%%\r50%%\r100%%\n'");
        assert_eq!(lines, ["100%"], "{shell}");
        let (lines, _) = h.run(r"printf '\033[31mERROR\033[0m db timeout\n'");
        assert_eq!(lines, ["ERROR db timeout"], "{shell}");
    });
}

#[test]
fn the_exit_code_is_seen_at_d() {
    each_shell(|shell, h| {
        let (_, code) = h.run("sh -c 'exit 3'");
        assert_eq!(code, Some(3), "{shell}");
        let (_, code) = h.run("true");
        assert_eq!(code, Some(0), "{shell}");
    });
}

#[test]
fn an_empty_line_ends_no_command() {
    each_shell(|shell, h| {
        h.seen = h.events.len();
        h.pty.write(b"\r").unwrap();
        h.pump(|e| e.contains(&FilterEvent::PromptStart), "the prompt after an empty line");
        assert!(!h.events[h.seen..].iter().any(|e| matches!(e, FilterEvent::CommandEnd(_) | FilterEvent::OutputStart)), "{shell}");
    });
}

#[test]
fn ctrl_c_is_sigint_and_the_exit_is_130() {
    each_shell(|shell, h| {
        h.seen = h.events.len();
        h.pty.write(b"sleep 30\r").unwrap();
        h.pump(|e| e.contains(&FilterEvent::OutputStart), "the start of sleep");
        h.pty.interrupt().unwrap();
        let (lines, code) = h.finish();
        assert_eq!(code, Some(130), "{shell}");
        // The terminal echoes the key as `^C`, as it does in a window.
        assert!(lines.iter().all(|l| l == "^C"), "{shell}: {lines:?}");
    });
}

#[test]
fn the_folder_follows_cd_and_the_shell_keeps_it() {
    each_shell(|shell, h| {
        let dir = tempfile::tempdir().unwrap();
        let want = dir.path().canonicalize().unwrap();
        let (_, _) = h.run(&format!("cd '{}'", want.display()));
        let folders: Vec<&String> = h
            .events
            .iter()
            .filter_map(|e| match e {
                FilterEvent::Folder(f) => Some(f),
                _ => None,
            })
            .collect();
        assert_eq!(PathBuf::from(folders.last().unwrap()).canonicalize().unwrap(), want, "{shell}");
        let (lines, _) = h.run("pwd -P");
        assert_eq!(PathBuf::from(&lines[0]).canonicalize().unwrap(), want, "{shell}");
    });
}

#[test]
fn a_raw_key_reaches_the_program_without_enter() {
    each_shell(|shell, h| {
        h.seen = h.events.len();
        let read = if ShellKind::of(shell) == ShellKind::Zsh { "read -k 1 k" } else { "read -n 1 k" };
        h.pty.write(format!("{read}; echo; echo got:$k\r").as_bytes()).unwrap();
        h.pump(|e| e.contains(&FilterEvent::OutputStart), "the start of read");
        // No Enter after the key.
        h.pty.write(b"r").unwrap();
        let (lines, code) = h.finish();
        assert_eq!(code, Some(0), "{shell}");
        assert_eq!(lines.last().map(String::as_str), Some("got:r"), "{shell}: {lines:?}");
    });
}

#[test]
fn a_question_without_a_newline_is_the_pending_line() {
    each_shell(|shell, h| {
        h.seen = h.events.len();
        h.pty.write(b"printf 'Continue? (y/n) '; read -r a; echo \"a=$a\"\r").unwrap();
        h.pump(|e| e.contains(&FilterEvent::OutputStart), "the start");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !h.filter.pending().contains("(y/n)") {
            assert!(Instant::now() < deadline, "{shell}: pending is {:?}", h.filter.pending());
            if let Ok(bytes) = h.pty.output().try_recv() {
                h.filter.feed(&bytes, &mut h.events);
            } else {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        h.pty.write(b"y\r").unwrap();
        let (lines, _) = h.finish();
        assert!(lines.iter().any(|l| l.starts_with("Continue? (y/n)")), "{shell}: {lines:?}");
        assert_eq!(lines.last().map(String::as_str), Some("a=y"), "{shell}");
    });
}

#[test]
fn the_alternate_screen_is_not_logged() {
    each_shell(|shell, h| {
        let (lines, _) = h.run(r"printf 'before\n\033[?1049hdrawn on the other screen\n\033[?1049lafter\n'");
        assert_eq!(lines, ["before", "after"], "{shell}");
        assert!(h.events.contains(&FilterEvent::FullScreen(true)), "{shell}");
        assert!(h.events.contains(&FilterEvent::FullScreen(false)), "{shell}");
    });
}

#[test]
fn killing_the_foreground_leaves_the_shell() {
    each_shell(|shell, h| {
        h.seen = h.events.len();
        h.pty.write(b"sleep 30\r").unwrap();
        h.pump(|e| e.contains(&FilterEvent::OutputStart), "the start of sleep");
        assert!(h.pty.kill_foreground(), "{shell}");
        let (_, code) = h.finish();
        assert_eq!(code, Some(137), "{shell}");
        let (lines, _) = h.run("echo still here");
        assert_eq!(lines, ["still here"], "{shell}");
    });
}

/// macOS's /bin/bash is 3.2: no `PS0`, so the rc file adds no marks, and the
/// app runs each line on its own (decision D5). It must still start and run.
#[test]
fn bash_3_2_gives_no_marks() {
    let shell = "/bin/bash";
    if !Path::new(shell).exists() || bash_has_ps0(shell) {
        eprintln!("no bash older than 4.4: skipped");
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let launch = integration::launch(shell, &home.path().join("support")).unwrap();
    let mut pty = PtyProcess::spawn(&launch, home.path(), 120, 40).unwrap();
    let mut filter = StreamFilter::new();
    let mut events = Vec::new();
    let until = Instant::now() + Duration::from_secs(2);
    while Instant::now() < until {
        if let Ok(bytes) = pty.output().try_recv() {
            filter.feed(&bytes, &mut events);
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert!(!events.iter().any(|e| matches!(e, FilterEvent::PromptStart | FilterEvent::OutputStart)), "{events:?}");
    // The shell itself is alive and answers.
    pty.write(b"echo alive\r").unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    let mut raw = Vec::new();
    while Instant::now() < until && !String::from_utf8_lossy(&raw).contains("alive\r\n") {
        if let Ok(bytes) = pty.output().try_recv() {
            raw.extend(bytes);
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert!(String::from_utf8_lossy(&raw).contains("alive"), "{}", String::from_utf8_lossy(&raw));
}

/// The user's own zsh (oh-my-zsh, a prompt theme, whatever their rc files
/// load): marks and output are still clean. Run with
/// `LOG_SPIKE_REAL_HOME=1 cargo test -p log_core --test terminal_shell real_home -- --nocapture`.
#[test]
fn real_home_zsh_gives_clean_output() {
    let Some(mut h) = Harness::start_real("/bin/zsh") else {
        eprintln!("LOG_SPIKE_REAL_HOME not set: skipped");
        return;
    };
    h.wait_prompt();
    eprintln!("events before the first prompt were: {:?}", &h.events);
    let (lines, code) = h.run("echo hi");
    assert_eq!((lines, code), (vec!["hi".to_string()], Some(0)));
    let (lines, _) = h.run(r"printf '10%%\r50%%\r100%%\n'");
    assert_eq!(lines, ["100%"]);
    h.seen = h.events.len();
    h.pty.write(b"sleep 30\r").unwrap();
    h.pump(|e| e.contains(&FilterEvent::OutputStart), "sleep");
    h.pty.interrupt().unwrap();
    let (_, code) = h.finish();
    assert_eq!(code, Some(130));
}

/// A real full-screen program: `less` turns the alternate screen on, nothing
/// it draws is logged, and `q` leaves it with the shell still ours.
#[test]
fn less_is_full_screen_and_q_leaves() {
    each_shell(|shell, h| {
        h.seen = h.events.len();
        h.pty.write(b"less /etc/hosts\r").unwrap();
        h.pump(|e| e.contains(&FilterEvent::FullScreen(true)), "the alternate screen");
        assert!(h.filter.full_screen(), "{shell}");
        assert_eq!(h.filter.pending(), "", "{shell}");
        h.pty.write(b"q").unwrap();
        let (lines, code) = h.finish();
        assert_eq!(code, Some(0), "{shell}");
        assert!(lines.is_empty(), "{shell}: {lines:?}");
        assert!(h.events.contains(&FilterEvent::FullScreen(false)), "{shell}");
        let (lines, _) = h.run("echo back");
        assert_eq!(lines, ["back"], "{shell}");
    });
}
