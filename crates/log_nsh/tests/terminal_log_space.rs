//! The Terminal Log Space (openspec `terminal-log-space`, headless `nsh-testing`):
//! the Open picker's "Terminal…" makes a Log Space whose source is a shell in
//! a pty on this computer; its floating panel is a terminal that shows what
//! the shell draws at its prompt and takes the keys straight to the shell;
//! what a command prints is the log, never the panel's screen. ⌃C, the name,
//! keys while a command runs, Tab (the shell's own), the panel's open and
//! collapse, the ssh hint, and closing the tab ending what runs. Its own test
//! binary: the config folder is per process. macOS or Linux with a `zsh` or
//! `bash` (the pty runs the user's shell).

#![cfg(unix)]

use log_nsh::device::{self, FakeRemote};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::sync::Arc;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn mentions(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.contains(t))
}

/// A command runs: the status row says so ("<line> · running · N lines").
fn running(app: &Headless) -> bool {
    mentions(app, " · running · ")
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to 15 s for `f` (a shell starts and a program runs in it).
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..300 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

fn press(app: &mut Headless, id: &str) {
    app.press(&format!("id:{id}")).unwrap();
    settle(app, 150);
}

/// Types `line` into the panel's screen, as keys, and presses Enter.
fn run_line(app: &mut Headless, line: &str) {
    app.type_text("id:log-terminal-screen", &format!("{line}\n")).unwrap();
    settle(app, 300);
}

fn alive(pid: u32) -> bool {
    std::process::Command::new("kill").arg("-0").arg(pid.to_string()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
}

#[test]
fn a_terminal_log_space_runs_commands_and_their_output_is_the_log() {
    let root = std::env::temp_dir().join(format!("log_nsh_terminal_space_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    device::set_remote(FakeRemote::new() as Arc<dyn device::Remote>);
    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    assert!(!shows(&app, "id:live-terminal"), "no Terminal button on a tab that is not a Terminal Log Space");

    // ---- The Open picker's "Terminal…": a new Log Space, its button and its panel, focused.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:pk-terminal"), "{:?}", texts(&app));
    press(&mut app, "pk-terminal");
    assert!(!shows(&app, "id:picker"));
    until(&mut app, "the panel and the button", |a| shows(a, "id:log-terminal") && shows(a, "id:live-terminal"));
    until(&mut app, "the shell is up", |a| shows(a, "id:log-terminal-screen") && !has(a, "Starting the shell…"));
    settle(&mut app, 500);

    // ---- A command: its output is the log, and the Log Space is named after it.
    run_line(&mut app, "echo hello-from-the-pty");
    until(&mut app, "the output as a row", |a| has(a, "hello-from-the-pty"));
    until(&mut app, "named after the command", |a| has(a, "echo hello-from-the-pty"));

    // ---- ⌃C on the screen ends what runs, as in any terminal (there is no Stop button): the
    // Log Space keeps what it printed and a Break says how it ended (130: SIGINT).
    run_line(&mut app, "sleep 60");
    until(&mut app, "the status says it runs", |a| running(a));
    app.press_key("ctrl+c").unwrap();
    until(&mut app, "⌃C ended it", |a| !running(a));
    assert!(has(&app, "hello-from-the-pty"), "the lines of the first Run stay: {:?}", texts(&app));
    until(&mut app, "a Break says how it ended", |a| mentions(a, "exit 130"));

    // ---- Stop is there while a command runs: ⌃C, and the program is killed if it stays (vim does not leave on ⌃C).
    run_line(&mut app, "sleep 60");
    until(&mut app, "Stop shows while it runs", |a| shows(a, "id:log-terminal-stop"));
    press(&mut app, "log-terminal-stop");
    until(&mut app, "Stop ended it", |a| !running(a) && !shows(a, "id:log-terminal-stop"));
    until(&mut app, "a Break says it was stopped", |a| mentions(a, "stopped"));

    // ---- A full-screen program (less: ⌃C does not make it leave) says so, and Stop ends it.
    run_line(&mut app, "less /etc/hosts");
    until(&mut app, "the panel says a full-screen program runs", |a| mentions(a, "Full-screen program"));
    press(&mut app, "log-terminal-stop");
    until(&mut app, "Stop ended less", |a| !running(a) && !mentions(a, "Full-screen program"));

    // ---- A program that reads: what is typed goes to it as keys.
    run_line(&mut app, "cat");
    until(&mut app, "cat runs", |a| running(a));
    app.type_text("id:log-terminal-screen", "raw-words\n").unwrap();
    until(&mut app, "cat printed what it was sent", |a| has(a, "raw-words"));
    // ⌃D is the program's: end of input, cat leaves.
    app.press_key("ctrl+d").unwrap();
    until(&mut app, "cat ended on ⌃D", |a| !running(a));

    // ---- What a command prints is the log, not the panel's screen: the line typed is on the screen, its output only once (the log's row).
    run_line(&mut app, "echo mark-$((1+2))");
    until(&mut app, "the output row", |a| has(a, "mark-3"));
    settle(&mut app, 500);
    assert_eq!(texts(&app).iter().filter(|t| t.contains("mark-3")).count(), 1, "the output is not drawn on the screen too: {:?}", texts(&app));

    // ---- The button collapses the panel and opens it again; nothing else moves.
    press(&mut app, "live-terminal");
    assert!(!shows(&app, "id:log-terminal"), "collapsed");
    assert!(shows(&app, "id:live-terminal") && has(&app, "hello-from-the-pty"));
    press(&mut app, "live-terminal");
    assert!(shows(&app, "id:log-terminal"), "open again");
    // The panel keeps one size: inside the window, as wide as it is built, the screen three rows high.
    let b = app.screen().layout("id:log-terminal").unwrap().unwrap().bounds;
    assert!(b.origin.x.0 >= 0.0 && b.origin.x.0 + b.size.width.0 <= 1400.0, "the panel stays inside the window: {b:?}");
    let screen = app.screen().layout("id:log-terminal-screen").unwrap().unwrap().bounds;
    assert!(screen.size.height.0 <= 3.0 * 18.0 + 24.0, "the screen is about three rows: {screen:?}");
    assert!(b.size.height.0 < 110.0, "an idle panel is no taller than its screen and its margins: {b:?}");
    assert!(!shows(&app, "id:log-terminal-size"), "no size button");
    assert!(!shows(&app, "id:log-terminal-stop"), "Stop only while a command runs");

    // ---- What is typed at the prompt is drawn by the shell on the screen (not yet run, so it is on no log row); ⌃U is the shell's: it clears the line.
    app.type_text("id:log-terminal-screen", "echo partial-typed").unwrap();
    until(&mut app, "the shell's echo on the screen", |a| mentions(a, "echo partial-typed"));
    assert!(!texts(&app).iter().any(|t| t.contains("▶ echo partial-typed")), "not run");
    app.press_key("ctrl+u").unwrap();
    until(&mut app, "the shell cleared its line", |a| !mentions(a, "echo partial-typed"));

    // A key shows on the screen without waiting for the Live pump's tick
    // (that was ~150 ms: typing felt laggy). The median of a few keys.
    let mut took = Vec::new();
    for (i, word) in ["zq1", "zq2", "zq3", "zq4", "zq5", "zq6", "zq7"].into_iter().enumerate() {
        settle(&mut app, 120 + 7 * i as u64);
        let start = std::time::Instant::now();
        app.type_text("id:log-terminal-screen", word).unwrap();
        while !mentions(&app, word) && start.elapsed() < Duration::from_secs(3) {
            settle(&mut app, 5);
        }
        assert!(mentions(&app, word), "the key never showed: {word}");
        took.push(start.elapsed());
        app.press_key("ctrl+u").unwrap();
        until(&mut app, "the line cleared", |a| !mentions(a, word));
    }
    took.sort();
    eprintln!("echo latency per key: {took:?}");
    // The harness itself adds ~100 ms to what it reads back (the screen is
    // read at its own cadence), so this only catches a slide to much worse;
    // the wake itself is timed in log_core (`a_key_wakes_the_screen_at_once`).
    assert!(took[took.len() / 2] < Duration::from_millis(250), "a key takes too long to show: {took:?}");

    // ---- Keys: Esc is the shell's (the panel stays); ⌃` collapses the panel and opens it with the keys in its screen.
    app.press_key("escape").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:log-terminal"), "Esc goes to the shell and leaves the panel open: {:?}", texts(&app));
    // (zsh waits a moment after Esc for the key that goes with it.)
    settle(&mut app, 800);
    app.press_key("ctrl+u").unwrap();
    settle(&mut app, 300);
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:log-terminal"), "⌃` collapses it");
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 400);
    assert!(shows(&app, "id:log-terminal"), "⌃` opens it again");

    // ---- Tab is the shell's own: it completes the line, and the command runs with the completed name.
    let comp = root.join("comp");
    std::fs::create_dir_all(comp.join("alpha-dir")).unwrap();
    std::fs::write(comp.join("alpha-dir/inside-the-dir.txt"), "").unwrap();
    app.type_text("id:log-terminal-screen", &format!("ls {}/alph", comp.display())).unwrap();
    settle(&mut app, 300);
    app.press_key("tab").unwrap();
    settle(&mut app, 600);
    app.press_key("enter").unwrap();
    until(&mut app, "ls listed the folder Tab completed", |a| has(a, "inside-the-dir.txt"));

    // ---- A line that starts `ssh` to a host no Device has: a chip offers to save it; it opens Add Device and runs nothing more.
    run_line(&mut app, "ssh deploy@nosuch-host.invalid true");
    until(&mut app, "the hint chip", |a| shows(a, "id:log-terminal-ssh-hint"));
    assert!(has(&app, "Save nosuch-host.invalid as an SSH Device"), "{:?}", texts(&app));
    until(&mut app, "ssh ended", |a| !running(a));
    press(&mut app, "log-terminal-ssh-hint");
    until(&mut app, "Add Device opens", |a| shows(a, "id:add-dialog"));
    assert!(!shows(&app, "id:log-terminal-ssh-hint"), "the chip is gone once used");
    app.press_key("escape").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:add-dialog"), "Add Device closes without saving: {:?}", texts(&app));
    run_line(&mut app, "ssh deploy@nosuch-host.invalid true");
    settle(&mut app, 500);
    assert!(!shows(&app, "id:log-terminal-ssh-hint"), "offered once per host");

    // ---- Closing the tab ends the shell and what runs in it (task 5.2).
    let pid_file = root.join("pid");
    run_line(&mut app, &format!("sh -c 'echo $$ > {}; exec sleep 120'", pid_file.display()));
    until(&mut app, "the program wrote its pid", |_| std::fs::read_to_string(&pid_file).is_ok_and(|t| t.trim().parse::<u32>().is_ok()));
    let pid: u32 = std::fs::read_to_string(&pid_file).unwrap().trim().parse().unwrap();
    assert!(alive(pid), "it runs");
    app.press_key("mod+w").unwrap();
    settle(&mut app, 300);
    for _ in 0..100 {
        if !alive(pid) {
            break;
        }
        settle(&mut app, 50);
    }
    assert!(!alive(pid), "closing the tab ended what ran in the Log Terminal");
    assert!(!shows(&app, "id:log-terminal"));
}
