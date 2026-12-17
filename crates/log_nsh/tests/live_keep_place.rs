//! A Live Log Space of two files keeps the line the user reads in place
//! while Follow is off (live-keep-place; headless, `nsh-testing`, over a
//! `FakeRemote`): lines of the other file merged in above the view, and the
//! oldest lines leaving the Live Window, move neither the line in view nor
//! the Line Selection; only rows that came below the view count as new; a
//! line at the top of the view that left takes the view to the oldest line
//! held; with Follow on, the view stays at the newest row. Its own test
//! binary: the config folder and the fake are per process.
//!
//! Row Order Time: the worker's lines are merged in above the view by their
//! time, the case that moves rows (a new Live Log Space starts in Received,
//! where its lines come last; `LOG_NSH_LIVE_ROW_ORDER` makes this one start
//! in Time, as the "By time" item of the Log Space menu would). Received has
//! its own tests (`row-order` 8.4).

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

const APP: &str = "/var/log/api/app.log";
const WORKER: &str = "/var/log/api/worker.log";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

/// The status bar counts `n` rows ("n lines", or "k of n" while a line is selected).
fn rows_are(app: &Headless, n: usize) -> bool {
    let (all, of) = (format!("{n} lines"), format!(" of {n}"));
    texts(app).iter().any(|t| *t == all || t.ends_with(&of))
}

