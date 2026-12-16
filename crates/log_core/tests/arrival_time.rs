//! Arrival Time (openspec change `this-computer` 2.1 to 2.4): a Local Live
//! File whose lines have no time of their own gives each line the time the
//! app read it; a file with times keeps its own rules (a stack trace stays
//! with its parent line); the times live in a table outside the Line Index,
//! so a Line Index built again keeps them. In memory, as a Live file is held.

use log_core::index::arrival::{ArrivalTable, arrival_text, local_clock_ms};
use log_core::index::file::{Extended, IndexedFile};
use log_core::index::indexing::IndexOptions;
use log_core::index::meta::{LineMeta, flags::{ARRIVAL, HAS_TIME, OWN_TS}};
use log_core::index::{BytesSource, ByteSource};
use log_core::live::{LineSource, LocalFileSource, SourceCommand, SourceEvent};
use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// `2026-12-08 hh:mm:ss` as the files' clock counts it: ms, local wall time read as UTC.
fn at(h: u32, m: u32, s: u32) -> i64 {
    chrono::NaiveDate::from_ymd_opt(2026, 12, 8).unwrap().and_hms_opt(h, m, s).unwrap().and_utc().timestamp_millis()
}

/// A Live file held in memory, with its Arrival Times, read as `LiveFile` reads it.
struct Live {
    source: Arc<BytesSource>,
    table: Arc<ArrivalTable>,
    options: IndexOptions,
    file: IndexedFile,
}

fn options(table: &Arc<ArrivalTable>) -> IndexOptions {
    IndexOptions { arrival: Some(table.clone()), ..IndexOptions::default() }
}

impl Live {
    fn new() -> Self {
        let source = Arc::new(BytesSource::new(Vec::new()));
        let table = Arc::new(ArrivalTable::new());
        let options = options(&table);
        let file = IndexedFile::index_now(source.clone() as Arc<dyn ByteSource>, options.clone()).unwrap();
        Live { source, table, options, file }
    }

    /// A batch of lines read at `ms`: its time goes into the table, then the lines are indexed.
    fn push(&mut self, lines: &[&str], ms: i64) {
        let owned: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        self.table.batch(self.file.len(), &owned, Some(ms), None);
        self.source.append(joined(lines).as_bytes());
        loop {
            match self.file.extend().unwrap() {
                Extended::Appended { more: true, .. } => continue,
                _ => break,
            }
        }
    }

    fn metas(&self) -> Vec<LineMeta> {
        (0..self.file.len()).map(|n| self.file.meta(n).unwrap()).collect()
    }
}

