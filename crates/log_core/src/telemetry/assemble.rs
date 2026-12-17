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
/// What a line of a Log Space was read into: for going from a line of the Main View to the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpanKey {
    pub trace_id: TraceId,
    pub span_id: Option<SpanId>,
}


// Memory: a span costs about 90 bytes here, for a 1 million span file to stay
// near 100 MB. Each span is one fixed-size `Span` (no `Option`s, names as
// numbers into the interner) in one store grown a chunk at a time, so it is
// never copied to grow; a trace keeps only the store numbers of its spans,
// with an index by span id only once it is big; and a line is found again
// through a per-file list sorted by line. `SpanCore` is made from a `Span`
// only for what is asked: a summary, the tree of one trace.

const HAS_PARENT: u8 = 1;
const HAS_START: u8 = 2;
const HAS_END: u8 = 4;
const HAS_END_SRC: u8 = 8;

/// The kept form of a span: `SpanCore` without `Option`s or `Arc`s.
#[derive(Clone)]
struct Span {
    span_id: SpanId,
    parent: SpanId,
    start_ns: u64,
    end_ns: u64,
    src_line: u64,
    end_line: u64,
    src_file: u32,
    end_file: u32,
    /// Numbers into `Assembler::names`.
    name: u32,
    service: u32,
    kind: SpanKind,
    status: StatusCode,
    flags: u8,
}

impl Span {
    fn has(&self, f: u8) -> bool {
        self.flags & f != 0
    }
    fn set(&mut self, f: u8, on: bool) {
        if on {
            self.flags |= f;
        } else {
            self.flags &= !f;
        }
    }
    fn parent(&self) -> Option<SpanId> {
        self.has(HAS_PARENT).then_some(self.parent)
    }
    fn set_parent(&mut self, p: Option<SpanId>) {
        self.set(HAS_PARENT, p.is_some());
        self.parent = p.unwrap_or(SpanId([0; 8]));
    }
    fn start_ns(&self) -> Option<u64> {
        self.has(HAS_START).then_some(self.start_ns)
    }
    fn set_start(&mut self, t: Option<u64>) {
        self.set(HAS_START, t.is_some());
        self.start_ns = t.unwrap_or(0);
    }
    fn end_ns(&self) -> Option<u64> {
        self.has(HAS_END).then_some(self.end_ns)
    }
    fn set_end(&mut self, t: Option<u64>) {
        self.set(HAS_END, t.is_some());
        self.end_ns = t.unwrap_or(0);
    }
    fn src(&self) -> Src {
        Src { file: self.src_file, line: self.src_line }
    }
    fn set_src(&mut self, s: Src) {
        self.src_file = s.file;
        self.src_line = s.line;
    }
    fn end_src(&self) -> Option<Src> {
        self.has(HAS_END_SRC).then_some(Src { file: self.end_file, line: self.end_line })
    }
    fn set_end_src(&mut self, s: Option<Src>) {
        self.set(HAS_END_SRC, s.is_some());
        let s = s.unwrap_or_default();
        self.end_file = s.file;
        self.end_line = s.line;
    }
}

const CHUNK: usize = 1 << 13;

/// Every span, numbered in the order it came; grown a chunk at a time.
#[derive(Default)]
struct Store {
    chunks: Vec<Vec<Span>>,
}

impl Store {
    fn len(&self) -> usize {
        self.chunks.last().map_or(0, |c| (self.chunks.len() - 1) * CHUNK + c.len())
    }
    fn push(&mut self, s: Span) -> u32 {
        let n = self.len() as u32;
        if self.chunks.last().is_none_or(|c| c.len() == CHUNK) {
            self.chunks.push(Vec::with_capacity(CHUNK));
        }
        self.chunks.last_mut().expect("a chunk").push(s);
        n
    }
    fn get(&self, i: u32) -> &Span {
        &self.chunks[i as usize / CHUNK][i as usize % CHUNK]
    }
    fn get_mut(&mut self, i: u32) -> &mut Span {
        &mut self.chunks[i as usize / CHUNK][i as usize % CHUNK]
    }
    fn iter(&self) -> impl Iterator<Item = &Span> {
        self.chunks.iter().flatten()
    }
}

/// Past this many spans, a trace finds a span by an index rather than by looking through them.
const INDEX_FROM: usize = 32;

