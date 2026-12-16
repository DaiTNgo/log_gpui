//! A Clock Offset per file in the merged timeline (multi-device-live-space
//! 2.3): its rows are ordered by the time in the file plus the offset of
//! its Device, and with no offset (or "Giờ như trong file") by the time in
//! the file.

use log_core::model::{LogEntry, LogLevel};
use log_core::timeline::{RowRef, merge, merge_with_offsets};

/// 2026-12-08 10:42:00 as a Unix time, more or less: only the gaps count.
const BASE: f64 = 1_796_000_000.0;

fn entry(index: usize, at: f64, text: &str) -> LogEntry {
    LogEntry::new(index, BASE + at, String::new(), String::new(), LogLevel::Info, text.into(), text.into())
}

/// `api` on prod-1 reads 10:42:07.112 for "POST /api/checkout"; `payment`
/// on prod-2, whose clock is 1.2 s slow, reads 10:42:05.980 for "authorize
/// start" (written after it), and a later line 08.000.
fn files() -> (Vec<LogEntry>, Vec<LogEntry>) {
    let api = vec![entry(1, 7.112, "POST /api/checkout"), entry(2, 8.500, "checkout done")];
    let payment = vec![entry(1, 5.980, "authorize start"), entry(2, 8.000, "authorized")];
    (api, payment)
}

fn rows(t: &log_core::timeline::MergedTimeline) -> Vec<(u32, u32)> {
    t.rows.iter().map(|RowRef { file, line }| (*file, *line)).collect()
}

fn text<'a>(files: &'a [&'a [LogEntry]], r: (u32, u32)) -> &'a str {
    files[r.0 as usize][r.1 as usize].payload()
}

#[test]
fn a_clock_offset_puts_a_slow_devices_line_after_the_one_it_caused() {
    let (api, payment) = files();
    let files: [&[LogEntry]; 2] = [&api, &payment];

    // As written: prod-2's "authorize start" (05.980) is before the request (07.112).
    let plain = merge(&files);
    let seen: Vec<&str> = rows(&plain).into_iter().map(|r| text(&files, r)).collect();
    assert_eq!(seen, ["authorize start", "POST /api/checkout", "authorized", "checkout done"]);

    // +1.2 s on prod-2 (file 1): 07.180, after 07.112; and 09.200 after 08.500.
    let fixed = merge_with_offsets(&files, &[0.0, 1.2]);
    let seen: Vec<&str> = rows(&fixed).into_iter().map(|r| text(&files, r)).collect();
    assert_eq!(seen, ["POST /api/checkout", "authorize start", "checkout done", "authorized"]);

    // The time each row sorts by is the adjusted one.
    let want = [7.112, 7.180, 8.500, 9.200];
    assert_eq!(fixed.effective_ts.len(), want.len());
    for (got, want) in fixed.effective_ts.iter().zip(want) {
        assert!((got - (BASE + want)).abs() < 1e-3, "{got} vs {}", BASE + want);
    }
}

#[test]
fn an_offset_on_the_first_file_moves_it_the_other_way() {
    let (api, payment) = files();
    let files: [&[LogEntry]; 2] = [&api, &payment];
    // -2 s on api: 05.112 and 06.500, both before payment's 08.000 and after "authorize start".
    let t = merge_with_offsets(&files, &[-2.0, 0.0]);
    let seen: Vec<&str> = rows(&t).into_iter().map(|r| text(&files, r)).collect();
    assert_eq!(seen, ["POST /api/checkout", "authorize start", "checkout done", "authorized"]);
}

#[test]
fn zero_or_missing_offsets_are_the_merge_as_written() {
    let (api, payment) = files();
    let files: [&[LogEntry]; 2] = [&api, &payment];
    let plain = merge(&files);
    // "Giờ như trong file" gives every Device an offset of 0 again: the first order comes back.
    assert_eq!(merge_with_offsets(&files, &[0.0, 0.0]), plain);
    assert_eq!(merge_with_offsets(&files, &[]), plain);
    assert_eq!(merge_with_offsets(&files, &[0.0]), plain);
    // Going to +1.2 s and back to 0 is the same order as never having set it.
    let moved = merge_with_offsets(&files, &[0.0, 1.2]);
    assert_ne!(rows(&moved), rows(&plain));
    assert_eq!(rows(&merge_with_offsets(&files, &[0.0, 0.0])), rows(&plain));
}

#[test]
fn the_entries_keep_the_time_they_were_read_with() {
    let (api, payment) = files();
    let files: [&[LogEntry]; 2] = [&api, &payment];
    let t = merge_with_offsets(&files, &[0.0, 1.2]);
    assert_eq!(t.len(), 4);
    // Only the merge's own keys are adjusted; a second merge as written sees the same times.
    let again = merge(&files);
    assert!((again.effective_ts[0] - (BASE + 5.980)).abs() < 1e-3);
}

#[test]
fn equal_adjusted_times_keep_the_file_order() {
    let a = vec![entry(1, 3.0, "a")];
    let b = vec![entry(1, 2.0, "b")];
    let files: [&[LogEntry]; 2] = [&a, &b];
    // b +1 s reads 03.000 too: ties go to the file placed first.
    let t = merge_with_offsets(&files, &[0.0, 1.0]);
    assert_eq!(rows(&t), [(0, 0), (1, 0)]);
}
