//! This Computer in the Devices dock and "Follow output of a program…"
//! (change `this-computer`, headless `nsh-testing`): the built-in row above
//! the saved Devices, hidden by a filter that does not find it, a click or a
//! double click opening the picker with Follow on (no tab), its menu with
//! one item, the card (path, sample command, Copy, hint), and Follow of a file
//! that is not there yet ("Waiting for <path>", then its lines). Its own test
//! binary: the config folder and the fake are per process. The empty dock is
//! `this_computer_empty_dock.rs`.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote};
use log_nsh::picker::Platform;
use log_nsh::program_log;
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

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

/// The top of `id` on screen.
fn top(app: &Headless, id: &str) -> f32 {
    app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds.origin.y.0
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

fn press(app: &mut Headless, id: &str) {
    app.press(&format!("id:{id}")).unwrap();
    settle(app, 150);
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label.to_string()).filter(|l| !l.is_empty()).collect()
}

/// What the row says on this machine (the test runs on the platform it was built for).
fn this_computer() -> &'static str {
    match Platform::current() {
        Platform::MacOs => "This Mac",
        Platform::Windows => "This PC",
        Platform::Linux => "This Computer",
    }
}

#[test]
fn this_computer_in_the_devices_dock() {
    let root = std::env::temp_dir().join(format!("log_nsh_this_computer_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("here");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.log"), "2026-12-08 10:00:01.000 INFO mac one\n").unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent.clone())).unwrap();
    servers.save(Server::new("nas", "nas.home", "admin", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let fake = FakeRemote::new();
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    press(&mut app, "dock-devices");

    // ---- The row is first, before every saved Device, with no dot.
    let name = this_computer();
    assert!(shows(&app, "id:dev-this-computer") && has(&app, name), "{:?}", texts(&app));
    assert!(top(&app, "dev-this-computer") < top(&app, "dev-nas") && top(&app, "dev-nas") < top(&app, "dev-prod-2"), "This Computer, then the Devices by name");
    assert!(!shows(&app, &format!("id:dev-dot-{name}")), "no status dot");

    // ---- A filter that does not find it hides it; one that does keeps it (and hides the Devices).
    app.type_text("id:dev-filter", "prod").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:dev-this-computer") && shows(&app, "id:dev-prod-2"), "{:?}", texts(&app));
    app.clear("id:dev-filter").unwrap();
    app.type_text("id:dev-filter", "this").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:dev-this-computer") && !shows(&app, "id:dev-prod-2") && !has(&app, "No Device matches “this”"), "{:?}", texts(&app));
    app.clear("id:dev-filter").unwrap();
    app.type_text("id:dev-filter", "zzz").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:dev-this-computer") && has(&app, "No Device matches “zzz”"), "{:?}", texts(&app));
    app.clear("id:dev-filter").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:dev-this-computer"));

    // ---- A click opens the picker at this computer's section; no tab opens.
    press(&mut app, "dev-this-computer");
    assert!(shows(&app, "id:picker") && shows(&app, "id:pk-follow-program") && shows(&app, "id:pk-browse"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:dev-settings") && !shows(&app, "id:statusbar-device"), "no Device tab: {:?}", texts(&app));
    // Its section is first (above Devices), and Follow is on: a folder's file says "a new Live Log Space".
    assert!(top(&app, "pk-follow-program") < top(&app, "pk-dev-prod-2"), "this computer's section comes first");
    app.type_text("id:pk-input", &format!("{}/", dir.display())).unwrap();
    settle(&mut app, 250);
    press(&mut app, "pk-file-a.log");
    assert!(has(&app, "Follow") && has(&app, "a new Live Log Space"), "Follow is on: {:?}", texts(&app));
    press(&mut app, "pk-open");
    until(&mut app, "followed", |a| has(a, "mac one"));
    assert!(!shows(&app, "id:picker"));

    // ---- A double click opens it too, and the second click does not close it.
    press(&mut app, "dock-devices");
    if !shows(&app, "id:dev-this-computer") {
        press(&mut app, "dock-devices");
    }
    app.press("id:dev-this-computer").unwrap();
    let _ = app.press("id:dev-this-computer");
    settle(&mut app, 200);
    assert!(shows(&app, "id:picker") && !shows(&app, "id:dev-settings"), "{:?}", texts(&app));
    // The first Esc goes to the field (it still holds the folder typed above); the next one closes.
    for _ in 0..2 {
        if !shows(&app, "id:picker") {
            break;
        }
        app.press_key("escape").unwrap();
        settle(&mut app, 150);
    }
    assert!(!shows(&app, "id:picker"), "{:?}", texts(&app));

    // ---- Its menu has one item: no Duplicate, Copy address or Delete Device….
    app.right_click("id:dev-this-computer").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), vec!["Follow output of a program…"]);
    app.choose_menu_item("Follow output of a program…").unwrap();
    settle(&mut app, 150);

    // ---- The card: the path, the sample command with Copy, and the hint about pipes.
    assert!(shows(&app, "id:prog-dialog") && shows(&app, "id:prog-path") && shows(&app, "id:prog-copy"), "{:?}", texts(&app));
    let default = program_log::default_path(program_log::project_root(None, std::env::current_dir().ok().as_deref()).as_deref());
    let command = program_log::sample_command(Platform::current(), &default);
    assert!(has(&app, &command), "the sample command for the default path {default}: {:?}", texts(&app));
    #[cfg(unix)]
    assert!(command.starts_with("<your command> 2>&1 | tee -a "), "{command}");
    assert!(has(&app, program_log::BUFFER_HINT), "{:?}", texts(&app));
    // It follows the path as it is typed.
    let file = root.join("prog/out.log");
    app.clear("id:prog-path").unwrap();
    app.type_text("id:prog-path", &file.display().to_string()).unwrap();
    settle(&mut app, 150);
    let command = program_log::sample_command(Platform::current(), &file.display().to_string());
    assert!(has(&app, &command), "{:?}", texts(&app));
    press(&mut app, "prog-copy");
    assert_eq!(app.screen().clipboard().unwrap_or_default().to_string(), command);
    assert!(has(&app, "Copied the command"), "{:?}", texts(&app));

    // ---- Cancel closes it and follows nothing.
    press(&mut app, "prog-cancel");
    assert!(!shows(&app, "id:prog-dialog"));
    assert!(!file.exists() && !root.join("prog").exists(), "the app writes and runs nothing");

    // ---- The picker has the entry too; it closes the picker and opens the card.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    press(&mut app, "pk-follow-program");
    assert!(shows(&app, "id:prog-dialog") && !shows(&app, "id:picker"), "{:?}", texts(&app));
    // A path that is not a full path follows nothing.
    app.clear("id:prog-path").unwrap();
    app.type_text("id:prog-path", "out.log").unwrap();
    press(&mut app, "prog-follow");
    assert!(shows(&app, "id:prog-dialog") && has(&app, "Type the full path of the file, such as ~/logs/program.log"), "{:?}", texts(&app));

    // ---- Follow a file that is not there yet: the tab waits for it, then shows its lines.
    app.clear("id:prog-path").unwrap();
    app.type_text("id:prog-path", &file.display().to_string()).unwrap();
    press(&mut app, "prog-follow");
    assert!(!shows(&app, "id:prog-dialog"));
    let waiting = format!("Waiting for {}", file.display());
    until(&mut app, "waiting for the file", |a| has(a, &waiting));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "2026-12-08 10:00:02.000 INFO flutter line one\n").unwrap();
    until(&mut app, "its lines", |a| has(a, "flutter line one"));
    assert!(!has(&app, &waiting), "{:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}
