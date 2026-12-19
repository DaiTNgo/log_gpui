//! Running Reader Plugins: wasmtime with Cranelift (design decisions 1, 5, 10).
//!
//! - One [`Engine`] for the process, with epoch interruption; a ticker thread bumps the
//!   epoch every [`EPOCH_TICK`] while some plugin call runs, and sleeps otherwise.
//! - [`LoadedPlugin::load`] compiles the component once (or takes it from the cache,
//!   keyed by the `.wasm`'s hash and the engine's version and settings) and resolves its
//!   imports once (`InstancePre`). The linker is empty: a plugin that imports anything
//!   (WASI files, network, processes, a clock) does not load.
//! - A [`Session`] is one file read batch by batch, in its own `Store` with a
//!   [`MEMORY_LIMIT`] and [`CALL_TICKS`] per call. A trap, running out of time or of
//!   memory stops that session only, with a `plugin: <reason>` diagnostic.
//! - [`reread`] reads lines again whole, in a fresh store each time (it has no state).

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, Thread};
use std::{fmt, fs};

use wasmtime::component::{Component, Linker, ResourceAny};
use wasmtime::{Config, Engine, ResourceLimiter, Store, Trap};

use super::manifest::{Manifest, ManifestError};
use super::{
    AttrValue, CALL_TICKS, EPOCH_TICK, Event, FullLog, FullOut, FullSpan, Level, Lines,
    MEMORY_LIMIT, PluginDiag, PluginLog, PluginOut, PluginSpan, SpanKind, SpanPart, StatusCode,
};

mod bindings {
    #![allow(unreachable_pub, missing_docs, dead_code, clippy::all)]
    wasmtime::component::bindgen!({
        path: "../../wit/logapp-telemetry-0.1.0.wit",
        world: "reader-plugin",
    });
}

use bindings::logapp::telemetry::types as wit;

/// One batch handed to a plugin: lines `first_line ..` as bytes on disk, and each line's
/// length with its line ending. The reader worker keeps two and reuses them (it reads
/// the next batch while the plugin runs this one).
pub use bindings::logapp::telemetry::types::Batch;

// ---------- the engine and its ticker ----------

struct Shared {
    engine: Engine,
    ticker: Thread,
}

/// Plugin calls running now; the ticker sleeps while there are none.
static RUNNING: AtomicUsize = AtomicUsize::new(0);
static SHARED: OnceLock<Result<Shared, String>> = OnceLock::new();

fn shared() -> Result<&'static Shared, String> {
    SHARED
        .get_or_init(|| {
            let mut cfg = Config::new();
            cfg.wasm_component_model(true).epoch_interruption(true);
            let engine = Engine::new(&cfg).map_err(|e| format!("{e:#}"))?;
            let ticking = engine.clone();
            let ticker = thread::Builder::new()
                .name("plugin-epoch".into())
                .spawn(move || {
                    loop {
                        if RUNNING.load(Ordering::Acquire) == 0 {
                            // `Running::start` unparks; a wake-up before this park is kept.
                            thread::park();
                            continue;
                        }
                        thread::sleep(EPOCH_TICK);
                        ticking.increment_epoch();
                    }
                })
                .map_err(|e| e.to_string())?;
            Ok(Shared {
                engine,
                ticker: ticker.thread().clone(),
            })
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Held while a plugin call runs, so the epoch ticks.
struct Running;

impl Running {
    fn start(shared: &Shared) -> Running {
        RUNNING.fetch_add(1, Ordering::AcqRel);
        shared.ticker.unpark();
        Running
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::AcqRel);
    }
}

// ---------- a store and its limits ----------

/// A store's data: its limits.
pub(crate) struct State {
    limits: Limits,
}

struct Limits {
    /// Largest linear memory asked for, in bytes.
    peak: usize,
    /// A growth past [`MEMORY_LIMIT`] was refused during this call.
    refused: bool,
}

impl ResourceLimiter for Limits {
    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        self.peak = self.peak.max(desired);
        if desired > MEMORY_LIMIT {
            self.refused = true;
            return Ok(false);
        }
        Ok(true)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        Ok(desired <= 100_000)
    }
}

