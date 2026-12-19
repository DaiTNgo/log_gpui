//! Following local files from the Open picker (change `this-computer`, headless
//! `nsh-testing`): the this-computer section with its Open/Follow switch and
//! Follow of a picked file. The Devices dock has no row for this computer. Its
//! own test binary: the config folder and the fake are per process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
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
    assert!(shows(&app, "id:picker") && shows(&app, "id:pk-terminal") && !shows(&app, "id:pk-follow-program") && shows(&app, "id:pk-browse"), "{:?}", texts(&app));
    press(&mut app, "pk-start-follow");
    app.type_text("id:pk-input", &format!("{}/", dir.display())).unwrap();
    settle(&mut app, 250);
    press(&mut app, "pk-file-a.log");
    assert!(has(&app, "Follow") && has(&app, "a new Live Log Space"), "Follow is on: {:?}", texts(&app));
    press(&mut app, "pk-open");
    until(&mut app, "followed", |a| has(a, "mac one"));
    assert!(!shows(&app, "id:picker"));

    // ---- A path that is not there yet is followed too (its folder is): the tab waits, then shows its lines.
    let late = dir.join("late.log");
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    press(&mut app, "pk-start-follow");
    app.type_text("id:pk-input", &late.display().to_string()).unwrap();
    settle(&mut app, 250);
    press(&mut app, "pk-open");
    let waiting = format!("Waiting for {}", log_nsh::picker::tilde(&late));
    until(&mut app, "waiting for the file", |a| has(a, &waiting));
    assert!(!shows(&app, "id:picker"));
    std::fs::write(&late, "2026-12-08 10:00:02.000 INFO mac late\n").unwrap();
    until(&mut app, "its lines", |a| has(a, "mac late"));
    // A path whose folder is not there is not followed.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    press(&mut app, "pk-start-follow");
    app.type_text("id:pk-input", &format!("{}/nope/x.log", dir.display())).unwrap();
    settle(&mut app, 250);
    press(&mut app, "pk-open");
    settle(&mut app, 200);
    assert!(shows(&app, "id:picker") && !has(&app, "Waiting for"), "nothing followed: {:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}
