//! Download (Devices) and Open in full (a Remote File of a Live Log Space)
//! go to a folder of the Device's own and never write over a file there (headless, `nsh-testing`,
//! over a `FakeRemote`: no network): the file gets a name no file has yet,
//! which the Transfers row and the Done line say; one that fails halfway
//! leaves nothing. Its own test binary: the
//! config folder, the downloads folder and the fake are per process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::PathBuf;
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

fn line(i: usize) -> String {
    format!("2026-12-08 10:{:02}:{:02}.000 INFO api line {i}\n", i / 60, i % 60)
}

fn seed(root: &PathBuf) {
    let mut servers = ServerStore::default();
    for (name, host) in [("prod-2", "10.20.4.12"), ("prod-3", "10.20.4.13"), ("prod-4", "10.20.4.14")] {
        servers.save(Server::new(name, host, "deploy", AuthMethod::Agent { socket: Default::default(), preferred_key: None })).unwrap();
    }
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    // prod-4 has no Default Logs: ⌘O on a file of it ticks that file only.
    let mut store = Store::load();
    for name in ["prod-2", "prod-3"] {
        let mut d = store.devices().into_iter().find(|d| d.name == name).unwrap();
        d.default_logs = "/var/log/api/".into();
        store.put(name, &d).unwrap();
    }
}

/// Connects the Device `name` from the Devices dock, and downloads `file` of its Default Logs' folder.
fn download(app: &mut Headless, name: &str, file: &str) {
    if !shows(app, &format!("id:tab-page-device-{name}")) {
        app.press(&format!("id:dev-{name}")).unwrap();
        app.press(&format!("id:dev-{name}")).unwrap();
    } else {
        app.press(&format!("id:tab-page-device-{name}")).unwrap();
    }
    until(app, "files listed", |a| has(a, "Connected · 38 ms") && shows(a, &format!("id:dev-more-{file}")));
    app.press(&format!("id:dev-more-{file}")).unwrap();
    settle(app, 150);
    app.press("id:dev-m-download").unwrap();
}

#[test]
fn a_download_keeps_the_files_that_are_there() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_downloads_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let downloads = root.join("downloads");
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", &downloads);
    }
    seed(&root);
    let on_device = format!("{}{}", line(1), line(2));
    let big: String = (0..50).map(line).collect();
    let fake = FakeRemote::new();
    fake.put("/var/log/api/app.log", &on_device);
    fake.put("/var/log/api/worker.log", &line(3));
    fake.put("/var/log/big/big.log", &big);
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);
    // A quick download goes to a folder of the Device's own in the downloads folder.
    let (p2, p3) = (downloads.join("prod-2"), downloads.join("prod-3"));
    // Files the user already has there.
    std::fs::create_dir_all(&p2).unwrap();
    std::fs::write(p2.join("app.log"), "mine, not the Device's\n").unwrap();
    std::fs::write(downloads.join("big.log"), "2026-12-01 09:00:00.000 INFO an older big.log\n").unwrap();

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);

    // ---- The folder has an `app.log`: it stays byte for byte, the new one gets a number, as a browser does.
    download(&mut app, "prod-2", "app.log");
    let saved = p2.join("app (1).log");
    until(&mut app, "saved under another name", |_| saved.exists());
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), on_device);
    assert_eq!(std::fs::read_to_string(p2.join("app.log")).unwrap(), "mine, not the Device's\n", "the file that was there is untouched");
    // The copy keeps the time the file has on the Device.
    let secs = |p: &PathBuf| std::fs::metadata(p).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    until(&mut app, "its time kept", |_| Some(secs(&saved)) == fake.mtime_of("/var/log/api/app.log"));
    // The Done line names the file as saved.
    let done = format!("Saved prod-2:/var/log/api/app.log as {}", saved.display());
    until(&mut app, "the Done line", |a| has(a, &done));
    // So does the Transfers row.
    app.press("id:dev-panel-transfers").unwrap();
    let row = format!("prod-2:/var/log/api/app.log → {}", saved.display());
    until(&mut app, "the Transfers row", |a| has(a, &row) && has(a, "Saved"));
    app.press("id:dev-panel-files").unwrap();
    settle(&mut app, 150);

    // ---- The same file once more: a number, and the first two stay.
    download(&mut app, "prod-2", "app.log");
    until(&mut app, "saved with the next number", |_| p2.join("app (2).log").exists());
    assert_eq!(std::fs::read_to_string(p2.join("app.log")).unwrap(), "mine, not the Device's\n");

    // ---- `worker.log` of two Devices: each in its Device's folder, no number.
    download(&mut app, "prod-2", "worker.log");
    until(&mut app, "worker.log of prod-2", |_| p2.join("worker.log").exists());
    download(&mut app, "prod-3", "worker.log");
    until(&mut app, "worker.log of prod-3", |_| p3.join("worker.log").exists());
    assert_eq!(std::fs::read_to_string(p2.join("worker.log")).unwrap(), line(3));
    // And `app.log` of the other Device is its own file too.
    download(&mut app, "prod-3", "app.log");
    until(&mut app, "app.log of prod-3", |_| p3.join("app.log").exists());
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), on_device, "prod-2's stays");

    // ---- A download whose connection drops halfway: no file, no `.part` file; its name is free for the next one.
    fake.cut_reads(true);
    download(&mut app, "prod-2", "worker.log");
    until(&mut app, "the failure is said", |a| has(a, "Could not download worker.log: Connection lost"));
    let left = |d: &PathBuf| std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.contains("worker (1)") || n.ends_with(".part")).collect::<Vec<_>>();
    assert_eq!(left(&p2), Vec::<String>::new(), "nothing of the failed download");
    fake.cut_reads(false);
    download(&mut app, "prod-2", "worker.log");
    until(&mut app, "read again, whole", |_| std::fs::read_to_string(p2.join("worker (1).log")).is_ok_and(|t| t == line(3)));

    // ---- Open in full (Download on a Remote File of a Live Log Space) opens the file it just saved, not the older `big.log`.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", "prod-4:/var/log/big/big.log").unwrap();
    settle(&mut app, 300);
    until(&mut app, "big.log picked", |a| has(a, "big.log") && has(a, "the newest lines") && !shows(a, "id:pk-rfile-app.log"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "50 lines") && has(a, "Live · prod-4"));
    app.press("id:dock-spaces").unwrap();
    settle(&mut app, 200);
    let live_row = (0..64).rev().map(|n| format!("id:space-{n}")).find(|r| shows(&app, r)).unwrap();
    app.right_click(&live_row).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Download").unwrap();
    until(&mut app, "read in full", |_| downloads.join("prod-4-big.log").exists());
    until(&mut app, "the copy just saved opens", |a| has(a, "50 lines") && has(a, "Static · 1 file"));
    assert!(texts(&app).iter().any(|t| t.starts_with("Opened prod-4-big.log in ")), "the Done line names the file as saved: {:?}", texts(&app));
    assert!(has(&app, "api line 49") || has(&app, "api line 0"), "the Device's lines: {:?}", texts(&app));
    assert!(!texts(&app).iter().any(|t| t.contains("an older big.log")), "not the older file: {:?}", texts(&app));
    assert_eq!(std::fs::read_to_string(downloads.join("big.log")).unwrap(), "2026-12-01 09:00:00.000 INFO an older big.log\n");

    let _ = std::fs::remove_dir_all(&root);
}
