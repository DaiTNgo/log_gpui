//! The Telemetry Model of a Log Space (change `otel-viewer-tab`, tasks
//! 5.1–5.4), at the level of `Space` (no window): whether a Log Space has
//! telemetry, the model built in the background from OTLP lines and from a
//! Log Format's Telemetry Mapping (a Continuation Line with its Parent
//! Line), going from a line to its span, and a span read whole again.

use log_core::log_format::{FormatChoice, LogFormat};
use log_core::space_view::ParsedFile;
use log_core::telemetry::convert::TimeUnit;
use log_core::telemetry::mapping::*;
use log_core::telemetry::{Src, TraceId};
use log_nsh::otel::{self, Model, Phase};
use log_nsh::space::{Reading, Space, SpaceFile};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const OTLP: &str = r#"{"resourceSpans":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"checkout"}}]},"scopeSpans":[{"scope":{"name":"http"},"spans":[{"traceId":"5b8efff798038103d269b633813fc60c","spanId":"eee19b7ec3c1b174","parentSpanId":"","name":"POST /orders","kind":2,"startTimeUnixNano":"1765900000000000000","endTimeUnixNano":"1765900000412000000","attributes":[{"key":"http.response.status_code","value":{"intValue":"500"}}],"status":{"code":2,"message":"payment timeout"}},{"traceId":"5b8efff798038103d269b633813fc60c","spanId":"aaa19b7ec3c1b174","parentSpanId":"eee19b7ec3c1b174","name":"charge","kind":3,"startTimeUnixNano":"1765900000100000000","endTimeUnixNano":"1765900000400000000"}]}]}]}
{"resourceLogs":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"checkout"}}]},"scopeLogs":[{"logRecords":[{"timeUnixNano":"1765900000200000000","severityNumber":17,"body":{"stringValue":"payment slow"},"traceId":"5b8efff798038103d269b633813fc60c","spanId":"aaa19b7ec3c1b174"}]}]}]}
"#;

const TRACE: &str = "5b8efff798038103d269b633813fc60c";

const PLAIN: &str = "\
2026-12-08 10:00:01.000 INFO 42 checkout.Api order placed
2026-12-08 10:00:05.000 ERROR 42 checkout.Api order failed
";

/// A team's own lines: a span line, a log line with a stack trace under it.
const OWN: &str = "\
2026-12-08 10:00:01.000 span 5b8efff798038103d269b633813fc60c eee19b7ec3c1b174 1765900000000 412ms POST /orders
2026-12-08 10:00:01.100 log 5b8efff798038103d269b633813fc60c eee19b7ec3c1b174 1765900000100 0 payment failed
    at Payment.charge(Payment.java:42)
    at Orders.place(Orders.java:7)
2026-12-08 10:00:02.000 other - - 0 0 nothing to see
";

fn trace_id() -> TraceId {
    let bytes: Vec<u8> = (0..16).map(|i| u8::from_str_radix(&TRACE[i * 2..i * 2 + 2], 16).unwrap()).collect();
    TraceId::from_slice(&bytes).unwrap()
}

fn col(name: &str) -> Source {
    Source::Column { name: name.into() }
}

fn bind(target: Target, source: Source, convert: Convert) -> Binding {
    Binding { target, source, convert }
}

