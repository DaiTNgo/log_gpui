//! The Telemetry Model of a Log Space (change `otel-viewer-tab`, group 5):
//! its lines read as OpenTelemetry spans and log records, for the
//! OpenTelemetry group of the Bottom View. No nsh in here: the tab (task 7)
//! reads a [`Model`] and redraws when its [`Model::version`] moves.
//!
//! - [`has_telemetry`] says, cheaply, whether the group is there at all.
//! - [`Model::start`] builds the model the first time it is asked for, on a
//!   thread of its own: each Source File is read through its Line Index a
//!   batch at a time, with no Row Cache, by the file's Telemetry Mapping or
//!   the OTLP reader, and the records go into one `Assembler` per Log Space.
//!   The Main View is never waited on.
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
use log_core::telemetry::assemble::SpanCore;
use log_core::telemetry::diag::{DiagGroup, Level};
use log_core::telemetry::mapping::{ColumnsSpec, LineInput, MapOut, TelemetrySpec, map_line};
use log_core::telemetry::{Assembler, LogRec, Record, SpanId, SpanKey, SpanRec, Src, StatusCode, TraceId, TraceSummary, TraceTree, attr, otlp};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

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

/// How a file's lines become records.
#[derive(Clone)]
enum Way {
    Otlp,
    Columns(Arc<ColumnsSpec>),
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
/// yet (a Live file with no non-blank line, and no OTLP Log Format).
fn decide(space: &Space, i: usize) -> Option<Option<Way>> {
    let spec = file_format(space, i).0.and_then(|f| f.telemetry.as_ref());
    if matches!(spec, Some(TelemetrySpec::Otlp)) {
        return Some(Some(Way::Otlp));
    }
    if first_line_is_otlp_of(space, i)? {
        return Some(Some(Way::Otlp));
    }
    Some(match spec {
        Some(TelemetrySpec::Columns(c)) => Some(Way::Columns(Arc::new(c.clone()))),
        _ => None,
    })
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
fn map_group(spec: &ColumnsSpec, name: &str, src: Src, parent: &LogEntry, cont: &[&str], out: &mut MapOut) {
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
}

/// The cache of spans read whole: those of one trace, the one last asked for.
#[derive(Default)]
struct FullCache {
    trace: Option<TraceId>,
    spans: HashMap<SpanId, Arc<SpanRec>>,
}

struct Shared {
    asm: Mutex<Assembler>,
    files: Mutex<Vec<FileRead>>,
    read: AtomicU64,
    total: AtomicU64,
    /// Builds sent and not yet read.
    pending: AtomicUsize,
    version: AtomicU64,
    stop: AtomicBool,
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
            asm: Mutex::new(Assembler::new()),
            files: Mutex::new(Vec::new()),
            read: AtomicU64::new(0),
            total: AtomicU64::new(0),
            pending: AtomicUsize::new(1),
            version: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            live,
            full: Mutex::new(FullCache::default()),
        });
        let (tx, rx) = mpsc::channel::<Arc<Space>>();
        let lineage = space.lineage();
        let seen_len = AtomicUsize::new(space.len());
        let _ = tx.send(space);
        let worker = shared.clone();
        let spawned = std::thread::Builder::new().name("otel-model".into()).spawn(move || run(&worker, rx));
        if let Err(e) = spawned {
            log::warn!("telemetry model: no thread to build it on: {e}");
            shared.pending.store(0, Ordering::Relaxed);
        }
        Arc::new(Model { lineage, shared, tx, seen_len })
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

    /// Moves each time records were added or a build ended: what was read
    /// from the model before may have changed.
    pub fn version(&self) -> u64 {
        self.shared.version.load(Ordering::Relaxed)
    }

    /// Every trace with at least one span, in no set order (the tab sorts).
    pub fn summaries(&self) -> Vec<TraceSummary> {
        self.shared.asm.lock().unwrap().summaries()
    }

    /// The trace laid out as a tree, kept until it changes.
    pub fn trace(&self, id: TraceId) -> Option<Arc<TraceTree>> {
        self.shared.asm.lock().unwrap().trace(id)
    }

    /// The trace (and span) a line was read into: for going from the Main View to the tab.
    pub fn lookup(&self, src: Src) -> Option<SpanKey> {
        self.shared.asm.lock().unwrap().lookup(src)
    }

    pub fn span_count(&self) -> usize {
        self.shared.asm.lock().unwrap().span_count()
    }

    /// What went wrong reading, grouped, most frequent first.
    pub fn diagnostics(&self) -> Vec<DiagGroup> {
        self.shared.asm.lock().unwrap().diagnostics()
    }

    pub fn diagnostic_count(&self, level: Level) -> u64 {
        self.shared.asm.lock().unwrap().diagnostic_count(level)
    }

