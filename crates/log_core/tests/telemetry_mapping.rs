//! Telemetry Mapping: one line, as a Log Format split it, to records (spec `telemetry-mapping`).

use log_core::log_format::{LogFormat, LogFormatStore};
use log_core::telemetry::convert::{Reason, TimeUnit};
use log_core::telemetry::diag::Level;
use log_core::telemetry::mapping::*;
use log_core::telemetry::model::*;

fn col(name: &str) -> Source {
    Source::Column { name: name.into() }
}

fn bind(target: Target, source: Source, convert: Convert) -> Binding {
    Binding { target, source, convert }
}

/// A mapping for lines with columns `event`, `trace`, `span`, `parent`, `name`, `ts`, `dur`, `status`, `attrs`.
fn spec() -> ColumnsSpec {
    ColumnsSpec {
        rules: vec![
            Rule { when: Some(Cond { column: "event".into(), op: CondOp::Eq, value: "span".into() }), record: RecordKind::Span },
            Rule { when: Some(Cond { column: "event".into(), op: CondOp::Eq, value: "span.start".into() }), record: RecordKind::SpanStart },
            Rule { when: Some(Cond { column: "event".into(), op: CondOp::Glob, value: "span.e*".into() }), record: RecordKind::SpanEnd },
            Rule { when: None, record: RecordKind::Log },
        ],
        span: vec![
            bind(Target::TraceId, col("trace"), Convert::Id),
            bind(Target::SpanId, col("span"), Convert::Id),
            bind(Target::ParentSpanId, col("parent"), Convert::Id),
            bind(Target::Name, col("name"), Convert::Text),
            bind(Target::Start, col("ts"), Convert::Time { unit: None }),
            bind(Target::Duration, col("dur"), Convert::Duration { unit: None }),
            bind(Target::StatusCode, col("status"), Convert::Enum),
            bind(Target::Service, Source::Const { value: "checkout".into() }, Convert::Text),
            bind(Target::Attributes, col("attrs"), Convert::Kv),
        ],
        log: vec![bind(Target::TraceId, col("trace"), Convert::Id), bind(Target::SpanId, col("span"), Convert::Id)],
        enums: vec![],
    }
}

fn line<'a>(cols: &'a [(&'a str, &'a str)], cont: &'a [&'a str]) -> LineInput<'a> {
    LineInput { columns: cols, continuation: cont, source_file: "spans.log", src: Src { file: 0, line: 7 } }
}

const TRACE: &str = "5b8efff7-9803-8103-d269-b633813fc60c";