struct TraceBuild {
    trace_id: TraceId,
    /// Store numbers of the trace's spans.
    spans: Vec<u32>,
    /// Span id → store number; only for a big trace.
    index: Option<Box<HashMap<SpanId, u32>>>,
    logs: Vec<LogRef>,
    version: u64,
}

impl TraceBuild {
    fn find(&self, store: &Store, id: SpanId) -> Option<u32> {
        match &self.index {
            Some(ix) => ix.get(&id).copied(),
            None => self.spans.iter().copied().find(|&g| store.get(g).span_id == id),
        }
    }
    fn add(&mut self, store: &Store, g: u32) {
        self.spans.push(g);
        if let Some(ix) = &mut self.index {
            ix.insert(store.get(g).span_id, g);
        } else if self.spans.len() > INDEX_FROM {
            self.index = Some(Box::new(self.spans.iter().map(|&g| (store.get(g).span_id, g)).collect()));
        }
    }
}

/// Set in a line's item when it is a log record (the rest is its place in the trace's logs).
const LOG_ITEM: u32 = 1 << 31;

/// Per Source File, its lines read into a trace, sorted by line: (line, trace number, item).
/// The item is a span's store number, or `LOG_ITEM` and a log record's place.
#[derive(Default)]
struct SrcIndex {
    files: HashMap<u32, Vec<(u64, u32, u32)>>,
}

impl SrcIndex {
    fn insert(&mut self, src: Src, trace: u32, item: u32) {
        let v = self.files.entry(src.file).or_default();
        let e = (src.line, trace, item);
        // Lines mostly come in order: add at the end then.
        if v.last().is_none_or(|l| l.0 < src.line) {
            v.push(e);
            return;
        }
        match v.binary_search_by_key(&src.line, |l| l.0) {
            Ok(i) => v[i] = e,
            Err(i) => v.insert(i, e),
        }
    }
    fn get(&self, src: Src) -> Option<(u32, u32)> {
        let v = self.files.get(&src.file)?;
        let i = v.binary_search_by_key(&src.line, |l| l.0).ok()?;
        Some((v[i].1, v[i].2))
    }
}

#[derive(Default)]
pub struct Assembler {
    traces: Vec<TraceBuild>,
    trace_ix: HashMap<TraceId, u32>,
    store: Store,
    names: Vec<Arc<str>>,
    name_ix: HashMap<Arc<str>, u32>,
    by_src: SrcIndex,
    diag: Diagnostics,
    /// The newest time seen in any record: where open spans end.
    newest_ns: u64,
    cache: HashMap<TraceId, (u64, Arc<TraceTree>)>,
}

impl Assembler {
    pub fn new() -> Self {
        Self::default()
    }

    fn intern(&mut self, s: &str) -> u32 {
        if let Some(&n) = self.name_ix.get(s) {
            return n;
        }
        let a: Arc<str> = Arc::from(s);
        let n = self.names.len() as u32;
        self.names.push(a.clone());
        self.name_ix.insert(a, n);
        n
    }

    fn trace_of(&mut self, trace_id: TraceId) -> u32 {
        if let Some(&n) = self.trace_ix.get(&trace_id) {
            return n;
        }
        let n = self.traces.len() as u32;
        self.traces.push(TraceBuild { trace_id, spans: Vec::new(), index: None, logs: Vec::new(), version: 0 });
        self.trace_ix.insert(trace_id, n);
        n
    }

    fn build_of(&self, id: TraceId) -> Option<&TraceBuild> {
        self.trace_ix.get(&id).map(|&n| &self.traces[n as usize])
    }

