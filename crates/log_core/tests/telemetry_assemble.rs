//! The Assembler: joining span parts, trees, orphans, clock skew, logs on
//! spans (spec `telemetry-mapping`); batches of light records with their
//! lines, records of several lines, required fields (change `reader-plugins`,
//! tasks 2.4 and 5.4).

use log_core::telemetry::assemble::*;
use log_core::telemetry::convert::Reason;
use log_core::telemetry::diag::{DiagHit, Level};
use log_core::telemetry::model::*;

const T: TraceId = TraceId([0x5b; 16]);

fn sid(n: u8) -> SpanId {
    SpanId([n; 8])
}

fn src(line: u64) -> Src {
    Src { file: 0, line }
}

fn span(id: u8, parent: Option<u8>, name: &str, start: u64, end: u64, line: u64) -> SpanRec {
    SpanRec {
        trace_id: Some(T),
        span_id: Some(sid(id)),
        parent: parent.map(sid),
        name: name.into(),
        start_ns: Some(start),
        end_ns: Some(end),
        service: "checkout".into(),
        src: src(line),
        ..Default::default()
    }
}

fn names(tree: &TraceTree) -> Vec<(usize, String)> {
    tree.rows.iter().map(|r| (r.depth, r.span.name.to_string())).collect()
}

#[test]
fn end_before_start_joins_into_one_span() {
    let mut a = Assembler::new();
    let mut end = span(1, None, "", 0, 412, 10);
    end.start_ns = None;
    end.status = StatusCode::Error;
    a.push(Record::SpanEnd(end));
    let mut start = span(1, None, "POST /orders", 100, 0, 40);
    start.end_ns = None;
    a.push(Record::SpanStart(start));
    let tree = a.trace(T).unwrap();
    assert_eq!(tree.rows.len(), 1);
    let r = &tree.rows[0];
    assert_eq!((r.start_ns, r.end_ns, r.span.src, r.span.end_src), (100, 412, src(40), Some(src(10))));
    assert_eq!((&*r.span.name, r.span.status), ("POST /orders", StatusCode::Error));
    assert!(a.diagnostics().is_empty());
}

#[test]
fn open_span_then_closed() {
    let mut a = Assembler::new();
    let mut start = span(1, None, "job", 100, 0, 0);
    start.end_ns = None;
    a.push(Record::SpanStart(start));
    a.push(Record::Log(LogRec { time_ns: 900, trace_id: Some(TraceId([9; 16])), body: "later".into(), src: src(1), ..Default::default() }));
    let tree = a.trace(T).unwrap();
    assert!(tree.rows[0].open);
    assert_eq!(tree.rows[0].end_ns, 900);
    let mut end = span(1, None, "job", 0, 500, 2);
    end.start_ns = None;
    a.push(Record::SpanEnd(end));
    let tree = a.trace(T).unwrap();
    assert!(!tree.rows[0].open);
    assert_eq!(tree.rows[0].end_ns, 500);
}

#[test]
fn span_end_alone_is_reported() {
    let mut a = Assembler::new();
    let mut end = span(1, None, "x", 0, 412, 5);
    end.start_ns = None;
    a.push(Record::SpanEnd(end));
    let d = a.diagnostics();
    assert_eq!((d[0].field, &d[0].reason, d[0].first), ("start", &Reason::NoStart, src(5)));
}

#[test]
fn missing_root_gets_a_stand_in_and_orphans_a_group() {
    let mut a = Assembler::new();
    a.push(Record::Span(span(1, Some(0xff), "a", 10, 20, 0)));
    a.push(Record::Span(span(2, Some(0xff), "b", 5, 30, 1)));
    let tree = a.trace(T).unwrap();
    assert_eq!(names(&tree), vec![(0, VIRTUAL_ROOT_NAME.into()), (0, ORPHAN_GROUP_NAME.into()), (1, "b".into()), (1, "a".into())]);
    assert_eq!(tree.rows[0].kind, NodeKind::VirtualRoot);
    assert_eq!((tree.rows[0].start_ns, tree.rows[0].end_ns), (5, 30));
    let s = &a.summaries()[0];
    assert!(!s.has_root);
    assert_eq!(&*s.root_name, "b");
}

