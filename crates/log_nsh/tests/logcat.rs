//! Follow logcat (openspec adb-logcat, 7.3; headless, `nsh-testing`) over a
//! `FakeRemote`: "Follow logcat" from the Open picker saves "pixel-7" once
//! and reuses it the second time; the App field names the source and is what
//! is followed; a Logcat reads with the logcat format; a lost Logcat shows
//! its Break and goes on; Edit… changes the app in place. Its own test
//! binary: the config folder and the fake are per process.

use log_core::adb::advanced::{LogcatAdvanced, LogcatLayout, LogcatTime};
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

/// The "Runs: …" line of an Advanced part (empty while none is shown).
fn runs(app: &Headless) -> String {
    texts(app).into_iter().find(|t| t.starts_with("Runs: ")).unwrap_or_default()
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
    assert_eq!(fake.logcats(), vec![LogcatSpec { buffers: Vec::new(), packages: vec!["com.example.maps".into()], advanced: Default::default() }], "the row's app is followed");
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

    // ---- A Logcat without Advanced options is as before (openspec logcat-advanced, 7.2):
    // its old name and tooltip, no note in Sources, nothing more saved for it.
    const NO_DATES: &str = "no dates on these lines: ordered by the time they arrived";
    const ON_DEVICE: &str = "filtered on the device: lines left out there cannot be shown";
    let spaces_json = || std::fs::read_to_string(root.join("cfg").join("spaces.json")).unwrap_or_default();
    app.press("id:live-sources").unwrap();
    until(&mut app, "the plain Logcat in Sources", |a| has(a, "pixel-7:logcat · com.example.mail"));
    assert!(!has_part(&app, " · advanced") && !has(&app, NO_DATES) && !has(&app, ON_DEVICE), "{:?}", texts(&app));
    if app.hover("label:/ — pixel-7:logcat · com.example.mail$/").is_ok() {
        settle(&mut app, 300);
        assert!(!has(&app, "Advanced") && !has_part(&app, "layout: ") && !has_part(&app, "filter on device"), "the tooltip is as before: {:?}", texts(&app));
    }
    app.press_key("escape").unwrap();
    settle(&mut app, 100);
    for _ in 0..100 {
        if spaces_json().contains("\"Logcat\"") {
            break;
        }
        settle(&mut app, 50);
    }
    assert!(spaces_json().contains("\"Logcat\"") && !spaces_json().contains("advanced"), "nothing is saved for default options: {}", spaces_json());

    // ---- Edit…'s Advanced part: folded, then the "Runs:" line, what is refused, the greyed App field.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Edit…").unwrap();
    until(&mut app, "Edit… with Advanced", |a| shows(a, "id:logcat-edit") && shows(a, "id:logcat-edit-adv-toggle"));
    assert!(!shows(&app, "id:logcat-edit-adv-runs"), "Advanced is folded when the Logcat has no options: {:?}", texts(&app));
    app.press("id:logcat-edit-adv-toggle").unwrap();
    until(&mut app, "the Runs line", |a| shows(a, "id:logcat-edit-adv-runs"));
    let plain_runs = runs(&app);
    assert!(plain_runs.starts_with("Runs: logcat -v threadtime -v year -v zone") && plain_runs.contains("-b main,system,crash -T "), "{plain_runs}");
    app.type_text("id:logcat-edit-adv-filter", "OkHttp:D *:S").unwrap();
    until(&mut app, "the filter in Runs", |a| runs(a).ends_with("OkHttp:D '*:S'"));

    // An option that cannot serve a followed read: said under its field, never in the command, Save does nothing.
    const FILE: &str = "-f writes to a file on the device: nothing would come here";
    const BUFFERS: &str = "-c changes or reports on the buffers and ends: use /logcat-clear or /logcat-stats";
    let kept = fake.logcats().len();
    app.type_text("id:logcat-edit-adv-extra", "-f /sdcard/x").unwrap();
    until(&mut app, "-f refused", |a| has(a, FILE) && shows(a, "id:logcat-edit-adv-extra-refused"));
    assert!(!runs(&app).contains("/sdcard") && !runs(&app).contains(" -f"), "{}", runs(&app));
    app.press("id:logcat-edit-save").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:logcat-edit") && fake.logcats().len() == kept, "Save stays off while an option is refused: {:?}", texts(&app));
    app.clear("id:logcat-edit-adv-extra").unwrap();
    until(&mut app, "-f gone", |a| !has(a, FILE) && !shows(a, "id:logcat-edit-adv-extra-refused"));
    app.type_text("id:logcat-edit-adv-filter", " -c").unwrap();
    until(&mut app, "-c refused in the filter", |a| has(a, BUFFERS) && shows(a, "id:logcat-edit-adv-filter-refused"));
    app.press("id:logcat-edit-save").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:logcat-edit") && fake.logcats().len() == kept, "{:?}", texts(&app));
    app.clear("id:logcat-edit-adv-filter").unwrap();
    app.type_text("id:logcat-edit-adv-filter", "OkHttp:D *:S").unwrap();
    until(&mut app, "-c gone", |a| !has(a, BUFFERS));
    // A pid that is no number.
    app.type_text("id:logcat-edit-adv-pid", "abc").unwrap();
    until(&mut app, "pid error", |a| shows(a, "id:logcat-edit-adv-pid-error") && has_part(a, "a process id is a number such as 1234"));
    app.press("id:logcat-edit-save").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:logcat-edit") && fake.logcats().len() == kept, "{:?}", texts(&app));
    app.clear("id:logcat-edit-adv-pid").unwrap();
    until(&mut app, "pid ok", |a| !shows(a, "id:logcat-edit-adv-pid-error"));

    // Layout tag has no pid on its lines: the App field (com.example.mail) is greyed with its reason, never hidden.
    const NO_PID: &str = "the app filter needs a pid on each line: layout tag has none";
    assert!(!shows(&app, "id:logcat-edit-app-greyed") && !shows(&app, "id:logcat-edit-blocked"), "{:?}", texts(&app));
    app.press("id:logcat-edit-adv-layout-tag").unwrap();
    until(&mut app, "the App field greyed", |a| shows(a, "id:logcat-edit-app-greyed") && shows(a, "id:logcat-edit-blocked"));
    assert!(shows(&app, "id:logcat-edit-app") && shows(&app, &format!("label:{NO_PID}")), "the field is greyed, not hidden, its tooltip says why: {:?}", texts(&app));
    assert!(has(&app, NO_PID), "{:?}", texts(&app));
    app.press("id:logcat-edit-save").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:logcat-edit") && fake.logcats().len() == kept, "no Logcat of apps is saved with a layout that has no pid: {:?}", texts(&app));
    // It comes back as soon as the lines have a pid again.
    app.press("id:logcat-edit-adv-layout-threadtime").unwrap();
    until(&mut app, "the App field back", |a| !shows(a, "id:logcat-edit-app-greyed") && !shows(a, "id:logcat-edit-blocked"));

    // Brief, no app, filtered on the device: Save changes the Logcat in place.
    app.clear("id:logcat-edit-app").unwrap();
    app.press("id:logcat-edit-adv-layout-brief").unwrap();
    until(&mut app, "brief in Runs", |a| runs(a).starts_with("Runs: logcat -v brief") && !runs(a).contains("-v year") && runs(a).ends_with("OkHttp:D '*:S'"));
    app.press("id:logcat-edit-save").unwrap();
    until(&mut app, "edited with Advanced", |a| !shows(a, "id:logcat-edit"));
    let brief = LogcatAdvanced { layout: LogcatLayout::Brief, device_filter: "OkHttp:D *:S".into(), ..Default::default() };
    assert_eq!(fake.logcats().last().cloned(), Some(LogcatSpec { buffers: Vec::new(), packages: Vec::new(), advanced: brief }));

    // ---- Sources: "advanced" after the name, the options in the tooltip, the two notes.
    app.press("id:live-sources").unwrap();
    until(&mut app, "the advanced Logcat in Sources", |a| has(a, "pixel-7:logcat · advanced"));
    until(&mut app, "its notes", |a| has(a, NO_DATES) && has(a, ON_DEVICE));
    assert!(shows(&app, "label:/ — pixel-7:logcat · advanced$/"), "{:?}", texts(&app));
    app.hover("label:/ — pixel-7:logcat · advanced$/").unwrap();
    until(&mut app, "its options in the tooltip", |a| has_part(a, "layout: brief") && has_part(a, "filter on device: OkHttp:D *:S"));
    app.press_key("escape").unwrap();
    settle(&mut app, 100);
    // Saved with the Logcat; the options are written only when they are set.
    for _ in 0..100 {
        if spaces_json().contains("OkHttp:D *:S") {
            break;
        }
        settle(&mut app, 50);
    }
    assert!(spaces_json().contains("OkHttp:D *:S") && spaces_json().contains("brief"), "{}", spaces_json());

    // ---- The second Follow logcat reuses pixel-7.
    app.press_key("mod+o").unwrap();
    until(&mut app, "Android devices again", |a| shows(a, "id:pk-android-follow-R58N12"));
    app.press("id:pk-android-follow-R58N12").unwrap();
    settle(&mut app, 500);
    assert_eq!(adb_devices().len(), 1, "no second Device for the same phone");

    // ---- Follow logcat from the picker row with Advanced options: a layout with no pid greys the row's App
    // and Follow; with the options fixed, the Logcat is followed with them and Sources says what they mean.
    app.press_key("mod+o").unwrap();
    until(&mut app, "Android devices with Advanced", |a| shows(a, "id:pk-android-follow-R58N12") && shows(a, "id:pk-android-adv-R58N12-toggle"));
    app.press("id:pk-android-adv-R58N12-toggle").unwrap();
    until(&mut app, "the row's Runs line", |a| shows(a, "id:pk-android-adv-R58N12-runs"));
    assert!(runs(&app).starts_with("Runs: logcat -v threadtime -v year -v zone"), "{}", runs(&app));
    app.clear("id:pk-android-app-R58N12").unwrap();
    app.type_text("id:pk-android-app-R58N12", "com.example.maps").unwrap();
    app.press("id:pk-android-adv-R58N12-layout-tag").unwrap();
    until(&mut app, "App and Follow greyed", |a| shows(a, "id:pk-android-app-R58N12-greyed") && shows(a, "id:pk-android-follow-R58N12-greyed"));
    let before = fake.logcats().len();
    app.press("id:pk-android-follow-R58N12").unwrap();
    until(&mut app, "not followed", |a| has_part(a, "Not followed: the app filter needs a pid on each line: layout tag has none"));
    assert_eq!(fake.logcats().len(), before, "nothing was followed");
    // Time layout, µs, no app, a filter on the device.
    app.press("id:pk-android-adv-R58N12-layout-time").unwrap();
    app.press("id:pk-android-adv-R58N12-time-us").unwrap();
    until(&mut app, "the app back", |a| !shows(a, "id:pk-android-app-R58N12-greyed") && !shows(a, "id:pk-android-follow-R58N12-greyed"));
    app.clear("id:pk-android-app-R58N12").unwrap();
    app.type_text("id:pk-android-adv-R58N12-filter", "OkHttp:D *:S").unwrap();
    until(&mut app, "the row's command", |a| runs(a).starts_with("Runs: logcat -v time -v year -v zone -v usec") && runs(a).ends_with("OkHttp:D '*:S'"));
    app.press("id:pk-android-follow-R58N12").unwrap();
    let want = LogcatAdvanced { layout: LogcatLayout::Time, time: LogcatTime::Us, device_filter: "OkHttp:D *:S".into(), ..Default::default() };
    until(&mut app, "followed with the options", |_| fake.logcats().iter().any(|s| s.advanced == want && s.packages.is_empty()));
    settle(&mut app, 300);
    app.press("id:live-sources").unwrap();
    until(&mut app, "its row in Sources", |a| has(a, "pixel-7:logcat · advanced"));
    until(&mut app, "its device filter note", |a| has(a, ON_DEVICE));
    app.hover("label:/ — pixel-7:logcat · advanced$/").unwrap();
    until(&mut app, "its options in the tooltip", |a| has_part(a, "time: µs") && has_part(a, "layout: time"));
}
