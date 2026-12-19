//! Sample Reader Plugin "logcat (OTel tag)": spans and logs an Android app writes to
//! logcat under one tag (setting `tag`, default `OTel`), as logcat `threadtime` lines:
//!
//! ```text
//! 12-18 10:00:01.123  1234  1250 I OTel    : span <span id> [i/n] <piece of the span's JSON>
//! 12-18 10:00:01.130  1234  1250 W OTel    : log <span id> <trace id> <text>
//! ```
//!
//! logcat cuts long lines, so the app writes a span's JSON in Chunks, one right after
//! another, `[1/3]`, `[2/3]`, `[3/3]`; this plugin joins them into one span whose lines
//! are the Chunks'. The JSON:
//!
//! ```json
//! {"trace":"<32 hex>","parent":"<16 hex>","name":"GET /orders","service":"checkout",
//!  "kind":"client","status":"error","message":"timeout","start":1766000000000,"dur":"12ms",
//!  "attrs":{"http.method":"GET"},"resource":{"os":"android"},
//!  "events":[{"name":"retry","time":1766000000005,"attrs":{"n":1}}]}
//! ```
//!
//! `start` (and `end` instead of `dur`) are epoch milliseconds. Only `trace`, `name`,
//! `start` and `dur`/`end` are needed.

use std::borrow::Cow;

use logapp_plugin_sdk::chunks::{Chunks, mark};
use logapp_plugin_sdk::util::{
    EpochUnit, days_from_civil, duration_ns, epoch_ns, hex_span_id, hex_trace_id, severity,
};
use logapp_plugin_sdk::{
    AttrValue, Attrs, Event, Lines, Log, Out, Reader, Settings, Span, SpanDetail, SpanKind,
    SpanPart, StatusCode,
};
use serde::Deserialize;

pub struct Logcat {
    tag: String,
    service: String,
    /// Year of lines that write none (logcat `threadtime` does not).
    year: i64,
    chunks: Chunks,
}

logapp_plugin_sdk::export_reader!(Logcat);

impl Reader for Logcat {
    fn new(_file_name: &str, settings: &Settings) -> Self {
        Logcat {
            tag: settings.text("tag", "OTel"),
            service: settings.text("service", "android"),
            year: settings.number("year", 2026.0) as i64,
            chunks: Chunks::new(),
        }
    }

    fn line(&mut self, n: u64, text: &str, out: &mut Out) {
        let Some(h) = header(text, self.year) else {
            return;
        };
        if h.tag != self.tag {
            return;
        }
        if let Some(rest) = h.msg.strip_prefix("span ") {
            self.span_chunk(n, rest, out);
        } else if let Some(rest) = h.msg.strip_prefix("log ") {
            let mut it = rest.splitn(3, ' ');
            let span_id = it.next().and_then(hex_span_id);
            let trace_id = it.next().and_then(hex_trace_id);
            let body = it.next().unwrap_or("");
            let log = Log {
                lines: Lines { first: n, count: 1 },
                time_ns: h.time_ns,
                severity: severity(h.level),
                trace_id,
                span_id,
                service: &self.service,
            };
            if out.full() {
                out.log_full(log, body.to_string(), Vec::new());
            } else {
                out.log(log);
            }
        }
    }

    fn end_batch(&mut self, last: bool, out: &mut Out) {
        self.chunks.end_batch(last, out);
    }
}

impl Logcat {
    /// `<span id> [i/n] <piece>`
    fn span_chunk(&mut self, n: u64, rest: &str, out: &mut Out) {
        let Some((sid, rest)) = rest.split_once(' ') else {
            return out.error("span id", "missing", n);
        };
        let Some(span_id) = hex_span_id(sid) else {
            return out.error("span id", "not 16 hex digits", n);
        };
        let (m, piece) = rest.split_once(' ').unwrap_or((rest, ""));
        let Some((i, total)) = mark(m) else {
            return out.error("chunk", "no [i/n]", n);
        };
        let Some(whole) = self.chunks.push(span_id, n, i, total, piece, out) else {
            return;
        };
        let (lines, json) = (whole.lines, whole.text.to_string());
        span(&json, lines, span_id, &self.service, out);
    }
}

