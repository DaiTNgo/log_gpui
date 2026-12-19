//! The Telemetry Model of a Log Space (change `otel-viewer-tab`, group 5):
//! its lines read as OpenTelemetry spans and log records, for the
//! OpenTelemetry group of the Bottom View. No nsh in here: the tab (task 7)
//! reads a [`Model`] and redraws when its [`Model::version`] moves.
//!
//! - [`has_telemetry`] says, cheaply, whether the group is there at all.
//! - [`Model::start`] builds the model the first time it is asked for, on a
//!   thread of its own: each Source File is read through its Line Index a
//!   batch at a time, with no Row Cache, by the file's Telemetry Mapping or
//!   the OTLP reader; each batch's light records (a `ReadOut`) go over a
//!   channel to the model's Assembler thread (change `reader-plugins`, group
//!   6). The Main View is never waited on.
//! - The Assembler thread pushes the batches into one `Assembler` per Log
//!   Space, makes again only the summaries of the traces a batch changed,
//!   and publishes a [`Snapshot`] (the trace list sorted and filtered as the
//!   tab asks, the chosen trace's tree, the diagnostics, the lines of the
//!   records) through an `ArcSwap`, at most every [`PUBLISH_EVERY`] and only
//!   when something changed. The tab reads [`Model::snapshot`]: no lock, no
//!   walk over the spans, no sort on the UI thread. Sort, filter and the
//!   chosen trace are requests to that thread ([`Model::set_view`],
//!   [`Model::choose`]).
//! - [`Model::follow`] takes a later build of the same Live Log Space: only
//!   the lines it gained are read, through the same path.
//! - [`Model::full_span`] reads a chosen span whole (attributes, events,
//!   links) from its line again, the way the Inspector reads a line, and
//!   keeps what it read for the spans of that trace.
//!
//! Which reader a file goes through (design decision 3): the OTLP reader
//! when its Log Format is "OTLP JSON Lines" or its first non-blank line is
//! OTLP; else its Log Format's Telemetry Mapping; else none. The Log Format
//! is the one the file reads with alone (its Source File's), else the Log
//! Space's. A Continuation Line goes with its Parent Line.

use crate::space::Space;
use log_core::log_format::LogFormat;
use log_core::model::LogEntry;
use log_core::space_view::ParsedFile;
use arc_swap::ArcSwap;
use log_core::telemetry::assemble::{SpanCore, SrcLookup, Summaries};
use log_core::telemetry::diag::{DiagGroup, Level};
use log_core::plugin::{Batch as PluginBatch, LoadedPlugin, Session as PluginSession, to_model};
use log_core::telemetry::convert::Reason;
use log_core::telemetry::mapping::{ColumnsSpec, LineInput, PluginRef, TelemetrySpec, map_line};
use log_core::telemetry::model::{Lines, ReadDiag};
use log_core::telemetry::{Assembler, FullOut, LogRec, ReadOut, ReadOutBuilder, Record, SpanId, SpanKey, SpanRec, Src, StatusCode, TraceId, TraceSummary, TraceTree, attr, otlp};
use std::cell::RefCell;
use std::cmp::Ordering as CmpOrdering;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// Lines looked at for a file's first non-blank line.
const FIRST_LINES: usize = 64;
/// Lines read and mapped between two hand-overs to the Assembler (a Log Format's columns).
const BATCH: usize = 4096;
/// The same for OTLP lines: each is a whole request, often long.
const OTLP_BATCH: usize = 1024;
/// The most Continuation Lines read again with a chosen line.
const CONT_MAX: usize = 1024;
/// Continuation Lines read again at a time with a chosen line.
const CONT_STEP: usize = 32;
/// The Assembler thread publishes a new snapshot at most this often while batches come.
pub const PUBLISH_EVERY: Duration = Duration::from_millis(100);
/// Batches waiting for the Assembler thread before the reader waits for it.
const QUEUE: usize = 16;
/// Messages taken at a time before the Assembler thread looks whether to publish.
const DRAIN_MAX: usize = 64;

/// How a file's lines become records.
#[derive(Clone)]
enum Way {
    Otlp,
    Columns(Arc<ColumnsSpec>),
    /// The Reader Plugin the Log Format names, with the settings JSON it is given.
    Plugin(Arc<LoadedPlugin>, Arc<str>),
    /// The Log Format names a plugin that cannot be used: why (one diagnostic of the file).
    Missing(Arc<str>),
}

/// How a file is read by the plugin `p` names: loaded, or why it cannot be.
fn plugin_way(p: &PluginRef) -> Way {
    match crate::plugins::load(&p.name) {
        Ok(l) => {
            let settings = l.manifest.settings_json(Some(&p.settings));
            Way::Plugin(l, Arc::from(settings))
        }
        Err(why) => Way::Missing(Arc::from(why)),
    }
}

/// The Log Format file `i` is read with for its telemetry: its own (the one it
/// reads with alone), else the Log Space's; and whether it is its own.
fn file_format(space: &Space, i: usize) -> (Option<&LogFormat>, bool) {
    match space.alone_reading(i) {
        Some(f) => (Some(f), true),
        None => (space.reading.format.as_ref(), false),
    }
}

/// The name of the Log Format whose Telemetry Mapping reads the Log Space
/// (the first file with one), else that of its first file: the one "Edit
/// Telemetry Mapping" opens.
pub fn mapping_format(space: &Space) -> Option<String> {
    let n = space.files.len();
    (0..n)
        .find_map(|i| file_format(space, i).0.filter(|f| f.telemetry.is_some()))
        .or_else(|| (n > 0).then(|| file_format(space, 0).0).flatten())
        .map(|f| f.name.clone())
}

