//! The built-in reader of OTLP JSON Lines: one line, one OTLP request
//! (`resourceSpans`, `resourceLogs` or `resourceMetrics`), as the OpenTelemetry
//! Collector's file exporter writes it. Metrics are passed over for now.

use super::convert::*;
use super::diag::DiagHit;
use super::model::*;
use serde_json::{Map, Value};

/// Whether the first non-blank line of a file says it is OTLP JSON Lines.
pub fn is_otlp_first_line(line: &str) -> bool {
    let t = line.trim_start().trim_start_matches('\u{feff}');
    let Some(rest) = t.strip_prefix('{') else { return false };
    let rest = rest.trim_start();
    ["\"resourceSpans\"", "\"resourceLogs\"", "\"resourceMetrics\""].iter().any(|k| rest.starts_with(k))
}

/// The light records of OTLP lines, the shape every reader gives the
/// Assembler: `lines` gives each line's number in its file and its text;
/// blank lines are passed over.
pub fn read_lines<'a>(lines: impl IntoIterator<Item = (u64, &'a str)>) -> ReadOut {
    let mut b = ReadOutBuilder::new();
    for (n, text) in lines {
        read_into(&mut b, n, text);
    }
    b.finish()
}

/// Adds the light records of OTLP line `line` (its text `text`) to a batch.
pub fn read_into(b: &mut ReadOutBuilder, line: u64, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    // A line is one record of one line, whatever spans it holds.
    b.push_full(&read(text, Src { file: 0, line }), 1);
}

/// The spans and log records of one OTLP line, with everything they carry:
/// the full records, for a line read again.
pub fn read(line: &str, src: Src) -> FullOut {
    let mut out = FullOut::default();
    let v: Value = match serde_json::from_str(line.trim()) {
        Ok(v) => v,
        Err(_) => {
            out.hits.push(DiagHit::error("line", Reason::NotJson, src));
            return out;
        }
    };
    let mut r = Reader { src, hits: Vec::new() };
    if let Some(list) = v.get("resourceSpans").and_then(Value::as_array) {
        for rs in list {
            let (service, resource) = resource_of(rs);
            for ss in arr(rs, "scopeSpans") {
                let scope = ss.pointer("/scope/name").and_then(Value::as_str).unwrap_or("").to_string();
                for sp in arr(ss, "spans") {
                    if let Some(s) = r.span(sp, &service, &resource, &scope) {
                        out.records.push(Record::Span(s));
                    }
                }
            }
        }
    } else if let Some(list) = v.get("resourceLogs").and_then(Value::as_array) {
        for rl in list {
            let (service, resource) = resource_of(rl);
            for sl in arr(rl, "scopeLogs") {
                for lr in arr(sl, "logRecords") {
                    if let Some(l) = r.log(lr, &service, &resource) {
                        out.records.push(Record::Log(l));
                    }
                }
            }
        }
    } else if v.get("resourceMetrics").is_none() {
        r.hits.push(DiagHit::error("line", Reason::NotOtlp, src));
    }
    out.hits.extend(r.hits);
    out
}

/// The span `id` of an OTLP line, read whole (attributes, events, links): for
/// the span chosen in the viewer.
pub fn read_span(line: &str, src: Src, id: SpanId) -> Option<SpanRec> {
    read(line, src).records.into_iter().find_map(|r| match r {
        Record::Span(s) if s.span_id == Some(id) => Some(s),
        _ => None,
    })
}

fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn resource_of(v: &Value) -> (String, Attrs) {
    let attrs = v.pointer("/resource/attributes").map(attributes).unwrap_or_default();
    let service = match attr(&attrs, "service.name") {
        Some(AttrValue::Str(s)) if !s.is_empty() => s.clone(),
        _ => UNKNOWN_SERVICE.into(),
    };
    (service, attrs)
}

