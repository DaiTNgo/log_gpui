//! Live Log Spaces (headless, `nsh-testing`) over a `FakeRemote` whose files
//! grow when the test says: no network. Follow from ⌘O on a Device, new lines
//! added at the end, Pause with lines waiting, Clear, a lost connection and its
//! Break, Load more up to the Full Read Limit, a Remote Command, the palette's
//! Live commands, the menu of a Live Log Space's row (no Pause, Clear or Load
//! more; Reconnect while lost, Open Device), the Terminal there on a Device
//! only; a Focus Tab following new lines while its last row shows, on its
//! own, and standing still once scrolled up. Its own test binary: the config folder and the fake are per
//! process.

use log_core::live::SourceCommand;
use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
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

fn has_start(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.starts_with(t))
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn menu(app: &Headless) -> Vec<String> {
    app.menu().unwrap_or_default().into_iter().map(|e| e.label).filter(|l| !l.is_empty() && !l.starts_with('-')).collect()
}

/// The Log Format submenu a Live row has, as the menu lists it (the formats the app has when none was added).
fn log_format() -> Vec<&'static str> {
    vec!["Log Format > Auto-detect", "Log Format > Spring Boot", "Log Format > logcat", "Log Format > logcat (time)", "Log Format > logcat (brief)", "Log Format > logcat (process)", "Log Format > logcat (tag)", "Log Format > logcat (thread)", "Log Format > logcat (long)", "Log Format > logcat (Android Studio)", "Log Format > syslog", "Log Format > nginx access", "Log Format > JSON lines", "Log Format > Browser Console", "Log Format > OTLP JSON Lines"]
}