fn new_store(engine: &Engine) -> Store<State> {
    let mut store = Store::new(
        engine,
        State {
            limits: Limits {
                peak: 0,
                refused: false,
            },
        },
    );
    store.limiter(|s| &mut s.limits as &mut dyn ResourceLimiter);
    store.set_epoch_deadline(CALL_TICKS);
    store
}

/// Why a call failed, as the diagnostic says it after `plugin: `.
fn reason(store: &Store<State>, e: &wasmtime::Error) -> String {
    if store.data().limits.refused {
        return format!("out of memory (limit {} MB)", MEMORY_LIMIT >> 20);
    }
    match e.downcast_ref::<Trap>() {
        Some(Trap::Interrupt) => "timed out".to_string(),
        Some(trap) => format!("crashed ({trap})"),
        None => format!("failed ({e:#})"),
    }
}

// ---------- loading ----------

/// Why a plugin did not load.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadError {
    /// wasmtime could not start (should not happen).
    Engine(String),
    Manifest(ManifestError),
    /// The `.wasm` could not be read.
    Wasm(String),
    /// A core module, not a component.
    NotComponent,
    /// Not valid WebAssembly, or Cranelift refused it.
    Compile(String),
    /// It imports something: the sandbox gives nothing.
    Imports(String),
    /// It does not export the contract's `reader`.
    Exports(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Engine(e) => write!(f, "the WebAssembly engine did not start: {e}"),
            LoadError::Manifest(e) => e.fmt(f),
            LoadError::Wasm(e) => write!(f, "cannot read the plugin: {e}"),
            LoadError::NotComponent => {
                write!(
                    f,
                    "a WebAssembly module, not a component (make one with `wasm-tools component new`; see plugins/build.sh)"
                )
            }
            LoadError::Compile(e) => write!(f, "not valid WebAssembly: {e}"),
            LoadError::Imports(e) => {
                write!(
                    f,
                    "imports something outside the contract (plugins get no files, network or commands): {e}"
                )
            }
            LoadError::Exports(e) => write!(f, "does not export logapp:telemetry/reader: {e}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// What a component's first 8 bytes are: `\0asm`, then version 1 layer 0 for a core
/// module, or version 0xd layer 1 for a component.
pub(crate) fn wasm_kind(bytes: &[u8]) -> Result<(), LoadError> {
    match bytes.get(..8) {
        Some([0, b'a', b's', b'm', 0x0d, 0, 1, 0]) => Ok(()),
        Some([0, b'a', b's', b'm', 1, 0, 0, 0]) => Err(LoadError::NotComponent),
        _ => Err(LoadError::Compile("no WebAssembly header".into())),
    }
}

/// A plugin ready to open sessions: compiled, imports resolved. Share it (`Arc`) between
/// the reader workers.
pub struct LoadedPlugin {
    pub manifest: Manifest,
    pub dir: PathBuf,
    pre: bindings::ReaderPluginPre<State>,
}

impl fmt::Debug for LoadedPlugin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedPlugin")
            .field("manifest", &self.manifest)
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl LoadedPlugin {
    /// Loads the plugin in `dir` (its `plugin.toml` and `.wasm`). `cache_dir` keeps compiled
    /// modules between runs; `None` compiles every time.
    pub fn load(dir: &Path, cache_dir: Option<&Path>) -> Result<LoadedPlugin, LoadError> {
        let manifest = Manifest::read_dir(dir).map_err(LoadError::Manifest)?;
        let wasm = fs::read(dir.join(&manifest.wasm))
            .map_err(|e| LoadError::Wasm(format!("{}: {e}", manifest.wasm)))?;
        wasm_kind(&wasm)?;
        let shared = shared().map_err(LoadError::Engine)?;
        let component = compile(&shared.engine, &wasm, cache_dir)?;
        let linker: Linker<State> = Linker::new(&shared.engine);
        let pre = linker
            .instantiate_pre(&component)
            .map_err(|e| LoadError::Imports(format!("{e:#}")))?;
        let pre = bindings::ReaderPluginPre::new(pre)
            .map_err(|e| LoadError::Exports(format!("{e:#}")))?;
        Ok(LoadedPlugin {
            manifest,
            dir: dir.to_path_buf(),
            pre,
        })
    }

    /// `<name> <version>`, as diagnostics name the plugin.
    pub fn label(&self) -> String {
        format!("{} {}", self.manifest.name, self.manifest.version)
    }
}

/// The cache file's key: the `.wasm` and everything that makes a compiled module fit an
/// engine (wasmtime's version, its settings, the CPU's features).
fn cache_key(engine: &Engine, wasm: &[u8]) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    engine.precompile_compatibility_hash().hash(&mut h);
    crate::hash::fnv1a_parts(&[wasm, &h.finish().to_le_bytes()])
}

fn compile(engine: &Engine, wasm: &[u8], cache_dir: Option<&Path>) -> Result<Component, LoadError> {
    let new = || Component::new(engine, wasm).map_err(|e| LoadError::Compile(format!("{e:#}")));
    let Some(dir) = cache_dir else { return new() };
    let path = dir.join(format!("{:016x}.cwasm", cache_key(engine, wasm)));
    if path.is_file() {
        // SAFETY: the file is one `compile` wrote with `Component::serialize`, named by the
        // hash of the `.wasm` and of the engine's compatibility; wasmtime checks the
        // engine again and refuses a file that does not fit. Someone able to change it
        // can already change the app in the same user's folders.
        match unsafe { Component::deserialize_file(engine, &path) } {
            Ok(c) => return Ok(c),
            Err(e) => {
                log::warn!("plugin cache {}: {e:#}; compiling again", path.display());
                let _ = fs::remove_file(&path);
            }
        }
    }
    let component = new()?;
    match component.serialize() {
        Ok(bytes) => {
            if let Err(e) =
                fs::create_dir_all(dir).and_then(|()| crate::fs_util::write_atomic(&path, &bytes))
            {
                log::warn!("plugin cache {}: {e}", path.display());
            }
        }
        Err(e) => log::warn!("plugin cache: {e:#}"),
    }
    Ok(component)
}

// ---------- reading ----------

/// A session could not be opened, or reading again failed: the text after `plugin: `.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostError(pub String);

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "plugin: {}", self.0)
    }
}

