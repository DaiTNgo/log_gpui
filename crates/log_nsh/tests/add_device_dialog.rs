//! Add Device (openspec add-device-dialog; headless, `nsh-testing`): the
//! button opens a dialog with the Device Settings form; nothing is written
//! until Add; the reason a save fails shows in the dialog; Duplicate goes
//! through the dialog; a kind change puts the usual port back. Its own
//! test binary: the config folder and the fake are per process.

use log_core::adb::DeviceState;
use log_nsh::device::{self, FakeRemote, Kind, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Point, Points, Size};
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

/// The box of `id` on screen: x, y, width, height.
fn bounds(app: &Headless, id: &str) -> (f32, f32, f32, f32) {
    let b = app.screen().layout(&format!("id:{id}")).unwrap().unwrap_or_else(|| panic!("{id} is not shown")).bounds;
    (b.origin.x.0, b.origin.y.0, b.size.width.0, b.size.height.0)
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
fn add_device_dialog() {
    let root = std::env::temp_dir().join(format!("log_nsh_add_device_dialog_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let fake = FakeRemote::new();
    fake.adb_found(Ok(vec![FakeRemote::adb_device("R58N", "Pixel_7", DeviceState::Device), FakeRemote::adb_device("emulator-5554", "sdk_gphone64_arm64", DeviceState::Device)]));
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
    let top_left = Point { x: Points(5.0), y: Points(5.0) };
    let text_of = |app: &Headless, id: &str| app.screen().input_text(id).ok().flatten().map(str::to_string).unwrap_or_default();
    let open_dialog = |app: &mut Headless| {
        app.press("id:open-files").unwrap();
        until(app, "the dialog", |a| shows(a, "id:add-dialog-add"));
    };

    // ---- The button with nothing else open: the dialog (the bug: it did nothing), nothing written.
    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);
    open_dialog(&mut app);
    assert!(none_saved(), "nothing is written before Add");
    assert!(shows(&app, "id:set-kind-ssh") && shows(&app, "id:set-kind-adb") && shows(&app, "id:set-host"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:set-delete") && !shows(&app, "id:set-refresh-config") && !shows(&app, "id:set-save"), "a new Device has no Remove, Source or Save");
    assert_eq!(text_of(&app, "id:set-name"), "", "Name starts empty");
    // The card is the picker's width, below its top, inside the window, and its foot (Add) is in view
    // however long the form: the body scrolls, not the card.
    let (cx, cy, cw, ch) = bounds(&app, "add-dialog");
    let (ax, ay, aw, ah) = bounds(&app, "add-dialog-add");
    assert_eq!(cw.round() as i32, 680, "the card's width");
    // The form has room: it is not collapsed to nothing between the head and the foot.
    let (_, ny, _, nh) = bounds(&app, "set-name");
    assert!(ch > 250.0 && nh > 10.0 && ny >= cy && ny + nh <= cy + ch, "the form shows in the card: name {:?} in card {:?}", (ny, nh), (cy, ch));
    assert!(cy >= 71.0 && cy + ch <= 900.0, "the card is inside the window: {:?}", (cx, cy, cw, ch));
    assert!(ax >= cx && ax + aw <= cx + cw && ay >= cy && ay + ah <= cy + ch + 0.5, "Add is inside the card: {:?} in {:?}", (ax, ay, aw, ah), (cx, cy, cw, ch));

    // ---- Name is its own row above the address, and says what an empty one becomes.
    let (_, ny2, nw, _) = bounds(&app, "set-name");
    let (_, hy, hw, _) = bounds(&app, "set-host");
    assert!(ny2 < hy && nw > hw - 1.0, "Name is a full-width row above Host: name {:?} host {:?}", (ny2, nw), (hy, hw));
    assert!(has_part(&app, "A name for this Device"), "{:?}", texts(&app));

    // ---- Add with nothing typed: the dialog stays, the reason is on its foot (an empty Name is not it).
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the reason", |a| shows(a, "id:add-dialog-error"));
    assert!(has_part(&app, "Enter an address") && !has_part(&app, "A Device needs a name"), "{:?}", texts(&app));
    assert!(none_saved());

    // ---- A name and a user, no address: "Enter an address"; an edit clears the line.
    app.type_text("id:set-name", "lab-1").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the address is asked", |a| has_part(a, "Enter an address"));
    assert!(shows(&app, "id:add-dialog-add") && none_saved());
    app.type_text("id:set-host", "10.0.0.5").unwrap();
    until(&mut app, "the line goes with the edit", |a| !has_part(a, "Enter an address"));

    // ---- Enter in a one-line field is Add: saved, closed, the row accented, no tab, not connected.
    app.type_text("id:set-host", "\n").unwrap();
    until(&mut app, "added", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-lab-1"));
    assert!(shows(&app, "id:dev-just-added") && has_part(&app, "Added lab-1"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:tab-page-device-lab-1") && !shows(&app, "id:dev-settings"), "Add opens no tab");
    let d = saved("lab-1").expect("saved");
    assert_eq!((d.kind, d.host.as_str(), d.user.as_str(), d.port), (Kind::Ssh, "10.0.0.5", "pi", 22));
    until(&mut app, "the accent goes", |a| !shows(a, "id:dev-just-added") && shows(a, "id:dev-lab-1"));

    // ---- Backdrop: closes an untouched dialog, not a changed one; Esc and Cancel drop what was typed.
    open_dialog(&mut app);
    app.press_at("id:add-dialog-backdrop", top_left).unwrap();
    until(&mut app, "an untouched dialog closes on the backdrop", |a| !shows(a, "id:add-dialog-add"));
    open_dialog(&mut app);
    app.type_text("id:set-name", "x").unwrap();
    app.press_at("id:add-dialog-backdrop", top_left).unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:add-dialog-add") && text_of(&app, "id:set-name") == "x", "a changed dialog stays");
    app.press_key("escape").unwrap();
    until(&mut app, "Esc closes", |a| !shows(a, "id:add-dialog-add"));
    open_dialog(&mut app);
    assert_eq!(text_of(&app, "id:set-name"), "", "what was typed is gone");
    app.type_text("id:set-name", "y").unwrap();
    app.press("id:add-dialog-cancel").unwrap();
    until(&mut app, "Cancel closes", |a| !shows(a, "id:add-dialog-add"));
    assert_eq!(Store::load().devices().len(), 1, "Cancel saves nothing");

    // ---- A name taken.
    open_dialog(&mut app);
    app.type_text("id:set-name", "lab-1").unwrap();
    app.type_text("id:set-host", "10.0.0.6").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the name is taken", |a| has_part(a, "A Device is already called lab-1"));
    app.press_key("escape").unwrap();
    until(&mut app, "closed", |a| !shows(a, "id:add-dialog-add"));

    // ---- A Name typed is kept; an empty one takes the host (the next free one when taken), a Browser
    // browser-<port>, an ADB Device its serial.
    open_dialog(&mut app);
    app.type_text("id:set-name", "typed-name").unwrap();
    app.type_text("id:set-host", "bench-host").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "added under the typed name", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-typed-name"));
    assert_eq!(saved("typed-name").map(|d| d.host), Some("bench-host".to_string()));
    open_dialog(&mut app);
    app.type_text("id:set-host", "bench-host").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "added under the host", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-bench-host"));
    assert!(has_part(&app, "Added bench-host"), "{:?}", texts(&app));
    assert_eq!(saved("bench-host").map(|d| d.host), Some("bench-host".to_string()));
    open_dialog(&mut app);
    app.type_text("id:set-host", "bench-host").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the host is taken: the next free name", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-bench-host 2"));
    assert!(saved("bench-host 2").is_some());
    open_dialog(&mut app);
    app.press("id:set-kind-browser").unwrap();
    until(&mut app, "the Browser form", |a| shows(a, "id:set-browser-test"));
    assert!(has_part(&app, "browser-9222"), "the placeholder says the default: {:?}", texts(&app));
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the Browser added", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-browser-9222"));
    assert_eq!(saved("browser-9222").map(|d| (d.kind, d.port)), Some((Kind::Browser, 9222)));
    open_dialog(&mut app);
    app.press("id:set-kind-adb").unwrap();
    until(&mut app, "the ADB form", |a| shows(a, "id:set-adb-serial"));
    app.type_text("id:set-adb-serial", "bench-usb").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the ADB Device added under its serial", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-bench-usb"));
    assert_eq!(saved("bench-usb").map(|d| d.adb_serial), Some("bench-usb".to_string()));

    // ---- Agents: with Allow devices off, the line says when agents will see the Device.
    open_dialog(&mut app);
    until(&mut app, "the Agents line", |a| has_part(a, "Agents will see it once Allow devices is on in Settings › Agents."));
    app.press("id:add-dialog-cancel").unwrap();
    until(&mut app, "closed", |a| !shows(a, "id:add-dialog-add"));

    // ---- Nothing to reach, or a port that is not a port: the line says so, nothing is saved, and
    // what was typed is not turned into another port.
    let port_line = "Port is a number from 1 to 65535";
    let before = Store::load().devices().len();
    open_dialog(&mut app);
    app.type_text("id:set-name", "bench-adb").unwrap();
    app.press("id:set-kind-adb").unwrap();
    until(&mut app, "the ADB form", |a| shows(a, "id:set-adb-serial"));
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "a serial or an address is asked", |a| has_part(a, "Enter a serial (USB) or an address (Wi-Fi)"));
    assert_eq!(Store::load().devices().len(), before, "an ADB Device with nothing to reach is not saved");
    app.type_text("id:set-adb-serial", "R58N").unwrap();
    until(&mut app, "the line goes with the edit", |a| !has_part(a, "Enter a serial"));
    app.clear("id:set-port").unwrap();
    app.type_text("id:set-port", "70000").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "a port out of range is refused", |a| has_part(a, port_line));
    app.clear("id:set-port").unwrap();
    app.type_text("id:set-port", "22a").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "a port that is not digits is refused", |a| has_part(a, port_line));
    assert_eq!(text_of(&app, "id:set-port"), "22a", "the field keeps what was typed");
    assert!(saved("bench-adb").is_none());
    app.press("id:set-kind-browser").unwrap();
    until(&mut app, "the Browser form", |a| shows(a, "id:set-browser-test"));
    app.clear("id:set-port").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "a Browser with no port is refused", |a| has_part(a, port_line));
    assert!(saved("bench-adb").is_none());
    app.press("id:add-dialog-cancel").unwrap();
    until(&mut app, "closed", |a| !shows(a, "id:add-dialog-add"));
    open_dialog(&mut app);
    app.type_text("id:set-name", "lab-4").unwrap();
    app.type_text("id:set-host", "10.0.0.9").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.clear("id:set-port").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "a cleared SSH port is refused", |a| has_part(a, port_line));
    assert!(saved("lab-4").is_none(), "a cleared port is not saved as 22");
    app.type_text("id:set-port", "2222").unwrap();
    until(&mut app, "the line goes with the edit", |a| !has_part(a, port_line));
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "added with the port typed", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-lab-4"));
    assert_eq!(saved("lab-4").map(|d| d.port), Some(2222));

    // ---- A kind change puts the usual port back, unless the user typed one.
    open_dialog(&mut app);
    assert_eq!(text_of(&app, "id:set-port"), "22");
    app.press("id:set-kind-adb").unwrap();
    until(&mut app, "the ADB form", |a| shows(a, "id:set-adb-serial") && shows(a, "id:set-adb-found"));
    assert_eq!(text_of(&app, "id:set-port"), "5555");
    app.press("id:set-kind-ssh").unwrap();
    until(&mut app, "the SSH form", |a| shows(a, "id:set-user"));
    assert_eq!(text_of(&app, "id:set-port"), "22");
    app.type_text("id:set-port", "22").unwrap();
    app.press("id:set-kind-adb").unwrap();
    until(&mut app, "the ADB form again", |a| shows(a, "id:set-adb-serial"));
    assert_eq!(text_of(&app, "id:set-port"), "2222", "a typed port stays");
    app.press("id:add-dialog-cancel").unwrap();
    until(&mut app, "closed", |a| !shows(a, "id:add-dialog-add"));

    // ---- ADB: what adb sees fills the serial and, with Name empty, the Name; Pair with code… is there.
    open_dialog(&mut app);
    app.press("id:set-kind-adb").unwrap();
    until(&mut app, "what adb sees", |a| shows(a, "id:set-adb-found-R58N") && shows(a, "id:set-adb-found-emulator-5554"));
    assert!(shows(&app, "id:set-adb-pair-open"), "{:?}", texts(&app));
    app.press("id:set-adb-found-R58N").unwrap();
    until(&mut app, "the serial filled", |a| text_of(a, "id:set-adb-serial") == "R58N");
    let named = text_of(&app, "id:set-name");
    assert!(!named.is_empty(), "an empty Name takes the model's");
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the ADB Device added", |a| !shows(a, "id:add-dialog-add") && shows(a, &format!("id:dev-{named}")));
    let d = saved(&named).expect("saved");
    assert_eq!((d.kind, d.adb_serial.as_str(), d.port), (Kind::Adb, "R58N", 5555));

    // ---- A Name already typed is kept.
    open_dialog(&mut app);
    app.type_text("id:set-name", "bench-phone").unwrap();
    app.press("id:set-kind-adb").unwrap();
    until(&mut app, "what adb sees", |a| shows(a, "id:set-adb-found-emulator-5554"));
    app.press("id:set-adb-found-emulator-5554").unwrap();
    until(&mut app, "the serial filled", |a| text_of(a, "id:set-adb-serial") == "emulator-5554");
    assert_eq!(text_of(&app, "id:set-name"), "bench-phone");
    app.press("id:add-dialog-cancel").unwrap();
    until(&mut app, "closed", |a| !shows(a, "id:add-dialog-add"));

    // ---- Duplicate: the dialog filled, nothing saved until Add.
    let before = Store::load().devices().len();
    app.right_click("id:dev-lab-1").unwrap();
    app.choose_menu_item("Duplicate").unwrap();
    until(&mut app, "the dialog", |a| shows(a, "id:add-dialog-add"));
    assert_eq!(text_of(&app, "id:set-name"), "lab-1 copy");
    assert_eq!(text_of(&app, "id:set-host"), "10.0.0.5");
    assert_eq!(Store::load().devices().len(), before, "nothing saved yet");
    app.press("id:add-dialog-cancel").unwrap();
    until(&mut app, "closed", |a| !shows(a, "id:add-dialog-add"));
    assert_eq!(Store::load().devices().len(), before, "Cancel saves no copy");
    app.right_click("id:dev-lab-1").unwrap();
    app.choose_menu_item("Duplicate").unwrap();
    until(&mut app, "the dialog", |a| shows(a, "id:add-dialog-add"));
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the copy", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-lab-1 copy"));
    let c = saved("lab-1 copy").expect("saved");
    assert_eq!((c.host.as_str(), c.user.as_str()), ("10.0.0.5", "pi"));
    assert!(!shows(&app, "id:tab-page-device-lab-1 copy"), "Add opens no tab");
    app.right_click("id:dev-lab-1").unwrap();
    app.choose_menu_item("Duplicate").unwrap();
    until(&mut app, "the dialog", |a| shows(a, "id:add-dialog-add"));
    assert_eq!(text_of(&app, "id:set-name"), "lab-1 copy 2", "another name");
    app.press_key("escape").unwrap();
    until(&mut app, "closed", |a| !shows(a, "id:add-dialog-add"));

    // ---- The filter that hides the new row goes.
    app.type_text("id:dev-filter", "bench").unwrap();
    until(&mut app, "filtered", |a| !shows(a, "id:dev-lab-1"));
    open_dialog(&mut app);
    app.type_text("id:set-name", "lab-2").unwrap();
    app.type_text("id:set-host", "10.0.0.7").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.press("id:add-dialog-add").unwrap();
    until(&mut app, "the row shows", |a| shows(a, "id:dev-lab-2"));
    assert_eq!(text_of(&app, "id:dev-filter"), "", "the filter is cleared");

    // ---- ⌘Enter adds from anywhere in the form, Variables included (Enter there is a newline).
    open_dialog(&mut app);
    app.type_text("id:set-name", "lab-3").unwrap();
    app.type_text("id:set-host", "10.0.0.8").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.type_text("id:set-vars", "unit = api.service").unwrap();
    app.press_key("mod+enter").unwrap();
    until(&mut app, "added by ⌘Enter", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:dev-lab-3"));
    assert_eq!(saved("lab-3").map(|d| d.variables), Some(vec![("unit".to_string(), "api.service".to_string())]));

    // ---- Add and Connect: a save that fails keeps the dialog and connects nothing.
    open_dialog(&mut app);
    assert!(shows(&app, "id:add-dialog-add-connect"), "the foot has Add and Connect beside Add");
    app.press("id:add-dialog-add-connect").unwrap();
    until(&mut app, "the reason", |a| has_part(a, "Enter an address"));
    assert!(shows(&app, "id:add-dialog-add") && !shows(&app, "id:dev-shell") && !shows(&app, "id:dev-settings"), "a failed save opens no tab: {:?}", texts(&app));
    assert!(saved("lab-4").is_none());

    // ---- Add and Connect saves as Add does, then opens the Device's tab and connects (Shell for SSH).
    app.type_text("id:set-name", "lab-4").unwrap();
    app.type_text("id:set-host", "10.0.0.9").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.press("id:add-dialog-add-connect").unwrap();
    until(&mut app, "the tab and its Shell", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:tab-page-device-lab-4") && shows(a, "id:dev-shell"));
    until(&mut app, "connected", |a| has_part(a, "Connected"));
    assert!(shows(&app, "id:dev-lab-4"), "the row is in the dock");
    let d = saved("lab-4").expect("saved");
    assert_eq!((d.kind, d.host.as_str(), d.user.as_str(), d.port), (Kind::Ssh, "10.0.0.9", "pi", 22));

    // ---- ⌘⇧Enter is Add and Connect.
    open_dialog(&mut app);
    app.type_text("id:set-name", "lab-5").unwrap();
    app.type_text("id:set-host", "10.0.0.10").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.press_key("mod+shift+enter").unwrap();
    until(&mut app, "the tab", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:tab-page-device-lab-5") && shows(a, "id:dev-shell"));
    assert!(saved("lab-5").is_some());

    // ---- Add and Connect with no Name opens the tab of the name Add gave.
    open_dialog(&mut app);
    app.type_text("id:set-host", "connect-host").unwrap();
    app.type_text("id:set-user", "pi").unwrap();
    app.press("id:add-dialog-add-connect").unwrap();
    until(&mut app, "the tab of the default name", |a| !shows(a, "id:add-dialog-add") && shows(a, "id:tab-page-device-connect-host") && shows(a, "id:dev-shell"));
    assert!(saved("connect-host").is_some());

    // ---- Settings of a saved Device shows the same line beside Save.
    app.press("id:dev-lab-1").unwrap();
    until(&mut app, "Settings", |a| shows(a, "id:dev-settings") && shows(a, "id:set-host"));
    app.clear("id:set-host").unwrap();
    app.press("id:set-save").unwrap();
    until(&mut app, "the line beside Save", |a| shows(a, "id:set-error") && has_part(a, "Enter an address"));
    assert_eq!(saved("lab-1").map(|d| d.host), Some("10.0.0.5".to_string()), "the Device is as it was");
    // Settings has no default: an emptied Name is still refused there.
    app.type_text("id:set-host", "10.0.0.5").unwrap();
    app.clear("id:set-name").unwrap();
    app.press("id:set-save").unwrap();
    until(&mut app, "an emptied Name is refused", |a| has_part(a, "A Device needs a name"));
    assert!(saved("lab-1").is_some(), "the Device is as it was");
}
