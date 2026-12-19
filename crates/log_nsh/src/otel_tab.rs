//! The Traces tab of the Bottom View's OpenTelemetry group: what it shows,
//! worked out from the Log Space's Telemetry Model (`otel::Model`) apart from
//! how it is drawn. The trace list (filter, sort), the waterfall of the
//! chosen trace (which rows are in sight as rows fold, where each bar and
//! log dot sits on the trace's time axis, the color of a service), and the
//! guard that keeps the tab and the Main View from following each other in
//! a loop (design decision 8). Then [`body`], the tab as drawn: a head
//! with the filter, the trace count, the diagnostics and how far the model
//! is; under it the trace list, the waterfall of the chosen trace, and the
//! chosen span's details.
//!
//! The tab reads only the model's published snapshot (`otel::Snapshot`): the
//! list comes sorted and filtered, the chosen trace's tree comes made, by the
//! model's Assembler thread. Sort, filter and the chosen trace are asks to
//! that thread (`Model::set_view`, `Model::choose`); nothing here locks the
//! model or walks its spans (change `reader-plugins`, task 6.4).

use crate::kit::*;
use crate::state::*;
use log_core::telemetry::assemble::{NodeKind, TraceSummary, TraceTree, TreeRow};
use log_core::telemetry::diag::{DiagGroup, Level};
use log_core::telemetry::{AttrValue, Attrs, SpanId, SpanRec, Src, StatusCode, TraceId};
use nsh_core::element::input;
use nsh_core::prelude::*;
use nsh_core::keymap::When;
use nsh_core::{TouchEvent, TouchPhase};
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;

/// What the status bar says when the group is asked for on a Log Space with none
/// and no Log Format reads it (else [`no_telemetry_text`] names the Log Format).
pub const NO_TELEMETRY: &str = "This Log Space has no telemetry: no file of it is OTLP, and it reads with no Log Format that could name a Reader Plugin";

/// The button that opens the Telemetry section of the Log Format reading the Log Space.
pub const TELEMETRY_READER: &str = "Telemetry Reader…";
/// The status bar's button when "OpenTelemetry: Show Traces" finds no telemetry.
pub const CHOOSE_READER: &str = "Choose a Reader Plugin…";

/// Why "OpenTelemetry: Show Traces" finds no telemetry, the Log Format the Log Space
/// reads with named (spec `otel-viewer`, "Chọn plugin từ lệnh").
pub fn no_telemetry_text(format: Option<&str>) -> String {
    match format {
        Some(f) => format!("No telemetry here: the Log Format {f} has no Reader Plugin, and no file of this Log Space is OTLP"),
        None => NO_TELEMETRY.to_string(),
    }
}

/// A diagnostics group as the tab lists it: `<plugin> <version> · <field>: <reason>`
/// when a Reader Plugin read the file it happened in.
pub fn diag_text(plugin: Option<&str>, g: &DiagGroup) -> String {
    match plugin {
        Some(p) => format!("{p} · {g}"),
        None => g.to_string(),
    }
}

/// What the empty tab says: the plugin not installed first, else how many lines
/// could not be read and the most common reason.
pub fn empty_text(missing: Option<&str>, errors: u64, top: Option<&str>) -> String {
    if let Some(name) = missing {
        return format!("Plugin {name} is not installed");
    }
    match (errors, top) {
        (0, _) => "No span was read from this Log Space's lines.".to_string(),
        (e, Some(t)) => format!("No span was read: {} could not be read. The most common: {t}", plural(e as usize, "line")),
        (e, None) => format!("No span was read: {} could not be read.", plural(e as usize, "line")),
    }
}

/// Above this many spans, a trace opens folded from depth 3 down.
pub const FOLD_ABOVE: usize = 10_000;
/// The depth rows fold from in a trace above [`FOLD_ABOVE`] spans.
pub const FOLD_DEPTH: usize = 3;
/// The narrowest a bar is drawn, as a share of the waterfall's width, so a
/// span of no length still shows.
pub const MIN_BAR: f32 = 0.002;
/// How many colors services take turns at.
pub const SERVICE_COLORS: usize = 7;

pub use crate::otel::{ListFilter, ListView, SortBy};

/// The traces the list shows, filtered and in order, the way the model's
/// Assembler thread orders them (`otel::trace_order`). Ties keep the older first.
pub fn visible_traces(all: &[TraceSummary], filter: &ListFilter, sort: SortBy) -> Vec<TraceSummary> {
    let mut out: Vec<TraceSummary> = all.iter().filter(|t| filter.keeps(t)).cloned().collect();
    out.sort_by(|a, b| crate::otel::trace_cmp(a, b, sort));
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

/// A time of day, UTC, to the millisecond: "10:05:12.481".
pub fn time_text(ns: u64) -> String {
    chrono::DateTime::from_timestamp_nanos(ns as i64).format("%H:%M:%S%.3f").to_string()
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

// ----- the widths of the tab's parts ---------------------------------------------------

/// The narrowest each part may be: the trace list, the span details, the
/// waterfall's name column and its lane of bars; and the waterfall, which
/// keeps this much whatever the others want.
pub const LIST_MIN: f32 = 200.0;
pub const DETAIL_MIN: f32 = 240.0;
pub const NAME_MIN: f32 = 120.0;
pub const LANE_MIN: f32 = 120.0;
pub const WATERFALL_MIN: f32 = 240.0;
/// A trace list narrower than this shows only its root span and duration
/// (the errors are the dot before the name): the Spans and Errors columns
/// would leave the name no room.
pub const LIST_FULL: f32 = 300.0;
/// The least room one label of the waterfall's time scale takes.
pub const TICK_W: f32 = 100.0;

/// How many steps the time scale of a lane `lane` wide is cut in (1 to 4):
/// each label gets `TICK_W`.
pub fn scale_steps(lane: f32) -> u64 {
    ((lane / TICK_W).floor() as u64).clamp(1, 4)
}

/// The widths the user set by dragging, for the whole app (`otel_tab.tsv`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Widths {
    pub list: f32,
    pub detail: f32,
    pub name: f32,
}

impl Default for Widths {
    fn default() -> Self {
        Widths { list: 300.0, detail: 320.0, name: 240.0 }
    }
}

/// One of the tab's three splitters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Split {
    /// Between the trace list and the waterfall.
    List,
    /// The left edge of the span details.
    Detail,
    /// Between the waterfall's names and its bars.
    Name,
}

impl Widths {
    pub fn get(&self, s: Split) -> f32 {
        match s {
            Split::List => self.list,
            Split::Detail => self.detail,
            Split::Name => self.name,
        }
    }

    pub fn with(mut self, s: Split, v: f32) -> Self {
        match s {
            Split::List => self.list = v,
            Split::Detail => self.detail = v,
            Split::Name => self.name = v,
        }
        self
    }

    /// `list 300` lines, one per width.
    pub fn to_text(&self) -> String {
        format!("list\t{}\ndetail\t{}\nname\t{}\n", self.list.round(), self.detail.round(), self.name.round())
    }

    /// What `to_text` wrote; a line missing or unreadable keeps its default.
    pub fn from_text(t: &str) -> Self {
        let mut w = Widths::default();
        for line in t.lines() {
            let Some((k, v)) = line.split_once('\t') else { continue };
            let Ok(v) = v.trim().parse::<f32>() else { continue };
            if !v.is_finite() || v <= 0.0 {
                continue;
            }
            match k.trim() {
                "list" => w.list = v,
                "detail" => w.detail = v,
                "name" => w.name = v,
                _ => {}
            }
        }
        w
    }
}

/// The widths as drawn in a tab `avail` wide: the waterfall keeps
/// `WATERFALL_MIN` first. When the details do not fit beside it they lie
/// over its right edge (`overlay`) instead of pushing it away.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fitted {
    pub list: f32,
    pub detail: f32,
    pub name: f32,
    pub overlay: bool,
    /// The waterfall's width.
    pub fall: f32,
}

