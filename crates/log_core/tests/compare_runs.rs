//! Compare (change `compare-runs`, tasks 2.1 to 2.4): cutting Runs at a
//! Start Keyword, normalizing messages, matching two sides like git diff.

use log_core::compare::{
    BLANK, FOLD_FROM, Shown, layout, place_of, runs_from_starts, Line, MAX_LINES, RowKind, RunInfo, Side, compare, default_left, default_right, describe_runs, differing_values, normalize,
    split_runs,
};
use log_core::model::LogLevel;
use log_core::search_expr::{self, Matcher};

// ───────────────────────────── Runs ─────────────────────────────

fn matcher(text: &str) -> Matcher {
    Matcher::compile(&search_expr::parse(text).unwrap().unwrap())
}

fn runs_of(lines: &[&str], keyword: &str) -> Vec<std::ops::Range<usize>> {
    let m = matcher(keyword);
    split_runs(lines.len(), |r| m.is_match(lines[r]))
}

#[test]
fn a_keyword_that_repeats_makes_a_run_for_each_match() {
    let lines = [
        "boot", "Application started", "a", "b", "APPLICATION STARTED", "c", "application started", "d", "e",
    ];
    let runs = runs_of(&lines, "application started");
    assert_eq!(runs, vec![1..4, 4..6, 6..9]);
}

#[test]
fn the_third_run_ends_just_before_the_fourth_match() {
    let mut lines = Vec::new();
    for n in 0..12 {
        lines.push(format!("Application started #{n}"));
        lines.push("work".to_string());
        lines.push("more work".to_string());
    }
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let runs = runs_of(&lines, "application started");
    assert_eq!(runs.len(), 12);
    assert_eq!(runs[2], 6..9);
    assert_eq!(runs[11], 33..36);
}

#[test]
fn no_match_makes_no_run() {
    assert!(runs_of(&["a", "b"], "checkout").is_empty());
    assert!(split_runs(0, |_| true).is_empty());
}

#[test]
fn lines_before_the_first_match_belong_to_no_run() {
    let runs = runs_of(&["x", "y", "start", "z"], "start");
    assert_eq!(runs, vec![2..4]);
    assert!(runs.iter().all(|r| !r.contains(&0) && !r.contains(&1)));
}

#[test]
fn a_run_may_be_the_start_line_alone() {
    assert_eq!(runs_of(&["start", "start", "x"], "start"), vec![0..1, 1..3]);
}

#[test]
fn a_regex_start_keyword_is_run_the_same_way() {
    let re = regex::RegexBuilder::new(r"^boot #\d+").case_insensitive(true).build().unwrap();
    let lines = ["BOOT #1", "a", "boot #2", "b", "not boot #3"];
    assert_eq!(split_runs(lines.len(), |r| re.is_match(lines[r])), vec![0..2, 2..5]);
}

#[test]
fn runs_from_found_rows_are_the_same_as_split_runs() {
    let lines = ["x", "start", "a", "start", "b", "c", "start"];
    let found: Vec<usize> = (0..lines.len()).filter(|&r| lines[r] == "start").collect();
    assert_eq!(runs_from_starts(&found, lines.len()), split_runs(lines.len(), |r| lines[r] == "start"));
    assert!(runs_from_starts(&[], 5).is_empty());
}

fn info(error: bool) -> RunInfo {
    RunInfo { rows: 0..1, start: None, duration: None, has_error: error }
}

#[test]
fn runs_are_described_by_time_length_and_error() {
    let rows = [
        (Some(10.0), LogLevel::Info),
        (Some(11.5), LogLevel::Info),
        (None, LogLevel::Info),
        (Some(14.0), LogLevel::Error),
        (Some(20.0), LogLevel::Info),
        (Some(21.0), LogLevel::Warn),
    ];
    let infos = describe_runs(&[0..4, 4..6], |r| rows[r]);
    assert_eq!(infos[0].start, Some(10.0));
    assert_eq!(infos[0].duration, Some(4.0));
    assert_eq!(infos[0].lines(), 4);
    assert!(infos[0].has_error);
    assert!(!infos[1].has_error);
    assert_eq!(infos[1].duration, Some(1.0));
}

