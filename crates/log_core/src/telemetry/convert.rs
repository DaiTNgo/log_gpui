//! The converters a Telemetry Mapping picks from: a closed list, no
//! scripts. Each reads the text of one value and says why when it cannot.

use super::model::*;
use crate::parser::read_timestamp;
use chrono::{DateTime, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

/// Why a value could not be used (or, for a warning, what was fixed).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Reason {
    Missing,
    NotId,
    NotTime,
    NotDuration,
    NoUnit,
    UnknownValue(String),
    NotKv,
    NotJson,
    NotNumber,
    NotOtlp,
    DurationMismatch,
    EndBeforeStart,
    /// Warning: an id written in base64, read as such.
    Base64Id,
    /// Warning: a 64-bit integer written as a JSON number, not a string.
    NumberNotString,
    /// A Span End with no Span Start for it (yet).
    NoStart,
    /// A reason as a Reader Plugin wrote it.
    Said(String),
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::Missing => f.write_str("missing"),
            Reason::NotId => f.write_str("not hex/uuid/base64"),
            Reason::NotTime => f.write_str("not a time"),
            Reason::NotDuration => f.write_str("not a duration"),
            Reason::NoUnit => f.write_str("duration without a unit"),
            Reason::UnknownValue(v) => write!(f, "unknown value `{v}`"),
            Reason::NotKv => f.write_str("not key=value pairs"),
            Reason::NotJson => f.write_str("not a JSON object"),
            Reason::NotNumber => f.write_str("not a number"),
            Reason::NotOtlp => f.write_str("not an OTLP line"),
            Reason::DurationMismatch => f.write_str("duration does not match start/end"),
            Reason::EndBeforeStart => f.write_str("end before start"),
            Reason::Base64Id => f.write_str("written in base64"),
            Reason::NumberNotString => f.write_str("64-bit integer written as a number"),
            Reason::NoStart => f.write_str("Span End without a Span Start"),
            Reason::Said(r) => f.write_str(r),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeUnit {
    Ns,
    Us,
    Ms,
    S,
}

impl TimeUnit {
    pub fn ns(self) -> u64 {
        match self {
            TimeUnit::Ns => 1,
            TimeUnit::Us => 1_000,
            TimeUnit::Ms => 1_000_000,
            TimeUnit::S => 1_000_000_000,
        }
    }

    /// The unit of an epoch number, by its size: seconds until the year
    /// 5138, then milli, micro and nanoseconds.
    pub fn of_epoch(n: f64) -> Self {
        if n < 1e11 {
            TimeUnit::S
        } else if n < 1e14 {
            TimeUnit::Ms
        } else if n < 1e17 {
            TimeUnit::Us
        } else {
            TimeUnit::Ns
        }
    }
}

/// An id read from text: its bytes, and whether it was base64.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdBytes {
    pub bytes: Vec<u8>,
    pub base64: bool,
}

/// Reads an id of `len` bytes: hex (shorter hex is padded on the left, as
/// 64-bit trace ids are), a UUID with dashes, or base64. Empty or all zeros
/// is no id (`Ok(None)`).
pub fn parse_id(text: &str, len: usize) -> Result<Option<IdBytes>, Reason> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let undashed;
    let hex = if t.len() == 36 && t.as_bytes().get(8) == Some(&b'-') {
        undashed = t.replace('-', "");
        undashed.as_str()
    } else {
        t
    };
    let found = if hex.len() <= len * 2 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(IdBytes { bytes: hex_bytes(hex, len), base64: false })
    } else {
        base64_decode(t).filter(|b| b.len() == len).map(|bytes| IdBytes { bytes, base64: true })
    };
    match found {
        Some(id) if id.bytes.iter().all(|b| *b == 0) => Ok(None),
        Some(id) => Ok(Some(id)),
        None => Err(Reason::NotId),
    }
}

/// `hex` (at most `len * 2` hex digits) as `len` bytes, padded on the left.
fn hex_bytes(hex: &str, len: usize) -> Vec<u8> {
    let padded = format!("{hex:0>width$}", width = len * 2);
    let b = padded.as_bytes();
    let digit = |c: u8| (c as char).to_digit(16).unwrap() as u8;
    (0..len).map(|i| digit(b[2 * i]) << 4 | digit(b[2 * i + 1])).collect()
}

