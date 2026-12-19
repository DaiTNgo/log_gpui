//! Compare: two Runs of a log set side by side like git diff (spec
//! `log-compare`, ADR-0036). Pure code, no UI and no files:
//!
//! 1. [`split_runs`] cuts rows into Runs at the lines a Start Keyword matches.
//! 2. [`normalize`] blanks the values of a message (UUIDs, hex of eight
//!    characters or more, numbers with their unit, times).
//! 3. [`compare`] matches two sides in order by a Myers diff on
//!    (Source File, normalized message) and finds the differences.

use crate::model::LogLevel;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

/// The most lines a side holds (after Filter). More are cut.
pub const MAX_LINES: usize = 10_000;

/// What stands for a value in a normalized message.
pub const BLANK: char = '\u{2205}';

// ───────────────────────────── Runs ─────────────────────────────

/// The Runs of `len` rows: every row `starts` says is a Start Keyword match
/// begins one, which ends just before the next such row or at the last row.
/// Rows before the first match are in no Run. Returned as row ranges.
pub fn split_runs(len: usize, mut starts: impl FnMut(usize) -> bool) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for row in 0..len {
        if starts(row) {
            if let Some(last) = runs.last_mut() {
                last.end = row;
            }
            runs.push(row..len);
        }
    }
    runs
}

/// The Runs that start at the rows `starts` (ascending) among `len` rows:
/// [`split_runs`] for a caller that has found the matching rows already.
pub fn runs_from_starts(starts: &[usize], len: usize) -> Vec<Range<usize>> {
    starts.iter().enumerate().map(|(i, &s)| s..starts.get(i + 1).copied().unwrap_or(len)).collect()
}

/// What the picker lists about a Run.
#[derive(Debug, Clone, PartialEq)]
pub struct RunInfo {
    pub rows: Range<usize>,
    /// The time of the start line, when it has one.
    pub start: Option<f64>,
    /// Seconds from the start line to the last line with a time.
    pub duration: Option<f64>,
    pub has_error: bool,
}

impl RunInfo {
    pub fn lines(&self) -> usize {
        self.rows.len()
    }
}

/// The picker's list: for each Run its start time, duration and whether any
/// of its lines is an ERROR (or FATAL). `row(r)` is the time of row `r`
/// when it has one, and its level.
pub fn describe_runs(runs: &[Range<usize>], row: impl Fn(usize) -> (Option<f64>, LogLevel)) -> Vec<RunInfo> {
    runs.iter()
        .map(|rows| {
            let start = row(rows.start).0;
            let mut last = start;
            let mut has_error = false;
            for r in rows.clone() {
                let (t, level) = row(r);
                if t.is_some() {
                    last = t;
                }
                has_error |= matches!(level, LogLevel::Error | LogLevel::Fatal);
            }
            let duration = match (start, last) {
                (Some(a), Some(b)) => Some((b - a).max(0.0)),
                _ => None,
            };
            RunInfo { rows: rows.clone(), start, duration, has_error }
        })
        .collect()
}

/// The Run the right side starts on: the latest with an ERROR, else the last.
pub fn default_right(runs: &[RunInfo]) -> Option<usize> {
    runs.iter().rposition(|r| r.has_error).or(runs.len().checked_sub(1))
}

/// The Run the left side starts on: the latest without an ERROR other than
/// `avoid` (the right side's Run, when both sides read the same Log Space),
/// else the one before `avoid`, else `avoid` itself.
pub fn default_left(runs: &[RunInfo], avoid: Option<usize>) -> Option<usize> {
    let ok = runs.iter().enumerate().rev().find(|(i, r)| !r.has_error && Some(*i) != avoid);
    if let Some((i, _)) = ok {
        return Some(i);
    }
    match avoid {
        Some(a) => Some(a.saturating_sub(1)),
        None => runs.len().checked_sub(1),
    }
}

// ───────────────────────────── normalizing ─────────────────────────────

/// A message with its values blanked, and where they were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Normalized {
    /// The message with every value replaced by [`BLANK`].
    pub text: String,
    /// The byte range in the original message of each value, in order: the
    /// n-th is the n-th [`BLANK`] of `text`.
    pub values: Vec<Range<usize>>,
}

/// Words after a number that make it a measure (`214ms`, `10 MB` is not one:
/// the unit must touch the number). Any other word glued to a number
/// (`5xx`, `3rd`) leaves the whole word as it is.
const UNITS: &[&str] = &[
    "ms", "us", "\u{b5}s", "ns", "s", "sec", "secs", "m", "min", "mins", "h", "hr", "hrs", "b", "kb", "mb", "gb", "tb", "kib",
    "mib", "gib", "tib", "k", "bytes", "byte", "hz", "khz", "mhz", "ghz", "fps", "rps", "qps", "ops",
];

