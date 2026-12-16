//! Following local files from the Open picker and "Follow output of a
//! program…" (change `this-computer`, headless `nsh-testing`): the
//! this-computer section with its Open/Follow switch, Follow of a picked
//! file, the card (path, sample command, Copy, hint), and Follow of a file
//! that is not there yet ("Waiting for <path>", then its lines). The Devices
//! dock has no row for this computer. Its own test binary: the config folder
//! and the fake are per process.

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

#[test]
fn follow_local_files_from_the_picker() {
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
    // The Devices dock has no row for this computer: the picker is how its files are followed.
    press(&mut app, "dock-devices");
    assert!(!shows(&app, "id:dev-this-computer"), "{:?}", texts(&app));

    // ---- The picker's this-computer section: Follow as they grow, a folder's file.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:picker") && shows(&app, "id:pk-follow-program") && shows(&app, "id:pk-browse"), "{:?}", texts(&app));
    press(&mut app, "pk-start-follow");
    app.type_text("id:pk-input", &format!("{}/", dir.display())).unwrap();
    settle(&mut app, 250);
    press(&mut app, "pk-file-a.log");
    assert!(has(&app, "Follow") && has(&app, "a new Live Log Space"), "Follow is on: {:?}", texts(&app));
    press(&mut app, "pk-open");
    until(&mut app, "followed", |a| has(a, "mac one"));
    assert!(!shows(&app, "id:picker"));

    // ---- The entry in the picker closes it and opens the card.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    press(&mut app, "pk-follow-program");
    assert!(shows(&app, "id:prog-dialog") && !shows(&app, "id:picker"), "{:?}", texts(&app));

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

    // ---- Again from the picker, for a path that is not a full path.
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