/// Standard or URL-safe base64, padding optional.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let t = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(t.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in t.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (t.len() % 4 != 1).then_some(out)
}

/// Reads a time as nanoseconds since 1970: an epoch number (its unit given,
/// or told by its size), RFC 3339 with its zone, or any layout the log
/// parser reads (on the file's own clock).
pub fn parse_time(text: &str, unit: Option<TimeUnit>) -> Result<u64, Reason> {
    let t = text.trim();
    if t.is_empty() {
        return Err(Reason::Missing);
    }
    if let Ok(n) = t.parse::<u64>() {
        let unit = unit.unwrap_or_else(|| TimeUnit::of_epoch(n as f64));
        return n.checked_mul(unit.ns()).ok_or(Reason::NotTime);
    }
    if let Ok(f) = t.parse::<f64>() {
        if f.is_finite() && f >= 0.0 {
            let unit = unit.unwrap_or_else(|| TimeUnit::of_epoch(f));
            return Ok((f * unit.ns() as f64).round() as u64);
        }
        return Err(Reason::NotTime);
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(t) {
        if let Some(ns) = d.timestamp_nanos_opt().filter(|n| *n >= 0) {
            return Ok(ns as u64);
        }
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f"] {
        if let Some(ns) = NaiveDateTime::parse_from_str(t, fmt).ok().and_then(|d| d.and_utc().timestamp_nanos_opt()).filter(|n| *n >= 0) {
            return Ok(ns as u64);
        }
    }
    match read_timestamp(t) {
        Some(secs) if secs >= 0.0 => Ok((secs * 1e6).round() as u64 * 1_000),
        _ => Err(Reason::NotTime),
    }
}

/// Reads a duration as nanoseconds: a number with a unit (`412ms`, `1.2s`,
/// `350us`, `2m`), or a bare number in `unit`.
pub fn parse_duration(text: &str, unit: Option<TimeUnit>) -> Result<u64, Reason> {
    let t = text.trim();
    if t.is_empty() {
        return Err(Reason::Missing);
    }
    let split = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    let (num, suffix) = t.split_at(split);
    let n: f64 = num.parse().map_err(|_| Reason::NotDuration)?;
    let per = match suffix.trim() {
        "" => unit.ok_or(Reason::NoUnit)?.ns() as f64,
        "ns" => 1.0,
        "us" | "µs" | "μs" => 1e3,
        "ms" => 1e6,
        "s" | "sec" => 1e9,
        "m" | "min" => 60e9,
        "h" => 3600e9,
        _ => return Err(Reason::NotDuration),
    };
    Ok((n * per).round() as u64)
}

/// `text`, or what an override of the mapping turns it into.
fn overridden<'a>(text: &'a str, overrides: &'a [(String, String)]) -> &'a str {
    overrides.iter().find(|(from, _)| from.eq_ignore_ascii_case(text)).map(|(_, to)| to.as_str()).unwrap_or(text)
}

pub fn parse_kind(text: &str, overrides: &[(String, String)]) -> Result<SpanKind, Reason> {
    let t = overridden(text.trim(), overrides).to_ascii_lowercase();
    let t = t.strip_prefix("span_kind_").unwrap_or(&t);
    if let Ok(n) = t.parse::<i64>() {
        return SpanKind::from_number(n).ok_or_else(|| Reason::UnknownValue(text.trim().into()));
    }
    Ok(match t {
        "unspecified" => SpanKind::Unspecified,
        "internal" => SpanKind::Internal,
        "server" => SpanKind::Server,
        "client" => SpanKind::Client,
        "producer" => SpanKind::Producer,
        "consumer" => SpanKind::Consumer,
        _ => return Err(Reason::UnknownValue(text.trim().into())),
    })
}

pub fn parse_status(text: &str, overrides: &[(String, String)]) -> Result<StatusCode, Reason> {
    let t = overridden(text.trim(), overrides).to_ascii_lowercase();
    let t = t.strip_prefix("status_code_").unwrap_or(&t);
    if let Ok(n) = t.parse::<i64>() {
        return StatusCode::from_number(n).ok_or_else(|| Reason::UnknownValue(text.trim().into()));
    }
    Ok(match t {
        "" | "unset" => StatusCode::Unset,
        "ok" | "success" | "succeeded" => StatusCode::Ok,
        "error" | "err" | "fail" | "failed" | "failure" => StatusCode::Error,
        _ => return Err(Reason::UnknownValue(text.trim().into())),
    })
}

pub fn parse_severity(text: &str, overrides: &[(String, String)]) -> Result<Severity, Reason> {
    let t = overridden(text.trim(), overrides).to_ascii_lowercase();
    if let Ok(n) = t.parse::<u8>() {
        return if (1..=24).contains(&n) { Ok(Severity(n)) } else { Err(Reason::UnknownValue(text.trim().into())) };
    }
    Ok(match t.as_str() {
        "trace" | "verbose" | "v" | "finest" | "finer" => Severity::TRACE,
        "debug" | "d" | "fine" => Severity::DEBUG,
        "info" | "information" | "i" | "notice" => Severity::INFO,
        "warn" | "warning" | "w" => Severity::WARN,
        "error" | "err" | "e" | "severe" => Severity::ERROR,
        "fatal" | "critical" | "crit" | "f" | "a" | "assert" | "emerg" | "alert" | "panic" => Severity::FATAL,
        _ => return Err(Reason::UnknownValue(text.trim().into())),
    })
}

/// Reads `a=1 b="x y"` (pairs split by spaces or commas; `\"` inside quotes).
pub fn parse_kv(text: &str) -> Result<Attrs, Reason> {
    let mut out = Attrs::new();
    let mut chars = text.chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace() || *c == ',') {
            chars.next();
        }
        if chars.peek().is_none() {
            return Ok(out);
        }
        let mut key = String::new();
        while let Some(&c) = chars.peek() {
            if c == '=' || c.is_whitespace() {
                break;
            }
            key.push(c);
            chars.next();
        }
        if chars.next() != Some('=') || key.is_empty() {
            return Err(Reason::NotKv);
        }
        let mut value = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            let mut closed = false;
            while let Some(c) = chars.next() {
                match c {
                    '\\' => value.extend(chars.next()),
                    '"' => {
                        closed = true;
                        break;
                    }
                    _ => value.push(c),
                }
            }
            if !closed {
                return Err(Reason::NotKv);
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || c == ',' {
                    break;
                }
                value.push(c);
                chars.next();
            }
        }
        out.push((key, AttrValue::Str(value)));
    }
}

