//! The Terminal's own shell on a Device (headless, `nsh-testing`) over a
//! `FakeRemote`, on a Live Log Space of prod-2 (change terminal-shell-session):
//! - `!` lines run in one shell that keeps its folder, variables and aliases;
//!   the prompt says its folder; what the rc file prints never shows; while
//!   a command runs, Enter sends what is typed to it as its input (echoed by
//!   the Device's terminal, a password not; never kept in ↑↓); a Terminal
//!   Command never runs in it;
//! - Stop is a ⌃C: a program or a loop of the shell it ends leaves the shell
//!   as it was; one that ignores it gets the shell killed, and the next line
//!   starts another in the old folder, saying the rest was lost (also after
//!   `exit`, a lost connection, and with the old folder gone);
//! - Tab completes a `!` line's last word from the Device: a file's or a
//!   command's (an alias too), one name put whole, several shared and listed;
//! - a login shell that is not POSIX (fish): each line runs on its own.
//!
//! Its own test binary: the config folder, the fake and the open path are
//! per process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:03.000 ERROR api first failure\n";

const PROJECT: &str = r#"
[[command]]
name = "where"
about = "Where am I"
run = "pwd; echo [$LEVEL]"

[[command]]
name = "restart"
about = "Restart the api"
run = "systemctl restart api"
"#;

const API: &str = "/var/log/api/api.log";
const RESTARTED: &str = "Shell restarted on prod-2; variables and aliases were lost";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn count(app: &Headless, t: &str) -> usize {
    texts(app).iter().filter(|x| *x == t).count()
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to 6 s for `f`.
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..120 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

/// Runs `q` and waits for its result line: the Device got the command (the
/// fake noted it), then a result line follows the newest echo of `q` (the
/// console draws only the lines in sight: a count of them would not do).
fn run(app: &mut Headless, fake: &FakeRemote, q: &str) {
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", q).unwrap();
    settle(app, 100);
    let before = fake.ran.lock().unwrap().len();
    app.submit("id:term-input").unwrap();
    until(app, &format!("{q} done"), |a| {
        let t = texts(a);
        let Some(at) = t.iter().rposition(|x| x == q) else { return false };
        fake.ran.lock().unwrap().len() > before && !has(a, "running…") && t[at..].iter().any(|x| x.starts_with("ran on prod-2 · ") || x.starts_with("ran · "))
    });
}

/// Starts `q` and waits until the Device runs it (the fake noted it).
fn start(app: &mut Headless, fake: &FakeRemote, q: &str) {
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", q).unwrap();
    settle(app, 100);
    let cmd = q.trim_start_matches('!').to_string();
    app.submit("id:term-input").unwrap();
    until(app, &format!("{q} running"), |a| shows(a, "id:term-stop") && fake.ran.lock().unwrap().iter().any(|r| r == &cmd));
}

/// The field's placeholder says Enter sends what is typed to the command running.
fn feeding(app: &Headless) -> bool {
    app.screen().count("text:input for the running command").unwrap_or(0) > 0
}

/// Types `line` for the command running and presses Enter.
fn answer(app: &mut Headless, line: &str) {
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", line).unwrap();
    settle(app, 100);
    app.submit("id:term-input").unwrap();
}

/// Types `q`, presses Tab, and waits for the field to say `want`.
fn tab(app: &mut Headless, q: &str, want: &str) {
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", q).unwrap();
    settle(app, 100);
    app.press_key("tab").unwrap();
    until(app, &format!("Tab on {q:?} gives {want:?}"), |a| a.screen().input_text("id:term-input") == Ok(Some(want)));
}

/// prod-2, an SSH Device (its Server saved as the Devices dock reads it), and a small Live Window.
fn seed(cfg: &Path) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(cfg).unwrap();
    servers.save_to(&cfg.join("servers.json")).unwrap();
    assert!(Store::load().devices().iter().any(|d| d.name == "prod-2"));
    std::fs::write(cfg.join("settings.tsv"), "liveWindow\t20\n").unwrap();
}

