//! Follow logcat (openspec adb-logcat, 7.3; headless, `nsh-testing`) over a
//! `FakeRemote`: "Follow logcat" from the Open picker saves "pixel-7" once
//! and reuses it the second time; the App field names the source and is what
//! is followed; a Logcat reads with the logcat format; a lost Logcat shows
//! its Break and goes on; Edit… changes the app in place. Its own test
//! binary: the config folder and the fake are per process.

use log_core::adb::DeviceState;
use log_nsh::device::{self, FakeRemote, Kind, LogcatSpec, Store};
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

fn has_part(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.contains(t))
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label).filter(|l| !l.is_empty() && !l.starts_with('-')).collect()
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to 5 s for `f`.
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..100 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

fn line(i: usize, level: &str, tag: &str, msg: &str) -> String {
    format!("2026-12-17 09:00:{:02}.{:03} +0700  1234  1250 {level} {tag}: {msg}\n", i % 60, i)
}

fn adb_devices() -> Vec<device::Device> {
    Store::load().devices().into_iter().filter(|d| d.kind == Kind::Adb).collect()
}

#[test]
fn follow_logcat_from_the_picker() {
    let root = std::env::temp_dir().join(format!("log_nsh_logcat_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let fake = FakeRemote::new();
    fake.adb_found(Ok(vec![FakeRemote::adb_device("R58N12", "Pixel_7", DeviceState::Device)]));
    fake.adb_apps(&["com.example.maps", "com.example.mail"]);
    fake.put("logcat", &(line(1, "I", "ActivityManager", "Start proc com.example.maps") + &line(2, "E", "MapsCore", "tile fetch failed")));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- The picker's Android devices: the phone adb sees, its App, Follow logcat.
    app.press_key("mod+o").unwrap();
    until(&mut app, "Android devices", |a| shows(a, "id:pk-android") && shows(a, "id:pk-android-R58N12"));
    assert!(has(&app, "Pixel 7"), "{:?}", texts(&app));
    app.type_text("id:pk-android-app-R58N12", "com.example.maps").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-android-follow-R58N12").unwrap();
    until(&mut app, "following", |a| has_part(a, "tile fetch failed") && has_part(a, "Start proc com.example.maps"));
    let saved = adb_devices();
    assert_eq!(saved.iter().map(|d| (d.name.as_str(), d.adb_serial.as_str())).collect::<Vec<_>>(), vec![("pixel-7", "R58N12")], "saved once, named after the model");
    assert_eq!(fake.logcats(), vec![LogcatSpec { buffers: Vec::new(), packages: vec!["com.example.maps".into()] }], "the row's app is followed");
    assert!(has_part(&app, "logcat · com.example.maps of pixel-7"), "the source is named after the app: {:?}", texts(&app));
    // Read with the logcat format: the tag is a cell of its own.
    assert!(has(&app, "MapsCore") && has(&app, "ActivityManager"), "{:?}", texts(&app));

    // ---- Lost: a Break, then it goes on.
    fake.lose("logcat");
    settle(&mut app, 300);
    fake.restore("logcat");
    fake.grow("logcat", &line(3, "W", "MapsCore", "retrying tiles"));
    until(&mut app, "goes on", |a| has_part(a, "retrying tiles"));

    // ---- The app's processes (decision 15): Sources lists them under the Logcat,
    // and the `pid` cell's tooltip names the process of a line; nothing is written into the line.
    fake.processes("logcat", vec![(1234, "com.example.maps"), (1290, "com.example.maps:remote"), (1301, "com.example.maps:sync")]);
    fake.grow("logcat", &line(4, "I", "SyncAdapter", "synced"));
    until(&mut app, "a line after the processes", |a| has_part(a, "synced"));
    app.press("id:live-sources").unwrap();
    until(&mut app, "the processes in Sources", |a| has(a, "3 processes: main 1234 · :remote 1290 · :sync 1301"));
    // A process dies: the list follows.
    fake.processes("logcat", vec![(1234, "com.example.maps"), (1290, "com.example.maps:remote")]);
    until(&mut app, "the list updated", |a| has(a, "2 processes: main 1234 · :remote 1290"));
    fake.processes("logcat", vec![(1234, "com.example.maps")]);
    until(&mut app, "one process", |a| has(a, "1 process: main 1234"));
    fake.processes("logcat", Vec::new());
    until(&mut app, "no list for no process", |a| !has_part(a, "process: ") && !has_part(a, "processes: "));
    fake.processes("logcat", vec![(1234, "com.example.maps"), (1290, "com.example.maps:remote")]);
    until(&mut app, "the list back", |a| has(a, "2 processes: main 1234 · :remote 1290"));
    app.press_key("escape").unwrap();
    settle(&mut app, 100);
    // The pid cell of the line read after the processes: its tooltip names the process.
    app.hover("id:cell-pid-4").unwrap();
    until(&mut app, "the pid cell's tooltip", |a| has(a, "com.example.maps"));
    assert!(has(&app, "1234"), "the cell itself still says only the pid: {:?}", texts(&app));
    assert!(!has_part(&app, "1234 · com.example.maps"), "the name is not written into the cell: {:?}", texts(&app));

    // ---- Edit… changes the app in place.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    assert!(menu(&app).iter().any(|x| x == "Edit…"), "{:?}", menu(&app));
    app.choose_menu_item("Edit…").unwrap();
    until(&mut app, "the Logcat's Edit…", |a| shows(a, "id:logcat-edit") && shows(a, "id:logcat-edit-buffer-main"));
    app.clear("id:logcat-edit-app").unwrap();
    app.type_text("id:logcat-edit-app", "com.example.mail").unwrap();
    settle(&mut app, 100);
    app.press("id:logcat-edit-save").unwrap();
    until(&mut app, "edited", |a| !shows(a, "id:logcat-edit") && has_part(a, "logcat · com.example.mail"));
    assert_eq!(fake.logcats().last().map(|s| s.packages.clone()), Some(vec!["com.example.mail".to_string()]));
    assert!(has_part(&app, "tile fetch failed"), "the lines read so far stay: {:?}", texts(&app));

    // ---- The second Follow logcat reuses pixel-7.
    app.press_key("mod+o").unwrap();
    until(&mut app, "Android devices again", |a| shows(a, "id:pk-android-follow-R58N12"));
    app.press("id:pk-android-follow-R58N12").unwrap();
    settle(&mut app, 500);
    assert_eq!(adb_devices().len(), 1, "no second Device for the same phone");
}
