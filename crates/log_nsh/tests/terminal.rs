//! The Terminal of a log tab (headless, `nsh-testing`) over a `FakeRemote`:
//! a static file has none; on a Live Log Space of a Device ⌃` opens it as a
//! tab of the Bottom View, its prompt saying the Device ("prod-2 ›", another
//! Log Space's; "prod-2 is offline" in the hint), `/` lists the commands kept by the letters
//! typed, /help, /clear, a project command from `.logviewer/commands.toml`,
//! `!echo` on the Device, the count of new lines and a press on it, the menus
//! of a pinned command and of the console, the split half that goes with a
//! Log Space without a Device, and a command's shortcut. Its own
//! test binary: the config folder, the fake and the open path are per
//! process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::{Path, PathBuf};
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

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label).filter(|l| !l.is_empty() && !l.starts_with('-')).collect()
}

/// The newest "N new lines in …" link of the console (its test id), if any.
fn last_link(app: &Headless) -> Option<String> {
    (0..300).rev().map(|i| format!("id:term-caused-{i}")).find(|id| shows(app, id))
}

/// Every file under `dir`, with what it holds.
fn files_under(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files_under(&p));
        } else {
            out.push((p.clone(), String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).to_string()));
        }
    }
    out
}

fn log_line(s: u32, msg: &str) -> String {
    format!("2026-12-08 10:{:02}:{:02}.000 INFO api {msg}\n", s / 60, s % 60)
}

