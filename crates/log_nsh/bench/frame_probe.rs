//! Frame times of the Main View while it scrolls a large Log Space
//! (ticket 09 of `.scratch/nsh-smooth-scroll`). Headless (`nsh-testing`): no
//! window opens. Run it optimized, from `crates/log_nsh`, after
//! `./bench/make-qjs-patch.sh`:
//!
//! ```sh
//! cargo bench --bench frame_probe
//! LOG_PROBE_LINES=200000 cargo bench --bench frame_probe   # a smaller file
//! LOG_PROBE_PAINT=1 cargo bench --bench frame_probe   # Text Highlights and Markers on
//! LOG_PROBE_SEARCH='gateway || orders' cargo bench --bench frame_probe   # a Search on
//! LOG_PROBE_LINES=2000 LOG_PROBE_LINE_BYTES=100000 LOG_PROBE_STEP_MS=150 cargo bench --bench frame_probe   # lines of 100 KB
//! ```
//!
//! `LOG_PROBE_STEP_MS` is the time between two wheel steps (8 ms, 120 Hz,
//! by default): longer for long lines, whose frames take longer, so that
//! each step is a frame of its own.
//!
//! It writes a file of `LOG_PROBE_LINES` rows (1,000,000 by default, kept in
//! the temp folder for the next run), opens it as the command line does,
//! then scrolls the rows by wheel steps (3 rows, then 20 rows a step) and by
//! dragging the vertical bar down and up its whole length (10 points a
//! display frame, as a hand does). Text is laid out by the platform's own
//! engine (CoreText on macOS, DirectWrite on Windows), not the estimate tests
//! use, so shaping costs what it costs on screen. The rows carry no test ids,
//! as in the app shipped (`LOG_PROBE_ROW_IDS=1` keeps them: a mount item
//! each, 6 a row).
//!
//! A frame is one commit of the engine (what the screen would get next): its
//! time is the engine thread's, as nsh's trace (`nsh::perf`) logs it. Split:
//! - rows: the app building the rows of the Main View (`probe::row`: reading
//!   them through the block cache, making their views, Syntax Color, ids);
//! - text: the platform text engine (prepare, measure, layout);
//! - layout: the rest of the commit (nsh rendering the views, Taffy layout,
//!   diffing into mount items).
//!
//! NOT measured: the main thread applying the batch and drawing it (on the
//! Cloud PC, WARP rasterizes on the CPU). For that, run the app with
//! `NSH_FPS=1` and scroll by hand (see the ticket).

use nsh_core::element::Root;
use nsh_core::geometry::{Bounds, Point, Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_core::{
    AttachmentAlignments, AttributedText, TextEngine, TextLayout, TextLine, TextOptions, TextPosition,
};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::io::Write;
use std::ops::Range;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

// ----- what is recorded -------------------------------------------------------

/// Text engine time since the last commit, in ns.
static TEXT_NS: AtomicU64 = AtomicU64::new(0);
/// The phase the frames recorded now belong to (index in `PHASES`).
static PHASE: AtomicUsize = AtomicUsize::new(0);
const PHASES: [&str; 6] = ["open", "warm-up", "wheel 3 rows", "wheel 20 rows", "drag the bar", "wheel back"];

#[derive(Clone, Copy)]
struct Frame {
    phase: usize,
    total: Duration,
    rows: Duration,
    built: u64,
    text: Duration,
    items: u64,
}

static FRAMES: Mutex<Vec<Frame>> = Mutex::new(Vec::new());

/// Takes nsh's per-commit trace line (`commit: N ops, Xµs (list js Yµs), M
/// mount items, K nodes`) on the engine thread, right after the commit, and
/// records it with the rows and text time since the previous one.
struct Probe;

fn number_before(s: &str, suffix: &str) -> Option<u64> {
    let end = s.find(suffix)?;
    let start = s[..end].rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
    s[start..end].parse().ok()
}

impl log::Log for Probe {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.target() == "nsh::perf" || m.level() <= log::Level::Warn
    }
    fn log(&self, r: &log::Record) {
        if r.target() != "nsh::perf" {
            if r.level() <= log::Level::Warn {
                eprintln!("[{}] {}", r.level(), r.args());
            }
            return;
        }
        let line = r.args().to_string();
        let Some(rest) = line.strip_prefix("commit: ") else { return };
        let (Some(us), Some(items)) = (number_before(rest, "µs ("), number_before(rest, " mount items")) else { return };
        let (rows, built) = log_nsh::probe::take_row_time();
        let text = Duration::from_nanos(TEXT_NS.swap(0, Relaxed));
        FRAMES.lock().unwrap().push(Frame { phase: PHASE.load(Relaxed), total: Duration::from_micros(us), rows, built, text, items });
    }
    fn flush(&self) {}
}

