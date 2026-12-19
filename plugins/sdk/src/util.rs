//! Reading the values logs write: ids, times, durations, `k=v` pairs, severities.
//! Every function gives `None` for text it does not read, never a guess.

use std::borrow::Cow;

use crate::TraceId;

// ---------- ids ----------

fn hex_u64(s: &str) -> Option<u64> {
    (s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u64::from_str_radix(s, 16).ok())
        .flatten()
}

/// A trace id of 32 hex digits, or 16 (a 64-bit id, as `(0, n)`). Not all zeros.
pub fn hex_trace_id(s: &str) -> Option<TraceId> {
    let id = match s.len() {
        32 => (hex_u64(&s[..16])?, hex_u64(&s[16..])?),
        16 => (0, hex_u64(s)?),
        _ => return None,
    };
    (id != (0, 0)).then_some(id)
}

/// A span id of 16 hex digits. Not zero.
pub fn hex_span_id(s: &str) -> Option<u64> {
    hex_u64(s).filter(|&n| n != 0)
}

/// A trace id written as a UUID (`8-4-4-4-12` hex digits).
pub fn uuid_trace_id(s: &str) -> Option<TraceId> {
    let b = s.as_bytes();
    if b.len() != 36 || [8, 13, 18, 23].iter().any(|&i| b[i] != b'-') {
        return None;
    }
    let hex: String = s.chars().filter(|&c| c != '-').collect();
    hex_trace_id(&hex)
}

/// A trace id as a decimal number (Datadog's `dd.trace_id`): up to 128 bits.
pub fn dec_trace_id(s: &str) -> Option<TraceId> {
    if s.is_empty() || s.len() > 39 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u128 = s.parse().ok()?;
    (n != 0).then_some(((n >> 64) as u64, n as u64))
}

/// A span id as a decimal number (`dd.span_id`).
pub fn dec_span_id(s: &str) -> Option<u64> {
    if s.is_empty() || s.len() > 20 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|&n| n != 0)
}

/// Standard base64 (with or without `=` padding) of exactly `N` bytes.
fn base64<const N: usize>(s: &str) -> Option<[u8; N]> {
    let s = s.trim_end_matches('=');
    let mut out = [0u8; N];
    let (mut acc, mut bits, mut at) = (0u32, 0u32, 0usize);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            *out.get_mut(at)? = (acc >> bits) as u8;
            at += 1;
        }
    }
    (at == N).then_some(out)
}

/// A trace id in base64 (16 bytes; OTLP's protobuf JSON mapping).
pub fn base64_trace_id(s: &str) -> Option<TraceId> {
    let b: [u8; 16] = base64(s)?;
    let id = (
        u64::from_be_bytes(b[..8].try_into().ok()?),
        u64::from_be_bytes(b[8..].try_into().ok()?),
    );
    (id != (0, 0)).then_some(id)
}

/// A span id in base64 (8 bytes).
pub fn base64_span_id(s: &str) -> Option<u64> {
    Some(u64::from_be_bytes(base64(s)?)).filter(|&n| n != 0)
}

/// A trace id in any of the ways above: hex, UUID, decimal, base64 (in that order).
pub fn any_trace_id(s: &str) -> Option<TraceId> {
    hex_trace_id(s)
        .or_else(|| uuid_trace_id(s))
        .or_else(|| dec_trace_id(s))
        .or_else(|| base64_trace_id(s))
}

/// A span id in any of the ways above: hex, decimal, base64.
pub fn any_span_id(s: &str) -> Option<u64> {
    hex_span_id(s)
        .or_else(|| dec_span_id(s))
        .or_else(|| base64_span_id(s))
}

// ---------- times ----------

/// The unit of an epoch number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpochUnit {
    Seconds,
    Millis,
    Micros,
    Nanos,
}

/// Nanoseconds since 1970 of `n` in `unit`; fractions kept to the nanosecond.
pub fn epoch_ns(n: f64, unit: EpochUnit) -> Option<u64> {
    let per = match unit {
        EpochUnit::Seconds => 1e9,
        EpochUnit::Millis => 1e6,
        EpochUnit::Micros => 1e3,
        EpochUnit::Nanos => 1.0,
    };
    let ns = n * per;
    (ns.is_finite() && ns >= 0.0 && ns < u64::MAX as f64).then_some(ns as u64)
}

