//! Sample Reader Plugin "JSON Lines (trace id)": one JSON object per line, with the keys
//! services commonly write. Lines that are not a JSON object are skipped.
//!
//! - **Span**: a line with a span id and a duration (or an end time).
//! - **Log Record**: any other line with a trace id.
//!
//! A key `a.b` is read as the key `"a.b"` or as `b` inside the object `a`. Keys, first
//! found wins (settings put one of your own first):
//!
//! | field | keys |
//! |---|---|
//! | trace id | `trace_id`, `traceId`, `trace.id`, `dd.trace_id` (decimal), `traceid` |
//! | span id | `span_id`, `spanId`, `span.id`, `dd.span_id` (decimal) |
//! | parent | `parent_id`, `parentId`, `parent_span_id`, `parentSpanId`, `span.parent_id`, `dd.parent_id` (decimal) |
//! | name | `name`, `span_name`, `operation`, `operation_name`, `resource` |
//! | start / time | `start`, `start_time`, `startTime`, `timestamp`, `time`, `ts`, `@timestamp` |
//! | end | `end`, `end_time`, `endTime` |
//! | duration | `duration_ns`, `duration_us`, `duration_ms`, `duration`, `dur`, `elapsed` |
//! | service | `service`, `service.name`, `serviceName`, `dd.service` |
//! | kind | `kind`, `span.kind`, `span_kind` |
//! | status | `status`, `status_code`, `otel.status_code`, `error` (true) |
//! | level | `level`, `severity`, `lvl`, `log.level` |
//! | body | `message`, `msg`, `body` |
//!
//! Ids: hex, UUID, base64, or decimal (numbers, and every `dd.*` key). Times: RFC 3339 or
//! epoch numbers (unit guessed by size). Durations: `12ms`-like text; a bare number is in
//! the key's unit (`_ns`, `_us`, `_ms`), milliseconds otherwise.

use logapp_plugin_sdk::util::{
    EpochUnit, any_span_id, any_trace_id, dec_span_id, dec_trace_id, duration_ns, epoch_ns,
    guess_epoch_unit, severity, time_ns,
};
use logapp_plugin_sdk::{
    AttrValue, Attrs, Lines, Log, Out, Reader, Settings, Span, SpanDetail, SpanKind, SpanPart,
    StatusCode, TraceId,
};
use serde_json::{Map, Value};

const TRACE: &[&str] = &["trace_id", "traceId", "trace.id", "dd.trace_id", "traceid"];
const SPAN: &[&str] = &["span_id", "spanId", "span.id", "dd.span_id"];
const PARENT: &[&str] = &[
    "parent_id",
    "parentId",
    "parent_span_id",
    "parentSpanId",
    "span.parent_id",
    "dd.parent_id",
];
const NAME: &[&str] = &[
    "name",
    "span_name",
    "operation",
    "operation_name",
    "resource",
];
const START: &[&str] = &[
    "start",
    "start_time",
    "startTime",
    "timestamp",
    "time",
    "ts",
    "@timestamp",
];
const END: &[&str] = &["end", "end_time", "endTime"];
const DURATION: &[&str] = &[
    "duration_ns",
    "duration_us",
    "duration_ms",
    "duration",
    "dur",
    "elapsed",
];
const SERVICE: &[&str] = &["service", "service.name", "serviceName", "dd.service"];
const KIND: &[&str] = &["kind", "span.kind", "span_kind"];
const STATUS: &[&str] = &["status", "status_code", "otel.status_code"];
const LEVEL: &[&str] = &["level", "severity", "lvl", "log.level"];
const BODY: &[&str] = &["message", "msg", "body"];

pub struct JsonTrace {
    trace: Vec<String>,
    span: Vec<String>,
    parent: Vec<String>,
    name: Vec<String>,
    service: String,
}

logapp_plugin_sdk::export_reader!(JsonTrace);

/// The setting's key first (when set), then the usual ones.
fn keys(settings: &Settings, setting: &str, usual: &[&str]) -> Vec<String> {
    let own = settings.text(setting, "");
    let own = own.trim();
    let mut out: Vec<String> = Vec::new();
    if !own.is_empty() {
        out.push(own.to_string());
    }
    out.extend(usual.iter().map(|k| k.to_string()).filter(|k| k != own));
    out
}

