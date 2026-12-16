//! Arrival Time (openspec change `this-computer`, decisions 4 to 6): a Local
//! Live File that has no timestamp gives each line the time the app read it.
//!
//! A source says when it read each batch (`SourceEvent::Append`'s
//! `arrival_ms`). The mode is decided once per Generation, at its first
//! batch: when no line of it has a time by the file's Log Format, the whole
//! Generation takes Arrival Time (a later line that does have a time keeps
//! the batch's); otherwise the lines read as they always did (a Continuation
//! Line goes with its Parent Line). The times are kept as segments
//! `(first line, line count, ms)`, outside the Line Index, so a Line Index
//! built again (a Log Format changed, lines dropped) takes them from here;
//! the text of a line is never changed.
//!
//! Times are on the clock the lines' own times are on: local wall time as
//! milliseconds, read as UTC (`local_clock_ms`), so they sort among them.

use crate::log_format::CompiledFormat;
use std::sync::Mutex;

/// Now, on the clock a line's own time is on: the local wall time, as the
/// parser reads a time written in a line (naive, taken as UTC), in ms.
pub fn local_clock_ms() -> i64 {
    chrono::Local::now().naive_local().and_utc().timestamp_millis()
}

/// An Arrival Time as the TIMESTAMP cell shows it (`10:00:02.123`), from µs
/// on that clock. Its width in characters is [`ARRIVAL_TEXT_CHARS`].
pub fn arrival_text(us: i64) -> String {
    match chrono::DateTime::from_timestamp_micros(us) {
        Some(at) => at.naive_utc().format("%H:%M:%S%.3f").to_string(),
        None => String::new(),
    }
}

/// The characters of [`arrival_text`].
pub const ARRIVAL_TEXT_CHARS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Segment {
    /// The first line, 0-based among the lines held.
    first: usize,
    count: usize,
    ms: i64,
}

