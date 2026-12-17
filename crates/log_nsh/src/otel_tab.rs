//! The Traces tab of the Bottom View's OpenTelemetry group: what it shows,
//! worked out from the Log Space's Telemetry Model (`otel::Model`) apart from
//! how it is drawn. The trace list (filter, sort), the waterfall of the
//! chosen trace (which rows are in sight as rows fold, where each bar and
//! log dot sits on the trace's time axis, the color of a service), and the
//! guard that keeps the tab and the Main View from following each other in
//! a loop (design decision 8).

use log_core::telemetry::assemble::{NodeKind, TraceSummary, TraceTree, TreeRow};
use log_core::telemetry::{SpanId, TraceId};
use std::collections::HashSet;

/// Above this many spans, a trace opens folded from depth 3 down.
pub const FOLD_ABOVE: usize = 10_000;
/// The depth rows fold from in a trace above [`FOLD_ABOVE`] spans.
pub const FOLD_DEPTH: usize = 3;
/// The narrowest a bar is drawn, as a share of the waterfall's width, so a
/// span of no length still shows.
pub const MIN_BAR: f32 = 0.002;
/// How many colors services take turns at.
pub const SERVICE_COLORS: usize = 8;

/// What the trace list is ordered by: a press on a column's title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortBy {
    /// Oldest first, as the Main View reads.
    #[default]
    Start,
    /// Slowest first.
    Duration,
    /// Most error spans first.
    Errors,
}

/// The filter box of the trace list and its "errors only" switch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListFilter {
    pub text: String,
    pub errors_only: bool,
}

impl ListFilter {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && !self.errors_only
    }

    /// A trace is kept when its trace id starts with the text, or its root
    /// span's name or service holds it (case ignored); and, with "errors
    /// only", when it has an error span.
    pub fn keeps(&self, t: &TraceSummary) -> bool {
        if self.errors_only && t.error_count == 0 {
            return false;
        }
        let q = self.text.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        t.trace_id.to_string().starts_with(&q) || t.root_name.to_lowercase().contains(&q) || t.root_service.to_lowercase().contains(&q)
    }
}

/// The traces the list shows, filtered and in order. Ties keep the older first.
pub fn visible_traces(all: &[TraceSummary], filter: &ListFilter, sort: SortBy) -> Vec<TraceSummary> {
    let mut out: Vec<TraceSummary> = all.iter().filter(|t| filter.keeps(t)).cloned().collect();
    match sort {
        SortBy::Start => out.sort_by_key(|t| (t.start_ns, t.trace_id.0)),
        SortBy::Duration => out.sort_by(|a, b| b.duration_ns().cmp(&a.duration_ns()).then(a.start_ns.cmp(&b.start_ns))),
        SortBy::Errors => out.sort_by(|a, b| b.error_count.cmp(&a.error_count).then(a.start_ns.cmp(&b.start_ns))),
    }
    out
}

/// What the list's row says for a trace's root: its name, or that it has none.
pub fn root_label(t: &TraceSummary) -> &str {
    if t.has_root { &t.root_name } else { log_core::telemetry::assemble::VIRTUAL_ROOT_NAME }
}

/// A duration for a person: "850 µs", "182 ms", "4.2 s", "2 m 05 s".
pub fn duration_text(ns: u64) -> String {
    match ns {
        n if n < 1_000 => format!("{n} ns"),
        n if n < 1_000_000 => format!("{} µs", n / 1_000),
        n if n < 10_000_000 => format!("{:.1} ms", n as f64 / 1e6),
        n if n < 1_000_000_000 => format!("{} ms", n / 1_000_000),
        n if n < 60_000_000_000 => format!("{:.1} s", n as f64 / 1e9),
        n => {
            let s = n / 1_000_000_000;
            format!("{} m {:02} s", s / 60, s % 60)
        }
    }
}

/// Which row a fold is kept for: a span by its id, the made-up rows by what
/// they are, so a fold stays put as a Live trace grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FoldKey {
    Span(SpanId),
    VirtualRoot,
    OrphanGroup,
}

pub fn fold_key(r: &TreeRow) -> FoldKey {
    match r.kind {
        NodeKind::Span => FoldKey::Span(r.span.span_id),
        NodeKind::VirtualRoot => FoldKey::VirtualRoot,
        NodeKind::OrphanGroup => FoldKey::OrphanGroup,
    }
}