impl Reader for JsonTrace {
    fn new(_file_name: &str, settings: &Settings) -> Self {
        JsonTrace {
            trace: keys(settings, "trace_key", TRACE),
            span: keys(settings, "span_key", SPAN),
            parent: keys(settings, "parent_key", PARENT),
            name: keys(settings, "name_key", NAME),
            service: settings.text("service", ""),
        }
    }

    fn line(&mut self, n: u64, text: &str, out: &mut Out) {
        let text = text.trim();
        if !text.starts_with('{') {
            return;
        }
        let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(text) else {
            return;
        };
        self.object(n, &obj, out);
    }
}

/// The first of `keys` in `obj`: `"a.b"` as a key, else `b` inside `a`.
fn find<'v, 'k>(
    obj: &'v Map<String, Value>,
    keys: impl IntoIterator<Item = &'k str>,
) -> Option<(&'k str, &'v Value)> {
    keys.into_iter().find_map(|k| get(obj, k).map(|v| (k, v)))
}

fn get<'v>(obj: &'v Map<String, Value>, key: &str) -> Option<&'v Value> {
    if let Some(v) = obj.get(key) {
        return (!v.is_null()).then_some(v);
    }
    let (head, rest) = key.split_once('.')?;
    match obj.get(head)? {
        Value::Object(inner) => get(inner, rest),
        _ => None,
    }
}

fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A trace id from `v`; `dd.*` keys and JSON numbers are decimal.
fn trace_of(key: &str, v: &Value) -> Option<TraceId> {
    let s = text_of(v)?;
    if key.starts_with("dd.") || v.is_number() {
        dec_trace_id(&s)
    } else {
        any_trace_id(&s)
    }
}

fn span_of(key: &str, v: &Value) -> Option<u64> {
    let s = text_of(v)?;
    if key.starts_with("dd.") || v.is_number() {
        dec_span_id(&s)
    } else {
        any_span_id(&s)
    }
}

fn time_of(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => {
            let x = n.as_f64()?;
            epoch_ns(x, guess_epoch_unit(x))
        }
        Value::String(s) => time_ns(s),
        _ => None,
    }
}

fn duration_of(key: &str, v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => {
            let unit = match key {
                k if k.ends_with("_ns") => EpochUnit::Nanos,
                k if k.ends_with("_us") => EpochUnit::Micros,
                _ => EpochUnit::Millis,
            };
            epoch_ns(n.as_f64()?, unit)
        }
        Value::String(s) => duration_ns(s).or_else(|| {
            let x: f64 = s.parse().ok()?;
            duration_of(key, &Value::from(x))
        }),
        _ => None,
    }
}

