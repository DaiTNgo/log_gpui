//! Time of the work done on a large log: `perf_probe [lines]`.
//!
//! Generates a log of `lines` lines (1,000,000 by default), parses it, and
//! times each step the app runs when the user opens the file, types in
//! Search, ticks a Filter value or adds a Highlight Rule, plus the work done
//! on every frame.
//!
//! Then it opens the real `AppView` on a 1M-line Log Space and times the
//! work the app does for a Live append batch, a Search keystroke, a Filter
//! Value toggle, a Time Range change and a Live Window trim (the first
//! lines are `app ...`). Run it in release:
//! `cargo run --release --example perf_probe [lines]`.
//!
//! `perf_probe --frames [--lines N] [--file PATH] [--frames-n K]` is the frame
//! time scenario (migrate-to-native-shell, task 1.2): the real `AppView` in a
//! 1400x900 test window on a Log Space of `N` lines (3,000,000 by default;
//! written to `PATH` first when given and missing), with Syntax Color on, one
//! Highlight Rule and one Search. It times each frame (a resize that makes
//! the window lay out and paint again, then the work parked behind it, such
//! as reading the rows now in sight) while the scroll offset sweeps the whole
//! log as a scrollbar drag does, and while Page Down is held.
use log_gpui::filter::FilterState;
use log_gpui::filter_index::FilterIndex;
use log_gpui::highlight::{HighlightRule, paint_rows};

use log_gpui::search::SearchState;
use log_gpui::space_view::ParsedFile;
use std::time::Instant;

#[path = "../tests/common/mod.rs"]
mod common;

fn rss_mb() -> f64 {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().unwrap_or(0.0) / 1024.0
}

fn time<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let out = f();
    println!("{label:<40} {:>10.2?}", t.elapsed());
    out
}

fn main() {
    if std::env::args().any(|a| a == "--histogram") {
        return histogram_probe(10_000_000);
    }
    if std::env::args().any(|a| a == "--frames") {
        return frames_probe();
    }
    let n: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(1_000_000);
    let levels = ["INFO", "DEBUG", "WARN", "ERROR"];
    let tags = ["auth", "api", "db", "cache", "worker"];
    let mut text = String::with_capacity(n * 100);
    for i in 0..n {
        let s = i % 86_400;
        text.push_str(&format!(
            "2026-09-05 {:02}:{:02}:{:02}.{:03} [{}] [{}] request {} handled user={} took {}ms\n",
            s / 3600, (s / 60) % 60, s % 60, i % 1000,
            levels[i % 4], tags[i % 5], i, i % 977, i % 300
        ));
    }
    println!("{n} lines, {:.1} MB", text.len() as f64 / 1e6);

    let parsed = time("parse", || ParsedFile::from_bytes(text.as_bytes()));
    let mut entries = parsed.entries().clone();
    let index = time("FilterIndex::build", || FilterIndex::build(&entries));

    let mut filter = FilterState::new();
    let pass = time("Filter evaluate (none)", || filter.evaluate(&index.read(), &mut entries));
    filter.toggle_value("level", "error");
    let pass_err = time("Filter evaluate (level=error)", || filter.evaluate(&index.read(), &mut entries));
    println!("  pass {} / {}", pass_err.len(), pass.len());

    let rule = HighlightRule::new(1, "level", &["warn".into()], &[], log_gpui::palette::next_rule_color(0)).ok();
    if let Some(rule) = rule {
        time("paint_rows (1 rule)", || paint_rows(&[rule], &entries));
    }

    let mut search = SearchState::new();
    for q in ["t", "ti", "timeout", "user=42"] {
        search.query = q.into();
        time(&format!("Search update_matches '{q}'"), || search.update_matches(&entries, &pass));
        println!("  matches {}", search.total_matches());
    }

    // Per frame: the canvas looks for the longest message among every row.
    let visible: Vec<usize> = (0..entries.len()).collect();
    let _ = &visible;
    // Worst case of finding a line: not the selected row, so a full scan.
    let target = entries.last().unwrap();
    time("line lookup, full scan (last)", || {
        entries.iter().position(|e| {
            e.index == target.index && e.generation == target.generation
                && e.file_id.as_deref().unwrap_or("") == target.file_id.as_deref().unwrap_or("")
        })
    });
    time("visible_indices rebuild", || (0..entries.len()).collect::<Vec<usize>>());

    drop((parsed, entries, index, text));
    histogram_probe(10_000_000);
    app_probe(n);
    tab_switch_probe(n);
}