/// The unit of an epoch number guessed from its size: seconds up to the year 5138,
/// then milliseconds, microseconds, nanoseconds.
pub fn guess_epoch_unit(n: f64) -> EpochUnit {
    match n.abs() {
        x if x < 1e11 => EpochUnit::Seconds,
        x if x < 1e14 => EpochUnit::Millis,
        x if x < 1e17 => EpochUnit::Micros,
        _ => EpochUnit::Nanos,
    }
}

/// Days from 1970-01-01 to `y-m-d` (proleptic Gregorian).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Nanoseconds since 1970 of an RFC 3339 / ISO 8601 time:
/// `2026-12-19T10:00:01.123456Z`, `2026-12-19 10:00:01+07:00`, … Without an offset the
/// time is read as UTC.
pub fn rfc3339_ns(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        let t = s.get(r)?;
        t.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| t.parse().ok())
            .flatten()
    };
    if b.len() < 19
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't' | b' ')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let (y, mo, d, h, mi, se) = (
        num(0..4)?,
        num(5..7)?,
        num(8..10)?,
        num(11..13)?,
        num(14..16)?,
        num(17..19)?,
    );
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let mut at = 19;
    let mut frac_ns = 0u64;
    if b.get(at) == Some(&b'.') || b.get(at) == Some(&b',') {
        at += 1;
        let start = at;
        while at < b.len() && b[at].is_ascii_digit() {
            at += 1;
        }
        let digits = &s[start..at];
        if digits.is_empty() {
            return None;
        }
        let kept = &digits[..digits.len().min(9)];
        frac_ns = kept.parse::<u64>().ok()? * 10u64.pow(9 - kept.len() as u32);
    }
    let offset_s: i64 = match &s[at..] {
        "" | "Z" | "z" => 0,
        o if (o.len() == 6 && o.as_bytes()[3] == b':') || o.len() == 5 => {
            let sign = match o.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let (oh, om) = if o.len() == 6 {
                (num(at + 1..at + 3)?, num(at + 4..at + 6)?)
            } else {
                (num(at + 1..at + 3)?, num(at + 3..at + 5)?)
            };
            sign * (i64::from(oh) * 3600 + i64::from(om) * 60)
        }
        _ => return None,
    };
    let secs = days_from_civil(i64::from(y), mo, d) * 86_400
        + i64::from(h) * 3600
        + i64::from(mi) * 60
        + i64::from(se)
        - offset_s;
    u64::try_from(secs)
        .ok()?
        .checked_mul(1_000_000_000)?
        .checked_add(frac_ns)
}

/// A time as a log writes it: an RFC 3339 string, or an epoch number (unit guessed).
pub fn time_ns(s: &str) -> Option<u64> {
    if let Some(t) = rfc3339_ns(s) {
        return Some(t);
    }
    let n: f64 = s.parse().ok()?;
    epoch_ns(n, guess_epoch_unit(n))
}

// ---------- durations ----------

/// Nanoseconds of a duration with units: `12ms`, `1.5s`, `250us`, `250µs`, `40ns`,
/// `2m`, `1h`, and runs of them like `1m30s`.
pub fn duration_ns(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let mut total = 0f64;
    let mut rest = s;
    while !rest.is_empty() {
        let num_end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(rest.len());
        if num_end == 0 {
            return None;
        }
        let n: f64 = rest[..num_end].parse().ok()?;
        rest = &rest[num_end..];
        let unit_end = rest
            .find(|c: char| c.is_ascii_digit() || c == '.')
            .unwrap_or(rest.len());
        let per = match rest[..unit_end].trim() {
            "ns" => 1.0,
            "us" | "µs" | "μs" => 1e3,
            "ms" => 1e6,
            "s" | "sec" => 1e9,
            "m" | "min" => 60e9,
            "h" => 3600e9,
            _ => return None,
        };
        rest = &rest[unit_end..];
        total += n * per;
    }
    (total.is_finite() && total < u64::MAX as f64).then_some(total as u64)
}

// ---------- k=v ----------

/// `k=v` pairs separated by spaces; a value may be `"quoted"` with `\"` and `\\` inside.
/// Words without `=` are skipped.
pub fn kv_pairs(s: &str) -> KvPairs<'_> {
    KvPairs { rest: s }
}

pub struct KvPairs<'a> {
    rest: &'a str,
}