impl std::error::Error for HostError {}

/// Reading one file with a plugin, for as long as its Telemetry Model lives.
pub struct Session {
    shared: &'static Shared,
    store: Store<State>,
    instance: bindings::ReaderPlugin,
    handle: Option<ResourceAny>,
    /// The first line the plugin said it still holds after the last batch.
    held_from: Option<u64>,
    stopped: bool,
}

impl Session {
    /// Opens a session on `file_name` (no folder) with `settings`, a JSON object
    /// ([`Manifest::settings_json`]).
    pub fn new(
        plugin: &LoadedPlugin,
        file_name: &str,
        settings: &str,
    ) -> Result<Session, HostError> {
        let shared = shared().map_err(HostError)?;
        let mut store = new_store(&shared.engine);
        let _running = Running::start(shared);
        let instance = plugin
            .pre
            .instantiate(&mut store)
            .map_err(|e| HostError(reason(&store, &e)))?;
        let handle = instance
            .logapp_telemetry_reader()
            .session()
            .call_constructor(&mut store, file_name, settings)
            .map_err(|e| HostError(reason(&store, &e)))?;
        Ok(Session {
            shared,
            store,
            instance,
            handle: Some(handle),
            held_from: None,
            stopped: false,
        })
    }

    /// Feeds the next batch. `last` on the last batch of a file that is not live.
    /// Records whose lines are not in this batch (nor in lines held from earlier ones)
    /// are dropped with `plugin: lines out of batch`. When the plugin traps, runs out of
    /// time or of memory, the session stops: the out says so, and later calls give
    /// nothing.
    pub fn feed(&mut self, batch: &Batch, last: bool) -> PluginOut {
        let Some(handle) = self.handle.filter(|_| !self.stopped) else {
            return PluginOut {
                stopped: true,
                ..PluginOut::default()
            };
        };
        self.store.set_epoch_deadline(CALL_TICKS);
        self.store.data_mut().limits.refused = false;
        let result = {
            let _running = Running::start(self.shared);
            self.instance.logapp_telemetry_reader().session().call_feed(
                &mut self.store,
                handle,
                batch,
                last,
            )
        };
        let end = batch.first_line + batch.lens.len() as u64;
        match result {
            Ok(out) => {
                let from = self
                    .held_from
                    .map_or(batch.first_line, |h| h.min(batch.first_line));
                let out = checked_batch_out(out, from, end, batch.first_line);
                self.held_from = out.held_from;
                out
            }
            Err(e) => {
                self.stopped = true;
                let mut out = PluginOut {
                    stopped: true,
                    ..PluginOut::default()
                };
                out.error("plugin", &reason(&self.store, &e), batch.first_line);
                out
            }
        }
    }