    /// The records of line `src` and its Continuation Lines, read again now
    /// the way the Inspector reads a line (through the Row Cache) and mapped
    /// with everything they carry. Empty when the file has no telemetry or
    /// no such line. Blocking, but one line (plus its Continuation Lines).
    pub fn records_at(&self, src: Src) -> MapOut {
        let got = {
            let files = self.shared.files.lock().unwrap();
            files.get(src.file as usize).and_then(|f| match (&f.way, &f.parsed) {
                (Some(Some(way)), Some(parsed)) => Some((way.clone(), parsed.clone(), f.name.clone())),
                _ => None,
            })
        };
        let Some((way, parsed, name)) = got else { return MapOut::default() };
        read_line(&way, &parsed, &name, src)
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
/// Cache (as the Inspector reads them), mapped.
fn read_line(way: &Way, parsed: &ParsedFile, name: &str, at: Src) -> MapOut {
    let line = at.line as usize;
    let Some(first) = parsed.entries_in(line..line + 1).into_iter().next().flatten() else { return MapOut::default() };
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
            let mut out = MapOut::default();
            map_group(spec, name, at, &first, &texts, &mut out);
            out
        }
    }
}

/// The model's thread: each build sent is read in turn; builds sent while
/// one is read are taken together (the latest has every line of the others).
fn run(sh: &Shared, rx: mpsc::Receiver<Arc<Space>>) {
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
        read_space(sh, &space);
        if sh.pending.load(Ordering::Relaxed) == taken {
            log::info!("telemetry model of {}: {} lines read in {:.2?}", space.name, sh.read.load(Ordering::Relaxed), t.elapsed());
        }
        sh.pending.fetch_sub(taken, Ordering::Relaxed);
        sh.version.fetch_add(1, Ordering::Relaxed);
    }
}

/// Hands records over to the Assembler.
fn deliver(sh: &Shared, out: MapOut) {
    if out.records.is_empty() && out.hits.is_empty() {
        return;
    }
    let mut asm = sh.asm.lock().unwrap();
    asm.note(out.hits);
    for r in out.records {
        asm.push(r);
    }
    drop(asm);
    sh.version.fetch_add(1, Ordering::Relaxed);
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
fn read_space(sh: &Shared, space: &Space) {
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
    for (i, way, name, done, parsed) in plan {
        if sh.stop.load(Ordering::Relaxed) {
            return;
        }
        match way {
            Way::Otlp => read_otlp(sh, i, &parsed, done),
            Way::Columns(spec) => read_columns(sh, i, &spec, &name, &parsed, done),
        }
    }
}

/// Reads OTLP lines `from..` of file `i`. In a Live Log Space the last line
/// waits for the next: it may still be being written.
fn read_otlp(sh: &Shared, i: usize, parsed: &ParsedFile, from: usize) {
    let to = if sh.live { parsed.len().saturating_sub(1) } else { parsed.len() };
    let mut at = from;
    while at < to {
        if sh.stop.load(Ordering::Relaxed) {
            return;
        }
        let end = (at + OTLP_BATCH).min(to);
        let mut out = MapOut::default();
        let mut next = at;
        parsed.raw_lines(at..end, &mut |n, text, _| {
            next = n + 1;
            if text.trim().is_empty() {
                return;
            }
            let m = otlp::read(text, src(i, n));
            out.records.extend(m.records);
            out.hits.extend(m.hits);
        });
        deliver(sh, out);
        if next == at {
            // The file no longer has these lines (it shrank).
            return;
        }
        advance(sh, i, next);
        at = next;
    }
}

/// Reads lines `from..` of file `i` by its Log Format's columns and maps
/// them, a Parent Line with its Continuation Lines. A Parent Line whose
/// Continuation Lines run past a batch waits for the next batch; in a Live
/// Log Space the last one waits for the next build.
fn read_columns(sh: &Shared, i: usize, spec: &ColumnsSpec, name: &str, parsed: &ParsedFile, from: usize) {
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
        let mut out = MapOut::default();
        for (k, e) in entries.into_iter().enumerate() {
            if e.is_continuation() && !group.is_empty() {
                group.push(e);
                continue;
            }
            flush(spec, name, i, group_at, &mut group, &mut out);
            group_at = at + k;
            group.push(e);
        }
        deliver(sh, out);
        at += got;
        advance(sh, i, group_at);
    }
    if !sh.live && !group.is_empty() {
        let mut out = MapOut::default();
        flush(spec, name, i, group_at, &mut group, &mut out);
        deliver(sh, out);
        advance(sh, i, at);
    }
}

/// Maps the group (a Parent Line and its Continuation Lines) at line `line`, and empties it.
fn flush(spec: &ColumnsSpec, name: &str, file: usize, line: usize, group: &mut Vec<LogEntry>, out: &mut MapOut) {
    let Some((parent, rest)) = group.split_first() else { return };
    let cont: Vec<&str> = rest.iter().map(|e| e.raw_line.as_str()).collect();
    map_group(spec, name, src(file, line), parent, &cont, out);
    group.clear();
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