pub fn fit(avail: f32, want: Widths, detail: bool) -> Fitted {
    let avail = avail.max(0.0);
    let list = want.list.max(LIST_MIN).min((avail - WATERFALL_MIN).max(LIST_MIN));
    let want_detail = want.detail.max(DETAIL_MIN);
    let (detail_w, overlay) = if !detail {
        (0.0, false)
    } else if avail - list - WATERFALL_MIN >= want_detail {
        (want_detail, false)
    } else {
        (want_detail.min((avail - list).max(DETAIL_MIN)), true)
    };
    let fall = (avail - list - if overlay { 0.0 } else { detail_w }).max(0.0);
    let name = want.name.max(NAME_MIN).min((fall - LANE_MIN).max(NAME_MIN));
    Fitted { list, detail: detail_w, name, overlay, fall }
}

/// How narrow and how wide splitter `s` may make its part, in a tab `avail`
/// wide drawn as `f`.
pub fn drag_range(s: Split, avail: f32, f: &Fitted) -> (f32, f32) {
    let (lo, hi) = match s {
        Split::List => (LIST_MIN, avail - WATERFALL_MIN - if f.overlay { 0.0 } else { f.detail }),
        Split::Detail => (DETAIL_MIN, if f.overlay { avail - f.list } else { avail - f.list - WATERFALL_MIN }),
        Split::Name => (NAME_MIN, f.fall - LANE_MIN),
    };
    (lo, hi.max(lo))
}

/// The width splitter `s` sets when the pointer moved `dx` from where it
/// took it at `start`: the details' splitter is on their left edge, so they
/// grow as it goes left.
pub fn dragged(s: Split, start: f32, dx: f32, range: (f32, f32)) -> f32 {
    let v = if s == Split::Detail { start - dx } else { start + dx };
    v.clamp(range.0, range.1)
}

// ----- the tab as drawn --------------------------------------------------------------

/// How often the tab looks at how far its model is while it is in sight.
const POLL: std::time::Duration = std::time::Duration::from_millis(250);
/// The indent of one depth in the waterfall's names.
const INDENT: f32 = 12.0;

/// An `Arc` compared by what it points at, so a memo of one is cheap to compare.
struct ByPtr<T>(Arc<T>);

impl<T> Clone for ByPtr<T> {
    fn clone(&self) -> Self {
        ByPtr(self.0.clone())
    }
}

impl<T> PartialEq for ByPtr<T> {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

impl<T> std::ops::Deref for ByPtr<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

/// The trace list of a snapshot: compared by the snapshot it is of, so the
/// list is drawn again only when a new one is published.
#[derive(Clone, Default)]
struct Visible(Option<Arc<crate::otel::Snapshot>>);

impl PartialEq for Visible {
    fn eq(&self, o: &Self) -> bool {
        match (&self.0, &o.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl Visible {
    fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |s| s.len())
    }

    fn get(&self, i: usize) -> Option<TraceSummary> {
        self.0.as_ref()?.get(i).cloned()
    }
}

/// Which part of the tab has the keyboard: `j`/`k`/Enter in the list, the arrows in the waterfall.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pane {
    List,
    Waterfall,
}

/// The tab's state, made each time it is drawn (a filter typed is lost when the group moves).
#[derive(Clone, Copy)]
struct Tab {
    model: Memo<Option<ByPtr<crate::otel::Model>>>,
    /// The model's version and progress, as last looked at.
    seen: Signal<(u64, crate::otel::Progress)>,
    filter: Signal<ListFilter>,
    sort: Signal<SortBy>,
    /// The list as last published (sorted and filtered by the model's Assembler thread).
    traces: Memo<Visible>,
    /// The trace in the waterfall, and the list's row under the keyboard.
    trace: Signal<Option<TraceId>>,
    cursor: Signal<usize>,
    tree: Memo<Option<ByPtr<TraceTree>>>,
    folds: Signal<Folds>,
    rows: Memo<Vec<usize>>,
    /// The span chosen (its row's fold key: made-up rows have none of their own).
    span: Signal<Option<FoldKey>>,
    /// A span to open the folds to once its trace's tree is published.
    reveal: Signal<Option<SpanId>>,
    pane: Signal<Option<Pane>>,
    diag_open: Signal<bool>,
    list_ref: ElementRef,
    fall_ref: ElementRef,
    /// How wide the parts' row is, the widths as drawn in it, and a splitter held.
    avail: Signal<f32>,
    fitted: Memo<Fitted>,
    drag: Signal<Option<Drag>>,
    /// The width the guide line of the splitter held stands for.
    guide: Signal<f32>,
}

fn progress_none() -> crate::otel::Progress {
    crate::otel::Progress { phase: crate::otel::Phase::Building, lines_read: 0, lines_total: 0 }
}

/// The Traces tab of the OpenTelemetry group.
pub fn body(w: Ws) -> View {
    // A new model only for another Log Space or another lineage of it.
    // Install, Reload or Remove of a plugin (Settings › Plugins) lets the model of a
    // Log Space reading with it go: the tick makes the new one here.
    let key = computed(move || {
        let reloads = w.set.plugins.tick.get();
        w.file.with(|f| f.as_ref().map(|f| (f.id, f.space.lineage(), reloads)))
    });
    let model = computed(move || {
        let _ = key.get();
        untracked(|| w.file.with(|f| f.as_ref().map(|f| ByPtr(crate::otel::model_for(&f.space, crate::live::is_live(w, f.id))))))
    });
    // A Live batch: the model reads its new lines.
    effect(move || {
        let sp = w.file.with(|f| f.as_ref().map(|f| f.space.clone()));
        untracked(|| {
            if let (Some(m), Some(sp)) = (model.get(), sp) {
                m.follow(sp);
            }
        })
    });
    let seen = signal((0u64, progress_none()));
    let filter = signal(ListFilter::default());
    let sort = signal(SortBy::Start);
    // The list as the model's Assembler thread last published it: no sort here.
    let traces = computed(move || {
        let _ = seen.get().0;
        untracked(|| Visible(model.get().map(|m| m.snapshot())))
    });
    let trace = signal(None::<TraceId>);
    // The chosen trace's tree, once a snapshot has it.
    let tree = computed(move || {
        let _ = seen.get().0;
        let id = trace.get()?;
        untracked(|| model.get()?.tree(id).map(ByPtr))
    });
    let folds = signal(Folds::default());
    let reveal = signal(None::<SpanId>);
    // A new trace opens with its own folds; a Live one that grew keeps them.
    // A span asked for from the Main View is unfolded to once its tree is here.
    effect(move || {
        if let Some(t) = tree.get() {
            untracked(|| {
                let now = folds.get().for_tree(&t);
                if now != folds.get() {
                    folds.set(now);
                }
                if let Some(sp) = reveal.get() {
                    if unfold_to(folds, &t, sp) {
                        reveal.set(None);
                    }
                }
            });
        }
    });
    let rows = computed(move || {
        let f = folds.get();
        tree.with(|t| t.as_ref().map(|t| rows_in_sight(t, &f)).unwrap_or_default())
    });
    let avail = signal(1200.0f32);
    let span = signal(None::<FoldKey>);
    let fitted = computed(move || fit(avail.get(), w.bottom.otel_widths.get(), span.get().is_some()));
    let tab = Tab {
        model,
        seen,
        filter,
        sort,
        traces,
        trace,
        cursor: signal(0),
        tree,
        folds,
        rows,
        span,
        reveal,
        pane: signal(None),
        diag_open: signal(false),
        list_ref: element_ref(),
        fall_ref: element_ref(),
        avail,
        fitted,
        drag: signal(None),
        guide: signal(0.0),
    };
    // Sort, filter and the chosen trace are asks to the model's Assembler thread (task 6.3).
    effect(move || {
        let view = ListView { sort: sort.get(), filter: filter.get() };
        let Some(m) = model.get() else { return };
        untracked(|| {
            m.set_view(view);
            nudge(tab);
        });
    });
    effect(move || {
        let id = trace.get();
        let Some(m) = model.get() else { return };
        untracked(|| {
            m.choose(id);
            nudge(tab);
        });
    });
    poll(w, tab);
    link_from_main_view(w, tab);
    let keys = keys(w, tab);
    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .bg(rgb(pal::BG.get()))
        .test_id("otel")
        .child(keys)
        .child(head(tab))
        .child(dynamic(move || {
            if tab.diag_open.get() {
                return untracked(|| diagnostics_list(w, tab));
            }
            let empty = tab.seen.get().1.phase == crate::otel::Phase::Ready && untracked(|| tab.model.get().is_none_or(|m| m.snapshot().span_count == 0));
            if empty {
                return untracked(|| empty_state(w, tab));
            }
            untracked(|| parts(w, tab))
        }))
}

/// The trace list, the waterfall and the span details side by side, with
/// their splitters. When the details do not fit beside the waterfall they
/// lie over its right edge.
fn parts(w: Ws, tab: Tab) -> View {
    let beside = move || tab.span.get().is_some() && !tab.fitted.get().overlay;
    let over = move || tab.span.get().is_some() && tab.fitted.get().overlay;
    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_row()
        .relative()
        .on_layout(move |b: &Bounds<Points>| {
            let v = b.size.width.0;
            if (tab.avail.get_untracked() - v).abs() > 0.5 {
                tab.avail.set(v);
            }
        })
        .child(trace_list(w, tab))
        .child(view().w(px(1.0)).h_full().bg(rgb(pal::LINE.get())))
        .child(waterfall(w, tab))
        .child(when(beside, move || detail(w, tab)))
        .child(when(over, move || detail(w, tab).absolute().top(px(0.0)).bottom(px(0.0)).right(px(0.0)).bg(rgb(pal::BG.get())).test_id("otel-detail-over")))
        .child(splitter(w, tab, Split::List, "otel-split-list", "Drag to resize the trace list; double-click for its usual width"))
        .child(when(move || tab.tree.get().is_some(), move || splitter(w, tab, Split::Name, "otel-split-name", "Drag to resize the span names; double-click for their usual width")))
        .child(when(move || tab.span.get().is_some(), move || splitter(w, tab, Split::Detail, "otel-split-detail", "Drag to resize the span details; double-click for their usual width")))
        .child(guide(tab))
}

// ----- the splitters --------------------------------------------------------------------

/// The config file the widths are kept in, for the whole app.
const WIDTHS_FILE: &str = "otel_tab.tsv";
/// A splitter's strip, wide enough to take, and the line in its middle.
const SPLIT_W: f32 = 6.0;
const SPLIT_LINE: f32 = 2.0;
const GUIDE_W: f32 = 2.0;
/// A width less than this away from the one shown is not a change (a click).
const MOVED: f32 = 0.5;

/// The widths kept from before (the defaults when there are none).
pub fn load_widths() -> Widths {
    crate::config_file::read(WIDTHS_FILE).map(|t| Widths::from_text(&t)).unwrap_or_default()
}

fn set_width(w: Ws, s: Split, v: f32) {
    let was = w.bottom.otel_widths.get_untracked();
    let now = was.with(s, v);
    if now != was {
        w.bottom.otel_widths.set(now);
        crate::config_file::write(WIDTHS_FILE, &now.to_text());
    }
}

impl Fitted {
    fn width(&self, s: Split) -> f32 {
        match s {
            Split::List => self.list,
            Split::Detail => self.detail,
            Split::Name => self.name,
        }
    }
}

/// A splitter held: which, the width it had and where the pointer took it,
/// and how far it may go.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Drag {
    split: Split,
    start: f32,
    x0: f32,
    range: (f32, f32),
}