/// Whether the first non-blank line of `parsed` is OTLP; `None` while it has
/// no non-blank line among its first [`FIRST_LINES`].
fn first_line_is_otlp(parsed: &ParsedFile) -> Option<bool> {
    let mut found = None;
    parsed.raw_lines(0..FIRST_LINES, &mut |_, text, _| {
        if found.is_none() && !text.trim().trim_start_matches('\u{feff}').trim().is_empty() {
            found = Some(otlp::is_otlp_first_line(text));
        }
    });
    found
}

/// [`first_line_is_otlp`] of file `i`, read once per build of the Log Space
/// (its lineage: the files of a lineage stay the same) once it has a line.
fn first_line_is_otlp_of(space: &Space, i: usize) -> Option<bool> {
    static SEEN: Mutex<Option<HashMap<(u64, usize), bool>>> = Mutex::new(None);
    let key = (space.lineage(), i);
    if let Some(&b) = SEEN.lock().unwrap().get_or_insert_with(HashMap::new).get(&key) {
        return Some(b);
    }
    let found = first_line_is_otlp(space.file_parsed(i)?)?;
    let mut seen = SEEN.lock().unwrap();
    let seen = seen.get_or_insert_with(HashMap::new);
    if seen.len() > 4096 {
        seen.clear();
    }
    seen.insert(key, found);
    Some(found)
}

/// How file `i` is read: `Some(None)` it has no telemetry, `None` not known
/// yet (a Live file with no non-blank line, and a Log Format that names no
/// reader). The reader its Log Format names wins; only a Log Format that
/// names none lets an OTLP first line choose the OTLP reader (change
/// `reader-plugins`, task 7.6).
fn decide(space: &Space, i: usize) -> Option<Option<Way>> {
    match file_format(space, i).0.and_then(|f| f.telemetry.as_ref()) {
        Some(TelemetrySpec::Plugin(p)) => Some(Some(plugin_way(p))),
        Some(TelemetrySpec::Otlp) => Some(Some(Way::Otlp)),
        Some(TelemetrySpec::Columns(c)) => Some(Some(Way::Columns(Arc::new(c.clone())))),
        None => Some(first_line_is_otlp_of(space, i)?.then_some(Way::Otlp)),
    }
}

/// Whether the Log Space has telemetry, so the OpenTelemetry group of the
/// Bottom View is there (task 5.1): a Source File whose Log Format has a
/// Telemetry Mapping (or is "OTLP JSON Lines"), or whose first non-blank
/// line is OTLP. Cheap: nothing is mapped; a file's first lines are read
/// once per build of the Log Space. Says nothing of whether a line maps to
/// a span: the tab then shows its empty state with the diagnostics.
pub fn has_telemetry(space: &Space) -> bool {
    (0..space.files.len()).any(|i| {
        let spec = file_format(space, i).0.and_then(|f| f.telemetry.as_ref());
        spec.is_some() || first_line_is_otlp_of(space, i) == Some(true)
    })
}

/// The lines of file `i` to read the model from: any read for OTLP (only the
/// text is read), else the file read with the Log Format its mapping names
/// columns of.
fn parsed_for(space: &Space, i: usize, way: &Way) -> Option<ParsedFile> {
    match way {
        Way::Columns(_) if file_format(space, i).1 => space.own_parsed(i),
        _ => space.file_parsed(i).cloned(),
    }
}

/// The columns of a parsed line as a Telemetry Mapping names them: the fixed
/// cells (`timestamp`, `level`, `module`, `message`) then the line's fields.
fn columns_of(e: &LogEntry) -> Vec<(&str, &str)> {
    let mut cols: Vec<(&str, &str)> = vec![("timestamp", e.time_str()), ("level", e.level_text()), ("module", e.tag()), ("message", e.payload())];
    for (k, v) in e.fields() {
        if !cols.iter().any(|(n, _)| *n == k.as_str()) {
            cols.push((k.as_str(), v));
        }
    }
    cols
}

/// Maps a Parent Line and its Continuation Lines into `out`.
fn map_group(spec: &ColumnsSpec, name: &str, src: Src, parent: &LogEntry, cont: &[&str], out: &mut FullOut) {
    let cols = columns_of(parent);
    let input = LineInput { columns: &cols, continuation: cont, source_file: name, src };
    let m = map_line(spec, &input);
    out.records.extend(m.records);
    out.hits.extend(m.hits);
}

fn src(file: usize, line: usize) -> Src {
    Src { file: file as u32, line: line as u64 }
}

/// Whether the model is being built or is up to date with the lines given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Lines are being read (the first build, or a Live Log Space's new lines).
    Building,
    /// Every line given is in the model.
    Ready,
}

/// How far the model is, for the corner of the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    /// Lines of files with telemetry read so far.
    pub lines_read: u64,
    /// Lines those files have, as last seen.
    pub lines_total: u64,
}

/// What the model knows of one Source File.
#[derive(Default)]
struct FileRead {
    /// None: not decided yet; Some(None): no telemetry.
    way: Option<Option<Way>>,
    parsed: Option<ParsedFile>,
    name: Arc<str>,
    /// The next line to read: lines before it are in the model.
    done: usize,
    /// The next line to give the Reader Plugin (it may hold lines before it: `done`).
    fed: usize,
    /// The plugin's session on this file, kept between the builds of a Live Log Space.
    session: Option<PluginSession>,
}

/// The cache of spans read whole: those of one trace, the one last asked for.
#[derive(Default)]
struct FullCache {
    trace: Option<TraceId>,
    spans: HashMap<SpanId, Arc<SpanRec>>,
}