#[test]
fn tree_in_start_order_with_clock_skew() {
    let mut a = Assembler::new();
    a.push(Record::Span(span(3, Some(1), "child-late", 300, 350, 2)));
    a.push(Record::Span(span(2, Some(1), "child-early", 50, 120, 1)));
    a.push(Record::Span(span(1, None, "root", 100, 400, 0)));
    a.push(Record::Span(span(4, Some(2), "grandchild", 60, 70, 3)));
    let tree = a.trace(T).unwrap();
    assert_eq!(names(&tree), vec![(0, "root".into()), (1, "child-early".into()), (2, "grandchild".into()), (1, "child-late".into())]);
    let skew: Vec<bool> = tree.rows.iter().map(|r| r.clock_skew).collect();
    assert_eq!(skew, vec![false, true, false, false]);
    assert!(tree.rows[0].has_children && !tree.rows[2].has_children);
}

#[test]
fn order_of_records_does_not_matter() {
    let recs = vec![
        Record::Span(span(1, None, "root", 100, 400, 0)),
        Record::Span(span(2, Some(1), "a", 150, 200, 1)),
        Record::Span(span(3, Some(2), "b", 160, 170, 2)),
        Record::Span(span(4, Some(9), "lost", 180, 190, 3)),
        Record::Log(LogRec { time_ns: 165, trace_id: Some(T), span_id: Some(sid(3)), src: src(4), ..Default::default() }),
    ];
    let mut a1 = Assembler::new();
    recs.iter().cloned().for_each(|r| a1.push(r));
    let mut a2 = Assembler::new();
    recs.iter().rev().cloned().for_each(|r| a2.push(r));
    assert_eq!(*a1.trace(T).unwrap(), *a2.trace(T).unwrap());
    assert_eq!(a1.summaries(), a2.summaries());
}

#[test]
fn logs_from_another_file_go_on_their_span() {
    let mut a = Assembler::new();
    a.push(Record::Span(span(1, None, "POST /orders", 100, 500, 0)));
    let other_file = Src { file: 1, line: 33 };
    a.push(Record::Log(LogRec { time_ns: 380, trace_id: Some(T), span_id: Some(sid(1)), severity: Severity::ERROR, src: other_file, ..Default::default() }));
    a.push(Record::Log(LogRec { time_ns: 120, trace_id: Some(T), src: Src { file: 1, line: 2 }, ..Default::default() }));
    let tree = a.trace(T).unwrap();
    assert_eq!(tree.rows[0].logs.len(), 1);
    assert_eq!(tree.rows[0].logs[0].src, other_file);
    assert_eq!(tree.logs.len(), 1);
    assert_eq!(a.lookup(other_file), Some(SpanKey { trace_id: T, span_id: Some(sid(1)) }));
    assert_eq!(a.lookup(src(0)), Some(SpanKey { trace_id: T, span_id: Some(sid(1)) }));
}

#[test]
fn summary_counts_spans_and_errors() {
    let mut a = Assembler::new();
    a.push(Record::Span(span(1, None, "root", 100, 400, 0)));
    let mut bad = span(2, Some(1), "pay", 150, 380, 1);
    bad.status = StatusCode::Error;
    a.push(Record::Span(bad));
    // A trace made only of logs is no trace of the list.
    a.push(Record::Log(LogRec { time_ns: 1, trace_id: Some(TraceId([1; 16])), src: src(9), ..Default::default() }));
    let s = a.summaries();
    assert_eq!(s.len(), 1);
    assert_eq!((&*s[0].root_name, s[0].has_root, s[0].span_count, s[0].error_count, s[0].duration_ns()), ("root", true, 2, 1, 300));
}

