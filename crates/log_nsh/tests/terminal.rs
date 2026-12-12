//! The Terminal of a log tab (headless, `nsh-testing`) over a `FakeRemote`:
//! a static file has none; on a Live Log Space ⌃` opens it as a tab of the
//! Bottom View, `/` lists the commands kept by the letters typed, /help,
//! /clear, a project command from `.logviewer/commands.toml`, `!echo` on the
//! chosen Device, the count of new lines, and a command's shortcut. Its own
//! test binary: the config folder, the fake and the open path are per
//! process. Needs the `[patch]` of `.cargo/config.toml`: run
//! `bench/make-qjs-patch.sh` first.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const LOG: &str = "2026-12-08 10:00:01.000 INFO api starting\n\
2026-12-08 10:00:03.000 ERROR api first failure\n";

const PROJECT: &str = r#"
launch = "am start -d myapp://{screen}"

[[command]]
name = "checkout"
args = "<order>"
about = "Place a test order on staging"
run = "curl -s -X POST https://stg-api.internal/checkout -d order={1}"
key = "ctrl+1"

[[command]]
name = "smoke"
about = "Check the api is up"
run = ["!echo smoke ok", "/launch home"]
key = "ctrl+2"
"#;

const MINE: &str = r#"
[[command]]
name = "login"
args = "<user>"
about = "Sign a test user in"
run = "./scripts/login.sh {1}"
"#;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn has_start(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.starts_with(t))
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to 3 s for `f`.
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..60 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

fn typed(app: &mut Headless, q: &str) {
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", q).unwrap();
    settle(app, 150);
}

fn run(app: &mut Headless, q: &str) {
    typed(app, q);
    app.submit("id:term-input").unwrap();
    settle(app, 100);
}

/// One SSH Device, prod-2 (its Server saved as the Devices dock reads it).
fn seed(cfg: &Path) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(cfg).unwrap();
    servers.save_to(&cfg.join("servers.json")).unwrap();
    assert!(Store::load().devices().iter().any(|d| d.name == "prod-2"));
}

