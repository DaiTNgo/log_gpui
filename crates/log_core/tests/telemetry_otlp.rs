//! The built-in OTLP JSON Lines reader (spec `telemetry-mapping`).

use log_core::telemetry::convert::Reason;
use log_core::telemetry::diag::Level;
use log_core::telemetry::model::*;
use log_core::telemetry::otlp;

fn sample() -> Vec<String> {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/otlp/sample.jsonl")).unwrap().lines().map(str::to_string).collect()
}

fn src(line: u64) -> Src {
    Src { file: 0, line }
}

#[test]
fn first_line_tells_otlp() {
    let lines = sample();
    assert!(lines.iter().all(|l| otlp::is_otlp_first_line(l)));
    assert!(otlp::is_otlp_first_line("\u{feff}{ \"resourceLogs\": []}"));
    assert!(!otlp::is_otlp_first_line(r#"{"time":"2026-01-01","msg":"x"}"#));
    assert!(!otlp::is_otlp_first_line("2026-01-01 INFO hello"));
}

#[test]
fn span_line_reads_whole() {
    let out = otlp::read(&sample()[0], src(0));
    assert!(out.hits.is_empty(), "{:?}", out.hits);
    let [Record::Span(s)] = out.records.as_slice() else { panic!("{:?}", out.records) };
    assert_eq!(s.trace_id.unwrap().to_string(), "5b8efff798038103d269b633813fc60c");
    assert_eq!(s.span_id.unwrap().to_string(), "eee19b7ec3c1b174");
    assert_eq!(s.parent, None);
    assert_eq!((s.name.as_str(), s.kind, s.status), ("POST /orders", SpanKind::Server, StatusCode::Error));
    assert_eq!(s.status_message, "payment timeout");
    assert_eq!(s.end_ns.unwrap() - s.start_ns.unwrap(), 412_000_000);
    assert_eq!((s.service.as_str(), s.scope.as_str()), ("checkout", "io.opentelemetry.http"));
    assert_eq!(attr(&s.attrs, "http.response.status_code"), Some(&AttrValue::Int(500)));
    assert_eq!(attr(&s.resource, "service.name"), Some(&AttrValue::Str("checkout".into())));
    assert_eq!(s.src, src(0));
}

#[test]
fn log_line_reads_with_its_span() {
    let out = otlp::read(&sample()[1], src(1));
    let [Record::Log(l)] = out.records.as_slice() else { panic!("{:?}", out.records) };
    assert_eq!(l.severity, Severity::ERROR);
    assert_eq!(l.body, "payment gateway timeout after 3 retries");
    assert_eq!(l.span_id.unwrap().to_string(), "eee19b7ec3c1b174");
    assert_eq!(attr(&l.attrs, "payment.provider"), Some(&AttrValue::Str("acme-pay".into())));
}

#[test]
fn metric_line_is_passed_over_without_error() {
    let out = otlp::read(&sample()[2], src(2));
    assert!(out.records.is_empty() && out.hits.is_empty());
}

#[test]
fn fixes_are_warnings() {
    let line = r#"{"resourceSpans":[{"scopeSpans":[{"spans":[{"traceId":"W47/95gDgQPSabYzgT/GDA==","spanId":"eee19b7ec3c1b174","parentSpanId":"0000000000000000","name":"a","startTimeUnixNano":1765900000000000000,"endTimeUnixNano":"1765900000000000001"}]}]}]}"#;
    let out = otlp::read(line, src(0));
    let [Record::Span(s)] = out.records.as_slice() else { panic!("{:?}", out.hits) };
    assert_eq!(s.trace_id.unwrap().to_string(), "5b8efff798038103d269b633813fc60c");
    assert_eq!(s.parent, None);
    assert_eq!(s.service, UNKNOWN_SERVICE);
    assert!(out.hits.iter().all(|h| h.level == Level::Warning));
    assert!(out.hits.iter().any(|h| h.reason == Reason::Base64Id && h.field == "trace id"));
    assert!(out.hits.iter().any(|h| h.reason == Reason::NumberNotString && h.field == "start"));
}

#[test]
fn broken_lines_are_counted() {
    assert_eq!(otlp::read("{not json", src(3)).hits[0].reason, Reason::NotJson);
    assert_eq!(otlp::read(r#"{"hello":1}"#, src(3)).hits[0].reason, Reason::NotOtlp);
    let no_id = r#"{"resourceSpans":[{"scopeSpans":[{"spans":[{"traceId":"5b8efff798038103d269b633813fc60c","name":"a","startTimeUnixNano":"1","endTimeUnixNano":"2"}]}]}]}"#;
    let out = otlp::read(no_id, src(4));
    assert!(out.records.is_empty());
    assert_eq!((out.hits[0].field, &out.hits[0].reason), ("span id", &Reason::Missing));
}

#[test]
fn read_span_finds_one_span_of_a_line() {
    let id = SpanId([0xee, 0xe1, 0x9b, 0x7e, 0xc3, 0xc1, 0xb1, 0x74]);
    assert_eq!(otlp::read_span(&sample()[0], src(0), id).unwrap().name, "POST /orders");
    assert!(otlp::read_span(&sample()[0], src(0), SpanId([1; 8])).is_none());
}