/// Where in the parts' row splitter `s` is when its part is `v` wide.
fn split_x(tab: Tab, s: Split, v: f32) -> f32 {
    match s {
        Split::List => v,
        Split::Detail => tab.avail.get() - v,
        // The waterfall's rows: past the list and its line, their padding, the names, half their gap.
        Split::Name => tab.fitted.get().list + 1.0 + sp::MD + v + sp::SM / 2.0,
    }
}

fn split_touch(w: Ws, tab: Tab, s: Split, e: &TouchEvent) {
    let Some(p) = e.points.first() else { return };
    let x = p.page.x.0;
    match e.phase {
        TouchPhase::Start => {
            let f = tab.fitted.get_untracked();
            let start = f.width(s);
            tab.guide.set(start);
            tab.drag.set(Some(Drag { split: s, start, x0: x, range: drag_range(s, tab.avail.get_untracked(), &f) }));
        }
        // Only the guide moves: no width is set, no row drawn again.
        TouchPhase::Move => {
            let Some(d) = tab.drag.get_untracked() else { return };
            let now = dragged(s, d.start, x - d.x0, d.range);
            if tab.guide.get_untracked() != now {
                tab.guide.set(now);
            }
        }
        // Let go: the width, once. (None: Esc cancelled it.)
        TouchPhase::End => {
            let Some(d) = tab.drag.get_untracked() else { return };
            tab.drag.set(None);
            let now = tab.guide.get_untracked();
            if (now - d.start).abs() >= MOVED {
                set_width(w, s, now);
            }
        }
        TouchPhase::Cancel => tab.drag.set(None),
    }
}

fn splitter(w: Ws, tab: Tab, s: Split, id: &'static str, label: &'static str) -> View {
    let hover = signal(false);
    let held = move || tab.drag.with(|d| d.is_some_and(|d| d.split == s));
    let inset = (SPLIT_W - SPLIT_LINE) / 2.0;
    let line = view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .left(px(inset))
        .w(px(SPLIT_LINE))
        .bg(move || if hover.get() || held() { rgb(pal::ACCENT.get()) } else { rgba(0) });
    view()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .left(move || Length::from(px(split_x(tab, s, tab.fitted.get().width(s)) - SPLIT_W / 2.0)))
        .w(px(SPLIT_W))
        .cursor(Cursor::ColResize)
        .label(label)
        .test_id(id)
        .on_mouse_enter(move |_: &MouseEvent| hover.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hover.set(false))
        .on_touch(move |e: &TouchEvent| split_touch(w, tab, s, e))
        .on_press(move |e: &PressEvent| {
            if e.clicks == 2 {
                tab.drag.set(None);
                set_width(w, s, Widths::default().get(s));
            }
        })
        .child(line)
}

/// While a splitter is held: the guide line where its part would end, with
/// the width it stands for, and its resize pointer over the whole row. Esc
/// lets go and nothing changes.
fn guide(tab: Tab) -> impl IntoElement {
    when(move || tab.drag.with(|d| d.is_some()), move || {
        let s = tab.drag.with_untracked(|d| d.map_or(Split::List, |d| d.split));
        let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| {
            tab.drag.set(None);
        });
        let label = view()
            .absolute()
            .left(px(sp::SM))
            .top(px(size::ROW_H + sp::SM))
            .h(px(size::BADGE_H))
            .px(px(sp::SM))
            .flex_row()
            .items_center()
            .rounded(px(radius::MD))
            .bg(rgb(pal::BG.get()))
            .test_id("otel-split-guide-label")
            .child(ui(move || SharedString::from(format!("{} px", tab.guide.get().round() as i64))).text_size(px(font::XS)).text_color(rgb(pal::ACCENT.get())));
        let line = view()
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .left(move || Length::from(px(split_x(tab, s, tab.guide.get()) - GUIDE_W / 2.0)))
            .w(px(GUIDE_W))
            .bg(rgb(pal::ACCENT.get()))
            .pointer_events(PointerEvents::None)
            .test_id("otel-split-guide")
            .child(label);
        view()
            .absolute()
            .left(px(0.0))
            .right(px(0.0))
            .top(px(0.0))
            .bottom(px(0.0))
            .cursor(Cursor::ColResize)
            .child(line)
    })
}

