//! The Assembler: everything about telemetry that needs more than one line.
//! It joins Span Start and Span End, gathers spans into traces, builds the
//! span tree (a stand-in root when the root is missing, a group for spans
//! whose parent is not there, a mark for clock skew) and puts log records on
//! their spans. Records come in any order and a few at a time, as a Live
//! Log Space reads them. Only the light part of a span is kept: attributes
//! and events are read again from the span's line when it is chosen.

use super::convert::Reason;
use super::diag::{DiagGroup, Diagnostics, Level};
use super::model::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The light part of a span, kept for every span.
#[derive(Debug, Clone, PartialEq)]
pub struct SpanCore {
    pub span_id: SpanId,
    pub parent: Option<SpanId>,
    pub name: Arc<str>,
    pub service: Arc<str>,
    pub kind: SpanKind,
    pub status: StatusCode,
    /// None for a Span End whose Span Start has not come.
    pub start_ns: Option<u64>,
    /// None while the span is open (its Span End has not come).
    pub end_ns: Option<u64>,
    /// The line the span is read from: its Span Start when it has two.
    pub src: Src,
    /// The line of its Span End, when it has two.
    pub end_src: Option<Src>,
}

/// A log record put on a trace or a span.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogRef {
    pub time_ns: u64,
    pub span_id: Option<SpanId>,
    pub severity: Severity,
    pub src: Src,
}

/// What a line of the trace list shows.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceSummary {
    pub trace_id: TraceId,
    /// The root span's name and service; without a root, those of the earliest span.
    pub root_name: Arc<str>,
    pub root_service: Arc<str>,
    pub has_root: bool,
    pub start_ns: u64,
    pub end_ns: u64,
    pub span_count: usize,
    pub error_count: usize,
}

impl TraceSummary {
    pub fn duration_ns(&self) -> u64 {
        self.end_ns.saturating_sub(self.start_ns)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Span,
    /// "(missing root span)": stands for the root a trace has none of.
    VirtualRoot,
    /// "Spans whose parent was not found", at the end of the tree.
    OrphanGroup,
}

/// One row of a trace's tree, in display order.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeRow {
    pub kind: NodeKind,
    pub depth: usize,
    /// The span (for `VirtualRoot` and `OrphanGroup`, a made-up one spanning their rows).
    pub span: SpanCore,
    /// Start and end as drawn: an open span ends at the newest time seen.
    pub start_ns: u64,
    pub end_ns: u64,
    pub open: bool,
    /// Starts before its parent does.
    pub clock_skew: bool,
    pub has_children: bool,
    pub logs: Vec<LogRef>,
}

/// One trace, laid out as a tree.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceTree {
    pub trace_id: TraceId,
    pub start_ns: u64,
    pub end_ns: u64,
    pub rows: Vec<TreeRow>,
    /// Log records of the trace with no span of it.
    pub logs: Vec<LogRef>,
}

pub const VIRTUAL_ROOT_NAME: &str = "(missing root span)";
pub const ORPHAN_GROUP_NAME: &str = "Spans whose parent was not found";

#[derive(Default)]
struct TraceBuild {
    spans: HashMap<SpanId, SpanCore>,
    logs: Vec<LogRef>,
    version: u64,
}

/// What a line of a Log Space was read into: for going from a line of the Main View to the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpanKey {
    pub trace_id: TraceId,
    pub span_id: Option<SpanId>,
}

#[derive(Default)]
pub struct Assembler {
    traces: HashMap<TraceId, TraceBuild>,
    names: HashSet<Arc<str>>,
    by_src: HashMap<Src, SpanKey>,
    diag: Diagnostics,
    /// The newest time seen in any record: where open spans end.
    newest_ns: u64,
    cache: HashMap<TraceId, (u64, Arc<TraceTree>)>,
}

impl Assembler {
    pub fn new() -> Self {
        Self::default()
    }

    fn intern(&mut self, s: &str) -> Arc<str> {
        if let Some(a) = self.names.get(s) {
            return a.clone();
        }
        let a: Arc<str> = Arc::from(s);
        self.names.insert(a.clone());
        a
    }

    /// Takes the diagnostics of the lines read (the Assembler adds its own).
    pub fn note(&mut self, hits: impl IntoIterator<Item = super::diag::DiagHit>) {
        self.diag.extend(hits);
    }

    pub fn push(&mut self, rec: Record) {
        match rec {
            Record::Span(s) => self.push_span(s, true, true),
            Record::SpanStart(s) => self.push_span(s, true, false),
            Record::SpanEnd(s) => self.push_span(s, false, true),
            Record::Log(l) => self.push_log(l),
        }
    }

