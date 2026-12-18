//! Reading the time written in a log line (`read_timestamp`), on the file's
//! own clock. The common layouts (ISO-like, nginx/Apache, logcat, syslog)
//! are read byte by byte with no heap allocation; anything they are not sure
//! of (a long fraction, a Unicode digit or space, an odd zone) is left to
//! chrono, which reads it as before. Both ways give the same value.

use chrono::{DateTime, NaiveDate, NaiveDateTime};
use regex::Regex;
use std::sync::LazyLock;

/// Year assumed for formats that carry no year (logcat, syslog).
pub(crate) const PLACEHOLDER_YEAR: i32 = 1972;

const MONTHS: [&[u8; 3]; 12] = [b"Jan", b"Feb", b"Mar", b"Apr", b"May", b"Jun", b"Jul", b"Aug", b"Sep", b"Oct", b"Nov", b"Dec"];

fn clock_seconds(ndt: NaiveDateTime) -> f64 {
    let utc = ndt.and_utc();
    utc.timestamp() as f64 + f64::from(utc.timestamp_subsec_micros()) / 1_000_000.0
}

/// The value of the ASCII digits `b[r]`; `None` when one is not a digit.
fn digits(b: &[u8], r: std::ops::Range<usize>) -> Option<u32> {
    let mut v = 0u32;
    for &c in b.get(r)? {
        if !c.is_ascii_digit() {
            return None;
        }
        v = v * 10 + u32::from(c - b'0');
    }
    Some(v)
}

fn civil(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, nanos: u32) -> Option<f64> {
    Some(clock_seconds(NaiveDate::from_ymd_opt(y, mo, d)?.and_hms_nano_opt(h, mi, s, nanos)?))
}

/// `HH:MM:SS` at `at`.
fn clock(b: &[u8], at: usize) -> Option<(u32, u32, u32)> {
    if b.get(at + 2) != Some(&b':') || b.get(at + 5) != Some(&b':') {
        return None;
    }
    Some((digits(b, at..at + 2)?, digits(b, at + 3..at + 5)?, digits(b, at + 6..at + 8)?))
}

/// A fraction of a second at `at` (after `.`, or `,` when `comma`): where it
/// ends and its nanoseconds. No fraction is `(at, 0)`.
fn fraction(b: &[u8], at: usize, comma: bool) -> Option<(usize, u32)> {
    match b.get(at) {
        Some(b'.') => {}
        Some(b',') if comma => {}
        _ => return Some((at, 0)),
    }
    let start = at + 1;
    let mut end = start;
    while end < b.len() && b[end].is_ascii_digit() {
        end += 1;
    }
    let n = end - start;
    if n == 0 || n > 9 {
        return None;
    }
    Some((end, digits(b, start..end)? * 10u32.pow((9 - n) as u32)))
}

/// Spaces (one at least) from `at`: where they end.
fn spaces(b: &[u8], at: usize) -> Option<usize> {
    let mut end = at;
    while end < b.len() && b[end] == b' ' {
        end += 1;
    }
    (end > at).then_some(end)
}

/// Whether `rest`, what follows a time, is nothing or a zone that is
/// dropped: `Z` or `±HH[:]MM`, after spaces or tabs or none.
fn zone_or_nothing(rest: &[u8]) -> bool {
    let start = rest.iter().position(|c| !matches!(c, b' ' | b'\t')).unwrap_or(rest.len());
    let zone = &rest[start..];
    match zone {
        [] => start == 0,
        [b'Z'] => true,
        [b'+' | b'-', h @ ..] => match h {
            [a, b, b':', c, d] | [a, b, c, d] => [a, b, c, d].iter().all(|c| c.is_ascii_digit()),
            _ => false,
        },
        _ => false,
    }
}

/// An ISO-like date and time at the start of `b` (`2026-09-05 12:34:56`,
/// `T` between them, `/` in the date, a fraction after `.` or `,`): where it
/// ends and its value.
pub(crate) fn iso_at_start(b: &[u8]) -> Option<(usize, f64)> {
    if b.len() < 19 {
        return None;
    }
    let sep = b[4];
    if !(sep == b'-' || sep == b'/') || b[7] != sep || !(b[10] == b' ' || b[10] == b'T') {
        return None;
    }
    let (y, mo, d) = (digits(b, 0..4)?, digits(b, 5..7)?, digits(b, 8..10)?);
    let (h, mi, s) = clock(b, 11)?;
    let (end, nanos) = fraction(b, 19, true)?;
    Some((end, civil(y as i32, mo, d, h, mi, s, nanos)?))
}

