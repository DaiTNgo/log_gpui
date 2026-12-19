//! What the overview ruler costs a frame while a Live Log Space is followed
//! and while Search changes its Matches (ticket 05 of
//! `.scratch/row-draw-cost`): headless (`nsh-testing`, over a `FakeRemote`),
//! the engine thread's commits as nsh's trace (`nsh::perf`) logs them, with
//! their mount items (what the platform gets to apply). Every stretch of the
//! file holds an error and the Search holds a Match in every
//! stretch (the ruler has one stretch per 2 px of its height). A probe, not a check: ignored, run by hand from
//! `crates/log_nsh`:
//!
//! ```sh
//! cargo test --features testing --test ruler_cost -- --ignored --nocapture
//! ```
//!
//! NOT measured: the main thread applying the batch and drawing it. For
//! that, follow a Live Log Space with `NSH_FPS=1`.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The phase the commits recorded now belong to (index in `PHASES`; none before the first).
static PHASE: AtomicUsize = AtomicUsize::new(usize::MAX);
const PHASES: [&str; 2] = ["Live batch, no mark changed", "Search, other Matches"];
/// (phase, µs, mount items) of each commit.
static COMMITS: Mutex<Vec<(usize, u64, u64)>> = Mutex::new(Vec::new());

struct Probe;

fn number_before(s: &str, suffix: &str) -> Option<u64> {
    let end = s.find(suffix)?;
    let start = s[..end].rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
    s[start..end].parse().ok()
}

impl log::Log for Probe {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.target() == "nsh::perf"
    }
    fn log(&self, r: &log::Record) {
        let phase = PHASE.load(Relaxed);
        if r.target() != "nsh::perf" || phase == usize::MAX {
            return;
        }
        let line = r.args().to_string();
        let Some(rest) = line.strip_prefix("commit: ") else { return };
        let (Some(us), Some(items)) = (number_before(rest, "µs ("), number_before(rest, " mount items")) else { return };
        COMMITS.lock().unwrap().push((phase, us, items));
    }
    fn flush(&self) {}
}

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn until(app: &mut Headless, what: &str, f: impl Fn(&Headless) -> bool) {
    for _ in 0..200 {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}");
}

/// Line `i`: an error every 20 lines (in every stretch of the ruler), INFO else.
fn line(i: usize) -> String {
    let level = if i % 20 == 0 { "ERROR" } else { "INFO" };
    format!("2026-12-08 10:{:02}:{:02}.000 {level} api line {i}\n", i / 60 % 60, i % 60)
}

#[test]
#[ignore]
fn ruler_cost() {
    log::set_logger(&Probe).expect("no other logger");
    log::set_max_level(log::LevelFilter::Info);
    let root = std::env::temp_dir().join(format!("log_nsh_ruler_cost_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var("LOG_NSH_DOWNLOAD_DIR", root.join("downloads"));
    }
    let mut servers = ServerStore::default();
    let agent = AuthMethod::Agent { socket: Default::default(), preferred_key: None };
    servers.save(Server::new("prod-2", "10.20.4.12", "deploy", agent)).unwrap();
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    servers.save_to(&root.join("cfg/servers.json")).unwrap();
    let fake = FakeRemote::new();
    const APP: &str = "/var/log/api/app.log";
    const LINES: usize = 3000;
    fake.put(APP, &(0..LINES).map(line).collect::<String>());
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.trace = true;
    config.content_culling = true;
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.clear("id:pk-input").unwrap();
    app.type_text("id:pk-input", &format!("prod-2:{APP}")).unwrap();
    until(&mut app, "typed file", |a| has(a, "app.log") && has(a, "the newest lines"));
    app.press("id:pk-follow").unwrap();
    until(&mut app, "following", |a| texts(a).iter().any(|t| t.ends_with(" lines") && t.contains("3")));
    settle(&mut app, 800);
    app.press_key("mod+j").unwrap();
    settle(&mut app, 200);
    app.clear("id:search").unwrap();
    app.type_text("id:search", "line").unwrap();
    settle(&mut app, 800);
    if app.screen().count("id:live-follow").unwrap_or(0) > 0 {
        app.press("id:live-follow").unwrap();
    }
    settle(&mut app, 600);

    // 20 batches of 3 INFO lines: the marks and the Matches stay as they are.
    PHASE.store(0, Relaxed);
    let mut len = LINES;
    for _ in 0..20 {
        fake.grow(APP, &(len..len + 3).map(|i| format!("2026-12-08 11:00:00.000 INFO api line {i}\n")).collect::<String>());
        len += 3;
        settle(&mut app, 400);
    }
    // 10 Searches, each with other Matches: lines 1xxx, then lines 2xxx.
    PHASE.store(1, Relaxed);
    for k in 0..10 {
        app.clear("id:search").unwrap();
        app.type_text("id:search", if k % 2 == 0 { "line 1" } else { "line 2" }).unwrap();
        settle(&mut app, 600);
    }
    PHASE.store(usize::MAX, Relaxed);

    let commits = COMMITS.lock().unwrap().clone();
    println!("ticks shown {}", app.screen().count("id:ruler-match").unwrap_or(0));
    for (p, name) in PHASES.iter().enumerate() {
        let c: Vec<_> = commits.iter().filter(|c| c.0 == p).collect();
        let us: u64 = c.iter().map(|c| c.1).sum();
        let items: u64 = c.iter().map(|c| c.2).sum();
        let max = c.iter().map(|c| c.1).max().unwrap_or(0);
        println!("{name}: {} commits, {:.2} ms in all, max {:.2} ms, {items} mount items", c.len(), us as f64 / 1000.0, max as f64 / 1000.0);
    }
    let _ = std::fs::remove_dir_all(&root);
}