struct Shared {
    files: Mutex<Vec<FileRead>>,
    read: AtomicU64,
    total: AtomicU64,
    /// Builds sent and not yet read and published.
    pending: AtomicUsize,
    /// The version of the snapshot last published.
    version: AtomicU64,
    stop: AtomicBool,
    /// What the Assembler thread last published.
    snap: ArcSwap<Snapshot>,
    /// The tab's latest asks (list view, chosen trace) and their number: the
    /// Assembler thread reads them each time it wakes, so an ask is never
    /// lost when its channel is full.
    wanted: Mutex<(ListView, Option<TraceId>, u64)>,
    /// The Log Space is Live: its last Parent Line (and the Continuation
    /// Lines after it) wait for the next line, which may still add to it.
    live: bool,
    full: Mutex<FullCache>,
}

/// The Telemetry Model of one Log Space, built in the background.
///
/// Dropping it stops its thread at the next batch.
pub struct Model {
    lineage: u64,
    shared: Arc<Shared>,
    tx: mpsc::Sender<Arc<Space>>,
    /// Wakes the Assembler thread for an ask of the tab.
    asm_tx: mpsc::SyncSender<ToAsm>,
    /// Rows of the last build given.
    seen_len: AtomicUsize,
}

impl Drop for Model {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Model {
    /// Starts building the model of `space` on a thread of its own (task
    /// 5.2); `live` when it is a Live Log Space, whose later builds come
    /// through [`Model::follow`].
    pub fn start(space: Arc<Space>, live: bool) -> Arc<Model> {
        let shared = Arc::new(Shared {
            files: Mutex::new(Vec::new()),
            read: AtomicU64::new(0),
            total: AtomicU64::new(0),
            pending: AtomicUsize::new(1),
            version: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            snap: ArcSwap::from_pointee(Snapshot::default()),
            wanted: Mutex::new((ListView::default(), None, 0)),
            live,
            full: Mutex::new(FullCache::default()),
        });
        let (tx, rx) = mpsc::channel::<Arc<Space>>();
        let (asm_tx, asm_rx) = mpsc::sync_channel::<ToAsm>(QUEUE);
        let lineage = space.lineage();
        let seen_len = AtomicUsize::new(space.len());
        let _ = tx.send(space);
        let assembler = shared.clone();
        let spawned = std::thread::Builder::new().name("otel-assembler".into()).spawn(move || assemble(&assembler, asm_rx));
        if let Err(e) = spawned {
            log::warn!("telemetry model: no thread to assemble it on: {e}");
            shared.pending.store(0, Ordering::Relaxed);
            return Arc::new(Model { lineage, shared, tx, asm_tx, seen_len });
        }
        let worker = shared.clone();
        let to_asm = asm_tx.clone();
        let spawned = std::thread::Builder::new().name("otel-model".into()).spawn(move || run(&worker, rx, &to_asm));
        if let Err(e) = spawned {
            log::warn!("telemetry model: no thread to build it on: {e}");
            shared.pending.store(0, Ordering::Relaxed);
        }
        Arc::new(Model { lineage, shared, tx, asm_tx, seen_len })
    }

    /// Takes a later build of the same Live Log Space (task 5.3): the lines
    /// its files gained are read and pushed as they come, through the same
    /// path as the first build. False when `space` is not of this model's
    /// lineage (it was read again from scratch): then start a new model.
    pub fn follow(&self, space: Arc<Space>) -> bool {
        if space.lineage() != self.lineage {
            return false;
        }
        if space.len() == self.seen_len.swap(space.len(), Ordering::Relaxed) {
            return true;
        }
        self.shared.pending.fetch_add(1, Ordering::Relaxed);
        if self.tx.send(space).is_err() {
            self.shared.pending.fetch_sub(1, Ordering::Relaxed);
        }
        true
    }

    /// The build of the Log Space this model reads (`Space::lineage`).
    pub fn lineage(&self) -> u64 {
        self.lineage
    }

    pub fn progress(&self) -> Progress {
        let sh = &self.shared;
        let phase = if sh.pending.load(Ordering::Relaxed) > 0 { Phase::Building } else { Phase::Ready };
        Progress { phase, lines_read: sh.read.load(Ordering::Relaxed), lines_total: sh.total.load(Ordering::Relaxed) }
    }

    /// Moves each time a snapshot is published: what was read from the
    /// model before may have changed.
    pub fn version(&self) -> u64 {
        self.shared.version.load(Ordering::Relaxed)
    }

    /// What the Assembler thread last published. No lock: cheap enough to
    /// take on every poll of the tab.
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.shared.snap.load_full()
    }

    /// Asks for the trace list sorted and filtered so (task 6.3): a later
    /// snapshot has it.
    pub fn set_view(&self, view: ListView) {
        self.ask(|w| {
            if w.0 == view {
                return false;
            }
            w.0 = view;
            true
        });
    }

    /// Asks for the tree of trace `id` (none: no trace chosen) (task 6.3): a
    /// later snapshot has it, and keeps it up to date as the trace grows.
    pub fn choose(&self, id: Option<TraceId>) {
        self.ask(|w| {
            if w.1 == id {
                return false;
            }
            w.1 = id;
            true
        });
    }

    fn ask(&self, change: impl FnOnce(&mut (ListView, Option<TraceId>, u64)) -> bool) {
        {
            let mut w = self.shared.wanted.lock().unwrap();
            if !change(&mut w) {
                return;
            }
            w.2 += 1;
        }
        // Full: the thread is busy and reads the ask when it next wakes.
        let _ = self.asm_tx.try_send(ToAsm::Wake);
    }

    /// Every trace with at least one span, in the order of trace numbers
    /// (the order they were first seen), as last published.
    pub fn summaries(&self) -> Vec<TraceSummary> {
        self.snapshot().all().cloned().collect()
    }

    /// The tree of trace `id` as last published: only for the trace chosen
    /// with [`Model::choose`].
    pub fn tree(&self, id: TraceId) -> Option<Arc<TraceTree>> {
        self.snapshot().tree_of(id)
    }

