//! What the built-in OTLP reader reads values with, and why a value could
//! not be used (`Reason`, shared by every reader and the Assembler). Each
//! reads the text of one value and says why when it cannot.

use super::model::*;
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

/// `text`, or what an override turns it into.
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