/// Two SSH Devices, prod-2 and stg-1 (their Servers saved as the Devices
/// dock reads them), and a small Live Window.
fn seed(cfg: &Path) {
    let mut servers = ServerStore::default();
    for (name, host) in [("prod-2", "10.20.4.12"), ("stg-1", "10.20.9.3")] {
        let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
        servers.save(Server::new(name, host, "deploy", agent)).unwrap();
    }
    std::fs::create_dir_all(cfg).unwrap();
    servers.save_to(&cfg.join("servers.json")).unwrap();
    assert!(Store::load().devices().iter().any(|d| d.name == "prod-2"));
    std::fs::write(cfg.join("settings.tsv"), "liveWindow\t20\n").unwrap();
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
    const API: &str = "/var/log/api/api.log";
    fake.put(API, LOG);
    fake.put("/var/log/web/web.log", LOG);
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(Some(log.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);
    assert!(has(&app, "2 lines"), "{:?}", texts(&app));

    // A static file has no Terminal: ⌃` opens nothing, a Terminal Command's shortcut neither.
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:terminal") && has(&app, "This Log Space has no Device to run commands on"), "{:?}", texts(&app));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:focus") && !shows(&app, "id:bv-tab-term"), "{:?}", texts(&app));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);

    // Follow api.log on prod-2: a Live Log Space.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", "prod-2:/var/log/api/api.log").unwrap();
    settle(&mut app, 250);
    app.press("id:pk-follow").unwrap();
    until(&mut app, "live", |a| has(a, "2 lines") && has(a, "Live · prod-2"));

    // ⌃` opens it as a tab of the Bottom View; no first line of hints.
    assert!(!shows(&app, "id:terminal"));
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:terminal"), "⌃`: {:?}", texts(&app));
    assert!(!texts(&app).iter().any(|t| t.contains("for commands")), "{:?}", texts(&app));
    // The prompt says where `!` runs.
    assert!(has(&app, "prod-2 ›"), "{:?}", texts(&app));
    // No head and no grip as a tab, and no ×: the group's place icon moves it.
    assert!(!shows(&app, "id:term-grip") && !shows(&app, "id:term-close") && shows(&app, "id:term-place") && !shows(&app, "id:term-split") && !shows(&app, "id:term-dock"));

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
    // A right click on the chip opens Run, Edit…, Unpin; the chip stays.
    app.right_click("id:term-pinned-smoke").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Run", "Edit…", "Unpin"]);
    assert!(shows(&app, "id:term-pinned-smoke"));
    app.close_menu().unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:term-pinned-smoke"), "a right click alone does not unpin");
    // Unpin: the chip goes, /smoke is still listed.
    app.right_click("id:term-pinned-smoke").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Unpin").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:term-pinned-smoke") && shows(&app, "id:term-cmd-smoke"), "{:?}", texts(&app));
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
    assert_eq!(last_link(&app), None, "0 new lines is no link");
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

    // The console's menu: no Copy with nothing selected; Copy all takes every line in order; Clear empties it.
    run(&mut app, "/clear");
    run(&mut app, "/checkout 8816");
    until(&mut app, "checkout counted", |a| has_start(a, "ran on prod-2 · "));
    app.right_click("id:term-console").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Copy all", "Clear"]);
    app.choose_menu_item("Copy all").unwrap();
    settle(&mut app, 100);
    let clip = app.screen().clipboard().unwrap_or_default().to_string();
    let clip: Vec<&str> = clip.lines().collect();
    assert_eq!(clip.len(), 4, "{clip:?}");
    assert_eq!(clip[0], "› /checkout 8816");
    assert_eq!(clip[1], "runs curl -s -X POST https://stg-api.internal/checkout -d order=8816");
    assert_eq!(clip[2], "ran: curl -s -X POST https://stg-api.internal/checkout -d order=8816");
    assert!(clip[3].starts_with("ran on prod-2 · "), "{clip:?}");
    app.right_click("id:term-console").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Clear").unwrap();
    settle(&mut app, 150);
    assert!(!has_start(&app, "ran: curl") && !has_start(&app, "ran on prod-2"), "cleared: {:?}", texts(&app));

    // The console is a virtual list: after many commands only the lines near
    // the end are made (the first is out of sight, not built), and Copy all
    // still takes every line.
    for i in 0..30 {
        run(&mut app, &format!("!echo many {i}"));
        // Ran, and counted (the next waits while one runs).
        until(&mut app, "echo many", |a| has(a, &format!("many {i}")) && !has(a, "running…"));
    }
    settle(&mut app, 300);
    assert!(has(&app, "many 29") && !has(&app, "many 0"), "the first lines are not built: {:?}", texts(&app));
    app.right_click("id:term-console").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Copy all").unwrap();
    settle(&mut app, 100);
    let clip = app.screen().clipboard().unwrap_or_default().to_string();
    assert!(clip.lines().any(|l| l == "many 0") && clip.lines().any(|l| l == "many 29"), "{clip}");
    app.right_click("id:term-console").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Clear").unwrap();
    settle(&mut app, 150);

    // "2 new lines in prod-2": a press shows the first of them as the current line.
    settle(&mut app, 700);
    run(&mut app, "!echo go");
    fake.grow(API, &(log_line(5, "caused one") + &log_line(6, "caused two")));
    until(&mut app, "counted", |a| has(a, "2 new lines in prod-2"));
    let link = last_link(&app).expect("a link");
    app.press(&link).unwrap();
    until(&mut app, "the first caused line", |a| has(a, "3 of 4"));
    // Once they all left the Live Window: they are no longer held, the current line stays.
    settle(&mut app, 700);
    let more: String = (10..40).map(|i| log_line(i, &format!("later {i}"))).collect();
    fake.grow(API, &more);
    until(&mut app, "the Live Window", |a| has(a, "api later 39") && !has(a, "api caused one"));
    let at: Vec<String> = texts(&app).into_iter().filter(|t| t.ends_with(" of 20")).collect();
    app.press(&link).unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Those lines are no longer held"), "{:?}", texts(&app));
    assert_eq!(texts(&app).into_iter().filter(|t| t.ends_with(" of 20")).collect::<Vec<_>>(), at);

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

    // The prompt follows the Log Space shown: another one on stg-1, then back.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", "stg-1:/var/log/web/web.log").unwrap();
    settle(&mut app, 250);
    app.press("id:pk-follow").unwrap();
    // A new Log Space opens with its Bottom View hidden: ⌃` shows it on the Terminal.
    until(&mut app, "stg-1", |a| has(a, "Live · stg-1"));
    assert!(!shows(&app, "id:focus"), "hidden at first: {:?}", texts(&app));
    app.press_key("ctrl+`").unwrap();
    until(&mut app, "stg-1's prompt", |a| has(a, "stg-1 ›"));
    app.press("id:tab-2").unwrap();
    // Commands ran in prod-2's own shell: the prompt says its folder (home: `~`).
    until(&mut app, "prod-2's prompt", |a| has(a, "prod-2 ~ ›"));
    // Lost: the name is faint and the hint says so; the prompt's text stays,
    // so the field (and what is typed in it) does not move.
    let field_x = |a: &Headless| a.screen().layout("id:term-input").unwrap().expect("the field").bounds.origin.x.0;
    let before = field_x(&app);
    fake.lose(API);
    until(&mut app, "offline", |a| has(a, "prod-2 is offline"));
    assert!(has(&app, "prod-2 ~ ›"), "{:?}", texts(&app));
    assert_eq!(field_x(&app), before, "the field holds still while offline");
    fake.restore(API);
    app.press("id:live-retry").unwrap();
    fake.grow(API, &log_line(50, "back"));
    until(&mut app, "online", |a| !has(a, "prod-2 is offline") && has(a, "prod-2 ~ ›"));

    // The Terminal in a column on the right: gone on a Log Space without a Device, back on prod-2's.
    app.press("id:term-place").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Split Left", "Split Right", "Open in new window"]);
    app.choose_menu_item("Split Right").unwrap();
    until(&mut app, "on the right", |a| shows(a, "id:bv-col-1 >> id:terminal"));
    app.press("id:tab-1").unwrap();
    until(&mut app, "the static file", |a| has(a, "2 lines"));
    // Its Bottom View is its own: hidden there until ⌘J; shown, no Terminal half.
    assert!(!shows(&app, "id:focus"), "{:?}", texts(&app));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:focus") && !shows(&app, "id:bv-col-1") && !shows(&app, "id:terminal"), "{:?}", texts(&app));
    assert!(std::fs::read_to_string(cfg.join("bottom_view.tsv")).unwrap().contains("col.terminal\t1"), "its place is kept");
    app.press("id:tab-2").unwrap();
    until(&mut app, "split again", |a| shows(a, "id:bv-col-1 >> id:terminal"));
    settle(&mut app, 100);
    app.press("id:bv-col-1 >> id:term-place").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Split Left", "Split Right", "Move to > Focus Tab · Bookmarks · Inspector", "Open in new window"]);
    app.choose_menu_item("Move to > Focus Tab · Bookmarks · Inspector").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:bv-col-1"));

    // ⌘J hides the Bottom View; ⌃` opens it again on the Terminal with what it said.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:terminal"));
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "smoke ok"), "kept: {:?}", texts(&app));

    // Edit… on a pinned command of the Project opens the Commands dock and the command; a built-in's is dim.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    if !shows(&app, "id:terminal") {
        app.press_key("ctrl+`").unwrap();
        settle(&mut app, 150);
    }
    typed(&mut app, "/");
    app.press("id:term-pin-clear").unwrap();
    app.press("id:term-pin-checkout").unwrap();
    settle(&mut app, 150);
    typed(&mut app, "");
    app.right_click("id:term-pinned-clear").unwrap();
    settle(&mut app, 100);
    let items = app.menu().unwrap_or_default();
    assert!(items.iter().any(|e| e.label == "Edit…" && e.disabled), "{:?}", menu(&app));
    app.close_menu().unwrap();
    settle(&mut app, 100);
    app.right_click("id:term-pinned-checkout").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Edit…").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:commands-dock") && shows(&app, "id:page-command"), "{:?}", texts(&app));

    // Nothing typed was written to a file.
    for (f, text) in files_under(&cfg) {
        assert!(!text.contains("hello there"), "{} holds a typed line", f.display());
    }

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

    // A click opens the Commands tab; what it does is saved as it is typed.
    app.press("id:cmds-row-login").unwrap();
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