fn is_word(c: char) -> bool {
    c.is_alphanumeric()
}

fn digits(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    i
}

/// `n` digits exactly at `i`: the end, or `None`.
fn exactly(b: &[u8], i: usize, n: usize) -> Option<usize> {
    let end = i + n;
    (end <= b.len() && b[i..end].iter().all(u8::is_ascii_digit)).then_some(end)
}

fn hex_run(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_hexdigit() {
        i += 1;
    }
    i
}

/// `hh:mm:ss` with an optional fraction and zone, at `i`: the end.
fn clock_at(b: &[u8], i: usize) -> Option<usize> {
    let h = digits(b, i);
    if !(1..=2).contains(&(h - i)) || b.get(h) != Some(&b':') {
        return None;
    }
    let m = exactly(b, h + 1, 2)?;
    if b.get(m) != Some(&b':') {
        return None;
    }
    let mut end = exactly(b, m + 1, 2)?;
    if matches!(b.get(end), Some(b'.' | b',')) {
        let f = digits(b, end + 1);
        if f > end + 1 {
            end = f;
        }
    }
    Some(end)
}

/// A zone (`Z`, `+07:00`, `-0500`, `+07`) at `i`: the end, or `i`.
fn zone_at(b: &[u8], i: usize) -> usize {
    match b.get(i) {
        Some(b'Z') => i + 1,
        Some(b'+' | b'-') => {
            let Some(h) = exactly(b, i + 1, 2) else { return i };
            let m = if b.get(h) == Some(&b':') { exactly(b, h + 1, 2) } else { exactly(b, h, 2) };
            m.unwrap_or(h)
        }
        _ => i,
    }
}

/// `yyyy-mm-dd`, then `T` or a space and a clock (with a zone) when there
/// is one, at `i`: the end.
fn date_time_at(b: &[u8], i: usize) -> Option<usize> {
    let y = exactly(b, i, 4)?;
    if b.get(y) != Some(&b'-') {
        return None;
    }
    let mo = exactly(b, y + 1, 2)?;
    if b.get(mo) != Some(&b'-') {
        return None;
    }
    let d = exactly(b, mo + 1, 2)?;
    if matches!(b.get(d), Some(b'T' | b' '))
        && let Some(end) = clock_at(b, d + 1)
    {
        return Some(zone_at(b, end));
    }
    Some(d)
}

/// A UUID at `i`: the end.
fn uuid_at(b: &[u8], i: usize) -> Option<usize> {
    let mut at = i;
    for (k, n) in [8usize, 4, 4, 4, 12].into_iter().enumerate() {
        if k > 0 {
            if b.get(at) != Some(&b'-') {
                return None;
            }
            at += 1;
        }
        let end = at + n;
        if end > b.len() || !b[at..end].iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        at = end;
    }
    Some(at)
}

/// A number with an optional fraction (`1.5`, `10.0.0.1`) and a unit or `%`
/// touching it, at `i` (at a digit): the end, or `None` when a word that is
/// not a unit is glued to it.
fn number_at(b: &[u8], i: usize, text: &str) -> Option<usize> {
    let mut end = digits(b, i);
    while b.get(end) == Some(&b'.') && b.get(end + 1).is_some_and(u8::is_ascii_digit) {
        end = digits(b, end + 1);
    }
    if b.get(end) == Some(&b'%') {
        return Some(end + 1);
    }
    // The letters right after: none, or a unit.
    let rest = &text[end..];
    let letters: usize = rest.chars().take_while(|c| is_word(*c)).map(char::len_utf8).sum();
    if letters == 0 {
        return Some(end);
    }
    let word = rest[..letters].to_lowercase();
    UNITS.contains(&word.as_str()).then_some(end + letters)
}

/// Whether `b[i..end]` is hex of eight characters or more with a digit in it.
fn is_hex_word(b: &[u8], i: usize, end: usize) -> bool {
    end - i >= 8 && b[i..end].iter().all(u8::is_ascii_hexdigit) && b[i..end].iter().any(u8::is_ascii_digit)
}

/// The end of the run of ASCII letters and digits that starts at `i`.
fn alnum_run(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_alphanumeric() {
        i += 1;
    }
    i
}