#[test]
fn the_default_pair_is_the_latest_ok_run_and_the_latest_run_with_an_error() {
    // #10, #11 without ERROR and #12 with one (indexes 0, 1, 2 here).
    let runs = [info(false), info(false), info(true)];
    let right = default_right(&runs);
    assert_eq!(right, Some(2));
    assert_eq!(default_left(&runs, right), Some(1));
}

#[test]
fn the_default_pair_without_any_error_is_the_last_two() {
    let runs = [info(false), info(false), info(false)];
    let right = default_right(&runs);
    assert_eq!(right, Some(2));
    assert_eq!(default_left(&runs, right), Some(1));
}

#[test]
fn the_default_pair_with_only_errors_or_one_run() {
    let runs = [info(true), info(true)];
    let right = default_right(&runs);
    assert_eq!(right, Some(1));
    assert_eq!(default_left(&runs, right), Some(0));
    let one = [info(true)];
    assert_eq!(default_left(&one, default_right(&one)), Some(0));
    assert_eq!(default_right(&[]), None);
    assert_eq!(default_left(&[], None), None);
}

#[test]
fn on_another_log_space_the_left_default_is_its_own_latest_ok_run() {
    let ok = [info(false), info(true), info(false)];
    assert_eq!(default_left(&ok, None), Some(2));
}

// ───────────────────────────── normalizing ─────────────────────────────

fn norm(s: &str) -> String {
    normalize(s).text
}

fn blank(s: &str) -> String {
    s.replace('#', &BLANK.to_string())
}

#[test]
fn numbers_with_a_unit_are_blanked_whole() {
    assert_eq!(norm("vnpay 200 in 214ms"), blank("vnpay # in #"));
    assert_eq!(norm("vnpay 200 in 2001ms"), norm("vnpay 200 in 214ms"));
    assert_eq!(norm("took 1.5s"), blank("took #"));
    assert_eq!(norm("cpu 40%"), blank("cpu #"));
    assert_eq!(norm("sent 10MB"), blank("sent #"));
    assert_eq!(norm("cart=52 qty=-3"), blank("cart=# qty=#"));
    assert_eq!(norm("worker-3 up"), blank("worker-# up"));
}

#[test]
fn dotted_numbers_are_one_value() {
    assert_eq!(norm("from 10.0.0.1 port 443"), blank("from # port #"));
    assert_eq!(norm("took 3. Done"), blank("took #. Done"));
}

#[test]
fn uuids_are_blanked() {
    assert_eq!(norm("order 3f2504e0-4f89-11d3-9a0c-0305e82c3301 paid"), blank("order # paid"));
    assert_eq!(norm("id=A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11."), blank("id=#."));
}

#[test]
fn hex_of_eight_characters_or_more_is_blanked() {
    assert_eq!(norm("commit 9fceb02d0ae598e9 ok"), blank("commit # ok"));
    assert_eq!(norm("ptr 0x7ffee4b1 end"), blank("ptr # end"));
    assert_eq!(norm("ptr 0x1f"), blank("ptr #"));
    assert_eq!(norm("hash a1b2c3d4"), blank("hash #"));
}

#[test]
fn dates_and_times_are_blanked() {
    assert_eq!(norm("at 10:42:07.112 done"), blank("at # done"));
    assert_eq!(norm("at 2026-12-13T10:42:07Z done"), blank("at # done"));
    assert_eq!(norm("at 2026-12-13 10:42:07,123+07:00 done"), blank("at # done"));
    assert_eq!(norm("on 2026-12-13 done"), blank("on # done"));
}

#[test]
fn words_that_merely_hold_digits_are_not_merged() {
    // Each would be one line if its digits were blanked.
    for word in ["md5", "sha256", "5xx", "4xx", "v2", "utf8", "h264", "item12", "3rd", "deadbeef"] {
        assert_eq!(norm(&format!("uses {word} here")), format!("uses {word} here"), "{word}");
    }
    assert_ne!(norm("5xx from upstream"), norm("4xx from upstream"));
    assert_ne!(norm("hash md5"), norm("hash sha256"));
    assert_eq!(norm("short abc1234 id"), "short abc1234 id", "seven hex characters are no hash");
}

