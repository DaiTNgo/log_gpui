//! The lifecycle of a Terminal Log Space (openspec `terminal-log-space`,
//! tasks 5.1, 5.2, 4.6 and 4.7; headless `nsh-testing`), with a Warm Tab
//! Budget of 0, so a tab left is Dormant at once: an idle shell ends when
//! its tab goes Dormant and the lines stay, a command that runs keeps its
//! tab reading (the Watch sign) and its process alive, the shell starts
//! again where it was on the next line, a file followed joins the Log
//! Space, and quitting ends what runs. Its own test binary: the config
//! folder is per process. Unix only (the pty runs the user's shell).

#![cfg(unix)]

use log_nsh::device::{self, FakeRemote};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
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

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to 15 s for `f`.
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

fn run_line(app: &mut Headless, line: &str) {
    app.type_text("id:log-terminal-screen", &format!("{line}\n")).unwrap();
    settle(app, 100);
    settle(app, 200);
}

fn alive(pid: u32) -> bool {
    std::process::Command::new("kill").arg("-0").arg(pid.to_string()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
}

fn pid_in(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The newest tab's Log Space id.
fn newest_tab(app: &Headless) -> u64 {
    (0..64).rev().find(|n| shows(app, &format!("id:tab-{n}"))).unwrap()
}

fn terminal_space(app: &mut Headless) -> u64 {
    app.press_key("mod+o").unwrap();
    settle(app, 200);
    press(app, "pk-terminal");
    until(app, "the panel", |a| shows(a, "id:log-terminal-screen"));
    newest_tab(app)
}

#[test]
fn a_terminal_log_space_ends_with_its_tab_and_runs_while_a_command_runs() {
    let root = std::env::temp_dir().join(format!("log_nsh_terminal_life_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    // A tab left is Dormant at once.
    std::fs::write(root.join("cfg/settings.tsv"), "warmBudget\t0\n").unwrap();
    // An earlier run of the app (a process id no process has) left a command running: its note, and the process.
    let mut leftover = std::process::Command::new("sleep").arg("300").spawn().unwrap();
    std::fs::create_dir_all(root.join("cfg/terminal-running")).unwrap();
    let note = root.join("cfg/terminal-running/99999999-1.txt");
    std::fs::write(&note, format!("{}\nnpm run dev\n", leftover.id())).unwrap();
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

    // ---- 5.2: the start says which command was left running, with its process id, once.
    until(&mut app, "the note of the command left behind", |a| mentions(a, &format!("npm run dev (process {})", leftover.id())));
    assert!(!note.exists(), "the note is taken away once said");
    let _ = leftover.kill();
    let _ = leftover.wait();

    // ---- Two Terminal Log Spaces; the first runs a command and rests.
    let first = terminal_space(&mut app);
    until(&mut app, "the shell is up", |a| shows(a, "id:log-terminal-screen") && !has(a, "Starting the shell…"));
    let shell_pid_file = root.join("shell.pid");
    run_line(&mut app, &format!("echo marker-one; cd /tmp; echo $$ > {}", shell_pid_file.display()));
    until(&mut app, "the command ended and left its line", |a| has(a, "marker-one") && pid_in(&shell_pid_file).is_some());
    let shell = pid_in(&shell_pid_file).unwrap();
    assert!(alive(shell), "the shell runs");
    let second = terminal_space(&mut app);
    assert_ne!(first, second);

    // ---- 5.1: the idle shell of the tab left ends (Dormant); its lines stay in the cache.
    for _ in 0..100 {
        if !alive(shell) {
            break;
        }
        settle(&mut app, 50);
    }
    assert!(!alive(shell), "an idle shell ends when its tab goes Dormant");

    // ---- 4.6: the tab chosen again shows its lines and says the shell is stopped; the next line starts it where it was.
    press(&mut app, &format!("tab-{first}"));
    until(&mut app, "its lines from the cache", |a| has(a, "marker-one"));
    until(&mut app, "the shell is said to be stopped", |a| mentions(a, "Shell stopped"));
    // Keys other than Enter do nothing to a stopped shell; Enter starts it, and a line is typed once it is up.
    app.type_text("id:log-terminal-screen", "x").unwrap();
    settle(&mut app, 300);
    assert!(mentions(&app, "Shell stopped"), "a key does not start it");
    app.press_key("enter").unwrap();
    until(&mut app, "the shell is up", |a| !mentions(a, "Shell stopped") && !has(a, "Starting the shell…"));
    settle(&mut app, 600);
    run_line(&mut app, "pwd");
    // (/tmp is /private/tmp on macOS.)
    until(&mut app, "the shell started again in the folder it was in", |a| has(a, "/tmp") || has(a, "/private/tmp"));

    // ---- 5.1: a command that runs keeps its tab reading, with the Watch sign, and is not stopped.
    let prog_pid_file = root.join("prog.pid");
    run_line(&mut app, &format!("sh -c 'echo $$ > {}; exec sh -c \"while true; do echo tick; sleep 0.2; done\"'", prog_pid_file.display()));
    until(&mut app, "the program wrote its pid and ticks", |a| pid_in(&prog_pid_file).is_some() && has(a, "tick"));
    let prog = pid_in(&prog_pid_file).unwrap();
    press(&mut app, &format!("tab-{second}"));
    settle(&mut app, 1500);
    assert!(alive(prog), "a running command is not stopped when its tab is left");
    assert!(shows(&app, &format!("id:tab-watch-{first}")), "the tab left shows the Watch sign");
    press(&mut app, &format!("tab-{first}"));
    until(&mut app, "ticks kept coming while it was left", |a| texts(a).iter().filter(|t| *t == "tick").count() > 3);
    press(&mut app, "log-terminal-stop");
    until(&mut app, "stopped", |a| !shows(a, "id:log-terminal-stop"));

    // ---- 4.7: a file followed on this computer joins the Terminal Log Space (Follow other files… on its tab).
    let file = root.join("app.log");
    std::fs::write(&file, "2026-12-08 10:00:01.000 INFO api from-the-file\n").unwrap();
    press(&mut app, "live-terminal");
    assert!(!shows(&app, "id:log-terminal"), "the panel is collapsed");
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    press(&mut app, "pk-start-follow");
    app.type_text("id:pk-input", &format!("{}/", root.display())).unwrap();
    settle(&mut app, 300);
    press(&mut app, "pk-file-app.log");
    press(&mut app, "pk-into");
    press(&mut app, &format!("pk-into-{first}"));
    press(&mut app, "pk-open");
    until(&mut app, "the file's line is in the Terminal Log Space", |a| mentions(a, "from-the-file"));
    assert!(has(&app, "marker-one"), "the Runs' lines are still there: {:?}", texts(&app));
    assert!(shows(&app, "id:live-sources") && shows(&app, "id:live-terminal"), "Sources shows beside the Terminal button now");
    press(&mut app, "live-terminal");
    until(&mut app, "the panel opens again", |a| shows(a, "id:log-terminal-screen"));

    // ---- 5.2: while a command runs a note of it is kept for the next start (a crash leaves it); it goes when the command ends.
    let notes = || -> Vec<String> {
        std::fs::read_dir(root.join("cfg/terminal-running")).into_iter().flatten().flatten().filter(|f| f.file_name().to_string_lossy().starts_with(&format!("{}-", std::process::id()))).map(|f| std::fs::read_to_string(f.path()).unwrap_or_default()).collect()
    };
    assert!(notes().is_empty(), "no note while nothing runs: {:?}", notes());
    let again = root.join("again.pid");
    run_line(&mut app, &format!("sh -c 'echo $$ > {}; exec sleep 300'", again.display()));
    until(&mut app, "it runs", |_| pid_in(&again).is_some());
    let sleeper = pid_in(&again).unwrap();
    until(&mut app, "its note is written (the shell's process id, then the line)", |_| notes().iter().any(|n| n.lines().nth(1).is_some_and(|l| l.contains("exec sleep 300")) && n.lines().next().and_then(|p| p.parse::<u32>().ok()).is_some_and(alive)));
    press(&mut app, "log-terminal-stop");
    until(&mut app, "stopped", |a| !shows(a, "id:log-terminal-stop"));
    until(&mut app, "its note is gone", |_| notes().is_empty());
    assert!(!alive(sleeper), "Stop ended it");
    // (The quit hook itself, `quit_caches`, is not driven by the headless platform: it runs the same `stop_now` as closing a tab.)
}