/// The Time Histogram's count over `n` rows (target: under 30 ms for 10M),
/// from the per-row arrays the view holds: no line is read. Then with
/// Swimlanes, split by a column of 8 and of 1000 values (`--histogram`
/// runs only this).
fn histogram_probe(n: usize) {
    use log_gpui::model::LogLevel;
    use log_gpui::time_histogram::{LaneIds, RowFacts, TimeAxis, class_of, count_buckets};
    let start = 1_788_566_400.0;
    // A day of lines; every tenth row a Continuation Line.
    let ts: Vec<f64> = (0..n).map(|i| start + (i as f64) * 86_400.0 / n as f64).collect();
    let levels = [LogLevel::Info, LogLevel::Debug, LogLevel::Warn, LogLevel::Error];
    let class: Vec<u8> = (0..n).map(|i| class_of(Some(levels[i % 4]), i % 10 == 9)).collect();
    let pass: Vec<usize> = (0..n).filter(|i| i % 4 == 3).collect();
    let matches: Vec<usize> = (0..n).step_by(997).collect();
    let axis = TimeAxis::new(start..start + 86_400.0, 1200.0);
    let rows = RowFacts { ts: &ts, class: &class };
    time(&format!("histogram count_buckets {}M", n / 1_000_000), || count_buckets(rows, &axis, None, &matches, None));
    let b = time(&format!("histogram count_buckets {}M + Filter", n / 1_000_000), || {
        count_buckets(rows, &axis, Some(log_gpui::filter::PassFrom::Rows(&pass)), &matches, None)
    });
    println!("  {} columns of {}s", b.counts.len(), axis.step.seconds());
    for values in [8usize, 1000] {
        // A Parent Line in 50 has no value.
        let ids: Vec<u16> = (0..n).map(|i| if i % 50 == 48 { u16::MAX } else { (i * 7 % values) as u16 }).collect();
        let lanes = Some(LaneIds { ids: &ids, values });
        let b = time(&format!("histogram count_buckets {}M + Filter + lanes of {values} values", n / 1_000_000), || {
            count_buckets(rows, &axis, Some(log_gpui::filter::PassFrom::Rows(&pass)), &matches, lanes)
        });
        let l = b.lanes.expect("lanes");
        println!("  {} lanes, {} values in Other, empty lane: {}", l.set.slots.len(), l.set.other_count, l.set.has_empty);
    }
}

fn live_line(i: usize) -> String {
    let levels = ["INFO", "DEBUG", "WARN", "ERROR"];
    // One line a second, so time never goes backwards in a 1M-line file.
    let s = i % 86_400;
    format!(
        "2026-09-{:02} {:02}:{:02}:{:02}.{:03} [{}] request {} handled user={} took {}ms",
        5 + i / 86_400, s / 3600, (s / 60) % 60, s % 60, i % 1000, levels[i % 4], i, i % 977, i % 300
    )
}