#[test]
fn a_version_is_left_alone_inside_a_word_and_blanked_on_its_own() {
    assert_eq!(norm("agent v1.2.3 ready"), "agent v1.2.3 ready");
    assert_eq!(norm("agent 1.2.3 ready"), blank("agent # ready"));
}

#[test]
fn values_are_reported_by_their_place_in_the_message() {
    let n = normalize("cart=52 in 214ms");
    assert_eq!(n.values, vec![5..7, 11..16]);
    let m = "cart=52 in 214ms";
    assert_eq!(&m[n.values[0].clone()], "52");
    assert_eq!(&m[n.values[1].clone()], "214ms");
    // Multi-byte text before a value keeps the byte ranges right.
    let n = normalize("Đã trả 200 đồng");
    assert_eq!(&"Đã trả 200 đồng"[n.values[0].clone()], "200");
}

#[test]
fn only_the_values_that_differ_are_reported_for_a_pair() {
    let (l, r) = differing_values("vnpay 200 in 214ms", "vnpay 200 in 2001ms");
    let (a, b) = ("vnpay 200 in 214ms", "vnpay 200 in 2001ms");
    assert_eq!(l.iter().map(|x| &a[x.clone()]).collect::<Vec<_>>(), vec!["214ms"]);
    assert_eq!(r.iter().map(|x| &b[x.clone()]).collect::<Vec<_>>(), vec!["2001ms"]);
    let (l, r) = differing_values("same 1", "same 1");
    assert!(l.is_empty() && r.is_empty());
}

// ───────────────────────────── matching ─────────────────────────────

fn line(source: &str, level: LogLevel, message: &str, dt: f64) -> Line {
    Line { source: source.into(), level, message: message.into(), dt: Some(dt) }
}

fn side(messages: &[&str]) -> Side {
    Side {
        lines: messages.iter().enumerate().map(|(i, m)| line("", LogLevel::Info, m, i as f64)).collect(),
        truncated: false,
    }
}

fn kinds(c: &log_core::compare::Comparison) -> Vec<RowKind> {
    c.rows.iter().map(|r| r.kind).collect()
}

#[test]
fn equal_runs_have_no_difference() {
    let s = side(&["a", "b 1", "c"]);
    let t = side(&["a", "b 2", "c"]);
    let c = compare(&s, &t);
    assert_eq!(kinds(&c), vec![RowKind::Same; 3]);
    assert!(c.differences.is_empty());
    assert!(c.summary(&s, &t).is_none());
}

#[test]
fn the_same_line_with_other_numbers_sits_on_one_row() {
    let s = side(&["start", "vnpay 200 in 214ms", "done"]);
    let t = side(&["start", "vnpay 200 in 2001ms", "done"]);
    let c = compare(&s, &t);
    assert_eq!(c.rows.len(), 3);
    assert_eq!(c.rows[1].left, Some(1));
    assert_eq!(c.rows[1].right, Some(1));
    assert!(c.differences.is_empty(), "a value that differs is no difference");
}

#[test]
fn a_line_on_one_side_has_a_row_of_its_own() {
    let s = side(&["start", "done"]);
    let t = side(&["start", "lock wait 480ms on orders", "done"]);
    let c = compare(&s, &t);
    assert_eq!(kinds(&c), vec![RowKind::Same, RowKind::RightOnly, RowKind::Same]);
    assert_eq!(c.rows[1].left, None);
    assert_eq!(c.rows[1].right, Some(1));
    assert_eq!(c.differences, vec![1..2]);
}

#[test]
fn a_block_on_one_side_is_one_difference_and_blocks_apart_are_two() {
    let s = side(&["a", "x1", "x2", "b", "c", "y", "d"]);
    let t = side(&["a", "b", "c", "d", "z"]);
    let c = compare(&s, &t);
    assert_eq!(c.differences.len(), 3);
    // x1 x2 are one block; y is another; z is a third at the end.
    assert_eq!(c.differences[0].len(), 2);
    let sum = c.summary(&s, &t).unwrap();
    assert_eq!(sum.kind, RowKind::LeftOnly);
    assert_eq!(sum.message, "x1");
}

