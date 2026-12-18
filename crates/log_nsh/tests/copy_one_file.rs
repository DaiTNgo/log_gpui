//! Copy as one file (openspec `row-order`, 7.1-7.3; headless, `nsh-testing`,
//! over a `FakeRemote`): a Live Log Space following a file on prod-1 and one
//! on prod-2 shows its rows as they were received (the first file's lines,
//! then the second file's, which are earlier by time). "Copy as one file"
//! (from the Command Palette) writes them in that order to
//! `<data>/copies/<space>-<time>.log` plus `.log.sources`, and opens the copy
//! as a new Static Log Space: the same rows in the same order, and the
//! SOURCE column naming each line's Source File. The copy is also read by
//! `Space::open`, which is what the app does, to check each row's source.
//!
//! Its own test binary: the config folder and the fake are per process.
//! Needs the `[patch]` of `.cargo/config.toml`: run `bench/make-qjs-patch.sh` first.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::copy_one_file::{companion_path, read_sources};
use log_nsh::device::{self, FakeRemote, Store};
use log_nsh::space::Space;
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const API: &str = "/var/log/api/app.log";
const WORKER: &str = "/srv/worker/worker.log";

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn has_start(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x.starts_with(t))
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

fn api_line(i: usize) -> String {
    format!("2026-12-08 10:00:{:02}.000 INFO api line {i}\n", 4 + i)
}

/// Earlier by time than every api line, but received after them.
fn worker_line(i: usize) -> String {
    format!("2026-12-08 10:00:{:02}.000 INFO worker line {i}\n", 1 + i)
}

fn open_on(app: &mut Headless, q: &str) {
    app.press_key("mod+o").unwrap();
    settle(app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", q).unwrap();
    settle(app, 250);
}

/// The one `.log` of `dir` (the copies folder), once it and its companion are written.
fn the_copy(dir: &PathBuf) -> Option<PathBuf> {
    let logs: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "log")).collect();
    let [log] = logs.as_slice() else { return None };
    companion_path(log).exists().then(|| log.clone())
}

#[test]
fn copy_as_one_file_keeps_the_order_shown_and_the_source_of_each_line() {
    let root = std::env::temp_dir().join(format!("log_nsh_copy_one_file_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_CACHE_DIR", root.join("data"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let mut servers = ServerStore::default();
    for (name, host) in [("prod-1", "10.20.4.11"), ("prod-2", "10.20.4.12")] {
        let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
        servers.save(Server::new(name, host, "deploy", agent)).unwrap();
    }
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let _ = Store::load();

    let fake = FakeRemote::new();
    fake.put(API, &format!("{}{}", api_line(0), api_line(1)));
    fake.put(WORKER, &format!("{}{}", worker_line(0), worker_line(1)));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(900.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);

    // ---- prod-1's file opens a Live Log Space, then prod-2's file joins it.
    open_on(&mut app, &format!("prod-1:{API}"));
    until(&mut app, "prod-1 file listed", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following prod-1", |a| has(a, "api line 1") && has(a, "Live · prod-1"));
    open_on(&mut app, &format!("prod-2:{WORKER}"));
    until(&mut app, "prod-2 file listed", |a| has(a, "worker.log") && has(a, "the newest lines"));
    app.press("id:pk-live-into").unwrap();
    settle(&mut app, 150);
    app.press("id:pk-live-into-1").unwrap();
    settle(&mut app, 150);
    app.press("id:pk-follow").unwrap();
    until(&mut app, "both files read", |a| has(a, "api line 1") && has(a, "worker line 1"));

    // ---- More lines, each file's later: received api 2, then worker 2 (earlier by time).
    fake.grow(API, &api_line(2));
    until(&mut app, "api line 2", |a| has(a, "api line 2"));
    fake.grow(WORKER, &worker_line(2));
    until(&mut app, "worker line 2", |a| has(a, "worker line 2"));

    // ---- Copy as one file, from the Command Palette.
    app.press_key("mod+k").unwrap();
    settle(&mut app, 150);
    app.clear("id:pal-input").unwrap();
    app.type_text("id:pal-input", "Copy as one file").unwrap();
    settle(&mut app, 150);
    app.press("id:pal-live-copy_as_one_file").unwrap();
    let copies = root.join("data/copies");
    until(&mut app, "the copy written", |_| the_copy(&copies).is_some());
    let log = the_copy(&copies).unwrap();
    let name = log.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.ends_with(".log") && name.contains('-'), "named after the space and the time: {name}");

    // The text is the lines as received, nothing added: prod-1's file, then prod-2's, each in its own order.
    let want: String = [api_line(0), api_line(1), worker_line(0), worker_line(1), api_line(2), worker_line(2)].concat();
    assert_eq!(std::fs::read_to_string(&log).unwrap(), want);
    // The companion lists the two Source Files and one index for each line.
    let sources = read_sources(&mut std::fs::File::open(companion_path(&log)).unwrap()).unwrap();
    assert_eq!(sources.rows(), 6);
    assert_eq!(sources.names().len(), 2);
    let file_of_each: Vec<usize> = (0..6).map(|i| sources.file_of(i).unwrap()).collect();
    let (api, worker) = (file_of_each[0], file_of_each[2]);
    assert_ne!(api, worker);
    assert_eq!(file_of_each, vec![api, api, worker, worker, api, worker]);

    // ---- The copy opens as a new Static Log Space, with the same order on screen.
    until(&mut app, "the copy opened", |a| has_start(a, "Opened ") && has(a, "worker line 2"));
    let shown = texts(&app);
    let at = |t: &str| shown.iter().position(|x| x == t).unwrap_or_else(|| panic!("{t} is not shown: {shown:?}"));
    let order: Vec<usize> = ["api line 0", "api line 1", "worker line 0", "worker line 1", "api line 2", "worker line 2"].iter().map(|t| at(t)).collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "the rows are in the order copied: {order:?}");

    // ---- What the app reads when it opens the copy: each row's Source File, and the order kept.
    let opened = Space::open("copy".into(), std::slice::from_ref(&log), 4, 2).unwrap();
    assert!(opened.is_merged(), "the SOURCE column shows for a copy");
    let rows = opened.parsed(0, 10);
    let got: Vec<(String, String)> = rows.iter().map(|r| (r.source.to_string(), r.message().to_string())).collect();
    let src = |i: usize| sources.names()[i].to_string();
    let wanted: Vec<(String, String)> = [(api, "api line 0"), (api, "api line 1"), (worker, "worker line 0"), (worker, "worker line 1"), (api, "api line 2"), (worker, "worker line 2")]
        .iter()
        .map(|(f, m)| (src(*f), m.to_string()))
        .collect();
    assert_eq!(got, wanted);
    assert!(got[0].0.contains("app.log") && got[2].0.contains("worker.log"), "{got:?}");

    // ---- Without its companion the copy opens as one plain file.
    std::fs::remove_file(companion_path(&log)).unwrap();
    let plain = Space::open("plain".into(), &[log], 4, 2).unwrap();
    assert!(!plain.is_merged());
    assert_eq!(plain.len(), 6);

    let _ = std::fs::remove_dir_all(&root);
}