/// Blank the values of `message`: UUIDs, hex of eight characters or more
/// (and `0x…`), numbers with their unit (`214ms`, `1.5s`, `40%`, `10.0.0.1`),
/// dates and times. A word that merely holds digits (`md5`, `5xx`, `v2`) is
/// left as it is, so two different lines are not made one.
pub fn normalize(message: &str) -> Normalized {
    let b = message.as_bytes();
    let mut text = String::with_capacity(message.len());
    let mut values = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = message[i..].chars().next().unwrap_or('\0');
        let mut before = message[..i].chars().rev();
        let (prev, prev2) = (before.next(), before.next());
        // A value starts only where a word could: not inside one, and not
        // after the dot of `v1.2.3`.
        let boundary = match prev {
            None => true,
            Some(p) if is_word(p) => false,
            Some('.') => !prev2.is_some_and(is_word),
            Some(_) => true,
        };
        let mut end = None;
        if boundary {
            let run = alnum_run(b, i);
            if c == '-' && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
                // A sign belongs to the number it touches.
                end = number_at(b, i + 1, message);
            } else if c.is_ascii_digit() {
                let hex = is_hex_word(b, i, run).then_some(run);
                let ox = (b[i..run].starts_with(b"0x") && run > i + 2 && hex_run(b, i + 2) == run).then_some(run);
                end = date_time_at(b, i)
                    .or_else(|| clock_at(b, i))
                    .or_else(|| uuid_at(b, i))
                    .or_else(|| [number_at(b, i, message), hex, ox].into_iter().flatten().max());
            } else if c.is_ascii_hexdigit() {
                end = uuid_at(b, i).or_else(|| is_hex_word(b, i, run).then_some(run));
            }
        }
        let next = match end {
            Some(end) => {
                text.push(BLANK);
                values.push(i..end);
                end
            }
            None => {
                // Not a value. A word that cannot be one is taken whole, so
                // the digits inside it are not looked at.
                let next = if boundary && c.is_alphanumeric() {
                    i + message[i..].chars().take_while(|ch| is_word(*ch)).map(char::len_utf8).sum::<usize>()
                } else {
                    i + c.len_utf8()
                };
                text.push_str(&message[i..next]);
                next
            }
        };
        i = next;
    }
    Normalized { text, values }
}

// ───────────────────────────── the two sides ─────────────────────────────

/// A line of a side.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The name of the Source File, or empty where it carries nothing (a
    /// Log Space of one file).
    pub source: String,
    pub level: LogLevel,
    pub message: String,
    /// Seconds after the start line of its Run, when the line has a time.
    pub dt: Option<f64>,
}

/// The lines of one side, at most [`MAX_LINES`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Side {
    pub lines: Vec<Line>,
    /// The Run had more lines than [`MAX_LINES`].
    pub truncated: bool,
}

impl Side {
    /// Add a line; past [`MAX_LINES`] it is dropped and `truncated` is set.
    /// Returns whether the side still takes lines.
    pub fn push(&mut self, line: Line) -> bool {
        if self.lines.len() >= MAX_LINES {
            self.truncated = true;
            return false;
        }
        self.lines.push(line);
        true
    }
}

/// How a row of the comparison reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// The same line on both sides (its values may differ).
    Same,
    /// The same line with another LEVEL: a difference.
    Level,
    LeftOnly,
    RightOnly,
}

impl RowKind {
    pub fn is_difference(self) -> bool {
        self != RowKind::Same
    }
}

/// A row: the line of each side, none for a side that lacks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub left: Option<usize>,
    pub right: Option<usize>,
    pub kind: RowKind,
}

/// The two sides matched.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Comparison {
    pub rows: Vec<Row>,
    /// The differences, each a range of `rows`: the maximal stretches of
    /// rows that are not [`RowKind::Same`].
    pub differences: Vec<Range<usize>>,
}

/// The first difference, to say where the runs part.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// Seconds after the start of the Run of the side that has the line.
    pub dt: Option<f64>,
    pub kind: RowKind,
    /// The message of the line.
    pub message: String,
    /// For [`RowKind::Level`]: the left and right levels.
    pub levels: Option<(LogLevel, LogLevel)>,
}

impl Comparison {
    /// What the top line says about the first difference; `None` when the
    /// runs are the same.
    pub fn summary(&self, left: &Side, right: &Side) -> Option<Summary> {
        let first = self.differences.first()?;
        let row = self.rows[first.start];
        let (line, levels) = match (row.left, row.right) {
            (Some(l), Some(r)) => (&left.lines[l], Some((left.lines[l].level, right.lines[r].level))),
            (Some(l), None) => (&left.lines[l], None),
            (None, Some(r)) => (&right.lines[r], None),
            (None, None) => return None,
        };
        Some(Summary { dt: line.dt, kind: row.kind, message: line.message.clone(), levels })
    }

