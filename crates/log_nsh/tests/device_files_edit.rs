//! Device Files: Edit… (openspec files-edit-in-editor). A file of an SSH
//! Device is downloaded, opened with the editor of this computer, and
//! uploaded as it is saved: the upload keeps the file's permissions, a
//! failed one keeps the copy, a file changed on the Device is asked about
//! (Overwrite, Keep server's, Save as), Stop ends it, and a double click is
//! Edit (an archive opens as a copy, a file over 20 MB asks first).
//! Headless (`nsh-testing`), over a `FakeRemote`: no network, no editor (the
//! test saves the copy itself). Its own test binary: the config folder and
//! the fake are per process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Remote, Store};
use log_nsh::device_edit;
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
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

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to 6 s for `f`.
fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..120 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}\n{:?}", texts(app));
}

fn seed(root: &PathBuf) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/srv/app/".into();
    store.put("prod-2", &p2).unwrap();
    // The Editor setting: what the app hands to what opens the file.
    std::fs::write(root.join("cfg/settings.tsv"), "editor\tcode -r\n").unwrap();
}

/// Double click: two quick presses.
fn double_click(app: &mut Headless, id: &str) {
    app.press(id).unwrap();
    app.press(id).unwrap();
}

/// The id of the Editing row that has a Stop (the only one, or the last).
fn stop_id(app: &Headless) -> Option<String> {
    (1..300).map(|i| format!("id:dev-x-stop-{i}")).filter(|s| shows(app, s)).last()
}