fn joined(lines: &[&str]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

/// A file as indexed from scratch over the same bytes and table (what a Line Index built again does).
fn rebuilt(source: &Arc<BytesSource>, options: IndexOptions) -> Vec<LineMeta> {
    let file = IndexedFile::index_now(source.clone() as Arc<dyn ByteSource>, options).unwrap();
    (0..file.len()).map(|n| file.meta(n).unwrap()).collect()
}

const PRINTED: [&str; 5] = ["Launching lib/main.dart on iPhone 15", "Running Xcode build...", "Hot reload", "Reloaded 1 of 800 libraries", "  at somewhere in the output"];

/// `flutter.log`: its lines have no time. The first two were there when Follow started (10:05:00).
fn flutter() -> Live {
    let mut live = Live::new();
    live.push(&PRINTED[..2], at(10, 5, 0));
    live.push(&PRINTED[2..3], at(10, 5, 2));
    live.push(&PRINTED[3..], at(10, 5, 7));
    live
}

#[test]
fn lines_without_times_take_the_time_their_batch_arrived() {
    let live = flutter();
    let want = [at(10, 5, 0), at(10, 5, 0), at(10, 5, 2), at(10, 5, 7), at(10, 5, 7)];
    for (n, ms) in want.into_iter().enumerate() {
        let m = live.file.meta(n).unwrap();
        // A time of its own, in the Line Index, and no Continuation Line: not even the indented one.
        assert_eq!(m.flags & (HAS_TIME | OWN_TS | ARRIVAL), HAS_TIME | OWN_TS | ARRIVAL, "line {n}");
        assert_eq!((m.ts_us, m.parent_dist), (ms * 1000, 0), "line {n}");
        // The cell shows the time; the line's text is what the file has.
        let e = live.file.entry(n).unwrap();
        assert!(e.is_arrival(), "line {n}");
        assert_eq!(e.time_str(), arrival_text(ms * 1000), "line {n}");
        assert_eq!(&*e.raw_line, PRINTED[n], "line {n}");
    }
    assert_eq!(live.file.entry(2).unwrap().time_str(), "10:05:02.000");
    assert!(live.table.is_arrival());
    // The column is as wide as the time.
    assert!(live.file.max_chars().timestamp >= log_core::index::arrival::ARRIVAL_TEXT_CHARS);
}

#[test]
fn the_lines_that_were_there_take_the_time_follow_started_and_keep_their_order() {
    let mut live = Live::new();
    // 200 lines already in the file when it was followed, then one that arrives later.
    let old: Vec<String> = (0..200).map(|i| format!("old output {i}")).collect();
    let old_refs: Vec<&str> = old.iter().map(String::as_str).collect();
    live.push(&old_refs, at(10, 5, 0));
    live.push(&["new output"], at(10, 5, 9));
    let metas = live.metas();
    assert_eq!(metas.len(), 201);
    assert!(metas[..200].iter().all(|m| m.ts_us == at(10, 5, 0) * 1000));
    assert_eq!(metas[200].ts_us, at(10, 5, 9) * 1000);
    assert!(metas.windows(2).all(|w| w[0].ts_us <= w[1].ts_us));
    assert_eq!(&*live.file.entry(0).unwrap().raw_line, "old output 0");
    assert_eq!(&*live.file.entry(199).unwrap().raw_line, "old output 199");
}

#[test]
fn a_stack_trace_in_a_file_with_times_stays_with_its_parent_line() {
    let mut live = Live::new();
    live.push(&["2026-12-08 10:00:01.000 ERROR boom", "  at a.dart:1", "  at b.dart:2", "2026-12-08 10:00:02.000 INFO ok"], at(10, 5, 0));
    // The next batch is in the same Generation: its stack trace goes with the line above it.
    live.push(&["  at c.dart:3"], at(10, 5, 5));
    let m = live.metas();
    assert!(!live.table.is_arrival(), "a file with times keeps the old rules");
    assert_eq!(m.iter().map(|m| m.parent_dist).collect::<Vec<_>>(), [0, 1, 2, 0, 1]);
    assert!(m.iter().all(|m| m.flags & ARRIVAL == 0));
    // Each Continuation Line takes its parent's time, not the time it arrived.
    assert_eq!((m[1].ts_us, m[2].ts_us), (m[0].ts_us, m[0].ts_us));
    assert_eq!(m[4].ts_us, m[3].ts_us);
    assert!(!live.file.entry(4).unwrap().is_arrival());
}

#[test]
fn a_new_generation_decides_again_and_the_old_lines_keep_their_times() {
    let mut live = Live::new();
    live.push(&["no time here", "nor here"], at(10, 5, 0));
    assert!(live.table.is_arrival());
    // The file was truncated and written again, now with times.
    live.table.new_generation();
    live.push(&["2026-12-08 10:00:01.000 INFO again", "  at stack"], at(10, 6, 0));
    assert!(!live.table.is_arrival());
    let m = live.metas();
    assert_eq!(m.iter().map(|m| m.flags & ARRIVAL != 0).collect::<Vec<_>>(), [true, true, false, false]);
    assert_eq!(m[3].parent_dist, 1);
    // The stack line goes with the line above it, in the new Generation.
    assert_eq!(m[3].ts_us, m[2].ts_us);
}

#[test]
fn the_times_survive_a_line_index_rebuilt() {
    let live = flutter();
    let before = live.metas();
    // Built again from the same bytes: one block, and many small ones read in parallel.
    assert_eq!(rebuilt(&live.source, live.options.clone()), before);
    for block_bytes in [7, 30, 64] {
        let options = IndexOptions { block_bytes: Some(block_bytes), ..live.options.clone() };
        assert_eq!(rebuilt(&live.source, options), before, "blocks of {block_bytes} bytes");
    }
    // The oldest two lines let go (Live Window): the table follows, the lines after them keep their times.
    live.table.reframe(-2, 3);
    let rest: Vec<&str> = PRINTED[2..].to_vec();
    let source = Arc::new(BytesSource::new(joined(&rest).into_bytes()));
    assert_eq!(rebuilt(&source, live.options.clone()), &before[2..]);
    // The times come from the table and the lines, so an Index Cache of the metas has no part in it.
    assert_eq!(live.table.time_ms(0), Some(at(10, 5, 2)));
}

#[test]
fn a_file_with_no_table_reads_as_it_always_did() {
    // Auto-detect, no Arrival Times: lines before the first time take it, an untimed file has none.
    let source = Arc::new(BytesSource::new(joined(&PRINTED).into_bytes()));
    let metas = rebuilt(&source, IndexOptions::default());
    assert!(metas.iter().all(|m| m.flags & ARRIVAL == 0 && m.ts_us == log_core::index::meta::NO_TIME));
}

/// The first `Append` its source sends and its arrival time, waiting up to 5 s.
fn next_append(events: &async_channel::Receiver<SourceEvent>) -> (Vec<String>, i64) {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        match events.try_recv() {
            Ok(SourceEvent::Append { lines, arrival_ms, .. }) => return (lines, arrival_ms.expect("a Local Live File says when a batch arrived")),
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    panic!("no Append in 5 s");
}

#[test]
fn a_local_file_source_says_when_each_batch_arrived() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("flutter.log");
    std::fs::write(&path, "Launching\nRunning\n").unwrap();

    let before = local_clock_ms();
    let handle = LocalFileSource::new(&path, 0).spawn();
    // The lines that were in the file come with the time Follow started.
    let (lines, first) = next_append(&handle.events);
    let after = local_clock_ms();
    assert_eq!(lines, ["Launching", "Running"]);
    assert!((before..=after).contains(&first), "{before} <= {first} <= {after}");

    // A line written later comes with the time it was read.
    std::thread::sleep(Duration::from_millis(400));
    let written = local_clock_ms();
    std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"Hot reload\n").unwrap();
    let (lines, second) = next_append(&handle.events);
    let read = local_clock_ms();
    assert_eq!(lines, ["Hot reload"]);
    assert!((written..=read).contains(&second), "{written} <= {second} <= {read}");
    assert!(second > first);
    handle.send(SourceCommand::Close);
}