    /// The index in `differences` of the first difference that starts at or
    /// after row `row`, going on from `row`, wrapping (`None` when there is
    /// none at all).
    pub fn next_difference(&self, row: usize) -> Option<usize> {
        if self.differences.is_empty() {
            return None;
        }
        Some(self.differences.iter().position(|d| d.start > row).unwrap_or(0))
    }

    /// The last difference that starts before `row`, wrapping.
    pub fn previous_difference(&self, row: usize) -> Option<usize> {
        if self.differences.is_empty() {
            return None;
        }
        Some(self.differences.iter().rposition(|d| d.start < row).unwrap_or(self.differences.len() - 1))
    }

    /// The index in `differences` of the one holding `row`.
    pub fn difference_of(&self, row: usize) -> Option<usize> {
        let i = self.differences.partition_point(|d| d.end <= row);
        self.differences.get(i).filter(|d| d.start <= row).map(|_| i)
    }
}

/// Which byte ranges of the two messages of a pair hold values that differ
/// (`cart=52` against `cart=31`): the n-th value of one is the n-th of the
/// other, since the messages normalize alike.
pub fn differing_values(left: &str, right: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let (l, r) = (normalize(left), normalize(right));
    let mut out = (Vec::new(), Vec::new());
    for (a, b) in l.values.iter().zip(r.values.iter()) {
        if left[a.clone()] != right[b.clone()] {
            out.0.push(a.clone());
            out.1.push(b.clone());
        }
    }
    out
}

/// From this many equal rows in a row, the view folds them into one.
pub const FOLD_FROM: usize = 3;

/// What the view lists: a row of the comparison, or equal rows folded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    Row(usize),
    /// Equal rows (a range of `Comparison::rows`) folded into one line.
    Fold(Range<usize>),
}

/// The lines of the view: every row, with each stretch of [`FOLD_FROM`] equal
/// rows or more folded (unless `open` holds the row it starts at), or with
/// the equal rows left out when `only_differences`.
pub fn layout(c: &Comparison, only_differences: bool, open: &BTreeSet<usize>) -> Vec<Shown> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.rows.len() {
        if c.rows[i].kind.is_difference() {
            out.push(Shown::Row(i));
            i += 1;
            continue;
        }
        let end = c.rows[i..].iter().position(|r| r.kind.is_difference()).map_or(c.rows.len(), |n| i + n);
        if !only_differences {
            if end - i >= FOLD_FROM && !open.contains(&i) {
                out.push(Shown::Fold(i..end));
            } else {
                out.extend((i..end).map(Shown::Row));
            }
        }
        i = end;
    }
    out
}

/// The place in `layout` of row `row` of the comparison.
pub fn place_of(layout: &[Shown], row: usize) -> Option<usize> {
    layout.iter().position(|s| match s {
        Shown::Row(r) => *r == row,
        Shown::Fold(range) => range.contains(&row),
    })
}

/// Match the two sides in order, like git diff, on (Source File, message
/// with its values blanked); a pair of lines that match but have another
/// LEVEL is a difference.
pub fn compare(left: &Side, right: &Side) -> Comparison {
    let mut ids = HashMap::new();
    let a = keys(&mut ids, left);
    let b = keys(&mut ids, right);

    let (gone_a, gone_b) = unmatched(&a, &b);

    let mut rows = Vec::with_capacity(a.len().max(b.len()));
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && gone_a[i] {
            rows.push(Row { left: Some(i), right: None, kind: RowKind::LeftOnly });
            i += 1;
        } else if j < b.len() && gone_b[j] {
            rows.push(Row { left: None, right: Some(j), kind: RowKind::RightOnly });
            j += 1;
        } else {
            let kind = if left.lines[i].level == right.lines[j].level { RowKind::Same } else { RowKind::Level };
            rows.push(Row { left: Some(i), right: Some(j), kind });
            i += 1;
            j += 1;
        }
    }

    let mut differences = Vec::new();
    let mut start = None;
    for (n, row) in rows.iter().enumerate() {
        match (row.kind.is_difference(), start) {
            (true, None) => start = Some(n),
            (false, Some(s)) => {
                differences.push(s..n);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        differences.push(s..rows.len());
    }
    Comparison { rows, differences }
}

/// The key of each line of `side`: the same number for lines with the same
/// Source File and the same normalized message, whichever side they are on.
fn keys<'a>(ids: &mut HashMap<(&'a str, String), u32>, side: &'a Side) -> Vec<u32> {
    side.lines
        .iter()
        .map(|l| {
            let next = ids.len() as u32;
            *ids.entry((l.source.as_str(), normalize(&l.message).text)).or_insert(next)
        })
        .collect()
}