#[test]
fn device_files_edit() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_files_edit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    std::fs::create_dir_all(root.join("downloads")).unwrap();
    let fake = FakeRemote::new();
    fake.put("/srv/app/config.yaml", "old: 1\n");
    fake.put("/srv/app/other.yaml", "other: 1\n");
    fake.put("/srv/app/shared.yaml", "mine: 0\n");
    fake.put("/srv/app/theirs.yaml", "theirs: 0\n");
    fake.put("/srv/app/hosts", "127.0.0.1 localhost\n");
    fake.refuse("/srv/app/hosts");
    fake.put("/srv/app/flaky.conf", "a: 1\n");
    fake.put("/srv/app/old.tar.gz", "x\n");
    fake.put("/srv/app/huge.log", &"line of a big log\n".repeat(1_300_000));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);
    let dev = Store::load().devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    // A file with a mode of its own: an upload must not change it.
    fake.chmod(&dev, "/srv/app/config.yaml", 0o600).unwrap();

    // The editor is the test: it notes what it was asked to open, and with what.
    let opened: Arc<Mutex<Vec<(PathBuf, String)>>> = Arc::default();
    let o2 = opened.clone();
    device_edit::set_opener(Some(Arc::new(move |p: &Path, editor: &str| {
        o2.lock().unwrap().push((p.to_path_buf(), editor.to_string()));
        Ok(())
    })));
    device_edit::set_timing(60, 120);
    let opened_of = |name: &str| opened.lock().unwrap().iter().filter(|(p, _)| p.file_name().is_some_and(|n| n == name)).count();
    let copy_of = |name: &str| opened.lock().unwrap().iter().rev().find(|(p, _)| p.file_name().is_some_and(|n| n == name)).map(|(p, _)| p.clone()).unwrap_or_else(|| panic!("{name} was not opened"));

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    app.press("id:dock-devices").unwrap();
    settle(&mut app, 200);
    app.press("id:dev-prod-2").unwrap();
    app.press("id:dev-prod-2").unwrap();
    until(&mut app, "connected", |a| has(a, "Connected · 38 ms"));
    until(&mut app, "listed", |a| shows(a, "id:dev-file-config.yaml"));

    // ---- The menu of a file: Edit… (bold, first), Open a copy, Follow.
    app.right_click("id:dev-file-config.yaml").unwrap();
    until(&mut app, "menu", |a| shows(a, "id:dev-m-edit"));
    let t = texts(&app);
    // "Open a copy" is also the selection bar's button, above the menu: look after Edit….
    let edit = t.iter().position(|y| y == "Edit…").unwrap_or_else(|| panic!("no Edit… in the menu: {t:?}"));
    let after = |x: &str| edit + t[edit..].iter().position(|y| y == x).unwrap_or_else(|| panic!("{x} not after Edit…: {t:?}"));
    assert!(after("Open a copy") < after("Follow in a Log Space"), "{t:?}");
    app.press("id:dev-m-edit").unwrap();

    // ---- Edit… downloads the file under its own name and opens it with the Editor setting.
    until(&mut app, "opened", |_| opened_of("config.yaml") == 1);
    let local = copy_of("config.yaml");
    assert!(local.ends_with("edit/prod-2/srv/app/config.yaml"), "{local:?}");
    assert_eq!(std::fs::read_to_string(&local).unwrap(), "old: 1\n");
    assert_eq!(opened.lock().unwrap()[0].1, "code -r", "the Editor setting is handed on");
    app.press("id:dev-panel-transfers").unwrap();
    until(&mut app, "editing row", |a| has_part(a, "Editing config.yaml"));
    assert!(stop_id(&app).is_some(), "an Editing row has Stop");

    // ---- Edit… on a file being edited only opens it again: nothing is read twice.
    app.press("id:dev-panel-files").unwrap();
    app.right_click("id:dev-file-config.yaml").unwrap();
    until(&mut app, "menu", |a| shows(a, "id:dev-m-edit"));
    app.press("id:dev-m-edit").unwrap();
    until(&mut app, "opened again", |_| opened_of("config.yaml") == 2);
    assert_eq!(fake.downloads.lock().unwrap().iter().filter(|p| *p == "/srv/app/config.yaml").count(), 1, "no second read");

    // ---- Saved in the editor: it goes up at once, over the file, whose mode stays.
    std::fs::write(&local, "new: 2\n").unwrap();
    until(&mut app, "uploaded", |_| fake.content("/srv/app/config.yaml").as_deref() == Some("new: 2\n"));
    assert_eq!(fake.perm_of("/srv/app/config.yaml"), 0o600, "the mode is kept");
    app.press("id:dev-panel-transfers").unwrap();
    until(&mut app, "saved time", |a| has_part(a, "Editing config.yaml · saved "));
    // A second save goes up too.
    std::fs::write(&local, "new: 3\n").unwrap();
    until(&mut app, "uploaded again", |_| fake.content("/srv/app/config.yaml").as_deref() == Some("new: 3\n"));

    // ---- Stop with everything uploaded: the row and the copy go, later saves go nowhere.
    until(&mut app, "stop", |a| stop_id(a).is_some());
    app.press(&stop_id(&app).unwrap()).unwrap();
    until(&mut app, "row gone", |a| !has_part(a, "Editing config.yaml"));
    assert!(!local.exists(), "the copy is deleted");

    // ---- No right to write: the note says so, and the copy stays.
    app.press("id:dev-panel-files").unwrap();
    app.right_click("id:dev-file-hosts").unwrap();
    until(&mut app, "menu", |a| shows(a, "id:dev-m-edit"));
    app.press("id:dev-m-edit").unwrap();
    until(&mut app, "hosts opened", |_| opened_of("hosts") == 1);
    let hosts = copy_of("hosts");
    std::fs::write(&hosts, "127.0.0.1 localhost\n10.0.0.1 db\n").unwrap();
    until(&mut app, "failure said", |a| has(a, "Upload failed: Permission denied. Your edit is kept."));
    assert!(hosts.exists(), "the copy stays");
    assert_eq!(fake.content("/srv/app/hosts").as_deref(), Some("127.0.0.1 localhost\n"));
    // Stop asks: the changes were not uploaded. Keep editing leaves it as it is.
    app.press("id:dev-panel-transfers").unwrap();
    app.press(&stop_id(&app).unwrap()).unwrap();
    until(&mut app, "asked", |a| shows(a, "id:dev-edit-unsaved"));
    assert!(has(&app, "hosts has changes not uploaded to prod-2"), "{:?}", texts(&app));
    app.press("id:dev-edit-keep").unwrap();
    until(&mut app, "question gone", |a| !shows(a, "id:dev-edit-unsaved"));
    assert!(hosts.exists());
    // Discard stops it and drops the copy.
    app.press(&stop_id(&app).unwrap()).unwrap();
    until(&mut app, "asked again", |a| shows(a, "id:dev-edit-unsaved"));
    app.press("id:dev-edit-discard").unwrap();
    until(&mut app, "discarded", |a| !shows(a, "id:dev-edit-unsaved") && !has_part(a, "Editing hosts"));
    assert!(!hosts.exists(), "the copy is deleted");

    // ---- The network is down when it is saved: kept; Stop > Upload sends it once it is back.
    app.press("id:dev-panel-files").unwrap();
    app.right_click("id:dev-file-flaky.conf").unwrap();
    until(&mut app, "menu", |a| shows(a, "id:dev-m-edit"));
    app.press("id:dev-m-edit").unwrap();
    until(&mut app, "flaky opened", |_| opened_of("flaky.conf") == 1);
    let flaky = copy_of("flaky.conf");
    fake.set_down(true);
    std::fs::write(&flaky, "a: 2\n").unwrap();
    until(&mut app, "failed", |a| has_part(a, "Upload failed: ") && has_part(a, "Your edit is kept."));
    fake.set_down(false);
    app.press("id:dev-panel-transfers").unwrap();
    app.press(&stop_id(&app).unwrap()).unwrap();
    until(&mut app, "asked", |a| shows(a, "id:dev-edit-unsaved"));
    app.press("id:dev-edit-upload").unwrap();
    until(&mut app, "sent", |_| fake.content("/srv/app/flaky.conf").as_deref() == Some("a: 2\n"));
    until(&mut app, "stopped", |a| !has_part(a, "Editing flaky.conf"));
    assert!(!flaky.exists(), "the copy goes once it is uploaded");

    // ---- Changed on the Device meanwhile: asked, nothing written; Save as keeps both.
    app.press("id:dev-panel-files").unwrap();
    app.right_click("id:dev-file-shared.yaml").unwrap();
    until(&mut app, "menu", |a| shows(a, "id:dev-m-edit"));
    app.press("id:dev-m-edit").unwrap();
    until(&mut app, "shared opened", |_| opened_of("shared.yaml") == 1);
    let shared = copy_of("shared.yaml");
    fake.put("/srv/app/shared.yaml", "somebody else: 1\n");
    std::fs::write(&shared, "mine: 1\n").unwrap();
    until(&mut app, "conflict asked", |a| shows(a, "id:dev-edit-conflict"));
    assert!(has(&app, "shared.yaml changed on prod-2 since you opened it"), "{:?}", texts(&app));
    assert!(has(&app, "Save as shared (1).yaml"), "{:?}", texts(&app));
    settle(&mut app, 500);
    assert_eq!(fake.content("/srv/app/shared.yaml").as_deref(), Some("somebody else: 1\n"), "nothing is written before the answer");
    app.press("id:dev-edit-save-as").unwrap();
    until(&mut app, "saved as", |_| fake.content("/srv/app/shared (1).yaml").as_deref() == Some("mine: 1\n"));
    assert_eq!(fake.content("/srv/app/shared.yaml").as_deref(), Some("somebody else: 1\n"), "the other change is not touched");
    until(&mut app, "question gone", |a| !shows(a, "id:dev-edit-conflict"));

    // ---- Overwrite: the save goes up over the other change.
    app.press("id:dev-panel-files").unwrap();
    app.right_click("id:dev-file-other.yaml").unwrap();
    until(&mut app, "menu", |a| shows(a, "id:dev-m-edit"));
    app.press("id:dev-m-edit").unwrap();
    until(&mut app, "other opened", |_| opened_of("other.yaml") == 1);
    let other = copy_of("other.yaml");
    fake.put("/srv/app/other.yaml", "changed by someone\n");
    std::fs::write(&other, "other: 2\n").unwrap();
    until(&mut app, "conflict asked", |a| shows(a, "id:dev-edit-conflict"));
    app.press("id:dev-edit-overwrite").unwrap();
    until(&mut app, "overwritten", |_| fake.content("/srv/app/other.yaml").as_deref() == Some("other: 2\n"));

    // ---- Keep server's: the Device's file is read over the copy, nothing is uploaded.
    app.press("id:dev-panel-files").unwrap();
    app.right_click("id:dev-file-theirs.yaml").unwrap();
    until(&mut app, "menu", |a| shows(a, "id:dev-m-edit"));
    app.press("id:dev-m-edit").unwrap();
    until(&mut app, "theirs opened", |_| opened_of("theirs.yaml") == 1);
    let theirs = copy_of("theirs.yaml");
    fake.put("/srv/app/theirs.yaml", "theirs: 1\n");
    std::fs::write(&theirs, "theirs: mine\n").unwrap();
    until(&mut app, "conflict asked", |a| shows(a, "id:dev-edit-conflict"));
    app.press("id:dev-edit-keep-server").unwrap();
    until(&mut app, "copy read over", |_| std::fs::read_to_string(&theirs).ok().as_deref() == Some("theirs: 1\n"));
    settle(&mut app, 500);
    assert_eq!(fake.content("/srv/app/theirs.yaml").as_deref(), Some("theirs: 1\n"));
    assert!(!shows(&app, "id:dev-edit-conflict"), "not asked again for the same change");

    // ---- A double click is Edit; an archive opens as a copy; a big file asks first.
    app.press("id:dev-panel-files").unwrap();
    let before = opened.lock().unwrap().len();
    double_click(&mut app, "id:dev-file-huge.log");
    until(&mut app, "big asked", |a| shows(a, "id:dev-edit-big"));
    assert!(has_part(&app, "huge.log is ") && has_part(&app, "Open a copy here instead?"), "{:?}", texts(&app));
    assert_eq!(opened.lock().unwrap().len(), before, "nothing is opened before the answer");
    assert!(!fake.downloads.lock().unwrap().iter().any(|p| p == "/srv/app/huge.log"), "nothing is read before the answer");
    app.press("id:dev-edit-big-edit").unwrap();
    until(&mut app, "big edited", |_| opened_of("huge.log") == 1);
    until(&mut app, "big question gone", |a| !shows(a, "id:dev-edit-big"));
    // The copy of an archive opens a Log Space of its own, which leaves the Device tab: last.
    let before = opened.lock().unwrap().len();
    double_click(&mut app, "id:dev-file-old.tar.gz");
    until(&mut app, "archive copied", |_| fake.downloads.lock().unwrap().iter().any(|p| p == "/srv/app/old.tar.gz"));
    assert_eq!(opened.lock().unwrap().len(), before, "an archive is not edited");

    // ---- Closing the Device's tab with changes not uploaded asks first, and shows the tab to answer in.
    app.press("id:tab-page-device-prod-2").unwrap();
    until(&mut app, "tab shown", |a| shows(a, "id:dev-files-panel") || shows(a, "id:dev-transfers"));
    app.press("id:dev-panel-files").unwrap();
    app.right_click("id:dev-file-hosts").unwrap();
    until(&mut app, "menu", |a| shows(a, "id:dev-m-edit"));
    app.press("id:dev-m-edit").unwrap();
    until(&mut app, "hosts opened again", |_| opened_of("hosts") == 2);
    let hosts = copy_of("hosts");
    std::fs::write(&hosts, "changed\n").unwrap();
    until(&mut app, "failure said", |a| has(a, "Upload failed: Permission denied. Your edit is kept."));
    app.press("id:close-tab-page-device-prod-2").unwrap();
    until(&mut app, "asked on close", |a| shows(a, "id:dev-edit-unsaved"));
    assert!(shows(&app, "id:tab-page-device-prod-2"), "the tab stays until it is answered");
    app.press("id:dev-edit-discard").unwrap();
    until(&mut app, "tab closed", |a| !shows(a, "id:tab-page-device-prod-2"));
    assert!(!hosts.exists(), "the discarded copy is deleted");
}
