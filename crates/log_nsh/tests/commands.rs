//! Running a Terminal Command from the Commands dock and its Commands tab
//! (headless, `nsh-testing`) over a `FakeRemote`, with no Log Space open: a
//! click edits, a double click runs in the tab's result view on a Device
//! chosen for it ("Run on" when there are several, Esc cancels, a Set's
//! "Runs on" limits the list, none says why), connecting first; Run again
//! keeps the Device; the values a command takes are asked there; a
//! Terminal-only step is skipped; a failing step stops the rest; Stop, and
//! closing the tab, end a step that never ends on the Device too. Then, with
//! a Device tab and a Live Log Space open, a run from the dock writes to
//! neither, and the Terminal still runs its chips on its own Device. A
//! command that asks before running asks in the result view and in the
//! Terminal; one whose Connection Types (Telnet) cannot run commands runs
//! nowhere, its form says so in place of the hidden "Connection Types" row,
//! and it is not offered on SSH Devices. Cancelled, both say "Did not run /x". In the Terminal a command
//! for Telnet Devices only, or of a Set for other Devices, is listed greyed
//! with why, and refused when run; a pin whose values are all optional is
//! typed in the prompt. Its own
//! test binary: the config folder, the fake and the working folder are per
//! process.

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

const MINE: &str = r#"
[[command]]
name = "disk"
about = "Free space"
run = "echo disk ok"

[[command]]
name = "two"
run = ["exit 3", "echo never"]

[[command]]
name = "logs"
args = "<service>"
run = "echo logs {service} on {device}"

[[command]]
name = "restart"
run = ["!echo restarted {user}", "/bookmark restart"]

[[command]]
name = "careful"
run = "echo careful"
ask = true

[[command]]
name = "telnetonly"
run = "echo telnet"
types = ["telnet"]

[[command]]
name = "follow"
run = "tail -f /var/log/api/api.log"

[[command]]
name = "recent"
args = "[n]"
run = "echo recent {n}"
"#;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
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

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label).filter(|l| !l.is_empty() && !l.starts_with('-')).collect()
}

fn click(app: &mut Headless, id: &str) {
    app.press(&format!("id:{id}")).unwrap();
    settle(app, 150);
}

fn double(app: &mut Headless, id: &str) {
    app.press(&format!("id:{id}")).unwrap();
    app.press(&format!("id:{id}")).unwrap();
    settle(app, 150);
}

fn ran(fake: &FakeRemote) -> Vec<String> {
    fake.ran.lock().unwrap().clone()
}

fn status(app: &Headless) -> String {
    let all = texts(app);
    ["Not run yet", "running…", "done · exit 0", "failed", "stopped", "did not run"]
        .iter()
        .find_map(|s| all.iter().find(|t| t.starts_with(s)).cloned())
        .or_else(|| all.iter().find(|t| t.starts_with("connecting to ") || t.starts_with("failed · ")).cloned())
        .unwrap_or_default()
}

/// Three SSH Devices (their Servers saved as the Devices dock reads them).
fn seed(cfg: &Path) {
    let mut servers = ServerStore::default();
    for (name, host) in [("prod-1", "10.20.4.11"), ("prod-2", "10.20.4.12"), ("stg-1", "10.20.9.3")] {
        let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
        servers.save(Server::new(name, host, "deploy", agent)).unwrap();
    }
    std::fs::create_dir_all(cfg).unwrap();
    servers.save_to(&cfg.join("servers.json")).unwrap();
    assert_eq!(Store::load().devices().len(), 3);
    std::fs::write(cfg.join("settings.tsv"), "liveWindow\t20\n").unwrap();
}

