//! The Telemetry Model: spans and log records as OpenTelemetry has them,
//! each kept with the Source File line it was read from. Whatever a file is
//! written in (OTLP, a team's own log lines), it ends up as these records.

use std::fmt;

/// Where a record was read: the Log Space's number for its Source File and
/// the line in that file (from 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Src {
    pub file: u32,
    pub line: u64,
}

/// A trace id, 16 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TraceId(pub [u8; 16]);

/// A span id, 8 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SpanId(pub [u8; 8]);

fn write_hex(f: &mut fmt::Formatter<'_>, bytes: &[u8]) -> fmt::Result {
    for b in bytes {
        write!(f, "{b:02x}")?;
    }
    Ok(())
}

impl fmt::Display for TraceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_hex(f, &self.0)
    }
}

impl fmt::Debug for TraceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_hex(f, &self.0)
    }
}

impl fmt::Display for SpanId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_hex(f, &self.0)
    }
}

impl fmt::Debug for SpanId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_hex(f, &self.0)
    }
}

impl TraceId {
    pub fn from_slice(b: &[u8]) -> Option<Self> {
        b.try_into().ok().map(TraceId)
    }
}

impl SpanId {
    pub fn from_slice(b: &[u8]) -> Option<Self> {
        b.try_into().ok().map(SpanId)
    }
}

/// OTLP's numbering: 0 unspecified … 5 consumer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SpanKind {
    Unspecified,
    #[default]
    Internal,
    Server,
    Client,
    Producer,
    Consumer,
}

impl SpanKind {
    pub fn from_number(n: i64) -> Option<Self> {
        Some(match n {
            0 => SpanKind::Unspecified,
            1 => SpanKind::Internal,
            2 => SpanKind::Server,
            3 => SpanKind::Client,
            4 => SpanKind::Producer,
            5 => SpanKind::Consumer,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            SpanKind::Unspecified => "UNSPECIFIED",
            SpanKind::Internal => "INTERNAL",
            SpanKind::Server => "SERVER",
            SpanKind::Client => "CLIENT",
            SpanKind::Producer => "PRODUCER",
            SpanKind::Consumer => "CONSUMER",
        }
    }
}

/// OTLP's numbering: 0 unset, 1 ok, 2 error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StatusCode {
    #[default]
    Unset,
    Ok,
    Error,
}

impl StatusCode {
    pub fn from_number(n: i64) -> Option<Self> {
        Some(match n {
            0 => StatusCode::Unset,
            1 => StatusCode::Ok,
            2 => StatusCode::Error,
            _ => return None,
        })
    }
}

/// OTLP's SeverityNumber, 1–24; 0 is unspecified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Severity(pub u8);

impl Severity {
    pub const TRACE: Severity = Severity(1);
    pub const DEBUG: Severity = Severity(5);
    pub const INFO: Severity = Severity(9);
    pub const WARN: Severity = Severity(13);
    pub const ERROR: Severity = Severity(17);
    pub const FATAL: Severity = Severity(21);

    pub fn is_error(self) -> bool {
        self.0 >= 17
    }
}

/// The value of an attribute, keeping its type.
#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    Str(String),
    Int(i64),
    Double(f64),
    Bool(bool),
    Array(Vec<AttrValue>),
}

impl fmt::Display for AttrValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AttrValue::Str(s) => f.write_str(s),
            AttrValue::Int(i) => write!(f, "{i}"),
            AttrValue::Double(d) => write!(f, "{d}"),
            AttrValue::Bool(b) => write!(f, "{b}"),
            AttrValue::Array(a) => {
                f.write_str("[")?;
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{v}")?;
                }
                f.write_str("]")
            }
        }
    }
}

pub type Attrs = Vec<(String, AttrValue)>;

/// The value of `key` in `attrs`.
pub fn attr<'a>(attrs: &'a Attrs, key: &str) -> Option<&'a AttrValue> {
    attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub time_ns: u64,
    pub name: String,
    pub attrs: Attrs,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub trace_id: TraceId,
    pub span_id: SpanId,
    pub attrs: Attrs,
}

/// A span as read from one line: whole, or the start or end part of it
/// (then the time of the other part is `None`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpanRec {
    pub trace_id: Option<TraceId>,
    pub span_id: Option<SpanId>,
    pub parent: Option<SpanId>,
    pub name: String,
    pub kind: SpanKind,
    pub start_ns: Option<u64>,
    pub end_ns: Option<u64>,
    pub status: StatusCode,
    pub status_message: String,
    pub service: String,
    pub scope: String,
    pub attrs: Attrs,
    pub resource: Attrs,
    pub events: Vec<Event>,
    pub links: Vec<Link>,
    pub src: Src,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LogRec {
    pub time_ns: u64,
    pub severity: Severity,
    pub severity_text: String,
    pub body: String,
    pub trace_id: Option<TraceId>,
    pub span_id: Option<SpanId>,
    pub service: String,
    pub attrs: Attrs,
    pub resource: Attrs,
    pub src: Src,
}