/// Reads a JSON object as attributes; nested keys are joined with a dot.
pub fn parse_json_attrs(text: &str) -> Result<Attrs, Reason> {
    match serde_json::from_str::<Value>(text.trim()) {
        Ok(Value::Object(map)) => {
            let mut out = Attrs::new();
            flatten("", &Value::Object(map), &mut out);
            Ok(out)
        }
        _ => Err(Reason::NotJson),
    }
}

fn flatten(prefix: &str, v: &Value, out: &mut Attrs) {
    match v {
        Value::Object(map) => {
            for (k, v) in map {
                let key = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                flatten(&key, v, out);
            }
        }
        _ => out.push((prefix.to_string(), json_value(v))),
    }
}

/// A JSON value as an attribute value (an object inside an array stays JSON text).
pub fn json_value(v: &Value) -> AttrValue {
    match v {
        Value::String(s) => AttrValue::Str(s.clone()),
        Value::Bool(b) => AttrValue::Bool(*b),
        Value::Number(n) => n.as_i64().map(AttrValue::Int).unwrap_or_else(|| AttrValue::Double(n.as_f64().unwrap_or(f64::NAN))),
        Value::Array(a) => AttrValue::Array(a.iter().map(json_value).collect()),
        Value::Null => AttrValue::Str(String::new()),
        Value::Object(_) => AttrValue::Str(v.to_string()),
    }
}

pub fn parse_number(text: &str) -> Result<AttrValue, Reason> {
    let t = text.trim();
    if let Ok(i) = t.parse::<i64>() {
        return Ok(AttrValue::Int(i));
    }
    t.parse::<f64>().ok().filter(|f| f.is_finite()).map(AttrValue::Double).ok_or(Reason::NotNumber)
}