#[test]
fn parent_cycle_still_shows_every_span() {
    let mut a = Assembler::new();
    a.push(Record::Span(span(1, Some(2), "a", 10, 20, 0)));
    a.push(Record::Span(span(2, Some(1), "b", 11, 19, 1)));
    let tree = a.trace(T).unwrap();
    let shown: Vec<_> = tree.rows.iter().filter(|r| r.kind == NodeKind::Span).count().to_string().into_bytes();
    assert_eq!(shown, b"2");
}

#[test]
fn diagnostics_group_by_field_and_reason() {
    let mut a = Assembler::new();
    for line in [40, 7, 99] {
        a.note([DiagHit::error("trace id", Reason::NotId, src(line))]);
    }
    a.note([DiagHit::warning("trace id", Reason::Base64Id, src(3))]);
    let d = a.diagnostics();
    assert_eq!((d[0].to_string(), d[0].count, d[0].first), ("trace id: not hex/uuid/base64".to_string(), 3, src(7)));
    assert_eq!(a.diagnostic_count(Level::Warning), 1);
}

/// A batch of one file's light records, as any reader gives it.
fn light(lines: Lines, part: SpanPart, id: u8, parent: Option<u8>, name: u32, start: Option<u64>, end: Option<u64>) -> LightSpan {
    LightSpan { lines, part, trace_id: T, span_id: sid(id), parent: parent.map(sid), name, service: 1, kind: SpanKind::Server, status: StatusCode::Unset, start_ns: start, end_ns: end }
}

fn strings() -> Vec<String> {
    vec!["POST /orders".into(), "checkout".into(), "".into()]
}

fn key(id: u8) -> Option<SpanKey> {
    Some(SpanKey { trace_id: T, span_id: Some(sid(id)) })
}

#[test]
fn a_chunked_record_of_three_lines_is_found_from_each() {
    let mut a = Assembler::new();
    let out = ReadOut { spans: vec![light(Lines { first: 10, count: 3 }, SpanPart::Whole, 1, None, 0, Some(100), Some(400))], strings: strings(), ..Default::default() };
    a.push_batch(0, out);
    for line in [10, 11, 12] {
        assert_eq!(a.lookup(src(line)), key(1), "line {line}");
    }
    assert_eq!(a.lookup(src(9)), None);
    assert_eq!(a.lookup(src(13)), None);
    assert_eq!(a.lookup(Src { file: 1, line: 11 }), None, "another file");
    // The lookup handed to another thread finds it too.
    let shared = a.src_lookup();
    assert_eq!(shared.lookup(src(12)), key(1));
    assert_eq!(shared.lines_of(src(11)), Some(Lines { first: 10, count: 3 }));
    let tree = a.trace(T).unwrap();
    let r = &tree.rows[0];
    assert_eq!((&*r.span.name, &*r.span.service, r.span.src, r.span.src_count, r.span.end_src), ("POST /orders", "checkout", src(10), 3, None));
}

#[test]
fn span_start_and_span_end_on_two_ranges_join() {
    let mut a = Assembler::new();
    // The end comes first (another batch), as a Live file may give it.
    let end = ReadOut { spans: vec![light(Lines { first: 40, count: 3 }, SpanPart::End, 1, None, 2, None, Some(412))], strings: strings(), ..Default::default() };
    a.push_batch(0, end);
    assert_eq!(a.diagnostic_count(Level::Error), 1, "a Span End with no Span Start yet");
    let start = ReadOut { spans: vec![light(Lines { first: 20, count: 2 }, SpanPart::Start, 1, None, 0, Some(100), None)], strings: strings(), ..Default::default() };
    a.push_batch(0, start);
    assert!(a.diagnostics().is_empty(), "{:?}", a.diagnostics());
    let tree = a.trace(T).unwrap();
    assert_eq!(tree.rows.len(), 1);
    let r = &tree.rows[0];
    assert_eq!((r.start_ns, r.end_ns, &*r.span.name), (100, 412, "POST /orders"));
    assert_eq!((r.span.src, r.span.src_count, r.span.end_src, r.span.end_count), (src(20), 2, Some(src(40)), 3));
    for line in [20, 21, 40, 41, 42] {
        assert_eq!(a.lookup(src(line)), key(1), "line {line}");
    }
    for line in [19, 22, 39, 43] {
        assert_eq!(a.lookup(src(line)), None, "line {line}");
    }
}