/// What one line gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    /// A whole span: both times known.
    Span(SpanRec),
    /// The line that opens a span; its end comes on another line.
    SpanStart(SpanRec),
    /// The line that closes a span opened on another line.
    SpanEnd(SpanRec),
    Log(LogRec),
}

/// The service name when none is given.
pub const UNKNOWN_SERVICE: &str = "unknown";

// ----- what a reader gives the Assembler ----------------------------------------------
//
// Every reader (the OTLP reader, a Reader Plugin, the Telemetry Mapping until
// it goes) hands the Assembler the same thing: a `ReadOut` per batch of lines,
// made of light records (what the Telemetry Model keeps, fixed-size ids, names
// as numbers into the batch's string table) and diagnostics. The full records
// (`Record`, with attributes, events, body) come only when a record's lines
// are read again (`FullOut`).

use super::convert::Reason;
use super::diag::{DiagHit, Level};

/// The lines of one record: they are always next to each other (the Chunks
/// of a Chunked Record, a Parent Line and its Continuation Lines). `first`
/// is the record's own line (the one to go to), from 0 in its Source File.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Lines {
    pub first: u64,
    /// How many lines; 0 is read as 1.
    pub count: u32,
}

impl Lines {
    pub fn one(line: u64) -> Self {
        Lines { first: line, count: 1 }
    }

    pub fn len(&self) -> u32 {
        self.count.max(1)
    }

    /// The last line of the record.
    pub fn last(&self) -> u64 {
        self.first + self.len() as u64 - 1
    }

    pub fn contains(&self, line: u64) -> bool {
        line >= self.first && line <= self.last()
    }
}

/// Which part of a span a record is: a whole span, or its Span Start or Span
/// End (two records, each with its own lines).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SpanPart {
    #[default]
    Whole,
    Start,
    End,
}

/// The id OpenTelemetry calls invalid: all zeros. A reader that has no id gives it.
pub const NO_TRACE_ID: TraceId = TraceId([0; 16]);
pub const NO_SPAN_ID: SpanId = SpanId([0; 8]);

/// The light part of a span: exactly what the Telemetry Model keeps.
/// `name` and `service` are numbers into the batch's `strings`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightSpan {
    pub lines: Lines,
    pub part: SpanPart,
    pub trace_id: TraceId,
    pub span_id: SpanId,
    pub parent: Option<SpanId>,
    pub name: u32,
    pub service: u32,
    pub kind: SpanKind,
    pub status: StatusCode,
    pub start_ns: Option<u64>,
    pub end_ns: Option<u64>,
}

/// The light part of a log record. Its body comes only when it is read again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightLog {
    pub lines: Lines,
    pub time_ns: u64,
    pub severity: Severity,
    pub trace_id: Option<TraceId>,
    pub span_id: Option<SpanId>,
    /// A number into the batch's `strings`.
    pub service: u32,
}

/// One problem a reader saw, at a line of the file the batch is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadDiag {
    /// The field it is about, as shown ("trace id", "status", "line").
    pub field: &'static str,
    pub reason: Reason,
    pub level: Level,
    pub line: u64,
}

impl ReadDiag {
    pub fn error(field: &'static str, reason: Reason, line: u64) -> Self {
        ReadDiag { field, reason, level: Level::Error, line }
    }

    /// The diagnostic as the Assembler keeps it, for file `file`.
    pub fn hit(&self, file: u32) -> DiagHit {
        DiagHit { field: self.field, reason: self.reason.clone(), level: self.level, src: Src { file, line: self.line } }
    }
}

/// What a reader gives for one batch of lines of one file: the shape every
/// reader shares (it took the place of the mapping's `MapOut`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReadOut {
    pub spans: Vec<LightSpan>,
    pub logs: Vec<LightLog>,
    /// The batch's string table: 4 096 spans named "GET /orders" carry the name once.
    pub strings: Vec<String>,
    pub diags: Vec<ReadDiag>,
    /// The first line the reader still holds (a Chunked Record not finished):
    /// lines before it are read. None: it holds none.
    pub held_from: Option<u64>,
}

impl ReadOut {
    pub fn is_empty(&self) -> bool {
        self.spans.is_empty() && self.logs.is_empty() && self.diags.is_empty()
    }

    /// String `i` of the table; "" when there is none.
    pub fn text(&self, i: u32) -> &str {
        self.strings.get(i as usize).map_or("", String::as_str)
    }