/// `10/Oct/2026:13:55:36` (nginx / Apache), then a dropped zone or nothing.
fn access(b: &[u8]) -> Option<f64> {
    if b.len() < 20 || b[2] != b'/' || b[6] != b'/' || b[11] != b':' || !zone_or_nothing(&b[20..]) {
        return None;
    }
    let mo = MONTHS.iter().position(|m| &b[3..6] == *m)? as u32 + 1;
    let (h, mi, s) = clock(b, 12)?;
    civil(digits(b, 7..11)? as i32, mo, digits(b, 0..2)?, h, mi, s, 0)
}

/// `09-05 12:34:56.789` (logcat, no year), allocation-free; `None` when not
/// sure.
fn logcat_fast(b: &[u8]) -> Option<f64> {
    if b.get(2) != Some(&b'-') {
        return None;
    }
    let at = spaces(b, 5)?;
    let (h, mi, s) = clock(b, at)?;
    let (end, nanos) = fraction(b, at + 8, false)?;
    if end != b.len() {
        return None;
    }
    civil(PLACEHOLDER_YEAR, digits(b, 0..2)?, digits(b, 3..5)?, h, mi, s, nanos)
}

/// `Sep  5 12:34:56` (syslog, no year), allocation-free; `None` when not
/// sure.
fn syslog_fast(b: &[u8]) -> Option<f64> {
    let mo = MONTHS.iter().position(|m| b.get(..3) == Some(&m[..]))? as u32 + 1;
    let at = spaces(b, 3)?;
    let day_start = at;
    let day_end = at + b[at..].iter().take_while(|c| c.is_ascii_digit()).count();
    if !(1..=2).contains(&(day_end - day_start)) {
        return None;
    }
    let at = spaces(b, day_end)?;
    let (h, mi, s) = clock(b, at)?;
    if at + 8 != b.len() {
        return None;
    }
    civil(PLACEHOLDER_YEAR, mo, digits(b, day_start..day_end)?, h, mi, s, 0)
}

/// A logcat time (`09-05 12:34:56.789`), in the placeholder year.
pub(crate) fn read_logcat(t: &str) -> Option<f64> {
    logcat_fast(t.as_bytes()).or_else(|| {
        NaiveDateTime::parse_from_str(&format!("{PLACEHOLDER_YEAR}-{t}"), "%Y-%m-%d %H:%M:%S%.f").ok().map(clock_seconds)
    })
}

/// A syslog time (`Sep  5 12:34:56`), in the placeholder year.
pub(crate) fn read_syslog(t: &str) -> Option<f64> {
    syslog_fast(t.as_bytes()).or_else(|| {
        NaiveDateTime::parse_from_str(&format!("{PLACEHOLDER_YEAR} {t}"), "%Y %b %e %H:%M:%S").ok().map(clock_seconds)
    })
}

/// The common layouts, allocation-free; `None` when not sure.
fn read_fast(t: &str) -> Option<f64> {
    let b = t.as_bytes();
    if let Some((end, seconds)) = iso_at_start(b) {
        return zone_or_nothing(&b[end..]).then_some(seconds);
    }
    access(b).or_else(|| logcat_fast(b)).or_else(|| syslog_fast(b))
}

/// Read a time as written in a log line, on the file's own clock: a zone
/// suffix is dropped, never converted, so files compare as written. Knows
/// every layout the parser reads: ISO-like (`2026-09-05 12:34:56.789`, `T`,
/// `/`, `,` before the fraction, a zone), nginx/Apache
/// (`10/Oct/2026:13:55:36 +0000`), logcat and syslog (in the year
/// `PLACEHOLDER_YEAR`). Seconds since 1970 with microseconds; allocates
/// nothing for those layouts as usually written.
pub fn read_timestamp(text: &str) -> Option<f64> {
    let t = text.trim();
    read_fast(t).or_else(|| read_epoch(t)).or_else(|| read_timestamp_chrono(t))
}

/// Seconds since 1970 written with a fraction, as `logcat -v epoch` writes
/// them (`1766000167.701`): 9 or 10 digits, a dot, 1 to 9 digits. Without
/// a fraction a number is a count, not a time. It is taken as it stands (UTC),
/// not as a clock reading like the dated layouts.
fn read_epoch(t: &str) -> Option<f64> {
    let (secs, frac) = t.split_once('.')?;
    let digits = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
    if !(9..=10).contains(&secs.len()) || !(1..=9).contains(&frac.len()) || !digits(secs) || !digits(frac) {
        return None;
    }
    t.parse::<f64>().ok()
}

static RE_TZ_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:Z|[+-]\d{2}:?\d{2})$").unwrap());

