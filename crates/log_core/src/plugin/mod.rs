//! Reader Plugins (ADR-0037, change `reader-plugins`): WebAssembly components the user
//! writes and installs, which read a Log Format's lines as telemetry.
//!
//! - [`manifest`]: a plugin's `plugin.toml`.
//! - [`host`]: wasmtime with Cranelift, the compiled-module cache, the sandbox and its
//!   limits; [`Session`] reads one file batch by batch, [`reread`] reads one record again.
//! - [`store`]: the installed plugins under `<app data>/plugins/`.
//!
//! The contract is `wit/logapp-telemetry-0.1.0.wit` at the repository root. The records a
//! plugin gives come out as [`PluginOut`] / [`FullOut`], kept apart from
//! `telemetry::model` on purpose: the reader worker turns them into the Assembler's
//! input (task group 7).

pub mod host;
pub mod manifest;
pub mod store;
pub mod to_model;

pub use host::{Batch, HostError, LoadError, LoadedPlugin, Session, reread};
pub use manifest::{Manifest, ManifestError, Setting, SettingKind};
pub use store::{InstallError, Installed, Listed, PluginStore, Removed};

/// The contract's package, without version.
pub const API_PACKAGE: &str = "logapp:telemetry";
/// Versions of the contract this app reads plugins of.
pub const API_VERSIONS: &[&str] = &["0.1.0"];

/// A batch is at most this many lines…
pub const BATCH_LINES: usize = 4096;
/// …or this many bytes, whichever comes first (a single longer line is a batch alone).
pub const BATCH_BYTES: usize = 1 << 20;
/// Linear memory one session may grow to.
pub const MEMORY_LIMIT: usize = 64 << 20;
/// How often the engine's epoch ticks while a plugin runs.
pub const EPOCH_TICK: std::time::Duration = std::time::Duration::from_millis(10);
/// Ticks one call (a batch, opening a session, reading again) may take: 1 s.
pub const CALL_TICKS: u64 = 100;

/// The lines of one record: the first (line number in the file) and how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Lines {
    pub first: u64,
    pub count: u32,
}

impl Lines {
    /// One past the last line.
    pub fn end(self) -> u64 {
        self.first + u64::from(self.count)
    }

    pub fn contains(self, line: u64) -> bool {
        (self.first..self.end()).contains(&line)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanPart {
    Whole,
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanKind {
    Unspecified,
    Internal,
    Server,
    Client,
    Producer,
    Consumer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusCode {
    Unset,
    Ok,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
}

/// The light part of a span. Ids are bytes as in `telemetry::model` (`TraceId`,
/// `SpanId`); `name` and `service` index [`PluginOut::strings`].
#[derive(Debug, Clone, PartialEq)]
pub struct PluginSpan {
    pub lines: Lines,
    pub part: SpanPart,
    pub trace_id: [u8; 16],
    pub span_id: [u8; 8],
    pub parent: Option<[u8; 8]>,
    pub name: u32,
    pub service: u32,
    pub kind: SpanKind,
    pub status: StatusCode,
    pub start_ns: Option<u64>,
    pub end_ns: Option<u64>,
}

/// The light part of a Log Record; `service` indexes [`PluginOut::strings`].
#[derive(Debug, Clone, PartialEq)]
pub struct PluginLog {
    pub lines: Lines,
    pub time_ns: u64,
    /// OTel severity number, 0 unset.
    pub severity: u8,
    pub trace_id: Option<[u8; 16]>,
    pub span_id: Option<[u8; 8]>,
    pub service: u32,
}

/// `field` and `reason` index [`PluginOut::strings`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginDiag {
    pub field: u32,
    pub reason: u32,
    pub level: Level,
    pub line: u64,
}

/// What one batch gave, checked: every record's lines are in the batch (or in lines the
/// plugin said it held) and every string index is in `strings`. Records that were not
/// were dropped with a `plugin: …` diagnostic.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PluginOut {
    pub spans: Vec<PluginSpan>,
    pub logs: Vec<PluginLog>,
    pub strings: Vec<String>,
    pub diags: Vec<PluginDiag>,
    /// The first line the plugin still holds (progress, and lines a later batch may use).
    pub held_from: Option<u64>,
    /// The session stopped on this batch (trap, time or memory): its `plugin: …`
    /// diagnostic is in `diags`, and later batches give nothing.
    pub stopped: bool,
}

impl PluginOut {
    /// Index of `s` in `strings`, adding it at the end (host diagnostics only: plugins
    /// send a table already without repeats).
    pub(crate) fn intern(&mut self, s: &str) -> u32 {
        if let Some(i) = self.strings.iter().rposition(|x| x == s) {
            return i as u32;
        }
        self.strings.push(s.to_string());
        (self.strings.len() - 1) as u32
    }

    /// Adds an error `field: reason` at `line`.
    pub(crate) fn error(&mut self, field: &str, reason: &str, line: u64) {
        let (field, reason) = (self.intern(field), self.intern(reason));
        self.diags.push(PluginDiag {
            field,
            reason,
            level: Level::Error,
            line,
        });
    }

    pub fn string(&self, i: u32) -> &str {
        self.strings.get(i as usize).map_or("", String::as_str)
    }
}

/// A value of an attribute.
#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

pub type Attrs = Vec<(String, AttrValue)>;

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub time_ns: u64,
    pub name: String,
    pub attrs: Attrs,
}

/// A span read again whole.
#[derive(Debug, Clone, PartialEq)]
pub struct FullSpan {
    pub light: PluginSpan,
    pub status_message: String,
    pub attrs: Attrs,
    pub resource: Attrs,
    pub events: Vec<Event>,
}

/// A Log Record read again whole.
#[derive(Debug, Clone, PartialEq)]
pub struct FullLog {
    pub light: PluginLog,
    pub body: String,
    pub attrs: Attrs,
}

/// What reading lines again gave, checked like [`PluginOut`]; string indexes in the
/// light parts index `strings`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FullOut {
    pub spans: Vec<FullSpan>,
    pub logs: Vec<FullLog>,
    pub strings: Vec<String>,
    pub diags: Vec<PluginDiag>,
}

impl FullOut {
    pub fn string(&self, i: u32) -> &str {
        self.strings.get(i as usize).map_or("", String::as_str)
    }
}