/// The real app on `n` timestamped lines, driven through the calls the UI
/// and the Live pump make.
fn app_probe(n: usize) {
    use log_gpui::live::{SourceEvent, SourceHandle, SourceStatus};
    use log_gpui::workspace::log_space::{ImportSource, LogSpaceKind};

    let mut cx = gpui::TestAppContext::single();
    let mut h = common::open_app(&mut cx);
    let path = h.dir.path().join("big.log");
    let text: String = (0..n).map(|i| live_line(i) + "\n").collect();
    std::fs::write(&path, &text).unwrap();
    drop(text);
    let source = ImportSource::Disk(path.to_string_lossy().into_owned());
    let rss_before = rss_mb();
    time("app open Log Space", || {
        h.view.update(&mut h.cx, |app, cx| app.create_log_space("Probe", LogSpaceKind::Static, &[source], cx));
        h.cx.run_until_parked();
    });
    let rows = h.view.read_with(&h.cx, |app, _| app.view.len());
    println!("  app rows {rows}, RSS +{:.0} MB", rss_mb() - rss_before);
    // The view built again from the files, as a rebuild or a tab switch does.
    time("app rebuild the open view", || {
        h.view.update(&mut h.cx, |app, cx| app.rebuild_open_view_keeping_position(cx));
    });

    // Two Highlight Rules, and a Search that matches many lines.
    h.view.update(&mut h.cx, |app, cx| {
        for (i, v) in ["warn", "error"].iter().enumerate() {
            let color = log_gpui::palette::next_rule_color(i);
            let _ = app.add_highlight_rule("level", &[v.to_string()], &[], color, cx);
        }
    });
    h.cx.run_until_parked();
    // Enter in the Search field: a Scan of every line, read from disk.
    time("app Search (Enter, every line)", || {
        h.view.update(&mut h.cx, |app, cx| app.trigger_search_query("user=42", cx));
        h.cx.run_until_parked();
    });
    let matches = h.view.read_with(&h.cx, |app, _| app.focus.search().matched_rows.len());
    println!("  matches {matches}");

    // A source that stands for a Remote File: the probe sends its events.
    let file_id = h.view.read_with(&h.cx, |app, _| app.parsed_files.keys().next().unwrap().clone());
    let (tx, events) = async_channel::unbounded();
    let (commands, _commands_rx) = async_channel::unbounded();
    h.view.update(&mut h.cx, |app, _| {
        if let Some(old) = app.live.sources.remove(&file_id) {
            old.handle.close();
        }
        // No trim until the probe asks for one.
        app.live.window = usize::MAX / 4;
        let seq = 1_000;
        app.live.sources.insert(
            file_id.clone(),
            log_gpui::app::live::LiveSourceState {
                handle: SourceHandle { events, commands },
                seq,
                status: SourceStatus::Live,
                name: "big.log".into(),
                remote: true,
                command: false,
                numbers_unavailable: false,
                health: Default::default(),
            },
        );
    });

    let state = |h: &mut common::Harness, what: &str| {
        let (rows, matches, pass) = h.view.read_with(&h.cx, |app, _| {
            (app.view.len(), app.focus.search().total_matches(), app.filter_pass.len())
        });
        println!("  after {what}: rows {rows}, matches {matches}, passing {pass}");
    };
    state(&mut h, "setup");
    let mut next = n;
    let mut send_batch = |count: usize| {
        let lines: Vec<String> = (next..next + count).map(live_line).collect();
        let bytes = lines.iter().map(|l| l.len() as u32 + 1).collect();
        next += count;
        tx.try_send(SourceEvent::Append { lines, bytes, streams: None }).unwrap();
    };

    send_batch(1_000);
    time("app Live append batch (1,000 lines)", || {
        h.view.update(&mut h.cx, |app, cx| app.pump_live(cx));
    });
    state(&mut h, "Live append batch (1,000 lines)");

    time("app Search keystroke, UI thread ('user=4')", || {
        h.view.update(&mut h.cx, |app, cx| app.type_search_query("user=4", cx));
    });
    time("app Search Matches after the pause", || {
        h.cx.executor().advance_clock(std::time::Duration::from_millis(150));
        h.cx.run_until_parked();
    });
    state(&mut h, "Search keystroke ('user=4')");

    // The next query after a small Live batch: the texts of the old rows are
    // kept from the scan before, only the new ones are copied.
    send_batch(1_000);
    h.view.update(&mut h.cx, |app, cx| app.pump_live(cx));
    time("app Search keystroke, UI thread ('user=45')", || {
        h.view.update(&mut h.cx, |app, cx| app.type_search_query("user=45", cx));
    });
    time("app Search Matches after the pause (next query)", || {
        h.cx.executor().advance_clock(std::time::Duration::from_millis(150));
        h.cx.run_until_parked();
    });

    // The first scan of every row after a batch that only touched the new
    // rows pays for bringing the old rows' memory back in (tens of ms at
    // 1M lines): do it once before measuring, so the lines compare the work.
    h.view.update(&mut h.cx, |app, cx| {
        app.filter_toggle_value("level", "info", cx);
        app.filter_toggle_value("level", "info", cx);
    });
    time("app Filter Value toggle (level=error)", || {
        h.view.update(&mut h.cx, |app, cx| app.filter_toggle_value("level", "error", cx));
    });
    state(&mut h, "Filter Value toggle (level=error)");

    // Typed in the From input, as the user does.
    let from_input = h.view.read_with(&h.cx, |app, _| app.filter_ui.from_input.clone());
    h.cx.update(|window, cx| {
        from_input.update(cx, |state, cx| state.set_value("2026-09-10 00:00", window, cx));
    });
    time("app Time Range change (From)", || {
        h.view.update(&mut h.cx, |app, cx| app.on_time_inputs_changed(cx));
    });
    state(&mut h, "Time Range change (From)");

    // A Live Window a tenth under the rows held: the next batch drops the
    // oldest ~100,000 lines.
    h.view.update(&mut h.cx, |app, _| app.live.window = n * 9 / 10);
    send_batch(1_000);
    time("app Live Window trim (~100k lines)", || {
        h.view.update(&mut h.cx, |app, cx| app.pump_live(cx));
    });
    state(&mut h, "Live Window trim (~100k lines)");
}