#[test]
fn rows_hold_left_only_lines_before_right_only_ones_of_the_same_gap() {
    let s = side(&["a", "old", "z"]);
    let t = side(&["a", "new", "z"]);
    let c = compare(&s, &t);
    assert_eq!(kinds(&c), vec![RowKind::Same, RowKind::LeftOnly, RowKind::RightOnly, RowKind::Same]);
    assert_eq!(c.differences, vec![1..3]);
}

#[test]
fn another_level_is_a_difference_and_still_a_pair() {
    let mut s = side(&["start", "pay 1", "done"]);
    let t = side(&["start", "pay 2", "done"]);
    s.lines[1].level = LogLevel::Error;
    let c = compare(&s, &t);
    assert_eq!(kinds(&c), vec![RowKind::Same, RowKind::Level, RowKind::Same]);
    let sum = c.summary(&s, &t).unwrap();
    assert_eq!(sum.levels, Some((LogLevel::Error, LogLevel::Info)));
    assert_eq!(sum.dt, Some(1.0));
}

#[test]
fn the_source_file_is_part_of_the_key() {
    let s = Side { lines: vec![line("api.log", LogLevel::Info, "ready", 0.0)], truncated: false };
    let t = Side { lines: vec![line("db.log", LogLevel::Info, "ready", 0.0)], truncated: false };
    let c = compare(&s, &t);
    assert_eq!(kinds(&c), vec![RowKind::LeftOnly, RowKind::RightOnly]);
    let u = Side { lines: vec![line("api.log", LogLevel::Info, "ready", 9.0)], truncated: false };
    assert_eq!(kinds(&compare(&s, &u)), vec![RowKind::Same]);
}

#[test]
fn the_time_never_takes_part_in_matching() {
    let mut s = side(&["a", "b", "c"]);
    let mut t = side(&["a", "b", "c"]);
    for (i, l) in t.lines.iter_mut().enumerate() {
        l.dt = Some(100.0 * (i + 1) as f64);
    }
    s.lines[0].dt = None;
    assert!(compare(&s, &t).differences.is_empty());
}

#[test]
fn the_summary_takes_its_time_from_the_side_that_has_the_line() {
    let s = side(&["a", "b"]);
    let mut t = side(&["a", "oops", "b"]);
    t.lines[1].dt = Some(7.5);
    let sum = compare(&s, &t).summary(&s, &t).unwrap();
    assert_eq!(sum.kind, RowKind::RightOnly);
    assert_eq!(sum.dt, Some(7.5));
}

#[test]
fn empty_sides_compare() {
    let e = Side::default();
    assert!(compare(&e, &e).rows.is_empty());
    let s = side(&["a", "b"]);
    let c = compare(&e, &s);
    assert_eq!(kinds(&c), vec![RowKind::RightOnly; 2]);
    assert_eq!(c.differences, vec![0..2]);
    let c = compare(&s, &e);
    assert_eq!(kinds(&c), vec![RowKind::LeftOnly; 2]);
}

#[test]
fn moving_between_differences_wraps() {
    let s = side(&["a", "x", "b", "y", "c"]);
    let t = side(&["a", "b", "c"]);
    let c = compare(&s, &t);
    assert_eq!(c.differences, vec![1..2, 3..4]);
    assert_eq!(c.next_difference(0), Some(0));
    assert_eq!(c.next_difference(1), Some(1));
    assert_eq!(c.next_difference(3), Some(0), "wraps past the last");
    assert_eq!(c.previous_difference(3), Some(0));
    assert_eq!(c.previous_difference(1), Some(1), "wraps before the first");
    assert_eq!(c.difference_of(1), Some(0));
    assert_eq!(c.difference_of(3), Some(1));
    assert_eq!(c.difference_of(2), None);
    assert_eq!(compare(&t, &t).next_difference(0), None);
}