/// Looks at the model while the tab is in sight: its version and progress
/// change only when it read more lines, and only then is the tab drawn again.
fn poll(w: Ws, tab: Tab) {
    thread_local! {
        static EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    let epoch = EPOCH.with(|g| {
        g.set(g.get() + 1);
        g.get()
    });
    fn tick(w: Ws, tab: Tab, epoch: u64) {
        if EPOCH.with(|g| g.get()) != epoch {
            return;
        }
        if let Some(m) = tab.model.get_untracked() {
            let now = (m.version(), m.progress());
            if tab.seen.get_untracked() != now {
                // Read to the end: Settings › Plugins shows it as the plugins' last read.
                if now.1.phase == crate::otel::Phase::Ready {
                    let diags = m.snapshot().diagnostics.to_vec();
                    w.file.with_untracked(|f| {
                        if let Some(f) = f {
                            crate::plugins_ui::note_read(w, &f.space, &diags);
                        }
                    });
                }
                tab.seen.set(now);
            }
        }
        set_timeout(POLL, move || {
            if crate::bottom::in_sight(w, crate::bottom::FpTab::Otel) || tab.seen.get_untracked().1.phase != crate::otel::Phase::Ready {
                tick(w, tab, epoch)
            } else {
                // Out of sight and up to date: looked at again when it shows.
                retick_when_shown(w, tab, epoch);
            }
        });
    }
    fn retick_when_shown(w: Ws, tab: Tab, epoch: u64) {
        set_timeout(POLL * 4, move || {
            if EPOCH.with(|g| g.get()) != epoch {
                return;
            }
            if crate::bottom::in_sight(w, crate::bottom::FpTab::Otel) { tick(w, tab, epoch) } else { retick_when_shown(w, tab, epoch) }
        });
    }
    tick(w, tab, epoch);
}

/// How often, and how many times, the tab looks for the snapshot that
/// answers an ask (a sort, a trace chosen) before it waits for its poll.
const NUDGE: std::time::Duration = std::time::Duration::from_millis(16);
const NUDGES: u32 = 12;

/// Looks soon for the snapshot answering an ask, rather than at the next poll.
fn nudge(tab: Tab) {
    fn again(tab: Tab, left: u32) {
        set_timeout(NUDGE, move || {
            let Some(m) = tab.model.get_untracked() else { return };
            let seen = tab.seen.get_untracked();
            if m.version() != seen.0 {
                tab.seen.set((m.version(), m.progress()));
            } else if left > 1 {
                again(tab, left - 1);
            }
        });
    }
    again(tab, NUDGES);
}

thread_local! {
    /// The guard of decision 8, for the tab in sight.
    static GUARD: RefCell<LinkGuard> = RefCell::new(LinkGuard::default());
}

/// The Main View's current line chose a line of a span or of a log record
/// of one: that span is shown. The tab's own move does not come back (decision 8).
fn link_from_main_view(w: Ws, tab: Tab) {
    effect(move || {
        let Some(row) = w.selected.get() else { return };
        untracked(|| {
            if !GUARD.with(|g| g.borrow_mut().should_follow(row)) {
                return;
            }
            let Some(m) = tab.model.get() else { return };
            let Some(src) = w.file.with(|f| f.as_ref().and_then(|f| crate::otel::src_of(&f.space, row))) else { return };
            let Some(key) = m.snapshot().lookup(src) else { return };
            show_span(tab, key.trace_id, key.span_id);
        });
    });
}

/// Opens trace `id` in the waterfall with span `span` chosen (and unfolded
/// to: now when its tree is here, else once a snapshot brings it).
fn show_span(tab: Tab, id: TraceId, span: Option<SpanId>) {
    if tab.trace.get_untracked() != Some(id) {
        tab.trace.set(Some(id));
    }
    let Some(span) = span else { return };
    let here = tab.tree.get_untracked().filter(|t| t.trace_id == id).is_some_and(|t| unfold_to(tab.folds, &t, span));
    tab.reveal.set(if here { None } else { Some(span) });
    tab.span.set(Some(FoldKey::Span(span)));
}

/// Opens the ancestors of span `span` of tree `t`, so it is in sight; false
/// when the tree does not have it (yet).
fn unfold_to(folds: Signal<Folds>, t: &TraceTree, span: SpanId) -> bool {
    let Some(i) = t.rows.iter().position(|r| r.kind == NodeKind::Span && r.span.span_id == span) else { return false };
    let mut f = folds.get_untracked().for_tree(t);
    let mut at = Some(i);
    while let Some(j) = at.and_then(|j| parent_row(t, j)) {
        f.unfold(&t.rows[j]);
        at = Some(j);
    }
    if f != folds.get_untracked() {
        folds.set(f);
    }
    true
}

/// The Main View goes to the line a record was read from.
fn go_to_line(w: Ws, at: Src) {
    let row = w.file.with(|f| f.as_ref().and_then(|f| crate::otel::row_of(&f.space, at)));
    match row {
        Some(row) => {
            GUARD.with(|g| g.borrow_mut().send(row));
            w.show_line(row);
        }
        None => w.say("That line is not in the view (a Filter or another file shows)".to_string()),
    }
}

// ----- the head ------------------------------------------------------------------------

fn head(tab: Tab) -> View {
    let field = input()
        .font_family(crate::kit::mono_family())
        .text_size(px(font::MONO))
        .placeholder("Filter — trace id, span name or service")
        .label("Filter the traces")
        .value(move || tab.filter.get().text)
        .on_change(move |s: &str| tab.filter.update(|f| f.text = s.to_string()))
        .test_id("otel-filter")
        .flex_1()
        .min_w(px(0.0));
    let count = mono(move || {
        let n = tab.traces.with(Visible::len);
        SharedString::from(if tab.filter.with(ListFilter::is_empty) { plural(n, "trace") } else { format!("{} shown", plural(n, "trace")) })
    })
    .text_size(px(font::SM))
    .text_color(rgb(pal::MUTED.get()))
    .test_id("otel-count");
    let errors_only = soft_toggle("Errors only", "otel-errors-only", move || tab.filter.get().errors_only, move || tab.filter.update(|f| f.errors_only = !f.errors_only));
    let clear = when(move || !tab.filter.with(ListFilter::is_empty), move || text_btn("Clear", "otel-filter-clear", move || tab.filter.set(ListFilter::default())));
    let diag = dynamic(move || {
        let _ = tab.seen.get();
        let Some(m) = tab.model.get() else { return view() };
        let snap = m.snapshot();
        let (e, wn) = (snap.diagnostic_count(Level::Error), snap.diagnostic_count(Level::Warning));
        if e + wn == 0 {
            return view();
        }
        let text = match (e, wn) {
            (0, wn) => plural(wn as usize, "warning"),
            (e, 0) => plural(e as usize, "error"),
            (e, wn) => format!("{} · {}", plural(e as usize, "error"), plural(wn as usize, "warning")),
        };
        let (fg, bg) = if e > 0 { (pal::ERROR.get(), pal::ERROR_SOFT.get()) } else { (pal::WARN_TEXT.get(), pal::WARN_SOFT.get()) };
        pressable()
            .rounded(px(radius::MD))
            .label("Lines a rule took but could not read — click to list them")
            .test_id("otel-diag")
            .on_press(move || tab.diag_open.update(|v| *v = !*v))
            .child(chip(text, fg, bg))
    });
    let progress = mono(move || {
        let p = tab.seen.get().1;
        SharedString::from(match p.phase {
            crate::otel::Phase::Ready => String::new(),
            crate::otel::Phase::Building if p.lines_total == 0 => "reading…".to_string(),
            crate::otel::Phase::Building => format!("reading {}%", p.lines_read * 100 / p.lines_total.max(1)),
        })
    })
    .text_size(px(font::SM))
    .text_color(rgb(pal::FAINT.get()))
    .test_id("otel-progress");
    small_bar(false)
        .gap(px(sp::SM))
        .child(ui("Traces").font_weight(font::weight::semibold()).text_color(rgb(pal::FG.get())))
        .child(field_box_on(move || false).h(px(size::BTN)).flex_1().max_w(px(360.0)).child(field))
        .child(errors_only)
        .child(clear)
        .child(count)
        .child(spacer())
        .child(diag)
        .child(progress)
}

// ----- the trace list --------------------------------------------------------------------

fn sort_title(tab: Tab, label: &'static str, by: Option<SortBy>, width: Option<f32>, id: &'static str) -> View {
    let v = match by {
        Some(by) => pressable()
            .label("Sort by this column")
            .test_id(id)
            .on_press(move || tab.sort.set(by))
            .child(ui(label).text_size(px(font::CAP)).text_color(move || rgb(if tab.sort.get() == by { pal::ACCENT.get() } else { pal::MUTED.get() }))),
        None => view().child(ui(label).text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get()))),
    };
    match width {
        Some(wd) => v.w(px(wd)).flex_none(),
        None => v.flex_1().min_w(px(0.0)),
    }
}