#[test]
fn a_log_record_of_several_lines_goes_on_its_span() {
    let mut a = Assembler::new();
    let out = ReadOut {
        spans: vec![light(Lines::one(0), SpanPart::Whole, 1, None, 0, Some(100), Some(400))],
        logs: vec![LightLog { lines: Lines { first: 1, count: 4 }, time_ns: 150, severity: Severity::ERROR, trace_id: Some(T), span_id: Some(sid(1)), service: 1 }],
        strings: strings(),
        ..Default::default()
    };
    a.push_batch(0, out);
    assert_eq!(a.lookup(src(3)), key(1), "a Continuation Line of the log record");
    let tree = a.trace(T).unwrap();
    assert_eq!((tree.rows[0].logs[0].src, tree.rows[0].logs[0].count), (src(1), 4));
}

#[test]
fn a_record_missing_a_required_field_is_dropped_and_counted() {
    let mut a = Assembler::new();
    let mut no_span_id = light(Lines::one(7), SpanPart::Whole, 0, None, 0, Some(1), Some(2));
    no_span_id.span_id = NO_SPAN_ID;
    let no_name = light(Lines::one(8), SpanPart::Whole, 2, None, 2, Some(1), Some(2));
    let no_time = light(Lines::one(9), SpanPart::Start, 3, None, 0, None, None);
    let mut defaults = light(Lines { first: 11, count: 0 }, SpanPart::Whole, 4, None, 0, Some(1), Some(2));
    defaults.service = 2;
    defaults.kind = SpanKind::Internal;
    defaults.parent = Some(NO_SPAN_ID);
    let no_log_time = LightLog { lines: Lines::one(12), time_ns: 0, severity: Severity::INFO, trace_id: Some(T), span_id: None, service: 1 };
    let out = ReadOut { spans: vec![no_span_id, no_name, no_time, defaults], logs: vec![no_log_time], strings: strings(), ..Default::default() };
    a.push_batch(0, out);
    assert_eq!(a.span_count(), 1, "only the span with every required field");
    let d = a.diagnostics();
    let group = |field: &str| d.iter().find(|g| g.field == field).map(|g| (g.count, g.first.line, g.level, g.reason.clone()));
    assert_eq!(group("span id"), Some((1, 7, Level::Error, Reason::Missing)));
    assert_eq!(group("name"), Some((1, 8, Level::Error, Reason::Missing)));
    assert_eq!(group("start"), Some((1, 9, Level::Error, Reason::Missing)));
    assert_eq!(group("time"), Some((1, 12, Level::Error, Reason::Missing)));
    // The optional fields left out take their defaults.
    let tree = a.trace(T).unwrap();
    let r = &tree.rows[0];
    assert_eq!((&*r.span.service, r.span.kind, r.span.parent, r.span.src_count), (UNKNOWN_SERVICE, SpanKind::Internal, None, 1));
}