    /// The trace (and span) a line was read into: for going from the Main View to the tab.
    pub fn lookup(&self, src: Src) -> Option<SpanKey> {
        self.snapshot().lookup(src)
    }

    pub fn span_count(&self) -> usize {
        self.snapshot().span_count
    }

    /// What went wrong reading, grouped, most frequent first.
    pub fn diagnostics(&self) -> Vec<DiagGroup> {
        self.snapshot().diagnostics.to_vec()
    }

    pub fn diagnostic_count(&self, level: Level) -> u64 {
        self.snapshot().diagnostic_count(level)
    }

    /// The records of line `src` and its Continuation Lines, read again now
    /// the way the Inspector reads a line (through the Row Cache) and mapped
    /// with everything they carry. Empty when the file has no telemetry or
    /// no such line. Blocking, but one line (plus its Continuation Lines).
    pub fn records_at(&self, src: Src) -> FullOut {
        let got = {
            let files = self.shared.files.lock().unwrap();
            files.get(src.file as usize).and_then(|f| match (&f.way, &f.parsed) {
                (Some(Some(way)), Some(parsed)) => Some((way.clone(), parsed.clone(), f.name.clone())),
                _ => None,
            })
        };
        let Some((way, parsed, name)) = got else { return FullOut::default() };
        let lines = matches!(way, Way::Plugin(..)).then(|| self.snapshot().lines_of(src)).flatten();
        read_line(&way, &parsed, &name, src, lines)
    }

    /// The log record of line `src`, read whole (its body and attributes).
    pub fn full_log(&self, src: Src) -> Option<LogRec> {
        self.records_at(src).records.into_iter().find_map(|r| match r {
            Record::Log(l) => Some(l),
            _ => None,
        })
    }

    /// Span `span` of trace `trace_id` read whole (task 5.4): its line read
    /// again and mapped, and its Span End's line too when it has one (the
    /// two put together). Kept for the spans of that trace until another
    /// trace is asked for. `None` for the rows that stand for no span (the
    /// stand-in root, the group of spans whose parent was not found) and
    /// when the line no longer gives it.
    pub fn full_span(&self, trace_id: TraceId, span: &SpanCore) -> Option<Arc<SpanRec>> {
        {
            let full = self.shared.full.lock().unwrap();
            if full.trace == Some(trace_id) {
                if let Some(s) = full.spans.get(&span.span_id) {
                    return Some(s.clone());
                }
            }
        }
        let find = |at: Src| {
            self.records_at(at).records.into_iter().find_map(|r| match r {
                Record::Span(s) | Record::SpanStart(s) | Record::SpanEnd(s) if s.span_id == Some(span.span_id) && s.trace_id.is_none_or(|t| t == trace_id) => Some(s),
                _ => None,
            })
        };
        let mut whole = find(span.src);
        if let Some(end_at) = span.end_src.filter(|e| *e != span.src) {
            whole = match (whole, find(end_at)) {
                (Some(start), Some(end)) => Some(joined(start, end)),
                (a, b) => a.or(b),
            };
        }
        let whole = Arc::new(whole?);
        let mut full = self.shared.full.lock().unwrap();
        if full.trace != Some(trace_id) {
            *full = FullCache { trace: Some(trace_id), spans: HashMap::new() };
        }
        full.spans.insert(span.span_id, whole.clone());
        Some(whole)
    }
}

/// A span read from its Span Start and its Span End: the start's, with what
/// only the end has.
fn joined(mut start: SpanRec, end: SpanRec) -> SpanRec {
    if start.end_ns.is_none() {
        start.end_ns = end.end_ns;
    }
    if start.start_ns.is_none() {
        start.start_ns = end.start_ns;
    }
    if end.status != StatusCode::Unset {
        start.status = end.status;
    }
    if start.status_message.is_empty() {
        start.status_message = end.status_message;
    }
    if start.name.is_empty() {
        start.name = end.name;
    }
    if start.parent.is_none() {
        start.parent = end.parent;
    }
    for (k, v) in end.attrs {
        if attr(&start.attrs, &k).is_none() {
            start.attrs.push((k, v));
        }
    }
    for (k, v) in end.resource {
        if attr(&start.resource, &k).is_none() {
            start.resource.push((k, v));
        }
    }
    start.events.extend(end.events);
    start.links.extend(end.links);
    start
}

/// Line `at` of `parsed` and its Continuation Lines, read through the Row
/// Cache (as the Inspector reads them), mapped. A Reader Plugin reads again
/// the lines of the record at `at` (`lines`, as the model has them; else that
/// line alone), at most [`CONT_MAX`].
fn read_line(way: &Way, parsed: &ParsedFile, name: &str, at: Src, lines: Option<Lines>) -> FullOut {
    match way {
        Way::Plugin(p, settings) => return reread_plugin(p, settings, parsed, at, lines),
        Way::Missing(_) => return FullOut::default(),
        _ => {}
    }
    let line = at.line as usize;
    let Some(first) = parsed.entries_in(line..line + 1).into_iter().next().flatten() else { return FullOut::default() };
    match way {
        Way::Otlp => otlp::read(&first.raw_line, at),
        Way::Columns(spec) => {
            let mut cont = Vec::new();
            let mut next = line + 1;
            'more: while cont.len() < CONT_MAX {
                let chunk = parsed.entries_in(next..next + CONT_STEP);
                if chunk.is_empty() {
                    break;
                }
                for e in chunk {
                    match e {
                        Some(e) if e.is_continuation() && cont.len() < CONT_MAX => cont.push(e),
                        _ => break 'more,
                    }
                }
                next += CONT_STEP;
            }
            let texts: Vec<&str> = cont.iter().map(|e| e.raw_line.as_str()).collect();
            let mut out = FullOut::default();
            map_group(spec, name, at, &first, &texts, &mut out);
            out
        }
        Way::Plugin(..) | Way::Missing(_) => FullOut::default(),
    }
}