/// "Follow ↓ k new": rows came below the view.
fn new_rows(app: &Headless) -> Option<String> {
    texts(app).into_iter().find(|t| t.starts_with("Follow ↓ ") && t.ends_with(" new"))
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

/// A line of `who` at `sec` seconds (and `ms`) past 10:01.
fn at(sec: usize, ms: usize, who: &str, i: usize) -> String {
    format!("2026-12-08 10:01:{sec:02}.{ms:03} INFO api {who} {i}\n")
}

/// app.log's lines `from..to`, one a second.
fn app_lines(from: usize, to: usize) -> String {
    (from..to).map(|i| at(i, 0, "app", i)).collect()
}

/// Drawn, and not clipped away by the list around it.
fn in_sight(app: &Headless, sel: &str) -> bool {
    shows(app, sel) && app.screen().layout(sel).ok().flatten().is_some_and(|l| !l.clipped)
}

/// Where the text `t` is on screen (its top).
fn y_of(app: &Headless, t: &str) -> f32 {
    let sel = format!("text:{t}");
    app.screen().layout(&sel).unwrap().unwrap_or_else(|| panic!("{t} not shown: {:?}", texts(app))).bounds.origin.y.0
}

/// The first row in sight, and its message.
fn top_row(app: &Headless) -> (usize, String) {
    let n = (0..200).find(|n| in_sight(app, &format!("id:row-{n}"))).unwrap_or_else(|| panic!("no row in sight: {:?}", texts(app)));
    let msg = texts(app).into_iter().find(|t| t.starts_with("api ") && shows(app, &format!("id:row-{n} >> text:{t}"))).unwrap_or_default();
    (n, msg)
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
    // A Live Window of 20 lines: app.log passes it with a few more.
    std::fs::write(root.join("cfg/settings.tsv"), "liveWindow\t20\nloadMore\t10\nfullRead\t35\n").unwrap();
}

#[test]
fn the_line_in_view_stays_while_rows_move_under_it() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_keep_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var(log_nsh::row_order::ENV_LIVE_ORDER, "time");
    }
    seed(&root);
    let fake = FakeRemote::new();
    // app 0..19 at 10:01:00..19; the worker's first line before them all.
    fake.put(APP, &app_lines(0, 20));
    fake.put(WORKER, "2026-12-08 10:00:00.000 INFO api wrk 0\n");
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(600.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.type_text("id:pk-input", "prod-2").unwrap();
    until(&mut app, "default logs ticked", |a| has(a, "app.log, worker.log"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| has(a, "21 lines") && has(a, "Live · prod-2"));
    // The Bookmarks panel, open before anything is measured: `b` adds the Line Selection to a Bookmark.
    app.press_key("mod+shift+b").unwrap();
    settle(&mut app, 200);

    // ---- Scrolled up, a little past the top: Follow is off.
    app.wheel("id:grid", point(Points(0.0), Points(-5000.0))).unwrap();
    until(&mut app, "scrolled up", |a| shows(a, "id:live-follow"));
    let row_h = app.screen().layout("id:row-1").unwrap().unwrap().bounds.size.height.0;
    app.wheel("id:grid", point(Points(0.0), Points(row_h * 8.0))).unwrap();
    settle(&mut app, 200);
    let (top, top_msg) = top_row(&app);
    assert!(top > 0 && shows(&app, "id:live-follow"), "past the top, not at the end: row {top}");
    // The Line Selection: app 12 (row 13), in sight.
    assert!(in_sight(&app, "id:gutter-14"), "{:?}", texts(&app));
    app.press("id:gutter-14").unwrap();
    settle(&mut app, 100);
    let y_top = y_of(&app, &top_msg);
    let y_sel = y_of(&app, "api app 12");

    // ---- Three lines of the worker sort above the view (10:01:00.5..02.5): the space is built again.
    fake.grow(WORKER, &(0..3).map(|i| at(i, 500, "wrk", i + 1)).collect::<String>());
    until(&mut app, "merged", |a| rows_are(a, 24));
    settle(&mut app, 300);
    assert_eq!((y_of(&app, &top_msg), y_of(&app, "api app 12")), (y_top, y_sel), "the lines in view did not move");
    assert_eq!(top_row(&app).1, top_msg, "the same line at the top");
    // Rows merged in above are not new to read: Follow counts none.
    assert_eq!(new_rows(&app), None, "{:?}", texts(&app));
    // The Line Selection is still app 12: `b` bookmarks it.
    app.press_key("b").unwrap();
    until(&mut app, "bookmarked", |a| shows(a, "id:bm-card-1"));
    assert!(shows(&app, "id:bm-card-1 >> text:/api app 12$/"), "the Line Selection followed its line: {:?}", texts(&app));

    // ---- Two lines of app.log at the end, below the view: counted as new.
    fake.grow(APP, &app_lines(20, 22));
    until(&mut app, "two new", |a| rows_are(a, 26) && new_rows(a).as_deref() == Some("Follow ↓ 2 new"));

    // ---- Three more: app.log holds 25, past its Live Window, and its oldest leave (app 0..4).
    fake.grow(APP, &app_lines(22, 25));
    until(&mut app, "trimmed", |a| rows_are(a, 24));
    settle(&mut app, 300);
    assert!(!shows(&app, "text:api app 0") && !shows(&app, "text:api app 4"), "the oldest left: {:?}", texts(&app));
    assert_eq!((y_of(&app, &top_msg), y_of(&app, "api app 12")), (y_top, y_sel), "no jump when older lines leave");

    // ---- The line at the top of the view leaves: the view goes to the oldest line held.
    app.wheel("id:grid", point(Points(0.0), Points(-5000.0))).unwrap();
    settle(&mut app, 200);
    for _ in 0..30 {
        if top_row(&app).1 == "api app 5" {
            break;
        }
        app.wheel("id:grid", point(Points(0.0), Points(row_h))).unwrap();
        settle(&mut app, 100);
    }
    let (n5, _) = top_row(&app);
    assert_eq!(top_row(&app).1, "api app 5", "app 5 at the top");
    assert!(n5 > 0, "past the top");
    // Three more: app 5, 6 and 7 leave.
    fake.grow(APP, &app_lines(25, 28));
    until(&mut app, "app 5 left", |a| !shows(a, "text:api app 5"));
    settle(&mut app, 300);
    assert!(in_sight(&app, "id:row-0"), "the oldest line held shows: {:?}", top_row(&app));
    assert!(texts(&app).iter().any(|t| t.contains("older lines left the window")), "under the Break: {:?}", texts(&app));

    // ---- Follow on: built again (a worker line sorts above) and trimmed, the view stays at the newest row.
    app.press("id:live-follow").unwrap();
    until(&mut app, "following again", |a| shows(a, "id:live-following"));
    fake.grow(WORKER, &at(30, 500, "wrk", 4));
    fake.grow(APP, &app_lines(28, 34));
    until(&mut app, "the newest", |a| shows(a, "text:api app 33"));
    settle(&mut app, 300);
    assert!(in_sight(&app, "text:api app 33") && shows(&app, "id:live-following"), "still at the newest row: {:?}", texts(&app));

    // ---- The File View of app.log (it holds app 14..33): scrolled up, its top line stays across a trim.
    app.press("id:space-1-file-0").unwrap();
    until(&mut app, "app's File View", |a| rows_are(a, 20) && !has(a, "api wrk 4"));
    app.wheel("id:grid", point(Points(0.0), Points(-5000.0))).unwrap();
    settle(&mut app, 200);
    for _ in 0..30 {
        if top_row(&app).1 == "api app 18" {
            break;
        }
        app.wheel("id:grid", point(Points(0.0), Points(row_h))).unwrap();
        settle(&mut app, 100);
    }
    let (view_top, view_msg) = top_row(&app);
    assert_eq!(view_msg, "api app 18", "app 18 at the top of the File View");
    assert!(view_top > 0 && shows(&app, "id:live-follow"), "scrolled up in the File View: row {view_top}");
    let (y_view, y_next) = (y_of(&app, &view_msg), y_of(&app, "api app 20"));
    // Four more lines: app 14..17 leave the Live Window, above the line at the top.
    fake.grow(APP, &app_lines(34, 38));
    assert_eq!(new_rows(&app), None, "nothing new yet: {:?}", texts(&app));
    until(&mut app, "File View built again", |a| new_rows(a).as_deref() == Some("Follow ↓ 4 new"));
    settle(&mut app, 300);
    assert_eq!((y_of(&app, &view_msg), y_of(&app, "api app 20")), (y_view, y_next), "the File View did not jump when older lines left");
    assert_eq!(top_row(&app).1, view_msg, "the same line at the top of the File View");

    let _ = std::fs::remove_dir_all(&root);
}