#[test]
fn the_otlp_reader_gives_the_same_shape() {
    let line = r#"{"resourceSpans":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"checkout"}}]},"scopeSpans":[{"spans":[{"traceId":"5b5b5b5b5b5b5b5b5b5b5b5b5b5b5b5b","spanId":"0101010101010101","name":"GET /a","startTimeUnixNano":"100","endTimeUnixNano":"200"},{"traceId":"5b5b5b5b5b5b5b5b5b5b5b5b5b5b5b5b","spanId":"0202020202020202","parentSpanId":"0101010101010101","name":"GET /a","startTimeUnixNano":"120","endTimeUnixNano":"180"}]}]}]}"#;
    let out = log_core::telemetry::otlp::read_lines([(0, ""), (1, line)]);
    assert_eq!(out.spans.len(), 2);
    assert_eq!(out.strings.iter().filter(|s| *s == "GET /a").count(), 1, "a name once per batch: {:?}", out.strings);
    assert_eq!(out.spans[0].lines, Lines::one(1));
    let mut a = Assembler::new();
    a.push_batch(3, out);
    assert_eq!(a.lookup(Src { file: 3, line: 1 }).map(|k| k.trace_id), Some(T));
    assert_eq!(a.summaries()[0].span_count, 2);
}

#[test]
fn refresh_makes_again_only_the_summaries_of_changed_traces() {
    let mut a = Assembler::new();
    let other = TraceId([7; 16]);
    a.push(Record::Span(span(1, None, "root", 100, 400, 0)));
    let mut o = span(9, None, "other", 50, 60, 1);
    o.trace_id = Some(other);
    a.push(Record::Span(o));
    assert!(a.refresh());
    let before = a.summary_table();
    assert!(!a.refresh(), "nothing changed");
    a.push(Record::Span(span(2, Some(1), "child", 150, 500, 2)));
    assert!(a.refresh());
    let after = a.summary_table();
    let n = a.trace_number(T).unwrap() as usize;
    let m = a.trace_number(other).unwrap() as usize;
    assert_eq!(after.get(n).cloned().flatten().map(|s| (s.span_count, s.end_ns)), Some((2, 500)));
    assert_eq!(before.get(n).cloned().flatten().map(|s| s.span_count), Some(1), "a snapshot keeps what it had");
    assert_eq!(after.get(m), before.get(m));
    let mut table: Vec<TraceSummary> = after.iter().flatten().cloned().collect();
    let mut all = a.summaries();
    table.sort_by_key(|s| s.trace_id);
    all.sort_by_key(|s| s.trace_id);
    assert_eq!(table, all);
}

#[test]
fn an_open_span_ends_at_the_newest_time_in_its_summary() {
    let mut a = Assembler::new();
    let mut start = span(1, None, "job", 100, 0, 0);
    start.end_ns = None;
    a.push(Record::SpanStart(start));
    a.refresh();
    let n = a.trace_number(T).unwrap() as usize;
    assert_eq!(a.summary_table().get(n).cloned().flatten().map(|s| s.end_ns), Some(100));
    // A record of another trace brings a newer time: the open trace's summary moves.
    a.push(Record::Log(LogRec { time_ns: 900, trace_id: Some(TraceId([9; 16])), src: src(1), ..Default::default() }));
    assert!(a.refresh());
    assert_eq!(a.summary_table().get(n).cloned().flatten().map(|s| s.end_ns), Some(900));
}

/// 1 million spans: run by hand (`cargo test --test telemetry_assemble -- --ignored --nocapture`).
#[test]
#[ignore]
fn a_million_spans() {
    let t0 = std::time::Instant::now();
    let mut a = Assembler::new();
    for i in 0..1_000_000u64 {
        let trace = TraceId({
            let mut b = [0u8; 16];
            b[..8].copy_from_slice(&(i / 20).to_le_bytes());
            b
        });
        let mut id = [0u8; 8];
        id.copy_from_slice(&i.to_le_bytes());
        let parent = (i % 20 != 0).then(|| SpanId(((i / 20) * 20).to_le_bytes()));
        a.push(Record::Span(SpanRec {
            trace_id: Some(trace),
            span_id: Some(SpanId(id)),
            parent,
            name: format!("op {}", i % 50),
            start_ns: Some(i * 1000),
            end_ns: Some(i * 1000 + 500),
            service: format!("svc{}", i % 5),
            src: Src { file: 0, line: i },
            ..Default::default()
        }));
    }
    println!("push: {:?}, traces: {}", t0.elapsed(), a.summaries().len());
}