    fn core(&self, s: &Span) -> SpanCore {
        SpanCore {
            span_id: s.span_id,
            parent: s.parent(),
            name: self.names[s.name as usize].clone(),
            service: self.names[s.service as usize].clone(),
            kind: s.kind,
            status: s.status,
            start_ns: s.start_ns(),
            end_ns: s.end_ns(),
            src: s.src(),
            end_src: s.end_src(),
        }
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
        let ti = self.trace_of(trace_id);
        let t = &mut self.traces[ti as usize];
        t.version += 1;
        let found = t.find(&self.store, span_id);
        let g = match (is_start, is_end, found) {
            // The other part came first: join them, the end's fields winning.
            (true, false, Some(g)) => {
                let have = self.store.get_mut(g);
                have.set_start(s.start_ns);
                have.set_src(s.src);
                if self.names[have.name as usize].is_empty() {
                    have.name = name;
                }
                if !have.has(HAS_PARENT) {
                    have.set_parent(s.parent);
                }
                g
            }
            (false, true, Some(g)) => {
                let have = self.store.get_mut(g);
                have.set_end(s.end_ns.or(have.end_ns()));
                have.set_end_src(Some(s.src));
                if !s.name.is_empty() {
                    have.name = name;
                }
                if s.parent.is_some() {
                    have.set_parent(s.parent);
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
                g
            }
            (_, _, found) => {
                let whole = is_start && is_end;
                let mut span = Span {
                    span_id,
                    parent: SpanId([0; 8]),
                    start_ns: 0,
                    end_ns: 0,
                    src_line: 0,
                    end_line: 0,
                    src_file: 0,
                    end_file: 0,
                    name,
                    service,
                    kind: s.kind,
                    status: s.status,
                    flags: 0,
                };
                span.set_parent(s.parent);
                // A Span End may carry its start (start + duration); a Span Start has no end yet.
                span.set_start(s.start_ns);
                span.set_end(if is_end { s.end_ns } else { None });
                span.set_src(s.src);
                span.set_end_src(if is_end && !whole { Some(s.src) } else { None });
                match found {
                    Some(g) => {
                        *self.store.get_mut(g) = span;
                        g
                    }
                    None => {
                        let g = self.store.push(span);
                        self.traces[ti as usize].add(&self.store, g);
                        g
                    }
                }
            }
        };
        self.by_src.insert(s.src, ti, g);
    }

    fn push_log(&mut self, l: LogRec) {
        self.newest_ns = self.newest_ns.max(l.time_ns);
        let Some(trace_id) = l.trace_id else { return };
        let ti = self.trace_of(trace_id);
        let t = &mut self.traces[ti as usize];
        t.version += 1;
        let n = t.logs.len() as u32;
        t.logs.push(LogRef { time_ns: l.time_ns, span_id: l.span_id, severity: l.severity, src: l.src });
        self.by_src.insert(l.src, ti, LOG_ITEM | n);
    }

    /// The trace (and span) a line was read into.
    pub fn lookup(&self, src: Src) -> Option<SpanKey> {
        let (ti, item) = self.by_src.get(src)?;
        let t = &self.traces[ti as usize];
        let span_id = if item & LOG_ITEM != 0 {
            t.logs[(item & !LOG_ITEM) as usize].span_id
        } else {
            Some(self.store.get(item).span_id)
        };
        Some(SpanKey { trace_id: t.trace_id, span_id })
    }

    pub fn span_count(&self) -> usize {
        self.store.len()
    }

    /// Every trace with at least one span, in no set order.
    pub fn summaries(&self) -> Vec<TraceSummary> {
        self.traces.iter().filter(|t| !t.spans.is_empty()).map(|t| self.summary(t)).collect()
    }

    fn summary(&self, t: &TraceBuild) -> TraceSummary {
        let mut start = u64::MAX;
        let mut end = 0;
        let mut errors = 0;
        let mut root: Option<&Span> = None;
        let mut earliest: Option<&Span> = None;
        for s in t.spans.iter().map(|&g| self.store.get(g)) {
            let (s0, s1) = self.times(s);
            start = start.min(s0);
            end = end.max(s1);
            if s.status == StatusCode::Error {
                errors += 1;
            }
            if !s.has(HAS_PARENT) && root.is_none_or(|r| s0 < self.times(r).0) {
                root = Some(s);
            }
            if earliest.is_none_or(|e| s0 < self.times(e).0) {
                earliest = Some(s);
            }
        }
        let shown = root.or(earliest).expect("a trace with spans");
        TraceSummary {
            trace_id: t.trace_id,
            root_name: self.names[shown.name as usize].clone(),
            root_service: self.names[shown.service as usize].clone(),
            has_root: root.is_some(),
            start_ns: start,
            end_ns: end.max(start),
            span_count: t.spans.len(),
            error_count: errors,
        }
    }

    /// A span's start and end as drawn: an open span ends at the newest time
    /// seen; a span with no start starts at its end.
    fn times(&self, s: &Span) -> (u64, u64) {
        let end = s.end_ns().unwrap_or(self.newest_ns.max(s.start_ns().unwrap_or(0)));
        let start = s.start_ns().unwrap_or(end);
        (start, end.max(start))
    }

    /// The trace laid out as a tree (kept until the trace changes).
    pub fn trace(&mut self, id: TraceId) -> Option<Arc<TraceTree>> {
        let t = self.build_of(id).filter(|t| !t.spans.is_empty())?;
        if let Some((v, tree)) = self.cache.get(&id) {
            if *v == t.version {
                return Some(tree.clone());
            }
        }
        let version = t.version;
        let tree = Arc::new(self.build(t));
        self.cache.insert(id, (version, tree.clone()));
        Some(tree)
    }

    fn build(&self, t: &TraceBuild) -> TraceTree {
        let spans: Vec<&Span> = t.spans.iter().map(|&g| self.store.get(g)).collect();
        let ids: HashSet<SpanId> = spans.iter().map(|s| s.span_id).collect();
        let mut children: HashMap<SpanId, Vec<&Span>> = HashMap::new();
        let mut roots = Vec::new();
        let mut orphans = Vec::new();
        for &s in &spans {
            match s.parent() {
                None => roots.push(s),
                Some(p) if ids.contains(&p) => children.entry(p).or_default().push(s),
                Some(_) => orphans.push(s),
            }
        }
        let by_start = |a: &&Span, b: &&Span| self.times(a).0.cmp(&self.times(b).0).then(a.span_id.cmp(&b.span_id));
        roots.sort_by(by_start);
        orphans.sort_by(by_start);
        for c in children.values_mut() {
            c.sort_by(by_start);
        }
        let mut logs_of: HashMap<SpanId, Vec<LogRef>> = HashMap::new();
        let mut trace_logs = Vec::new();
        for l in &t.logs {
            match l.span_id.filter(|s| ids.contains(s)) {
                Some(s) => logs_of.entry(s).or_default().push(*l),
                None => trace_logs.push(*l),
            }
        }
        for v in logs_of.values_mut() {
            v.sort_by_key(|l| l.time_ns);
        }
        trace_logs.sort_by_key(|l| l.time_ns);

        let (mut start, mut end) = (u64::MAX, 0);
        for &s in &spans {
            let (a, b) = self.times(s);
            start = start.min(a);
            end = end.max(b);
        }

        let mut rows = Vec::with_capacity(spans.len() + 2);
        let mut seen: HashSet<SpanId> = HashSet::new();
        let walk = |rows: &mut Vec<TreeRow>, seen: &mut HashSet<SpanId>, top: &Span, depth: usize, parent_start: Option<u64>| {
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
                    span: self.core(s),
                    start_ns: a,
                    end_ns: b,
                    open: !s.has(HAS_END),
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
        let mut lost: Vec<&Span> = orphans;
        let mut rest: Vec<&Span> = spans.iter().copied().filter(|s| !seen.contains(&s.span_id) && !orphan_ids.contains(&s.span_id)).collect();
        rest.sort_by(by_start);
        lost.extend(rest);
        if !lost.is_empty() {
            rows.push(made_up(ORPHAN_GROUP_NAME, NodeKind::OrphanGroup, 0, true));
            for o in lost {
                walk(&mut rows, &mut seen, o, 1, None);
            }
        }
        TraceTree { trace_id: t.trace_id, start_ns: start, end_ns: end.max(start), rows, logs: trace_logs }
    }

    /// The diagnostics of the lines read, and the Assembler's own: Span Ends
    /// whose Span Start has not come.
    pub fn diagnostics(&self) -> Vec<DiagGroup> {
        let mut d = self.diag.clone();
        for s in self.store.iter().filter(|s| !s.has(HAS_START)) {
            d.add(super::diag::DiagHit { field: "start", reason: Reason::NoStart, level: Level::Error, src: s.end_src().unwrap_or(s.src()) });
        }
        d.groups()
    }

    pub fn diagnostic_count(&self, level: Level) -> u64 {
        self.diagnostics().iter().filter(|g| g.level == level).map(|g| g.count).sum()
    }
}