/// Two Log Spaces of `n` lines each, open in two tabs: switching between
/// them (task 7.4).
fn tab_switch_probe(n: usize) {
    use log_gpui::workspace::log_space::{ImportSource, LogSpaceKind};

    let mut cx = gpui::TestAppContext::single();
    let mut h = common::open_app(&mut cx);
    for name in ["a", "b"] {
        let path = h.dir.path().join(format!("{name}.log"));
        let text: String = (0..n).map(|i| live_line(i) + "\n").collect();
        std::fs::write(&path, &text).unwrap();
        let source = ImportSource::Disk(path.to_string_lossy().into_owned());
        h.view.update(&mut h.cx, |app, cx| app.create_log_space(name, LogSpaceKind::Static, &[source], cx));
        h.cx.run_until_parked();
    }
    let tabs = h.view.read_with(&h.cx, |app, _| app.workspace_state.active_project().map_or(0, |p| p.working_set.tab_count()));
    println!("  tabs {tabs}");
    for i in 0..4 {
        time(&format!("app switch tab ({i})"), || {
            h.view.update(&mut h.cx, |app, cx| app.next_tab(cx));
            h.cx.run_until_parked();
        });
    }
}

fn arg_value(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[(((sorted.len() - 1) as f64) * p).round() as usize]
}

fn report(label: &str, mut ms: Vec<f64>) {
    ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "{label:<34} frames {:>5}  p50 {:>8.2} ms  p95 {:>8.2} ms  p99 {:>8.2} ms  max {:>8.2} ms",
        ms.len(),
        percentile(&ms, 0.5),
        percentile(&ms, 0.95),
        percentile(&ms, 0.99),
        ms.last().unwrap()
    );
}