/// The folds of one trace's waterfall.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folds {
    pub trace: Option<TraceId>,
    pub folded: HashSet<FoldKey>,
}

impl Folds {
    /// The folds a trace opens with: none, or above [`FOLD_ABOVE`] spans,
    /// every row at [`FOLD_DEPTH`] that has children.
    pub fn opening(tree: &TraceTree) -> Folds {
        let folded = if tree.rows.len() > FOLD_ABOVE {
            tree.rows.iter().filter(|r| r.depth == FOLD_DEPTH && r.has_children).map(fold_key).collect()
        } else {
            HashSet::new()
        };
        Folds { trace: Some(tree.trace_id), folded }
    }

    /// Keeps these folds when `tree` is the trace they are for (a Live
    /// trace grew); a new trace opens with its own.
    pub fn for_tree(self, tree: &TraceTree) -> Folds {
        if self.trace == Some(tree.trace_id) { self } else { Folds::opening(tree) }
    }

    pub fn is_folded(&self, r: &TreeRow) -> bool {
        self.folded.contains(&fold_key(r))
    }

    /// `←`: folds the row (when it has children). Returns whether it changed.
    pub fn fold(&mut self, r: &TreeRow) -> bool {
        r.has_children && self.folded.insert(fold_key(r))
    }

    /// `→`: opens the row. Returns whether it changed.
    pub fn unfold(&mut self, r: &TreeRow) -> bool {
        self.folded.remove(&fold_key(r))
    }

    pub fn toggle(&mut self, r: &TreeRow) {
        if !self.unfold(r) {
            self.fold(r);
        }
    }
}

/// The indices into `tree.rows` of the rows in sight: a folded row's
/// descendants (the rows after it that are deeper) are left out.
pub fn rows_in_sight(tree: &TraceTree, folds: &Folds) -> Vec<usize> {
    let mut out = Vec::with_capacity(tree.rows.len());
    let mut skip_below: Option<usize> = None;
    for (i, r) in tree.rows.iter().enumerate() {
        if let Some(d) = skip_below {
            if r.depth > d {
                continue;
            }
            skip_below = None;
        }
        out.push(i);
        if r.has_children && folds.is_folded(r) {
            skip_below = Some(r.depth);
        }
    }
    out
}

/// `←` on a row that cannot fold (no children, or folded already) moves to
/// its parent: the nearest row above that is less deep.
pub fn parent_row(tree: &TraceTree, i: usize) -> Option<usize> {
    let d = tree.rows.get(i)?.depth;
    (0..i).rev().find(|&j| tree.rows[j].depth < d)
}

/// Where a bar sits on the trace's time axis: its left edge and width as
/// shares of the waterfall's width (0..=1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub left: f32,
    pub width: f32,
}

/// Where a time falls on the trace's axis, as a share (clamped to 0..=1).
pub fn at(tree: &TraceTree, t_ns: u64) -> f32 {
    let span = tree.end_ns.saturating_sub(tree.start_ns);
    if span == 0 {
        return 0.0;
    }
    (t_ns.saturating_sub(tree.start_ns) as f64 / span as f64).clamp(0.0, 1.0) as f32
}

pub fn bar(tree: &TraceTree, r: &TreeRow) -> Bar {
    let left = at(tree, r.start_ns);
    let right = at(tree, r.end_ns.max(r.start_ns));
    let width = (right - left).max(MIN_BAR);
    Bar { left: left.min(1.0 - width), width }
}

/// Where each log dot of a row sits, as a share of the waterfall's width.
pub fn log_dots(tree: &TraceTree, r: &TreeRow) -> Vec<f32> {
    r.logs.iter().map(|l| at(tree, l.time_ns)).collect()
}

/// A span's share of its trace's duration, as a percent ("42%").
pub fn share_of_trace(tree: &TraceTree, r: &TreeRow) -> u32 {
    let total = tree.end_ns.saturating_sub(tree.start_ns);
    if total == 0 {
        return 100;
    }
    let own = r.end_ns.saturating_sub(r.start_ns);
    ((own as f64 / total as f64) * 100.0).round().min(100.0) as u32
}

/// Which of [`SERVICE_COLORS`] a service takes: the same service always
/// the same color, in this trace and every other one.
pub fn service_color(service: &str) -> usize {
    // FNV-1a: stable across runs, unlike the std hasher.
    let mut h: u32 = 0x811c_9dc5;
    for b in service.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    (h as usize) % SERVICE_COLORS
}