    /// Drops the records that lack a required field, each counted in the
    /// diagnostics at its first line (spec `telemetry-mapping`, "Field bắt
    /// buộc và field thiếu"), whatever reader gave them; and gives the
    /// optional ones their default (an all-zero parent, trace or span id of a
    /// log is none; no line count is one line). A span needs its trace id,
    /// span id, a name (a Span Start or Span End may leave it to the other
    /// part, as a Telemetry Mapping's could) and a time: start or end for a whole span, start for a Span Start, end for a
    /// Span End. A log record needs its time; its body is the reader's to
    /// check, as only reading it again gives it.
    pub fn check(&mut self) {
        let mut diags = std::mem::take(&mut self.diags);
        let strings = &self.strings;
        let blank = |i: u32| strings.get(i as usize).is_none_or(|s| s.trim().is_empty());
        self.spans.retain_mut(|s| {
            let at = s.lines.first;
            s.lines.count = s.lines.len();
            if s.parent == Some(NO_SPAN_ID) {
                s.parent = None;
            }
            let mut missing = Vec::new();
            if s.trace_id == NO_TRACE_ID {
                missing.push("trace id");
            }
            if s.span_id == NO_SPAN_ID {
                missing.push("span id");
            }
            if s.part == SpanPart::Whole && blank(s.name) {
                missing.push("name");
            }
            match s.part {
                SpanPart::Whole if s.start_ns.is_none() && s.end_ns.is_none() => missing.push("start"),
                SpanPart::Start if s.start_ns.is_none() => missing.push("start"),
                SpanPart::End if s.end_ns.is_none() => missing.push("end"),
                _ => {}
            }
            for f in &missing {
                diags.push(ReadDiag::error(*f, Reason::Missing, at));
            }
            missing.is_empty()
        });
        self.logs.retain_mut(|l| {
            l.lines.count = l.lines.len();
            if l.trace_id == Some(NO_TRACE_ID) {
                l.trace_id = None;
            }
            if l.span_id == Some(NO_SPAN_ID) {
                l.span_id = None;
            }
            if l.time_ns == 0 {
                diags.push(ReadDiag::error("time", Reason::Missing, l.lines.first));
                return false;
            }
            true
        });
        self.diags = diags;
    }
}

/// Builds a [`ReadOut`] from full records, for the readers that read a
/// record whole (OTLP, the Telemetry Mapping): only the light part is kept,
/// each name and service once in the string table.
#[derive(Debug, Default)]
pub struct ReadOutBuilder {
    out: ReadOut,
    ix: std::collections::HashMap<String, u32>,
}

impl ReadOutBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of `s` in the batch's string table.
    pub fn string(&mut self, s: &str) -> u32 {
        if let Some(&n) = self.ix.get(s) {
            return n;
        }
        let n = self.out.strings.len() as u32;
        self.out.strings.push(s.to_string());
        self.ix.insert(s.to_string(), n);
        n
    }

    /// The light part of `rec`, read from `count` lines from its `src` line.
    pub fn push(&mut self, rec: &Record, count: u32) {
        let (s, part) = match rec {
            Record::Span(s) => (s, SpanPart::Whole),
            Record::SpanStart(s) => (s, SpanPart::Start),
            Record::SpanEnd(s) => (s, SpanPart::End),
            Record::Log(l) => {
                let service = self.string(&l.service);
                self.out.logs.push(LightLog {
                    lines: Lines { first: l.src.line, count },
                    time_ns: l.time_ns,
                    severity: l.severity,
                    trace_id: l.trace_id,
                    span_id: l.span_id,
                    service,
                });
                return;
            }
        };
        let name = self.string(&s.name);
        let service = self.string(&s.service);
        self.out.spans.push(LightSpan {
            lines: Lines { first: s.src.line, count },
            part,
            trace_id: s.trace_id.unwrap_or(NO_TRACE_ID),
            span_id: s.span_id.unwrap_or(NO_SPAN_ID),
            parent: s.parent,
            name,
            service,
            kind: s.kind,
            status: s.status,
            start_ns: s.start_ns,
            end_ns: s.end_ns,
        });
    }

    /// The records and diagnostics of a [`FullOut`], each record of `count` lines.
    pub fn push_full(&mut self, full: &FullOut, count: u32) {
        for r in &full.records {
            self.push(r, count);
        }
        self.out.diags.extend(full.hits.iter().map(|h| ReadDiag { field: h.field, reason: h.reason.clone(), level: h.level, line: h.src.line }));
    }

    pub fn diag(&mut self, d: ReadDiag) {
        self.out.diags.push(d);
    }

    pub fn set_held_from(&mut self, line: Option<u64>) {
        self.out.held_from = line;
    }

    pub fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    pub fn finish(self) -> ReadOut {
        self.out
    }
}

/// Records read whole, for when their lines are read again (the span chosen
/// in the viewer, a log record's body): what a reader gives besides the
/// light records.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FullOut {
    pub records: Vec<Record>,
    pub hits: Vec<DiagHit>,
}
