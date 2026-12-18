//! Resume By Time: running an unedited Command Preset again from the time of
//! the last line already received, and dropping the lines at that boundary
//! that were already received.
//!
//! The time is the one the Server wrote in the output (with its own offset):
//! never the local clock, never converted to another Server's time (L8).

use crate::model::Stream;
use crate::remote::command::{PresetFields, Start};
use std::collections::{HashMap, VecDeque};

/// The boundary keeps at most this many lines; more and resuming is given up.
const MAX_BOUNDARY_LINES: usize = 10_000;
/// Lines older than the mark dropped, without a newer line yet, before the
/// Server's clock is taken to have gone back.
const CLOCK_BACK_LINES: usize = 1_000;

/// A time read from the first token of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Timestamp {
    /// Nanoseconds since the epoch.
    nanos: i128,
    /// The token exactly as the Server wrote it.
    text: String,
    /// Seconds into the day in the Server's own offset.
    seconds_of_day: u32,
}

impl Timestamp {
    fn epoch_seconds(&self) -> i128 {
        self.nanos.div_euclid(1_000_000_000)
    }
}

/// How precisely the since flag of a tool takes a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Precision {
    Second,
    Nano,
}

fn precision(preset: &PresetFields) -> Precision {
    match preset {
        PresetFields::Journal { .. } => Precision::Second,
        PresetFields::Docker { .. } | PresetFields::Kube { .. } => Precision::Nano,
        // logcat writes milliseconds and takes `-T <seconds>.<millis>`.
        PresetFields::Logcat { .. } => Precision::Nano,
    }
}

/// The time at the start of a line of this preset's output, if it has one:
/// `2026-10-19T10:02:03.123456+0700` (journalctl `short-iso-precise`) or
/// `2026-10-19T03:02:03.123456789Z` (Docker and kubectl `--timestamps`).
pub(crate) fn parse_timestamp(preset: &PresetFields, line: &str) -> Option<Timestamp> {
    if let PresetFields::Logcat { .. } = preset {
        return parse_logcat(line);
    }
    let token = line.split_whitespace().next()?;
    parse_rfc3339(token)
}

/// `2026-12-17 08:36:07.701 +0700  1251  1918 I Tag: …` (`logcat -v
/// threadtime -v year -v zone`): the first three tokens. The header of a
/// `-v long` record (`[ 2026-12-17 08:36:07.701 +0700 …`) has them after its
/// bracket. A line with no date (layouts brief, tag, process, thread, raw;
/// `-v monotonic`) has no time to read: `None`.
fn parse_logcat(line: &str) -> Option<Timestamp> {
    use chrono::{DateTime, Timelike};
    let line = line.trim_start();
    let line = line.strip_prefix('[').unwrap_or(line);
    let mut parts = line.split_whitespace();
    let (date, time, zone) = (parts.next()?, parts.next()?, parts.next()?);
    let text = format!("{date} {time} {zone}");
    let dt = DateTime::parse_from_str(&text, "%Y-%m-%d %H:%M:%S%.f %z").ok()?;
    let nanosecond = i128::from(dt.nanosecond());
    Some(Timestamp {
        nanos: i128::from(dt.timestamp()) * 1_000_000_000 + nanosecond,
        text,
        seconds_of_day: dt.num_seconds_from_midnight(),
    })
}

fn parse_rfc3339(token: &str) -> Option<Timestamp> {
    use chrono::{DateTime, Timelike};
    // The offset is required: without it the time is not the Server's.
    // `+07:00` and `Z` are RFC 3339; journalctl writes `+0700`.
    let dt = DateTime::parse_from_rfc3339(token)
        .or_else(|_| DateTime::parse_from_str(token, "%Y-%m-%dT%H:%M:%S%.f%z"))
        .ok()?;
    // A leap second (`:60`) comes back as second 59 with a nanosecond past 1e9.
    let nanosecond = i128::from(dt.nanosecond());
    Some(Timestamp {
        nanos: i128::from(dt.timestamp()) * 1_000_000_000 + nanosecond,
        text: token.to_string(),
        seconds_of_day: dt.num_seconds_from_midnight() + (nanosecond / 1_000_000_000) as u32,
    })
}

/// One line kept for the boundary.
#[derive(Debug, Clone)]
struct Kept {
    /// The time of the line, or of the line before it for a continuation.
    key: i128,
    text: String,
}

/// What a resumed Run does with a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Keep,
    /// Already received.
    Drop,
    /// Kept, and the Server's clock seems to have gone back: lines may repeat.
    KeepClockWentBack,
}

