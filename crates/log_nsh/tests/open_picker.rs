//! The Open picker's choices (headless, `nsh-testing`): Follow files of this
//! Mac (Archives dimmed), files picked inside a zip (unpacked beside it), Options (⌘.), on a
//! Device "from the last hour" and Copy whole with the Rotated Files, Recent
//! saying how each opened, and Quick Connect's sign-in sentence. Its own test
//! binary: the config folder and the fake are per process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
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

fn has_start(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.starts_with(t))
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

fn pick(app: &mut Headless, q: &str) {
    app.press_key("mod+o").unwrap();
    settle(app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", q).unwrap();
    settle(app, 250);
}

fn press(app: &mut Headless, id: &str) {
    app.press(&format!("id:{id}")).unwrap();
    settle(app, 120);
}

#[test]
fn the_pickers_choices() {
    let root = std::env::temp_dir().join(format!("log_nsh_pick_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("here");
    std::fs::create_dir_all(dir.join("inner")).unwrap();
    std::fs::write(dir.join("a.log"), "2026-12-08 10:00:01.000 INFO mac one\n").unwrap();
    std::fs::write(dir.join("inner/x.log"), "2026-12-08 10:00:02.000 INFO zip x line\n").unwrap();
    std::fs::write(dir.join("inner/y.log"), "2026-12-08 10:00:03.000 INFO zip y line\n").unwrap();
    let ok = std::process::Command::new("zip").current_dir(&dir).args(["-q", "-r", "bundle.zip", "inner"]).status().map(|s| s.success()).unwrap_or(false);
    assert!(ok, "zip(1) makes the test archive");
    std::fs::remove_dir_all(dir.join("inner")).unwrap();
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let mut servers = ServerStore::default();
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", AuthMethod::Agent { socket: Default::default(), preferred_key: None })).unwrap();
    // `pw` in the host: the fake asks a password when connecting.
    servers.save(Server::new("vault", "pw.vault", "root", AuthMethod::Password)).unwrap();
    servers.save(Server::new("vault-2", "pw.vault2", "root", AuthMethod::Password)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/var/log/api/".into();
    store.put("prod-2", &p2).unwrap();
    let fake = FakeRemote::new();
    fake.put("/var/log/api/app.log", "2026-12-08 10:00:00.000 INFO api line\n");
    fake.put("/var/log/api/app.log.1", "2026-12-07 10:00:00.000 INFO old line\n");
    fake.put("/var/log/api/worker.log", "2026-12-08 10:00:01.000 WARN worker line\n");
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    let folder = format!("{}/", dir.display());

    // ---- Typing moves nothing (ticket 20): Back is there, off, on the start
    // list; the field, the count after it and the foot keep their places.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:pk-back-off") && !shows(&app, "id:pk-back"), "Back is off on the start list: {:?}", texts(&app));
    let field = |a: &Headless| a.screen().layout("id:pk-input").unwrap().expect("the field").bounds;
    let ticked = |a: &Headless| a.screen().layout("id:pk-ticked").unwrap().expect("the count's slot").bounds;
    let (f0, t0) = (field(&app), ticked(&app));
    app.type_text("id:pk-input", "/").unwrap();
    settle(&mut app, 250);
    assert!(shows(&app, "id:pk-back"), "Back is on once typed in");
    assert_eq!((field(&app), ticked(&app)), (f0, t0), "the field keeps its place and width");
    // A folder listed: its heading and `..` stay as a pattern is typed after it.
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &folder).unwrap();
    settle(&mut app, 250);
    let row_y = |a: &Headless| a.screen().layout("id:pk-file-a.log").unwrap().expect("a.log listed").bounds.origin.y;
    let y0 = row_y(&app);
    assert!(shows(&app, "id:pk-up"), "{:?}", texts(&app));
    app.type_text("id:pk-input", "a").unwrap();
    settle(&mut app, 250);
    assert!(shows(&app, "id:pk-up"), ".. stays with a pattern typed: {:?}", texts(&app));
    assert_eq!(row_y(&app), y0, "the rows keep their places as a pattern is typed");
    // Ticking a file: the count fills its slot, the field stays.
    press(&mut app, "pk-file-a.log");
    assert!(has(&app, "1 ticked"), "{:?}", texts(&app));
    assert_eq!((field(&app), ticked(&app)), (f0, t0), "the count has a fixed slot");
    app.press_key("escape").unwrap();
    settle(&mut app, 150);

    // ---- This Mac: Open or Follow is a choice of the sentence; Follow dims the archive.
    pick(&mut app, &folder);
    press(&mut app, "pk-file-a.log");
    assert!(has(&app, "Open") && has(&app, "a.log") && has(&app, "a new Static Log Space"), "{:?}", texts(&app));
    press(&mut app, "pk-lhow");
    press(&mut app, "pk-lhow-follow");
    assert!(has(&app, "Follow") && has(&app, "a new Live Log Space") && !has(&app, "archive — Static only"), "{:?}", texts(&app));
    assert!(!shows(&app, "id:pk-zip-bundle.zip"), "an archive cannot be followed, nor opened to pick");

    // ---- ⌘. shows Options, with the same choices laid out; again hides them.
    app.press_key("mod+.").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:pk-options-panel") && shows(&app, "id:pk-read-live"), "{:?}", texts(&app));
    app.press_key("mod+.").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:pk-options-panel"));

    // Follow: a Live Log Space of this Mac.
    press(&mut app, "pk-open");
    until(&mut app, "followed", |a| has(a, "mac one"));

    // ---- Files picked inside a zip open, the others in it do not; Done says so.
    pick(&mut app, &folder);
    press(&mut app, "pk-zip-bundle.zip");
    until(&mut app, "zip listed", |a| shows(a, "id:pk-entry-inner/x.log") && shows(a, "id:pk-entry-inner/y.log"));
    press(&mut app, "pk-entry-inner/x.log");
    assert!(has(&app, "x.log") && has(&app, "1 ticked"), "{:?}", texts(&app));
    press(&mut app, "pk-open");
    // The entry is unpacked beside the zip (ADR-0028), and the Done line says where.
    until(&mut app, "zip entry opened", |a| has(a, "zip x line") && has_start(a, "Unpacked to "));
    assert!(!has(&app, "zip y line"), "only the ticked entry: {:?}", texts(&app));
    assert!(dir.join("bundle/inner/x.log").is_file() && !dir.join("bundle/inner/y.log").exists(), "only the ticked entry is on disk");

    // ---- On a Device: from the last hour, then Copy whole with the Rotated Files.
    pick(&mut app, "prod-2");
    until(&mut app, "default logs ticked", |a| has(a, "app.log, worker.log") && has(a, "the newest lines"));
    press(&mut app, "pk-from");
    assert!(!app.screen().layout("id:pk-from-menu").unwrap().unwrap().clipped, "the menu fits in the dialog");
    press(&mut app, "pk-from-1h");
    assert!(has(&app, "the last hour"), "{:?}", texts(&app));
    press(&mut app, "pk-how");
    press(&mut app, "pk-how-copy");
    assert!(has(&app, "Copy whole") && has(&app, "into a new Static Log Space") && !has(&app, "the last hour"), "{:?}", texts(&app));
    press(&mut app, "pk-options");
    assert!(shows(&app, "id:pk-opt-rot") && has(&app, "app.log.1"), "the rotated file is named: {:?}", texts(&app));
    press(&mut app, "pk-opt-rot");
    press(&mut app, "pk-follow");
    for _ in 0..60 {
        if fake.downloads.lock().unwrap().iter().any(|p| p.ends_with("app.log.1")) {
            break;
        }
        settle(&mut app, 50);
    }
    let got = fake.downloads.lock().unwrap().clone();
    assert!(["app.log", "worker.log", "app.log.1"].iter().all(|f| got.iter().any(|p| p.ends_with(&format!("/{f}")))), "{got:?}");

    // ---- Recent says how each opened; ⋯ shows it in the picker to change first.
    app.press_key("mod+o").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Copy ⏎") && has(&app, "Follow ⏎") && has(&app, "Open ⏎"), "{:?}", texts(&app));
    assert!(has(&app, "prod-2:/var/log/api"), "a Device's Recent says where: {:?}", texts(&app));
    press(&mut app, "recent-edit-0");
    assert!(shows(&app, "id:pk-options-panel") && has(&app, "Copy whole"), "{:?}", texts(&app));

    // ---- Quick Connect: how to sign in is a choice of the sentence.
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", "ops@10.0.9.14:/var/log/").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Sign in to") && has(&app, "ssh-agent") && has(&app, "directly") && has(&app, "/var/log/"), "{:?}", texts(&app));
    press(&mut app, "pk-auth");
    press(&mut app, "pk-auth-key");
    press(&mut app, "pk-jump");
    press(&mut app, "pk-jump-prod-2");
    assert!(has(&app, "a key file") && has(&app, "through prod-2"), "{:?}", texts(&app));
    press(&mut app, "pk-connect");
    until(&mut app, "saved", |_| Store::load().devices().iter().any(|d| d.host == "10.0.9.14"));
    let d = Store::load().devices().into_iter().find(|d| d.host == "10.0.9.14").unwrap();
    assert!(d.sign_in == device::SignIn::Key && d.jump.as_deref() == Some("prod-2"), "{d:?}");

    // ---- ... and the picker stays, listing the new Device; no Device page opens.
    assert!(shows(&app, "id:picker"), "the picker stays open: {:?}", texts(&app));
    until(&mut app, "lists the new Device", |a| !has(a, "Sign in to") && shows(a, "id:pk-dir-api"));
    // `..` goes up the folders of the Device, naming the folder above; none at /.
    assert!(shows(&app, "id:pk-up") && has(&app, "var"), "the .. row names the folder above: {:?}", texts(&app));
    press(&mut app, "pk-up");
    until(&mut app, "up to /var/", |a| shows(a, "id:pk-dir-log"));
    press(&mut app, "pk-up");
    until(&mut app, "up to /", |a| shows(a, "id:pk-dir-var"));
    assert!(!shows(&app, "id:pk-up"), "no .. at /: {:?}", texts(&app));
    // Back is apart from up: where the picker was before, here /var/.
    press(&mut app, "pk-back");
    until(&mut app, "back to /var/", |a| shows(a, "id:pk-dir-log"));
    for _ in 0..6 {
        if !shows(&app, "id:pk-back") {
            break;
        }
        press(&mut app, "pk-back");
        settle(&mut app, 100);
    }
    assert!(has(&app, "Browse this Mac…") && !shows(&app, "id:pk-back"), "back to the start: {:?}", texts(&app));

    // ---- On this Mac too: .. goes up a folder (⌘↑ as well), Back back again.
    app.type_text("id:pk-input", "~/").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:pk-back") && !shows(&app, "id:pk-up"), "no .. at ~/: {:?}", texts(&app));
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("{}/", root.display())).unwrap();
    settle(&mut app, 200);
    press(&mut app, "pk-dir-here");
    assert!(shows(&app, "id:pk-file-a.log") && shows(&app, "id:pk-up"), "{:?}", texts(&app));
    let name = root.file_name().unwrap().to_string_lossy().into_owned();
    assert!(has(&app, &name), "the .. row names the folder above: {:?}", texts(&app));
    press(&mut app, "pk-up");
    assert!(shows(&app, "id:pk-dir-here"), "up to the typed folder: {:?}", texts(&app));
    press(&mut app, "pk-back");
    assert!(shows(&app, "id:pk-file-a.log"), "Back: into here again: {:?}", texts(&app));
    app.press_key("mod+up").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:pk-dir-here"), "⌘↑ goes up: {:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 150);

    // ---- Open Files has no ▾ menu on the Log Spaces dock; ⌘⇧O is the picker.
    assert!(shows(&app, "id:open-files") && !shows(&app, "id:open-more"), "no dropdown");
    app.press_key("mod+shift+o").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:picker") && shows(&app, "id:pk-quick-how") && shows(&app, "id:pk-back"), "Quick Connect is the picker: {:?}", texts(&app));
    // How to sign in is laid out before anything is typed; Back goes to the start list.
    press(&mut app, "pk-sign-password");
    press(&mut app, "pk-back");
    assert!(has(&app, "Browse this Mac…") && shows(&app, "id:pk-quick"), "{:?}", texts(&app));
    // ... and the row of the start list opens it too.
    press(&mut app, "pk-quick");
    assert!(shows(&app, "id:pk-quick-how"), "{:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 150);

    // ---- A Device that asks a password asks it in the picker; then its folder lists.
    pick(&mut app, "vault:/var/log/api/");
    until(&mut app, "asks the password", |a| shows(a, "id:dev-answer"));
    assert!(has(&app, "Connecting to vault") && shows(&app, "id:pk-connecting"), "{:?}", texts(&app));
    app.type_text("id:dev-answer", "secret").unwrap();
    press(&mut app, "dev-answer-go");
    until(&mut app, "lists the folder", |a| shows(a, "id:pk-rfile-app.log") && !shows(a, "id:pk-connecting"));
    app.press_key("escape").unwrap();
    settle(&mut app, 150);

    // ---- Cancel: why it did not connect, and Try again asks again.
    pick(&mut app, "vault-2:/var/log/api/");
    until(&mut app, "asks the password", |a| shows(a, "id:dev-answer"));
    press(&mut app, "pk-connect-cancel");
    until(&mut app, "says why", |a| shows(a, "id:pk-connect-error") && shows(a, "id:pk-connect-again"));
    press(&mut app, "pk-connect-again");
    until(&mut app, "asks again", |a| shows(a, "id:dev-answer"));
}