#[derive(Deserialize)]
struct SpanJson<'a> {
    #[serde(borrow)]
    trace: Cow<'a, str>,
    #[serde(default, borrow)]
    parent: Option<Cow<'a, str>>,
    #[serde(borrow)]
    name: Cow<'a, str>,
    #[serde(default, borrow)]
    service: Option<Cow<'a, str>>,
    #[serde(default, borrow)]
    kind: Option<Cow<'a, str>>,
    #[serde(default, borrow)]
    status: Option<Cow<'a, str>>,
    start: f64,
    #[serde(default, borrow)]
    dur: Option<Cow<'a, str>>,
    #[serde(default)]
    end: Option<f64>,
    // `message`, `attrs`, `resource`, `events`: skipped here, read only when the span is
    // read again (`detail`).
}

fn span(json: &str, lines: Lines, span_id: u64, default_service: &str, out: &mut Out) {
    let at = lines.first;
    let j: SpanJson = match serde_json::from_str(json) {
        Ok(j) => j,
        Err(_) => return out.error("payload", "not JSON of a span", at),
    };
    let Some(trace_id) = hex_trace_id(&j.trace) else {
        return out.error("trace id", "not 32 hex digits", at);
    };
    let Some(start_ns) = epoch_ns(j.start, EpochUnit::Millis) else {
        return out.error("start", "not epoch milliseconds", at);
    };
    let end_ns = match (&j.dur, j.end) {
        (Some(d), _) => match duration_ns(d) {
            Some(d) => start_ns + d,
            None => return out.error("dur", "not a duration like 12ms", at),
        },
        (None, Some(e)) => match epoch_ns(e, EpochUnit::Millis) {
            Some(e) => e,
            None => return out.error("end", "not epoch milliseconds", at),
        },
        (None, None) => return out.error("dur", "missing (or end)", at),
    };
    let parent = match j.parent.as_deref() {
        None | Some("") => None,
        Some(p) => match hex_span_id(p) {
            Some(p) => Some(p),
            None => {
                out.warning("parent", "not 16 hex digits; read as a root span", at);
                None
            }
        },
    };
    let s = Span {
        lines,
        part: SpanPart::Whole,
        trace_id,
        span_id,
        parent,
        name: &j.name,
        service: j.service.as_deref().unwrap_or(default_service),
        kind: match j.kind.as_deref() {
            Some("server") => SpanKind::Server,
            Some("client") => SpanKind::Client,
            Some("producer") => SpanKind::Producer,
            Some("consumer") => SpanKind::Consumer,
            Some("internal") => SpanKind::Internal,
            _ => SpanKind::Unspecified,
        },
        status: match j.status.as_deref() {
            Some("error") => StatusCode::Error,
            Some("ok") => StatusCode::Ok,
            _ => StatusCode::Unset,
        },
        start_ns: Some(start_ns),
        end_ns: Some(end_ns),
    };
    if out.full() {
        let detail = detail(json);
        out.span_full(s, detail);
    } else {
        out.span(s);
    }
}

/// Attributes, resource, events and status message: only when the span is read again.
fn detail(json: &str) -> SpanDetail {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
        return SpanDetail::default();
    };
    let events = v
        .get("events")
        .and_then(|e| e.as_array())
        .map(|list| {
            list.iter()
                .map(|e| Event {
                    time_ns: e
                        .get("time")
                        .and_then(|t| t.as_f64())
                        .and_then(|t| epoch_ns(t, EpochUnit::Millis))
                        .unwrap_or(0),
                    name: e
                        .get("name")
                        .and_then(|n| n.as_str())
                        .unwrap_or("")
                        .to_string(),
                    attrs: attrs(e.get("attrs")),
                })
                .collect()
        })
        .unwrap_or_default();
    SpanDetail {
        status_message: v
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string(),
        attrs: attrs(v.get("attrs")),
        resource: attrs(v.get("resource")),
        events,
    }
}