// ───────────────────────────── Myers diff ─────────────────────────────

/// Which items of `a` and of `b` are in no match, from the longest common
/// subsequence of the two. The others, taken in order, pair up.
fn unmatched(a: &[u32], b: &[u32]) -> (Vec<bool>, Vec<bool>) {
    let mut gone_a = vec![false; a.len()];
    let mut gone_b = vec![false; b.len()];
    let work = a.len() + b.len() + 4;
    let mut m = Myers { a, b, gone_a: &mut gone_a, gone_b: &mut gone_b, vf: vec![0; work + 2], vb: vec![0; work + 2], off: (work / 2 + 1) as isize };
    m.solve(0..a.len(), 0..b.len());
    (gone_a, gone_b)
}

struct Myers<'a> {
    a: &'a [u32],
    b: &'a [u32],
    gone_a: &'a mut [bool],
    gone_b: &'a mut [bool],
    vf: Vec<isize>,
    vb: Vec<isize>,
    off: isize,
}

impl Myers<'_> {
    /// Linear-space Myers (1986, section 4b): trim what the ranges share at
    /// both ends, find the middle snake and solve each half.
    fn solve(&mut self, mut ra: Range<usize>, mut rb: Range<usize>) {
        while ra.start < ra.end && rb.start < rb.end && self.a[ra.start] == self.b[rb.start] {
            ra.start += 1;
            rb.start += 1;
        }
        while ra.start < ra.end && rb.start < rb.end && self.a[ra.end - 1] == self.b[rb.end - 1] {
            ra.end -= 1;
            rb.end -= 1;
        }
        if ra.is_empty() {
            self.gone_b[rb].fill(true);
            return;
        }
        if rb.is_empty() {
            self.gone_a[ra].fill(true);
            return;
        }
        let (xs, ys, xe, ye) = self.middle_snake(&ra, &rb);
        self.solve(ra.start..ra.start + xs, rb.start..rb.start + ys);
        self.solve(ra.start + xe..ra.end, rb.start + ye..rb.end);
    }

    /// The middle snake of `a[ra]` against `b[rb]`, as (x, y) of its start
    /// and of its end, relative to the starts of the ranges.
    fn middle_snake(&mut self, ra: &Range<usize>, rb: &Range<usize>) -> (usize, usize, usize, usize) {
        let a = &self.a[ra.clone()];
        let b = &self.b[rb.clone()];
        let (n, m) = (a.len() as isize, b.len() as isize);
        let delta = n - m;
        let odd = delta & 1 != 0;
        let max = (n + m + 1) / 2;
        let off = self.off;
        let (vf, vb) = (&mut self.vf, &mut self.vb);
        vf[(off + 1) as usize] = 0;
        vb[(off + 1) as usize] = 0;
        for d in 0..=max {
            let mut k = -d;
            while k <= d {
                let at = (off + k) as usize;
                let mut x = if k == -d || (k != d && vf[at - 1] < vf[at + 1]) { vf[at + 1] } else { vf[at - 1] + 1 };
                let mut y = x - k;
                let (x0, y0) = (x, y);
                while x < n && y < m && a[x as usize] == b[y as usize] {
                    x += 1;
                    y += 1;
                }
                vf[at] = x;
                if odd {
                    let kb = delta - k;
                    if (-(d - 1)..=d - 1).contains(&kb) && x + vb[(off + kb) as usize] >= n {
                        return (x0 as usize, y0 as usize, x as usize, y as usize);
                    }
                }
                k += 2;
            }
            let mut k = -d;
            while k <= d {
                let at = (off + k) as usize;
                let mut x = if k == -d || (k != d && vb[at - 1] < vb[at + 1]) { vb[at + 1] } else { vb[at - 1] + 1 };
                let mut y = x - k;
                let (x0, y0) = (x, y);
                while x < n && y < m && a[(n - 1 - x) as usize] == b[(m - 1 - y) as usize] {
                    x += 1;
                    y += 1;
                }
                vb[at] = x;
                if !odd {
                    let kf = delta - k;
                    if (-d..=d).contains(&kf) && x + vf[(off + kf) as usize] >= n {
                        // The backward snake, in forward coordinates.
                        return ((n - x) as usize, (m - y) as usize, (n - x0) as usize, (m - y0) as usize);
                    }
                }
                k += 2;
            }
        }
        // Unreachable for non-empty ranges; split in the middle so the
        // caller still makes progress.
        (a.len() / 2, b.len() / 2, a.len() / 2, b.len() / 2)
    }
}
