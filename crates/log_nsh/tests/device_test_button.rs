//! Test for SSH and ADB (openspec add-device-dialog; headless, `nsh-testing`)
//! over a `FakeRemote`: the form's Test row tries the draft (saved or not),
//! says on one line what it found or which step failed, asks a host key and a
//! password under the button, and never saves; Add does not run it first. Its
//! own test binary: the config folder and the fake are per process.

use log_core::adb::DeviceState;
use log_nsh::device::{self, FakeRemote, Kind, Store};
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

#[test]
fn test_row_for_ssh_and_adb() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_test_button_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let fake = FakeRemote::new();
    fake.adb_found(Ok(vec![FakeRemote::adb_device("R58N", "Pixel_7", DeviceState::Device)]));
    fake.probe_says("scripted.lab", Err("Host key changed".to_string()));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    let saved = |name: &str| Store::load().devices().into_iter().find(|d| d.name == name);
    let none_saved = || Store::load().devices().is_empty();
    let probed = || fake.probed.lock().unwrap().len();
    let retype = |app: &mut Headless, id: &str, text: &str| {
        app.clear(id).unwrap();
        app.type_text(id, text).unwrap();
    };

    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);
    app.press("id:open-files").unwrap();
    until(&mut app, "the dialog", |a| shows(a, "id:add-dialog-add"));
    assert!(shows(&app, "id:set-test") && shows(&app, "id:set-test-result"), "SSH has a Test row: {:?}", texts(&app));

    // ---- A host that does not answer: the step that failed, from a draft with no name; nothing saved.
    // A Test asks what Add asks about where to reach the Device (not its name): nothing is tried until it is said.
    app.press("id:set-test").unwrap();
    until(&mut app, "the address is asked", |a| has_part(a, "Enter an address"));
    app.type_text("id:set-host", "down.lab").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.type_text("id:set-port", "x").unwrap();
    app.press("id:set-test").unwrap();
    until(&mut app, "the port is asked", |a| has_part(a, "Port is a number from 1 to 65535") && !has_part(a, "Enter an address"));
    assert!(none_saved() && probed() == 0, "nothing was tried");
    retype(&mut app, "id:set-port", "22");
    app.press("id:set-test").unwrap();
    until(&mut app, "no answer", |a| has_part(a, "No answer from down.lab:22") && !has_part(a, "Port is a number"));
    assert!(none_saved() && probed() == 1, "Test saves nothing");
    assert_eq!(fake.probed.lock().unwrap()[0].host, "down.lab", "Test uses the draft");

    // ---- Reached and signed in.
    retype(&mut app, "id:set-host", "10.0.0.5");
    app.press("id:set-test").unwrap();
    until(&mut app, "signed in", |a| has_part(a, "Signed in as pi"));
    assert!(none_saved() && probed() == 2);

    // ---- What a Test is told is the line as it is.
    retype(&mut app, "id:set-host", "scripted.lab");
    app.press("id:set-test").unwrap();
    until(&mut app, "the scripted words", |a| has_part(a, "Host key changed"));

    // ---- A host key never seen: asked under the button; refused ends the Test, trusted goes on.
    retype(&mut app, "id:set-host", "newkey.lab");
    app.press("id:set-test").unwrap();
    until(&mut app, "the host key question", |a| shows(a, "id:set-test-hostkey") && has_part(a, "SHA256:fake-newkey.lab"));
    app.press("id:set-test-refuse").unwrap();
    until(&mut app, "refused", |a| has_part(a, "Host key refused") && !shows(a, "id:set-test-hostkey"));
    app.press("id:set-test").unwrap();
    until(&mut app, "the host key question again", |a| shows(a, "id:set-test-hostkey"));
    app.press("id:set-test-trust").unwrap();
    until(&mut app, "trusted and signed in", |a| has_part(a, "Signed in as pi") && !shows(a, "id:set-test-hostkey"));
    assert!(none_saved());

    // ---- A password: asked under the button; Cancel ends the Test, an answer goes on.
    retype(&mut app, "id:set-host", "pw.lab");
    app.press("id:set-test").unwrap();
    until(&mut app, "the password question", |a| shows(a, "id:set-test-ask") && shows(a, "id:set-test-secret"));
    app.press("id:set-test-secret-cancel").unwrap();
    until(&mut app, "cancelled", |a| has_part(a, "Cancelled") && !shows(a, "id:set-test-ask"));
    app.press("id:set-test").unwrap();
    until(&mut app, "the password question again", |a| shows(a, "id:set-test-secret"));
    app.type_text("id:set-test-secret", "hunter2").unwrap();
    app.press("id:set-test-secret-go").unwrap();
    until(&mut app, "signed in with the password", |a| has_part(a, "Signed in as pi") && !shows(a, "id:set-test-ask"));
    assert!(none_saved());

    // ---- ADB: its state in words; the Test row is there too.
    app.press("id:set-kind-adb").unwrap();
    // The SSH host typed is an address to ADB, so Enter by hand is open on Wi-Fi: USB drops it.
    until(&mut app, "the ADB form", |a| shows(a, "id:set-adb-by-usb") && shows(a, "id:set-test"));
    app.press("id:set-adb-by-usb").unwrap();
    until(&mut app, "the serial by hand", |a| shows(a, "id:set-adb-serial"));
    app.type_text("id:set-adb-serial", "R58Nunauth").unwrap();
    app.press("id:set-test").unwrap();
    until(&mut app, "unauthorized", |a| has_part(a, "unauthorized: accept the prompt on the phone"));
    retype(&mut app, "id:set-adb-serial", "T1offline");
    app.press("id:set-test").unwrap();
    until(&mut app, "offline", |a| has_part(a, "offline: unplug it"));
    retype(&mut app, "id:set-adb-serial", "R58N");
    app.press("id:set-test").unwrap();
    until(&mut app, "ready", |a| has_part(a, "Pixel 7 · device"));
    assert!(none_saved(), "no Test saves");
    let tested = probed();

    // ---- Add does not run Test first.
    app.press("id:set-kind-ssh").unwrap();
    until(&mut app, "the SSH form", |a| shows(a, "id:set-user"));
    app.type_text("id:set-name", "lab-1").unwrap();
    retype(&mut app, "id:set-host", "10.0.0.5");
    retype(&mut app, "id:set-user", "pi");
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "added", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-lab-1"));
    assert_eq!(probed(), tested, "Add tests nothing");
    assert_eq!(saved("lab-1").map(|d| (d.kind, d.host)), Some((Kind::Ssh, "10.0.0.5".to_string())));

    // ---- A saved Device's Settings tests what the form holds, not what is saved; Save is still needed.
    app.press("id:dev-lab-1").unwrap();
    until(&mut app, "Settings", |a| shows(a, "id:dev-settings") && shows(a, "id:set-test"));
    retype(&mut app, "id:set-host", "down.lab");
    app.press("id:set-test").unwrap();
    until(&mut app, "no answer from the draft's host", |a| has_part(a, "No answer from down.lab:22"));
    assert_eq!(fake.probed.lock().unwrap().last().map(|d| d.host.clone()), Some("down.lab".to_string()));
    assert_eq!(saved("lab-1").map(|d| d.host), Some("10.0.0.5".to_string()), "Test saved nothing");
}
