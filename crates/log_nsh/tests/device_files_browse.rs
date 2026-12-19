//! Device Files as an SFTP browser (openspec files-panel-sftp-parity, A,
//! 7b, 7c): sorting by the header, the quick Filter, Home, the Permissions
//! column, symlinks, clicks that select, the list's keys and type-ahead,
//! the menus (a row's, the empty space's), names typed on the row, Back
//! and Forward, the path's breadcrumb and suggestions, Open in Shell. Headless (`nsh-testing`), over a `FakeRemote`: no network.
//! Its own test binary: the config folder and the fake are per process.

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

fn has_part(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.contains(t))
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

/// Where each of `names` is on screen, top to bottom (by the order of the texts).
fn order(app: &Headless, names: &[&str]) -> Vec<usize> {
    let t = texts(app);
    names.iter().map(|n| t.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n} not shown: {t:?}"))).collect()
}

fn seed(root: &PathBuf) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/var/log/api/".into();
    store.put("prod-2", &p2).unwrap();
}

#[test]
fn device_files_browse() {
    let root = std::env::temp_dir().join(format!("log_nsh_device_files_browse_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    // Follow from Files: the Device's open Live Log Space (checked last).
    std::fs::write(root.join("cfg/settings.tsv"), "filesFollow\topen\n").unwrap();
    let fake = FakeRemote::new();
    // Sizes: worker.log biggest, app.log smallest; written in this order, so access.log is newest.
    fake.put("/var/log/api/app.log", "a\n");
    fake.put("/var/log/api/worker.log", "wwwwwwwwwwwwwwwwwwwwwwww\n");
    fake.put("/var/log/api/worker.log.1", "wwww\n");
    fake.put("/var/log/api/access.log", "aaaaaaaaaa\n");
    fake.put("/var/log/api/old/x.log", "x\n");
    fake.put("/home/deploy/.profile", "p\n");
    fake.link("/var/log/api/current.log", "app.log");
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    // The editor is the test: it notes the file it was asked to open.
    let opened: std::sync::Arc<std::sync::Mutex<Vec<PathBuf>>> = Default::default();
    let o2 = opened.clone();
    log_nsh::device_edit::set_opener(Some(Arc::new(move |p: &std::path::Path, _: &str| {
        o2.lock().unwrap().push(p.to_path_buf());
        Ok(())
    })));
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
    until(&mut app, "listed", |a| shows(a, "id:dev-file-app.log") && shows(a, "id:dev-file-worker.log"));
    // Upload and Download say their word in the toolbar.
    assert!(has(&app, "Upload") && has(&app, "Download"), "{:?}", texts(&app));

    // ---- Sorting: by name first, folders first; Size starts largest first, twice the other way.
    let names = ["old/", "access.log", "app.log", "worker.log"];
    let o = order(&app, &names);
    assert!(o.windows(2).all(|w| w[0] < w[1]), "by name, the folder first: {o:?}");
    app.press("id:dev-sort-size").unwrap();
    settle(&mut app, 150);
    let o = order(&app, &["old/", "worker.log", "access.log", "app.log"]);
    assert!(o.windows(2).all(|w| w[0] < w[1]), "Size starts largest first, the folder still first: {o:?}");
    assert!(has(&app, "Size ↓"));
    app.press("id:dev-sort-size").unwrap();
    settle(&mut app, 150);
    let o = order(&app, &["old/", "app.log", "access.log", "worker.log"]);
    assert!(o.windows(2).all(|w| w[0] < w[1]), "pressed again: smallest first: {o:?}");
    assert!(std::fs::read_to_string(root.join("cfg/files_view.tsv")).unwrap().contains("sort\tsize"), "kept");
    app.press("id:dev-sort-name").unwrap();
    settle(&mut app, 150);

    // ---- The quick Filter narrows the list, selects nothing, and says when nothing is left.
    // It opens in the path row: the list does not move (no layout shift).
    let list_top = |a: &Headless| a.screen().layout("id:dev-drop-target").unwrap().expect("the list").bounds.origin.y.0;
    let top = list_top(&app);
    app.press("id:dev-files-filter-toggle").unwrap();
    until(&mut app, "filter field", |a| shows(a, "id:dev-files-filter"));
    assert_eq!(list_top(&app), top, "the Filter opening moves the list");
    app.type_text("id:dev-files-filter", "WORKER").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:dev-file-worker.log") && shows(&app, "id:dev-file-worker.log.1"));
    assert!(!shows(&app, "id:dev-file-app.log") && !shows(&app, "id:dev-file-old"), "{:?}", texts(&app));
    assert!(has(&app, "Select files, or type a glob, to read them"), "nothing selected");
    app.clear("id:dev-files-filter").unwrap();
    app.type_text("id:dev-files-filter", "nope").unwrap();
    until(&mut app, "nothing left", |a| shows(a, "id:dev-files-filter-none"));
    app.press("id:dev-files-filter-close").unwrap();
    until(&mut app, "all back", |a| shows(a, "id:dev-file-app.log") && !shows(a, "id:dev-files-filter"));
    assert_eq!(list_top(&app), top, "the Filter closing moves the list");

    // ---- Symlinks: the link icon, and where it points in its label.
    assert!(shows(&app, "id:dev-link-current.log"), "a link has its mark");
    assert!(app.screen().count("label:→ app.log").unwrap_or(0) > 0, "its label says where it points");

    // ---- The Permissions column, from the header's Columns menu.
    app.press("id:dev-cols").unwrap();
    until(&mut app, "columns menu", |a| shows(a, "id:dev-cols-menu"));
    app.press("id:dev-col-perm").unwrap();
    until(&mut app, "perm column", |a| shows(a, "id:dev-perm-of-app.log"));
    assert!(has(&app, "-rw-r--r--") && has(&app, "drwxr-xr-x"), "{:?}", texts(&app));
    assert!(std::fs::read_to_string(root.join("cfg/files_view.tsv")).unwrap().contains("perm\ttrue"));
    app.press_key("escape").unwrap();
    settle(&mut app, 100);

    // ---- No checkboxes: a click selects only that row, a folder too (it does not open).
    assert!(!shows(&app, "id:dev-tick-app.log"), "no checkbox");
    app.press("id:dev-file-old").unwrap();
    settle(&mut app, 400);
    assert!(has(&app, "1 selected · 0 files to read"), "{:?}", texts(&app));
    assert!(shows(&app, "id:dev-file-app.log"), "a click on a folder does not open it");
    app.press("id:dev-file-app.log").unwrap();
    settle(&mut app, 400);
    assert!(has(&app, "1 selected: app.log"), "the click replaced the selection: {:?}", texts(&app));

    // ---- Shift-click selects a range; Cmd-click adds a folder, which is not read.
    app.press("id:dev-file-access.log").unwrap();
    app.hold_keys("shift", true).unwrap();
    app.press("id:dev-file-current.log").unwrap();
    app.hold_keys("shift", false).unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "3 selected: access.log, app.log, current.log"), "{:?}", texts(&app));
    assert!(has(&app, "Follow 3 files"), "the button counts: {:?}", texts(&app));
    app.hold_keys("mod", true).unwrap();
    app.press("id:dev-file-old").unwrap();
    app.hold_keys("mod", false).unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "4 selected · 3 files to read"), "{:?}", texts(&app));
    assert!(has(&app, "Follow 3 files"));

    // ---- Right-click: inside the selection, the menu is for all of it; outside, that row alone.
    app.right_click("id:dev-file-app.log").unwrap();
    until(&mut app, "menu", |a| shows(a, "id:dev-row-menu"));
    assert!(has(&app, "Follow 3 files") && has(&app, "4 selected · 3 files to read"), "kept: {:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 400);
    app.press("id:dev-file-access.log").unwrap();
    app.hold_keys("mod", true).unwrap();
    app.press("id:dev-file-app.log").unwrap();
    app.hold_keys("mod", false).unwrap();
    settle(&mut app, 150);
    app.right_click("id:dev-file-worker.log").unwrap();
    until(&mut app, "menu", |a| shows(a, "id:dev-row-menu"));
    assert!(has(&app, "1 selected: worker.log") && has(&app, "Follow in a Log Space"), "{:?}", texts(&app));
    app.press_key("escape").unwrap();
    settle(&mut app, 150);

    // ---- Clear, and Escape, unselect.
    app.press("id:dev-clear-selection").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Select files, or type a glob, to read them"), "{:?}", texts(&app));

    // ---- Keys, once the list was pressed: Escape unselects, Delete asks, F2 renames.
    app.press("id:dev-file-access.log").unwrap();
    app.press_key("escape").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Select files, or type a glob, to read them"), "Escape unselects: {:?}", texts(&app));
    app.press("id:dev-file-app.log").unwrap();
    app.press_key("delete").unwrap();
    until(&mut app, "asks", |a| shows(a, "id:dev-delete-ask"));
    assert!(has_part(&app, "Delete app.log from prod-2?"), "{:?}", texts(&app));
    app.press("id:dev-delete-cancel").unwrap();
    settle(&mut app, 100);
    assert!(fake.has("/var/log/api/app.log"), "nothing deleted");
    app.press_key("f2").unwrap();
    until(&mut app, "the name on its row is a field", |a| shows(a, "id:dev-rename-name") && shows(a, "id:dev-edit-row"));
    assert!(!shows(&app, "id:dev-file-app.log"), "the field stands in the row");
    app.press_key("escape").unwrap();
    until(&mut app, "Esc: the row again", |a| shows(a, "id:dev-file-app.log") && !shows(a, "id:dev-rename-name"));
    assert!(fake.has("/var/log/api/app.log"), "nothing renamed");
    app.press("id:dev-file-app.log").unwrap();
    // ↓ moves the cursor and the selection; Shift+↓ grows it; ⌘Space takes the cursor's row out, Space alone does nothing.
    app.press_key("down").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "1 selected: current.log"), "the selection follows the cursor: {:?}", texts(&app));
    app.press_key("shift+down").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "2 selected: current.log, worker.log"), "{:?}", texts(&app));
    app.press_key("space").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "2 selected: current.log, worker.log"), "Space alone does nothing: {:?}", texts(&app));
    app.press_key("mod+space").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "1 selected: current.log"), "⌘Space takes the cursor's row out: {:?}", texts(&app));
    // On the Mac ⌥Space does it too (⌘Space is often Spotlight's).
    app.press_key("alt+space").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "2 selected: current.log, worker.log"), "⌥Space puts it back: {:?}", texts(&app));
    app.press_key("alt+space").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "1 selected: current.log"), "{:?}", texts(&app));
    // Home and End: the first row and the last.
    app.press_key("end").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "1 selected: worker.log.1"), "{:?}", texts(&app));
    app.press_key("home").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "1 selected · 0 files to read"), "the folder is first: {:?}", texts(&app));
    // Type-ahead: letters typed within a second go to the first name they start, any case.
    app.press_key("w").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "1 selected: worker.log"), "{:?}", texts(&app));
    settle(&mut app, 1200);
    app.press_key("a").unwrap();
    app.press_key("p").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "1 selected: app.log"), "“ap”: {:?}", texts(&app));
    settle(&mut app, 1200);

    // ---- A double click on a folder opens it; Enter on a folder selected alone too; ⌘↑ goes up.
    app.press("id:dev-file-old").unwrap();
    app.press("id:dev-file-old").unwrap();
    until(&mut app, "in old/", |a| shows(a, "id:dev-file-x.log"));
    settle(&mut app, 800);
    app.press("id:dev-file-x.log").unwrap();
    // On the Mac, Backspace does not go up.
    app.press_key("backspace").unwrap();
    settle(&mut app, 300);
    assert!(shows(&app, "id:dev-file-x.log"), "Backspace on the Mac stays: {:?}", texts(&app));
    app.press_key("mod+up").unwrap();
    until(&mut app, "back up", |a| shows(a, "id:dev-file-old") && has(a, "1 selected · 0 files to read"));
    // ---- Back and Forward: the folder left is selected again.
    app.press_key("mod+[").unwrap();
    until(&mut app, "Back: old/", |a| shows(a, "id:dev-file-x.log"));
    app.press_key("mod+]").unwrap();
    until(&mut app, "Forward: the folder above, old/ selected", |a| shows(a, "id:dev-file-old") && has(a, "1 selected · 0 files to read"));
    app.press("id:dev-back").unwrap();
    until(&mut app, "the Back button", |a| shows(a, "id:dev-file-x.log"));
    app.press("id:dev-forward").unwrap();
    until(&mut app, "the Forward button", |a| shows(a, "id:dev-file-old"));
    // Not taken with the press on x.log (same place) as a double click.
    settle(&mut app, 800);
    app.press("id:dev-file-old").unwrap();
    app.press_key("enter").unwrap();
    until(&mut app, "in old/ again", |a| shows(a, "id:dev-file-x.log"));
    app.press_key("alt+up").unwrap();
    until(&mut app, "up again", |a| shows(a, "id:dev-file-app.log"));

    // ---- The path: a breadcrumb; a click makes it a field; a folder goes there only on Enter.
    assert!(shows(&app, "id:dev-crumb-api") && shows(&app, "id:dev-crumb-var"), "{:?}", texts(&app));
    app.press("id:dev-path").unwrap();
    until(&mut app, "the field", |a| a.screen().count("id:dev-path").unwrap_or(0) > 0 && shows(a, "id:dev-path-hint") && !shows(a, "id:dev-crumb-api"));
    app.clear("id:dev-path").unwrap();
    app.type_text("id:dev-path", "/var/log/api/o").unwrap();
    until(&mut app, "a folder suggested", |a| shows(a, "id:dev-suggest-old"));
    // A press on a suggestion takes it: the field stays a field, and goes on from the folder.
    app.press("id:dev-suggest-old").unwrap();
    settle(&mut app, 400);
    assert!(shows(&app, "id:dev-path-hint") && !shows(&app, "id:dev-crumb-api") && !shows(&app, "id:dev-suggest-old"), "a press on a suggestion completes it: {:?}", texts(&app));
    app.press_key("tab").unwrap();
    settle(&mut app, 500);
    assert!(shows(&app, "id:dev-file-app.log"), "typing does not go there: {:?}", texts(&app));
    app.submit("id:dev-path").unwrap();
    until(&mut app, "Enter goes there", |a| shows(a, "id:dev-file-x.log"));
    assert!(shows(&app, "id:dev-crumb-old"), "the breadcrumb again: {:?}", texts(&app));
    app.press("id:dev-crumb-api").unwrap();
    until(&mut app, "a part of the breadcrumb goes there", |a| shows(a, "id:dev-file-app.log"));
    // A glob in this folder dims what it does not match at once; Esc puts the path back.
    app.press("id:dev-path").unwrap();
    settle(&mut app, 200);
    app.clear("id:dev-path").unwrap();
    app.type_text("id:dev-path", "/var/log/api/w*").unwrap();
    until(&mut app, "the glob picks", |a| has(a, "w* in /var/log/api/ — 2 files now"));
    app.press_key("escape").unwrap();
    until(&mut app, "Esc: the path as it was", |a| shows(a, "id:dev-crumb-api") && !has_part(a, "w* in"));

    // ---- The empty space: a click selects nothing; a right click opens the folder's menu.
    app.press("id:dev-file-app.log").unwrap();
    settle(&mut app, 150);
    app.press("id:dev-drop-target").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "Select files, or type a glob, to read them"), "{:?}", texts(&app));
    app.press("id:dev-file-app.log").unwrap();
    settle(&mut app, 150);
    app.right_click("id:dev-drop-target").unwrap();
    until(&mut app, "the folder's menu", |a| shows(a, "id:dev-dir-menu"));
    assert!(has(&app, "New folder") && has(&app, "Upload here…") && has(&app, "Refresh") && has(&app, "Open in Shell"), "{:?}", texts(&app));
    assert!(has(&app, "1 selected: app.log"), "the selection stays: {:?}", texts(&app));
    // New folder: a row named “New folder” to type over; Enter makes it, selected.
    app.press("id:dev-dm-mkdir").unwrap();
    until(&mut app, "the new row", |a| shows(a, "id:dev-mkdir-name"));
    app.clear("id:dev-mkdir-name").unwrap();
    app.type_text("id:dev-mkdir-name", "archive").unwrap();
    app.submit("id:dev-mkdir-name").unwrap();
    until(&mut app, "made and selected", |a| shows(a, "id:dev-file-archive") && has(a, "1 selected · 0 files to read"));
    assert!(fake.has("/var/log/api/archive/"), "the folder is there");

    // ---- Keys typed in the Shell stay in the Shell.
    app.press("id:dev-file-worker.log").unwrap();
    app.type_text("id:dev-shell", "x").unwrap();
    app.press_key("backspace").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:dev-file-app.log"), "Backspace after typing in the Shell does not go up: {:?}", texts(&app));

    // ---- New file: an empty file, a name already there refused under the field, which stays.
    app.press("id:dev-newfile").unwrap();
    until(&mut app, "name field", |a| shows(a, "id:dev-newfile-name"));
    app.clear("id:dev-newfile-name").unwrap();
    app.type_text("id:dev-newfile-name", "notes.txt").unwrap();
    app.submit("id:dev-newfile-name").unwrap();
    until(&mut app, "made", |a| shows(a, "id:dev-file-notes.txt") && has(a, "1 selected: notes.txt"));
    assert_eq!(fake.content("/var/log/api/notes.txt").as_deref(), Some(""));
    app.press("id:dev-newfile").unwrap();
    until(&mut app, "name field", |a| shows(a, "id:dev-newfile-name"));
    app.clear("id:dev-newfile-name").unwrap();
    app.type_text("id:dev-newfile-name", "app.log").unwrap();
    app.submit("id:dev-newfile-name").unwrap();
    until(&mut app, "refused", |a| shows(a, "id:dev-edit-error") && has(a, "app.log already exists"));
    assert!(shows(&app, "id:dev-newfile-name"), "the field stays");
    assert_eq!(fake.content("/var/log/api/app.log").as_deref(), Some("a\n"), "not emptied");
    app.press_key("escape").unwrap();
    until(&mut app, "Esc: no new row", |a| !shows(a, "id:dev-newfile-name"));

    // ---- Open in Shell types cd into the Shell.
    app.press("id:dev-cd-here").unwrap();
    until(&mut app, "cd typed", |a| has_part(a, "cd '/var/log/api/'"));

    // ---- Home: the signed-in user's home folder.
    app.press("id:dev-home").unwrap();
    // Hidden files (a dot first) are hidden until the eye is pressed; it stays on.
    until(&mut app, "home, only hidden files in it", |a| shows(a, "id:dev-files-only-hidden"));
    assert!(!shows(&app, "id:dev-file-.profile"), "a hidden file stays hidden: {:?}", texts(&app));
    app.press("id:dev-hidden").unwrap();
    until(&mut app, "hidden files show", |a| shows(a, "id:dev-file-.profile"));
    app.press("id:dev-hidden").unwrap();
    until(&mut app, "hidden files hide again", |a| !shows(a, "id:dev-file-.profile"));
    app.press("id:dev-hidden").unwrap();
    until(&mut app, "hidden files show once more", |a| shows(a, "id:dev-file-.profile"));

    // ---- A double click on a file edits it (Follow is its own command): the editor opens that file alone.
    app.press("id:dev-file-.profile").unwrap();
    app.press("id:dev-file-.profile").unwrap();
    until(&mut app, "edited", |_| opened.lock().unwrap().iter().any(|p| p.ends_with("edit/prod-2/home/deploy/.profile")));
    assert_eq!(opened.lock().unwrap().len(), 1, "that file alone");

    // ---- Follow logs in it, on a folder with no .log file yet: Files waits (Cancel stops it),
    // and follows the first one that comes.
    app.press("id:tab-page-device-prod-2").unwrap();
    settle(&mut app, 200);
    app.press("id:dev-path").unwrap();
    settle(&mut app, 200);
    app.clear("id:dev-path").unwrap();
    app.type_text("id:dev-path", "/var/log/api/").unwrap();
    app.submit("id:dev-path").unwrap();
    until(&mut app, "api listed", |a| shows(a, "id:dev-file-archive"));
    app.right_click("id:dev-file-archive").unwrap();
    until(&mut app, "the folder's menu", |a| shows(a, "id:dev-m-follow-logs"));
    app.press("id:dev-m-follow-logs").unwrap();
    let top = list_top(&app);
    until(&mut app, "waiting", |a| has(a, "Waiting for *.log in /var/log/api/archive/…"));
    assert_eq!(list_top(&app), top, "waiting moves the list");
    app.press("id:dev-waiting-cancel").unwrap();
    until(&mut app, "cancelled", |a| !shows(a, "id:dev-waiting-logs"));
    app.right_click("id:dev-file-archive").unwrap();
    until(&mut app, "the menu again", |a| shows(a, "id:dev-m-follow-logs"));
    app.press("id:dev-m-follow-logs").unwrap();
    until(&mut app, "waiting again", |a| shows(a, "id:dev-waiting-logs"));
    fake.put("/var/log/api/archive/new.log", "2026-12-17 10:00:00.000 INFO up\n");
    // It looks again every "Look for new files every" (5 s).
    for _ in 0..200 {
        if has_part(&app, "Following new.log of prod-2") {
            break;
        }
        settle(&mut app, 50);
    }
    assert!(has_part(&app, "Following new.log of prod-2"), "{:?}", texts(&app));

    // ---- Follow from Files set to the open Live Log Space: app.log joins the one new.log opened.
    assert!(has_part(&app, "a new Live Log Space"), "the first Follow had none to join: {:?}", texts(&app));
    app.press("id:tab-page-device-prod-2").unwrap();
    settle(&mut app, 200);
    until(&mut app, "api listed again", |a| shows(a, "id:dev-file-app.log"));
    app.press("id:dev-file-app.log").unwrap();
    settle(&mut app, 150);
    app.press("id:dev-follow").unwrap();
    until(&mut app, "joined", |a| has_part(a, "Following app.log of prod-2 in "));
    assert!(!has_part(&app, "Following app.log of prod-2 in a new Live Log Space"), "{:?}", texts(&app));

    let _ = std::fs::remove_dir_all(&root);
}
