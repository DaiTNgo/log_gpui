//! ADB Devices in the Devices dock (openspec adb-logcat, 7.2; headless,
//! `nsh-testing`) over a `FakeRemote`: Add Device offers ADB; Settings
//! lists what adb sees and a press fills the serial; a double press
//! connects and shows what to read (Logcat, a command); a phone asking
//! "Allow USB debugging" connects with no press once allowed; an offline
//! device waits; one not plugged in fails with its words; Serial keeps its
//! "not built yet" card. Its own test binary: the config folder and the fake
//! are per process.

use log_core::adb::DeviceState;
use log_nsh::device::{self, Device, FakeRemote, Kind, Store};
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

fn has_part(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.contains(t))
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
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

fn adb(name: &str, serial: &str) -> Device {
    let mut d = Device::new(name, Kind::Adb);
    d.adb_serial = serial.into();
    d
}

#[test]
fn adb_devices_in_the_dock() {
    let root = std::env::temp_dir().join(format!("log_nsh_devices_adb_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let mut store = Store::load();
    for d in [adb("pixel", "R58Nunauth"), adb("tablet", "T1offline"), adb("old", "gone1"), adb("spare", "S0spare")] {
        store.put(&d.name.clone(), &d).unwrap();
    }
    store.put("uart", &Device::new("uart", Kind::Serial)).unwrap();
    let fake = FakeRemote::new();
    fake.adb_found(Ok(vec![FakeRemote::adb_device("R58Nunauth", "Pixel_7", DeviceState::Unauthorized), FakeRemote::adb_device("emulator-5554", "sdk_gphone64_arm64", DeviceState::Device)]));
    fake.adb_apps(&["com.example.maps", "com.example.mail"]);
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);

    // ---- Settings of an ADB Device: what adb sees; a press fills the serial.
    app.press("id:dev-spare").unwrap();
    until(&mut app, "spare's Settings", |a| shows(a, "id:dev-settings") && shows(a, "id:set-adb-found"));
    until(&mut app, "the devices adb sees", |a| shows(a, "id:set-adb-found-emulator-5554") && shows(a, "id:set-adb-found-R58Nunauth"));
    assert!(shows(&app, "id:set-adb-buffers") && shows(&app, "id:set-adb-app") && shows(&app, "id:set-adb-pair-open"), "{:?}", texts(&app));
    app.press("id:set-adb-found-emulator-5554").unwrap();
    until(&mut app, "the serial filled", |a| a.screen().input_text("id:set-adb-serial") == Ok(Some("emulator-5554")));
    app.press("id:set-revert").unwrap();
    settle(&mut app, 150);

    // ---- Add Device offers ADB: the dialog opens over the Settings still shown, ADB is picked inside it, the form asks for a serial.
    assert!(!shows(&app, "id:add-dialog-add"));
    app.press("id:open-files").unwrap();
    until(&mut app, "the Add Device dialog", |a| shows(a, "id:add-dialog-add"));
    app.press("id:add-dialog >> id:set-kind-adb").unwrap();
    until(&mut app, "the ADB form in the dialog", |a| shows(a, "id:add-dialog-add") && shows(a, "id:set-adb-serial") && shows(a, "id:set-adb-found"));
    // ---- Default app, in the same form: the device picked offers its apps as typed (nothing is connected or saved), a press makes a chip, a comma makes one of free text, the cross takes one away.
    assert!(has_part(&app, "Logcat shows only these apps' lines when opened. Leave empty for every app."), "{:?}", texts(&app));
    app.press("id:add-dialog >> id:set-adb-found-emulator-5554").unwrap();
    until(&mut app, "the serial filled", |a| a.screen().input_text("id:add-dialog >> id:set-adb-serial") == Ok(Some("emulator-5554")));
    app.type_text("id:add-dialog >> id:set-adb-app", "mai").unwrap();
    until(&mut app, "only the apps that match", |a| shows(a, "id:set-adb-app-pick-com.example.mail") && !shows(a, "id:set-adb-app-pick-com.example.maps"));
    assert_eq!(fake.listed.lock().unwrap().iter().map(|d| d.adb_serial.clone()).collect::<Vec<_>>(), vec!["emulator-5554".to_string()], "asked once, of the device picked");
    app.press("id:add-dialog >> id:set-adb-app-pick-com.example.mail").unwrap();
    until(&mut app, "the app is a chip", |a| shows(a, "id:set-adb-app-chip-com.example.mail") && !shows(a, "id:set-adb-app-pick-com.example.mail"));
    assert!(shows(&app, "id:set-adb-app-pick-com.example.maps"), "the others are still offered: {:?}", texts(&app));
    app.type_text("id:add-dialog >> id:set-adb-app", "com.free,").unwrap();
    until(&mut app, "free text is a chip", |a| shows(a, "id:set-adb-app-chip-com.free"));
    app.press("id:add-dialog >> id:set-adb-app-x-com.example.mail").unwrap();
    until(&mut app, "the chip is gone", |a| !shows(a, "id:set-adb-app-chip-com.example.mail") && shows(a, "id:set-adb-app-chip-com.free"));
    app.press("id:add-dialog-cancel").unwrap();
    until(&mut app, "the dialog closed", |a| !shows(a, "id:add-dialog-add"));

    // ---- A device that cannot be reached: its apps are not listed, quietly, and free text still works.
    app.press("id:open-files").unwrap();
    until(&mut app, "the Add Device dialog", |a| shows(a, "id:add-dialog-add"));
    app.press("id:add-dialog >> id:set-kind-adb").unwrap();
    until(&mut app, "the ADB form in the dialog", |a| shows(a, "id:set-adb-serial"));
    app.type_text("id:add-dialog >> id:set-adb-serial", "gone1").unwrap();
    app.type_text("id:add-dialog >> id:set-adb-app", "x").unwrap();
    until(&mut app, "its apps could not be listed", |a| shows(a, "id:set-adb-app-unreachable") && has_part(a, "Its apps could not be listed"));
    assert!(!shows(&app, "id:set-adb-app-found"));
    app.clear("id:add-dialog >> id:set-adb-app").unwrap();
    app.type_text("id:add-dialog >> id:set-adb-app", "x.app,").unwrap();
    until(&mut app, "free text still makes a chip", |a| shows(a, "id:set-adb-app-chip-x.app"));
    app.press("id:add-dialog-cancel").unwrap();
    until(&mut app, "the dialog closed", |a| !shows(a, "id:add-dialog-add"));

    // ---- Asking "Allow USB debugging": the words, then connected with no press once allowed.
    app.press("id:dev-pixel").unwrap();
    app.press("id:dev-pixel").unwrap();
    until(&mut app, "asks to allow", |a| has_part(a, "Allow USB debugging on the phone"));
    fake.allow("R58Nunauth");
    until(&mut app, "connected", |a| shows(a, "id:dev-adb-logcat") && shows(a, "id:dev-adb-command"));
    assert!(shows(&app, "id:dev-adb-buffer-main") && shows(&app, "id:dev-adb-follow-logcat"), "{:?}", texts(&app));
    // Its apps, found as typed.
    app.type_text("id:dev-adb-app", "mai").unwrap();
    until(&mut app, "only the apps that match", |a| has_part(a, "com.example.mail") && !has_part(a, "com.example.maps"));

    // ---- Offline: waits, and connects once back.
    app.press("id:dev-tablet").unwrap();
    app.press("id:dev-tablet").unwrap();
    until(&mut app, "waits while offline", |a| has_part(a, "offline: waiting"));
    fake.allow("T1offline");
    until(&mut app, "back", |a| shows(a, "id:dev-adb-logcat"));

    // ---- Not plugged in: fails with its words.
    app.press("id:dev-old").unwrap();
    app.press("id:dev-old").unwrap();
    until(&mut app, "not plugged in", |a| has_part(a, "is not plugged in"));

    // ---- Serial is not built: its card stays.
    app.press("id:dev-uart").unwrap();
    app.press("id:dev-uart").unwrap();
    until(&mut app, "Serial's card", |a| shows(a, "id:dev-unsupported"));
}
