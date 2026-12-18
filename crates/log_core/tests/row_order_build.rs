//! Row Order in the build of a Log Space (openspec change `row-order`, tasks
//! 4.1 to 4.3): Time merges by timestamp (and applies a Clock Offset), File
//! puts one file after another in the order they are given, and Auto puts
//! each Rotation Chain (`app.log.2.gz`, `app.log.1`, `app.log`) in file
//! order and merges it by time with the other files. Not headless: files
//! made from text in memory, as the other build tests do.

use log_core::row_order::{RotationNumbering, RowOrder};
use log_core::space_view::{BuiltView, ParsedFile, build_space_view, build_space_view_listed, build_space_view_ordered, build_space_view_with_offsets, file_rotation_chains};
use log_core::workspace::log_space::LogFile;
use std::collections::HashMap;

const OLDER: RotationNumbering = RotationNumbering::HigherIsOlder;
const NEWER: RotationNumbering = RotationNumbering::HigherIsNewer;

type Files = Vec<(LogFile, ParsedFile)>;

/// A file at `path` with a line per `(seconds, tag)`, on 2026-12-08 at 10:00.
fn log(path: &str, lines: &[(&str, &str)]) -> (LogFile, ParsedFile) {
    let text: String = lines.iter().map(|(at, tag)| format!("2026-12-08 10:00:{at} INFO svc {tag}\n")).collect();
    (LogFile::from_path(path), ParsedFile::from_text(&text))
}

/// A file at `path` whose lines have no timestamp.
fn plain(path: &str, tags: &[&str]) -> (LogFile, ParsedFile) {
    let text: String = tags.iter().map(|tag| format!("plain {tag}\n")).collect();
    (LogFile::from_path(path), ParsedFile::from_text(&text))
}

fn refs(files: &Files) -> Vec<(&LogFile, &ParsedFile)> {
    files.iter().map(|(l, p)| (l, p)).collect()
}

/// The last word of each row's line, in the order of the rows.
fn tags(files: &Files, built: &BuiltView) -> Vec<String> {
    let parsed: HashMap<String, ParsedFile> = files.iter().map(|(l, p)| (l.file_id.clone(), p.clone())).collect();
    built.materialize(&parsed).iter().map(|e| e.raw_line.split_whitespace().last().unwrap_or("").to_string()).collect()
}

fn ordered(files: &Files, offsets_us: &[i64], order: RowOrder, numbering: RotationNumbering) -> Vec<String> {
    tags(files, &build_space_view_ordered(&refs(files), offsets_us, order, numbering))
}

fn chains(files: &Files, numbering: RotationNumbering) -> Vec<Vec<usize>> {
    let logs: Vec<&LogFile> = files.iter().map(|(l, _)| l).collect();
    file_rotation_chains(&logs, numbering)
}

/// `app.log.2.gz` (oldest), `app.log.1` and `app.log`, in the order a sidebar
/// shows them (newest first), each with two lines, in time order.
fn logrotate() -> Files {
    vec![
        log("/logs/app.log", &[("05.000", "c1"), ("06.000", "c2")]),
        log("/logs/app.log.1", &[("03.000", "r1a"), ("04.000", "r1b")]),
        log("/logs/app.log.2.gz", &[("01.000", "r2a"), ("02.000", "r2b")]),
    ]
}

/// `worker.log`, `app.log.1` and `app.log`: the clock of `app.log` went back
/// 5 s after the rotation, so the chain is not in time order by itself.
///
/// By time: n1 (05), o1 (10), w1 (12), n2 (15), o2 (20), w2 (30).
fn skewed() -> Files {
    vec![
        log("/logs/worker.log", &[("12.000", "w1"), ("30.000", "w2")]),
        log("/logs/app.log.1", &[("10.000", "o1"), ("20.000", "o2")]),
        log("/logs/app.log", &[("05.000", "n1"), ("15.000", "n2")]),
    ]
}

#[test]
fn a_logrotate_chain_goes_oldest_first_in_auto() {
    let files = logrotate();
    assert_eq!(chains(&files, OLDER), [vec![2, 1, 0]]);
    assert_eq!(ordered(&files, &[], RowOrder::Auto, OLDER), ["r2a", "r2b", "r1a", "r1b", "c1", "c2"]);
}

#[test]
fn file_order_keeps_the_files_as_given_not_as_a_chain() {
    let files = logrotate();
    assert_eq!(ordered(&files, &[], RowOrder::File, OLDER), ["c1", "c2", "r1a", "r1b", "r2a", "r2b"]);
    // Any order the Log Space has (a custom one) is the one the rows follow.
    let mut files = logrotate();
    files.swap(0, 2);
    assert_eq!(ordered(&files, &[], RowOrder::File, OLDER), ["r2a", "r2b", "r1a", "r1b", "c1", "c2"]);
    files.swap(1, 2);
    assert_eq!(ordered(&files, &[], RowOrder::File, OLDER), ["r2a", "r2b", "c1", "c2", "r1a", "r1b"]);
}

