//! What letting go of a Column Resize Handle, and Auto-fit, cost a frame on
//! a big file (task 7.1 of openspec `column-resize`): headless
//! (`nsh-testing`), the engine thread's commits as nsh's trace
//! (`nsh::perf`) logs them, with their mount items (what the platform gets
//! to apply), as `ruler_cost.rs` does. Each action is repeated, and a plain
//! "another row chosen" is measured the same way as the cheap reference.
//! A probe, not a check: ignored, run by hand from `crates/log_nsh`, once
//! per file size (`LOG_NSH_COST_LINES`, 1000000 by default):
//!
//! ```sh
//! LOG_NSH_COST_LINES=3000 cargo test --release --features testing --test column_resize_cost -- --ignored --nocapture
//! cargo test --release --features testing --test column_resize_cost -- --ignored --nocapture
//! ```
//!
//! NOT measured: the main thread applying the batch and drawing it (WARP on
//! the Cloud PC). For that, drag a handle on a big file with `NSH_FPS=1`.

use nsh_core::element::Root;
use nsh_core::geometry::{Point, Points, Size};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::{DragOptions, Headless};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const FORMATS: &str = r#"{"formats":[
{"id":"fmt-cost","name":"cost","template":"%{TIMESTAMP:timestamp} %{LEVEL:level} %{NOTSPACE:module} %{GREEDY:message}","globs":["cost*.log"]}
]}"#;

/// The phase the commits recorded now belong to (index in `PHASES`; none before the first).
static PHASE: AtomicUsize = AtomicUsize::new(usize::MAX);
const PHASES: [&str; 4] = ["another row chosen (reference)", "let go in the Main View", "let go in the Bottom View", "Auto-fit (double click)"];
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

fn shows(app: &Headless, id: &str) -> bool {
    app.screen().count(&format!("id:{id}")).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

fn until(app: &mut Headless, what: &str, secs: u64, f: impl Fn(&Headless) -> bool) {
    for _ in 0..(secs * 20) {
        if f(app) {
            return;
        }
        settle(app, 50);
    }
    panic!("never: {what}: {:?}", texts(app).into_iter().filter(|t| t.ends_with("lines")).collect::<Vec<_>>());
}

fn pointer(dx: f32) -> Point<Points> {
    Point { x: Points(dx), y: Points(0.0) }
}

#[test]
#[ignore]
fn column_resize_cost() {
    log::set_logger(&Probe).expect("no other logger");
    log::set_max_level(log::LevelFilter::Info);
    let lines: usize = std::env::var("LOG_NSH_COST_LINES").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    let root = std::env::temp_dir().join(format!("log_nsh_column_resize_cost_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    std::fs::write(root.join("cfg/log_formats.json"), FORMATS).unwrap();
    let path = root.join("cost1.log");
    let t = Instant::now();
    {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        for i in 0..lines {
            // The MODULE of line 0 is long: MODULE is wide enough to be made narrower.
            let module = if i == 0 { "com.example.payments.gateway" } else { "api" };
            let level = if i % 50 == 0 { "ERROR" } else { "INFO" };
            writeln!(out, "2026-12-08 {:02}:{:02}:{:02}.{:03} {level} {module} line {i} handled the request", i / 3_600_000 % 24, i / 60_000 % 60, i / 1000 % 60, i % 1000).unwrap();
        }
    }
    println!("{lines} lines written in {:.1?} ({} MB)", t.elapsed(), std::fs::metadata(&path).unwrap().len() / 1_000_000);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg")) };
    log_nsh::set_open_path(Some(path));

    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.trace = true;
    config.content_culling = true;
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    let t = Instant::now();
    until(&mut app, "rows", 120, |a| shows(a, "row-0") && shows(a, "columns-resize-module"));
    // The index is whole when the count is.
    until(&mut app, "the count", 300, |a| texts(a).iter().any(|t| t.strip_suffix(" lines").is_some_and(|n| n.replace([',', '_', ' ', '.'], "") == lines.to_string())));
    println!("open to the whole count: {:.1?}", t.elapsed());
    settle(&mut app, 1000);

    // The Bottom View lists every line (Search "line"); the Main View stays at its start.
    app.press_key("mod+j").unwrap();
    settle(&mut app, 300);
    app.clear("id:search").unwrap();
    app.type_text("id:search", "line").unwrap();
    until(&mut app, "the Bottom View lists", 120, |a| shows(a, "fp-columns-resize-module"));
    settle(&mut app, 2000);

    const TIMES: usize = 6;
    // Another row chosen: the row left and the row chosen are built again.
    PHASE.store(0, Relaxed);
    for k in 0..TIMES {
        app.press(if k % 2 == 0 { "id:row-5" } else { "id:row-9" }).unwrap();
        settle(&mut app, 500);
    }
    // Let go in the Main View, wider then narrower again.
    for k in 0..TIMES {
        PHASE.store(usize::MAX, Relaxed);
        let dx = if k % 2 == 0 { 40.0 } else { -40.0 };
        app.drag_and_hold("id:columns-resize-module", pointer(dx), DragOptions::default()).unwrap();
        settle(&mut app, 300);
        PHASE.store(1, Relaxed);
        app.drop_held().unwrap();
        settle(&mut app, 600);
    }
    // Let go in the Bottom View.
    for k in 0..TIMES {
        PHASE.store(usize::MAX, Relaxed);
        let dx = if k % 2 == 0 { 40.0 } else { -40.0 };
        app.drag_and_hold("id:fp-columns-resize-module", pointer(dx), DragOptions::default()).unwrap();
        settle(&mut app, 300);
        PHASE.store(2, Relaxed);
        app.drop_held().unwrap();
        settle(&mut app, 600);
    }
    // Auto-fit: a double click on the handle (the width is set by hand again before each).
    for _ in 0..TIMES {
        PHASE.store(usize::MAX, Relaxed);
        app.drag_and_hold("id:columns-resize-module", pointer(-40.0), DragOptions::default()).unwrap();
        settle(&mut app, 300);
        app.drop_held().unwrap();
        settle(&mut app, 600);
        PHASE.store(3, Relaxed);
        app.press("id:columns-resize-module").unwrap();
        app.press("id:columns-resize-module").unwrap();
        settle(&mut app, 600);
    }
    PHASE.store(usize::MAX, Relaxed);

    let commits = COMMITS.lock().unwrap().clone();
    println!("--- {lines} lines, {TIMES} actions each; engine commits (ms), mount items");
    for (p, name) in PHASES.iter().enumerate() {
        let c: Vec<_> = commits.iter().filter(|c| c.0 == p).collect();
        let us: u64 = c.iter().map(|c| c.1).sum();
        let items: u64 = c.iter().map(|c| c.2).sum();
        let max = c.iter().map(|c| c.1).max().unwrap_or(0);
        println!(
            "{name}: {} commits, {:.2} ms per action, biggest commit {:.2} ms, {} mount items per action",
            c.len(),
            us as f64 / 1000.0 / TIMES as f64,
            max as f64 / 1000.0,
            items / TIMES as u64
        );
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}