fn trace_list(w: Ws, tab: Tab) -> View {
    let titles = view()
        .h(px(size::ROW_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .px(px(sp::MD))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(sort_title(tab, "Root span", Some(SortBy::Start), None, "otel-sort-start"))
        .child(sort_title(tab, "Duration", Some(SortBy::Duration), Some(64.0), "otel-sort-duration"))
        .child(when(move || full_list(tab), move || sort_title(tab, "Spans", None, Some(40.0), "otel-col-spans")))
        .child(when(move || full_list(tab), move || sort_title(tab, "Errors", Some(SortBy::Errors), Some(40.0), "otel-sort-errors")));
    let list = nsh_core::element::list(move || tab.traces.with(Visible::len), move |at| {
        let i = at.index();
        let t = computed(move || tab.traces.with(|v| v.get(i)));
        view().child(dynamic(move || match t.get() {
            Some(t) => untracked(|| trace_row(w, tab, i, t)),
            None => view(),
        }))
    })
    .estimated_item_size(px(size::ROW_H * 2.0))
    .empty(
        view().p(px(sp::LG)).gap(px(sp::SM)).child(ui("No trace matches the filter.").text_color(rgb(pal::FAINT.get())).test_id("otel-no-match")).child(text_btn("Clear the filter", "otel-no-match-clear", move || tab.filter.set(ListFilter::default()))),
    )
    .flex_1()
    .min_h(px(0.0));
    view()
        .w(move || Length::from(px(tab.fitted.get().list)))
        .flex_none()
        .h_full()
        .flex_col()
        .focusable(true)
        .element_ref(&tab.list_ref)
        .on_focus(move || tab.pane.set(Some(Pane::List)))
        .on_blur(move || tab.pane.update(|p| if *p == Some(Pane::List) { *p = None }))
        .test_id("otel-traces")
        .child(titles)
        .child(list)
}

fn trace_row(w: Ws, tab: Tab, i: usize, t: TraceSummary) -> View {
    let id = t.trace_id;
    let chosen = move || tab.trace.get() == Some(id);
    let errors = t.error_count;
    let span_count = t.span_count;
    let name = root_label(&t).to_string();
    list_row_on(chosen)
        .h(px(size::ROW_H * 2.0))
        .label(format!("Trace {id}"))
        .test_id(&format!("otel-trace-{i}"))
        .on_press(move || {
            tab.cursor.set(i);
            tab.trace.set(Some(id));
            tab.span.set(None);
            tab.list_ref.focus();
            let _ = w;
        })
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_col()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(sp::XS))
                        .child(when(move || errors > 0, move || dot(pal::ERROR.get(), size::DOT).test_id("otel-trace-error")))
                        .child(ui(name.clone()).truncate().text_color(rgb(if t.has_root { pal::FG.get() } else { pal::MUTED.get() }))),
                )
                .child(mono(format!("{} · {} · {}", t.root_service, time_text(t.start_ns), &id.to_string()[..8])).truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
        )
        .child(mono(duration_text(t.duration_ns())).w(px(64.0)).flex_none().text_size(px(font::SM)))
        .child(when(move || full_list(tab), move || mono(span_count.to_string()).w(px(40.0)).flex_none().text_size(px(font::SM)).text_color(rgb(pal::MUTED.get()))))
        .child(when(move || full_list(tab), move || mono(errors.to_string()).w(px(40.0)).flex_none().text_size(px(font::SM)).text_color(rgb(if errors > 0 { pal::ERROR.get() } else { pal::FAINT.get() }))))
}

/// Whether the trace list is wide enough for its Spans and Errors columns.
fn full_list(tab: Tab) -> bool {
    tab.fitted.get().list >= LIST_FULL
}

// ----- the waterfall --------------------------------------------------------------------

fn waterfall(w: Ws, tab: Tab) -> View {
    let list = nsh_core::element::list(move || tab.rows.with(Vec::len), move |at| {
        let i = at.index();
        let row = computed(move || {
            let n = tab.rows.with(|r| r.get(i).copied())?;
            tab.tree.with(|t| t.as_ref().map(|t| (t.clone(), n)))
        });
        view().child(dynamic(move || match row.get() {
            Some((t, n)) => {
                let _ = tab.folds.get();
                untracked(|| span_row(w, tab, &t, n))
            }
            None => view(),
        }))
    })
    .estimated_item_size(px(size::ROW_H))
    .empty(view().p(px(sp::LG)).child(ui("Choose a trace on the left to see its spans.").text_color(rgb(pal::FAINT.get())).test_id("otel-no-trace")))
    .flex_1()
    .min_h(px(0.0));
    let scale = dynamic(move || {
        let Some(t) = tab.tree.get() else { return view() };
        let total = t.end_ns.saturating_sub(t.start_ns);
        // As many labels as the lane holds; each from its tick, the last ending at the lane's end.
        let f = tab.fitted.get();
        let n = scale_steps(f.fall - 2.0 * sp::MD - f.name - sp::SM);
        let mut v = view().flex_1().min_w(px(0.0)).h(px(size::ROW_H - 2.0 * sp::SM)).relative().overflow_hidden().test_id("otel-scale");
        for q in 0..=n {
            let label = view().absolute().top(px(0.0)).child(mono(duration_text(total * q / n)).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())));
            v = v.child(if q == n { label.right(px(0.0)) } else { label.left(relative(q as f32 / n as f32)) });
        }
        view().flex_row().items_center().w_full().child(view().w(move || Length::from(px(tab.fitted.get().name))).flex_none().child(mono(format!("{} · {}", plural(t.rows.len(), "span"), &t.trace_id.to_string()[..8])).text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get())))).child(v)
    });
    view()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .flex_col()
        .overflow_hidden()
        .focusable(true)
        .element_ref(&tab.fall_ref)
        .on_focus(move || tab.pane.set(Some(Pane::Waterfall)))
        .on_blur(move || tab.pane.update(|p| if *p == Some(Pane::Waterfall) { *p = None }))
        .test_id("otel-waterfall")
        .child(view().h(px(size::ROW_H)).flex_none().flex_row().items_center().px(px(sp::MD)).border_b(px(1.0)).border_color(rgb(pal::LINE_SOFT.get())).child(scale))
        .child(list)
}

fn bar_color(r: &TreeRow) -> u32 {
    if r.span.status == StatusCode::Error {
        pal::ERROR.get()
    } else if r.kind != NodeKind::Span {
        pal::FAINT.get()
    } else {
        pal::FIELD_FG[service_color(&r.span.service)].get()
    }
}

