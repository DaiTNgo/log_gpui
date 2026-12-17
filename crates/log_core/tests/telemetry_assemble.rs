//! The Assembler: joining span parts, trees, orphans, clock skew, logs on spans (spec `telemetry-mapping`).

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
