//! Opening an Archive unpacks it beside itself (headless, `nsh-testing`,
//! ADR-0028): a dropped `bundle.zip` leaves `bundle/…` on disk and opens as
//! the Static Log Space "bundle", with "Unpacked to …" and a button to show
//! the folder; opening it again from Recent reuses the Unpacked Files (no
//! `bundle (2)/`, nothing said); ticking one entry in the Open picker writes
//! only that one; an Archive inside the Archive is written as a file and not
//! opened. Its own test binary: it sets the config folder before the engine
//! starts, and makes its Archives with zip(1) and tar(1) as `open_picker.rs`.

use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn has_start(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.starts_with(t))
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to 5 s for `f` (Archives unpack and files read off the UI thread).
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..100 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

fn press(app: &mut Headless, id: &str) {
    app.press(&format!("id:{id}")).unwrap();
    settle(app, 120);
}

/// ⌘O with `q` typed in the field.
fn pick(app: &mut Headless, q: &str) {
    app.press_key("mod+o").unwrap();
    settle(app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", q).unwrap();
    settle(app, 250);
}

/// Makes `zip_name` in `into` of what is in `stage` under `members`, then
/// clears `stage`.
fn zip(stage: &Path, into: &Path, zip_name: &str, members: &[&str]) {
    let ok = Command::new("zip").current_dir(stage).arg("-q").arg("-r").arg(into.join(zip_name)).args(members).status().map(|s| s.success()).unwrap_or(false);
    assert!(ok, "zip(1) makes {zip_name}");
    std::fs::remove_dir_all(stage).unwrap();
    std::fs::create_dir_all(stage).unwrap();
}

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn an_archive_unpacks_beside_itself_and_opens_what_came_out() {
    let root = std::env::temp_dir().join(format!("log_nsh_archive_unpack_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (stage, dl) = (root.join("stage"), root.join("dl"));
    std::fs::create_dir_all(&stage).unwrap();
    std::fs::create_dir_all(&dl).unwrap();
    // bundle.zip: var/log/app.log and var/log/sys.log.
    put(&stage.join("var/log/app.log"), "2026-12-08 10:00:01.000 INFO bundle app line\n");
    put(&stage.join("var/log/sys.log"), "2026-12-08 10:00:02.000 WARN bundle sys line\n");
    zip(&stage, &dl, "bundle.zip", &["var"]);
    // big.zip: two entries, of which only one is ticked.
    put(&stage.join("logs/app.log"), "2026-12-08 10:00:03.000 INFO big app line\n");
    put(&stage.join("logs/sys.log"), "2026-12-08 10:00:04.000 INFO big sys line\n");
    zip(&stage, &dl, "big.zip", &["logs"]);
    // nested.zip: app.log and an Archive of its own, day1.tar.gz.
    put(&stage.join("day1.log"), "2026-12-08 10:00:05.000 INFO day one inner line\n");
    let ok = Command::new("tar").current_dir(&stage).args(["-czf", "day1.tar.gz", "day1.log"]).status().map(|s| s.success()).unwrap_or(false);
    assert!(ok, "tar(1) makes day1.tar.gz");
    std::fs::remove_file(stage.join("day1.log")).unwrap();
    put(&stage.join("app.log"), "2026-12-08 10:00:06.000 INFO nested app line\n");
    zip(&stage, &dl, "nested.zip", &["day1.tar.gz", "app.log"]);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 800);

    // ---- Dropping bundle.zip: bundle/… beside it, the Log Space "bundle", and where it went.
    app.drop_files("id:start-page", vec![format!("file://{}", dl.join("bundle.zip").display())]).unwrap();
    until(&mut app, "bundle opened", |a| has(a, "bundle app line") && has(a, "bundle sys line"));
    let bundle = dl.join("bundle");
    assert!(bundle.join("var/log/app.log").is_file() && bundle.join("var/log/sys.log").is_file(), "unpacked beside the Archive");
    assert!(dl.join("bundle.zip").is_file(), "the Archive is not changed");
    assert!(has(&app, "bundle") && !has(&app, "bundle.zip"), "the Log Space is named after the Archive: {:?}", texts(&app));
    assert!(has(&app, "app.log") && !has(&app, "bundle.zip › app.log"), "files show as local files: {:?}", texts(&app));
    until(&mut app, "Unpacked to", |a| has_start(a, "Unpacked to ") && shows(a, "id:toast-action"));
    let said = texts(&app).into_iter().find(|t| t.starts_with("Unpacked to ")).unwrap();
    assert!(said.ends_with("/bundle"), "names the folder: {said}");

    // ---- Opened again from Recent (its Log Space removed first): the Unpacked Files are
    // used as they are on disk, nothing is unpacked, so there is no `bundle (2)/` and nothing said.
    let app_log = bundle.join("var/log/app.log");
    std::fs::write(&app_log, "2026-12-08 10:00:01.000 INFO bundle app line\n2026-12-08 10:00:09.000 INFO edited by hand\n").unwrap();
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Remove Log Space").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:space-1"), "removed: {:?}", texts(&app));
    assert!(bundle.join("var/log/app.log").is_file(), "Remove Log Space keeps the Unpacked Files");
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    press(&mut app, "recent-0");
    until(&mut app, "bundle opened again", |a| has(a, "edited by hand") && has(a, "bundle sys line"));
    assert!(!dl.join("bundle (2)").exists(), "no second folder");
    assert!(!has_start(&app, "Unpacked to ") && !shows(&app, "id:toast-action"), "nothing was unpacked, nothing said: {:?}", texts(&app));

    // ---- Ticking one entry of big.zip in the Open picker writes only that one.
    pick(&mut app, &format!("{}/", dl.display()));
    until(&mut app, "big.zip listed", |a| shows(a, "id:pk-zip-big.zip"));
    press(&mut app, "pk-zip-big.zip");
    until(&mut app, "big.zip's entries", |a| shows(a, "id:pk-entry-logs/app.log") && shows(a, "id:pk-entry-logs/sys.log"));
    press(&mut app, "pk-entry-logs/app.log");
    press(&mut app, "pk-open");
    until(&mut app, "big's app line", |a| has(a, "big app line"));
    assert!(dl.join("big/logs/app.log").is_file(), "the ticked entry is on disk");
    assert!(!dl.join("big/logs/sys.log").exists(), "the others are not written");
    assert!(!has(&app, "big sys line"), "{:?}", texts(&app));

    // ---- Later another entry is ticked: it joins the same folder.
    pick(&mut app, &format!("{}/", dl.display()));
    until(&mut app, "big.zip listed again", |a| shows(a, "id:pk-zip-big.zip"));
    press(&mut app, "pk-zip-big.zip");
    until(&mut app, "big.zip's entries again", |a| shows(a, "id:pk-entry-logs/sys.log"));
    // A tick the picker kept stays as it is; only sys.log must be on.
    if !has(&app, "2 ticked") {
        press(&mut app, "pk-entry-logs/sys.log");
    }
    press(&mut app, "pk-open");
    until(&mut app, "big's sys line", |a| has(a, "big sys line"));
    assert!(dl.join("big/logs/sys.log").is_file() && dl.join("big/logs/app.log").is_file(), "both are in big/");
    assert!(!dl.join("big (2)").exists(), "same folder, no second one");

    // ---- An Archive inside an Archive is written as a file, not unpacked, not opened.
    app.drop_files("id:statusbar", vec![format!("file://{}", dl.join("nested.zip").display())]).unwrap();
    until(&mut app, "nested opened", |a| has(a, "nested app line"));
    let nested = dl.join("nested");
    assert!(nested.join("day1.tar.gz").is_file(), "the inner Archive is a file");
    assert!(!nested.join("day1").exists() && !nested.join("day1.log").exists(), "it is not unpacked");
    assert!(!has(&app, "day one inner line") && !has(&app, "day1.tar.gz"), "it is not opened: {:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}
