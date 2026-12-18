//! live-keep-place under a flood (headless, `nsh-testing`, `FakeRemote`):
//! two files of one Live Log Space get many lines on every tick, past a
//! small Live Window, while the view is scrolled up. After each tick the
//! test checks that the line at the top of the view is still where it was
//! on screen, and prints how often it moved, by rate.
//!
//! Ignored by default (about a minute):
//! `cargo test --test live_keep_place_flood -- --ignored --nocapture`.
//!
//! Each file's lines go forward in time, as a real file's do, but
//! worker.log runs behind app.log (a Device slow to send, a clock behind),
//! so its lines merge in among rows already shown. Two cases:
//! - `near end`: the view 40 rows above the newest one; worker.log 1.5 s
//!   behind at the pace of app.log: its lines land above the view at first,
//!   then around it.
//! - `above view`: worker.log far behind and crawling (50 ms of its time a
//!   tick): every one of its lines lands above the view, the hardest case.
//!
//! The Row Order is Time (merged by time: the lines land among the rows
//! shown), set for the Log Space the test opens by `LOG_NSH_LIVE_ROW_ORDER`.
//! `FLOOD_ORDER=received` runs it in Received (openspec `row-order` 8.5),
//! where the lines of both files come at the end and the line in view must
//! stay still at every rate.

use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_nsh::device::{self, FakeRemote, Store};
use nsh_core::element::Root;
use nsh_core::geometry::{Points, Size, point};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_engine::EngineConfig;
use nsh_testing::Headless;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const APP: &str = "/var/log/api/app.log";
const WORKER: &str = "/var/log/api/worker.log";
/// The Live Window of each file.
const WINDOW: usize = 3000;
const TICKS: usize = 10;

fn texts(app: &Headless) -> Vec<String> {
    app.screen().texts().into_iter().map(str::to_string).collect()
}

fn has(app: &Headless, t: &str) -> bool {
    texts(app).iter().any(|x| x == t)
}

fn shows(app: &Headless, sel: &str) -> bool {
    app.screen().count(sel).unwrap_or(0) > 0
}

fn settle(app: &mut Headless, ms: u64) {
    app.wait(Duration::from_millis(ms)).unwrap();
}

/// Waits up to `secs` for `f`; false when it never came.
fn until(app: &mut Headless, secs: u64, f: impl Fn(&Headless) -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if f(app) {
            return true;
        }
        settle(app, 25);
    }
    false
}

/// The rows the status bar counts.
fn rows(app: &Headless) -> Option<usize> {
    texts(app).iter().find(|t| t.ends_with(" lines")).and_then(|t| t.trim_end_matches(" lines").chars().filter(char::is_ascii_digit).collect::<String>().parse().ok())
}

/// A time `ms` milliseconds past 10:00 (one day at most).
fn stamp(ms: u64) -> String {
    let (s, ms) = (ms / 1000, ms % 1000);
    format!("2026-12-08 {:02}:{:02}:{:02}.{ms:03}", 10 + s / 3600, (s / 60) % 60, s % 60)
}