#[test]
fn higher_is_newer_reverses_the_numbers() {
    let files = logrotate();
    assert_eq!(chains(&files, NEWER), [vec![0, 1, 2]]);
    assert_eq!(ordered(&files, &[], RowOrder::Auto, NEWER), ["c1", "c2", "r1a", "r1b", "r2a", "r2b"]);
}

#[test]
fn date_suffixes_go_oldest_first_whatever_the_numbering() {
    // The times say nothing here: the chain is read file after file.
    let files: Files = vec![
        log("/logs/db.log", &[("01.000", "cur")]),
        log("/logs/db.log-20261029", &[("02.000", "d29")]),
        log("/logs/db.log-2026-10-27.gz", &[("03.000", "d27")]),
        log("/logs/db.log-20261028", &[("04.000", "d28")]),
    ];
    assert_eq!(chains(&files, OLDER), [vec![2, 3, 1, 0]]);
    for numbering in [OLDER, NEWER] {
        assert_eq!(ordered(&files, &[], RowOrder::Auto, numbering), ["d27", "d28", "d29", "cur"]);
    }
}

#[test]
fn auto_merges_a_chain_as_one_source_with_the_other_files() {
    let files = skewed();
    assert_eq!(chains(&files, OLDER), [vec![1, 2]]);
    // The chain is o1, o2, n1, n2 as one source against worker.log, by time.
    let want = ["o1", "w1", "o2", "n1", "n2", "w2"];
    assert_eq!(ordered(&files, &[], RowOrder::Auto, OLDER), want);
    // By time, nothing is held back by file: the clock jump in app.log shows.
    assert_eq!(ordered(&files, &[], RowOrder::Time, OLDER), ["n1", "o1", "w1", "n2", "o2", "w2"]);

    // The Filter columns follow the rows as they come: each row has its own time.
    let built = build_space_view_ordered(&refs(&files), &[], RowOrder::Auto, OLDER);
    assert_eq!(built.view.len(), 6);
    assert!(built.no_timestamp_files.is_empty());
    let index = built.index.read(&built.view.rows);
    let first = index.ts(0);
    let seconds_after_first: Vec<f64> = (0..6).map(|row| index.ts(row) - first).collect();
    for (got, want) in seconds_after_first.iter().zip([0.0, 2.0, 10.0, -5.0, 5.0, 20.0]) {
        assert!((got - want).abs() < 1e-3, "{seconds_after_first:?}");
    }
}

#[test]
fn only_time_applies_a_clock_offset() {
    let files = skewed();
    // worker.log is 100 s ahead of the others, as its Device's clock says.
    let offsets = [100_000_000, 0, 0];
    assert_eq!(ordered(&files, &offsets, RowOrder::Time, OLDER), ["n1", "o1", "n2", "o2", "w1", "w2"]);
    assert_eq!(ordered(&files, &offsets, RowOrder::Auto, OLDER), ordered(&files, &[], RowOrder::Auto, OLDER));
    assert_eq!(ordered(&files, &offsets, RowOrder::File, OLDER), ["w1", "w2", "o1", "o2", "n1", "n2"]);

    // File ignores it in the times of the rows too: w1 (12) is 2 s after o1 (10).
    let built = build_space_view_ordered(&refs(&files), &offsets, RowOrder::File, OLDER);
    let index = built.index.read(&built.view.rows);
    assert!((index.ts(0) - index.ts(2) - 2.0).abs() < 1e-3);
}

#[test]
fn the_old_builders_are_time() {
    let files = skewed();
    let offsets = [100_000_000, 0, 0];
    let time = |offsets: &[i64]| ordered(&files, offsets, RowOrder::Time, OLDER);
    assert_eq!(tags(&files, &build_space_view(&refs(&files))), time(&[]));
    assert_eq!(tags(&files, &build_space_view_with_offsets(&refs(&files), &offsets)), time(&offsets));
    // Received is built by the live Log Space, not here: it reads as Time.
    assert_eq!(ordered(&files, &offsets, RowOrder::Received, OLDER), time(&offsets));
}

#[test]
fn a_chain_of_one_is_not_a_chain() {
    // `api.log.1` has no sibling: it is a lane of its own, merged by time.
    let files: Files = vec![
        log("/logs/api.log.1", &[("01.000", "a1"), ("03.000", "a2")]),
        log("/logs/worker.log", &[("02.000", "w1")]),
    ];
    assert!(chains(&files, OLDER).is_empty());
    assert_eq!(ordered(&files, &[], RowOrder::Auto, OLDER), ["a1", "w1", "a2"]);
    assert_eq!(ordered(&files, &[], RowOrder::File, OLDER), ["a1", "a2", "w1"]);

    // The same name in two folders is two logs, not one chain.
    let files: Files = vec![log("/a/app.log", &[("05.000", "n")]), log("/b/app.log.1", &[("10.000", "o")])];
    assert!(chains(&files, OLDER).is_empty());
    assert_eq!(ordered(&files, &[], RowOrder::Auto, OLDER), ["n", "o"]);
}