/// A JSON object as attributes; nested objects and lists as their JSON text.
fn attrs(v: Option<&serde_json::Value>) -> Attrs {
    let Some(m) = v.and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    m.iter()
        .map(|(k, v)| {
            let v = match v {
                serde_json::Value::String(s) => AttrValue::Str(s.clone()),
                serde_json::Value::Bool(b) => AttrValue::Boolean(*b),
                serde_json::Value::Number(n) => match n.as_i64() {
                    Some(i) => AttrValue::Int(i),
                    None => AttrValue::Float(n.as_f64().unwrap_or(0.0)),
                },
                other => AttrValue::Str(other.to_string()),
            };
            (k.clone(), v)
        })
        .collect()
}

struct Header<'a> {
    time_ns: u64,
    level: &'a str,
    tag: &'a str,
    msg: &'a str,
}

/// `[YYYY-]MM-DD HH:MM:SS.mmm  pid  tid L tag : msg`
fn header(s: &str, default_year: i64) -> Option<Header<'_>> {
    let (year, s) = match s.as_bytes().get(4) {
        Some(b'-') if s.as_bytes().get(7) == Some(&b'-') => {
            (s.get(..4)?.parse::<i64>().ok()?, s.get(5..)?)
        }
        _ => (default_year, s),
    };
    let b = s.as_bytes();
    if b.len() < 20
        || b[2] != b'-'
        || b[5] != b' '
        || b[8] != b':'
        || b[11] != b':'
        || b[14] != b'.'
    {
        return None;
    }
    let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<u64>().ok();
    let (mo, d, h, mi, se, ms) = (
        num(0..2)?,
        num(3..5)?,
        num(6..8)?,
        num(9..11)?,
        num(12..14)?,
        num(15..18)?,
    );
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    let days = days_from_civil(year, mo as u32, d as u32);
    let secs = u64::try_from(days * 86_400).ok()? + h * 3_600 + mi * 60 + se;
    let time_ns = (secs * 1_000 + ms) * 1_000_000;
    // pid, tid, level, then `tag : msg`
    let mut rest = s.get(18..)?;
    let _pid = next_word(&mut rest)?;
    let _tid = next_word(&mut rest)?;
    let level = next_word(&mut rest)?;
    let colon = rest.find(": ")?;
    Some(Header {
        time_ns,
        level,
        tag: rest[..colon].trim(),
        msg: &rest[colon + 2..],
    })
}

