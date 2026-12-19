//! The Terminal Log Space (openspec `terminal-log-space`, headless `nsh-testing`):
//! the Open picker's "Terminal…" makes a Log Space whose source is a shell in
//! a pty on this computer; a command typed in its floating panel runs there
//! and its output is the log; Stop, the name, raw keys while a command runs,
//! the panel's open/collapse, and closing the tab ending what runs. Its own
//! test binary: the config folder is per process. macOS or Linux with a
//! `zsh` or `bash` (the pty runs the user's shell).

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

/// Types `line` at the Log Terminal's prompt and presses Enter.
fn run_line(app: &mut Headless, line: &str) {
    app.type_text("id:log-terminal-input", line).unwrap();
    settle(app, 100);
    app.submit("id:log-terminal-input").unwrap();
    settle(app, 200);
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
    until(&mut app, "the shell is up", |a| shows(a, "id:log-terminal-prompt") && !has(a, "Starting the shell…"));

    // ---- A command: its output is the log, and the Log Space is named after it.
    run_line(&mut app, "echo hello-from-the-pty");
    until(&mut app, "the output as a row", |a| has(a, "hello-from-the-pty"));
    until(&mut app, "named after the command", |a| has(a, "echo hello-from-the-pty"));

    // ---- Stop: what runs ends, the Log Space keeps what it printed and says it stopped.
    run_line(&mut app, "sleep 60");
    until(&mut app, "Stop shows while it runs", |a| shows(a, "id:log-terminal-stop"));
    press(&mut app, "log-terminal-stop");
    until(&mut app, "Stop gone once it ended", |a| !shows(a, "id:log-terminal-stop"));
    assert!(has(&app, "hello-from-the-pty"), "the lines of the first Run stay: {:?}", texts(&app));
    until(&mut app, "a Break says it stopped", |a| mentions(a, "stopped"));

    // ---- A program that reads: what is typed goes to it as keys, and the line is not kept in the field.
    run_line(&mut app, "cat");
    until(&mut app, "cat runs", |a| shows(a, "id:log-terminal-stop"));
    app.type_text("id:log-terminal-input", "raw-words").unwrap();
    settle(&mut app, 150);
    app.submit("id:log-terminal-input").unwrap();
    until(&mut app, "cat printed what it was sent", |a| has(a, "raw-words"));
    // ⌃D is the program's: end of input, cat leaves.
    app.press_key("ctrl+d").unwrap();
    until(&mut app, "cat ended on ⌃D", |a| !shows(a, "id:log-terminal-stop"));

    // ---- The button collapses the panel and opens it again; nothing else moves.
    press(&mut app, "live-terminal");
    assert!(!shows(&app, "id:log-terminal"), "collapsed");
    assert!(shows(&app, "id:live-terminal") && has(&app, "hello-from-the-pty"));
    press(&mut app, "live-terminal");
    assert!(shows(&app, "id:log-terminal"), "open again");
    // Normal and maximized sizes: the same panel, kept.
    press(&mut app, "log-terminal-size");
    assert!(shows(&app, "id:log-terminal"));
    press(&mut app, "log-terminal-size");

    // ---- Keys: ⌃` collapses a panel whose field has the focus; Esc only gives the focus back; ⌃` opens it with the focus.
    app.type_text("id:log-terminal-input", "x").unwrap();
    app.clear("id:log-terminal-input").unwrap();
    app.press_key("escape").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:log-terminal"), "Esc leaves the panel open: {:?}", texts(&app));
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:log-terminal"), "⌃` with the focus elsewhere only focuses it: {:?}", texts(&app));
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:log-terminal"), "⌃` with the focus in it collapses it");
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:log-terminal"), "⌃` opens it again");

    // ---- Tab completes the last word with the names the shell's folder has: one name whole, several as a list.
    let comp = root.join("comp");
    std::fs::create_dir_all(comp.join("alpha-dir")).unwrap();
    std::fs::write(comp.join("beta-one.txt"), "").unwrap();
    std::fs::write(comp.join("beta-two.txt"), "").unwrap();
    app.clear("id:log-terminal-input").unwrap();
    app.type_text("id:log-terminal-input", &format!("ls {}/alph", comp.display())).unwrap();
    settle(&mut app, 100);
    app.press_key("tab").unwrap();
    until(&mut app, "one name completes whole", |a| a.screen().input_text("id:log-terminal-input") == Ok(Some(format!("ls {}/alpha-dir/", comp.display()).as_str())));
    app.clear("id:log-terminal-input").unwrap();
    app.type_text("id:log-terminal-input", &format!("ls {}/bet", comp.display())).unwrap();
    settle(&mut app, 100);
    app.press_key("tab").unwrap();
    until(&mut app, "several names open a list", |a| shows(a, "id:log-terminal-comp-0") && shows(a, "id:log-terminal-comp-1"));
    assert_eq!(app.screen().input_text("id:log-terminal-input"), Ok(Some(format!("ls {}/beta-", comp.display()).as_str())), "what they share is put in the line");
    app.press_key("down").unwrap();
    app.press_key("tab").unwrap();
    until(&mut app, "Tab takes the one picked", |a| a.screen().input_text("id:log-terminal-input") == Ok(Some(format!("ls {}/beta-two.txt ", comp.display()).as_str())));
    assert!(!shows(&app, "id:log-terminal-comp-0"), "the list closed");
    app.clear("id:log-terminal-input").unwrap();

    // ---- A line that starts `ssh` to a host no Device has: a chip offers to save it; it opens Add Device and runs nothing more.
    run_line(&mut app, "ssh deploy@nosuch-host.invalid true");
    until(&mut app, "the hint chip", |a| shows(a, "id:log-terminal-ssh-hint"));
    assert!(has(&app, "Save nosuch-host.invalid as an SSH Device"), "{:?}", texts(&app));
    until(&mut app, "ssh ended", |a| !shows(a, "id:log-terminal-stop"));
    press(&mut app, "log-terminal-ssh-hint");
    until(&mut app, "Add Device opens", |a| shows(a, "id:add-dialog"));
    assert!(!shows(&app, "id:log-terminal-ssh-hint"), "the chip is gone once used");
    app.press_key("escape").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:add-dialog"), "Add Device closes without saving: {:?}", texts(&app));
    run_line(&mut app, "ssh deploy@nosuch-host.invalid true");
    settle(&mut app, 500);
    assert!(!shows(&app, "id:log-terminal-ssh-hint"), "offered once per host");

    // ---- Pinned chips: a line typed is pinned, and a chip runs it.
    app.type_text("id:log-terminal-input", "echo pinned-one").unwrap();
    settle(&mut app, 100);
    press(&mut app, "log-terminal-pin-add");
    assert!(shows(&app, "id:log-terminal-pin-0"), "{:?}", texts(&app));
    app.clear("id:log-terminal-input").unwrap();
    press(&mut app, "log-terminal-pin-0");
    until(&mut app, "the chip ran its line", |a| has(a, "pinned-one"));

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