/// OTLP `[{key, value: AnyValue}]` as attributes.
pub fn attributes(v: &Value) -> Attrs {
    v.as_array()
        .map(|a| a.iter().filter_map(|kv| Some((kv.get("key")?.as_str()?.to_string(), any_value(kv.get("value")?)))).collect())
        .unwrap_or_default()
}

/// An OTLP AnyValue.
fn any_value(v: &Value) -> AttrValue {
    let Some(m) = v.as_object() else { return json_value(v) };
    if let Some(s) = m.get("stringValue").and_then(Value::as_str) {
        return AttrValue::Str(s.into());
    }
    if let Some(i) = m.get("intValue") {
        return match i {
            Value::String(s) => s.parse().map(AttrValue::Int).unwrap_or_else(|_| AttrValue::Str(s.clone())),
            other => json_value(other),
        };
    }
    if let Some(d) = m.get("doubleValue") {
        return d.as_f64().map(AttrValue::Double).unwrap_or_else(|| json_value(d));
    }
    if let Some(b) = m.get("boolValue").and_then(Value::as_bool) {
        return AttrValue::Bool(b);
    }
    if let Some(a) = m.get("arrayValue") {
        return AttrValue::Array(arr(a, "values").iter().map(any_value).collect());
    }
    if let Some(kv) = m.get("kvlistValue") {
        let inner: Map<String, Value> = attributes(kv.get("values").unwrap_or(&Value::Null))
            .into_iter()
            .map(|(k, v)| (k, Value::String(v.to_string())))
            .collect();
        return AttrValue::Str(Value::Object(inner).to_string());
    }
    if let Some(b) = m.get("bytesValue").and_then(Value::as_str) {
        return AttrValue::Str(b.into());
    }
    AttrValue::Str(String::new())
}

struct Reader {
    src: Src,
    hits: Vec<DiagHit>,
}

impl Reader {
    /// A 64-bit integer written as a string (a number is read, with a warning).
    fn u64_of(&mut self, field: &'static str, v: Option<&Value>) -> Option<u64> {
        match v? {
            Value::String(s) => s.parse().ok().or_else(|| {
                self.hits.push(DiagHit::error(field, Reason::NotNumber, self.src));
                None
            }),
            Value::Number(n) => {
                self.hits.push(DiagHit::warning(field, Reason::NumberNotString, self.src));
                n.as_u64().or_else(|| n.as_f64().map(|f| f as u64))
            }
            _ => None,
        }
    }

    fn id(&mut self, field: &'static str, v: Option<&Value>, len: usize) -> Result<Option<Vec<u8>>, ()> {
        let Some(text) = v.and_then(Value::as_str) else { return Ok(None) };
        match parse_id(text, len) {
            Ok(Some(id)) => {
                if id.base64 {
                    self.hits.push(DiagHit::warning(field, Reason::Base64Id, self.src));
                }
                Ok(Some(id.bytes))
            }
            Ok(None) => Ok(None),
            Err(r) => {
                self.hits.push(DiagHit::error(field, r, self.src));
                Err(())
            }
        }
    }

    fn required_id(&mut self, field: &'static str, v: Option<&Value>, len: usize) -> Option<Vec<u8>> {
        match self.id(field, v, len) {
            Ok(Some(b)) => Some(b),
            Ok(None) => {
                self.hits.push(DiagHit::error(field, Reason::Missing, self.src));
                None
            }
            Err(()) => None,
        }
    }

