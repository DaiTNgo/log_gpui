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