    /// Whether the session stopped (trap, time, memory).
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// The largest linear memory the plugin asked for so far, in bytes.
    pub fn memory_peak(&self) -> usize {
        self.store.data().limits.peak
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take()
            && !self.stopped
        {
            self.store.set_epoch_deadline(CALL_TICKS);
            let _running = Running::start(self.shared);
            let _ = handle.resource_drop(&mut self.store);
        }
    }
}

/// Reads `batch` again whole, with no state: the lines of one or a few records chosen in
/// the app. Records whose lines are not in the batch are dropped as in [`Session::feed`].
pub fn reread(plugin: &LoadedPlugin, batch: &Batch, settings: &str) -> Result<FullOut, HostError> {
    let shared = shared().map_err(HostError)?;
    let mut store = new_store(&shared.engine);
    let _running = Running::start(shared);
    let instance = plugin
        .pre
        .instantiate(&mut store)
        .map_err(|e| HostError(reason(&store, &e)))?;
    let out = instance
        .logapp_telemetry_reader()
        .call_reread(&mut store, batch, settings)
        .map_err(|e| HostError(reason(&store, &e)))?;
    let end = batch.first_line + batch.lens.len() as u64;
    Ok(checked_full_out(out, batch.first_line, end))
}

// ---------- checking what a plugin gave ----------

/// Why a record was dropped.
#[derive(Default)]
struct Dropped {
    lines: bool,
    strings: bool,
}

impl Dropped {
    fn report(self, strings: &mut Vec<String>, diags: &mut Vec<PluginDiag>, line: u64) {
        let mut add = |reason: &str| {
            let mut intern = |s: &str| match strings.iter().rposition(|x| x == s) {
                Some(i) => i as u32,
                None => {
                    strings.push(s.to_string());
                    (strings.len() - 1) as u32
                }
            };
            let (field, reason) = (intern("plugin"), intern(reason));
            diags.push(PluginDiag {
                field,
                reason,
                level: Level::Error,
                line,
            });
        };
        if self.lines {
            add("lines out of batch");
        }
        if self.strings {
            add("string index out of range");
        }
    }
}

/// `lines` lies in `from..end` and has at least one line.
fn lines_ok(l: &wit::Lines, from: u64, end: u64) -> Option<Lines> {
    let lines = Lines {
        first: l.first,
        count: l.count,
    };
    (l.count > 0 && l.first >= from && l.first.checked_add(u64::from(l.count))? <= end)
        .then_some(lines)
}