/// The next word of `rest`, after spaces; `rest` moves past it.
fn next_word<'a>(rest: &mut &'a str) -> Option<&'a str> {
    let r = rest.trim_start();
    let end = r.find(' ').unwrap_or(r.len());
    *rest = &r[end..];
    (end > 0).then_some(&r[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use logapp_plugin_sdk::testing::{feed, open, reread};

    const SPAN: &str = r#"{"trace":"0af7651916cd43dd8448eb211c80319c","parent":"00f067aa0ba902b7","name":"GET /orders","kind":"client","status":"error","message":"timeout","start":1766000000000,"dur":"12ms","attrs":{"http.method":"GET","retries":2}}"#;

    /// The span's JSON in `parts` Chunks, from line `first` on.
    fn chunked(parts: usize) -> Vec<String> {
        let size = SPAN.len().div_ceil(parts);
        let pieces: Vec<&str> = SPAN
            .as_bytes()
            .chunks(size)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect();
        pieces
            .iter()
            .enumerate()
            .map(|(i, p)| {
                format!(
                    "12-18 10:00:01.123  1234  1250 I OTel    : span b7ad6b7169203331 [{}/{}] {p}",
                    i + 1,
                    pieces.len()
                )
            })
            .collect()
    }

    fn noise() -> String {
        "12-18 10:00:01.120  1234  1250 D Choreographer: Skipped 3 frames".to_string()
    }

    #[test]
    fn joins_chunks_into_one_span() {
        let mut lines = vec![noise()];
        lines.extend(chunked(3));
        lines.push("12-18 10:00:01.130  1234  1250 W OTel    : log b7ad6b7169203331 0af7651916cd43dd8448eb211c80319c payment done".into());
        let mut r = open::<Logcat>("{}");
        let out = feed(&mut r, 40, &(lines.join("\n") + "\n"), true);
        assert!(out.diag_texts().is_empty(), "{:?}", out.diag_texts());
        assert_eq!(out.spans().len(), 1);
        let s = &out.spans()[0];
        assert_eq!((s.lines.first, s.lines.count), (41, 3));
        assert_eq!(s.span_id, 0xb7ad6b7169203331);
        assert_eq!(s.end_ns.unwrap() - s.start_ns.unwrap(), 12_000_000);
        assert_eq!(out.string(s.name), "GET /orders");
        assert_eq!(out.string(s.service), "android");
        assert_eq!(out.logs().len(), 1);
        assert_eq!(out.logs()[0].severity, 13);
    }

    #[test]
    fn chunks_across_batches_are_held() {
        let c = chunked(2);
        let mut r = open::<Logcat>("{}");
        let first = feed(&mut r, 0, &format!("{}\n", c[0]), false);
        assert!(first.spans().is_empty());
        assert_eq!(first.held_from(), Some(0));
        let second = feed(&mut r, 1, &format!("{}\n", c[1]), false);
        assert_eq!(second.spans().len(), 1);
        assert_eq!(second.spans()[0].lines.first, 0);
        assert_eq!(second.held_from(), None);
    }

    #[test]
    fn missing_chunk() {
        let c = chunked(3);
        let text = format!("{}\n{}\n", c[0], c[2]);
        let out = feed(&mut open::<Logcat>("{}"), 0, &text, true);
        assert!(out.spans().is_empty());
        assert_eq!(out.diag_texts(), [("chunk", "out of order", 0)]);
    }

    #[test]
    fn chunks_out_of_order() {
        let c = chunked(3);
        let text = format!("{}\n{}\n{}\n", c[1], c[0], c[2]);
        let out = feed(&mut open::<Logcat>("{}"), 0, &text, true);
        assert!(out.spans().is_empty());
        assert_eq!(
            out.diag_texts(),
            [("chunk", "out of order", 0), ("chunk", "out of order", 1)]
        );
    }

    #[test]
    fn file_ends_mid_span() {
        let c = chunked(3);
        let out = feed(&mut open::<Logcat>("{}"), 7, &format!("{}\n", c[0]), true);
        assert!(out.spans().is_empty());
        assert_eq!(
            out.diag_texts(),
            [("chunk", "file ended before last chunk", 7)]
        );
        assert_eq!(out.held_from(), None);
    }

    #[test]
    fn other_tag_setting() {
        let c = chunked(1);
        let out = feed(
            &mut open::<Logcat>(r#"{"tag":"Trace"}"#),
            0,
            &format!("{}\n", c[0]),
            true,
        );
        assert!(out.spans().is_empty());
        let text = c[0].replace("OTel   ", "Trace  ");
        let out = feed(
            &mut open::<Logcat>(r#"{"tag":"Trace"}"#),
            0,
            &format!("{text}\n"),
            true,
        );
        assert_eq!(out.spans().len(), 1);
    }

    #[test]
    fn reread_gives_attributes() {
        let text = chunked(3).join("\n") + "\n";
        let out = reread::<Logcat>("{}", 40, &text);
        assert_eq!(out.full_spans().len(), 1);
        let s = &out.full_spans()[0];
        assert_eq!(s.status_message, "timeout");
        assert_eq!(s.attrs.len(), 2);
        assert!(
            s.attrs
                .iter()
                .any(|(k, v)| k == "retries" && matches!(v, AttrValue::Int(2)))
        );
        assert!(out.spans().is_empty());
    }
}