    fn push_span(&mut self, s: SpanRec, is_start: bool, is_end: bool) {
        let (Some(trace_id), Some(span_id)) = (s.trace_id, s.span_id) else { return };
        for t in [s.start_ns, s.end_ns].into_iter().flatten() {
            self.newest_ns = self.newest_ns.max(t);
        }
        let name = self.intern(&s.name);
        let service = self.intern(&s.service);
        let t = self.traces.entry(trace_id).or_default();
        t.version += 1;
        let key = SpanKey { trace_id, span_id: Some(span_id) };
        match (is_start, is_end, t.spans.get_mut(&span_id)) {
            // The other part came first: join them, the end's fields winning.
            (true, false, Some(have)) => {
                have.start_ns = s.start_ns;
                have.src = s.src;
                if have.name.is_empty() {
                    have.name = name;
                }
                if have.parent.is_none() {
                    have.parent = s.parent;
                }
            }
            (false, true, Some(have)) => {
                have.end_ns = s.end_ns.or(have.end_ns);
                have.end_src = Some(s.src);
                if !s.name.is_empty() {
                    have.name = name;
                }
                if s.parent.is_some() {
                    have.parent = s.parent;
                }
                if s.status != StatusCode::Unset {
                    have.status = s.status;
                }
                if s.kind != SpanKind::Internal {
                    have.kind = s.kind;
                }
                if &*s.service != UNKNOWN_SERVICE {
                    have.service = service;
                }
            }
            _ => {
                let whole = is_start && is_end;
                t.spans.insert(
                    span_id,
                    SpanCore {
                        span_id,
                        parent: s.parent,
                        name,
                        service,
                        kind: s.kind,
                        status: s.status,
                        // A Span End may carry its start (start + duration); a Span Start has no end yet.
                        start_ns: s.start_ns,
                        end_ns: if is_end { s.end_ns } else { None },
                        src: s.src,
                        end_src: if is_end && !whole { Some(s.src) } else { None },
                    },
                );
            }
        }
        self.by_src.insert(s.src, key);
    }

    fn push_log(&mut self, l: LogRec) {
        self.newest_ns = self.newest_ns.max(l.time_ns);
        let Some(trace_id) = l.trace_id else { return };
        let t = self.traces.entry(trace_id).or_default();
        t.version += 1;
        t.logs.push(LogRef { time_ns: l.time_ns, span_id: l.span_id, severity: l.severity, src: l.src });
        self.by_src.insert(l.src, SpanKey { trace_id, span_id: l.span_id });
    }

    /// The trace (and span) a line was read into.
    pub fn lookup(&self, src: Src) -> Option<SpanKey> {
        self.by_src.get(&src).copied()
    }

    pub fn span_count(&self) -> usize {
        self.traces.values().map(|t| t.spans.len()).sum()
    }

    /// Every trace with at least one span, in no set order.
    pub fn summaries(&self) -> Vec<TraceSummary> {
        self.traces.iter().filter(|(_, t)| !t.spans.is_empty()).map(|(id, t)| self.summary(*id, t)).collect()
    }

    fn summary(&self, trace_id: TraceId, t: &TraceBuild) -> TraceSummary {
        let mut start = u64::MAX;
        let mut end = 0;
        let mut errors = 0;
        let mut root: Option<&SpanCore> = None;
        let mut earliest: Option<&SpanCore> = None;
        for s in t.spans.values() {
            let (s0, s1) = self.times(s);
            start = start.min(s0);
            end = end.max(s1);
            if s.status == StatusCode::Error {
                errors += 1;
            }
            if s.parent.is_none() && root.is_none_or(|r| s0 < self.times(r).0) {
                root = Some(s);
            }
            if earliest.is_none_or(|e| s0 < self.times(e).0) {
                earliest = Some(s);
            }
        }
        let shown = root.or(earliest).expect("a trace with spans");
        TraceSummary {
            trace_id,
            root_name: shown.name.clone(),
            root_service: shown.service.clone(),
            has_root: root.is_some(),
            start_ns: start,
            end_ns: end.max(start),
            span_count: t.spans.len(),
            error_count: errors,
        }
    }

    /// A span's start and end as drawn: an open span ends at the newest time
    /// seen; a span with no start starts at its end.
    fn times(&self, s: &SpanCore) -> (u64, u64) {
        let end = s.end_ns.unwrap_or(self.newest_ns.max(s.start_ns.unwrap_or(0)));
        let start = s.start_ns.unwrap_or(end);
        (start, end.max(start))
    }

    /// The trace laid out as a tree (kept until the trace changes).
    pub fn trace(&mut self, id: TraceId) -> Option<Arc<TraceTree>> {
        let t = self.traces.get(&id).filter(|t| !t.spans.is_empty())?;
        if let Some((v, tree)) = self.cache.get(&id) {
            if *v == t.version {
                return Some(tree.clone());
            }
        }
        let tree = Arc::new(self.build(id, t));
        self.cache.insert(id, (t.version, tree.clone()));
        Some(tree)
    }