/// The message in sight nearest the top of the view, and its top.
fn top_line(app: &Headless) -> Option<(String, f32)> {
    let grid = app.screen().layout("id:grid").ok().flatten()?.bounds;
    texts(app)
        .into_iter()
        .filter(|t| t.starts_with("api app ") || t.starts_with("api wrk "))
        .filter_map(|t| {
            let l = app.screen().layout(&format!("text:{t}")).ok().flatten()?;
            (!l.clipped && l.bounds.origin.y.0 >= grid.origin.y.0).then(|| (t, l.bounds.origin.y.0))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// `t` is on screen, within the rows' view.
fn in_view(app: &Headless, t: &str) -> bool {
    let Some(grid) = app.screen().layout("id:grid").ok().flatten().map(|l| l.bounds) else { return false };
    app.screen().layout(&format!("text:{t}")).ok().flatten().is_some_and(|l| !l.clipped && l.bounds.origin.y.0 >= grid.origin.y.0 && l.bounds.origin.y.0 < grid.origin.y.0 + grid.size.height.0)
}

fn y_of(app: &Headless, t: &str) -> Option<f32> {
    app.screen().layout(&format!("text:{t}")).ok().flatten().map(|l| l.bounds.origin.y.0)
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
    std::fs::write(root.join("cfg/settings.tsv"), format!("liveWindow\t{WINDOW}\nloadMore\t100\nfullRead\t100000\n")).unwrap();
}

/// Lines `k..k + n` of `who`, spread evenly over `span` ms from `from`.
fn batch(who: &str, k: usize, n: usize, from: u64, span: u64) -> String {
    (0..n).map(|i| format!("{} INFO api {who} {}\n", stamp(from + span * i as u64 / n as u64), k + i)).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Case {
    NearEnd,
    AboveView,
}

struct Round {
    case: &'static str,
    rate: usize,
    moved: usize,
    left: usize,
    worst: f32,
    tick_ms: Vec<u128>,
}

#[test]
#[ignore]
fn the_line_in_view_stays_under_a_flood() {
    let root = std::env::temp_dir().join(format!("log_nsh_live_flood_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // SAFETY: set before the engine starts, in this test binary's only test.
    unsafe {
        std::env::set_var("LOG_NSH_CONFIG_DIR", root.join("cfg"));
        std::env::set_var(log_nsh::row_order::ENV_LIVE_ORDER, std::env::var("FLOOD_ORDER").unwrap_or_else(|_| "time".into()));
    }
    seed(&root);
    let fake = FakeRemote::new();
    fake.put(APP, &batch("app", 0, 1, 0, 1));
    fake.put(WORKER, &batch("wrk", 0, 1, 0, 1));
    device::set_remote(fake.clone() as Arc<dyn device::Remote>);

    log_nsh::set_open_path(None);
    let mut config = EngineConfig::new(Root::of::<log_nsh::App>());
    config.environment = Environment { os: Os::MacOs, idiom: Idiom::Desktop, ..Environment::default() };
    config.viewport = Size { width: Points(1400.0), height: Points(800.0) };
    config.environment.window = config.viewport;
    let mut app = Headless::start(config).unwrap();
    settle(&mut app, 600);
    app.press_key("mod+o").unwrap();
    settle(&mut app, 150);
    app.type_text("id:pk-input", "prod-2").unwrap();
    assert!(until(&mut app, 3, |a| has(a, "app.log, worker.log")));
    app.press("id:pk-follow").unwrap();
    assert!(until(&mut app, 3, |a| rows(a) == Some(2) && has(a, "Live · prod-2")));
    let row_h = app.screen().layout("id:row-0").unwrap().unwrap().bounds.size.height.0;

    // The clock of the lines (ms past 10:00) and the next number of each file's lines.
    let (mut now, mut ka, mut kw) = (1000u64, 1usize, 1usize);
    let mut out: Vec<Round> = Vec::new();
    for case in [Case::NearEnd, Case::AboveView] {
        let rates: Vec<usize> = std::env::var("FLOOD_RATES").ok().map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_else(|| vec![20, 100, 250, 500, 1000, 2500]);
        for rate in rates {
            // A fresh start: Clear, then a screenful and more of each file, at the end.
            if shows(&app, "id:live-follow") {
                app.press("id:live-follow").unwrap();
                settle(&mut app, 100);
            }
            app.press("id:live-clear").unwrap();
            assert!(until(&mut app, 3, |a| rows(a) == Some(0)), "cleared: {:?}", texts(&app));
            // app.log 400 lines over 3 s; worker.log 200 over the first 1.5 s only: it is behind.
            fake.grow(APP, &batch("app", ka, 400, now, 3000));
            fake.grow(WORKER, &batch("wrk", kw, 200, now + 5, 1500));
            let mut wnow = now + 1500;
            (ka, kw, now) = (ka + 400, kw + 200, now + 3000);
            assert!(until(&mut app, 5, |a| rows(a) == Some(600)), "seeded: {:?}", texts(&app));
            settle(&mut app, 200);
            // Scrolled up 40 rows: Follow is off.
            app.wheel("id:grid", point(Points(0.0), Points(-row_h * 40.0))).unwrap();
            assert!(until(&mut app, 3, |a| shows(a, "id:live-follow")), "scrolled up");
            settle(&mut app, 200);
            let (target, y0) = top_line(&app).expect("a line in view");
            // How many lines each file holds (the Live Window drops to WINDOW past 110 %), and its next number.
            let (mut held_a, mut held_w) = (400usize, 200usize);
            let hold = |h: usize| if h > WINDOW + WINDOW / 10 { WINDOW } else { h };
            let mut r = Round { case: if case == Case::NearEnd { "near end" } else { "above view" }, rate, moved: 0, left: 0, worst: 0.0, tick_ms: Vec::new() };
            let mut total = rows(&app).unwrap_or(0);
            for _ in 0..TICKS {
                let t0 = Instant::now();
                fake.grow(APP, &batch("app", ka, rate, now, 1000));
                // worker.log goes on from where it was: 1 s of its time a tick, or 50 ms.
                let span = if case == Case::NearEnd { 1000 } else { 50 };
                fake.grow(WORKER, &batch("wrk", kw, rate, wnow, span));
                wnow += span;
                (ka, kw, now) = (ka + rate, kw + rate, now + 1000);
                (held_a, held_w) = (hold(held_a + rate), hold(held_w + rate));
                // Still held: its number is not below the oldest its file holds.
                let target_held = {
                    let n: usize = target.rsplit(' ').next().unwrap().parse().unwrap();
                    if target.starts_with("api app ") { n >= ka - held_a } else { n >= kw - held_w }
                };
                let want = (total + 2 * rate).min(2 * WINDOW + 2 * WINDOW / 10);
                // Built: the count moved (trimmed or grown).
                until(&mut app, 10, |a| rows(a).is_some_and(|n| n != total && (n >= want.min(total + 1) || n < total)));
                settle(&mut app, 180);
                total = rows(&app).unwrap_or(total);
                r.tick_ms.push(t0.elapsed().as_millis());
                if std::env::var("FLOOD_DEBUG").is_ok() {
                    eprintln!("DEBUG tick: rows {total} target {target} y {:?} (was {y0}) top {:?} follow {} grid {:?} first texts {:?}", y_of(&app, &target), top_line(&app), shows(&app, "id:live-follow"), app.screen().layout("id:grid").ok().flatten().map(|l| l.bounds), texts(&app).iter().filter(|t| t.starts_with("2026-") || t.starts_with("api ")).take(8).collect::<Vec<_>>());
                    let row_of = |t: &str| (0..8000).find(|n| shows(&app, &format!("id:row-{n} >> text:{t}")));
                    eprintln!("DEBUG target row {:?}", row_of(&target));
                }
                match (y_of(&app, &target).filter(|_| in_view(&app, &target)), target_held) {
                    (_, false) => {
                        // It left the Live Window: the view goes to the oldest line held (checked in live_keep_place).
                        r.left += 1;
                        break;
                    }
                    (Some(y), true) => {
                        let d = (y - y0).abs();
                        if d > 0.5 {
                            r.moved += 1;
                            r.worst = r.worst.max(d);
                        }
                    }
                    (None, true) => {
                        // Held, but pushed out of sight.
                        r.moved += 1;
                        r.worst = f32::INFINITY;
                    }
                }
            }
            eprintln!(
                "{:>10} | {:>5}/tick/file | moved {}/{} | left {} | worst {:>6.0} px | tick ms {:?}",
                r.case,
                rate,
                r.moved,
                r.tick_ms.len(),
                r.left,
                r.worst,
                r.tick_ms
            );
            out.push(r);
        }
    }
    eprintln!("\ncase       | rate (lines/tick/file) | ticks the line moved | worst move");
    for r in &out {
        eprintln!("{:<10} | {:>22} | {:>11}/{:<8} | {:.0} px{}", r.case, r.rate, r.moved, r.tick_ms.len(), r.worst, if r.left > 0 { " (then the line left the Live Window)" } else { "" });
    }
    let _ = std::fs::remove_dir_all(&root);
    // Up to 100 lines a tick a file (about 1,300 a second in all), the line in view never moves.
    // Past that, worker.log's lines land between nearly every pair of rows in view, and nsh's
    // `ListDiff::stayed` (a row stays only if an old neighbor is still beside it) takes the line
    // at the top for one that moved: it anchors a row lower down (design.md, Risks).
    for r in out.iter().filter(|r| r.rate <= 100) {
        assert_eq!(r.moved, 0, "{} at {}/tick: moved {} times, worst {} px", r.case, r.rate, r.moved, r.worst);
    }
}