#[test]
fn span_line_and_log_line_in_one_file() {
    let s = spec();
    let span_cols = [("event", "span"), ("trace", TRACE), ("span", "eee19b7ec3c1b174"), ("name", "POST /orders"), ("ts", "1765900000000"), ("dur", "412ms"), ("status", "ERROR"), ("attrs", r#"http.method=POST http.route="/orders""#)];
    let out = map_line(&s, &line(&span_cols, &[]));
    assert!(out.hits.is_empty(), "{:?}", out.hits);
    let Record::Span(sp) = &out.records[0] else { panic!("{:?}", out.records) };
    assert_eq!(sp.trace_id.unwrap().to_string(), "5b8efff798038103d269b633813fc60c");
    assert_eq!(sp.start_ns, Some(1_765_900_000_000_000_000));
    assert_eq!(sp.end_ns, Some(1_765_900_000_412_000_000));
    assert_eq!(sp.status, StatusCode::Error);
    assert_eq!(sp.service, "checkout");
    assert_eq!(attr(&sp.attrs, "http.route"), Some(&AttrValue::Str("/orders".into())));
    assert_eq!(sp.parent, None);

    let log_cols = [("event", "info"), ("timestamp", "2025-12-16 15:46:40.380"), ("level", "WARN"), ("message", "retry 2/3"), ("trace", TRACE), ("span", "eee19b7ec3c1b174")];
    let out = map_line(&s, &line(&log_cols, &[]));
    let Record::Log(l) = &out.records[0] else { panic!("{:?}", out.records) };
    assert_eq!(l.severity, Severity::WARN);
    assert_eq!(l.body, "retry 2/3");
    assert_eq!(l.span_id.unwrap().to_string(), "eee19b7ec3c1b174");
    assert_eq!(l.service, UNKNOWN_SERVICE);
}

#[test]
fn continuation_lines_join_the_log_body() {
    let cols = [("event", "error"), ("timestamp", "2025-12-16 15:46:40.380"), ("message", "boom")];
    let cont = ["    at a()", "    at b()", "    at c()"];
    let out = map_line(&spec(), &line(&cols, &cont));
    assert_eq!(out.records.len(), 1);
    let Record::Log(l) = &out.records[0] else { panic!() };
    assert_eq!(l.body, "boom\n    at a()\n    at b()\n    at c()");
}

#[test]
fn no_rule_matches_is_skip() {
    let s = ColumnsSpec { rules: vec![Rule { when: Some(Cond { column: "event".into(), op: CondOp::Contains, value: "span".into() }), record: RecordKind::Span }], ..spec() };
    let out = map_line(&s, &line(&[("event", "info")], &[]));
    assert!(out.records.is_empty() && out.hits.is_empty());
    assert_eq!(classify(&ColumnsSpec::default(), &line(&[("event", "span")], &[])), RecordKind::Skip);
}

#[test]
fn span_without_span_id_is_dropped_and_counted() {
    let cols = [("event", "span"), ("trace", TRACE), ("span", ""), ("name", "x"), ("ts", "1765900000000"), ("dur", "1ms")];
    let out = map_line(&spec(), &line(&cols, &[]));
    assert!(out.records.is_empty());
    assert_eq!(out.hits.len(), 1);
    assert_eq!((out.hits[0].field, &out.hits[0].reason, out.hits[0].level), ("span id", &Reason::Missing, Level::Error));
    assert_eq!(out.hits[0].src.line, 7);
}

#[test]
fn unknown_status_keeps_the_span_unset() {
    let cols = [("event", "span"), ("trace", TRACE), ("span", "eee19b7ec3c1b174"), ("name", "x"), ("ts", "1765900000000"), ("dur", "1ms"), ("status", "WEIRD")];
    let out = map_line(&spec(), &line(&cols, &[]));
    let Record::Span(sp) = &out.records[0] else { panic!() };
    assert_eq!(sp.status, StatusCode::Unset);
    assert_eq!(out.hits[0].field, "status");
    assert_eq!(out.hits[0].reason, Reason::UnknownValue("WEIRD".into()));
}

#[test]
fn start_end_and_duration_any_two() {
    let mut s = spec();
    s.span.retain(|b| b.target != Target::Duration);
    s.span.push(bind(Target::End, col("end"), Convert::Time { unit: Some(TimeUnit::Ms) }));
    s.span.push(bind(Target::Duration, col("dur"), Convert::Duration { unit: Some(TimeUnit::Ms) }));
    let base = [("event", "span"), ("trace", TRACE), ("span", "eee19b7ec3c1b174"), ("name", "x")];
    let with = |extra: &[(&'static str, &'static str)]| {
        let mut c = base.to_vec();
        c.extend_from_slice(extra);
        map_line(&s, &line(&c, &[]))
    };
    // End and duration give the start.
    let out = with(&[("end", "1765900000412"), ("dur", "412")]);
    let Record::Span(sp) = &out.records[0] else { panic!("{:?}", out.hits) };
    assert_eq!(sp.start_ns, Some(1_765_900_000_000_000_000));
    // All three that disagree: start and end kept, a warning.
    let out = with(&[("ts", "1765900000000"), ("end", "1765900000412"), ("dur", "10")]);
    let Record::Span(sp) = &out.records[0] else { panic!() };
    assert_eq!(sp.end_ns, Some(1_765_900_000_412_000_000));
    assert_eq!(out.hits[0].reason, Reason::DurationMismatch);
    // Only a start: a whole span lacks its end.
    let out = with(&[("ts", "1765900000000")]);
    assert!(out.records.is_empty());
    assert_eq!(out.hits[0].field, "end");
}

#[test]
fn start_and_end_parts() {
    let cols = [("event", "span.start"), ("trace", TRACE), ("span", "eee19b7ec3c1b174"), ("name", "x"), ("ts", "1765900000000")];
    assert!(matches!(map_line(&spec(), &line(&cols, &[])).records[0], Record::SpanStart(_)));
    let mut s = spec();
    s.span.push(bind(Target::End, col("ts"), Convert::Time { unit: None }));
    s.span.retain(|b| b.target != Target::Start && b.target != Target::Duration);
    let cols = [("event", "span.end"), ("trace", TRACE), ("span", "eee19b7ec3c1b174"), ("ts", "1765900000412")];
    let out = map_line(&s, &line(&cols, &[]));
    let Record::SpanEnd(sp) = &out.records[0] else { panic!("{:?}", out.hits) };
    assert_eq!((sp.start_ns, sp.end_ns), (None, Some(1_765_900_000_412_000_000)));
}

#[test]
fn json_path_and_source_file_sources() {
    let mut s = spec();
    s.span.retain(|b| b.target != Target::Name && b.target != Target::Service);
    s.span.push(bind(Target::Name, Source::Json { column: "attrs".into(), path: "op.name".into() }, Convert::Text));
    s.span.push(bind(Target::Service, Source::SourceFile, Convert::Text));
    s.span.retain(|b| b.target != Target::Attributes);
    let cols = [("event", "span"), ("trace", TRACE), ("span", "eee19b7ec3c1b174"), ("ts", "1765900000000"), ("dur", "1ms"), ("attrs", r#"{"op":{"name":"GET /a"}}"#)];
    let out = map_line(&s, &line(&cols, &[]));
    let Record::Span(sp) = &out.records[0] else { panic!("{:?}", out.hits) };
    assert_eq!((sp.name.as_str(), sp.service.as_str()), ("GET /a", "spans.log"));
}

#[test]
fn base64_id_is_read_with_a_warning() {
    let cols = [("event", "span"), ("trace", "W47/95gDgQPSabYzgT/GDA=="), ("span", "eee19b7ec3c1b174"), ("name", "x"), ("ts", "1765900000000"), ("dur", "1ms")];
    let out = map_line(&spec(), &line(&cols, &[]));
    assert_eq!(out.records.len(), 1);
    assert_eq!((out.hits[0].field, &out.hits[0].reason, out.hits[0].level), ("trace id", &Reason::Base64Id, Level::Warning));
}

#[test]
fn mapping_round_trips_through_log_formats_json() {
    let f = LogFormat { id: "mine".into(), name: "Mine".into(), template: "%{GREEDY:message}".into(), globs: vec![], telemetry: Some(TelemetrySpec::Columns(spec())) };
    let json = serde_json::to_string(&LogFormatStore { formats: vec![f.clone()] }).unwrap();
    let back: LogFormatStore = serde_json::from_str(&json).unwrap();
    assert_eq!(back.formats[0], f);
}

#[test]
fn old_log_formats_json_without_telemetry_still_reads() {
    let old = r#"{"formats":[{"id":"a","name":"A","template":"%{GREEDY:message}","globs":["a*.log"]}]}"#;
    let store: LogFormatStore = serde_json::from_str(old).unwrap();
    assert_eq!(store.formats[0].telemetry, None);
    // And nothing new is written for a format without a mapping.
    assert!(!serde_json::to_string(&store).unwrap().contains("telemetry"));
}