    fn build(&self, trace_id: TraceId, t: &TraceBuild) -> TraceTree {
        let mut children: HashMap<SpanId, Vec<&SpanCore>> = HashMap::new();
        let mut roots = Vec::new();
        let mut orphans = Vec::new();
        for s in t.spans.values() {
            match s.parent {
                None => roots.push(s),
                Some(p) if t.spans.contains_key(&p) => children.entry(p).or_default().push(s),
                Some(_) => orphans.push(s),
            }
        }
        let by_start = |a: &&SpanCore, b: &&SpanCore| self.times(a).0.cmp(&self.times(b).0).then(a.span_id.cmp(&b.span_id));
        roots.sort_by(by_start);
        orphans.sort_by(by_start);
        for c in children.values_mut() {
            c.sort_by(by_start);
        }
        let mut logs_of: HashMap<SpanId, Vec<LogRef>> = HashMap::new();
        let mut trace_logs = Vec::new();
        for l in &t.logs {
            match l.span_id.filter(|s| t.spans.contains_key(s)) {
                Some(s) => logs_of.entry(s).or_default().push(*l),
                None => trace_logs.push(*l),
            }
        }
        for v in logs_of.values_mut() {
            v.sort_by_key(|l| l.time_ns);
        }
        trace_logs.sort_by_key(|l| l.time_ns);

        let (mut start, mut end) = (u64::MAX, 0);
        for s in t.spans.values() {
            let (a, b) = self.times(s);
            start = start.min(a);
            end = end.max(b);
        }

        let mut rows = Vec::with_capacity(t.spans.len() + 2);
        let mut seen: HashSet<SpanId> = HashSet::new();
        let walk = |rows: &mut Vec<TreeRow>, seen: &mut HashSet<SpanId>, top: &SpanCore, depth: usize, parent_start: Option<u64>| {
            // Iterative, so a deep or cyclic tree cannot overflow the stack.
            let mut stack = vec![(top, depth, parent_start)];
            while let Some((s, d, ps)) = stack.pop() {
                if !seen.insert(s.span_id) {
                    continue;
                }
                let (a, b) = self.times(s);
                let kids = children.get(&s.span_id);
                rows.push(TreeRow {
                    kind: NodeKind::Span,
                    depth: d,
                    span: s.clone(),
                    start_ns: a,
                    end_ns: b,
                    open: s.end_ns.is_none(),
                    clock_skew: ps.is_some_and(|p| a < p),
                    has_children: kids.is_some_and(|k| !k.is_empty()),
                    logs: logs_of.get(&s.span_id).cloned().unwrap_or_default(),
                });
                if let Some(k) = kids {
                    for c in k.iter().rev() {
                        stack.push((*c, d + 1, Some(a)));
                    }
                }
            }
        };

        let made_up = |name: &str, kind: NodeKind, depth: usize, has_children: bool| TreeRow {
            kind,
            depth,
            span: SpanCore {
                span_id: SpanId([0; 8]),
                parent: None,
                name: Arc::from(name),
                service: Arc::from(""),
                kind: SpanKind::Unspecified,
                status: StatusCode::Unset,
                start_ns: Some(start),
                end_ns: Some(end),
                src: Src::default(),
                end_src: None,
            },
            start_ns: start,
            end_ns: end,
            open: false,
            clock_skew: false,
            has_children,
            logs: Vec::new(),
        };

        if roots.is_empty() {
            rows.push(made_up(VIRTUAL_ROOT_NAME, NodeKind::VirtualRoot, 0, false));
        }
        for r in &roots {
            walk(&mut rows, &mut seen, *r, 0, None);
        }
        // Spans no root reaches: those under a missing parent, and any caught in a parent cycle.
        let orphan_ids: HashSet<SpanId> = orphans.iter().map(|o| o.span_id).collect();
        let mut lost: Vec<&SpanCore> = orphans;
        let mut rest: Vec<&SpanCore> = t.spans.values().filter(|s| !seen.contains(&s.span_id) && !orphan_ids.contains(&s.span_id)).collect();
        rest.sort_by(by_start);
        lost.extend(rest);
        if !lost.is_empty() {
            rows.push(made_up(ORPHAN_GROUP_NAME, NodeKind::OrphanGroup, 0, true));
            for o in lost {
                walk(&mut rows, &mut seen, o, 1, None);
            }
        }
        TraceTree { trace_id, start_ns: start, end_ns: end.max(start), rows, logs: trace_logs }
    }

    /// The diagnostics of the lines read, and the Assembler's own: Span Ends
    /// whose Span Start has not come.
    pub fn diagnostics(&self) -> Vec<DiagGroup> {
        let mut d = self.diag.clone();
        for t in self.traces.values() {
            for s in t.spans.values().filter(|s| s.start_ns.is_none()) {
                d.add(super::diag::DiagHit { field: "start", reason: Reason::NoStart, level: Level::Error, src: s.end_src.unwrap_or(s.src) });
            }
        }
        d.groups()
    }

    pub fn diagnostic_count(&self, level: Level) -> u64 {
        self.diagnostics().iter().filter(|g| g.level == level).map(|g| g.count).sum()
    }
}
