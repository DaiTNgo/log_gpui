//! Device Files moving files (openspec files-panel-sftp-parity, B): the
//! Transfer queue (Files copied at once, here 3; the others Waiting),
//! Cancel and ×, uploading and
//! downloading whole folders, a name taken asked about (Overwrite, Skip,
//! Keep both), recursive Delete with its count, a file that will not go.
//! Headless (`nsh-testing`), over a `FakeRemote`.
//! Its own test binary: the config folder and the fake are per process.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::{Path, PathBuf};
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

fn count(app: &Headless, t: &str) -> usize {
    texts(app).iter().filter(|x| *x == t).count()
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

/// When the file `p` of this computer last changed, in seconds.
fn secs(p: &Path) -> u64 {
    std::fs::metadata(p).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

fn set_secs(p: &Path, s: u64) {
    let f = std::fs::OpenOptions::new().write(true).open(p).unwrap();
    f.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(s)).unwrap();
}

fn uri(p: &Path) -> String {
    format!("file://{}", p.display())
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
}

#[test]
fn device_files_transfer() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_files_transfer_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    // Files copied at once: 3, not the 4 of a new install.
    std::fs::write(root.join("cfg/settings.tsv"), "xferAtOnce\t3\n").unwrap();
    std::fs::create_dir_all(root.join("downloads")).unwrap();
    let fake = FakeRemote::new();
    fake.put("/srv/app/config.yaml", "old: 1\n");
    fake.put("/srv/app/app.log", "a\n");
    fake.put("/srv/app/logs/one.log", "1\n");
    fake.put("/srv/app/logs/deep/two.log", "22\n");
    fake.put("/srv/app/old/a.log", "a\n");
    fake.put("/srv/app/old/b.log", "b\n");
    fake.put("/srv/app/stuck/keep.log", "k\n");
    fake.refuse("/srv/app/stuck/keep.log");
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
    app.press("id:dev-prod-2").unwrap();
    app.press("id:dev-prod-2").unwrap();
    until(&mut app, "connected", |a| has(a, "Connected · 38 ms"));
    until(&mut app, "listed", |a| shows(a, "id:dev-file-config.yaml"));

    // ---- Six files dropped: three copy at once (the setting), three wait; a Cancel drops one that waits.
    let local = root.join("local");
    std::fs::create_dir_all(&local).unwrap();
    let mut uris = Vec::new();
    for i in 1..=6 {
        let p = local.join(format!("f{i}.bin"));
        std::fs::write(&p, vec![1u8; 100]).unwrap();
        uris.push(uri(&p));
    }
    fake.set_upload_ms(1500);
    app.drop_files("id:dev-drop-target", uris).unwrap();
    app.press("id:dev-panel-transfers").unwrap();
    until(&mut app, "three waiting", |a| count(a, "Waiting") == 3);
    // The sixth row is the last added: cancel it while it waits.
    let ids: Vec<String> = (1..200).map(|i| format!("id:dev-x-cancel-{i}")).filter(|s| shows(&app, s)).collect();
    assert_eq!(ids.len(), 6, "every running or waiting row has Cancel: {ids:?}");
    app.press(ids.last().unwrap()).unwrap();
    until(&mut app, "cancelled", |a| has(a, "Cancelled"));
    // × on a waiting row: cancelled, and the row goes.
    let waiting: Vec<String> = (1..200).map(|i| format!("id:dev-x-close-{i}")).filter(|s| shows(&app, s)).collect();
    assert_eq!(waiting.len(), 6, "every row has ×: {waiting:?}");
    let fifth = waiting[4].clone();
    app.press(&fifth).unwrap();
    until(&mut app, "the row went", |a| !shows(a, &fifth));
    until(&mut app, "the others done", |a| count(a, "Uploaded") == 4);
    assert!(fake.has("/srv/app/f4.bin") && !fake.has("/srv/app/f5.bin") && !fake.has("/srv/app/f6.bin"), "the cancelled ones never went");
    // × on a finished row: only that row goes.
    let first = waiting[0].clone();
    app.press(&first).unwrap();
    until(&mut app, "a done row went", |a| count(a, "Uploaded") == 3);
    app.press("id:dev-xclear").unwrap();
    fake.set_upload_ms(50);
    app.press("id:dev-panel-files").unwrap();
    settle(&mut app, 150);

    // ---- A folder uploads whole, as one row; a folder already there is merged.
    let tree = local.join("conf");
    std::fs::create_dir_all(tree.join("sub")).unwrap();
    std::fs::write(tree.join("a.yaml"), "a").unwrap();
    std::fs::write(tree.join("sub/b.yaml"), "b").unwrap();
    app.drop_files("id:dev-drop-target", vec![uri(&tree)]).unwrap();
    until(&mut app, "folder sent", |_| fake.content("/srv/app/conf/sub/b.yaml").as_deref() == Some("b"));
    app.press("id:dev-panel-transfers").unwrap();
    until(&mut app, "folder uploaded", |a| has_part(a, "Uploaded · 2/2 files"));
    // The folder keeps its time on the Device.
    let tree_secs = secs(&tree);
    until(&mut app, "folder time kept", |_| fake.mtime_of("/srv/app/conf/") == Some(tree_secs));
    app.press("id:dev-xclear").unwrap();

    // ---- A name already there: asked; Keep both, Skip, Overwrite.
    app.press("id:dev-panel-files").unwrap();
    let cfg = local.join("config.yaml");
    std::fs::write(&cfg, "new: 2\n").unwrap();
    app.drop_files("id:dev-drop-target", vec![uri(&cfg)]).unwrap();
    until(&mut app, "asked", |a| shows(a, "id:dev-clash"));
    assert!(has(&app, "config.yaml already exists in /srv/app/"), "{:?}", texts(&app));
    // The dialog floats over Files and says the size and time of both copies.
    assert!(shows(&app, "id:dev-dialog") && shows(&app, "id:dev-clash-there") && shows(&app, "id:dev-clash-new"), "{:?}", texts(&app));
    assert!(texts(&app).iter().filter(|t| t.starts_with("7 B")).count() >= 2, "both 7 bytes: {:?}", texts(&app));
    app.press("id:dev-clash-both").unwrap();
    until(&mut app, "kept both", |_| fake.has("/srv/app/config (1).yaml"));
    assert_eq!(fake.content("/srv/app/config.yaml").as_deref(), Some("old: 1\n"));
    app.drop_files("id:dev-drop-target", vec![uri(&cfg)]).unwrap();
    until(&mut app, "asked again", |a| shows(a, "id:dev-clash"));
    // Esc is its Cancel (Skip); Enter its main button (Keep both); Overwrite takes a click.
    app.press_key("escape").unwrap();
    settle(&mut app, 300);
    assert!(!shows(&app, "id:dev-clash") && !fake.has("/srv/app/config (2).yaml"), "skipped");
    app.drop_files("id:dev-drop-target", vec![uri(&cfg)]).unwrap();
    until(&mut app, "asked a third time", |a| shows(a, "id:dev-clash"));
    app.press_key("enter").unwrap();
    until(&mut app, "kept both again", |_| fake.has("/srv/app/config (2).yaml"));
    assert_eq!(fake.content("/srv/app/config.yaml").as_deref(), Some("old: 1\n"));
    app.drop_files("id:dev-drop-target", vec![uri(&cfg)]).unwrap();
    until(&mut app, "asked a fourth time", |a| shows(a, "id:dev-clash"));
    app.press("id:dev-clash-over").unwrap();
    until(&mut app, "overwritten", |_| fake.content("/srv/app/config.yaml").as_deref() == Some("new: 2\n"));

    // ---- An Overwrite cancelled halfway leaves the file as it was.
    app.press("id:dev-panel-transfers").unwrap();
    app.press("id:dev-xclear").unwrap();
    app.press("id:dev-panel-files").unwrap();
    fake.set_upload_ms(3000);
    std::fs::write(&cfg, "newer: 3\n").unwrap();
    app.drop_files("id:dev-drop-target", vec![uri(&cfg)]).unwrap();
    until(&mut app, "asked to overwrite", |a| shows(a, "id:dev-clash"));
    app.press("id:dev-clash-over").unwrap();
    app.press("id:dev-panel-transfers").unwrap();
    let running = || (1..400).map(|i| format!("id:dev-x-cancel-{i}")).collect::<Vec<_>>();
    until(&mut app, "the overwrite runs", |a| running().iter().any(|s| shows(a, s)));
    let c = running().into_iter().find(|s| shows(&app, s)).unwrap();
    app.press(&c).unwrap();
    until(&mut app, "cancelled", |a| has_part(a, "Cancelled"));
    settle(&mut app, 300);
    assert_eq!(fake.content("/srv/app/config.yaml").as_deref(), Some("new: 2\n"), "the file is as it was");
    fake.set_upload_ms(50);
    app.press("id:dev-xclear").unwrap();

    // ---- A connection lost halfway through an Overwrite: the same.
    fake.cut_uploads(true);
    app.press("id:dev-panel-files").unwrap();
    app.drop_files("id:dev-drop-target", vec![uri(&cfg)]).unwrap();
    until(&mut app, "asked to overwrite again", |a| shows(a, "id:dev-clash"));
    app.press("id:dev-clash-over").unwrap();
    app.press("id:dev-panel-transfers").unwrap();
    until(&mut app, "failed", |a| has_part(a, "Failed: Connection lost"));
    assert_eq!(fake.content("/srv/app/config.yaml").as_deref(), Some("new: 2\n"), "the file is as it was");
    fake.cut_uploads(false);
    app.press("id:dev-xclear").unwrap();
    app.press("id:dev-panel-files").unwrap();

    // ---- A new file keeps the local file's time and mode.
    let script = local.join("deploy.sh");
    std::fs::write(&script, "#!/bin/sh\n").unwrap();
    set_secs(&script, 1_700_000_000);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    app.drop_files("id:dev-drop-target", vec![uri(&script)]).unwrap();
    until(&mut app, "script sent", |_| fake.has("/srv/app/deploy.sh"));
    assert_eq!(fake.mtime_of("/srv/app/deploy.sh"), Some(1_700_000_000), "its time kept");
    #[cfg(unix)]
    assert_eq!(fake.perm_of("/srv/app/deploy.sh"), 0o755, "its mode kept");

    // ---- An Overwrite keeps the mode of the file it replaces.
    fake.put("/srv/app/secret.env", "a=1\n");
    fake.set_perm("/srv/app/secret.env", 0o600);
    let secret = local.join("secret.env");
    std::fs::write(&secret, "b=2\n").unwrap();
    app.drop_files("id:dev-drop-target", vec![uri(&secret)]).unwrap();
    until(&mut app, "asked about secret.env", |a| shows(a, "id:dev-clash"));
    app.press("id:dev-clash-over").unwrap();
    until(&mut app, "secret.env replaced", |_| fake.content("/srv/app/secret.env").as_deref() == Some("b=2\n"));
    assert_eq!(fake.perm_of("/srv/app/secret.env"), 0o600, "its mode stays");

    // ---- A file written in place: its row says so.
    fake.write_in_place("/srv/app/notes.txt");
    let notes = local.join("notes.txt");
    std::fs::write(&notes, "n\n").unwrap();
    app.drop_files("id:dev-drop-target", vec![uri(&notes)]).unwrap();
    app.press("id:dev-panel-transfers").unwrap();
    until(&mut app, "in place said", |a| has_part(a, "Uploaded · written in place"));
    app.press("id:dev-xclear").unwrap();
    app.press("id:dev-panel-files").unwrap();

    // ---- A folder downloads whole, its tree kept, under a name free in the Device's folder of the Download folder.
    std::fs::create_dir_all(root.join("downloads/prod-2/logs")).unwrap();
    until(&mut app, "logs listed", |a| shows(a, "id:dev-file-logs"));
    app.press("id:dev-file-logs").unwrap();
    app.press("id:dev-download").unwrap();
    until(&mut app, "folder downloaded", |_| root.join("downloads/prod-2/logs (1)/deep/two.log").exists());
    assert_eq!(std::fs::read_to_string(root.join("downloads/prod-2/logs (1)/one.log")).unwrap(), "1\n");
    app.press_key("escape").unwrap();

    // ---- Delete a folder that holds files: the count first, then all of it goes.
    until(&mut app, "old listed", |a| shows(a, "id:dev-more-old"));
    app.press("id:dev-more-old").unwrap();
    settle(&mut app, 150);
    app.press("id:dev-m-delete").unwrap();
    until(&mut app, "counted", |a| has_part(a, "Delete old/ (2 files, 1 folder) from prod-2?"));
    app.press("id:dev-delete-go").unwrap();
    until(&mut app, "deleted", |a| !fake.has("/srv/app/old/") && !shows(a, "id:dev-file-old"));
    assert!(!fake.has("/srv/app/old/a.log"));

    // ---- One file refused: the others go, the note says what stayed.
    app.press("id:dev-more-stuck").unwrap();
    settle(&mut app, 150);
    app.press("id:dev-m-delete").unwrap();
    until(&mut app, "asks", |a| shows(a, "id:dev-delete-go"));
    app.press("id:dev-delete-go").unwrap();
    until(&mut app, "reported", |a| has_part(a, "1 item not deleted: Permission denied"));
    assert!(fake.has("/srv/app/stuck/keep.log"));

    // ---- Two names taken, Apply to all: one answer for both.
    let (c1, c2) = (local.join("app.log"), local.join("config.yaml"));
    std::fs::write(&c1, "new app\n").unwrap();
    std::fs::write(&c2, "new: 3\n").unwrap();
    app.drop_files("id:dev-drop-target", vec![uri(&c1), uri(&c2)]).unwrap();
    until(&mut app, "asked once", |a| shows(a, "id:dev-clash-all"));
    app.press("id:dev-clash-all").unwrap();
    app.press("id:dev-clash-over").unwrap();
    until(&mut app, "both overwritten", |_| {
        fake.content("/srv/app/app.log").as_deref() == Some("new app\n") && fake.content("/srv/app/config.yaml").as_deref() == Some("new: 3\n")
    });
    assert!(!shows(&app, "id:dev-clash"), "asked once only");

    // ---- A folder dropped on one already there is merged: what is new goes, what clashes is asked.
    std::fs::write(tree.join("a.yaml"), "a2").unwrap();
    std::fs::write(tree.join("c.yaml"), "c").unwrap();
    app.drop_files("id:dev-drop-target", vec![uri(&tree)]).unwrap();
    until(&mut app, "a.yaml asked", |a| has(a, "a.yaml already exists in /srv/app/conf/"));
    until(&mut app, "c.yaml sent meanwhile", |_| fake.content("/srv/app/conf/c.yaml").as_deref() == Some("c"));
    app.press("id:dev-clash-skip").unwrap();
    settle(&mut app, 300);
    assert_eq!(fake.content("/srv/app/conf/a.yaml").as_deref(), Some("a"), "skipped");

    // ---- A file of a folder fails: the row says so; Retry copies only that file again, in the same row.
    let again = local.join("again");
    std::fs::create_dir_all(&again).unwrap();
    for i in 1..=6 {
        std::fs::write(again.join(format!("r{i}.bin")), vec![3u8; 40]).unwrap();
    }
    fake.set_upload_ms(600);
    app.press("id:dev-panel-files").unwrap();
    app.drop_files("id:dev-drop-target", vec![uri(&again)]).unwrap();
    app.press("id:dev-panel-transfers").unwrap();
    until(&mut app, "the folder runs", |a| has_part(a, "/6 files"));
    // The sixth waits its turn: gone from this computer, it cannot go.
    std::fs::remove_file(again.join("r6.bin")).unwrap();
    until(&mut app, "failed", |a| has_part(a, "Failed: 1 of 6 files failed"));
    assert!(!fake.has("/srv/app/again/r6.bin"));
    std::fs::write(again.join("r6.bin"), vec![3u8; 40]).unwrap();
    std::fs::write(again.join("r1.bin"), b"changed").unwrap();
    fake.set_upload_ms(50);
    let retry = (1..400).map(|i| format!("id:dev-x-retry-{i}")).find(|s| shows(&app, s)).expect("the failed row has Retry");
    app.press(&retry).unwrap();
    until(&mut app, "retried in the same row", |a| has_part(a, "Uploaded · 6/6 files") && !shows(a, &retry));
    assert!(fake.has("/srv/app/again/r6.bin"), "the file that failed went");
    assert_eq!(fake.content("/srv/app/again/r1.bin").map(|c| c.len()), Some(40), "the files copied before are not copied again");
    app.press("id:dev-xclear").unwrap();
    app.press("id:dev-panel-files").unwrap();

    // ---- Cancel a folder midway: what was copied stays, the rest never goes.
    let big = local.join("big");
    std::fs::create_dir_all(&big).unwrap();
    for i in 1..=8 {
        std::fs::write(big.join(format!("p{i}.bin")), vec![2u8; 50]).unwrap();
    }
    fake.set_upload_ms(800);
    app.drop_files("id:dev-drop-target", vec![uri(&big)]).unwrap();
    app.press("id:dev-panel-transfers").unwrap();
    // Three at a time: the first three are copied, the next three run.
    until(&mut app, "some copied", |a| has_part(a, "3/8 files"));
    let id = (1..400).map(|i| format!("id:dev-x-cancel-{i}")).find(|s| shows(&app, s)).expect("the folder's row has Cancel");
    app.press(&id).unwrap();
    until(&mut app, "folder cancelled", |a| has_part(a, "Cancelled · "));
    settle(&mut app, 1200);
    let sent = (1..=8).filter(|i| fake.has(&format!("/srv/app/big/p{i}.bin"))).count();
    assert!((3..8).contains(&sent), "{sent} of 8 sent");

    let _ = std::fs::remove_dir_all(&root);
}