/// The record at `at` read again whole by the plugin (task 7.5).
fn reread_plugin(p: &LoadedPlugin, settings: &str, parsed: &ParsedFile, at: Src, lines: Option<Lines>) -> FullOut {
    let l = lines.unwrap_or(Lines::one(at.line));
    let first = l.first as usize;
    let n = (l.len() as usize).min(CONT_MAX);
    let (mut bytes, mut lens) = (Vec::new(), Vec::new());
    if parsed.raw_block(first..first + n, &mut bytes, &mut lens) == 0 {
        return FullOut::default();
    }
    match log_core::plugin::reread(p, &PluginBatch { first_line: first as u64, bytes, lens }, settings) {
        Ok(full) => to_model::full_out(full, at.file),
        Err(e) => FullOut { records: Vec::new(), hits: vec![ReadDiag::error("plugin", Reason::Said(e.0), first as u64).hit(at.file)] },
    }
}

/// The model's reading thread: each build sent is read in turn; builds sent
/// while one is read are taken together (the latest has every line of the
/// others). Its batches go to the Assembler thread over `to_asm`.
fn run(sh: &Shared, rx: mpsc::Receiver<Arc<Space>>, to_asm: &mpsc::SyncSender<ToAsm>) {
    while let Ok(mut space) = rx.recv() {
        let mut taken = 1;
        while let Ok(newer) = rx.try_recv() {
            space = newer;
            taken += 1;
        }
        if sh.stop.load(Ordering::Relaxed) {
            return;
        }
        let t = std::time::Instant::now();
        read_space(sh, &space, to_asm);
        if sh.pending.load(Ordering::Relaxed) == taken {
            log::info!("telemetry model of {}: {} lines read in {:.2?}", space.name, sh.read.load(Ordering::Relaxed), t.elapsed());
        }
        // The Assembler thread publishes what it has, then counts the builds done.
        if to_asm.send(ToAsm::BuildDone(taken)).is_err() {
            sh.pending.fetch_sub(taken, Ordering::Relaxed);
        }
    }
}

/// Hands a batch of file `file` over to the Assembler thread (waiting while
/// it has [`QUEUE`] batches to take already).
fn deliver(to_asm: &mpsc::SyncSender<ToAsm>, file: usize, out: ReadOut) {
    if out.is_empty() {
        return;
    }
    let _ = to_asm.send(ToAsm::Batch { file: file as u32, out });
}

/// Notes that file `i` is read up to line `done`.
fn advance(sh: &Shared, i: usize, done: usize) {
    let mut files = sh.files.lock().unwrap();
    if let Some(f) = files.get_mut(i) {
        if done > f.done {
            sh.read.fetch_add((done - f.done) as u64, Ordering::Relaxed);
            f.done = done;
        }
    }
}

/// Reads the lines of `space`'s files the model does not have yet.
fn read_space(sh: &Shared, space: &Space, to_asm: &mpsc::SyncSender<ToAsm>) {
    let n = space.files.len();
    // How each file is read: decided once (a Live file with no line yet: when it has one).
    let undecided: Vec<usize> = {
        let mut files = sh.files.lock().unwrap();
        if files.len() < n {
            files.resize_with(n, FileRead::default);
        }
        (0..n).filter(|&i| files[i].way.is_none()).collect()
    };
    let decided: Vec<(usize, Option<Way>)> = undecided.into_iter().filter_map(|i| decide(space, i).map(|w| (i, w))).collect();
    let mut plan = Vec::new();
    {
        let mut files = sh.files.lock().unwrap();
        for (i, way) in decided {
            files[i].way = Some(way);
            files[i].name = Arc::from(space.files[i].name.as_str());
        }
        for (i, f) in files.iter().enumerate().take(n) {
            if let Some(Some(way)) = &f.way {
                plan.push((i, way.clone(), f.name.clone(), f.done));
            }
        }
    }
    // The lines to read from, worked out off the lock (a file read alone is read now).
    let plan: Vec<(usize, Way, Arc<str>, usize, ParsedFile)> = plan.into_iter().filter_map(|(i, way, name, done)| parsed_for(space, i, &way).map(|p| (i, way, name, done, p))).collect();
    {
        let mut files = sh.files.lock().unwrap();
        for (i, _, _, _, p) in &plan {
            files[*i].parsed = Some(p.clone());
        }
    }
    sh.total.store(plan.iter().map(|(.., p)| p.len() as u64).sum(), Ordering::Relaxed);
    let mut by_plugin = Vec::new();
    for (i, way, name, done, parsed) in plan {
        if sh.stop.load(Ordering::Relaxed) {
            return;
        }
        match way {
            Way::Otlp => read_otlp(sh, to_asm, i, &parsed, done),
            Way::Columns(spec) => read_columns(sh, to_asm, i, &spec, &name, &parsed, done),
            Way::Missing(why) => read_missing(sh, to_asm, i, &why, &parsed, done),
            Way::Plugin(p, settings) => by_plugin.push(PluginJob { i, plugin: p, settings, name, parsed }),
        }
    }
    read_plugins(sh, to_asm, by_plugin);
}

/// A file whose Log Format names a plugin that cannot be used: one diagnostic,
/// at its first line, and its lines counted as read.
fn read_missing(sh: &Shared, to_asm: &mpsc::SyncSender<ToAsm>, i: usize, why: &str, parsed: &ParsedFile, done: usize) {
    if done == 0 {
        let out = ReadOut { diags: vec![ReadDiag::error("plugin", Reason::Said(why.to_string()), 0)], ..ReadOut::default() };
        deliver(to_asm, i, out);
    }
    advance(sh, i, parsed.len());
}