fn span_row(w: Ws, tab: Tab, t: &ByPtr<TraceTree>, n: usize) -> View {
    let r = &t.rows[n];
    let key = fold_key(r);
    let folded = tab.folds.with_untracked(|f| f.is_folded(r));
    let b = bar(t, r);
    let color = bar_color(r);
    let chosen = move || tab.span.get() == Some(key);
    let name = r.span.name.to_string();
    let hint = node_hint(r.kind);
    let has_children = r.has_children;
    let row_ref = r.clone();
    let tree = t.clone();
    let toggle = move || {
        let r = &tree.rows[n];
        tab.folds.update(|f| f.toggle(r));
    };
    let chevron = if has_children {
        box_btn(size::ICON_LG, size::ICON_LG, radius::SM)
            .flex_none()
            .label(if folded { "Open" } else { "Fold" })
            .test_id(&format!("otel-fold-{n}"))
            .on_press(toggle)
            .child(icon(if folded { ic::CHEV_RIGHT } else { ic::CHEV_DOWN }, size::ICON_XS).text_color(rgb(pal::MUTED.get())))
    } else {
        view().w(px(size::ICON_LG)).flex_none()
    };
    let mut name_cell = view()
        .w(move || Length::from(px(tab.fitted.get().name)))
        .flex_none()
        .overflow_hidden()
        .flex_row()
        .items_center()
        .gap(px(sp::XXS))
        .pl(px(r.depth as f32 * INDENT))
        .child(chevron)
        .child(ui(name).truncate().flex_1().min_w(px(0.0)).text_size(px(font::SM)).text_color(rgb(if r.kind == NodeKind::Span { pal::FG.get() } else { pal::MUTED.get() })));
    if r.clock_skew {
        name_cell = name_cell.child(view().label("Starts before its parent: the clocks of their hosts differ").test_id(&format!("otel-skew-{n}")).child(ui("⚠").text_size(px(font::SM)).text_color(rgb(pal::WARN_TEXT.get()))));
    }
    let mut bar_v = view()
        .absolute()
        .top(px(6.0))
        .bottom(px(6.0))
        .left(relative(b.left))
        .w(relative(b.width))
        .rounded(px(radius::XS))
        .test_id(&format!("otel-bar-{n}"));
    bar_v = if r.open || r.kind != NodeKind::Span {
        // Open (no end yet), or a made-up row: a dashed outline.
        bar_v.border_1().border_dashed().border_color(rgb(color)).bg(rgb(pal::tint(color, 0.15)))
    } else {
        bar_v.bg(rgb(color))
    };
    let mut lane = view().flex_1().min_w(px(0.0)).h_full().relative().child(bar_v);
    for (j, (x, l)) in log_dots(t, r).into_iter().zip(r.logs.iter()).enumerate() {
        let src = l.src;
        let sev = l.severity;
        let model = tab.model;
        lane = lane.child(
            view()
                .absolute()
                .top(px(4.0))
                .left(relative(x))
                .w(px(3.0))
                .h(px(size::ROW_H - 8.0))
                .bg(rgb(if sev.0 >= log_core::telemetry::Severity::ERROR.0 { pal::ERROR.get() } else { pal::FG2.get() }))
                .cursor_pointer()
                .label(move || SharedString::from(model.get().and_then(|m| m.full_log(src)).map_or_else(|| "A log record".to_string(), |l| l.body)))
                .test_id(&format!("otel-log-{n}-{j}"))
                .on_press(move || go_to_line(w, src)),
        );
    }
    let trace_id = t.trace_id;
    let span_id = (r.kind == NodeKind::Span).then_some(r.span.span_id);
    let src = row_ref.span.src;
    let mut row = list_row_on(chosen)
        .px(px(sp::MD))
        .gap(px(sp::SM))
        .test_id(&format!("otel-span-{n}"))
        .on_press(move || {
            tab.span.set(Some(key));
            tab.fall_ref.focus();
            if span_id.is_some() {
                go_to_line(w, src);
            }
            let _ = trace_id;
        })
        .child(name_cell)
        .child(lane);
    if let Some(h) = hint {
        row = row.label(h);
    }
    row
}

// ----- the span's details ---------------------------------------------------------------

/// One line of the details: a heading, a key and its value, a log record, or a button.
#[derive(Clone, PartialEq)]
enum Line {
    Head(String),
    Kv(String, String),
    Log(String, Src),
    Note(String),
}

fn attrs_lines(out: &mut Vec<Line>, title: &str, attrs: &Attrs) {
    if attrs.is_empty() {
        return;
    }
    out.push(Line::Head(title.to_string()));
    out.extend(attrs.iter().map(|(k, v): &(String, AttrValue)| Line::Kv(k.clone(), v.to_string())));
}

/// What the details say of the span chosen: its own fields first, then
/// what is read again from its line (attributes, events), then its logs.
fn detail_lines(tab: Tab, t: &TraceTree, r: &TreeRow, full: Option<&SpanRec>) -> Vec<Line> {
    let mut out = vec![Line::Head(r.span.name.to_string())];
    if let Some(h) = node_hint(r.kind) {
        out.push(Line::Note(h.to_string()));
    }
    out.push(Line::Kv("kind".into(), r.span.kind.name().to_string()));
    let status = match r.span.status {
        StatusCode::Unset => "UNSET",
        StatusCode::Ok => "OK",
        StatusCode::Error => "ERROR",
    };
    let msg = full.map(|f| f.status_message.clone()).filter(|m| !m.is_empty());
    out.push(Line::Kv("status".into(), msg.map_or_else(|| status.to_string(), |m| format!("{status} · {m}"))));
    out.push(Line::Kv("start".into(), time_text(r.start_ns)));
    let dur = duration_text(r.end_ns.saturating_sub(r.start_ns));
    out.push(Line::Kv("duration".into(), if r.open { format!("{dur} so far (no end yet)") } else { format!("{dur} · {}% of the trace", share_of_trace(t, r)) }));
    out.push(Line::Kv("service".into(), r.span.service.to_string()));
    out.push(Line::Kv("trace id".into(), t.trace_id.to_string()));
    if r.kind == NodeKind::Span {
        out.push(Line::Kv("span id".into(), r.span.span_id.to_string()));
    }
    if let Some(p) = r.span.parent {
        out.push(Line::Kv("parent".into(), p.to_string()));
    }
    if let Some(f) = full {
        if !f.scope.is_empty() {
            out.push(Line::Kv("scope".into(), f.scope.clone()));
        }
        attrs_lines(&mut out, "Attributes", &f.attrs);
        attrs_lines(&mut out, "Resource", &f.resource);
        if !f.events.is_empty() {
            out.push(Line::Head("Events".into()));
            for e in &f.events {
                out.push(Line::Kv(format!("+{}", duration_text(e.time_ns.saturating_sub(r.start_ns))), e.name.clone()));
            }
        }
    } else if r.kind == NodeKind::Span {
        out.push(Line::Note("Its attributes could not be read again from its line.".into()));
    }
    if !r.logs.is_empty() {
        out.push(Line::Head(format!("Logs ({})", r.logs.len())));
        let m = tab.model.get_untracked();
        for l in &r.logs {
            let body = m.as_ref().and_then(|m| m.full_log(l.src)).map_or_else(|| "a log record".to_string(), |l| l.body);
            out.push(Line::Log(format!("+{}  {body}", duration_text(l.time_ns.saturating_sub(r.start_ns))), l.src));
        }
    }
    out
}