/// What the filter of a resumed Run knows.
#[derive(Debug, Clone)]
struct Filtering {
    /// Lines already received, per stream, still to be matched: each text
    /// with how many times it is still expected. A line is looked up in O(1),
    /// so a boundary of many lines is not compared line by line.
    boundary: [HashMap<String, usize>; 2],
    floor: i128,
    last: i128,
    /// Lines dropped for being older than `floor`.
    older_dropped: usize,
}

/// The time of the last timestamped line received and the lines at that
/// boundary, kept while a Remote Command from an unedited Command Preset
/// runs.
#[derive(Debug, Clone)]
pub(crate) struct ResumePoint {
    preset: PresetFields,
    last: Option<Timestamp>,
    /// Lines received from the second (or nanosecond) of `last` on, per stream.
    kept: [VecDeque<Kept>; 2],
    /// The key a line without a time gets (the time of the line before it).
    carry: [i128; 2],
    overflowed: bool,
    filtering: Option<Filtering>,
}

fn slot(stream: Stream) -> usize {
    match stream {
        Stream::Stdout => 0,
        Stream::Stderr => 1,
    }
}

impl ResumePoint {
    pub(crate) fn new(preset: PresetFields) -> Self {
        Self {
            preset,
            last: None,
            kept: [VecDeque::new(), VecDeque::new()],
            carry: [i128::MIN; 2],
            overflowed: false,
            filtering: None,
        }
    }

    fn floor_of(&self, ts: &Timestamp) -> i128 {
        match precision(&self.preset) {
            Precision::Second => ts.epoch_seconds() * 1_000_000_000,
            Precision::Nano => ts.nanos,
        }
    }

    /// A line that was kept and shown.
    pub(crate) fn record(&mut self, stream: Stream, line: &str) {
        if self.overflowed {
            return;
        }
        let i = slot(stream);
        let key = match parse_timestamp(&self.preset, line) {
            Some(ts) => {
                self.carry[i] = ts.nanos;
                let key = ts.nanos;
                self.last = Some(ts);
                key
            }
            None => self.carry[i],
        };
        self.kept[i].push_back(Kept { key, text: line.to_string() });
        if let Some(floor) = self.last.as_ref().map(|last| self.floor_of(last)) {
            for queue in &mut self.kept {
                while queue.front().is_some_and(|k| k.key < floor) {
                    queue.pop_front();
                }
            }
        }
        if self.kept.iter().map(VecDeque::len).sum::<usize>() > MAX_BOUNDARY_LINES {
            self.overflowed = true;
            self.kept = [VecDeque::new(), VecDeque::new()];
        }
    }

    /// Whether the command can be run again from the last line: it has had a
    /// line with a time and the boundary did not overflow.
    fn can_resume(&self) -> bool {
        self.last.is_some() && !self.overflowed
    }

    /// The time of the last line, as shown in a Break (`HH:MM:SS` seconds).
    pub(crate) fn last_seconds_of_day(&self) -> Option<u32> {
        self.last.as_ref().map(|t| t.seconds_of_day)
    }

    /// The command to run again from the last line.
    pub(crate) fn command(&self) -> Option<String> {
        if !self.can_resume() {
            return None;
        }
        let last = self.last.as_ref()?;
        let since = match (&self.preset, precision(&self.preset)) {
            (PresetFields::Logcat { .. }, _) => {
                format!("{}.{:03}", last.epoch_seconds(), last.nanos.rem_euclid(1_000_000_000) / 1_000_000)
            }
            (_, Precision::Second) => format!("@{}", last.epoch_seconds()),
            (_, Precision::Nano) => last.text.clone(),
        };
        Some(self.preset.render(&Start::Since(since)))
    }

    /// Start filtering the lines of the Run about to begin; call just before
    /// running `command()`.
    pub(crate) fn begin_resume(&mut self) {
        let Some(last) = self.last.clone() else { return };
        let floor = self.floor_of(&last);
        let boundary = [0, 1].map(|i| {
            let mut expected: HashMap<String, usize> = HashMap::with_capacity(self.kept[i].len());
            for k in &self.kept[i] {
                *expected.entry(k.text.clone()).or_default() += 1;
            }
            expected
        });
        self.filtering = Some(Filtering { boundary, floor, last: last.nanos, older_dropped: 0 });
    }