impl JsonTrace {
    fn object(&self, n: u64, obj: &Map<String, Value>, out: &mut Out) {
        let lines = Lines { first: n, count: 1 };
        let trace = find(obj, self.trace.iter().map(String::as_str));
        let trace_id = match trace {
            None => None,
            Some((k, v)) => match trace_of(k, v) {
                Some(t) => Some(t),
                None => return out.error("trace id", &format!("`{k}` is not a trace id"), n),
            },
        };
        let span = find(obj, self.span.iter().map(String::as_str));
        let span_id = span.and_then(|(k, v)| span_of(k, v));
        let duration = find(obj, DURATION.iter().copied());
        let end = find(obj, END.iter().copied());
        let start = find(obj, START.iter().copied());
        let service = find(obj, SERVICE.iter().copied())
            .and_then(|(_, v)| v.as_str())
            .unwrap_or(self.service.as_str())
            .to_string();

        if span.is_some() && (duration.is_some() || end.is_some()) {
            let Some(trace_id) = trace_id else {
                return out.error("trace id", "missing", n);
            };
            let Some((sk, _)) = span else { return };
            let Some(span_id) = span_id else {
                return out.error("span id", &format!("`{sk}` is not a span id"), n);
            };
            let Some(start_ns) = start.and_then(|(_, v)| time_of(v)) else {
                return out.error("start", "missing or not a time", n);
            };
            let end_ns = match (duration, end) {
                (Some((k, v)), _) => match duration_of(k, v) {
                    Some(d) => start_ns.saturating_add(d),
                    None => return out.error("duration", &format!("`{k}` is not a duration"), n),
                },
                (None, Some((k, v))) => match time_of(v) {
                    Some(e) => e,
                    None => return out.error("end", &format!("`{k}` is not a time"), n),
                },
                (None, None) => return,
            };
            let parent =
                find(obj, self.parent.iter().map(String::as_str)).and_then(|(k, v)| span_of(k, v));
            let name = find(obj, self.name.iter().map(String::as_str))
                .and_then(|(_, v)| v.as_str())
                .unwrap_or("");
            if name.is_empty() {
                out.warning("name", "missing", n);
            }
            let s = Span {
                lines,
                part: SpanPart::Whole,
                trace_id,
                span_id,
                parent,
                name,
                service: &service,
                kind: kind_of(find(obj, KIND.iter().copied()).and_then(|(_, v)| v.as_str())),
                status: status_of(obj),
                start_ns: Some(start_ns),
                end_ns: Some(end_ns),
            };
            if out.full() {
                let status_message = find(
                    obj,
                    ["status_message", "otel.status_description", "error.message"],
                )
                .and_then(|(_, v)| v.as_str())
                .unwrap_or("")
                .to_string();
                out.span_full(
                    s,
                    SpanDetail {
                        status_message,
                        attrs: attrs(obj),
                        resource: Vec::new(),
                        events: Vec::new(),
                    },
                );
            } else {
                out.span(s);
            }
            return;
        }

        let Some(trace_id) = trace_id else { return };
        let time_ns = start.and_then(|(_, v)| time_of(v)).unwrap_or(0);
        let log = Log {
            lines,
            time_ns,
            severity: find(obj, LEVEL.iter().copied())
                .and_then(|(_, v)| v.as_str())
                .map_or(0, severity),
            trace_id: Some(trace_id),
            span_id,
            service: &service,
        };
        if out.full() {
            let body = find(obj, BODY.iter().copied())
                .and_then(|(_, v)| text_of(v))
                .unwrap_or_default();
            out.log_full(log, body, attrs(obj));
        } else {
            out.log(log);
        }
    }
}

fn kind_of(k: Option<&str>) -> SpanKind {
    match k.map(str::to_ascii_lowercase).as_deref() {
        Some("server" | "span_kind_server") => SpanKind::Server,
        Some("client" | "span_kind_client") => SpanKind::Client,
        Some("producer" | "span_kind_producer") => SpanKind::Producer,
        Some("consumer" | "span_kind_consumer") => SpanKind::Consumer,
        Some("internal" | "span_kind_internal") => SpanKind::Internal,
        _ => SpanKind::Unspecified,
    }
}

fn status_of(obj: &Map<String, Value>) -> StatusCode {
    if get(obj, "error").and_then(Value::as_bool) == Some(true) {
        return StatusCode::Error;
    }
    match find(obj, STATUS.iter().copied())
        .and_then(|(_, v)| v.as_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("error" | "status_code_error") => StatusCode::Error,
        Some("ok" | "status_code_ok") => StatusCode::Ok,
        _ => StatusCode::Unset,
    }
}