/// The platform's text engine, timed.
struct Timed<M>(M);

fn timed<T>(f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let out = f();
    TEXT_NS.fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
    out
}

impl<M: TextEngine> TextEngine for Timed<M> {
    type Prepared = M::Prepared;
    fn prepare(&self, text: &AttributedText) -> Self::Prepared {
        timed(|| self.0.prepare(text))
    }
    fn prepare_aligned(&self, text: &AttributedText, a: &AttachmentAlignments) -> Self::Prepared {
        timed(|| self.0.prepare_aligned(text, a))
    }
    fn prepare_with(&self, text: &AttributedText, a: &AttachmentAlignments, o: &TextOptions) -> Self::Prepared {
        timed(|| self.0.prepare_with(text, a, o))
    }
    fn measure(&self, p: &Self::Prepared, max_width: Option<Points>) -> Size<Points> {
        timed(|| self.0.measure(p, max_width))
    }
    fn first_baseline(&self, p: &Self::Prepared, width: Points) -> Option<Points> {
        timed(|| self.0.first_baseline(p, width))
    }
    fn uniform_input_line_height(&self) -> bool {
        self.0.uniform_input_line_height()
    }
    fn breaks_lines_greedily(&self) -> bool {
        self.0.breaks_lines_greedily()
    }
    fn draws_colors_from_text(&self) -> bool {
        self.0.draws_colors_from_text()
    }
    fn layout(&self, p: &Self::Prepared, size: Size<Points>) -> TextLayout {
        timed(|| self.0.layout(p, size))
    }
    fn lines(&self, l: &TextLayout) -> Vec<TextLine> {
        timed(|| self.0.lines(l))
    }
    fn attachments(&self, l: &TextLayout) -> Vec<Option<Point<Points>>> {
        self.0.attachments(l)
    }
    fn hit_test(&self, l: &TextLayout, p: Point<Points>) -> TextPosition {
        self.0.hit_test(l, p)
    }
    fn caret_rect(&self, l: &TextLayout, p: TextPosition) -> Option<Bounds<Points>> {
        self.0.caret_rect(l, p)
    }
    fn range_rects(&self, l: &TextLayout, r: Range<u32>, out: &mut Vec<Bounds<Points>>) {
        self.0.range_rects(l, r, out)
    }
    fn register_font(&self, data: &[u8]) -> Result<(), String> {
        self.0.register_font(data)
    }
}

#[cfg(target_os = "macos")]
fn platform() -> (Os, &'static str) {
    (Os::MacOs, "CoreText")
}
#[cfg(target_os = "windows")]
fn platform() -> (Os, &'static str) {
    (Os::Windows, "DirectWrite")
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn platform() -> (Os, &'static str) {
    (Os::Linux, "nsh's estimate (no platform text engine here)")
}

fn start(config: EngineConfig) -> Headless {
    #[cfg(target_os = "macos")]
    let app = Headless::start_with_text_engine(config, || Timed(nsh_platform_macos::CoreTextEngine::default()));
    #[cfg(target_os = "windows")]
    let app = Headless::start_with_text_engine(config, || Timed(nsh_platform_windows::DWriteTextEngine::default()));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let app = Headless::start_with_text_engine(config, || Timed(nsh_core::ApproxTextEngine));
    app.expect("the headless engine starts")
}

// ----- the file ---------------------------------------------------------------

/// A file of `lines` rows like a service's log (as `space::tests::probe_open_of_a_large_file`):
/// key=value pairs and paths for Syntax Color, a stack line under every 97th row.
/// With `bytes`, each row's MESSAGE goes on with more of the same until the
/// line is that long.
fn big_file(lines: usize, bytes: Option<usize>) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("log_nsh_frame_probe");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(match bytes {
        Some(b) => format!("big-{lines}-{b}b.log"),
        None => format!("big-{lines}.log"),
    });
    if p.exists() {
        return p;
    }
    let tmp = dir.join("writing.log");
    {
        let mut w = std::io::BufWriter::new(std::fs::File::create(&tmp).unwrap());
        for i in 0..lines {
            let (s, ms) = (i / 1000, i % 1000);
            let level = match i % 97 {
                0 => "ERROR",
                1..=3 => "WARN",
                _ => "INFO",
            };
            let mut line = format!("2026-12-08 {:02}:{:02}:{:02}.{ms:03} {level} billing.gateway request id={i} took {}ms user=u{} path=/api/v1/orders/{}", s / 3600 % 24, s / 60 % 60, s % 60, i % 250, i % 5000, i * 7);
            let mut k = 0;
            while bytes.is_some_and(|b| line.len() < b) {
                line.push_str(&format!(" item{k}={} sku=\"A-{}\" at=/api/v1/items/{k}", k * 31 % 997, i + k));
                k += 1;
            }
            writeln!(w, "{line}").unwrap();
            if i % 97 == 0 {
                writeln!(w, "  at com.example.Gateway.call(Gateway.java:{})", i % 400).unwrap();
            }
        }
    }
    std::fs::rename(&tmp, &p).unwrap();
    p
}