fn trace_bytes((hi, lo): (u64, u64)) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&hi.to_be_bytes());
    b[8..].copy_from_slice(&lo.to_be_bytes());
    b
}

fn span(
    s: &wit::LightSpan,
    from: u64,
    end: u64,
    n_strings: usize,
    dropped: &mut Dropped,
) -> Option<PluginSpan> {
    let Some(lines) = lines_ok(&s.lines, from, end) else {
        dropped.lines = true;
        return None;
    };
    if s.name as usize >= n_strings || s.service as usize >= n_strings {
        dropped.strings = true;
        return None;
    }
    Some(PluginSpan {
        lines,
        part: match s.part {
            wit::SpanPart::Whole => SpanPart::Whole,
            wit::SpanPart::Start => SpanPart::Start,
            wit::SpanPart::End => SpanPart::End,
        },
        trace_id: trace_bytes(s.trace_id),
        span_id: s.span_id.to_be_bytes(),
        parent: s.parent.map(u64::to_be_bytes),
        name: s.name,
        service: s.service,
        kind: match s.kind {
            wit::SpanKind::Unspecified => SpanKind::Unspecified,
            wit::SpanKind::Internal => SpanKind::Internal,
            wit::SpanKind::Server => SpanKind::Server,
            wit::SpanKind::Client => SpanKind::Client,
            wit::SpanKind::Producer => SpanKind::Producer,
            wit::SpanKind::Consumer => SpanKind::Consumer,
        },
        status: match s.status {
            wit::StatusCode::Unset => StatusCode::Unset,
            wit::StatusCode::Ok => StatusCode::Ok,
            wit::StatusCode::Error => StatusCode::Error,
        },
        start_ns: s.start_ns,
        end_ns: s.end_ns,
    })
}

fn log(
    l: &wit::LightLog,
    from: u64,
    end: u64,
    n_strings: usize,
    dropped: &mut Dropped,
) -> Option<PluginLog> {
    let Some(lines) = lines_ok(&l.lines, from, end) else {
        dropped.lines = true;
        return None;
    };
    if l.service as usize >= n_strings {
        dropped.strings = true;
        return None;
    }
    Some(PluginLog {
        lines,
        time_ns: l.time_ns,
        severity: l.severity,
        trace_id: l.trace_id.map(trace_bytes),
        span_id: l.span_id.map(u64::to_be_bytes),
        service: l.service,
    })
}

fn diag(d: &wit::Diag, n_strings: usize, dropped: &mut Dropped) -> Option<PluginDiag> {
    if d.field as usize >= n_strings || d.reason as usize >= n_strings {
        dropped.strings = true;
        return None;
    }
    let level = match d.level {
        wit::Level::Error => Level::Error,
        wit::Level::Warning => Level::Warning,
    };
    Some(PluginDiag {
        field: d.field,
        reason: d.reason,
        level,
        line: d.line,
    })
}

/// Checks one batch's out: records in `from..end`, string indexes in the table.
fn checked_batch_out(o: wit::BatchOut, from: u64, end: u64, first_line: u64) -> PluginOut {
    let n = o.strings.len();
    let mut dropped = Dropped::default();
    let spans = o
        .spans
        .iter()
        .filter_map(|s| span(s, from, end, n, &mut dropped))
        .collect();
    let logs = o
        .logs
        .iter()
        .filter_map(|l| log(l, from, end, n, &mut dropped))
        .collect();
    let mut diags: Vec<PluginDiag> = o
        .diags
        .iter()
        .filter_map(|d| diag(d, n, &mut dropped))
        .collect();
    let mut strings = o.strings;
    dropped.report(&mut strings, &mut diags, first_line);
    PluginOut {
        spans,
        logs,
        strings,
        diags,
        held_from: o.held_from.filter(|h| (from..end).contains(h)),
        stopped: false,
    }
}

