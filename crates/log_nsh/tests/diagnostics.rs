//! Save Diagnostics… (headless, `nsh-testing`): the Palette's command asks
//! where to save (a dated name), writes a text file and reveals it; the file
//! holds the app's facts and none of what a user must not send: a line of the
//! log opened, the Search text, a password or token in the log, or the host
//! of a Device. Its own test binary (the config folder, the app's log and the
//! open path are per process). Needs the `[patch]` of `.cargo/config.toml`:
//! run `bench/make-qjs-patch.sh` first.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use nsh_core::element::Root;
use nsh_core::file_dialog::FileRequest;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::time::Duration;

const SECRETS: [&str; 5] = ["hunter2-PASSWORD", "sk-live-TOKEN-9f8e7d", "first-secret-line", "needle-in-the-logs", "secret-host.corp.example"];

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn read(p: &std::path::Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

#[test]
fn saved_diagnostics_hold_the_facts_and_none_of_the_secrets() {
    let root = std::env::temp_dir().join(format!("log_nsh_diagnostics_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    // A log with secret-looking content.
    let path = root.join("api.log");
    let log = format!(
        "2026-12-08 10:00:01.000 INFO api {} starting\n2026-12-08 10:00:02.000 WARN api password={} token={}\n2026-12-08 10:00:03.000 ERROR api {} failed\n",
        SECRETS[2], SECRETS[0], SECRETS[1], SECRETS[3]
    );
    std::fs::write(&path, log).unwrap();
    // A Device whose host must never show.
    let mut servers = ServerStore::default();
    servers.save(Server::new("prod-2", SECRETS[4], "deploy-user", AuthMethod::Agent { socket: Default::default(), preferred_key: None })).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    // The app's own log, as `main` installs it: the monitor's line, and a
    // warning that names the Device's host and a path (as a failing connection would).
    log_nsh::mcp::logbuf::install();
    log::info!(target: "nsh::fps", "fps 118/120 frame 1.21/1.10/2.40/3.90 over 2% cpu 24% mem 92.4 MB");
    log::info!(target: "nsh::fps", "fps 30/120 frame 20.00/1.10/2.40/602.23 gap 8.33/8.33/8.40/16.70 over 2% tick 0.4/0.4/0.5/0.9 drain 20.0/0.3/0.4/602.22 commits 12");
    // A breadcrumb a call site would never write, to see the report scrub it all the same.
    log_nsh::activity::record("live-connect", format!("to {} as deploy-user", SECRETS[4]));
    log::warn!("Device prod-2 ({}) could not connect; key {}", SECRETS[4], root.join("keys/id_secret").display());

    log_nsh::set_open_path(Some(path.clone()));
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 1500);

    // A Search, so its text is in the window.
    app.clear("id:search").unwrap();
    app.type_text("id:search", SECRETS[3]).unwrap();
    settle(&mut app, 400);

    // Palette: Save Diagnostics…, to a file of our choosing.
    let out = root.join("diag.txt");
    app.on_pick_save_path(Some(out.clone())).unwrap();
    app.press_key("mod+k").unwrap();
    settle(&mut app, 200);
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", "save diagnostics").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:pal-diagnostics-save"), "the command is listed");
    app.press("id:pal-diagnostics-save").unwrap();
    for _ in 0..100 {
        if out.exists() && !read(&out).is_empty() {
            break;
        }
        settle(&mut app, 50);
    }
    settle(&mut app, 200);
    let text = read(&out);
    assert!(text.starts_with("log_nsh diagnostics"), "{text}");

    // What it holds.
    assert!(text.contains("api.log") && text.contains("3 rows"), "the tab: {text}");
    assert!(text.contains("Devices: 1"), "{text}");
    assert!(text.contains("fps 118/120") && text.contains("118") && text.contains("120 Hz"), "monitor lines and refresh rate: {text}");
    assert!(!text.contains("was off"), "{text}");
    // Traceable: timestamped fps lines, a legend, the active tab, slow frames, breadcrumbs.
    assert!(text.contains(" UTC fps 118/120") && text.contains("Legend") && text.contains("cumulative maxima"), "{text}");
    assert!(text.contains("ACTIVE") && text.contains("== Slow frames") && text.contains("frame max 602.2"), "{text}");
    assert!(text.contains("== Recent activity") && text.contains("open-file") && text.contains("search-run") && text.contains("save-diagnostics"), "{text}");
    assert!(text.contains("Device <redacted>") || text.contains("could not connect"), "the warning: {text}");
    // Paths as file names: the temp folder is not in it.
    assert!(!text.contains(root.to_string_lossy().as_ref()), "no full path: {text}");
    // None of the secrets.
    for secret in SECRETS.iter().chain(["deploy-user"].iter()) {
        assert!(!text.to_lowercase().contains(&secret.to_lowercase()), "{secret} leaked: {text}");
    }
    // It was shown in Finder / Explorer.
    assert!(
        app.screen().file_requests().iter().any(|r| matches!(r, FileRequest::RevealPath(p) if *p == out)),
        "revealed: {:?}",
        app.screen().file_requests()
    );
    let _ = std::fs::remove_dir_all(&root);
}