impl Segment {
    fn end(&self) -> usize {
        self.first + self.count
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// No batch of the Generation yet.
    Undecided,
    Arrival,
    /// The lines have times of their own.
    Own,
}

#[derive(Debug)]
struct Inner {
    segments: Vec<Segment>,
    mode: Mode,
}

/// The Arrival Times of one Live file's lines, shared by the file (which adds
/// batches) and the options its Line Index is built with (which read them).
#[derive(Debug)]
pub struct ArrivalTable {
    inner: Mutex<Inner>,
}

impl Default for ArrivalTable {
    fn default() -> Self {
        Self::new()
    }
}

impl ArrivalTable {
    pub fn new() -> Self {
        Self { inner: Mutex::new(Inner { segments: Vec::new(), mode: Mode::Undecided }) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A new Generation begins (a Break that starts one): its mode is
    /// decided again at its first batch.
    pub fn new_generation(&self) {
        self.lock().mode = Mode::Undecided;
    }

    /// Whether the Generation now being read takes Arrival Time.
    pub fn is_arrival(&self) -> bool {
        self.lock().mode == Mode::Arrival
    }

    /// A batch of `lines` read at `ms`, to be the lines from `first` on.
    /// Decides the mode at the first batch of a Generation: Arrival Time
    /// when none of its lines has a time by `format` (Auto-detect when
    /// `None`). Returns whether the batch has Arrival Times. A batch with no
    /// `ms` (a source that says none) changes nothing.
    pub fn batch(&self, first: usize, lines: &[String], ms: Option<i64>, format: Option<&CompiledFormat>) -> bool {
        let Some(ms) = ms else { return false };
        if lines.is_empty() {
            return false;
        }
        let undecided = self.lock().mode == Mode::Undecided;
        let decided = undecided.then(|| {
            let any_time = lines.iter().any(|l| crate::parser::text::parse_line_with(0, l, format).has_time);
            if any_time { Mode::Own } else { Mode::Arrival }
        });
        let mut inner = self.lock();
        if let Some(mode) = decided {
            if inner.mode == Mode::Undecided {
                inner.mode = mode;
            }
        }
        if inner.mode != Mode::Arrival {
            return false;
        }
        let segments = &mut inner.segments;
        // Times never go back, so rows of a file stay in the order of its lines.
        let ms = segments.last().map_or(ms, |s| s.ms.max(ms));
        if let Some(last) = segments.last_mut() {
            if last.ms == ms && last.end() == first {
                last.count += lines.len();
                return true;
            }
        }
        segments.push(Segment { first, count: lines.len(), ms });
        true
    }

    /// The lines moved: `by` lines were put above them (`by > 0`) or that
    /// many of the oldest let go (`by < 0`); `held` lines are held now, and
    /// the times of any beyond them go.
    pub fn reframe(&self, by: isize, held: usize) {
        let mut inner = self.lock();
        if by > 0 {
            for s in &mut inner.segments {
                s.first += by as usize;
            }
        } else if by < 0 {
            let k = by.unsigned_abs();
            inner.segments.retain_mut(|s| {
                if s.end() <= k {
                    return false;
                }
                if s.first < k {
                    s.count -= k - s.first;
                    s.first = 0;
                } else {
                    s.first -= k;
                }
                true
            });
        }
        inner.segments.retain_mut(|s| {
            if s.first >= held {
                return false;
            }
            s.count = s.count.min(held - s.first);
            true
        });
    }

    /// Line `line`'s Arrival Time in ms (`None`: it has none).
    pub fn time_ms(&self, line: usize) -> Option<i64> {
        let inner = self.lock();
        let at = inner.segments.partition_point(|s| s.end() <= line);
        inner.segments.get(at).filter(|s| s.first <= line).map(|s| s.ms)
    }

    /// A reader of the times of the lines from `from` on, in order; `None`
    /// when the table has no time at or after it (the usual file: no cost).
    pub(crate) fn cursor(&self, from: usize) -> Option<ArrivalCursor> {
        let inner = self.lock();
        let start = inner.segments.partition_point(|s| s.end() <= from);
        let rest = inner.segments.get(start..).filter(|r| !r.is_empty())?;
        Some(ArrivalCursor { segments: rest.to_vec(), at: 0 })
    }
}

/// The Arrival Times of a run of lines, asked for in order.
pub(crate) struct ArrivalCursor {
    segments: Vec<Segment>,
    at: usize,
}

impl ArrivalCursor {
    /// Line `line`'s Arrival Time in µs, when it has one. Lines are asked
    /// for from the first on, never going back.
    pub(crate) fn at(&mut self, line: usize) -> Option<i64> {
        while self.segments.get(self.at).is_some_and(|s| s.end() <= line) {
            self.at += 1;
        }
        self.segments.get(self.at).filter(|s| s.first <= line).map(|s| s.ms.saturating_mul(1000))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(n: usize, text: &str) -> Vec<String> {
        (0..n).map(|i| format!("{text} {i}")).collect()
    }

    #[test]
    fn a_generation_without_times_takes_arrival_time_for_every_batch() {
        let t = ArrivalTable::new();
        assert!(t.batch(0, &lines(3, "Launching"), Some(1_000), None));
        // A later batch with a time of its own in it keeps Arrival Time.
        let mut next = lines(2, "hot reload");
        next.push("2026-12-08 10:00:01 INFO later".to_string());
        assert!(t.batch(3, &next, Some(2_500), None));
        assert!(t.is_arrival());
        assert_eq!((0..6).map(|n| t.time_ms(n)).collect::<Vec<_>>(), [Some(1_000); 3].into_iter().chain([Some(2_500); 3]).collect::<Vec<_>>());
        assert_eq!(t.time_ms(6), None);
    }

    #[test]
    fn a_generation_with_a_time_keeps_the_old_rules() {
        let t = ArrivalTable::new();
        let mut batch = lines(1, "  at stack");
        batch.insert(0, "2026-12-08 10:00:01 INFO line".to_string());
        assert!(!t.batch(0, &batch, Some(1_000), None));
        assert!(!t.is_arrival());
        assert!(!t.batch(2, &lines(2, "more"), Some(2_000), None));
        assert_eq!(t.time_ms(0), None);
        assert!(t.cursor(0).is_none());
    }

    #[test]
    fn a_new_generation_decides_again_and_times_never_go_back() {
        let t = ArrivalTable::new();
        assert!(t.batch(0, &lines(2, "a"), Some(5_000), None));
        t.new_generation();
        assert!(t.batch(2, &lines(2, "b"), Some(4_000), None));
        // The clock went back: the time stays where it was.
        assert_eq!(t.time_ms(2), Some(5_000));
        t.new_generation();
        assert!(!t.batch(4, &["2026-12-08 10:00:01 INFO line".to_string()], Some(9_000), None));
        assert_eq!(t.time_ms(4), None);
    }

    #[test]
    fn a_batch_without_a_time_changes_nothing() {
        let t = ArrivalTable::new();
        assert!(!t.batch(0, &lines(2, "a"), None, None));
        assert!(!t.is_arrival());
    }

    #[test]
    fn lines_dropped_or_added_above_move_the_times() {
        let t = ArrivalTable::new();
        t.batch(0, &lines(4, "a"), Some(1_000), None);
        t.batch(4, &lines(4, "b"), Some(2_000), None);
        // The oldest 6 go: 2 lines of the second batch stay.
        t.reframe(-6, 2);
        assert_eq!((t.time_ms(0), t.time_ms(1), t.time_ms(2)), (Some(2_000), Some(2_000), None));
        // 3 older lines are put above.
        t.reframe(3, 5);
        assert_eq!((t.time_ms(2), t.time_ms(3), t.time_ms(4)), (None, Some(2_000), Some(2_000)));
        // Nothing held: no time stays.
        t.reframe(0, 0);
        assert!(t.cursor(0).is_none());
    }

    #[test]
    fn a_cursor_reads_in_order_from_a_line() {
        let t = ArrivalTable::new();
        t.batch(0, &lines(2, "a"), Some(1_000), None);
        t.batch(2, &lines(2, "b"), Some(2_000), None);
        let mut c = t.cursor(1).unwrap();
        assert_eq!((c.at(1), c.at(2), c.at(3), c.at(4)), (Some(1_000_000), Some(2_000_000), Some(2_000_000), None));
    }

    #[test]
    fn the_text_is_the_time_of_day_with_milliseconds() {
        assert_eq!(arrival_text(36_002_123_000), "10:00:02.123");
        assert_eq!(arrival_text(0).len(), ARRIVAL_TEXT_CHARS);
    }
}