/// A file to read with a Reader Plugin.
struct PluginJob {
    i: usize,
    plugin: Arc<LoadedPlugin>,
    settings: Arc<str>,
    name: Arc<str>,
    parsed: ParsedFile,
}

/// Reads the files of `jobs`, several at once (task 7.2): at most one worker
/// per core but one, each file in its own session.
fn read_plugins(sh: &Shared, to_asm: &mpsc::SyncSender<ToAsm>, jobs: Vec<PluginJob>) {
    if jobs.is_empty() {
        return;
    }
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let workers = cores.saturating_sub(1).clamp(1, jobs.len());
    let queue = Mutex::new(jobs);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                while let Some(job) = queue.lock().unwrap().pop() {
                    if sh.stop.load(Ordering::Relaxed) {
                        return;
                    }
                    read_plugin(sh, to_asm, &job);
                }
            });
        }
    });
}

/// Cuts a block of lines to at most [`log_core::plugin::BATCH_BYTES`] (one
/// longer line stays a batch alone); returns how many lines are left.
fn cut_to_bytes(bytes: &mut Vec<u8>, lens: &mut Vec<u32>) -> usize {
    let mut sum = 0usize;
    let mut keep = 0usize;
    for &l in lens.iter() {
        if keep > 0 && sum + l as usize > log_core::plugin::BATCH_BYTES {
            break;
        }
        sum += l as usize;
        keep += 1;
    }
    lens.truncate(keep);
    bytes.truncate(sum);
    keep
}

/// Reads the lines of `job`'s file the plugin has not had, a batch at a time
/// (tasks 7.2–7.4): the next batch is read from the file while the plugin
/// reads this one, and the two buffers go back and forth. In a Live Log Space
/// the session stays open for the next build; the lines the plugin holds (a
/// Chunked Record not finished) are not counted as read.
fn read_plugin(sh: &Shared, to_asm: &mpsc::SyncSender<ToAsm>, job: &PluginJob) {
    let i = job.i;
    let (session, from) = {
        let mut files = sh.files.lock().unwrap();
        let f = &mut files[i];
        (f.session.take(), f.fed)
    };
    let mut session = match session {
        Some(s) => s,
        None => match PluginSession::new(&job.plugin, &job.name, &job.settings) {
            Ok(s) => s,
            Err(e) => {
                deliver(to_asm, i, ReadOut { diags: vec![ReadDiag::error("plugin", Reason::Said(e.0), 0)], ..ReadOut::default() });
                advance(sh, i, job.parsed.len());
                return;
            }
        },
    };
    let to = job.parsed.len();
    if session.stopped() || from >= to {
        sh.files.lock().unwrap()[i].session = Some(session);
        if session_stopped_now(sh, i) {
            advance(sh, i, to);
        }
        return;
    }
    let (block_tx, block_rx) = mpsc::sync_channel::<(u64, Vec<u8>, Vec<u32>)>(1);
    let (back_tx, back_rx) = mpsc::channel::<(Vec<u8>, Vec<u32>)>();
    std::thread::scope(|s| {
        let parsed = &job.parsed;
        s.spawn(move || {
            let mut at = from;
            while at < to && !sh.stop.load(Ordering::Relaxed) {
                let (mut bytes, mut lens) = back_rx.try_recv().unwrap_or_default();
                if parsed.raw_block(at..(at + log_core::plugin::BATCH_LINES).min(to), &mut bytes, &mut lens) == 0 {
                    // The file no longer has these lines (it shrank).
                    return;
                }
                let n = cut_to_bytes(&mut bytes, &mut lens);
                if block_tx.send((at as u64, bytes, lens)).is_err() {
                    return;
                }
                at += n;
            }
        });
        while let Ok((first, bytes, lens)) = block_rx.recv() {
            let end = first as usize + lens.len();
            let last = !sh.live && end >= to;
            let batch = PluginBatch { first_line: first, bytes, lens };
            let out = session.feed(&batch, last);
            let _ = back_tx.send((batch.bytes, batch.lens));
            let stopped = out.stopped;
            let progress = out.held_from.map_or(end, |h| h as usize);
            deliver(to_asm, i, to_model::read_out(out));
            sh.files.lock().unwrap()[i].fed = end;
            advance(sh, i, if stopped { to } else { progress });
            if stopped || sh.stop.load(Ordering::Relaxed) {
                break;
            }
        }
    });
    sh.files.lock().unwrap()[i].session = Some(session);
}

/// Whether file `i`'s session has stopped (its lines then count as read).
fn session_stopped_now(sh: &Shared, i: usize) -> bool {
    sh.files.lock().unwrap()[i].session.as_ref().is_some_and(|s| s.stopped())
}

/// Reads OTLP lines `from..` of file `i`. In a Live Log Space the last line
/// waits for the next: it may still be being written.
fn read_otlp(sh: &Shared, to_asm: &mpsc::SyncSender<ToAsm>, i: usize, parsed: &ParsedFile, from: usize) {
    let to = if sh.live { parsed.len().saturating_sub(1) } else { parsed.len() };
    let mut at = from;
    while at < to {
        if sh.stop.load(Ordering::Relaxed) {
            return;
        }
        let end = (at + OTLP_BATCH).min(to);
        let mut out = ReadOutBuilder::new();
        let mut next = at;
        parsed.raw_lines(at..end, &mut |n, text, _| {
            next = n + 1;
            otlp::read_into(&mut out, n as u64, text);
        });
        deliver(to_asm, i, out.finish());
        if next == at {
            // The file no longer has these lines (it shrank).
            return;
        }
        advance(sh, i, next);
        at = next;
    }
}