    /// What to do with a line of a resumed Run. Lines that are kept must also
    /// be given to `record`.
    pub(crate) fn filter(&mut self, stream: Stream, line: &str) -> Verdict {
        let Some(state) = self.filtering.as_mut() else { return Verdict::Keep };
        let ts = parse_timestamp(&self.preset, line);
        // A line newer than the mark ends the comparison.
        if let Some(ts) = &ts {
            if ts.nanos > state.last {
                self.filtering = None;
                return Verdict::Keep;
            }
            if ts.nanos < state.floor {
                state.older_dropped += 1;
                if state.older_dropped > CLOCK_BACK_LINES {
                    self.filtering = None;
                    return Verdict::KeepClockWentBack;
                }
                return Verdict::Drop;
            }
        }
        let boundary = &mut state.boundary[slot(stream)];
        match boundary.get_mut(line) {
            Some(left) => {
                *left -= 1;
                if *left == 0 {
                    boundary.remove(line);
                }
                Verdict::Drop
            }
            None => {
                self.filtering = None;
                Verdict::Keep
            }
        }
    }

    /// The Run ended: no more comparing for the next one unless asked.
    pub(crate) fn end_filtering(&mut self) {
        self.filtering = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_z_and_journalctl_offsets_with_nanoseconds() {
        let z = parse_rfc3339("2026-10-19T03:02:03.123456789Z").unwrap();
        assert_eq!(z.text, "2026-10-19T03:02:03.123456789Z");
        assert_eq!(z.seconds_of_day, 3 * 3600 + 2 * 60 + 3);
        assert_eq!(z.nanos.rem_euclid(1_000_000_000), 123_456_789);
        // The same instant written by journalctl at +0700, and with a colon.
        let journal = parse_rfc3339("2026-10-19T10:02:03.123456789+0700").unwrap();
        assert_eq!(journal.nanos, z.nanos);
        assert_eq!(journal.seconds_of_day, 10 * 3600 + 2 * 60 + 3, "seconds of day in the Server's own offset");
        assert_eq!(journal.text, "2026-10-19T10:02:03.123456789+0700");
        assert_eq!(parse_rfc3339("2026-10-19T10:02:03.123456789+07:00").unwrap().nanos, z.nanos);
        // Microseconds only, as journalctl writes them.
        let micros = parse_rfc3339("2026-10-19T10:02:03.123456+0700").unwrap();
        assert_eq!(micros.nanos, z.nanos - 789);
        assert_eq!(parse_rfc3339("2000-03-01T00:00:00Z").unwrap().nanos, 951_868_800 * 1_000_000_000);
    }

    #[test]
    fn refuses_impossible_dates_and_times_without_an_offset() {
        for token in [
            "2026-02-31T10:00:00Z",
            "2025-02-29T10:00:00+0700",
            "2026-13-01T10:00:00Z",
            "2026-10-19T24:00:00Z",
            "2026-10-19T10:02:03",
            "2026-10-19T10:02:03.123",
            "2026-10-19 10:02:03",
            "not-a-time",
        ] {
            assert_eq!(parse_rfc3339(token), None, "{token}");
        }
        assert!(parse_rfc3339("2024-02-29T10:00:00Z").is_some(), "a leap day");
    }

    fn journal() -> PresetFields {
        PresetFields::Journal { unit: "app".into(), lines: 100 }
    }

    /// Lines of one second, as journalctl writes them.
    fn second_of_lines(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("2026-10-19T10:02:03.{:06}+0700 host app[1]: line {i}", i % 1_000_000)).collect()
    }

    #[test]
    fn a_large_boundary_is_dropped_whole_in_any_order() {
        const N: usize = 9_000;
        let lines = second_of_lines(N);
        let mut rp = ResumePoint::new(journal());
        for l in &lines {
            rp.record(Stream::Stdout, l);
        }
        assert!(rp.command().is_some(), "{N} lines fit the boundary");
        // The tool resends the whole second: every line was received.
        rp.begin_resume();
        for l in lines.iter().rev() {
            assert_eq!(rp.filter(Stream::Stdout, l), Verdict::Drop, "{l}");
        }
        let newer = "2026-10-19T10:02:04.000000+0700 host app[1]: new";
        assert_eq!(rp.filter(Stream::Stdout, newer), Verdict::Keep);
        // Filtering is over: a line already seen is kept now.
        assert_eq!(rp.filter(Stream::Stdout, &lines[0]), Verdict::Keep);
    }

    #[test]
    fn a_repeated_line_is_dropped_as_often_as_it_was_received() {
        let same = "2026-10-19T10:02:03.000001+0700 host app[1]: same";
        let mut rp = ResumePoint::new(journal());
        rp.record(Stream::Stdout, same);
        rp.record(Stream::Stdout, same);
        rp.begin_resume();
        assert_eq!(rp.filter(Stream::Stdout, same), Verdict::Drop);
        assert_eq!(rp.filter(Stream::Stdout, same), Verdict::Drop);
        // A third copy is new output.
        assert_eq!(rp.filter(Stream::Stdout, same), Verdict::Keep);
    }

    fn logcat_preset() -> PresetFields {
        PresetFields::Logcat { buffers: "main,system,crash".into(), lines: 100, advanced: Default::default() }
    }