/// `read_timestamp` by chrono alone: every layout, with allocations.
fn read_timestamp_chrono(text: &str) -> Option<f64> {
    let t = text.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(t) {
        return Some(clock_seconds(dt.naive_local()));
    }
    let bare = RE_TZ_SUFFIX.replace(t, "");
    // Python's logging writes the fraction after a comma.
    let bare = bare.trim_end().replace(',', ".");
    let bare = bare.as_str();
    for fmt in [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y/%m/%d %H:%M:%S%.f",
        "%Y/%m/%dT%H:%M:%S%.f",
        // nginx / Apache: 10/Oct/2026:13:55:36
        "%d/%b/%Y:%H:%M:%S",
    ] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(bare, fmt) {
            return Some(clock_seconds(ndt));
        }
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(&format!("{PLACEHOLDER_YEAR}-{t}"), "%Y-%m-%d %H:%M:%S%.f") {
        return Some(clock_seconds(ndt));
    }
    if let Ok(ndt) = NaiveDateTime::parse_from_str(&format!("{PLACEHOLDER_YEAR} {t}"), "%Y %b %e %H:%M:%S") {
        return Some(clock_seconds(ndt));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every layout read without chrono reads as chrono reads it; what the
    /// fast reader is not sure of is left to chrono.
    #[test]
    fn the_fast_reader_agrees_with_chrono() {
        let mut texts: Vec<String> = Vec::new();
        for d in ["2026-09-05", "2026/09/05", "1972-02-29", "2026-02-30", "2026-13-01", "0000-01-01", "1960-01-01"] {
            for sep in [" ", "T", "  ", "t"] {
                for t in ["00:00:00", "23:59:59", "12:34:56", "24:00:00", "23:59:60", "1:2:3"] {
                    for frac in ["", ".1", ",5", ".123456", ".1234567", ".123456789", ".1234567891", "."] {
                        for zone in ["", "Z", "z", "+05:30", "-0800", " +0000", " Z", "+5", "\t-01:00", "+25:00", " UTC"] {
                            texts.push(format!("{d}{sep}{t}{frac}{zone}"));
                        }
                    }
                }
            }
        }
        for t in [
            "05/Sep/2026:10:00:01 +0000", "05/Sep/2026:10:00:01", "5/Sep/2026:10:00:01", "05/sep/2026:10:00:01",
            "31/Feb/2026:10:00:01", "05/Sep/2026:10:00:01 Z", "05/Sep/2026:10:00:01+00:00", "09-05 12:34:56.789",
            "09-05  12:34:56", "02-29 00:00:00.1", "02-30 00:00:00.1", "9-5 12:34:56.7", "09-05 12:34:56.1234567890",
            "Sep  5 12:34:56", "Sep 05 12:34:56", "Sep 5 12:34:56", "sep 5 12:34:56", "Feb 29 00:00:00",
            "Feb 30 00:00:00", "Sep  5 12:34:56.5", "Sep 123 12:34:56", " 2026-09-05 12:34:56 ",
            "２０２６-09-05 12:34:56", "2026-09-05\u{a0}12:34:56", "", "not a time",
        ] {
            texts.push(t.to_string());
        }
        let mut fast = 0;
        for t in &texts {
            let want = read_timestamp_chrono(t);
            assert_eq!(read_timestamp(t).map(f64::to_bits), want.map(f64::to_bits), "{t:?}");
            if let Some(got) = read_fast(t.trim()) {
                fast += 1;
                assert_eq!(Some(got.to_bits()), want.map(f64::to_bits), "{t:?} read fast");
            }
        }
        assert!(fast > 1000, "the usual layouts are read fast ({fast} of {})", texts.len());
        for t in ["2026-09-05 12:34:56.789", "2026-09-05T12:34:56Z", "2026-09-05 12:34:56,789 +02:00", "20/Oct/2026:10:00:01 +0000", "09-05 12:34:56.789", "Sep  5 12:34:56"] {
            assert!(read_fast(t).is_some(), "{t:?} is read fast");
        }
        assert_eq!(read_logcat("09-05  12:34:56.5"), read_timestamp_chrono("09-05  12:34:56.5"));
        // `logcat -v epoch`: seconds since 1970 with a fraction; a bare count or a short number is no time.
        assert_eq!(read_timestamp("1766000167.701"), Some(1766000167.701));
        assert_eq!(read_timestamp(" 1766000167.701234567 "), Some(1766000167.701234567));
        for not in ["1766000167", "91234.701", "17660001670.701", "1766000167.", "1766000167.7012345678", "1766000167.7a", "a766000167.701"] {
            assert_eq!(read_timestamp(not), None, "{not}");
        }
        assert_eq!(read_syslog("Sep 15 01:02:03"), read_timestamp_chrono("Sep 15 01:02:03"));
    }
}