/// Reads lines `from..` of file `i` by its Log Format's columns and maps
/// them, a Parent Line with its Continuation Lines (one record of all those
/// lines). A Parent Line whose Continuation Lines run past a batch waits for
/// the next batch; in a Live Log Space the last one waits for the next build.
fn read_columns(sh: &Shared, to_asm: &mpsc::SyncSender<ToAsm>, i: usize, spec: &ColumnsSpec, name: &str, parsed: &ParsedFile, from: usize) {
    let to = parsed.len();
    let mut at = from;
    // The Parent Line not mapped yet and the Continuation Lines after it.
    let mut group: Vec<LogEntry> = Vec::new();
    let mut group_at = from;
    while at < to {
        if sh.stop.load(Ordering::Relaxed) {
            return;
        }
        let entries = parsed.parse_uncached(at..(at + BATCH).min(to));
        if entries.is_empty() {
            // The file no longer has these lines (it shrank).
            return;
        }
        let got = entries.len();
        let mut out = ReadOutBuilder::new();
        for (k, e) in entries.into_iter().enumerate() {
            if e.is_continuation() && !group.is_empty() {
                group.push(e);
                continue;
            }
            flush(spec, name, i, group_at, &mut group, &mut out);
            group_at = at + k;
            group.push(e);
        }
        out.set_held_from(Some(group_at as u64));
        deliver(to_asm, i, out.finish());
        at += got;
        advance(sh, i, group_at);
    }
    if !sh.live && !group.is_empty() {
        let mut out = ReadOutBuilder::new();
        flush(spec, name, i, group_at, &mut group, &mut out);
        deliver(to_asm, i, out.finish());
        advance(sh, i, at);
    }
}

/// Maps the group (a Parent Line and its Continuation Lines) at line
/// `line` into a batch, as one record of all its lines, and empties it.
fn flush(spec: &ColumnsSpec, name: &str, file: usize, line: usize, group: &mut Vec<LogEntry>, out: &mut ReadOutBuilder) {
    let Some((parent, rest)) = group.split_first() else { return };
    let cont: Vec<&str> = rest.iter().map(|e| e.raw_line.as_str()).collect();
    let mut full = FullOut::default();
    map_group(spec, name, src(file, line), parent, &cont, &mut full);
    out.push_full(&full, group.len() as u32);
    group.clear();
}

// ----- the Assembler thread and its snapshot ----------------------------------------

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

/// How two traces of the list come: ties keep the older first.
pub fn trace_cmp(a: &TraceSummary, b: &TraceSummary, sort: SortBy) -> CmpOrdering {
    match sort {
        SortBy::Start => (a.start_ns, a.trace_id.0).cmp(&(b.start_ns, b.trace_id.0)),
        SortBy::Duration => b.duration_ns().cmp(&a.duration_ns()).then(a.start_ns.cmp(&b.start_ns)),
        SortBy::Errors => b.error_count.cmp(&a.error_count).then(a.start_ns.cmp(&b.start_ns)),
    }
}

/// How the tab asks for its trace list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListView {
    pub sort: SortBy,
    pub filter: ListFilter,
}

/// The numbers of the traces `view` shows, in its order.
pub fn trace_order(table: &Summaries, view: &ListView) -> Vec<u32> {
    let q = ListFilter { text: view.filter.text.trim().to_lowercase(), errors_only: view.filter.errors_only };
    let mut order: Vec<u32> = table.iter().enumerate().filter(|(_, t)| matches!(t, Some(t) if q.keeps(t))).map(|(i, _)| i as u32).collect();
    let at = |i: &u32| table.get(*i as usize).and_then(Option::as_ref).expect("a kept trace has a summary");
    order.sort_by(|a, b| trace_cmp(at(a), at(b), view.sort));
    order
}

/// The Telemetry Model as the Assembler thread last published it (task 6.2):
/// everything the Traces tab draws, read without a lock. The summaries and
/// the lines of the records are shared with the Assembler by chunks, so a
/// snapshot costs little more than its sorted list.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// Moves at each publish.
    pub version: u64,
    /// The sort and filter the list is made with (the tab may have asked for another since).
    pub view: ListView,
    summaries: Summaries,
    /// The numbers of the traces the list shows, in order.
    order: Arc<[u32]>,
    /// Traces with at least one span.
    pub trace_count: usize,
    /// The trace chosen, and its tree.
    pub chosen: Option<TraceId>,
    pub tree: Option<Arc<TraceTree>>,
    pub diagnostics: Arc<[DiagGroup]>,
    pub span_count: usize,
    by_src: SrcLookup,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot {
            version: 0,
            view: ListView::default(),
            summaries: Summaries::default(),
            order: Arc::from(Vec::new()),
            trace_count: 0,
            chosen: None,
            tree: None,
            diagnostics: Arc::from(Vec::new()),
            span_count: 0,
            by_src: SrcLookup::default(),
        }
    }
}

impl Snapshot {
    /// How many traces the list shows.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The `i`th trace of the list.
    pub fn get(&self, i: usize) -> Option<&TraceSummary> {
        self.summaries.get(*self.order.get(i)? as usize)?.as_ref()
    }

    /// The traces of the list, in order.
    pub fn visible(&self) -> impl Iterator<Item = &TraceSummary> {
        self.order.iter().filter_map(|&i| self.summaries.get(i as usize)?.as_ref())
    }

    /// Every trace with a span, filtered or not, by trace number.
    pub fn all(&self) -> impl Iterator<Item = &TraceSummary> {
        self.summaries.iter().flatten()
    }

    /// The tree of trace `id`, when it is the one chosen.
    pub fn tree_of(&self, id: TraceId) -> Option<Arc<TraceTree>> {
        (self.chosen == Some(id)).then(|| self.tree.clone()).flatten()
    }