    #[test]
    fn logcat_lines_resume_from_the_last_time() {
        let sample = include_str!("../parser/testdata/logcat_year_zone.txt");
        let lines: Vec<&str> = sample.lines().collect();
        let mut rp = ResumePoint::new(logcat_preset());
        // `--------- beginning of main` has no time: it is not a mark.
        assert!(parse_timestamp(&rp.preset, lines[0]).is_none());
        for l in &lines {
            rp.record(Stream::Stdout, l);
        }
        let last = lines.iter().rev().find_map(|l| parse_logcat(l)).unwrap();
        let cmd = rp.command().unwrap();
        let since = format!("{}.{:03}", last.epoch_seconds(), last.nanos.rem_euclid(1_000_000_000) / 1_000_000);
        assert_eq!(cmd, format!("logcat -v threadtime -v year -v zone -v uid -b main,system,crash -T {since}"));
        // logcat sends the lines of that millisecond again: they are dropped,
        // a newer one is kept.
        rp.begin_resume();
        let same: Vec<&&str> = lines.iter().filter(|l| parse_logcat(l).is_some_and(|t| t.nanos == last.nanos)).collect();
        assert!(!same.is_empty());
        for l in same {
            assert_eq!(rp.filter(Stream::Stdout, l), Verdict::Drop, "{l}");
        }
        assert_eq!(rp.filter(Stream::Stdout, "2099-01-01 00:00:00.000 +0700  1  1 I X: new"), Verdict::Keep);
    }

    #[test]
    fn logcat_time_with_its_zone() {
        let t = parse_logcat("2026-12-17 08:36:07.701 +0700  1251  1918 I TrustedTime: x").unwrap();
        let utc = parse_rfc3339("2026-12-17T01:36:07.701Z").unwrap();
        assert_eq!(t.nanos, utc.nanos);
        assert_eq!(t.seconds_of_day, 8 * 3600 + 36 * 60 + 7);
        assert!(parse_logcat("12-17 08:36:07.701  1251  1918 I X: no year").is_none());
    }

    #[test]
    fn logcat_time_does_not_depend_on_the_uid_column() {
        // The source cuts the `-v uid` column out before a line is stored, so
        // resuming sees the `-v threadtime` shape; the time is the first three
        // tokens in both.
        let stored = parse_logcat("2026-12-18 00:01:06.205 +0700  5019  5019 I tag: x").unwrap();
        let raw = parse_logcat("2026-12-18 00:01:06.205 +0700 10145  5019  5019 I tag: x").unwrap();
        assert_eq!(stored, raw);
    }

    #[test]
    fn logcat_time_in_every_layout_that_has_a_date() {
        let threadtime = parse_logcat("2026-12-18 00:01:06.205 +0700  5019  5019 I tag: x").unwrap();
        // `-v time`: the same three tokens, then the level and tag.
        assert_eq!(parse_logcat("2026-12-18 00:01:06.205 +0700 I/tag( 5019): x").unwrap(), threadtime);
        // `-v long`: after the bracket of the header.
        assert_eq!(parse_logcat("[ 2026-12-18 00:01:06.205 +0700  5019: 5019 I/tag      ]").unwrap(), threadtime);
        // `-v usec` and `-v nsec` write finer fractions of the same second.
        let micro = parse_logcat("2026-12-18 00:01:06.205123 +0700 I/tag( 5019): x").unwrap();
        assert_eq!(micro.nanos - threadtime.nanos, 123_000);
        let nano = parse_logcat("2026-12-18 00:01:06.205123456 +0700 I/tag( 5019): x").unwrap();
        assert_eq!(nano.nanos - threadtime.nanos, 123_456);
    }

    #[test]
    fn logcat_lines_with_no_date_give_no_time() {
        // brief, tag, process, thread, raw and `-v monotonic` (seconds since boot).
        for line in [
            "I/tag( 5019): x",
            "I/tag     : x",
            "I( 5019) x  (tag)",
            "I( 5019: 5019) x",
            "plain message",
            "  1234.567  5019  5019 I tag: x",
            "[  1234.567  5019: 5019 I/tag      ]",
            "--------- beginning of main",
        ] {
            assert!(parse_logcat(line).is_none(), "{line}");
        }
    }

    #[test]
    fn the_boundary_is_per_stream() {
        let line = "2026-10-19T10:02:03.000001+0700 host app[1]: x";
        let mut rp = ResumePoint::new(journal());
        rp.record(Stream::Stderr, line);
        rp.begin_resume();
        assert_eq!(rp.filter(Stream::Stdout, line), Verdict::Keep, "received on the other stream");
    }
}