#[test]
fn bang_lines_run_in_a_shell_of_their_own() {
    let root = std::env::temp_dir().join(format!("log_nsh_terminal_shell_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let proj = root.join("shop");
    std::fs::create_dir_all(proj.join("logs")).unwrap();
    std::fs::create_dir_all(proj.join(".logviewer")).unwrap();
    std::fs::write(proj.join(".logviewer/commands.toml"), PROJECT).unwrap();
    let log = proj.join("logs/api.log");
    std::fs::write(&log, LOG).unwrap();
    let cfg = root.join("cfg");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    seed(&cfg);
    let fake = FakeRemote::new();
    fake.put(API, LOG);
    fake.put("/var/log/syslog", "");
    fake.put("/var/log/nginx-access.log", "");
    fake.put("/var/log/nginx-error.log", "");
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(Some(log.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);

    // Follow api.log on prod-2 (a Live Log Space), and open its Terminal.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{API}")).unwrap();
    settle(&mut app, 250);
    app.press("id:pk-follow").unwrap();
    until(&mut app, "live", |a| has(a, "2 lines") && has(a, "Live · prod-2"));
    app.press_key("ctrl+`").unwrap();
    until(&mut app, "the Terminal", |a| shows(a, "id:terminal") && has(a, "prod-2 ›"));

    // ---- One shell: its folder, variables and aliases stay.
    run(&mut app, &fake, "!cd /var/log");
    until(&mut app, "the prompt says the folder", |a| has(a, "prod-2 /var/log ›"));
    run(&mut app, &fake, "!pwd");
    assert!(has(&app, "/var/log"), "{:?}", texts(&app));
    run(&mut app, &fake, "!export LEVEL=debug");
    run(&mut app, &fake, "!echo [$LEVEL]");
    assert!(has(&app, "[debug]"), "{:?}", texts(&app));
    run(&mut app, &fake, "!alias ll='echo ALIAS_OK'");
    run(&mut app, &fake, "!ll");
    assert!(has(&app, "ALIAS_OK"), "{:?}", texts(&app));
    assert_eq!(fake.pipes_started.load(Ordering::SeqCst), 1, "one shell for all of them");
    // What the rc file printed while the shell started never shows.
    assert!(!has(&app, "Welcome to prod-2"), "{:?}", texts(&app));
    // A command that asks: what is typed meanwhile is its input, echoed by
    // the Device's terminal, not kept in ↑↓.
    start(&mut app, &fake, "!read -r x; echo got:$x");
    assert!(feeding(&app), "the field says what Enter does now");
    answer(&mut app, "hello");
    until(&mut app, "the answer was read", |a| has(a, "got:hello") && !shows(a, "id:term-stop"));
    assert!(has(&app, "hello"), "the terminal echoed it: {:?}", texts(&app));
    assert!(!has(&app, "› hello"), "the Terminal did not say it as a line typed: {:?}", texts(&app));
    app.clear("id:term-input").unwrap();
    app.press_key("up").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("!read -r x; echo got:$x")), "the answer is not in ↑↓");
    // A password: asked, never shown.
    start(&mut app, &fake, "!sudo systemctl restart api");
    until(&mut app, "sudo asks", |a| feeding(a) && has(a, "running…"));
    answer(&mut app, "s3cret-pw");
    until(&mut app, "sudo ran it", |a| has(a, "ran: systemctl restart api") && !shows(a, "id:term-stop"));
    assert!(has(&app, "[sudo] password for deploy: "), "{:?}", texts(&app));
    assert!(!texts(&app).iter().any(|t| t.contains("s3cret-pw")), "{:?}", texts(&app));
    // A Terminal Command runs on its own, not in the shell.
    run(&mut app, &fake, "/where");
    assert!(has(&app, "ran: pwd; echo [$LEVEL]"), "it ran through exec: {:?}", texts(&app));
    assert!(!has(&app, "[]"), "{:?}", texts(&app));
    assert!(has(&app, "prod-2 /var/log ›"));
    // A failing command still says its status.
    run(&mut app, &fake, "!cd /var/log && false");
    assert!(has(&app, "exit 1"), "{:?}", texts(&app));

    // ---- Several lines: Shift+Enter breaks the line, Enter runs the block.
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", "!echo block-one").unwrap();
    app.press_key("shift+enter").unwrap();
    app.type_text("id:term-input", "echo block-two").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("!echo block-one\necho block-two")));
    assert!(!fake.ran.lock().unwrap().iter().any(|r| r.contains("block-one")), "nothing ran yet");
    // In several lines ↑ is the caret's: the lines typed before stay where they are.
    app.press_key("up").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("!echo block-one\necho block-two")));
    app.submit("id:term-input").unwrap();
    until(&mut app, "the block ran", |a| has(a, "block-one") && has(a, "block-two") && !shows(a, "id:term-stop"));
    assert!(fake.ran.lock().unwrap().iter().any(|r| r == "echo block-one\necho block-two"), "one command: {:?}", fake.ran.lock().unwrap());
    let t = texts(&app);
    assert!(t.windows(2).any(|w| w[0] == "!echo block-one" && w[1] == "echo block-two"), "the console says the block as typed, a line each: {t:?}");
    // It is in ↑↓ whole.
    app.clear("id:term-input").unwrap();
    app.press_key("up").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("!echo block-one\necho block-two")));
    // A Terminal Command takes one line: it does not run, the field keeps it.
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", "/where").unwrap();
    app.press_key("shift+enter").unwrap();
    app.type_text("id:term-input", "more").unwrap();
    settle(&mut app, 100);
    let ran_before = fake.ran.lock().unwrap().len();
    app.submit("id:term-input").unwrap();
    until(&mut app, "refused", |a| has(a, "A Terminal Command takes one line: put its values after its name, or run shell lines with !"));
    assert_eq!(fake.ran.lock().unwrap().len(), ran_before);
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("/where\nmore")));
    app.clear("id:term-input").unwrap();

    // ---- Stop (a ⌃C): a program it ends leaves the shell as it was.
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", &format!("!tail -f {API}")).unwrap();
    settle(&mut app, 100);
    app.submit("id:term-input").unwrap();
    until(&mut app, "following", |a| has(a, &format!("following {API}")) && shows(a, "id:term-stop"));
    app.press("id:term-stop").unwrap();
    until(&mut app, "stopped", |a| has(a, "Stopped") && !shows(a, "id:term-stop"));
    until(&mut app, "the fake saw the tail interrupted", |_| fake.cancelled.lock().unwrap().iter().any(|c| c == &format!("tail -f {API}")));
    run(&mut app, &fake, "!echo $LEVEL after");
    assert!(has(&app, "debug after"), "{:?}", texts(&app));
    assert!(!has(&app, RESTARTED));
    assert_eq!(fake.pipes_started.load(Ordering::SeqCst), 1);

    // ---- A loop the shell runs itself ends at a ⌃C too: the shell stays.
    start(&mut app, &fake, "!while true; do :; done");
    app.press("id:term-stop").unwrap();
    until(&mut app, "the prompt is back", |a| !shows(a, "id:term-stop") && !has(a, "running…"));
    run(&mut app, &fake, "!echo [$LEVEL] kept");
    assert!(has(&app, "[debug] kept") && !has(&app, RESTARTED), "{:?}", texts(&app));
    assert_eq!(fake.pipes_started.load(Ordering::SeqCst), 1);

    // ---- A program that ignores ⌃C: the shell is killed, the next line starts another.
    start(&mut app, &fake, "!trap '' INT; sleep 600");
    app.press("id:term-stop").unwrap();
    until(&mut app, "the prompt is back", |a| !shows(a, "id:term-stop") && !has(a, "running…"));
    run(&mut app, &fake, "!pwd; echo [$LEVEL]");
    assert_eq!(count(&app, RESTARTED), 1, "{:?}", texts(&app));
    assert!(has(&app, "[]"), "the variable went with the old shell: {:?}", texts(&app));
    assert_eq!(fake.pipes_started.load(Ordering::SeqCst), 2);
    assert!(has(&app, "prod-2 /var/log ›"), "back in its folder: {:?}", texts(&app));

    // ---- `exit`: the next line starts another shell.
    run(&mut app, &fake, "!exit");
    assert!(has(&app, "ended without an exit status"), "{:?}", texts(&app));
    run(&mut app, &fake, "!echo again");
    assert_eq!(count(&app, RESTARTED), 2, "{:?}", texts(&app));

    // ---- The old folder is gone: the new shell starts in the login folder.
    run(&mut app, &fake, "!cd /tmp/x");
    fake.gone.lock().unwrap().insert("/tmp/x".to_string());
    run(&mut app, &fake, "!exit");
    run(&mut app, &fake, "!pwd");
    assert!(has(&app, &format!("{RESTARTED}; /tmp/x no longer exists, started in the login folder")), "{:?}", texts(&app));
    assert!(has(&app, "/home/deploy") && has(&app, "prod-2 ~ ›"), "{:?}", texts(&app));

    // ---- A lost connection: another shell, in the folder it was in.
    run(&mut app, &fake, "!cd /var/log");
    fake.drop_shells();
    settle(&mut app, 100);
    run(&mut app, &fake, "!pwd");
    assert_eq!(count(&app, RESTARTED), 3, "{:?}", texts(&app));
    assert!(has(&app, "prod-2 /var/log ›"), "{:?}", texts(&app));

    // ---- Tab on a `!` line.
    tab(&mut app, "!less sys", "!less syslog ");
    tab(&mut app, "!tail -f /var/lo", "!tail -f /var/log/");
    tab(&mut app, "!less ng", "!less nginx-");
    until(&mut app, "the list", |a| shows(a, "id:term-comp") && has(a, "nginx-access.log") && has(a, "nginx-error.log"));
    app.press_key("down").unwrap();
    settle(&mut app, 100);
    let ran_before = fake.ran.lock().unwrap().len();
    app.press_key("enter").unwrap();
    until(&mut app, "Enter takes the name", |a| a.screen().input_text("id:term-input") == Ok(Some("!less nginx-error.log ")));
    assert!(!shows(&app, "id:term-comp"), "the list closed");
    settle(&mut app, 200);
    assert_eq!(fake.ran.lock().unwrap().len(), ran_before, "Enter on the list runs nothing");
    // Esc closes the list.
    tab(&mut app, "!less ng", "!less nginx-");
    until(&mut app, "the list again", |a| shows(a, "id:term-comp"));
    app.press_key("escape").unwrap();
    until(&mut app, "closed", |a| !shows(a, "id:term-comp"));
    // A command's name, an alias of this shell included.
    tab(&mut app, "!journalc", "!journalctl ");
    run(&mut app, &fake, "!alias tailapi='tail -f /srv/api/app.log'");
    tab(&mut app, "!taila", "!tailapi ");
    // A `/` line completes a Terminal Command, as before.
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", "/res").unwrap();
    settle(&mut app, 150);
    app.press_key("tab").unwrap();
    settle(&mut app, 150);
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("/restart ")));
    // Offline: nothing is asked.
    fake.lose(API);
    until(&mut app, "offline", |a| has(a, "prod-2 is offline"));
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", "!less sys").unwrap();
    settle(&mut app, 100);
    app.press_key("tab").unwrap();
    settle(&mut app, 500);
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("!less sys")));
    assert!(has(&app, "prod-2 /var/log ›"), "the prompt's text stays while offline: {:?}", texts(&app));
    fake.restore(API);
    app.press("id:live-retry").unwrap();
    until(&mut app, "online", |a| !has(a, "prod-2 is offline"));

    // ---- A login shell that is not POSIX: each line runs on its own, said once.
    *fake.login_shell.lock().unwrap() = "fish".to_string();
    fake.drop_shells();
    settle(&mut app, 100);
    run(&mut app, &fake, "!pwd");
    assert!(has(&app, "prod-2's shell (fish) is not supported; each command runs on its own and nothing is kept"), "{:?}", texts(&app));
    assert!(has(&app, "ran: pwd"), "through exec: {:?}", texts(&app));
    run(&mut app, &fake, "!echo still");
    assert_eq!(count(&app, "prod-2's shell (fish) is not supported; each command runs on its own and nothing is kept"), 1);

    let _ = std::fs::remove_dir_all(&root);
}