fn own_format() -> LogFormat {
    let spec = ColumnsSpec {
        rules: vec![
            Rule { when: Some(Cond { column: "event".into(), op: CondOp::Eq, value: "span".into() }), record: RecordKind::Span },
            Rule { when: Some(Cond { column: "event".into(), op: CondOp::Eq, value: "log".into() }), record: RecordKind::Log },
        ],
        span: vec![
            bind(Target::TraceId, col("trace"), Convert::Id),
            bind(Target::SpanId, col("span"), Convert::Id),
            bind(Target::Name, col("name"), Convert::Text),
            bind(Target::Start, col("ts"), Convert::Time { unit: Some(TimeUnit::Ms) }),
            bind(Target::Duration, col("dur"), Convert::Duration { unit: None }),
            bind(Target::Service, Source::Const { value: "checkout".into() }, Convert::Text),
        ],
        log: vec![
            bind(Target::TraceId, col("trace"), Convert::Id),
            bind(Target::SpanId, col("span"), Convert::Id),
            bind(Target::Time, col("ts"), Convert::Time { unit: Some(TimeUnit::Ms) }),
            bind(Target::Body, col("name"), Convert::Text),
        ],
        enums: vec![],
    };
    LogFormat {
        id: "fmt-own".into(),
        name: "own".into(),
        template: "%{TIMESTAMP:timestamp} %{NOTSPACE:event} %{NOTSPACE:trace} %{NOTSPACE:span} %{INT:ts} %{NOTSPACE:dur} %{GREEDY:name}".into(),
        globs: vec!["own*.log".into()],
        telemetry: Some(TelemetrySpec::Columns(spec)),
    }
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("log_nsh_otel_model_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A Log Space of one file of `text`, read with Auto-detect.
fn held(name: &str, text: &str) -> Arc<Space> {
    let f = SpaceFile::read(name.into(), name.into(), ParsedFile::from_text(text));
    Arc::new(Space::of_read(name.into(), vec![f], Reading::default(), 4, 2))
}

/// A Log Space of `own.log`, read with the team's Log Format.
fn own_space(tag: &str) -> Arc<Space> {
    let path = scratch(tag).join("own.log");
    std::fs::write(&path, OWN).unwrap();
    let lib = vec![own_format()];
    let mut chosen = BTreeMap::new();
    chosen.insert(0, FormatChoice::Format("fmt-own".into()));
    Arc::new(Space::open_in_with(&lib, "own".into(), &[path], &[], Some(FormatChoice::Format("fmt-own".into())), &chosen, 4, 2).unwrap())
}

fn ready(model: &Model) {
    let t = Instant::now();
    while model.progress().phase != Phase::Ready {
        assert!(t.elapsed() < Duration::from_secs(20), "the model is still being built: {:?}", model.progress());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_log_space_has_telemetry_by_its_first_line_or_its_log_format() {
    assert!(otel::has_telemetry(&held("spans.jsonl", OTLP)), "the first line is OTLP");
    assert!(!otel::has_telemetry(&held("app.log", PLAIN)), "plain lines, no Telemetry Mapping");
    assert!(!otel::has_telemetry(&held("empty.log", "")), "no line yet");
    assert!(!otel::has_telemetry(&held("blank.log", "\n\n")), "no non-blank line yet");
    assert!(otel::has_telemetry(&held("lead.jsonl", &format!("\n  \n{OTLP}"))), "blank lines before the first one");
    assert!(otel::has_telemetry(&own_space("has")), "its Log Format has a Telemetry Mapping");
}

#[test]
fn otlp_lines_are_built_into_the_model_in_the_background() {
    let space = held("spans.jsonl", OTLP);
    let model = Model::start(space.clone(), false);
    ready(&model);
    let p = model.progress();
    assert_eq!((p.lines_read, p.lines_total), (2, 2));
    let sums = model.summaries();
    assert_eq!(sums.len(), 1, "{sums:?}");
    assert_eq!(sums[0].trace_id, trace_id());
    assert_eq!(sums[0].span_count, 2);
    assert_eq!(&*sums[0].root_name, "POST /orders");
    assert_eq!(sums[0].error_count, 1);
    assert_eq!(model.span_count(), 2);
    assert!(model.diagnostics().is_empty(), "{:?}", model.diagnostics());

    // From a line of the Main View to its trace and span.
    let key = model.lookup(Src { file: 0, line: 1 }).expect("the log line");
    assert_eq!(key.trace_id, trace_id());
    assert_eq!(otel::src_of(&space, 1), Some(Src { file: 0, line: 1 }));
    assert_eq!(otel::row_of(&space, Src { file: 0, line: 0 }), Some(0));

    let tree = model.trace(trace_id()).unwrap();
    assert_eq!(tree.rows.len(), 2);
    assert_eq!(tree.rows.iter().map(|r| r.logs.len()).sum::<usize>(), 1, "the log is on its span");
}

#[test]
fn a_chosen_span_is_read_whole_again_and_kept_for_its_trace() {
    let model = Model::start(held("spans.jsonl", OTLP), false);
    ready(&model);
    let tree = model.trace(trace_id()).unwrap();
    let root = tree.rows.iter().find(|r| &*r.span.name == "POST /orders").unwrap();
    let whole = model.full_span(trace_id(), &root.span).expect("read again from its line");
    assert_eq!(whole.status_message, "payment timeout");
    assert!(whole.attrs.iter().any(|(k, _)| k == "http.response.status_code"), "{:?}", whole.attrs);
    let again = model.full_span(trace_id(), &root.span).unwrap();
    assert!(Arc::ptr_eq(&whole, &again), "kept, not read again");
    let log = model.full_log(Src { file: 0, line: 1 }).expect("the log line read whole");
    assert_eq!(log.body, "payment slow");
}

#[test]
fn a_log_formats_mapping_reads_a_continuation_line_with_its_parent() {
    let space = own_space("columns");
    let model = Model::start(space, false);
    ready(&model);
    let sums = model.summaries();
    assert_eq!(sums.len(), 1, "{sums:?} {:?}", model.diagnostics());
    assert_eq!(sums[0].span_count, 1);
    assert_eq!(sums[0].duration_ns(), 412_000_000);
    // The log line and its stack trace are one record, read from the Parent Line.
    let key = model.lookup(Src { file: 0, line: 1 }).expect("the log line");
    assert_eq!(key.trace_id, trace_id());
    assert_eq!(model.lookup(Src { file: 0, line: 2 }), None, "a Continuation Line is its Parent Line's");
    let log = model.full_log(Src { file: 0, line: 1 }).unwrap();
    assert!(log.body.starts_with("payment failed"), "{}", log.body);
    assert!(log.body.contains("Payment.charge"), "the Continuation Lines go with it: {}", log.body);
    let p = model.progress();
    assert_eq!((p.lines_read, p.lines_total), (5, 5));
}

#[test]
fn a_build_of_another_lineage_is_not_followed() {
    let model = Model::start(held("spans.jsonl", OTLP), false);
    assert!(!model.follow(held("spans.jsonl", OTLP)), "read again from scratch: a new model");
    ready(&model);
}