#[test]
fn terminal_commands_shell_and_shortcuts() {
    let root = std::env::temp_dir().join(format!("log_nsh_terminal_{}", std::process::id()));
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
    std::fs::write(cfg.join("commands.toml"), MINE).unwrap();
    let fake = FakeRemote::new();
    fake.put("/var/log/api/api.log", LOG);
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(Some(log.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "2 lines"), "{:?}", texts(&app));

    // A static file has no Terminal.
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:terminal") && has(&app, "The Terminal is there on a Live Log Space only"), "{:?}", texts(&app));

    // Follow api.log on prod-2: a Live Log Space.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", "prod-2:/var/log/api/api.log").unwrap();
    settle(&mut app, 250);
    app.press("id:pk-follow").unwrap();
    until(&mut app, "live", |a| has(a, "2 lines") && has(a, "Live · prod-2"));

    // ⌃` opens it as a tab of the Bottom View, saying where ! runs.
    assert!(!shows(&app, "id:terminal"));
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:terminal"), "⌃`: {:?}", texts(&app));
    assert!(has(&app, "prod-2 · ! runs on prod-2 · / for commands"), "{:?}", texts(&app));
    // No head and no grip as a tab, and no ×: the group's buttons split it or dock it.
    assert!(!shows(&app, "id:term-grip") && !shows(&app, "id:term-close") && shows(&app, "id:term-split") && shows(&app, "id:term-dock"));

    // `/` lists every command: built in, the project's, the user's.
    typed(&mut app, "/");
    assert!(shows(&app, "id:term-slash"), "/: {:?}", texts(&app));
    for c in ["launch", "bookmark", "clear", "help", "checkout", "smoke", "login"] {
        assert!(shows(&app, &format!("id:term-cmd-{c}")), "/{c} listed: {:?}", texts(&app));
    }
    // The Live Log Space's files are on prod-2: the project is the one of the
    // Log Space open from this Mac (shop/logs/api.log).
    assert!(has(&app, "Project · .logviewer/commands.toml") && has(&app, "My commands"), "{:?}", texts(&app));
    // Pinning one keeps it above the prompt (and for a restart).
    assert!(!shows(&app, "id:term-pinned-smoke"));
    app.press("id:term-pin-smoke").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:term-pinned-smoke"), "pinned: {:?}", texts(&app));
    assert_eq!(std::fs::read_to_string(cfg.join("pinned-commands.txt")).unwrap(), "smoke\n");
    assert!(shows(&app, "id:term-manage"), "Manage commands… in the / list");
    assert!(has(&app, "⌃1") && has(&app, "⌃L"), "shortcuts shown: {:?}", texts(&app));
    // Letters in order: /chk keeps /checkout alone.
    typed(&mut app, "/chk");
    assert!(shows(&app, "id:term-cmd-checkout") && !shows(&app, "id:term-cmd-clear") && !shows(&app, "id:term-cmd-help"), "{:?}", texts(&app));
    // Enter on a command that takes args completes it instead of running.
    app.submit("id:term-input").unwrap();
    settle(&mut app, 150);
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("/checkout ")));
    assert!(!shows(&app, "id:term-slash"), "the list hides once args are typed");

    // /help lists every command with its key.
    run(&mut app, "/help");
    assert!(has(&app, "/checkout <order> — Place a test order on staging  ⌃1"), "{:?}", texts(&app));
    assert!(has(&app, "/clear — Clear the Terminal  ⌃L"), "{:?}", texts(&app));
    assert!(has(&app, "!<command> — run a shell command on the Device of this Live Log Space"));

    // !echo runs on prod-2; its output streams in, then the count of new lines.
    run(&mut app, "!echo hello there");
    until(&mut app, "echo output", |a| has(a, "hello there"));
    until(&mut app, "the count", |a| texts(a).iter().any(|t| t.starts_with("ran on prod-2 · ") && t.ends_with(" · 0 new lines in prod-2")));
    assert_eq!(fake.ran.lock().unwrap().last().map(String::as_str), Some("echo hello there"));
    // A Static Log Space never grows: nothing to bookmark.
    run(&mut app, "/bookmark");
    assert!(has(&app, "The last command caused no new lines: nothing to bookmark"), "{:?}", texts(&app));

    // A failing command says its exit status.
    run(&mut app, "!false");
    until(&mut app, "exit 1", |a| has(a, "exit 1"));

    // A project command: its step with the args filled in, on the Device.
    settle(&mut app, 700);
    run(&mut app, "/checkout 8816");
    until(&mut app, "checkout ran", |a| has(a, "ran: curl -s -X POST https://stg-api.internal/checkout -d order=8816"));
    assert!(has(&app, "runs curl -s -X POST https://stg-api.internal/checkout -d order=8816"), "{:?}", texts(&app));

    // Unknown commands and plain text say what to do.
    settle(&mut app, 700);
    run(&mut app, "/nope");
    assert!(has(&app, "No command /nope · /help lists them"));
    run(&mut app, "hello");
    assert!(has(&app, "Type / for a command, or ! to run a shell command"));

    // ↑ brings back the lines typed before.
    app.clear("id:term-input").unwrap();
    settle(&mut app, 100);
    app.press_key("up").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("hello")), "history");

    // /clear empties it.
    run(&mut app, "/clear");
    assert!(!has(&app, "hello there") && !has(&app, "/help"), "cleared: {:?}", texts(&app));

    // A line typed with ! can be saved as a command of My commands, named after its first word.
    run(&mut app, "!echo saved");
    until(&mut app, "echo saved", |a| has(a, "saved"));
    app.press("id:term-save-0").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:term-save-form"), "{:?}", texts(&app));
    assert_eq!(app.screen().input_text("id:term-save-name"), Ok(Some("echo")));
    app.press("id:term-save-do").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:term-save-form"));
    let mine = std::fs::read_to_string(cfg.join("commands.toml")).unwrap();
    assert!(mine.contains("name = \"echo\"") && mine.contains("run = \"echo saved\""), "{mine}");
    std::fs::write(cfg.join("commands.toml"), MINE).unwrap();
    settle(&mut app, 700);

    // A shortcut from commands.toml: ⌃2 runs /smoke (a shell step, then /launch with the project's launch).
    app.press_key("ctrl+2").unwrap();
    until(&mut app, "smoke ran", |a| has(a, "smoke ok") && has(a, "▸ Opened home on the test device"));
    assert!(fake.ran.lock().unwrap().iter().any(|c| c == "am start -d myapp://home"), "{:?}", fake.ran.lock().unwrap());
    until(&mut app, "smoke counted", |a| has_start(a, "ran on prod-2 · "));
    // ⌃1: /checkout takes an order, so it waits in the field.
    settle(&mut app, 700);
    app.press_key("ctrl+1").unwrap();
    settle(&mut app, 200);
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("/checkout ")), "⌃1");

    // There is no /server: `!` runs on the Device of the Live Log Space.
    run(&mut app, "/server prod-2");
    assert!(has_start(&app, "No command /server"), "{:?}", texts(&app));

    // ⌘J hides the Bottom View; ⌃` opens it again on the Terminal with what it said.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:terminal"));
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "smoke ok"), "kept: {:?}", texts(&app));

    // Settings › Terminal commands points to the Commands dock, which lists the same commands and follows the files.
    app.press_key("mod+,").unwrap();
    settle(&mut app, 300);
    app.press("id:set-page-cmds").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:set-term-card"), "{:?}", texts(&app));
    app.press("id:set-term-open-dock").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:commands-dock"), "{:?}", texts(&app));
    for c in ["launch", "clear", "checkout", "smoke", "login"] {
        assert!(shows(&app, &format!("id:cmds-row-{c}")), "the dock lists /{c}: {:?}", texts(&app));
    }
    assert!(shows(&app, "id:cmds-set-shop") && shows(&app, "id:cmds-set-Mine"), "grouped by Set: {:?}", texts(&app));
    std::fs::write(cfg.join("commands.toml"), format!("{MINE}\n[[command]]\nname = \"deploy\"\nrun = \"./deploy.sh\"\n")).unwrap();
    until(&mut app, "/deploy shows in the dock", |a| shows(a, "id:cmds-row-deploy"));

    // ✎ opens the Commands tab; what it does is saved as it is typed.
    app.press("id:cmds-edit-login").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:page-command"), "{:?}", texts(&app));
    assert!(has(&app, "in every Project · saved as you type"), "{:?}", texts(&app));
    app.clear("id:cmd-about").unwrap();
    app.type_text("id:cmd-about", "Sign in").unwrap();
    settle(&mut app, 200);
    let mine = std::fs::read_to_string(cfg.join("commands.toml")).unwrap();
    assert!(mine.contains("about = \"Sign in\"") && mine.contains("name = \"deploy\""), "{mine}");

    // + New command lands in My commands, opened in its tab, with Undo in the banner.
    app.press("id:cmds-new").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:cmds-banner") && shows(&app, "id:page-command"), "{:?}", texts(&app));
    assert!(std::fs::read_to_string(cfg.join("commands.toml")).unwrap().contains("my-command"));
    app.press("id:cmds-banner-undo").unwrap();
    settle(&mut app, 200);
    assert!(!std::fs::read_to_string(cfg.join("commands.toml")).unwrap().contains("my-command"));

    // + Add Set makes a named Set used in this Project.
    app.press("id:cmds-add-set").unwrap();
    settle(&mut app, 150);
    app.type_text("id:cmds-add-name", "ops").unwrap();
    settle(&mut app, 150);
    app.press("id:cmds-add-create").unwrap();
    settle(&mut app, 300);
    let set = std::fs::read_to_string(cfg.join("command-sets/ops.toml")).unwrap_or_else(|e| panic!("{e}: {:?} {:?}", app.screen().input_text("id:cmds-add-name"), texts(&app)));
    assert!(set.contains(&proj.display().to_string()), "{set}");
    until(&mut app, "the Set shows", |a| shows(a, "id:cmds-set-ops"));

    let _ = std::fs::remove_dir_all(&root);
}