#[test]
fn a_side_stops_taking_lines_at_the_limit() {
    let mut s = Side::default();
    for i in 0..MAX_LINES + 5 {
        s.push(line("", LogLevel::Info, &format!("l{i}"), 0.0));
    }
    assert_eq!(s.lines.len(), MAX_LINES);
    assert!(s.truncated);
    let mut exact = Side::default();
    for _ in 0..MAX_LINES {
        exact.push(line("", LogLevel::Info, "x", 0.0));
    }
    assert!(!exact.truncated, "exactly the limit is not cut");
}

#[test]
fn three_equal_rows_in_a_row_fold_into_one_line() {
    // 5 equal rows, a difference, 2 equal rows.
    let s = side(&["a", "b", "c", "d", "e", "x", "f", "g"]);
    let t = side(&["a", "b", "c", "d", "e", "f", "g"]);
    let c = compare(&s, &t);
    assert!(FOLD_FROM == 3);
    let folded = layout(&c, false, &Default::default());
    assert_eq!(folded, vec![Shown::Fold(0..5), Shown::Row(5), Shown::Row(6), Shown::Row(7)]);
    // Pressing the fold opens it (the set holds where it starts).
    let open = [0usize].into_iter().collect();
    let opened = layout(&c, false, &open);
    assert_eq!(opened.len(), 8);
    assert!(opened.iter().all(|s| matches!(s, Shown::Row(_))));
}

#[test]
fn only_differences_leaves_the_equal_rows_out_and_n_still_finds_them() {
    let s = side(&["a", "b", "c", "x", "d", "e", "f", "y", "g"]);
    let t = side(&["a", "b", "c", "d", "e", "f", "g"]);
    let c = compare(&s, &t);
    let only = layout(&c, true, &Default::default());
    assert_eq!(only, vec![Shown::Row(3), Shown::Row(7)]);
    assert_eq!(c.differences.len(), 2);
    assert_eq!(place_of(&only, 7), Some(1));
    assert_eq!(place_of(&only, 0), None);
}

#[test]
fn a_difference_is_never_inside_a_fold_and_a_fold_places_its_rows() {
    let s = side(&["a", "b", "c", "d"]);
    let t = side(&["a", "b", "c", "d", "z"]);
    let c = compare(&s, &t);
    let l = layout(&c, false, &Default::default());
    assert_eq!(l, vec![Shown::Fold(0..4), Shown::Row(4)]);
    assert_eq!(place_of(&l, 2), Some(0));
    assert_eq!(place_of(&l, c.differences[0].start), Some(1));
    for d in &c.differences {
        for r in d.clone() {
            assert!(l.iter().any(|s| *s == Shown::Row(r)));
        }
    }
}

#[test]
fn two_equal_rows_are_not_folded_and_equal_runs_have_no_lines_when_only_differences() {
    let s = side(&["a", "b", "x"]);
    let t = side(&["a", "b"]);
    let c = compare(&s, &t);
    assert_eq!(layout(&c, false, &Default::default()), vec![Shown::Row(0), Shown::Row(1), Shown::Row(2)]);
    let same = compare(&t, &t);
    assert!(layout(&same, true, &Default::default()).is_empty());
}

// ───────────────────────────── the diff is a longest common subsequence ─────────────────────────────

/// A small deterministic generator, so a failure repeats.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

fn word(n: u64) -> String {
    // Letters only: nothing for `normalize` to blank.
    let mut s = String::new();
    let mut n = n;
    loop {
        s.push((b'a' + (n % 26) as u8) as char);
        n /= 26;
        if n == 0 {
            return s;
        }
    }
}

fn lcs_len(a: &[String], b: &[String]) -> usize {
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 0..a.len() {
        for j in 0..b.len() {
            dp[i + 1][j + 1] = if a[i] == b[j] { dp[i][j] + 1 } else { dp[i][j + 1].max(dp[i + 1][j]) };
        }
    }
    dp[a.len()][b.len()]
}

fn from_words(w: &[String]) -> Side {
    Side { lines: w.iter().map(|m| line("", LogLevel::Info, m, 0.0)).collect(), truncated: false }
}