/// p50/p99/max frame time while the scrollbar is dragged over the whole log
/// and while Page Down is held, on `--lines` lines (3,000,000 by default).
fn frames_probe() {
    use gpui::{Modifiers, point, px, size};
    use log_gpui::workspace::log_space::{ImportSource, LogSpaceKind};

    let n: usize = arg_value("--lines").and_then(|a| a.parse().ok()).unwrap_or(3_000_000);
    let frames: usize = arg_value("--frames-n").and_then(|a| a.parse().ok()).unwrap_or(600);
    let mut cx = gpui::TestAppContext::single();
    let mut h = common::open_app(&mut cx);
    let path = match arg_value("--file") {
        Some(p) => std::path::PathBuf::from(p),
        None => h.dir.path().join("big.log"),
    };
    if !path.exists() {
        use std::io::Write;
        let mut w = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        for i in 0..n {
            writeln!(w, "{}", live_line(i)).unwrap();
        }
    }
    println!("file {} ({} MB), {n} lines", path.display(), std::fs::metadata(&path).unwrap().len() / 1_000_000);
    let rss0 = rss_mb();
    let source = ImportSource::Disk(path.to_string_lossy().into_owned());
    time("open Log Space", || {
        h.view.update(&mut h.cx, |app, cx| app.create_log_space("Probe", LogSpaceKind::Static, &[source], cx));
        h.cx.run_until_parked();
    });
    // Syntax Color on (explicitly), one Highlight Rule, one Search.
    h.view.update(&mut h.cx, |app, cx| {
        app.set_show_syntax_color(true, cx);
        let color = log_gpui::palette::next_rule_color(0);
        let _ = app.add_highlight_rule("level", &["warn".to_string()], &[], color, cx);
    });
    h.cx.run_until_parked();
    time("Search (Enter, every line)", || {
        h.view.update(&mut h.cx, |app, cx| app.trigger_search_query("user=42", cx));
        h.cx.run_until_parked();
    });
    let (rows, matches, syntax) = h.view.read_with(&h.cx, |app, _| {
        (app.view.len(), app.focus.search().total_matches(), app.workspace_state.show_syntax_color)
    });
    println!("rows {rows}, matches {matches}, syntax color {syntax}, RSS +{:.0} MB", rss_mb() - rss0);

    let mut tick = 0usize;
    let mut frame = |h: &mut common::Harness| {
        tick += 1;
        let t = Instant::now();
        h.cx.simulate_resize(size(px(1400.0 + (tick % 2) as f32), px(900.0)));
        h.cx.run_until_parked();
        t.elapsed().as_secs_f64() * 1e3
    };
    // Warm up: first layout.
    for _ in 0..5 {
        frame(&mut h);
    }
    let handle = h.view.read_with(&h.cx, |app, _| app.scroll_handle.clone());
    let (row_height, viewport, max) = h.view.read_with(&h.cx, |app, _| {
        let b = handle.0.borrow().base_handle.clone();
        (app.text_scale().row_height(), f32::from(b.bounds().size.height), f32::from(b.max_offset().y))
    });
    println!("row height {row_height}px, viewport {viewport}px, scroll range {max}px ({:.0} rows)", max / row_height);

    // Scrollbar drag: the thumb moves from the top to the bottom and back
    // over `frames` frames, so each frame lands on rows not read before.
    let mut drag = Vec::new();
    for pass in 0..2 {
        for k in 0..frames / 2 {
            let f = k as f32 / (frames / 2 - 1) as f32;
            let f = if pass == 0 { f } else { 1.0 - f };
            let base = handle.0.borrow().base_handle.clone();
            base.set_offset(point(base.offset().x, px(-max * f)));
            drag.push(frame(&mut h));
        }
    }
    report("scrollbar drag (top-bottom-top)", drag);

    // Page Down held from the top: one key press a frame, 30 a second.
    h.view.update(&mut h.cx, |app, cx| app.jump_to_row(0, cx));
    h.cx.run_until_parked();
    let fh = h.view.read_with(&h.cx, |app, _| app.focus_handle.clone());
    h.cx.update(|window, cx| window.focus(&fh, cx));
    let start_row = h.view.read_with(&h.cx, |app, _| app.selected_row_pos);
    let mut pd = Vec::new();
    for _ in 0..frames {
        let t = Instant::now();
        h.cx.simulate_keystrokes("pagedown");
        h.cx.run_until_parked();
        pd.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let end_row = h.view.read_with(&h.cx, |app, _| app.selected_row_pos);
    println!("page down: selected row {start_row:?} -> {end_row:?}");
    report("Page Down held (key + frame)", pd);
    let _ = Modifiers::none();
    println!("RSS now {:.0} MB (+{:.0} MB)", rss_mb(), rss_mb() - rss0);
}