// ----- the run ----------------------------------------------------------------

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn pct(sorted: &[Duration], p: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn report(frames: &[Frame]) {
    const BUDGET: Duration = Duration::from_micros(8333);
    println!();
    println!("{:<14} {:>6} {:>8} {:>8} {:>8} {:>7}   {:>17} {:>17} {:>17} {:>6} {:>6} {:>7}", "phase", "frames", "median", "p99", "max", ">8.3ms", "rows med/p99", "text med/p99", "layout med/p99", "rows/f", "items", "µs/row");
    // Each phase, then the bar's drag counting only the frames that built
    // rows (the others only move the thumb).
    let groups = PHASES.iter().enumerate().skip(2).take(3).map(|(i, name)| (*name, i, false)).chain([("  drag, new rows", 4, true), (PHASES[5], 5, false)]);
    for (name, i, building) in groups {
        let f: Vec<&Frame> = frames.iter().filter(|f| f.phase == i && (!building || f.built > 0)).collect();
        if f.is_empty() {
            println!("{name:<14} no frames");
            continue;
        }
        let sorted = |g: &dyn Fn(&Frame) -> Duration| {
            let mut v: Vec<Duration> = f.iter().map(|x| g(x)).collect();
            v.sort();
            v
        };
        let total = sorted(&|x| x.total);
        let rows = sorted(&|x| x.rows);
        let text = sorted(&|x| x.text);
        let layout = sorted(&|x| x.total.saturating_sub(x.rows + x.text));
        let over = f.iter().filter(|x| x.total > BUDGET).count();
        let both = |v: &[Duration]| format!("{:.2}/{:.2}", ms(pct(v, 0.5)), ms(pct(v, 0.99)));
        let built = f.iter().map(|x| x.built).sum::<u64>() as f64 / f.len() as f64;
        let items = f.iter().map(|x| x.items).sum::<u64>() as f64 / f.len() as f64;
        // What one row costs to build, over the phase.
        let per_row = f.iter().map(|x| x.rows.as_secs_f64()).sum::<f64>() * 1e6 / (f.iter().map(|x| x.built).sum::<u64>().max(1) as f64);
        println!(
            "{name:<14} {:>6} {:>8.2} {:>8.2} {:>8.2} {:>7}   {:>17} {:>17} {:>17} {:>6.1} {:>6.0} {:>7.1}",
            f.len(),
            ms(pct(&total, 0.5)),
            ms(pct(&total, 0.99)),
            ms(*total.last().unwrap()),
            over,
            both(&rows),
            both(&text),
            both(&layout),
            built,
            items,
            per_row
        );
    }
    println!("(ms of the engine thread per frame; layout = the frame less rows and text: nsh's render, Taffy, diff)");
}

fn main() {
    // `cargo bench` passes `--bench`; nothing else is taken.
    let lines: usize = std::env::var("LOG_PROBE_LINES").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000_000);
    log::set_logger(&Probe).expect("no other logger");
    log::set_max_level(log::LevelFilter::Info);
    log_nsh::probe::switch_on();
    // As shipped (built without `testing`), rows carry no test ids;
    // `LOG_PROBE_ROW_IDS=1` keeps them (each is a mount item per bind).
    let row_ids = std::env::var_os("LOG_PROBE_ROW_IDS").is_some();
    if !row_ids {
        log_nsh::probe::without_row_ids();
    }
    let paint = std::env::var("LOG_PROBE_PAINT").is_ok_and(|v| v == "1");
    if paint {
        log_nsh::probe::seed_paint();
    }
    // A Search typed once the file is open: its Matches painted in the rows.
    let search = std::env::var("LOG_PROBE_SEARCH").ok().filter(|q| !q.is_empty());

    let t = Instant::now();
    let bytes: Option<usize> = std::env::var("LOG_PROBE_LINE_BYTES").ok().and_then(|v| v.parse().ok());
    let step: u64 = std::env::var("LOG_PROBE_STEP_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    let path = big_file(lines, bytes);
    let size = std::fs::metadata(&path).unwrap().len();
    println!("file: {} ({:.0} MB, {lines} rows) in {:.2?}", path.display(), size as f64 / 1e6, t.elapsed());

    let cfg = std::env::temp_dir().join(format!("log_nsh_frame_probe_cfg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cfg);
    // SAFETY: before the engine starts; this process has no other thread yet.
    unsafe { std::env::set_var("LOG_NSH_CONFIG_DIR", &cfg) };
    log_nsh::set_open_path(Some(path));
    let (os, text_engine) = platform();
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.trace = true;
    // As the platforms run it: native views only near the viewport.
    config.content_culling = true;
    config.environment = Environment { os, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1600.0), height: Points(1000.0) };
    config.environment.window = config.viewport;
    let t = Instant::now();
    let mut app = start(config);
    let wait = |app: &mut Headless, ms: u64| app.wait(Duration::from_millis(ms)).unwrap();
    let mut opened = false;
    for _ in 0..1200 {
        if texts(&app).iter().any(|t| t.ends_with(" lines") && t.trim_end_matches(" lines").replace([',', ' ', '\u{202f}', '\u{a0}'], "").parse::<usize>().is_ok_and(|n| n >= lines))
            && texts(&app).iter().any(|t| t.starts_with("2026-12-08 00:00:00.000"))
        {
            opened = true;
            break;
        }
        wait(&mut app, 50);
    }
    assert!(opened, "the file did not open: {:?}", texts(&app));
    println!(
        "opened in {:.2?} (headless, {text_engine}, 1600x1000, row test ids {}{})",
        t.elapsed(),
        if row_ids { "on" } else { "off" },
        if paint { ", Text Highlights and Markers on" } else { "" }
    );
    wait(&mut app, 300);
    if let Some(q) = &search {
        let t = Instant::now();
        app.type_text("id:search", q).unwrap();
        let mut found = false;
        for _ in 0..1200 {
            if texts(&app).iter().any(|t| t.ends_with(" matches")) {
                found = true;
                break;
            }
            wait(&mut app, 50);
        }
        assert!(found, "the Search found nothing: {:?}", texts(&app));
        println!("Search {q:?} on in {:.2?}", t.elapsed());
        wait(&mut app, 300);
    }

    PHASE.store(1, Relaxed);
    for _ in 0..20 {
        app.wheel("id:grid", point(Points(0.0), Points(66.0))).unwrap();
        wait(&mut app, step);
    }
    wait(&mut app, 100);

    // A wheel notch: 3 rows, a step every `step` ms (8 by default, 120 Hz).
    PHASE.store(2, Relaxed);
    for _ in 0..400 {
        app.wheel("id:grid", point(Points(0.0), Points(66.0))).unwrap();
        wait(&mut app, step);
    }
    wait(&mut app, 100);

    // A fast flick: 20 rows a step.
    PHASE.store(3, Relaxed);
    for _ in 0..300 {
        app.wheel("id:grid", point(Points(0.0), Points(440.0))).unwrap();
        wait(&mut app, step);
    }
    wait(&mut app, 100);

    // The vertical bar dragged from the top to the bottom and back: every
    // move lands on rows never read.
    app.wheel("id:grid", point(Points(0.0), Points(-1e7))).unwrap();
    wait(&mut app, 200);
    app.wheel("id:grid", point(Points(0.0), Points(22.0))).unwrap();
    wait(&mut app, 50);
    PHASE.store(4, Relaxed);
    let track = app.screen().layout("id:vbar").unwrap().map_or(800.0, |l| l.bounds.size.height.0);
    for dy in [track, -track] {
        app.drag("label:Scroll lines", point(Points(0.0), Points(dy)), Default::default()).unwrap();
        wait(&mut app, 200);
    }
    wait(&mut app, 100);

    // A wheel notch down and back up, over and over: the rows that come
    // back were drawn a moment before (kept in the block cache).
    app.wheel("id:grid", point(Points(0.0), Points(44.0 * 20.0))).unwrap();
    wait(&mut app, 200);
    PHASE.store(5, Relaxed);
    for k in 0..400 {
        let dy = if k % 2 == 0 { 66.0 } else { -66.0 };
        app.wheel("id:grid", point(Points(0.0), Points(dy))).unwrap();
        wait(&mut app, step);
    }
    PHASE.store(0, Relaxed);
    wait(&mut app, 100);

    let frames = FRAMES.lock().unwrap().clone();
    report(&frames);
    let _ = std::fs::remove_dir_all(&cfg);
}