    /// The trace (and span) the record holding line `src` was read into.
    pub fn lookup(&self, src: Src) -> Option<SpanKey> {
        self.by_src.lookup(src)
    }

    /// The lines of the record at `src` (its Chunks, its Continuation Lines).
    pub fn lines_of(&self, src: Src) -> Option<Lines> {
        self.by_src.lines_of(src)
    }

    pub fn diagnostic_count(&self, level: Level) -> u64 {
        self.diagnostics.iter().filter(|g| g.level == level).map(|g| g.count).sum()
    }
}

/// What the Assembler thread is sent.
enum ToAsm {
    /// A batch of a file's light records.
    Batch { file: u32, out: ReadOut },
    /// The tab asked for something (`Shared::wanted`).
    Wake,
    /// This many builds were read through: publish what changed, then count them done.
    BuildDone(usize),
}

/// The Assembler thread (task 6.1): takes the batches, publishes snapshots.
/// Ends when the model and its reading thread are gone.
fn assemble(sh: &Shared, rx: mpsc::Receiver<ToAsm>) {
    let mut st = AsmState { asm: Assembler::new(), view: ListView::default(), chosen: None, asked: 0, order: Arc::from(Vec::new()), version: 0 };
    // Records came since the last publish.
    let mut changed = false;
    let mut last = Instant::now().checked_sub(PUBLISH_EVERY).unwrap_or_else(Instant::now);
    loop {
        let first = if changed {
            match rx.recv_timeout(PUBLISH_EVERY.saturating_sub(last.elapsed())) {
                Ok(m) => Some(m),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            }
        };
        if sh.stop.load(Ordering::Relaxed) {
            return;
        }
        let mut done = 0;
        let mut msgs: Vec<ToAsm> = first.into_iter().collect();
        while msgs.len() < DRAIN_MAX {
            match rx.try_recv() {
                Ok(m) => msgs.push(m),
                Err(_) => break,
            }
        }
        for m in msgs {
            match m {
                ToAsm::Batch { file, out } => {
                    st.asm.push_batch(file, out);
                    changed = true;
                }
                ToAsm::Wake => {}
                ToAsm::BuildDone(n) => done += n,
            }
        }
        // An ask is published at once; batches at most every PUBLISH_EVERY.
        let asked = st.take_asks(sh);
        if asked || (changed && (done > 0 || last.elapsed() >= PUBLISH_EVERY)) {
            st.publish(sh, asked);
            changed = false;
            last = Instant::now();
        }
        if done > 0 {
            sh.pending.fetch_sub(done, Ordering::Relaxed);
        }
    }
}

/// What the Assembler thread keeps between two publishes.
struct AsmState {
    asm: Assembler,
    view: ListView,
    chosen: Option<TraceId>,
    /// The number of the last ask taken.
    asked: u64,
    /// The list as last published.
    order: Arc<[u32]>,
    version: u64,
}

impl AsmState {
    /// Takes the tab's asks; true when the view or the chosen trace changed.
    fn take_asks(&mut self, sh: &Shared) -> bool {
        let w = sh.wanted.lock().unwrap();
        if w.2 == self.asked {
            return false;
        }
        self.asked = w.2;
        let changed = self.view != w.0 || self.chosen != w.1;
        self.view = w.0.clone();
        self.chosen = w.1;
        changed
    }

    /// Publishes a snapshot: the summaries of the traces changed made again,
    /// the list sorted again when they or the view changed, the chosen
    /// trace's tree (made again only when it changed).
    fn publish(&mut self, sh: &Shared, view_changed: bool) {
        let refreshed = self.asm.refresh();
        let summaries = self.asm.summary_table();
        if refreshed || view_changed {
            self.order = Arc::from(trace_order(&summaries, &self.view));
        }
        let tree = self.chosen.and_then(|id| self.asm.trace(id));
        self.version += 1;
        let snap = Snapshot {
            version: self.version,
            view: self.view.clone(),
            trace_count: summaries.iter().flatten().count(),
            summaries,
            order: self.order.clone(),
            chosen: self.chosen,
            tree,
            diagnostics: Arc::from(self.asm.diagnostics()),
            span_count: self.asm.span_count(),
            by_src: self.asm.src_lookup(),
        };
        sh.snap.store(Arc::new(snap));
        sh.version.store(self.version, Ordering::Relaxed);
    }
}

/// The line of the Main View (its row) a record was read from.
pub fn row_of(space: &Space, at: Src) -> Option<usize> {
    space.row_of(at.file as usize, at.line as usize)
}

/// Where Main View row `row` was read from, for [`Model::lookup`].
pub fn src_of(space: &Space, row: usize) -> Option<Src> {
    space.place(row).map(|(f, l)| src(f, l))
}

thread_local! {
    /// The model of each Log Space asked for, by its lineage (UI thread).
    static MODELS: RefCell<HashMap<u64, Arc<Model>>> = RefCell::new(HashMap::new());
}

/// The model of `space`, started the first time it is asked for (the tab
/// opened, task 5.2) and given each later build of a Live Log Space (5.3).
/// A Log Space read again from scratch (another lineage) gets a new model;
/// the old one stays until [`forget`].
pub fn model_for(space: &Arc<Space>, live: bool) -> Arc<Model> {
    MODELS.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(model) = m.get(&space.lineage()) {
            model.follow(space.clone());
            return model.clone();
        }
        let model = Model::start(space.clone(), live);
        m.insert(space.lineage(), model.clone());
        model
    })
}

/// Lets the model of a Log Space's build go (the Log Space closed or read
/// again): its thread stops once nothing else holds it.
pub fn forget(lineage: u64) {
    MODELS.with(|m| {
        m.borrow_mut().remove(&lineage);
    });
}