fn detail(w: Ws, tab: Tab) -> View {
    let lines = computed(move || {
        let key = tab.span.get()?;
        let _ = tab.seen.get().0;
        let t = tab.tree.get()?;
        let r = t.rows.iter().find(|r| fold_key(r) == key)?.clone();
        untracked(|| {
            let full = (r.kind == NodeKind::Span).then(|| tab.model.get().and_then(|m| m.full_span(t.trace_id, &r.span))).flatten();
            Some((detail_lines(tab, &t, &r, full.as_deref()), r.span.src, r.kind == NodeKind::Span))
        })
    });
    let list = nsh_core::element::list(move || lines.with(|l| l.as_ref().map_or(0, |l| l.0.len())), move |at| {
        let i = at.index();
        let line = computed(move || lines.with(|l| l.as_ref().and_then(|l| l.0.get(i).cloned())));
        view().child(dynamic(move || match line.get() {
            Some(l) => untracked(|| detail_line(w, i, l)),
            None => view(),
        }))
    })
    .estimated_item_size(px(size::ROW_H))
    .content_padding_bottom(px(sp::LG))
    .flex_1()
    .min_h(px(0.0));
    let open_line = dynamic(move || match lines.get() {
        Some((_, src, true)) => text_btn("Open its line", "otel-open-line", move || go_to_line(w, src)),
        _ => view(),
    });
    view()
        .w(move || Length::from(px(tab.fitted.get().detail)))
        .flex_none()
        .h_full()
        .flex_col()
        .border_l(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("otel-detail")
        .child(
            view()
                .h(px(size::ROW_H))
                .flex_none()
                .flex_row()
                .items_center()
                .px(px(sp::MD))
                .child(ui("Span").font_weight(font::weight::semibold()))
                .child(spacer())
                .child(open_line)
                .child(box_btn(size::BTN_SM, size::BTN_SM, radius::MD).label("Close").test_id("otel-detail-close").on_press(move || tab.span.set(None)).child(icon(ic::CLOSE, size::ICON_SM).text_color(rgb(pal::MUTED.get())))),
        )
        .child(list)
}

fn detail_line(w: Ws, i: usize, l: Line) -> View {
    match l {
        Line::Head(t) => view().pt(px(sp::MD)).px(px(sp::MD)).child(section_cap(t)),
        Line::Note(t) => view().px(px(sp::MD)).child(ui(t).whitespace_normal().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
        Line::Kv(k, v) => {
            let copy = v.clone();
            row_btn()
                .px(px(sp::MD))
                .gap(px(sp::SM))
                .min_h(px(size::ROW_H))
                .label("Click to copy the value")
                .test_id(&format!("otel-kv-{i}"))
                .on_press(move || {
                    let _ = set_clipboard_text(copy.clone());
                    w.say("Copied".to_string());
                })
                .child(mono(k).w(px(110.0)).flex_none().truncate().text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())))
                .child(mono(v).flex_1().min_w(px(0.0)).whitespace_normal().text_size(px(font::SM)))
        }
        Line::Log(t, src) => row_btn()
            .px(px(sp::MD))
            .gap(px(sp::SM))
            .min_h(px(size::ROW_H))
            .label("Open its line in the view above")
            .test_id(&format!("otel-detail-log-{i}"))
            .on_press(move || go_to_line(w, src))
            .child(mono(t).flex_1().min_w(px(0.0)).truncate().text_size(px(font::SM))),
    }
}

// ----- diagnostics, the empty state, keys --------------------------------------------

fn diagnostics_list(w: Ws, tab: Tab) -> View {
    let groups: Vec<DiagGroup> = tab.model.get_untracked().map(|m| m.snapshot().diagnostics.to_vec()).unwrap_or_default();
    let mut v = view().flex_1().min_h(px(0.0)).flex_col().p(px(sp::MD)).gap(px(sp::XS)).test_id("otel-diag-list");
    v = v.child(view().flex_row().items_center().child(section_cap("Lines the reader took but could not read")).child(spacer()).child(text_btn("Back to the traces", "otel-diag-back", move || tab.diag_open.set(false))));
    // The plugin of each file, named with its version (task 11.3).
    let plugins: Vec<Option<String>> = w.file.with_untracked(|f| f.as_ref().map(|f| (0..f.space.files.len()).map(|i| crate::plugins_ui::file_plugin(&f.space, i).map(|n| crate::plugins_ui::plugin_label(&n))).collect()).unwrap_or_default());
    for (i, g) in groups.into_iter().enumerate() {
        let shown = diag_text(plugins.get(g.first.file as usize).and_then(Option::as_deref), &g);
        let at = g.first;
        let color = if g.level == Level::Error { pal::ERROR.get() } else { pal::WARN_TEXT.get() };
        v = v.child(
            row_btn()
                .min_h(px(size::ROW_H))
                .gap(px(sp::SM))
                .label("Open the first line it happened on")
                .test_id(&format!("otel-diag-{i}"))
                .on_press(move || go_to_line(w, at))
                .child(dot(color, size::DOT))
                .child(mono(shown).flex_1().min_w(px(0.0)).truncate().text_size(px(font::SM)))
                .child(mono(plural(g.count as usize, "line")).text_size(px(font::SM)).text_color(rgb(pal::MUTED.get()))),
        );
    }
    v
}

/// The Reader Plugin a file of the shown Log Space names that is not installed.
fn missing_plugin(w: Ws) -> Option<String> {
    w.file.with_untracked(|f| {
        let sp = &f.as_ref()?.space;
        (0..sp.files.len()).filter_map(|i| crate::plugins_ui::file_plugin(sp, i)).find(|n| !crate::plugins_ui::is_installed(n))
    })
}

fn empty_state(w: Ws, tab: Tab) -> View {
    let snap = tab.model.get_untracked().map(|m| m.snapshot());
    let errors = snap.as_ref().map_or(0, |s| s.diagnostic_count(Level::Error));
    // The most common error (spec `otel-viewer`, "Trạng thái trống").
    let top = snap.as_ref().and_then(|s| s.diagnostics.iter().filter(|g| g.level == Level::Error).max_by_key(|g| g.count).map(|g| g.to_string()));
    let missing = missing_plugin(w);
    let text = empty_text(missing.as_deref(), errors, top.as_deref());
    let buttons = match missing {
        // Not installed: Settings › Plugins in place of the Telemetry Reader.
        Some(_) => view().flex_row().gap(px(sp::SM)).child(action_btn("Open Settings › Plugins", "otel-open-plugins", true, move || crate::plugins_ui::open(w))),
        None => view()
            .flex_row()
            .gap(px(sp::SM))
            .child(action_btn(TELEMETRY_READER, "otel-telemetry-reader", true, move || edit_reader(w)))
            .child(when(move || errors > 0, move || action_btn("See the errors", "otel-empty-diag", false, move || tab.diag_open.set(true)))),
    };
    view().flex_1().p(px(sp::XL)).gap(px(sp::MD)).test_id("otel-empty").child(ui(text).whitespace_normal().text_color(rgb(pal::MUTED.get())).test_id("otel-empty-text")).child(buttons)
}

/// The Log Format reading the shown Log Space, as "Telemetry Reader…" opens it.
fn reading_format(w: Ws) -> Option<String> {
    w.file.with_untracked(|f| f.as_ref().and_then(|f| crate::otel::mapping_format(&f.space)))
}

/// "Telemetry Reader…" (and "Choose a Reader Plugin…"): the Log Format editor of the
/// format that reads the Log Space, at its Telemetry section.
pub fn edit_reader(w: Ws) {
    match reading_format(w) {
        Some(name) => crate::plugins_ui::edit_reader(w, &name),
        None => w.say("No Log Format reads this Log Space: choose one for its files first".to_string()),
    }
}

/// "OpenTelemetry: Show Traces" on a Log Space with no telemetry: says why, with
/// "Choose a Reader Plugin…" when a Log Format reads it.
pub fn say_no_telemetry(w: Ws) {
    match reading_format(w) {
        Some(name) => w.say_with(no_telemetry_text(Some(&name)), ToastAction::ChooseReader { format: name }),
        None => w.say(no_telemetry_text(None)),
    }
}

