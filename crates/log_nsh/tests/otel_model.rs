//! The Telemetry Model of a Log Space (change `otel-viewer-tab`, tasks
//! 5.1–5.4), at the level of `Space` (no window): whether a Log Space has
//! telemetry, the model built in the background from OTLP lines and from a
//! Log Format's Telemetry Mapping (a Continuation Line with its Parent
//! Line), going from a line to its span, and a span read whole again.
//!
//! Change `reader-plugins`, task 6.5: the model's Assembler thread publishes
//! a snapshot the tab reads; it is right after many batches, a sort asked
//! for gives a new one, and a Live Log Space adds spans to the chosen trace
//! without losing it.

use log_core::log_format::{FormatChoice, LogFormat};
use log_core::space_view::ParsedFile;
use log_core::telemetry::convert::TimeUnit;
use log_core::telemetry::mapping::*;
use log_core::telemetry::{Src, TraceId};
use log_nsh::otel::{self, ListFilter, ListView, Model, Phase, Snapshot, SortBy};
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

/// The first snapshot `ok` holds for (the Assembler thread answers asks on its own time).
fn snapshot_when(model: &Model, what: &str, ok: impl Fn(&Snapshot) -> bool) -> Arc<Snapshot> {
    let t = Instant::now();
    loop {
        let s = model.snapshot();
        if ok(&s) {
            return s;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "no snapshot with {what}: version {}, {} traces", s.version, s.trace_count);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// An OTLP line of one span: ids are numbers, written as hex.
fn span_line(trace: u32, span: u32, parent: Option<u32>, name: &str, start_ms: u64, end_ms: u64, error: bool) -> String {
    let parent = parent.map_or(String::new(), |p| format!("{:016x}", p + 1));
    let status = if error { r#","status":{"code":2}"# } else { "" };
    format!(
        r#"{{"resourceSpans":[{{"resource":{{"attributes":[{{"key":"service.name","value":{{"stringValue":"svc"}}}}]}},"scopeSpans":[{{"spans":[{{"traceId":"{:032x}","spanId":"{:016x}","parentSpanId":"{parent}","name":"{name}","kind":2,"startTimeUnixNano":"{}","endTimeUnixNano":"{}"{status}}}]}}]}}]}}"#,
        trace + 1,
        span + 1,
        1_765_900_000_000_000_000u64 + start_ms * 1_000_000,
        1_765_900_000_000_000_000u64 + end_ms * 1_000_000,
    )
}

fn trace_no(n: u32) -> TraceId {
    let mut b = [0u8; 16];
    b[12..].copy_from_slice(&(n + 1).to_be_bytes());
    TraceId(b)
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

    model.choose(Some(trace_id()));
    let tree = snapshot_when(&model, "the chosen trace's tree", |s| s.tree.is_some()).tree_of(trace_id()).unwrap();
    assert_eq!(tree.rows.len(), 2);
    assert_eq!(tree.rows.iter().map(|r| r.logs.len()).sum::<usize>(), 1, "the log is on its span");
}

#[test]
fn a_chosen_span_is_read_whole_again_and_kept_for_its_trace() {
    let model = Model::start(held("spans.jsonl", OTLP), false);
    ready(&model);
    model.choose(Some(trace_id()));
    let tree = snapshot_when(&model, "the chosen trace's tree", |s| s.tree.is_some()).tree_of(trace_id()).unwrap();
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
    // Its Continuation Lines are lines of the same record: they find it too (design decision 6).
    assert_eq!(model.lookup(Src { file: 0, line: 2 }), Some(key));
    assert_eq!(model.lookup(Src { file: 0, line: 3 }), Some(key));
    assert_eq!(model.lookup(Src { file: 0, line: 4 }), None, "a line mapped to nothing");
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

#[test]
fn the_snapshot_is_right_after_many_batches() {
    // 3 000 lines: three OTLP batches; 300 traces of 10 spans, every third with an error.
    let mut text = String::new();
    for t in 0..300u32 {
        for k in 0..10u32 {
            let id = t * 10 + k;
            let parent = (k > 0).then_some(t * 10);
            let start = (t as u64) * 7 % 1000 * 10 + k as u64;
            text.push_str(&span_line(t, id, parent, &format!("op {t}"), start, start + 5 + (t as u64 % 13), k == 3 && t % 3 == 0));
            text.push('\n');
        }
    }
    let model = Model::start(held("many.jsonl", &text), false);
    ready(&model);
    let s = model.snapshot();
    assert_eq!((s.trace_count, s.span_count, s.len()), (300, 3000, 300));
    assert!(s.diagnostics.is_empty(), "{:?}", s.diagnostics);
    // The list as the tab asks by default: oldest first.
    let starts: Vec<u64> = s.visible().map(|t| t.start_ns).collect();
    assert!(starts.windows(2).all(|w| w[0] <= w[1]), "sorted by start");
    let errors = s.visible().filter(|t| t.error_count > 0).count();
    assert_eq!(errors, 100);
    assert!(s.visible().all(|t| t.span_count == 10 && &*t.root_name == format!("op {}", u32::from_be_bytes(t.trace_id.0[12..].try_into().unwrap()) - 1)));
    // Every line goes back to its span.
    let key = s.lookup(Src { file: 0, line: 2_345 }).expect("a span's line");
    assert_eq!(key.trace_id, trace_no(234));
}

#[test]
fn asking_for_another_sort_or_filter_gives_a_new_snapshot() {
    let text: String = [
        span_line(0, 0, None, "quick", 0, 10, false),
        span_line(1, 1, None, "slow", 5, 500, false),
        span_line(2, 2, None, "failing", 8, 50, true),
    ]
    .join("\n");
    let model = Model::start(held("sort.jsonl", &text), false);
    ready(&model);
    let names = |s: &Snapshot| s.visible().map(|t| t.root_name.to_string()).collect::<Vec<_>>();
    let before = model.snapshot();
    assert_eq!(names(&before), ["quick", "slow", "failing"]);

    model.set_view(ListView { sort: SortBy::Duration, filter: ListFilter::default() });
    let by_duration = snapshot_when(&model, "the Duration sort", |s| s.view.sort == SortBy::Duration);
    assert!(by_duration.version > before.version);
    assert_eq!(names(&by_duration), ["slow", "failing", "quick"]);
    assert_eq!(names(&before), ["quick", "slow", "failing"], "a snapshot taken stays as it was");

    model.set_view(ListView { sort: SortBy::Errors, filter: ListFilter { text: String::new(), errors_only: true } });
    let errors_only = snapshot_when(&model, "errors only", |s| s.view.filter.errors_only);
    assert_eq!(names(&errors_only), ["failing"]);
    assert_eq!(errors_only.trace_count, 3, "the filter hides traces, it does not drop them");

    // The same ask again: nothing new to publish.
    let v = model.snapshot().version;
    model.set_view(ListView { sort: SortBy::Errors, filter: ListFilter { text: String::new(), errors_only: true } });
    std::thread::sleep(otel::PUBLISH_EVERY * 2);
    assert_eq!(model.snapshot().version, v);
}

#[test]
fn live_adds_spans_to_the_chosen_trace_without_losing_it() {
    use log_core::index::BytesSource;
    use log_core::index::file::IndexedFile;
    let first = [span_line(7, 0, None, "POST /orders", 0, 400, false), span_line(7, 1, Some(0), "charge", 100, 300, false), span_line(8, 2, None, "other", 0, 5, false)];
    // In a Live Log Space the last line waits for the next: it may still be being written.
    let text = format!("{}\n{}\n{}\n", first[0], first[1], first[2]);
    let bytes = Arc::new(BytesSource::new(text.into_bytes()));
    let parsed = ParsedFile::from_indexed(IndexedFile::index_now(bytes.clone(), Default::default()).unwrap());
    let space = Arc::new(Space::of_read("live".into(), vec![SpaceFile::read("live.jsonl".into(), "live.jsonl".into(), parsed.clone())], Reading::default(), 4, 2));
    let model = Model::start(space.clone(), true);
    ready(&model);
    let chosen = trace_no(7);
    model.choose(Some(chosen));
    let s = snapshot_when(&model, "the chosen trace's tree", |s| s.tree.is_some());
    let tree = s.tree_of(chosen).unwrap();
    assert_eq!(tree.rows.len(), 2);
    let charge = tree.rows.iter().find(|r| &*r.span.name == "charge").unwrap().span.span_id;

    // A Live batch: a span of the chosen trace, and a line still being written.
    let had = vec![parsed.len()];
    bytes.append(format!("{}\n{}\n", span_line(7, 3, Some(0), "refund", 310, 390, true), span_line(9, 4, None, "later", 0, 1, false)).as_bytes());
    parsed.indexed.as_ref().unwrap().extend().unwrap();
    let grown = Arc::new(space.appended(&had).expect("the lines appended"));
    assert!(model.follow(grown), "the same lineage");
    let s = snapshot_when(&model, "the new span in the chosen trace", |s| s.tree.as_ref().is_some_and(|t| t.rows.len() == 3));
    assert_eq!(s.chosen, Some(chosen), "the chosen trace is kept");
    let tree = s.tree_of(chosen).unwrap();
    assert!(tree.rows.iter().any(|r| r.span.span_id == charge), "the span chosen before is still there");
    assert!(tree.rows.iter().any(|r| &*r.span.name == "refund"));
    let sum = s.visible().find(|t| t.trace_id == chosen).unwrap();
    assert_eq!((sum.span_count, sum.error_count), (3, 1), "its summary was made again");
}