    fn span(&mut self, sp: &Value, service: &str, resource: &Attrs, scope: &str) -> Option<SpanRec> {
        let trace = self.required_id("trace id", sp.get("traceId"), 16);
        let span = self.required_id("span id", sp.get("spanId"), 8);
        let parent = self.id("parent span id", sp.get("parentSpanId"), 8).ok().flatten();
        let name = sp.get("name").and_then(Value::as_str).filter(|n| !n.is_empty());
        if name.is_none() {
            self.hits.push(DiagHit::error("name", Reason::Missing, self.src));
        }
        let start = self.u64_of("start", sp.get("startTimeUnixNano"));
        let end = self.u64_of("end", sp.get("endTimeUnixNano"));
        if start.is_none() {
            self.hits.push(DiagHit::error("start", Reason::Missing, self.src));
        }
        if end.is_none() {
            self.hits.push(DiagHit::error("end", Reason::Missing, self.src));
        }
        let kind = match sp.get("kind") {
            None => SpanKind::Unspecified,
            Some(Value::Number(n)) => n.as_i64().and_then(SpanKind::from_number).unwrap_or(SpanKind::Unspecified),
            Some(Value::String(s)) => parse_kind(s, &[]).unwrap_or(SpanKind::Unspecified),
            Some(_) => SpanKind::Unspecified,
        };
        let status = match sp.pointer("/status/code") {
            Some(Value::Number(n)) => n.as_i64().and_then(StatusCode::from_number).unwrap_or_default(),
            Some(Value::String(s)) => parse_status(s, &[]).unwrap_or_default(),
            _ => StatusCode::Unset,
        };
        let events = arr(sp, "events")
            .iter()
            .map(|e| Event {
                time_ns: self.u64_of("event time", e.get("timeUnixNano")).unwrap_or(0),
                name: e.get("name").and_then(Value::as_str).unwrap_or("").into(),
                attrs: e.get("attributes").map(attributes).unwrap_or_default(),
            })
            .collect();
        let links = arr(sp, "links")
            .iter()
            .filter_map(|l| {
                let t = self.id("link trace id", l.get("traceId"), 16).ok().flatten()?;
                let s = self.id("link span id", l.get("spanId"), 8).ok().flatten()?;
                Some(Link { trace_id: TraceId::from_slice(&t)?, span_id: SpanId::from_slice(&s)?, attrs: l.get("attributes").map(attributes).unwrap_or_default() })
            })
            .collect();
        Some(SpanRec {
            trace_id: Some(TraceId::from_slice(&trace?)?),
            span_id: Some(SpanId::from_slice(&span?)?),
            parent: parent.and_then(|p| SpanId::from_slice(&p)),
            name: name?.to_string(),
            kind,
            start_ns: Some(start?),
            end_ns: Some(end?),
            status,
            status_message: sp.pointer("/status/message").and_then(Value::as_str).unwrap_or("").into(),
            service: service.into(),
            scope: scope.into(),
            attrs: sp.get("attributes").map(attributes).unwrap_or_default(),
            resource: resource.clone(),
            events,
            links,
            src: self.src,
        })
    }

    fn log(&mut self, lr: &Value, service: &str, resource: &Attrs) -> Option<LogRec> {
        let time = self.u64_of("time", lr.get("timeUnixNano")).filter(|t| *t > 0).or_else(|| self.u64_of("time", lr.get("observedTimeUnixNano")).filter(|t| *t > 0));
        if time.is_none() {
            self.hits.push(DiagHit::error("time", Reason::Missing, self.src));
        }
        let body = lr.get("body").map(any_value);
        if body.is_none() {
            self.hits.push(DiagHit::error("body", Reason::Missing, self.src));
        }
        let trace_id = self.id("trace id", lr.get("traceId"), 16).ok().flatten().and_then(|b| TraceId::from_slice(&b));
        let span_id = self.id("span id", lr.get("spanId"), 8).ok().flatten().and_then(|b| SpanId::from_slice(&b));
        Some(LogRec {
            time_ns: time?,
            severity: lr.get("severityNumber").and_then(Value::as_u64).filter(|n| (1..=24).contains(n)).map(|n| Severity(n as u8)).unwrap_or_default(),
            severity_text: lr.get("severityText").and_then(Value::as_str).unwrap_or("").into(),
            body: body?.to_string(),
            trace_id,
            span_id,
            service: service.into(),
            attrs: lr.get("attributes").map(attributes).unwrap_or_default(),
            resource: resource.clone(),
            src: self.src,
        })
    }
}