impl<'a> Iterator for KvPairs<'a> {
    type Item = (&'a str, Cow<'a, str>);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            self.rest = self.rest.trim_start();
            if self.rest.is_empty() {
                return None;
            }
            let word_end = self.rest.find([' ', '=']).unwrap_or(self.rest.len());
            if self.rest.as_bytes().get(word_end) != Some(&b'=') {
                self.rest = &self.rest[word_end..];
                continue;
            }
            let key = &self.rest[..word_end];
            let after = &self.rest[word_end + 1..];
            if let Some(quoted) = after.strip_prefix('"') {
                let mut value = String::new();
                let mut escaped = false;
                let mut end = None;
                for (i, c) in quoted.char_indices() {
                    if escaped {
                        value.push(c);
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == '"' {
                        end = Some(i);
                        break;
                    } else {
                        value.push(c);
                    }
                }
                let end = end.unwrap_or(quoted.len());
                self.rest = quoted.get(end + 1..).unwrap_or("");
                return Some((key, Cow::Owned(value)));
            }
            let value_end = after.find(' ').unwrap_or(after.len());
            self.rest = &after[value_end..];
            return Some((key, Cow::Borrowed(&after[..value_end])));
        }
    }
}

// ---------- severities ----------

/// The OTel severity number of a level as logs write it: `TRACE`/`V` 1, `DEBUG`/`D` 5,
/// `INFO`/`I` 9, `WARN`/`W` 13, `ERROR`/`E` 17, `FATAL`/`F`/`A` 21 (any case); 0 unknown.
pub fn severity(level: &str) -> u8 {
    match level.trim().to_ascii_uppercase().as_str() {
        "TRACE" | "VERBOSE" | "V" | "T" => 1,
        "DEBUG" | "D" => 5,
        "INFO" | "INFORMATION" | "NOTICE" | "I" => 9,
        "WARN" | "WARNING" | "W" => 13,
        "ERROR" | "ERR" | "E" | "CRITICAL" => 17,
        "FATAL" | "PANIC" | "F" | "A" | "ASSERT" => 21,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert_eq!(
            hex_trace_id("0af7651916cd43dd8448eb211c80319c"),
            Some((0x0af7651916cd43dd, 0x8448eb211c80319c))
        );
        assert_eq!(hex_trace_id("00000000000000000000000000000000"), None);
        assert_eq!(
            uuid_trace_id("0af76519-16cd-43dd-8448-eb211c80319c"),
            Some((0x0af7651916cd43dd, 0x8448eb211c80319c))
        );
        assert_eq!(
            dec_trace_id("1234567890123456789"),
            Some((0, 1234567890123456789))
        );
        assert_eq!(dec_span_id("987654321"), Some(987654321));
        assert_eq!(base64_span_id("AAAAAAAAAAE="), Some(1));
        assert_eq!(
            base64_trace_id("CvdlGRbNQ92ESOshHIAxnA=="),
            Some((0x0af7651916cd43dd, 0x8448eb211c80319c))
        );
        assert_eq!(hex_span_id("b7ad6b7169203331"), Some(0xb7ad6b7169203331));
        assert_eq!(hex_span_id("xyz"), None);
    }

    #[test]
    fn times() {
        assert_eq!(rfc3339_ns("1970-01-01T00:00:01Z"), Some(1_000_000_000));
        assert_eq!(rfc3339_ns("1970-01-01T01:00:00.5+01:00"), Some(500_000_000));
        assert_eq!(
            rfc3339_ns("2026-12-19 00:00:00"),
            Some(days_from_civil(2026, 12, 19) as u64 * 86_400 * 1_000_000_000)
        );
        assert_eq!(rfc3339_ns("2026-13-19T00:00:00Z"), None);
        assert_eq!(time_ns("1766000000"), Some(1_766_000_000_000_000_000));
        assert_eq!(time_ns("1766000000123"), Some(1_766_000_000_123_000_000));
    }

    #[test]
    fn durations() {
        assert_eq!(duration_ns("12ms"), Some(12_000_000));
        assert_eq!(duration_ns("1.5s"), Some(1_500_000_000));
        assert_eq!(duration_ns("250µs"), Some(250_000));
        assert_eq!(duration_ns("1m30s"), Some(90_000_000_000));
        assert_eq!(duration_ns("12"), None);
        assert_eq!(duration_ns("12 parsecs"), None);
    }

    #[test]
    fn pairs() {
        let got: Vec<(&str, String)> =
            kv_pairs(r#"span trace=abc name="GET /orders" esc="a\"b" dur=12ms"#)
                .map(|(k, v)| (k, v.into_owned()))
                .collect();
        assert_eq!(
            got,
            [
                ("trace", "abc".into()),
                ("name", "GET /orders".into()),
                ("esc", "a\"b".into()),
                ("dur", "12ms".into())
            ]
        );
    }
}