fn attrs(a: Vec<(String, wit::AttrValue)>) -> super::Attrs {
    a.into_iter()
        .map(|(k, v)| {
            let v = match v {
                wit::AttrValue::Str(s) => AttrValue::Str(s),
                wit::AttrValue::Int(n) => AttrValue::Int(n),
                wit::AttrValue::Float(x) => AttrValue::Float(x),
                wit::AttrValue::Boolean(b) => AttrValue::Bool(b),
            };
            (k, v)
        })
        .collect()
}

/// Checks what reading again gave, like [`checked_batch_out`].
fn checked_full_out(o: wit::FullOut, from: u64, end: u64) -> FullOut {
    let n = o.strings.len();
    let mut dropped = Dropped::default();
    let mut spans = Vec::with_capacity(o.spans.len());
    for s in o.spans {
        if let Some(light) = span(&s.light, from, end, n, &mut dropped) {
            spans.push(FullSpan {
                light,
                status_message: s.status_message,
                attrs: attrs(s.attrs),
                resource: attrs(s.resource),
                events: s
                    .events
                    .into_iter()
                    .map(|e| Event {
                        time_ns: e.time_ns,
                        name: e.name,
                        attrs: attrs(e.attrs),
                    })
                    .collect(),
            });
        }
    }
    let mut logs = Vec::with_capacity(o.logs.len());
    for l in o.logs {
        if let Some(light) = log(&l.light, from, end, n, &mut dropped) {
            logs.push(FullLog {
                light,
                body: l.body,
                attrs: attrs(l.attrs),
            });
        }
    }
    let mut diags: Vec<PluginDiag> = o
        .diags
        .iter()
        .filter_map(|d| diag(d, n, &mut dropped))
        .collect();
    let mut strings = o.strings;
    dropped.report(&mut strings, &mut diags, from);
    FullOut {
        spans,
        logs,
        strings,
        diags,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(first: u64, count: u32, name: u32) -> wit::LightSpan {
        wit::LightSpan {
            lines: wit::Lines { first, count },
            part: wit::SpanPart::Whole,
            trace_id: (1, 2),
            span_id: 3,
            parent: None,
            name,
            service: 0,
            kind: wit::SpanKind::Server,
            status: wit::StatusCode::Ok,
            start_ns: Some(1),
            end_ns: Some(2),
        }
    }

    #[test]
    fn drops_records_out_of_the_batch() {
        let out = wit::BatchOut {
            spans: vec![
                light(4096, 1, 0),
                light(9000, 1, 0),
                light(8191, 2, 0),
                light(5000, 0, 0),
                light(4100, 1, 7),
            ],
            logs: vec![],
            strings: vec!["GET /orders".into()],
            diags: vec![],
            held_from: Some(10_000),
        };
        let out = checked_batch_out(out, 4096, 8192, 4096);
        assert_eq!(out.spans.len(), 1);
        assert_eq!(
            out.spans[0].lines,
            Lines {
                first: 4096,
                count: 1
            }
        );
        assert_eq!(out.spans[0].trace_id[7], 1);
        assert_eq!(out.spans[0].trace_id[15], 2);
        assert_eq!(out.held_from, None);
        let said: Vec<(&str, &str, u64)> = out
            .diags
            .iter()
            .map(|d| (out.string(d.field), out.string(d.reason), d.line))
            .collect();
        assert_eq!(
            said,
            [
                ("plugin", "lines out of batch", 4096),
                ("plugin", "string index out of range", 4096)
            ]
        );
    }

    #[test]
    fn tells_a_component_from_a_module() {
        assert_eq!(wasm_kind(b"\0asm\x0d\0\x01\0rest"), Ok(()));
        assert_eq!(
            wasm_kind(b"\0asm\x01\0\0\0rest"),
            Err(LoadError::NotComponent)
        );
        assert!(wasm_kind(b"PK\x03\x04").is_err());
    }
}
