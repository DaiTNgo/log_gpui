//! A Log Terminal session end to end on real shells (Unix): Runs, Stop, the
//! forced kill, the shell without marks, nothing starting by itself, and the
//! shell ending with the session. Tasks 3.1, 3.3 of the openspec change
//! `terminal-log-space`.
#![cfg(unix)]

use log_core::terminal::{Control, DisplayCursor, Phase, Terminal, TerminalConfig, TerminalEvent};
use std::time::{Duration, Instant};

struct Session {
    term: Terminal,
    seen: Vec<TerminalEvent>,
    _dir: tempfile::TempDir,
}

fn session(shell: &str, start_now: bool) -> Session {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    // The shell reads its rc files from this HOME, not the user's.
    unsafe { std::env::set_var("HOME", &home) };
    unsafe { std::env::remove_var("ZDOTDIR") };
    let term = Terminal::start(TerminalConfig {
        shell: shell.into(),
        folder: home.canonicalize().unwrap(),
        support_dir: dir.path().join("support"),
        cols: 120,
        rows: 40,
        start_now,
    });
    Session { term, seen: Vec::new(), _dir: dir }
}

impl Session {
    fn wait(&mut self, what: &str, until: impl Fn(&TerminalEvent) -> bool) -> TerminalEvent {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            assert!(Instant::now() < deadline, "timed out waiting for {what}; saw {:?}", self.seen);
            match self.term.events.try_recv() {
                Ok(e) => {
                    self.seen.push(e.clone());
                    if until(&e) {
                        return e;
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    fn run(&mut self, line: &str) -> (Vec<String>, Option<i32>, bool) {
        self.term.send(Control::Submit(line.into()));
        self.wait("the run to start", |e| matches!(e, TerminalEvent::RunStarted { .. }));
        let mut lines = Vec::new();
        loop {
            let e = self.wait("the run to end", |e| matches!(e, TerminalEvent::Lines { .. } | TerminalEvent::RunEnded { .. }));
            match e {
                TerminalEvent::Lines { lines: l, .. } => lines.extend(l),
                TerminalEvent::RunEnded { code, stopped } => return (lines, code, stopped),
                _ => unreachable!(),
            }
        }
    }
}

#[test]
fn a_command_is_a_run_with_its_lines_and_exit() {
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    s.term.send(Control::Submit("echo hello".into()));
    let started = s.wait("the run", |e| matches!(e, TerminalEvent::RunStarted { .. }));
    assert!(matches!(&started, TerminalEvent::RunStarted { command, .. } if command == "echo hello"));
    let lines = s.wait("lines", |e| matches!(e, TerminalEvent::Lines { .. }));
    assert!(matches!(&lines, TerminalEvent::Lines { lines, .. } if lines == &["hello"]));
    let ended = s.wait("the end", |e| matches!(e, TerminalEvent::RunEnded { .. }));
    assert_eq!(ended, TerminalEvent::RunEnded { code: Some(0), stopped: false });
    assert_eq!(s.term.state().phase, Phase::Idle);
    // The next command is a Run of its own.
    let (lines, code, _) = s.run("echo again");
    assert_eq!((lines, code), (vec!["again".to_string()], Some(0)));
}

#[test]
fn stop_is_ctrl_c_and_keeps_the_lines() {
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    s.term.send(Control::Submit("echo before; sleep 30".into()));
    s.wait("the first line", |e| matches!(e, TerminalEvent::Lines { .. }));
    assert_eq!(s.term.state().phase, Phase::Running);
    s.term.send(Control::Stop);
    let ended = s.wait("the end", |e| matches!(e, TerminalEvent::RunEnded { .. }));
    assert_eq!(ended, TerminalEvent::RunEnded { code: Some(130), stopped: true });
    // No `^C` line was made of the terminal's echo.
    let all: Vec<&String> = s
        .seen
        .iter()
        .filter_map(|e| match e {
            TerminalEvent::Lines { lines, .. } => Some(lines),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(all, ["before"]);
}

#[test]
fn a_command_that_ignores_ctrl_c_is_killed_after_two_seconds() {
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    s.term.send(Control::Submit("sh -c 'trap \"\" INT; echo up; sleep 60'".into()));
    s.wait("the line", |e| matches!(e, TerminalEvent::Lines { .. }));
    let t = Instant::now();
    s.term.send(Control::Stop);
    let ended = s.wait("the end", |e| matches!(e, TerminalEvent::RunEnded { .. }));
    assert!(t.elapsed() >= Duration::from_millis(1900), "{:?}", t.elapsed());
    assert!(matches!(ended, TerminalEvent::RunEnded { code: Some(137), stopped: true }), "{ended:?}");
    assert!(s.seen.iter().any(|e| matches!(e, TerminalEvent::Note(n) if n.contains("killed"))));
    // The shell is still ours.
    let (lines, _, _) = s.run("echo alive");
    assert_eq!(lines, ["alive"]);
}

#[test]
fn raw_keys_reach_the_running_program() {
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    s.term.send(Control::Submit("read -k 1 k; echo; echo got:$k".into()));
    s.wait("the run", |e| matches!(e, TerminalEvent::RunStarted { .. }));
    s.term.send(Control::Keys(b"r".to_vec()));
    let mut lines = Vec::new();
    loop {
        match s.wait("lines or end", |e| matches!(e, TerminalEvent::Lines { .. } | TerminalEvent::RunEnded { .. })) {
            TerminalEvent::Lines { lines: l, .. } => lines.extend(l),
            _ => break,
        }
    }
    assert_eq!(lines.last().map(String::as_str), Some("got:r"), "{lines:?}");
}

#[test]
fn nothing_starts_until_the_first_line() {
    let mut s = session("/bin/zsh", false);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(s.term.state().phase, Phase::Stopped);
    assert!(s.term.state().process_id.is_none());
    assert!(s.term.events.try_recv().is_err());
    // The first line starts the shell and runs.
    let (lines, code, _) = s.run("echo first");
    assert_eq!((lines, code), (vec!["first".to_string()], Some(0)));
}

#[test]
fn a_pending_line_is_told_and_ends_with_the_run() {
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    s.term.send(Control::Submit("printf 'Password:'; read -rs p; echo".into()));
    s.wait("the pending line", |e| *e == TerminalEvent::Pending("Password:".into()));
    assert_eq!(s.term.state().pending, "Password:");
    s.term.send(Control::Keys(b"secret\r".to_vec()));
    let ended = s.wait("the end", |e| matches!(e, TerminalEvent::RunEnded { .. }));
    assert!(matches!(ended, TerminalEvent::RunEnded { code: Some(0), .. }));
    assert_eq!(s.term.state().pending, "");
}

#[test]
fn a_shell_without_marks_runs_each_line_on_its_own() {
    // macOS's bash 3.2 has no PS0.
    if !std::path::Path::new("/bin/bash").exists() {
        return;
    }
    let out = std::process::Command::new("/bin/bash").args(["-c", "echo ${BASH_VERSINFO[0]}"]).output().unwrap();
    if String::from_utf8_lossy(&out.stdout).trim() != "3" {
        return;
    }
    let mut s = session("/bin/bash", true);
    s.wait("the note", |e| *e == TerminalEvent::NoMarks);
    s.wait("ready", |e| *e == TerminalEvent::Ready);
    assert!(s.term.state().no_marks);
    let (lines, code, _) = s.run("echo hi; echo there");
    assert_eq!((lines, code), (vec!["hi".to_string(), "there".to_string()], Some(0)));
    // `cd` is kept by the app, `export` is not.
    let dir = tempfile::tempdir().unwrap();
    let want = dir.path().canonicalize().unwrap();
    s.term.send(Control::Submit(format!("cd '{}'", want.display())));
    s.wait("the folder", |e| matches!(e, TerminalEvent::Folder(f) if std::path::Path::new(f) == want));
    let (lines, _, _) = s.run("pwd -P");
    assert_eq!(std::path::PathBuf::from(&lines[0]).canonicalize().unwrap(), want);
    let (_, code, _) = s.run("exit 4");
    assert_eq!(code, Some(4));
    let (lines, _, _) = s.run("echo ${FROM_LINE:-unset}");
    assert_eq!(lines, ["unset"]);
}

#[test]
fn the_shell_ending_is_told_and_the_next_line_starts_it_again() {
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    s.term.send(Control::Submit("exit 3".into()));
    let e = s.wait("the end of the shell", |e| matches!(e, TerminalEvent::ShellExited(_)));
    assert_eq!(e, TerminalEvent::ShellExited(Some(3)));
    assert_eq!(s.term.state().phase, Phase::Stopped);
    let (lines, _, _) = s.run("echo again");
    assert_eq!(lines, ["again"]);
}

#[test]
fn shutting_down_kills_the_shell_and_its_command() {
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    s.term.send(Control::Submit("sleep 123".into()));
    s.wait("the run", |e| matches!(e, TerminalEvent::RunStarted { .. }));
    let shell = s.term.state().process_id.unwrap() as i32;
    s.term.shut_down();
    // Neither the shell nor `sleep` is left.
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        let shell_gone = unsafe { libc::kill(shell, 0) } != 0;
        let left = std::process::Command::new("pgrep").args(["-f", "sleep 123"]).output().unwrap();
        let sleep_gone = String::from_utf8_lossy(&left.stdout).trim().is_empty();
        if shell_gone && sleep_gone {
            break;
        }
        assert!(Instant::now() < until, "left running: shell gone {shell_gone}, sleep gone {sleep_gone}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_source_makes_each_command_a_generation_with_breaks_and_arrival_times() {
    use log_core::live::{LineSource, SourceEvent};
    use log_core::terminal::TerminalSource;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    unsafe { std::env::set_var("HOME", &home) };
    unsafe { std::env::remove_var("ZDOTDIR") };
    let (source, link) = TerminalSource::new(TerminalConfig {
        shell: "/bin/zsh".into(),
        folder: home.canonicalize().unwrap(),
        support_dir: dir.path().join("support"),
        cols: 120,
        rows: 40,
        start_now: true,
    });
    let handle = source.spawn();
    let mut events = Vec::new();
    let mut take_until = |events: &mut Vec<SourceEvent>, what: &str, done: &dyn Fn(&[SourceEvent]) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done(events) {
            assert!(Instant::now() < deadline, "timed out waiting for {what}: {events:?}");
            match handle.events.try_recv() {
                Ok(e) => events.push(e),
                Err(_) => std::thread::sleep(Duration::from_millis(5)),
            }
        }
    };
    take_until(&mut events, "the shell", &|_| link.state().phase == Phase::Idle);
    link.send(Control::Submit("echo one".into()));
    take_until(&mut events, "the end of the first run", &|e| e.iter().filter(|e| matches!(e, SourceEvent::Marker { .. })).count() >= 2);
    link.send(Control::Submit("echo two".into()));
    take_until(&mut events, "the end of the second run", &|e| e.iter().filter(|e| matches!(e, SourceEvent::Marker { .. })).count() >= 4);

    let markers: Vec<(&str, bool)> = events
        .iter()
        .filter_map(|e| match e {
            SourceEvent::Marker { text, starts_generation } => Some((text.as_str(), *starts_generation)),
            _ => None,
        })
        .collect();
    assert!(markers[0].0.starts_with("▶ echo one · ") && markers[0].1);
    assert_eq!(markers[1], ("exit 0", false));
    assert!(markers[2].0.starts_with("▶ echo two · ") && markers[2].1);
    assert_eq!(markers[3], ("exit 0", false));
    let appended: Vec<(&Vec<String>, Option<i64>)> = events
        .iter()
        .filter_map(|e| match e {
            SourceEvent::Append { lines, arrival_ms, .. } => Some((lines, *arrival_ms)),
            _ => None,
        })
        .collect();
    assert_eq!(appended.len(), 2);
    assert_eq!(appended[0].0, &vec!["one".to_string()]);
    assert_eq!(appended[1].0, &vec!["two".to_string()]);
    assert!(appended.iter().all(|(_, at)| at.is_some()));
    // Order: Break, lines, Break.
    let kinds: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            SourceEvent::Marker { .. } => Some("marker"),
            SourceEvent::Append { .. } => Some("append"),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, ["marker", "append", "marker", "marker", "append", "marker"]);
    handle.send(log_core::live::SourceCommand::Close);
}

/// What the shell drew for the screen so far, by a reader of its own.
fn screen(s: &Session, cursor: &mut DisplayCursor) -> String {
    String::from_utf8_lossy(&s.term.link().read_display(cursor)).into_owned()
}

#[test]
fn keys_go_straight_to_the_shell_and_only_the_prompt_reaches_the_screen() {
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    let mut cursor = DisplayCursor::default();
    // The line is typed key by key, as a terminal on screen sends it: the
    // shell's own editor takes it, and Enter runs it.
    for key in "echo marker-$((1+2))".chars() {
        s.term.send(Control::Keys(key.to_string().into_bytes()));
    }
    s.term.send(Control::Keys(b"\r".to_vec()));
    let started = s.wait("the run", |e| matches!(e, TerminalEvent::RunStarted { .. }));
    assert!(matches!(&started, TerminalEvent::RunStarted { command, .. } if command == "echo marker-$((1+2))"), "the command line comes with the C mark: {started:?}");
    let lines = s.wait("the line", |e| matches!(e, TerminalEvent::Lines { .. }));
    assert!(matches!(&lines, TerminalEvent::Lines { lines, .. } if lines == &["marker-3"]));
    s.wait("the end", |e| matches!(e, TerminalEvent::RunEnded { .. }));
    // (`Ready` comes once; the prompt after a run is a clear and the prompt on the screen.)
    std::thread::sleep(Duration::from_millis(500));
    // The screen began again at the prompt before the command and shows what
    // was typed there; the output of the command is not on it.
    let first = screen(&s, &mut DisplayCursor::default());
    assert!(!first.contains("marker-3"), "the output is the log, not the screen: {first:?}");
    let _ = screen(&s, &mut cursor);
    // A reader that is behind gets only what is new.
    assert_eq!(screen(&s, &mut cursor), "");
}

#[test]
fn the_screen_shows_what_was_typed_at_the_prompt_and_starts_over_at_the_next_one() {
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    std::thread::sleep(Duration::from_millis(300));
    let mut cursor = DisplayCursor::default();
    let _ = screen(&s, &mut cursor);
    s.term.send(Control::Keys(b"echo typed-text".to_vec()));
    std::thread::sleep(Duration::from_millis(400));
    let drawn = screen(&s, &mut cursor);
    assert!(drawn.contains("typed-text"), "the shell's echo of the keys is on the screen: {drawn:?}");
    // Backspace is the shell's: its redraw comes through, the line is not the app's.
    s.term.send(Control::Keys(b"\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f\x7f".to_vec()));
    s.term.send(Control::Keys(b"\r".to_vec()));
    s.wait("the run", |e| matches!(e, TerminalEvent::RunStarted { .. }));
    s.wait("the end", |e| matches!(e, TerminalEvent::RunEnded { .. }));
    // (`Ready` comes once; the prompt after a run is a clear and the prompt on the screen.)
    std::thread::sleep(Duration::from_millis(500));
    let again = screen(&s, &mut cursor);
    assert!(again.starts_with("\x1b[H\x1b[2J"), "a new prompt clears the screen first: {again:?}");
    assert!(!again.contains("typed-text"), "{again:?}");
}

#[test]
fn a_stopped_shell_starts_on_enter_and_other_keys_do_nothing() {
    let mut s = session("/bin/zsh", false);
    s.term.send(Control::Keys(b"ls".to_vec()));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(s.term.state().phase, Phase::Stopped);
    s.term.send(Control::Keys(b"\r".to_vec()));
    s.wait("the shell", |e| *e == TerminalEvent::ShellStarted);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
}

#[test]
fn a_shell_without_marks_has_its_line_edited_by_the_app() {
    // macOS's bash 3.2 has no PS0.
    let out = std::process::Command::new("/bin/bash").args(["-c", "echo ${BASH_VERSINFO[0]}"]).output();
    if !out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "3") {
        return;
    }
    let mut s = session("/bin/bash", true);
    s.wait("the note", |e| *e == TerminalEvent::NoMarks);
    s.wait("ready", |e| *e == TerminalEvent::Ready);
    let mut cursor = DisplayCursor::default();
    std::thread::sleep(Duration::from_millis(200));
    assert!(screen(&s, &mut cursor).contains('›'), "the app draws a prompt");
    // A typo, Backspace, an arrow key that is ignored, then Enter.
    s.term.send(Control::Keys(b"echo hix\x7f\x1b[Dt".to_vec()));
    s.term.send(Control::Keys(b"\r".to_vec()));
    let started = s.wait("the run", |e| matches!(e, TerminalEvent::RunStarted { .. }));
    assert!(matches!(&started, TerminalEvent::RunStarted { command, .. } if command == "echo hit"), "{started:?}");
    let lines = s.wait("the line", |e| matches!(e, TerminalEvent::Lines { .. }));
    assert!(matches!(&lines, TerminalEvent::Lines { lines, .. } if lines == &["hit"]), "{lines:?}");
    s.wait("the end", |e| matches!(e, TerminalEvent::RunEnded { .. }));
    s.wait("ready again", |e| *e == TerminalEvent::Ready);
}

#[test]
fn a_key_wakes_the_screen_at_once() {
    // The app shows a key's echo when the core wakes it, not at a tick: the
    // echo of a key must wake the reader within a few tens of milliseconds.
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    std::thread::sleep(Duration::from_millis(500));
    let wake = s.term.link().display_wake();
    while wake.try_recv().is_ok() {}
    let mut took = Vec::new();
    for key in ["a", "b", "c", "d", "e"] {
        let start = Instant::now();
        s.term.send(Control::Keys(key.as_bytes().to_vec()));
        let woke = async_io_block(wake.recv());
        assert!(woke.is_ok(), "the screen was never woken for {key}");
        took.push(start.elapsed());
        std::thread::sleep(Duration::from_millis(100));
        while wake.try_recv().is_ok() {}
    }
    took.sort();
    assert!(took[took.len() / 2] < Duration::from_millis(50), "the echo wakes the screen too late: {took:?}");
}

fn async_io_block<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap().block_on(f)
}

#[test]
fn a_full_screen_program_is_ended_at_once_with_a_note() {
    // The screen of the panel cannot draw it, and ⌃C does not make vim leave:
    // the app ends it when the alternate screen turns on, and says so.
    let mut s = session("/bin/zsh", true);
    s.wait("the first prompt", |e| *e == TerminalEvent::Ready);
    s.term.send(Control::Submit("less /etc/hosts".into()));
    s.wait("the run", |e| matches!(e, TerminalEvent::RunStarted { .. }));
    s.wait("the alternate screen", |e| *e == TerminalEvent::FullScreen(true));
    let note = s.wait("the note", |e| matches!(e, TerminalEvent::Note(_)));
    assert!(matches!(&note, TerminalEvent::Note(n) if n.starts_with("less is a full-screen program: it was ended")), "{note:?}");
    let ended = s.wait("the end", |e| matches!(e, TerminalEvent::RunEnded { .. }));
    assert!(matches!(ended, TerminalEvent::RunEnded { stopped: true, .. }), "{ended:?}");
    // The shell is still ours.
    std::thread::sleep(Duration::from_millis(500));
    s.term.send(Control::Submit("echo after-full-screen".into()));
    let lines = s.wait("its line", |e| matches!(e, TerminalEvent::Lines { lines, .. } if lines.iter().any(|l| l == "after-full-screen")));
    assert!(matches!(lines, TerminalEvent::Lines { .. }));
}