#[test]
fn the_rows_keep_each_sides_order_and_match_as_many_lines_as_possible() {
    let mut rng = Lcg(7);
    for round in 0..300 {
        let alphabet = 1 + rng.next(6);
        let (n, m) = (rng.next(40) as usize, rng.next(40) as usize);
        let a: Vec<String> = (0..n).map(|_| word(rng.next(alphabet))).collect();
        let b: Vec<String> = (0..m).map(|_| word(rng.next(alphabet))).collect();
        let (s, t) = (from_words(&a), from_words(&b));
        let c = compare(&s, &t);

        // Every line is in exactly one row, in its side's order.
        let lefts: Vec<usize> = c.rows.iter().filter_map(|r| r.left).collect();
        let rights: Vec<usize> = c.rows.iter().filter_map(|r| r.right).collect();
        assert_eq!(lefts, (0..n).collect::<Vec<_>>(), "round {round}");
        assert_eq!(rights, (0..m).collect::<Vec<_>>(), "round {round}");

        // Paired rows hold equal lines, and there are as many as the longest
        // common subsequence has.
        let pairs: Vec<_> = c.rows.iter().filter(|r| r.left.is_some() && r.right.is_some()).collect();
        for r in &pairs {
            assert_eq!(a[r.left.unwrap()], b[r.right.unwrap()], "round {round}");
        }
        assert_eq!(pairs.len(), lcs_len(&a, &b), "round {round}: {a:?} against {b:?}");
    }
}

#[test]
fn long_runs_that_share_most_lines_match_in_a_moment() {
    // 5,000 lines, each side with 100 of its own: far under the limit.
    let a: Vec<String> = (0..5000).map(|i| if i % 50 == 7 { format!("left{}", word(i)) } else { word(i) }).collect();
    let b: Vec<String> = (0..5000).map(|i| if i % 50 == 31 { format!("right{}", word(i)) } else { word(i) }).collect();
    let (s, t) = (from_words(&a), from_words(&b));
    let c = compare(&s, &t);
    let pairs = c.rows.iter().filter(|r| r.left.is_some() && r.right.is_some()).count();
    assert_eq!(pairs, 5000 - 200);
    assert_eq!(c.differences.len(), 200);
}

// ───────────────────────────── 2.4: time at the limit ─────────────────────────────

/// 10,000 × 10,000 lines: what the limit costs. Printed with
/// `--nocapture`; the test only checks it stays under a generous bound.
#[test]
fn ten_thousand_by_ten_thousand_lines_compare_in_a_moment() {
    let n = MAX_LINES;
    let mut rng = Lcg(42);
    let timed = |label: &str, a: &[String], b: &[String]| {
        let (s, t) = (from_words(a), from_words(b));
        let start = std::time::Instant::now();
        let c = compare(&s, &t);
        let took = start.elapsed();
        eprintln!("{label}: {} rows, {} differences, {took:?}", c.rows.len(), c.differences.len());
        took
    };

    // Equal: nothing to find.
    let same: Vec<String> = (0..n).map(|i| format!("line {} of the run", word(i as u64))).collect();
    let t_same = timed("equal", &same, &same);

    // The usual case: a run with a few extra and missing lines (about 2%).
    let mut edited = same.clone();
    for _ in 0..100 {
        let at = rng.next(edited.len() as u64) as usize;
        edited.remove(at);
        let at = rng.next(edited.len() as u64) as usize;
        edited.insert(at, format!("extra {}", rng.next(1_000_000)));
    }
    let t_few = timed("2% edited", &same, &edited);

    // Half of the lines are different (every second line is new).
    let half: Vec<String> = same.iter().enumerate().map(|(i, l)| if i % 2 == 0 { format!("other {}", word(i as u64)) } else { l.clone() }).collect();
    let t_half = timed("half different", &same, &half);

    // The worst case: nothing in common.
    let none: Vec<String> = (0..n).map(|i| format!("nothing alike {}", word(i as u64 + 7_000_000))).collect();
    let t_none = timed("nothing in common", &same, &none);

    // Bounds generous enough for a debug build on a slow machine.
    assert!(t_same.as_secs() < 5);
    assert!(t_few.as_secs() < 5);
    assert!(t_half.as_secs() < 60, "half different took {t_half:?}");
    assert!(t_none.as_secs() < 60, "nothing in common took {t_none:?}");
}