/// Every value of the line as an attribute, nested objects flattened as `a.b`.
fn attrs(obj: &Map<String, Value>) -> Attrs {
    fn walk(prefix: &str, obj: &Map<String, Value>, out: &mut Attrs) {
        for (k, v) in obj {
            let key = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            let value = match v {
                Value::Object(inner) => {
                    walk(&key, inner, out);
                    continue;
                }
                Value::Null => continue,
                Value::String(s) => AttrValue::Str(s.clone()),
                Value::Bool(b) => AttrValue::Boolean(*b),
                Value::Number(n) => match n.as_i64() {
                    Some(i) => AttrValue::Int(i),
                    None => AttrValue::Float(n.as_f64().unwrap_or(0.0)),
                },
                Value::Array(_) => AttrValue::Str(v.to_string()),
            };
            out.push((key, value));
        }
    }
    let mut out = Vec::new();
    walk("", obj, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use logapp_plugin_sdk::testing::{feed, open, reread};

    #[test]
    fn a_span_and_a_log() {
        let text = concat!(
            r#"{"time":"2026-12-19T10:00:00Z","trace_id":"0af7651916cd43dd8448eb211c80319c","span_id":"b7ad6b7169203331","parent_id":"00f067aa0ba902b7","name":"GET /orders","duration_ms":12,"service":"orders","kind":"server"}"#,
            "\n",
            "not json\n",
            r#"{"time":"2026-12-19T10:00:00.005Z","traceId":"0af7651916cd43dd8448eb211c80319c","spanId":"b7ad6b7169203331","level":"warn","msg":"slow"}"#,
            "\n",
        );
        let out = feed(&mut open::<JsonTrace>("{}"), 12, text, true);
        assert!(out.diag_texts().is_empty(), "{:?}", out.diag_texts());
        assert_eq!(out.spans().len(), 1);
        let s = &out.spans()[0];
        assert_eq!(s.lines.first, 12);
        assert_eq!(s.trace_id, (0x0af7651916cd43dd, 0x8448eb211c80319c));
        assert_eq!(s.parent, Some(0x00f067aa0ba902b7));
        assert_eq!(s.end_ns.unwrap() - s.start_ns.unwrap(), 12_000_000);
        assert_eq!(out.string(s.service), "orders");
        assert_eq!(out.logs().len(), 1);
        assert_eq!(out.logs()[0].lines.first, 14);
        assert_eq!(out.logs()[0].severity, 13);
    }

    #[test]
    fn datadog_decimal_ids() {
        let text = r#"{"timestamp":1766000000000,"dd":{"trace_id":"1234567890123456789","span_id":"987654321"},"operation_name":"db.query","duration":"3ms"}"#;
        let out = feed(&mut open::<JsonTrace>("{}"), 0, &format!("{text}\n"), true);
        assert!(out.diag_texts().is_empty(), "{:?}", out.diag_texts());
        let s = &out.spans()[0];
        assert_eq!(s.trace_id, (0, 1234567890123456789));
        assert_eq!(s.span_id, 987654321);
        assert_eq!(s.start_ns, Some(1_766_000_000_000_000_000));
        assert_eq!(out.string(s.name), "db.query");
        // Flat keys and JSON numbers too.
        let text = r#"{"ts":1766000000,"dd.trace_id":42,"dd.span_id":7,"name":"x","dur":"1s"}"#;
        let out = feed(&mut open::<JsonTrace>("{}"), 0, &format!("{text}\n"), true);
        assert_eq!(out.spans()[0].trace_id, (0, 42));
        assert_eq!(out.spans()[0].span_id, 7);
    }

    #[test]
    fn own_key_setting() {
        let text = r#"{"t":"0af7651916cd43dd8448eb211c80319c","msg":"hello"}"#;
        assert!(
            feed(&mut open::<JsonTrace>("{}"), 0, &format!("{text}\n"), true)
                .logs()
                .is_empty()
        );
        let out = feed(
            &mut open::<JsonTrace>(r#"{"trace_key":"t"}"#),
            0,
            &format!("{text}\n"),
            true,
        );
        assert_eq!(out.logs().len(), 1);
    }

    #[test]
    fn bad_ids_are_diagnosed() {
        let text = r#"{"trace_id":"nope","span_id":"b7ad6b7169203331","name":"x","duration_ms":1,"time":0}"#;
        let out = feed(&mut open::<JsonTrace>("{}"), 3, &format!("{text}\n"), true);
        assert!(out.spans().is_empty());
        assert_eq!(
            out.diag_texts(),
            [("trace id", "`trace_id` is not a trace id", 3)]
        );
    }

    #[test]
    fn reread_gives_attributes() {
        let text = r#"{"time":1766000000,"trace_id":"0af7651916cd43dd8448eb211c80319c","span_id":"b7ad6b7169203331","name":"GET","duration_ms":1,"http":{"method":"GET","status":200}}"#;
        let out = reread::<JsonTrace>("{}", 5, &format!("{text}\n"));
        let s = &out.full_spans()[0];
        assert!(
            s.attrs
                .iter()
                .any(|(k, v)| k == "http.status" && matches!(v, AttrValue::Int(200)))
        );
    }
}