#[test]
fn commands_run_from_where_they_are_managed() {
    let root = std::env::temp_dir().join(format!("log_nsh_commands_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let proj = root.join("shop");
    std::fs::create_dir_all(proj.join(".logviewer")).unwrap();
    std::fs::write(proj.join(".logviewer/commands.toml"), "[[command]]\nname = \"pcmd\"\nrun = \"echo project\"\n").unwrap();
    let proj = proj.canonicalize().unwrap();
    let cfg = root.join("cfg");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    // No Log Space opens: the Project is the folder the app starts in.
    std::env::set_current_dir(&proj).unwrap();
    seed(&cfg);
    std::fs::write(cfg.join("commands.toml"), MINE).unwrap();
    let sets = cfg.join("command-sets");
    std::fs::create_dir_all(&sets).unwrap();
    let p = proj.display();
    std::fs::write(sets.join("prod-ops.toml"), format!("projects = [\"{p}\"]\ndevices = [\"prod-1\", \"prod-2\"]\n\n[[command]]\nname = \"pdisk\"\nrun = \"echo p on {{device}}\"\n")).unwrap();
    std::fs::write(sets.join("solo.toml"), format!("projects = [\"{p}\"]\ndevices = [\"stg-1\"]\n\n[[command]]\nname = \"sdisk\"\nrun = \"echo s on {{device}}\"\n")).unwrap();
    std::fs::write(sets.join("nowhere.toml"), format!("projects = [\"{p}\"]\ndevices = [\"gone-1\"]\n\n[[command]]\nname = \"ndisk\"\nrun = \"echo n\"\n")).unwrap();
    let fake = FakeRemote::new();
    const API: &str = "/var/log/api/api.log";
    fake.put(API, LOG);
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1200);

    click(&mut app, "dock-commands");
    until(&mut app, "the Commands dock", |a| shows(a, "id:cmds-row-disk") && shows(a, "id:cmds-row-pdisk"));
    assert!(has(&app, "Click edits · double-click runs"), "{:?}", texts(&app));

    // ---- A click opens the command to edit; nothing runs.
    click(&mut app, "cmds-row-disk");
    assert!(shows(&app, "id:page-command") && shows(&app, "id:cmd-script"), "the form: {:?}", texts(&app));
    assert!(ran(&fake).is_empty());
    // SSH and ADB run commands: the "Connection Types" row offers those two (commands-review 09), and no "runs nowhere" line.
    assert!(shows(&app, "id:cmd-ask") && shows(&app, "id:cmd-types") && !shows(&app, "id:cmd-nowhere"), "{:?}", texts(&app));
    for k in ["ssh", "adb"] {
        assert!(shows(&app, &format!("id:cmd-type-{k}")), "{k}");
    }
    for k in ["serial", "telnet", "browser"] {
        assert!(!shows(&app, &format!("id:cmd-type-{k}")), "{k}");
    }
    assert!(!has(&app, "Runs on"), "no \"Runs on\" for types: {:?}", texts(&app));
    // No ✎ on the row; its menu has no Edit.
    assert!(!shows(&app, "id:cmds-edit-disk"));
    app.right_click("id:cmds-row-disk").unwrap();
    settle(&mut app, 100);
    let items = menu(&app);
    let top: Vec<&str> = items.iter().map(|l| l.split(" > ").next().unwrap_or("")).fold(Vec::new(), |mut v, l| {
        if v.last() != Some(&l) {
            v.push(l);
        }
        v
    });
    assert_eq!(top, vec!["Pin to the Terminal", "Move to another Set…", "Delete"], "{items:?}");
    app.close_menu().unwrap();
    settle(&mut app, 100);
    // The form's switch: the result view, not run yet, with Run.
    click(&mut app, "cmd-view");
    assert!(shows(&app, "id:cmd-result") && shows(&app, "id:cmd-res-run") && status(&app) == "Not run yet", "{:?}", texts(&app));
    click(&mut app, "cmd-view");
    assert!(shows(&app, "id:cmd-script"));
    // A bad name is said in the head: the form does not move, and it stays said
    // while another field is edited (ticket 24, row 1).
    let bounds = |a: &Headless, id: &str| {
        let b = a.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds;
        (b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0)
    };
    let script = bounds(&app, "cmd-script");
    app.clear("id:cmd-name").unwrap();
    app.type_text("id:cmd-name", "bad name").unwrap();
    app.submit("id:cmd-name").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:cmd-bad") && !shows(&app, "id:cmd-note"), "{:?}", texts(&app));
    assert_eq!(bounds(&app, "cmd-script"), script);
    app.type_text("id:cmd-about", "!").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:cmd-bad"), "still said: {:?}", texts(&app));
    app.clear("id:cmd-about").unwrap();
    app.type_text("id:cmd-about", "Free space").unwrap();
    app.clear("id:cmd-name").unwrap();
    app.type_text("id:cmd-name", "disk").unwrap();
    app.submit("id:cmd-name").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:cmd-bad") && shows(&app, "id:cmd-saved") && shows(&app, "id:cmds-row-disk"), "{:?}", texts(&app));
    // Leave the Name field (its blur saves and reloads the dock) before the dock is double-clicked.
    click(&mut app, "cmd-view");
    click(&mut app, "cmd-view");
    settle(&mut app, 300);

    // ---- A double click with three Devices: "Run on" lists them, nothing runs; Esc cancels.
    double(&mut app, "cmds-row-disk");
    until(&mut app, "Run on", |a| shows(a, "id:cmd-pick"));
    for d in ["prod-1", "prod-2", "stg-1"] {
        assert!(shows(&app, &format!("id:cmd-pick-{d}")), "{d}: {:?}", texts(&app));
    }
    assert!(shows(&app, "id:cmd-result") && ran(&fake).is_empty());
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    // It says so as the Terminal does, not "Not run yet" (commands-review 14).
    assert!(!shows(&app, "id:cmd-pick") && ran(&fake).is_empty() && status(&app) == "did not run" && has(&app, "Did not run /disk"), "{:?}", texts(&app));

    // ---- Chosen: stg-1 is not connected, so it connects (no Device tab), then runs; the result shows here.
    double(&mut app, "cmds-row-disk");
    until(&mut app, "Run on", |a| shows(a, "id:cmd-pick"));
    click(&mut app, "cmd-pick-stg-1");
    until(&mut app, "disk ran", |a| has(a, "disk ok") && status(a) == "done · exit 0");
    assert!(has(&app, "echo disk ok") && has(&app, "on stg-1"), "{:?}", texts(&app));
    assert_eq!(ran(&fake), vec!["echo disk ok"]);
    assert!(!shows(&app, "id:tab-page-device-stg-1"), "no Device tab");

    // ---- Run again: on stg-1 without asking.
    click(&mut app, "cmd-res-again");
    until(&mut app, "again", |a| ran(&fake).len() == 2 && status(a) == "done · exit 0");
    assert!(!shows(&app, "id:cmd-pick"));
    // A double click in the dock asks again; "Run on" lies over the output (ticket 24, row 2).
    let console = bounds(&app, "cmd-res-console");
    double(&mut app, "cmds-row-disk");
    until(&mut app, "asked again", |a| shows(a, "id:cmd-pick"));
    assert_eq!(bounds(&app, "cmd-res-console"), console);
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    assert_eq!(ran(&fake).len(), 2);
    // Cancelled after a run: its lines stay, then "Did not run /disk"; Run (not Run again) asks as before.
    assert!(has(&app, "disk ok") && has(&app, "Did not run /disk") && status(&app) == "did not run" && shows(&app, "id:cmd-res-run"), "{:?}", texts(&app));
    // The Device in the first line changes it: chosen, it does not run (nor says it did not); Run runs there.
    let said = texts(&app).iter().filter(|t| *t == "Did not run /disk").count();
    click(&mut app, "cmd-res-dev");
    assert!(shows(&app, "id:cmd-pick"));
    click(&mut app, "cmd-pick-prod-1");
    assert!(!shows(&app, "id:cmd-pick") && ran(&fake).len() == 2);
    assert_eq!(texts(&app).iter().filter(|t| *t == "Did not run /disk").count(), said);
    click(&mut app, "cmd-res-run");
    until(&mut app, "on prod-1", |a| ran(&fake).len() == 3 && has(a, "on prod-1") && status(a) == "done · exit 0");

    // ---- Edit, then Run from the form: the result view, the script as changed.
    click(&mut app, "cmd-view");
    app.clear("id:cmd-script").unwrap();
    app.type_text("id:cmd-script", "echo edited").unwrap();
    settle(&mut app, 200);
    click(&mut app, "cmd-try");
    until(&mut app, "edited ran", |a| has(a, "edited") && status(a) == "done · exit 0");
    assert!(!has(&app, "disk ok"), "the run before is replaced");
    assert_eq!(ran(&fake).last().map(String::as_str), Some("echo edited"));
    // The switch goes back and forth; the last result stays.
    click(&mut app, "cmd-view");
    assert!(shows(&app, "id:cmd-script") && !has(&app, "edited"));
    click(&mut app, "cmd-view");
    assert!(has(&app, "edited"));
    // Copy all: each step's command line, then what it printed.
    app.right_click("id:cmd-res-console").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Copy all"]);
    app.choose_menu_item("Copy all").unwrap();
    settle(&mut app, 100);
    assert_eq!(app.screen().clipboard(), Some("$ echo edited\nedited"));

    // ---- A Set on prod-1 and prod-2: only those are listed, the connected one first.
    double(&mut app, "cmds-row-pdisk");
    until(&mut app, "Run on", |a| shows(a, "id:cmd-pick"));
    assert!(shows(&app, "id:cmd-pick-prod-1") && shows(&app, "id:cmd-pick-prod-2") && !shows(&app, "id:cmd-pick-stg-1"), "{:?}", texts(&app));
    // prod-2 cannot be reached: the error, and nothing runs.
    fake.set_down(true);
    let before = ran(&fake).len();
    click(&mut app, "cmd-pick-prod-2");
    until(&mut app, "the connection failed", |a| status(a) == "failed" && has(a, "Could not connect to prod-2: Network is unreachable"));
    assert_eq!(ran(&fake).len(), before);
    // Back up: Run again connects and runs on prod-2.
    fake.set_down(false);
    click(&mut app, "cmd-res-again");
    until(&mut app, "pdisk ran", |a| has(a, "p on prod-2") && status(a) == "done · exit 0");

    // ---- A Set on stg-1 alone: it runs there without asking ({device} filled in).
    double(&mut app, "cmds-row-sdisk");
    until(&mut app, "sdisk ran", |a| has(a, "s on stg-1"));
    assert!(!shows(&app, "id:cmd-pick"));
    // ---- A Set on a Device not saved: nothing runs, the result says why.
    let before = ran(&fake).len();
    double(&mut app, "cmds-row-ndisk");
    until(&mut app, "no Device", |a| has(a, "nowhere runs only on gone-1: no such Device to run on"));
    assert_eq!(ran(&fake).len(), before);

    // ---- A command that takes a value: asked in the result view; Esc runs nothing.
    double(&mut app, "cmds-row-logs");
    until(&mut app, "Run on", |a| shows(a, "id:cmd-pick"));
    click(&mut app, "cmd-pick-stg-1");
    until(&mut app, "asked", |a| shows(a, "id:cmd-res-args"));
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:cmd-res-args") && ran(&fake).len() == before && status(&app) == "did not run" && has(&app, "Did not run /logs"), "{:?}", texts(&app));
    click(&mut app, "cmd-res-run");
    until(&mut app, "asked", |a| shows(a, "id:cmd-res-args"));
    // Enter with no value: it says which one it needs, and nothing runs.
    app.submit("id:cmd-res-args").unwrap();
    until(&mut app, "the value is needed", |a| status(a) == "failed" && has(a, "/logs needs <service>: /logs <service> · nothing ran"));
    assert_eq!(ran(&fake).len(), before);
    // Run again asks once more (no value was kept).
    click(&mut app, "cmd-res-again");
    until(&mut app, "asked", |a| shows(a, "id:cmd-res-args"));
    app.type_text("id:cmd-res-args", "api").unwrap();
    app.submit("id:cmd-res-args").unwrap();
    until(&mut app, "logs ran", |a| has(a, "logs api on stg-1"));
    // Run again keeps the value.
    click(&mut app, "cmd-res-again");
    until(&mut app, "logs again", |_| ran(&fake).iter().filter(|c| *c == "echo logs api on stg-1").count() == 2);
    assert!(!shows(&app, "id:cmd-res-args"));

    // ---- /bookmark is skipped with a note ({user} filled in).
    double(&mut app, "cmds-row-restart");
    until(&mut app, "Run on", |a| shows(a, "id:cmd-pick"));
    click(&mut app, "cmd-pick-stg-1");
    until(&mut app, "restart ran", |a| has(a, "restarted deploy") && has(a, "Skipped /bookmark: only in a Log Space's Terminal"));
    assert_eq!(status(&app), "done · exit 0");

    // ---- A step that fails stops the rest.
    double(&mut app, "cmds-row-two");
    until(&mut app, "Run on", |a| shows(a, "id:cmd-pick"));
    click(&mut app, "cmd-pick-stg-1");
    until(&mut app, "two failed", |a| status(a) == "failed · exit 3");
    assert!(!ran(&fake).iter().any(|c| c == "echo never"), "{:?}", ran(&fake));

    // ---- Ask before running: "Run /careful on stg-1?" after "Run on"; Esc runs nothing.
    let before = ran(&fake).len();
    double(&mut app, "cmds-row-careful");
    until(&mut app, "Run on", |a| shows(a, "id:cmd-pick"));
    click(&mut app, "cmd-pick-stg-1");
    until(&mut app, "asked", |a| shows(a, "id:cmd-res-confirm"));
    assert!(has(&app, "on stg-1?") && ran(&fake).len() == before, "{:?}", texts(&app));
    // It says why it asks and what runs (commands-review 10).
    assert!(has(&app, "/careful asks before running · runs: echo careful"), "{:?}", texts(&app));
    // Its Run takes the focus (after a moment): then Esc answers it.
    until(&mut app, "the question has the focus", |a| has(a, "Enter runs · Esc cancels"));
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    // The same words as the Terminal's Cancel below.
    assert!(!shows(&app, "id:cmd-res-confirm") && ran(&fake).len() == before && status(&app) == "did not run" && has(&app, "Did not run /careful"), "{:?}", texts(&app));
    // Run asks again (on the Device kept); its Run runs.
    click(&mut app, "cmd-res-run");
    until(&mut app, "asked again", |a| shows(a, "id:cmd-res-confirm"));
    click(&mut app, "cmd-res-confirm-run");
    until(&mut app, "careful ran", |a| has(a, "careful") && status(a) == "done · exit 0");
    assert_eq!(ran(&fake).last().map(String::as_str), Some("echo careful"));
    // Run again asks every time; Enter runs.
    click(&mut app, "cmd-res-again");
    until(&mut app, "asked on Run again", |a| shows(a, "id:cmd-res-confirm"));
    until(&mut app, "the question has the focus", |a| has(a, "Enter runs · Esc cancels"));
    app.press_key("enter").unwrap();
    until(&mut app, "careful again", |_| ran(&fake).iter().filter(|c| *c == "echo careful").count() == 2);

    // ---- A command whose types (Telnet) cannot run commands: it runs nowhere, nothing runs (commands-review 09).
    let before = ran(&fake).len();
    double(&mut app, "cmds-row-telnetonly");
    until(&mut app, "runs nowhere", |a| has(a, "/telnetonly runs nowhere: its Connection Types (Telnet) cannot run commands"));
    assert!(!shows(&app, "id:cmd-pick"));
    assert_eq!(ran(&fake).len(), before);
    // Its form says so in place of the (hidden) row, with Clear; the file keeps `types = ["telnet"]`.
    click(&mut app, "cmd-view");
    until(&mut app, "the form", |a| shows(a, "id:cmd-script"));
    assert!(shows(&app, "id:cmd-nowhere") && shows(&app, "id:cmd-nowhere-clear") && !shows(&app, "id:cmd-types"), "{:?}", texts(&app));
    assert!(has(&app, "Its Connection Types (Telnet) cannot run commands: it runs nowhere"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:cmd-type-telnet"));
    let mine = std::fs::read_to_string(cfg.join("commands.toml")).unwrap();
    assert!(mine.contains("types = [\"telnet\"]"), "{mine}");

    // ---- Closing the Commands tabs lets go of the Devices they connected.
    assert!(fake.disconnected.lock().unwrap().is_empty());
    for n in ["disk", "pdisk", "sdisk", "ndisk", "logs", "restart", "two", "careful", "telnetonly"] {
        let id = format!("id:close-tab-page-command-{n}");
        if shows(&app, &id) {
            app.press(&id).unwrap();
            settle(&mut app, 100);
        }
    }
    let gone = fake.disconnected.lock().unwrap().clone();
    for d in ["prod-1", "prod-2", "stg-1"] {
        assert!(gone.iter().any(|x| x == d), "{d} let go: {gone:?}");
    }

    // ---- A step that never ends: Stop ends it on the Device, not only on screen (commands-review 01).
    // (After the tabs above are closed, so its tab is on the tab bar to close.)
    const FOLLOW: &str = "tail -f /var/log/api/api.log";
    let cancelled = || fake.cancelled.lock().unwrap().iter().filter(|c| *c == FOLLOW).count();
    double(&mut app, "cmds-row-follow");
    until(&mut app, "Run on", |a| shows(a, "id:cmd-pick"));
    click(&mut app, "cmd-pick-stg-1");
    until(&mut app, "following", |a| has(a, "following /var/log/api/api.log") && status(a) == "running…");
    settle(&mut app, 300);
    assert_eq!(cancelled(), 0, "still running on the Device");
    click(&mut app, "cmd-res-stop");
    until(&mut app, "stopped", |a| status(a) == "stopped");
    until(&mut app, "the fake saw the exec cancelled", |_| cancelled() == 1);
    // Run again, then close its tab while it runs: ended the same.
    click(&mut app, "cmd-res-again");
    until(&mut app, "following again", |a| status(a) == "running…" && ran(&fake).iter().filter(|c| *c == FOLLOW).count() == 2);
    click(&mut app, "close-tab-page-command-follow");
    until(&mut app, "the fake saw the exec cancelled again", |_| cancelled() == 2);

    // ---- (/disk now prints "edited".) With prod-2's tab open and a Live Log Space on prod-2: a run from the dock writes to neither.
    click(&mut app, "dock-devices");
    double(&mut app, "dev-prod-2");
    until(&mut app, "connected", |a| has(a, "Connected · 38 ms"));
    settle(&mut app, 300);
    let shell_before = texts(&app);
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{API}")).unwrap();
    settle(&mut app, 250);
    app.press("id:pk-follow").unwrap();
    until(&mut app, "live", |a| has(a, "Live · prod-2"));
    app.press_key("ctrl+`").unwrap();
    until(&mut app, "the Terminal", |a| shows(a, "id:terminal"));
    let term_before = texts(&app);
    click(&mut app, "dock-commands");
    double(&mut app, "cmds-row-disk");
    until(&mut app, "Run on", |a| shows(a, "id:cmd-pick"));
    click(&mut app, "cmd-pick-prod-2");
    until(&mut app, "ran on prod-2", |a| has(a, "edited") && has(a, "on prod-2"));
    click(&mut app, "tab-page-device-prod-2");
    settle(&mut app, 200);
    assert_eq!(texts(&app).into_iter().filter(|t| t == "edited").count(), 0, "the Shell has nothing more");
    assert!(shell_before.iter().any(|t| t.contains("Connected")));
    click(&mut app, "close-tab-page-command-disk");
    app.press("id:tab-1").unwrap();
    settle(&mut app, 200);
    if !shows(&app, "id:terminal") {
        app.press_key("ctrl+`").unwrap();
        until(&mut app, "the Terminal", |a| shows(a, "id:terminal"));
    }
    assert!(!has(&app, "edited") && !has(&app, "echo edited"), "the Terminal has nothing more: {:?}", texts(&app));
    assert!(term_before.iter().any(|t| t == "prod-2 ›"));

    // ---- The Terminal runs its chip on its own Device: no "Run on", the result in the Terminal.
    if !shows(&app, "id:cmds-row-disk") {
        click(&mut app, "dock-commands");
    }
    app.right_click("id:cmds-row-disk").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Pin to the Terminal").unwrap();
    settle(&mut app, 150);
    click(&mut app, "term-pinned-disk");
    until(&mut app, "the chip ran", |a| has(a, "edited") && a.screen().count("id:term-lines").unwrap_or(0) > 0);
    assert!(!shows(&app, "id:cmd-pick") && !shows(&app, "id:page-command"));
    until(&mut app, "ran on prod-2", |a| texts(a).iter().any(|t| t.starts_with("ran on prod-2 · ")));

    // ---- The Terminal on prod-2 (SSH): a command of another Connection Type and one
    // of a Set for other Devices are listed alike, greyed, with why (commands-review 14).
    const TELNET_WHY: &str = "/telnetonly runs nowhere: its Connection Types (Telnet) cannot run commands";
    const SET_WHY: &str = "solo runs only on stg-1: not on prod-2";
    app.type_text("id:term-input", "/telnet").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:term-slash") && shows(&app, "id:term-cmd-telnetonly") && shows(&app, &format!("label:{TELNET_WHY}")), "{:?}", texts(&app));
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", "/sdisk").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:term-cmd-sdisk") && shows(&app, &format!("label:{SET_WHY}")), "{:?}", texts(&app));
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", "/pdisk").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:term-cmd-pdisk") && !shows(&app, "label:prod-ops runs only on prod-1, prod-2: not on prod-2"), "pdisk runs here: {:?}", texts(&app));
    // Run, each says why and nothing runs.
    let before = ran(&fake).len();
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", "/telnetonly").unwrap();
    app.submit("id:term-input").unwrap();
    until(&mut app, "telnetonly refused", |a| has(a, TELNET_WHY));
    app.type_text("id:term-input", "/sdisk").unwrap();
    app.submit("id:term-input").unwrap();
    until(&mut app, "sdisk refused", |a| has(a, SET_WHY));
    assert_eq!(ran(&fake).len(), before);
    // /help lists them too, after the others, with why.
    app.type_text("id:term-input", "/help").unwrap();
    app.submit("id:term-input").unwrap();
    until(&mut app, "help", |a| has(a, &format!("/telnetonly — {TELNET_WHY}")) && has(a, &format!("/sdisk — {SET_WHY}")));
    // Pinned, it stays above the prompt, greyed with why; a click says why.
    app.type_text("id:term-input", "/telnet").unwrap();
    settle(&mut app, 150);
    app.press("id:term-pin-telnetonly").unwrap();
    settle(&mut app, 150);
    app.clear("id:term-input").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:term-pinned-telnetonly") && shows(&app, &format!("id:term-pins >> label:{TELNET_WHY}")), "{:?}", texts(&app));
    let said = texts(&app).iter().filter(|t| *t == TELNET_WHY).count();
    click(&mut app, "term-pinned-telnetonly");
    until(&mut app, "the pin says why", |a| texts(a).iter().filter(|t| *t == TELNET_WHY).count() == said + 1);
    assert_eq!(ran(&fake).len(), before);

    // ---- A pin whose values are all optional is typed in the prompt, as one that needs a value (commands-review 14).
    app.type_text("id:term-input", "/recent").unwrap();
    settle(&mut app, 150);
    app.press("id:term-pin-recent").unwrap();
    settle(&mut app, 150);
    app.clear("id:term-input").unwrap();
    settle(&mut app, 150);
    click(&mut app, "term-pinned-recent");
    assert_eq!(app.screen().input_text("id:term-input"), Ok(Some("/recent ")));
    assert_eq!(ran(&fake).len(), before, "not run yet");
    app.type_text("id:term-input", "5").unwrap();
    app.submit("id:term-input").unwrap();
    until(&mut app, "recent ran", |_| ran(&fake).last().map(String::as_str) == Some("echo recent 5"));
    // (The Terminal waits while a command's new lines are counted.)
    settle(&mut app, 900);
    // Typed whole in the / list, Enter runs it (nothing is needed).
    app.type_text("id:term-input", "/recent").unwrap();
    app.submit("id:term-input").unwrap();
    until(&mut app, "recent ran bare", |_| ran(&fake).last().map(String::as_str) == Some("echo recent"));
    settle(&mut app, 900);

    // ---- /careful asks in place of the prompt.
    app.clear("id:term-input").unwrap();
    app.type_text("id:term-input", "/careful").unwrap();
    app.submit("id:term-input").unwrap();
    until(&mut app, "asked in the Terminal", |a| shows(a, "id:term-confirm") && has(a, "on prod-2?"));
    let before = ran(&fake).len();
    until(&mut app, "the question has the focus", |a| has(a, "Enter runs · Esc cancels"));
    app.press_key("escape").unwrap();
    until(&mut app, "cancelled", |a| has(a, "Did not run /careful") && shows(a, "id:term-input"));
    assert_eq!(ran(&fake).len(), before);
    app.type_text("id:term-input", "/careful").unwrap();
    app.submit("id:term-input").unwrap();
    until(&mut app, "asked again", |a| shows(a, "id:term-confirm"));
    click(&mut app, "term-confirm-run");
    until(&mut app, "careful ran in the Terminal", |_| ran(&fake).len() == before + 1);
    assert_eq!(ran(&fake).last().map(String::as_str), Some("echo careful"));
    assert!(!shows(&app, "id:term-confirm") && shows(&app, "id:term-input"));

    let _ = std::fs::remove_dir_all(&root);
}