/// `j`/`k`/Enter while the list has the keyboard; ↑/↓/←/→ in the waterfall.
fn keys(w: Ws, tab: Tab) -> View {
    let _ = w;
    let list_keys = when(move || tab.pane.get() == Some(Pane::List), move || {
        let o = KeyOptions { for_focus: true, ..KeyOptions::default() };
        let step = move |d: isize| {
            let n = tab.traces.with(Visible::len);
            if n == 0 {
                return;
            }
            let at = (tab.cursor.get_untracked() as isize + d).clamp(0, n as isize - 1) as usize;
            tab.cursor.set(at);
            if let Some(t) = tab.traces.with_untracked(|v| v.get(at)) {
                tab.trace.set(Some(t.trace_id));
                tab.span.set(None);
            }
        };
        on_key_with("j", o, move |_| step(1));
        on_key_with("k", o, move |_| step(-1));
        on_key_with("down", o, move |_| step(1));
        on_key_with("up", o, move |_| step(-1));
        on_key_with("enter", o, move |_| tab.fall_ref.focus());
        view()
    });
    let fall_keys = when(move || tab.pane.get() == Some(Pane::Waterfall), move || {
        let o = KeyOptions { for_focus: true, ..KeyOptions::default() };
        // The chosen row's place among the rows in sight.
        let at = move || -> Option<(ByPtr<TraceTree>, usize, usize)> {
            let t = tab.tree.get_untracked()?;
            let key = tab.span.get_untracked();
            let rows = tab.rows.get_untracked();
            let pos = key.and_then(|k| rows.iter().position(|&n| fold_key(&t.rows[n]) == k)).unwrap_or(0);
            let n = *rows.get(pos)?;
            Some((t, pos, n))
        };
        let step = move |d: isize| {
            let Some((t, pos, _)) = at() else { return };
            let rows = tab.rows.get_untracked();
            let p = (pos as isize + d).clamp(0, rows.len() as isize - 1) as usize;
            tab.span.set(Some(fold_key(&t.rows[rows[p]])));
        };
        on_key_with("down", o, move |_| step(1));
        on_key_with("up", o, move |_| step(-1));
        on_key_with("j", o, move |_| step(1));
        on_key_with("k", o, move |_| step(-1));
        on_key_with("left", o, move |_| {
            let Some((t, _, n)) = at() else { return };
            let mut f = tab.folds.get_untracked();
            if f.fold(&t.rows[n]) {
                tab.folds.set(f);
            } else if let Some(p) = parent_row(&t, n) {
                tab.span.set(Some(fold_key(&t.rows[p])));
            }
        });
        on_key_with("right", o, move |_| {
            let Some((t, _, n)) = at() else { return };
            let mut f = tab.folds.get_untracked();
            if f.unfold(&t.rows[n]) {
                tab.folds.set(f);
            }
        });
        view()
    });
    view().absolute().w(px(0.0)).h(px(0.0)).child(list_keys).child(fall_keys)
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
                src_count: 1,
                end_src: None,
                end_count: 0,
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
        r.logs.push(log_core::telemetry::assemble::LogRef { time_ns: 1_380, span_id: None, severity: Default::default(), src: Src { file: 0, line: 9 }, count: 1 });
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
        assert_eq!(time_text(1_796_551_512_481_000_000), "10:05:12.481");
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

    #[test]
    fn a_wide_tab_gives_every_part_the_width_it_was_set_to() {
        let f = fit(1600.0, Widths::default(), true);
        assert_eq!((f.list, f.detail, f.name, f.overlay), (300.0, 320.0, 240.0, false));
        assert_eq!(f.fall, 980.0);
    }

    #[test]
    fn a_narrow_tab_keeps_the_waterfall_and_lays_the_details_over_it() {
        // 440 px, the group's narrowest: the list gives way down to its least, the waterfall keeps its room.
        let f = fit(440.0, Widths::default(), true);
        assert_eq!(f.list, LIST_MIN);
        assert!(f.overlay, "the details over the waterfall");
        assert_eq!(f.fall, 240.0);
        assert_eq!(f.detail, 240.0, "at most the waterfall's width, never under its least");
        // Without details nothing lies over it.
        let f = fit(440.0, Widths::default(), false);
        assert!(!f.overlay);
        assert_eq!(f.detail, 0.0);
    }

    #[test]
    fn the_details_lie_beside_the_waterfall_once_they_fit() {
        let w = Widths::default();
        assert!(fit(300.0 + 240.0 + 319.0, w, true).overlay);
        assert!(!fit(300.0 + 240.0 + 320.0, w, true).overlay);
    }

    #[test]
    fn the_name_column_leaves_the_bars_their_lane() {
        let f = fit(700.0, Widths { name: 900.0, ..Widths::default() }, false);
        assert_eq!(f.name, f.fall - LANE_MIN);
        let f = fit(700.0, Widths { name: 10.0, ..Widths::default() }, false);
        assert_eq!(f.name, NAME_MIN);
    }

    #[test]
    fn a_drag_stops_where_another_part_would_get_too_narrow() {
        let f = fit(1200.0, Widths::default(), true);
        let r = drag_range(Split::List, 1200.0, &f);
        assert_eq!(r, (LIST_MIN, 1200.0 - WATERFALL_MIN - 320.0));
        assert_eq!(dragged(Split::List, 300.0, 5000.0, r), r.1);
        assert_eq!(dragged(Split::List, 300.0, -5000.0, r), LIST_MIN);
        // The details' splitter is their left edge: going left makes them wider.
        let r = drag_range(Split::Detail, 1200.0, &f);
        assert_eq!(dragged(Split::Detail, 320.0, -100.0, r), 420.0);
        assert_eq!(dragged(Split::Detail, 320.0, -5000.0, r), 1200.0 - 300.0 - WATERFALL_MIN);
        let r = drag_range(Split::Name, 1200.0, &f);
        assert_eq!(r.1, f.fall - LANE_MIN);
    }

    #[test]
    fn the_time_scale_has_as_many_labels_as_its_lane_holds() {
        assert_eq!(scale_steps(0.0), 1);
        assert_eq!(scale_steps(153.0), 1);
        assert_eq!(scale_steps(250.0), 2);
        assert_eq!(scale_steps(2000.0), 4);
    }

    #[test]
    fn widths_are_kept_as_text_and_a_bad_line_keeps_its_default() {
        let w = Widths { list: 412.0, detail: 280.0, name: 199.0 };
        assert_eq!(Widths::from_text(&w.to_text()), w);
        let got = Widths::from_text("list\tabc\ndetail\t-4\nname\t150\nother\t9\n");
        assert_eq!(got, Widths { name: 150.0, ..Widths::default() });
        assert_eq!(Widths::from_text(""), Widths::default());
    }

    #[test]
    fn a_plugins_diagnostic_names_it_and_its_version() {
        use log_core::telemetry::convert::Reason;
        let g = DiagGroup { field: "trace id", reason: Reason::Said("not hex/uuid/base64".into()), level: Level::Error, count: 120, first: Src { file: 0, line: 4 } };
        assert_eq!(diag_text(Some("logcat-otel 0.1.0"), &g), "logcat-otel 0.1.0 · trace id: not hex/uuid/base64");
        assert_eq!(diag_text(None, &g), "trace id: not hex/uuid/base64");
    }

    #[test]
    fn the_empty_tab_names_a_plugin_not_installed_before_any_error() {
        assert_eq!(empty_text(Some("logcat-otel"), 1, Some("plugin: logcat-otel is not installed")), "Plugin logcat-otel is not installed");
        assert_eq!(empty_text(None, 3, Some("span id: missing")), "No span was read: 3 lines could not be read. The most common: span id: missing");
        assert_eq!(empty_text(None, 0, None), "No span was read from this Log Space's lines.");
    }

    #[test]
    fn show_traces_without_telemetry_names_the_log_format() {
        assert!(no_telemetry_text(Some("Logcat (threadtime)")).contains("Logcat (threadtime) has no Reader Plugin"));
        assert_eq!(no_telemetry_text(None), NO_TELEMETRY);
        assert_eq!((TELEMETRY_READER, CHOOSE_READER), ("Telemetry Reader…", "Choose a Reader Plugin…"));
    }
}
