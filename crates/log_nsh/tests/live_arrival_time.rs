//! Arrival Time in a Log Space (this-computer 2.4, 4.7): a Live file with no
//! times of its own (`flutter.log`, the output of a program) sorts among the
//! rows of a file with times by the time the app read each line. The lines
//! that were there take the time Follow started, a stack trace in the file
//! with times stays with its parent line, the TIMESTAMP cell is marked as an
//! Arrival Time (muted italics in the grid), and Go to Time and Time Delta
//! read it. Not headless: a `Space` made from lines in memory, as a Live Log
//! Space builds it. The core of it is in log_core's `arrival_time` test.

use log_core::index::arrival::ArrivalTable;
use log_core::index::file::IndexedFile;
use log_core::index::indexing::IndexOptions;
use log_core::index::{BytesSource, ByteSource};
use log_core::space_view::ParsedFile;
use log_nsh::file::clock_ms;
use log_nsh::space::{Reading, Space, SpaceFile};
use std::sync::Arc;

/// `2026-12-08 hh:mm:ss` as the files' clock counts it: ms, local wall time read as UTC.
fn at(h: u32, m: u32, s: u32) -> i64 {
    chrono::NaiveDate::from_ymd_opt(2026, 12, 8).unwrap().and_hms_opt(h, m, s).unwrap().and_utc().timestamp_millis()
}

const API: &str = "2026-12-08 10:00:01.000 ERROR api checkout failed\n\
  at Checkout.run (checkout.dart:12)\n\
  at main (main.dart:3)\n\
2026-12-08 10:00:03.000 INFO api retry ok\n";

/// `flutter.log` as Follow read it: two lines were there at 10:00:00, two more came at 10:00:02.
fn flutter() -> ParsedFile {
    let lines = ["Launching lib/main.dart on iPhone 15", "Running Xcode build...", "Hot reload", "Reloaded 3 libraries"];
    let owned = |r: std::ops::Range<usize>| lines[r].iter().map(|l| l.to_string()).collect::<Vec<_>>();
    let table = Arc::new(ArrivalTable::new());
    table.batch(0, &owned(0..2), Some(at(10, 0, 0)), None);
    table.batch(2, &owned(2..4), Some(at(10, 0, 2)), None);
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    let source = Arc::new(BytesSource::new(text.into_bytes()));
    let options = IndexOptions { arrival: Some(table), ..IndexOptions::default() };
    ParsedFile::from_indexed(IndexedFile::index_now(source as Arc<dyn ByteSource>, options).unwrap())
}

/// The space of `api.log` (file 0, with times) and `flutter.log` (file 1, none).
fn space() -> Space {
    let api = SpaceFile::read("api".into(), "/var/log/api.log".into(), ParsedFile::from_text(API));
    let flutter = SpaceFile::read("flutter".into(), "/home/dev/logs/flutter.log".into(), flutter());
    Space::of_read("dev".into(), vec![api, flutter], Reading::default(), 4, 2)
}

fn places(s: &Space) -> Vec<(usize, usize)> {
    (0..s.len()).map(|n| s.at(n).unwrap()).collect()
}

#[test]
fn a_file_without_times_interleaves_with_a_file_with_times_by_arrival_time() {
    let s = space();
    // The 2 lines that were there (10:00:00), the error and its stack trace (10:00:01), the lines
    // read at 10:00:02, then the api line at 10:00:03.
    assert_eq!(places(&s), [(1, 0), (1, 1), (0, 0), (0, 1), (0, 2), (1, 2), (1, 3), (0, 3)]);
    let rows = s.parsed(0, s.len());
    let texts: Vec<&str> = rows.iter().map(|r| r.raw.as_str()).collect();
    assert_eq!(texts[0], "Launching lib/main.dart on iPhone 15");
    assert_eq!(texts[5], "Hot reload");
    // The line's text is what the file has: the time is not written into it.
    assert!(rows.iter().filter(|r| &*r.source == "flutter").all(|r| !r.raw.contains("10:0")));
    // Its TIMESTAMP cell shows the Arrival Time, marked; the file with times shows its own.
    let flags: Vec<bool> = rows.iter().map(|r| r.arrival).collect();
    assert_eq!(flags, [true, true, false, false, false, true, true, false]);
    assert_eq!((rows[0].time(), rows[5].time(), rows[6].time()), ("10:00:00.000", "10:00:02.000", "10:00:02.000"));
    assert!(rows[2].time().contains("10:00:01.000"), "{}", rows[2].time());
}

#[test]
fn a_stack_trace_in_the_file_with_times_stays_with_its_parent_line() {
    let s = space();
    // Row 2 is the error, rows 3 and 4 its stack trace: nothing from flutter.log between them,
    // although flutter.log has lines at 10:00:00 and 10:00:02 around it.
    assert_eq!((s.timed_row(3), s.timed_row(4)), (Some(2), Some(2)));
    assert_eq!(s.block(2, 10), [2, 3, 4]);
    // The Arrival Time of a line is a time of its own: Time Delta goes by it.
    assert_eq!(s.row_time(5).unwrap(), (s.own_time(5), false));
    assert_eq!(s.own_time(5).unwrap() - s.own_time(2).unwrap(), 1_000_000);
    assert_eq!(s.own_time(0).unwrap() - s.own_time(2).unwrap(), -1_000_000);
    assert_eq!((s.own_time(3), s.row_time(3).unwrap().1), (None, true));
}

#[test]
fn go_to_time_finds_a_row_by_its_arrival_time() {
    let s = space();
    let go = |t: &str| s.first_at_or_after(clock_ms(t).unwrap());
    assert_eq!(go("10:00:02"), Some((5, "10:00:02.000".to_string())));
    assert_eq!(go("10:00:00"), Some((0, "10:00:00.000".to_string())));
    assert_eq!(go("10:00:02.500").map(|(n, _)| n), Some(7));
    assert_eq!(go("10:00:04"), None);
}

#[test]
fn a_space_of_one_file_without_times_is_in_the_order_of_its_lines_and_has_times() {
    let flutter = SpaceFile::read("flutter".into(), "/home/dev/logs/flutter.log".into(), flutter());
    let s = Space::of_read("flutter".into(), vec![flutter], Reading::default(), 4, 2);
    assert_eq!(places(&s), [(0, 0), (0, 1), (0, 2), (0, 3)]);
    let rows = s.parsed(0, 4);
    assert!(rows.iter().all(|r| r.arrival));
    assert_eq!(rows.iter().map(|r| r.time()).collect::<Vec<_>>(), ["10:00:00.000", "10:00:00.000", "10:00:02.000", "10:00:02.000"]);
    assert_eq!(s.first_at_or_after(clock_ms("10:00:01").unwrap()).map(|(n, _)| n), Some(2));
}