/// `before`, the Log Format submenu, `after`.
fn with_log_format(before: &[&str], after: &[&str]) -> Vec<String> {
    before.iter().copied().chain(log_format()).chain(after.iter().copied()).map(str::to_string).collect()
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

fn line(i: usize, level: &str) -> String {
    format!("2026-12-08 10:{:02}:{:02}.000 {level} api line {i}\n", i / 60, i % 60)
}

fn lines(from: usize, to: usize) -> String {
    (from..to).map(|i| line(i, "INFO")).collect()
}

fn seed(root: &PathBuf) {
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-3", "10.20.4.13", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let mut store = Store::load();
    let mut p2 = store.devices().into_iter().find(|d| d.name == "prod-2").unwrap();
    p2.default_logs = "/var/log/api/".into();
    store.put("prod-2", &p2).unwrap();
    // A small Live Window, so Load more and the Full Read Limit show with few lines.
    std::fs::write(root.join("cfg/settings.tsv"), "liveWindow\t20\nloadMore\t10\nfullRead\t35\n").unwrap();
}

/// The room between `sel`'s right edge and the view bar's: the same on every log tab.
fn to_bar_end(app: &Headless, sel: &str) -> f32 {
    let right = |s: &str| {
        let b = app.screen().layout(s).unwrap().unwrap_or_else(|| panic!("{s} not shown")).bounds;
        b.origin.x.0 + b.size.width.0
    };
    right("id:viewbar") - right(sel)
}

/// Where `sel`'s right edge is.
fn right_edge(app: &Headless, sel: &str) -> f32 {
    let b = app.screen().layout(sel).unwrap().unwrap_or_else(|| panic!("{sel} not shown")).bounds;
    b.origin.x.0 + b.size.width.0
}

fn open_on(app: &mut Headless, q: &str) {
    app.press_key("mod+o").unwrap();
    settle(app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", q).unwrap();
    settle(app, 250);
}

#[test]
fn live_log_spaces() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    seed(&root);
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    const WORKER: &str = "/var/log/api/worker.log";
    fake.put(APP, &lines(0, 3));
    fake.put(WORKER, &line(3, "WARN"));
    fake.put("/var/log/api/app.log.1", "old\n");
    fake.put("/var/log/big/big.log", &lines(0, 50));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- ⌘O with a Device's name: its Default Logs' folder, the logs in it ticked (not the rotated one).
    open_on(&mut app, "prod-2");
    until(&mut app, "listed", |a| shows(a, "id:pk-rfile-app.log") && shows(a, "id:pk-rfile-app.log.1"));
    until(&mut app, "default logs ticked", |a| has(a, "app.log, worker.log") && has(a, "the newest lines"));
    assert!(has(&app, "a new Live Log Space “prod-2”"), "{:?}", texts(&app));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "4 lines") && has(a, "Live · prod-2"));
    assert!(shows(&app, "id:live-following"), "Follow is on");
    assert!(shows(&app, "id:live-pause") && shows(&app, "id:live-clear"), "Pause and Clear in the top bar while live");
    let go_to_live = to_bar_end(&app, "id:go-to-time");
    assert!(has(&app, "api line 2") && has(&app, "api line 3"), "both files merged: {:?}", texts(&app));
    // A Live Log Space on a Device has the Terminal: ⌃` opens it, a tab of the Bottom View.
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 200);
    assert!(shows(&app, "id:terminal") && shows(&app, "id:bv-tab-term"), "{:?}", texts(&app));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:focus"));

    // ---- Open Files of this Mac does not offer the Live space as where files go.
    let here = root.join("here.log");
    std::fs::write(&here, "2026-12-08 10:00:00.000 INFO here\n").unwrap();
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.type_text("id:pk-input", &here.display().to_string()).unwrap();
    settle(&mut app, 200);
    app.press("id:pk-into").unwrap();
    settle(&mut app, 100);
    assert!(shows(&app, "id:pk-into-new") && !shows(&app, "id:pk-into-1"), "no Live space in the menu: {:?}", texts(&app));
    app.press_at("id:picker-backdrop", point(Points(10.0), Points(10.0))).unwrap(); // a corner: the dialog covers the middle
    settle(&mut app, 200);
    assert!(!shows(&app, "id:picker"), "the backdrop closes the picker: {:?}", texts(&app));

    // ---- New lines come at the end, and show.
    fake.grow(APP, &line(4, "ERROR"));
    until(&mut app, "appended", |a| has(a, "5 lines") && has(a, "api line 4"));
    assert!(shows(&app, "id:row-4"), "the newest row shows");

    // ---- Pause: lines wait, counted; the view does not change. Resume shows them.
    app.press("id:live-pause").unwrap();
    until(&mut app, "paused", |a| has(a, "Paused · 0 waiting"));
    fake.grow(APP, &lines(5, 8));
    until(&mut app, "waiting", |a| has(a, "Paused · 3 waiting"));
    assert!(has(&app, "5 lines"), "nothing added while Paused");
    assert!(has_start(&app, "Paused ") && texts(&app).iter().any(|t| t.contains("3 new lines are waiting")), "{:?}", texts(&app));
    app.press("id:live-resume").unwrap();
    until(&mut app, "resumed", |a| has(a, "8 lines") && has(a, "Live · prod-2"));
    assert!(!shows(&app, "id:live-paused"));

    // ---- Clear: only new lines show; the source is told to stop reading older ones.
    app.press("id:live-clear").unwrap();
    until(&mut app, "cleared", |a| has(a, "0 lines"));
    assert!(texts(&app).iter().any(|t| t.starts_with("prod-2:/var/log/api/app.log cleared") && t.contains("7 lines freed; the file on prod-2 is unchanged")), "{:?}", texts(&app));
    assert!(fake.told(APP).contains(&SourceCommand::Clear));
    fake.grow(APP, &line(8, "INFO"));
    until(&mut app, "a new line after Clear", |a| has(a, "1 lines") && has(a, "api line 8"));

    // ---- A lost connection: the status bar counts the tries; Retry now; back, a Break above the next line.
    fake.lose(APP);
    until(&mut app, "reconnecting", |a| has_start(a, "Reconnecting prod-2 · try 1 in"));
    assert!(shows(&app, "id:live-lost"), "{:?}", texts(&app));
    fake.retry_fails(APP);
    until(&mut app, "try 2", |a| has_start(a, "Reconnecting prod-2 · try 2 in"));
    app.press("id:live-retry").unwrap();
    settle(&mut app, 200);
    assert!(fake.told(APP).contains(&SourceCommand::Reconnect));
    fake.restore(APP);
    // A minute after the line before the drop: the Break explains it, so no Time Gap.
    fake.grow(APP, &line(69, "INFO"));
    until(&mut app, "back", |a| has(a, "2 lines") && has(a, "Live · prod-2"));
    assert!(!shows(&app, "id:live-lost"));
    assert!(shows(&app, "id:live-break-1"), "a Break above the first line after the drop: {:?}", texts(&app));
    assert!(texts(&app).iter().any(|t| t.starts_with("prod-2 · connection lost")));
    assert!(!shows(&app, "id:gap-2"), "no Time Gap under a Break: {:?}", texts(&app));

    // ---- A rotated file: a Break, and its lines go on.
    fake.rotate(APP, &line(10, "INFO"));
    until(&mut app, "rotated", |a| has(a, "3 lines") && texts(a).iter().any(|t| t.contains("rotated") && t.contains("this is line 1")));

    // ---- Next / Previous Break (palette only on a Live Log Space): the line under each Break, no wrap.
    let palette_run = |app: &mut Headless, q: &str, id: &str| {
        app.press_key("mod+k").unwrap();
        settle(app, 150);
        app.clear("id:pal-input").unwrap();
        app.type_text("id:pal-input", q).unwrap();
        settle(app, 150);
        assert!(shows(app, &format!("id:{id}")), "{id}: {:?}", texts(app));
        app.press(&format!("id:{id}")).unwrap();
        settle(app, 200);
    };
    app.press("id:gutter-1").unwrap();
    settle(&mut app, 100);
    assert!(has(&app, "1 of 3"), "{:?}", texts(&app));
    palette_run(&mut app, "next break", "pal-navigate-next_break");
    assert!(has(&app, "2 of 3") && shows(&app, "id:live-break-1"), "the line under “connection lost”: {:?}", texts(&app));
    palette_run(&mut app, "next break", "pal-navigate-next_break");
    assert!(has(&app, "3 of 3") && shows(&app, "id:live-break-2"), "the line under “rotated”: {:?}", texts(&app));
    palette_run(&mut app, "next break", "pal-navigate-next_break");
    assert!(has(&app, "3 of 3") && has(&app, "No Break after this line"), "{:?}", texts(&app));
    palette_run(&mut app, "previous break", "pal-navigate-prev_break");
    assert!(has(&app, "2 of 3"), "{:?}", texts(&app));
    palette_run(&mut app, "previous break", "pal-navigate-prev_break");
    assert!(has(&app, "2 of 3") && has(&app, "No Break before this line"), "{:?}", texts(&app));
    // The keys: `r` and ⇧R, in the Main View.
    app.press("id:gutter-1").unwrap();
    settle(&mut app, 100);
    app.press_key("r").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "2 of 3"), "r: {:?}", texts(&app));
    app.press_key("r").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "3 of 3"), "{:?}", texts(&app));
    app.press_key("shift+r").unwrap();
    settle(&mut app, 200);
    assert!(has(&app, "2 of 3"), "⇧R: {:?}", texts(&app));

    // ---- Load more on a file bigger than the Live Window (20): 10 older lines, Extended, back, the Full Read Limit (35).
    open_on(&mut app, "prod-2:/var/log/big/big.log");
    until(&mut app, "typed file", |a| has(a, "big.log") && has(a, "prod-2") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "big", |a| has(a, "20 lines") && has(a, "Live · prod-2"));
    assert!(has(&app, "prod-2:/var/log/big/big.log · older lines left the window (Live Window 20)"), "{:?}", texts(&app));

    // ---- The menu of a Live Log Space not shown: its sources, no Pause, Clear or Load more (they are in the top bar).
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), with_log_format(&["Follow other files…", "Open Device", "Download remote files…"], &["Rename…", "Remove Log Space"]), "connected: no Reconnect");
    app.close_menu().unwrap();
    assert!(shows(&app, "id:live-pause") && shows(&app, "id:live-clear"), "Pause and Clear stay in the top bar");
    // A file of it: no sources, no Pause, Clear or Load more.
    app.right_click("id:space-1-file-0").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), with_log_format(&["Edit…", "Download", "Open in new Log Space", "Copy path"], &["Rename…", "Remove from Log Space"]));
    app.close_menu().unwrap();
    // A Live Log Space not shown reads nothing (rule 44): put on Watch from its tab's menu, it reads on.
    app.right_click("id:tab-1").unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app)[0], "Watch", "{:?}", menu(&app));
    app.choose_menu_item("Watch").unwrap();
    // What it held back while not read lands and rebuilds the sidebar rows: wait it out.
    settle(&mut app, 300);
    // Lost: Reconnect shows, and tries at once on that space; the space shown does not change.
    let asked = |f: &FakeRemote| f.told(APP).iter().filter(|c| **c == SourceCommand::Reconnect).count();
    let before = asked(&fake);
    fake.lose(APP);
    fake.retry_fails(APP);
    let mut lost = false;
    for _ in 0..60 {
        app.right_click("id:space-1").unwrap();
        settle(&mut app, 50);
        lost = menu(&app).iter().any(|x| x == "Reconnect");
        if lost {
            break;
        }
        // A Live batch of it (it reads, on Watch) may have closed the menu already.
        let _ = app.close_menu();
    }
    assert!(lost, "Reconnect while a file is lost: {:?}", menu(&app));
    assert_eq!(menu(&app), with_log_format(&["Follow other files…", "Reconnect", "Open Device", "Download remote files…"], &["Rename…", "Remove Log Space"]));
    app.choose_menu_item("Reconnect").unwrap();
    settle(&mut app, 200);
    assert_eq!(asked(&fake), before + 1, "tried again at once");
    assert!(has(&app, "20 lines") && has(&app, "prod-2:/var/log/big/big.log · older lines left the window (Live Window 20)"), "big.log still shown: {:?}", texts(&app));
    fake.restore(APP);
    // Off Watch again: it stops reading.
    app.right_click("id:tab-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Watch").unwrap();
    // The reconnect's Live batch lands and rebuilds the sidebar rows: wait it out, or a menu opened in the same
    // instant is closed by it (the first right-click then shows nothing).
    settle(&mut app, 300);
    // The one-file space shown: its sources, then its file's items.
    app.right_click(&newest_row(&app)).unwrap();
    settle(&mut app, 100);
    assert_eq!(menu(&app), with_log_format(&["Follow other files…", "Open Device", "Edit…", "Download", "Copy path"], &["Rename…", "Remove Log Space"]));
    app.close_menu().unwrap();
    let load_more = right_edge(&app, "id:live-load-more");
    app.press("id:live-load-more").unwrap();
    until(&mut app, "loaded 10 more", |a| has(a, "30 lines"));
    assert_eq!(right_edge(&app, "id:live-load-more"), load_more, "Load more stays where it was pressed (ticket 17)");
    assert!(fake.told("/var/log/big/big.log").contains(&SourceCommand::SetWindow(30)));
    assert!(has(&app, "prod-2:/var/log/big/big.log · 30 lines held, Extended — new lines no longer push these out"), "{:?}", texts(&app));
    assert!(has(&app, "api line 20"), "the oldest line read shows");
    app.press("id:live-back-window").unwrap();
    until(&mut app, "back to the window", |a| has(a, "20 lines"));
    app.press("id:live-load-more").unwrap();
    until(&mut app, "30", |a| has(a, "30 lines"));
    app.press("id:live-load-more").unwrap();
    until(&mut app, "the Full Read Limit", |a| has(a, "35 lines") && has(a, "prod-2:/var/log/big/big.log · holds 35 lines, the Full Read Limit"));
    assert!(shows(&app, "id:live-open-full"));
    app.press("id:live-open-full").unwrap();
    until(&mut app, "opened in full", |_| root.join("downloads/big.log").exists());
    until(&mut app, "the copy opens as a Static Log Space", |a| has(a, "50 lines") && has(a, "Static · 1 file"));
    assert!(!shows(&app, "id:live-pause"), "no Pause on a Static tab");
    assert_eq!(to_bar_end(&app, "id:go-to-time"), go_to_live, "Go to time stays put between a Live and a Static tab (ticket 15)");

    // ---- A Remote Command: its output is the log.
    open_on(&mut app, "prod-2$ kubectl logs -f worker");
    until(&mut app, "command", |a| has(a, "kubectl logs -f worker") && !has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "command space", |a| has(a, "Live · prod-2") && has(a, "0 lines"));
    fake.grow("kubectl logs -f worker", &line(1, "INFO"));
    until(&mut app, "output", |a| has(a, "1 lines") && has(a, "api line 1"));

    // ---- The palette has the Live commands; Pause / Resume runs from it.
    app.press_key("mod+k").unwrap();
    settle(&mut app, 150);
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", "Pause").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "Live: Pause / Resume"), "{:?}", texts(&app));
    app.press_key("enter").unwrap();
    until(&mut app, "paused from the palette", |a| has(a, "Paused · 0 waiting"));

    // ---- A Live Log Space follows several Devices: in the picker, one of another Device can be chosen too (not dimmed).
    open_on(&mut app, "prod-3:/var/log/big/big.log");
    until(&mut app, "prod-3 file", |a| has(a, "big.log") && has(a, "prod-3") && has(a, "the newest lines"));
    app.press("id:pk-live-into").unwrap();
    settle(&mut app, 150);
    assert!(has(&app, "prod-2 2 (Live)"), "listed: {:?}", texts(&app));
    assert!(!has(&app, "prod-2 2 (Live on prod-2)"), "not dimmed: {:?}", texts(&app));
    app.press("id:pk-live-into").unwrap();
    app.press("id:pk-follow").unwrap();
    until(&mut app, "its own space", |a| has(a, "Live · prod-3"));

    // ---- Rename… on a Live Log Space: it keeps its lines and follows on under the new name.
    app.right_click(&newest_row(&app)).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Rename…").unwrap();
    settle(&mut app, 200);
    assert_eq!(app.screen().input_text("id:space-ask-input"), Ok(Some("prod-3")));
    app.clear("id:space-ask-input").unwrap();
    app.type_text("id:space-ask-input", "big on prod-3").unwrap();
    app.press("id:space-ask-go").unwrap();
    until(&mut app, "renamed", |a| has(a, "Renamed prod-3 to big on prod-3") && has(a, "big on prod-3") && has(a, "Live · prod-3"));
    fake.grow("/var/log/big/big.log", &line(50, "INFO"));
    until(&mut app, "still following", |a| has(a, "api line 50"));

    // ---- Remove Log Space asks nothing (Undo instead); it stops reading and takes it away.
    app.right_click(&newest_row(&app)).unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Remove Log Space").unwrap();
    settle(&mut app, 200);
    assert!(!shows(&app, "id:space-ask"), "{:?}", texts(&app));
    until(&mut app, "removed", |a| has(a, "Removed the Log Space big on prod-3 — the files stay where they are") && !has(a, "big on prod-3"));

    // ---- Remove from Log Space on one file of a Live Log Space of several: it is no longer followed.
    assert!(shows(&app, "id:space-1-file-1"), "{:?}", texts(&app));
    app.right_click("id:space-1-file-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Remove from Log Space").unwrap();
    until(&mut app, "file removed", |a| has(a, "Removed worker.log from prod-2 — it is no longer followed; the file on prod-2 is unchanged") && !shows(a, "id:space-1-file-1"));

    // ---- Closing the last tab of a Live Log Space stops it; opened again from the sidebar it follows again.
    let following = fake.following();
    app.press("id:close-tab-1").unwrap();
    until(&mut app, "prod-2 stopped", |a| !shows(a, "id:tab-1"));
    assert!(fake.told(APP).contains(&SourceCommand::Close), "its source closed at once");
    assert_eq!(fake.following(), following - 1);
    assert!(shows(&app, "id:space-1"), "it stays in the sidebar: {:?}", texts(&app));
    app.press("id:space-1").unwrap();
    until(&mut app, "prod-2 again", |a| shows(a, "id:tab-1") && has(a, "api line 10") && has(a, "Live · prod-2"));
    assert!(!has(&app, "api line 3"), "the removed worker.log is not followed again: {:?}", texts(&app));
    assert_eq!(fake.following(), following);
    assert_eq!(fake.starts.lock().unwrap().last(), Some(&(APP.to_string(), None)), "read from its Starting Time (none: its last lines)");

    // ---- A Live Glob: closed, its files stop and prod-3 is let go; opened again, it reads the files that match then (a Gone one does not come back).
    fake.put("/var/log/glob/a.log", &line(60, "INFO"));
    fake.put("/var/log/glob/b.log", &line(61, "WARN"));
    open_on(&mut app, "prod-3:/var/log/glob/*.log");
    until(&mut app, "glob typed", |a| has(a, "*.log — 2 files now") && has(a, "prod-3") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "glob space", |a| has(a, "api line 60") && has(a, "api line 61") && has(a, "Live · prod-3"));
    let id = (0..64).rev().find(|n| shows(&app, &format!("id:tab-{n}"))).unwrap();
    let following = fake.following();
    let let_go = fake.disconnected.lock().unwrap().iter().filter(|d| *d == "prod-3").count();
    app.press(&format!("id:close-tab-{id}")).unwrap();
    until(&mut app, "glob stopped", |a| !shows(a, &format!("id:tab-{id}")));
    assert_eq!(fake.following(), following - 2, "both files stop");
    assert_eq!(fake.disconnected.lock().unwrap().iter().filter(|d| *d == "prod-3").count(), let_go + 1, "nothing else reads prod-3: its connection ends");
    assert!(shows(&app, &format!("id:space-{id}")), "{:?}", texts(&app));
    fake.remove("/var/log/glob/b.log");
    fake.put("/var/log/glob/c.log", &line(62, "INFO"));
    app.press(&format!("id:space-{id}")).unwrap();
    until(&mut app, "glob again", |a| shows(a, &format!("id:tab-{id}")) && has(a, "api line 60") && has(a, "api line 62"));
    assert!(!has(&app, "api line 61"), "b.log is Gone: {:?}", texts(&app));
    assert_eq!(fake.following(), following);

    // ---- Open Device: the tab of the Device the Live Log Space reads from.
    app.right_click("id:space-1").unwrap();
    settle(&mut app, 100);
    app.choose_menu_item("Open Device").unwrap();
    until(&mut app, "prod-2's tab", |a| shows(a, "id:tab-page-device-prod-2"));

    // ---- A Live Log Space of this Mac: no Open Device, no Reconnect.
    app.press("id:open-files").unwrap();
    settle(&mut app, 200);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("{}/", root.display())).unwrap();
    until(&mut app, "listed here", |a| shows(a, "id:pk-file-here.log"));
    app.press("id:pk-file-here.log").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-lhow").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-lhow-follow").unwrap();
    settle(&mut app, 100);
    app.press("id:pk-open").unwrap();
    until(&mut app, "following here.log", |a| has(a, "Live · This Mac"));
    app.right_click(&newest_row(&app)).unwrap();
    settle(&mut app, 100);
    let items = menu(&app);
    assert!(items.iter().any(|x| x == "Follow other files…"), "{items:?}");
    assert!(!items.iter().any(|x| x == "Open Device" || x == "Reconnect"), "{items:?}");
    app.close_menu().unwrap();
    // No Terminal on a Live Log Space of this Mac: no tab, and ⌃` opens nothing.
    app.press_key("ctrl+`").unwrap();
    settle(&mut app, 150);
    assert!(!shows(&app, "id:terminal") && has(&app, "This Log Space has no Device to run commands on"), "{:?}", texts(&app));
    app.press_key("mod+j").unwrap();
    settle(&mut app, 150);
    assert!(shows(&app, "id:focus") && shows(&app, "id:bv-tab-insp") && !shows(&app, "id:bv-tab-term"), "{:?}", texts(&app));

    // ---- A Focus Tab keeps up with new lines while its last row shows, whatever
    // the Main View's Follow; scrolled up, it stays where it is.
    app.set_viewport(Size { width: Points(1400.0), height: Points(600.0) }).unwrap();
    settle(&mut app, 200);
    let add = |from: usize, to: usize| {
        use std::io::Write;
        std::fs::OpenOptions::new().append(true).open(&here).unwrap().write_all(lines(from, to).as_bytes()).unwrap();
    };
    // In sight: drawn, and not clipped away by the list around it.
    let in_sight = |a: &Headless, id: &str| shows(a, &format!("id:{id}")) && a.screen().layout(&format!("id:{id}")).ok().flatten().is_some_and(|l| !l.clipped);
    add(1, 16);
    until(&mut app, "15 more lines", |a| has(a, "16 lines"));
    app.clear("id:search").unwrap();
    app.type_text("id:search", "line").unwrap();
    // Listed while the (empty) tab was at its end: it shows the newest lines.
    until(&mut app, "the tab lists them", |a| has(a, "15 lines") && in_sight(a, "fp-row-16"));
    assert!(!in_sight(&app, "fp-row-2"), "more lines than the tab shows");
    // Following ↔ "Follow ↓ 1 new" moves nothing else in the status bar (ticket 14, row 1).
    let bounds = |a: &Headless, sel: &str| a.screen().layout(sel).unwrap().unwrap_or_else(|| panic!("{sel} not on screen")).bounds;
    assert!(shows(&app, "id:live-following"), "Following before the scroll");
    let (slot, format) = (bounds(&app, "id:follow-slot"), bounds(&app, "id:log-format"));
    // The Main View scrolled up (no Follow).
    app.wheel("id:grid", point(Points(0.0), Points(-5000.0))).unwrap();
    until(&mut app, "Main View scrolled up", |a| shows(a, "id:live-follow"));
    add(16, 17);
    until(&mut app, "the newest line in sight in the tab", |a| has(a, "17 lines") && has(a, "16 lines") && in_sight(a, "fp-row-17"));
    assert!(has(&app, "Follow ↓ 1 new"), "{:?}", texts(&app));
    assert_eq!((bounds(&app, "id:follow-slot"), bounds(&app, "id:log-format")), (slot, format), "the Follow slot and the Log Format keep their boxes");
    assert!(shows(&app, "id:live-follow") && in_sight(&app, "row-0"), "the Main View stays where it was");
    // Scrolled up, the tab stays; only its count grows.
    app.wheel("id:fp-list", point(Points(0.0), Points(-5000.0))).unwrap();
    until(&mut app, "tab at its top", |a| in_sight(a, "fp-row-2"));
    add(17, 18);
    until(&mut app, "counted", |a| has(a, "18 lines") && has(a, "17 lines"));
    settle(&mut app, 200);
    assert!(in_sight(&app, "fp-row-2") && !in_sight(&app, "fp-row-18"), "the rows in sight did not move");

    let _ = std::fs::remove_dir_all(&root);
}

/// The sidebar row of the Log Space opened last.
fn newest_row(app: &Headless) -> String {
    (0..64).rev().map(|n| format!("id:space-{n}")).find(|r| shows(app, r)).unwrap()
}