/// What a dashed row says when the mouse is over it.
pub fn node_hint(kind: NodeKind) -> Option<&'static str> {
    match kind {
        NodeKind::Span => None,
        NodeKind::VirtualRoot => Some("This trace's root span is in none of the files read; this row stands for it."),
        NodeKind::OrphanGroup => Some("These spans name a parent that is in none of the files read."),
    }
}

/// The guard of design decision 8: a span chosen in the tab moves the Main
/// View, and the Main View's current line moves the tab, but the move the
/// tab made does not come back to it.
#[derive(Debug, Default)]
pub struct LinkGuard {
    /// The Main View row the tab moved to and has not heard back of yet.
    sent: Option<usize>,
}

impl LinkGuard {
    /// The tab moves the Main View to `row`.
    pub fn send(&mut self, row: usize) {
        self.sent = Some(row);
    }

    /// The Main View's current line is now `row`: whether the tab should
    /// follow it. The echo of the tab's own move is not followed, once.
    pub fn should_follow(&mut self, row: usize) -> bool {
        match self.sent.take() {
            Some(s) if s == row => false,
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log_core::telemetry::assemble::SpanCore;
    use log_core::telemetry::{Src, SpanKind, StatusCode};
    use std::sync::Arc;

    fn summary(id: u8, name: &str, service: &str, start: u64, dur: u64, errors: usize) -> TraceSummary {
        let mut t = [0u8; 16];
        t[0] = id;
        TraceSummary {
            trace_id: TraceId(t),
            root_name: Arc::from(name),
            root_service: Arc::from(service),
            has_root: true,
            start_ns: start,
            end_ns: start + dur,
            span_count: 3,
            error_count: errors,
        }
    }

    fn row(id: u8, depth: usize, start: u64, end: u64, has_children: bool) -> TreeRow {
        let mut s = [0u8; 8];
        s[0] = id;
        TreeRow {
            kind: NodeKind::Span,
            depth,
            span: SpanCore {
                span_id: SpanId(s),
                parent: None,
                name: Arc::from("s"),
                service: Arc::from("api"),
                kind: SpanKind::default(),
                status: StatusCode::default(),
                start_ns: Some(start),
                end_ns: Some(end),
                src: Src { file: 0, line: id as u64 },
                end_src: None,
            },
            start_ns: start,
            end_ns: end,
            open: false,
            clock_skew: false,
            has_children,
            logs: vec![],
        }
    }

    fn tree(rows: Vec<TreeRow>) -> TraceTree {
        TraceTree { trace_id: TraceId([7; 16]), start_ns: 1_000, end_ns: 2_000, rows, logs: vec![] }
    }

    #[test]
    fn the_list_is_by_start_and_sorts_by_duration_or_errors() {
        let all = vec![summary(1, "GET /a", "api", 30, 5, 0), summary(2, "POST /orders", "api", 10, 50, 1), summary(3, "job", "worker", 20, 20, 3)];
        let f = ListFilter::default();
        let names = |v: Vec<TraceSummary>| v.iter().map(|t| t.root_name.to_string()).collect::<Vec<_>>();
        assert_eq!(names(visible_traces(&all, &f, SortBy::Start)), ["POST /orders", "job", "GET /a"]);
        assert_eq!(names(visible_traces(&all, &f, SortBy::Duration)), ["POST /orders", "job", "GET /a"]);
        assert_eq!(names(visible_traces(&all, &f, SortBy::Errors)), ["job", "POST /orders", "GET /a"]);
    }

    #[test]
    fn the_filter_takes_a_trace_id_start_a_name_a_service_or_errors_only() {
        let mut a = summary(0x5b, "GET /a", "api", 0, 1, 0);
        a.trace_id.0[1] = 0x8e;
        let all = vec![a, summary(2, "POST /orders", "checkout", 1, 1, 1)];
        let by = |text: &str, errors_only| visible_traces(&all, &ListFilter { text: text.into(), errors_only }, SortBy::Start).len();
        assert_eq!(by("5b8e", false), 1);
        assert_eq!(by("8e", false), 0, "a trace id matches from its start only");
        assert_eq!(by("orders", false), 1);
        assert_eq!(by("CHECK", false), 1);
        assert_eq!(by("", true), 1);
        assert_eq!(by("api", true), 0);
    }

    #[test]
    fn a_folded_row_hides_its_descendants_only() {
        // 0
        // ├ 1
        // │ └ 2
        // └ 3
        let t = tree(vec![row(0, 0, 1000, 2000, true), row(1, 1, 1000, 1500, true), row(2, 2, 1100, 1200, false), row(3, 1, 1500, 2000, false)]);
        let mut f = Folds::opening(&t);
        assert_eq!(rows_in_sight(&t, &f), [0, 1, 2, 3]);
        assert!(f.fold(&t.rows[1]));
        assert_eq!(rows_in_sight(&t, &f), [0, 1, 3]);
        assert!(!f.fold(&t.rows[3]), "a row with no children does not fold");
        assert_eq!(parent_row(&t, 3), Some(0));
        f.toggle(&t.rows[0]);
        assert_eq!(rows_in_sight(&t, &f), [0]);
        f.toggle(&t.rows[0]);
        assert_eq!(rows_in_sight(&t, &f), [0, 1, 3], "the inner fold is kept");
    }

    #[test]
    fn a_big_trace_opens_folded_from_depth_three_and_keeps_its_folds_as_it_grows() {
        let mut rows = vec![row(0, 0, 1000, 2000, true), row(1, 1, 1000, 2000, true), row(2, 2, 1000, 2000, true), row(3, 3, 1000, 2000, true)];
        rows.extend((0..FOLD_ABOVE).map(|i| {
            let mut r = row(4, 4, 1000, 1001, false);
            r.span.span_id.0[1..5].copy_from_slice(&(i as u32).to_le_bytes());
            r
        }));
        let t = tree(rows);
        let f = Folds::opening(&t);
        assert_eq!(rows_in_sight(&t, &f), [0, 1, 2, 3]);
        let small = tree(vec![row(0, 0, 1000, 2000, true), row(1, 1, 1000, 2000, false)]);
        assert!(Folds::opening(&small).folded.is_empty());
        let mut kept = Folds::opening(&small);
        kept.fold(&small.rows[0]);
        assert_eq!(kept.clone().for_tree(&small), kept, "the same trace keeps its folds");
        let mut other = small.clone();
        other.trace_id = TraceId([9; 16]);
        assert!(kept.for_tree(&other).folded.is_empty(), "another trace opens with its own");
    }

    #[test]
    fn bars_and_log_dots_sit_on_the_traces_time_axis() {
        let mut r = row(1, 1, 1_250, 1_750, false);
        r.logs.push(log_core::telemetry::assemble::LogRef { time_ns: 1_380, span_id: None, severity: Default::default(), src: Src { file: 0, line: 9 } });
        let t = tree(vec![row(0, 0, 1000, 2000, true), r.clone()]);
        assert_eq!(bar(&t, &t.rows[0]), Bar { left: 0.0, width: 1.0 });
        assert_eq!(bar(&t, &r), Bar { left: 0.25, width: 0.5 });
        assert!((log_dots(&t, &r)[0] - 0.38).abs() < 1e-6);
        assert_eq!(share_of_trace(&t, &r), 50);
        let dot = bar(&t, &row(2, 1, 2_000, 2_000, false));
        assert!(dot.width >= MIN_BAR && dot.left + dot.width <= 1.0 + 1e-6, "a span of no length at the end still shows: {dot:?}");
    }

    #[test]
    fn a_service_keeps_its_color_and_durations_read_well() {
        assert_eq!(service_color("checkout"), service_color("checkout"));
        assert!(service_color("api") < SERVICE_COLORS);
        assert_eq!(duration_text(850), "850 ns");
        assert_eq!(duration_text(4_200), "4 µs");
        assert_eq!(duration_text(2_500_000), "2.5 ms");
        assert_eq!(duration_text(182_000_000), "182 ms");
        assert_eq!(duration_text(4_200_000_000), "4.2 s");
        assert_eq!(duration_text(125_000_000_000), "2 m 05 s");
    }

    #[test]
    fn the_tabs_own_move_does_not_come_back_to_it() {
        let mut g = LinkGuard::default();
        assert!(g.should_follow(5), "a move the user made in the Main View");
        g.send(12);
        assert!(!g.should_follow(12), "the echo of the tab's own move");
        assert!(g.should_follow(12), "only once");
        g.send(3);
        assert!(g.should_follow(4), "the user moved on before the echo");
    }
}