#[test]
fn a_file_with_no_timestamp_in_a_chain_does_not_send_the_rest_to_the_end() {
    let files: Files = vec![
        log("/logs/y.log", &[("03.000", "y1")]),
        log("/logs/x.log.2", &[("01.000", "x2")]),
        plain("/logs/x.log.1", &["u1", "u2"]),
        log("/logs/x.log", &[("05.000", "x0")]),
    ];
    assert_eq!(chains(&files, OLDER), [vec![1, 2, 3]]);
    // The lines with no time go with the chain, between its files.
    let built = build_space_view_ordered(&refs(&files), &[], RowOrder::Auto, OLDER);
    assert_eq!(tags(&files, &built), ["x2", "u1", "u2", "y1", "x0"]);
    assert_eq!(built.no_timestamp_files, ["/logs/x.log.1"]);
}

#[test]
fn a_single_file_and_no_file_are_built_in_every_order() {
    let one: Files = vec![log("/logs/api.log", &[("02.000", "b"), ("01.000", "a")])];
    for order in [RowOrder::Time, RowOrder::File, RowOrder::Auto] {
        assert_eq!(ordered(&one, &[], order, OLDER), ["b", "a"], "{order:?}");
    }
    let none: Files = Vec::new();
    for order in [RowOrder::Time, RowOrder::File, RowOrder::Auto] {
        assert!(ordered(&none, &[], order, OLDER).is_empty(), "{order:?}");
    }
}

/// The rows of a build over `files` listed as `listed`.
fn listed(files: &Files, order: RowOrder, listed: &[usize]) -> Vec<String> {
    tags(files, &build_space_view_listed(&refs(files), &[], order, OLDER, listed))
}

#[test]
fn a_listed_order_puts_the_files_one_after_another_in_file_order() {
    // The files stay as given; the list says worker.log, then app.log.
    let files: Files = vec![log("/logs/app.log", &[("01.000", "a1"), ("03.000", "a2")]), log("/logs/worker.log", &[("02.000", "w1")])];
    assert_eq!(listed(&files, RowOrder::File, &[]), ["a1", "a2", "w1"]);
    assert_eq!(listed(&files, RowOrder::File, &[0, 1]), ["a1", "a2", "w1"]);
    assert_eq!(listed(&files, RowOrder::File, &[1, 0]), ["w1", "a1", "a2"]);
    // A list that is not each place once is the order given.
    assert_eq!(listed(&files, RowOrder::File, &[1, 1]), ["a1", "a2", "w1"]);
    assert_eq!(listed(&files, RowOrder::File, &[1]), ["a1", "a2", "w1"]);
}

#[test]
fn a_listed_order_decides_which_of_two_equal_times_comes_first() {
    let files: Files = vec![log("/logs/app.log", &[("05.000", "a")]), log("/logs/worker.log", &[("05.000", "w")])];
    assert_eq!(listed(&files, RowOrder::Time, &[]), ["a", "w"]);
    assert_eq!(listed(&files, RowOrder::Time, &[1, 0]), ["w", "a"]);
}

#[test]
fn a_listed_order_keeps_the_rows_on_their_own_files() {
    // The rows name each file by its place in `files`, whatever the list.
    let files: Files = vec![log("/logs/app.log", &[("01.000", "a1")]), log("/logs/worker.log", &[("02.000", "w1")])];
    let built = build_space_view_listed(&refs(&files), &[], RowOrder::File, OLDER, &[1, 0]);
    assert_eq!(tags(&files, &built), ["w1", "a1"]);
    assert_eq!(built.no_timestamp_files.len(), 0);
}

#[test]
fn a_listed_order_moves_a_chain_as_one_block_in_auto() {
    // app.log.1 and app.log are one chain (older first); worker.log is a lane that starts later.
    let files: Files = vec![
        log("/logs/worker.log", &[("30.000", "w1")]),
        log("/logs/app.log.1", &[("10.000", "o1")]),
        log("/logs/app.log", &[("20.000", "n1")]),
    ];
    assert_eq!(listed(&files, RowOrder::Auto, &[]), ["o1", "n1", "w1"]);
    // Listing the chain first or last changes nothing while the times tell the order.
    assert_eq!(listed(&files, RowOrder::Auto, &[1, 2, 0]), ["o1", "n1", "w1"]);
    // Without a timestamp in the way: the lanes go as listed when their times are equal.
    let same: Files = vec![log("/logs/worker.log", &[("10.000", "w1")]), log("/logs/app.log.1", &[("10.000", "o1")]), log("/logs/app.log", &[("10.000", "n1")])];
    assert_eq!(listed(&same, RowOrder::Auto, &[0, 1, 2]), ["w1", "o1", "n1"]);
    assert_eq!(listed(&same, RowOrder::Auto, &[1, 2, 0]), ["o1", "n1", "w1"]);
}
