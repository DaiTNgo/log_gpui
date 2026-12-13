//! The built-in columns: those every line has, whatever its Log Format.
//! A column from a Log Format or a Detected Field stays a plain string key.
//! Saved files keep the key text (`level`, `request_id`), never this type.

use crate::model::LogEntry;

/// A built-in column, named in Filter, Highlight Rules and the Columns
/// section by its [`key`](ColumnKey::key).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ColumnKey {
    Timestamp,
    Level,
    Module,
    /// The Source File of a row in a Log Space (the Source Column).
    Source,
    /// The Log Name of a row's Source File in a Log Space (the Log Name
    /// Column): its name without a rotation suffix.
    LogName,
    /// Which output of a Remote Command the line came from.
    Stream,
    RequestId,
    TraceId,
    Message,
}

impl ColumnKey {
    /// The built-in column of the key text `key`, if it names one.
    pub fn parse(key: &str) -> Option<Self> {
        Some(match key {
            "timestamp" => ColumnKey::Timestamp,
            "level" => ColumnKey::Level,
            "module" => ColumnKey::Module,
            "source" => ColumnKey::Source,
            "log_name" => ColumnKey::LogName,
            "stream" => ColumnKey::Stream,
            "request_id" => ColumnKey::RequestId,
            "trace_id" => ColumnKey::TraceId,
            "message" => ColumnKey::Message,
            _ => return None,
        })
    }

    /// The key text, as saved and as Filter and Highlight Rules name it.
    pub const fn key(self) -> &'static str {
        match self {
            ColumnKey::Timestamp => "timestamp",
            ColumnKey::Level => "level",
            ColumnKey::Module => "module",
            ColumnKey::Source => "source",
            ColumnKey::LogName => "log_name",
            ColumnKey::Stream => "stream",
            ColumnKey::RequestId => "request_id",
            ColumnKey::TraceId => "trace_id",
            ColumnKey::Message => "message",
        }
    }

    /// The column's name in a sentence (`Request ID`).
    pub const fn label(self) -> &'static str {
        match self {
            ColumnKey::Timestamp => "Timestamp",
            ColumnKey::Level => "Level",
            ColumnKey::Module => "Module",
            ColumnKey::Source => "Source",
            ColumnKey::LogName => "Log Name",
            ColumnKey::Stream => "Stream",
            ColumnKey::RequestId => "Request ID",
            ColumnKey::TraceId => "Trace ID",
            ColumnKey::Message => "Message",
        }
    }

    /// The name its Column Header shows (`REQUEST ID`).
    pub const fn header(self) -> &'static str {
        match self {
            ColumnKey::Timestamp => "TIMESTAMP",
            ColumnKey::Level => "LEVEL",
            ColumnKey::Module => "MODULE",
            ColumnKey::Source => "SOURCE",
            ColumnKey::LogName => "LOG NAME",
            ColumnKey::Stream => "STREAM",
            ColumnKey::RequestId => "REQUEST ID",
            ColumnKey::TraceId => "TRACE ID",
            ColumnKey::Message => "MESSAGE",
        }
    }

    /// Whether a Continuation Line takes its Parent Line's value (all but
    /// its Stream, which is always the line's own).
    pub fn inherits(self) -> bool {
        self != ColumnKey::Stream
    }

    /// Whether the value is the row's Source File's rather than the line's.
    pub fn of_file(self) -> bool {
        matches!(self, ColumnKey::Source | ColumnKey::LogName)
    }

    /// The value of `entry` in the column, or `None` when it has none.
    pub fn value(self, entry: &LogEntry) -> Option<&str> {
        self.value_in(entry, entry.source.as_deref())
    }

    /// The value of `entry`, whose Source File is named `source`.
    pub(crate) fn value_in<'a>(self, entry: &'a LogEntry, source: Option<&'a str>) -> Option<&'a str> {
        // Called once per row by Filter and Highlight Rules: no allocation here.
        let v = match self {
            ColumnKey::Source | ColumnKey::LogName => return self.file_value(source),
            ColumnKey::Stream => entry.stream.map_or("", |s| s.as_str()),
            ColumnKey::Level => entry.level_text(),
            ColumnKey::Module => entry.tag(),
            ColumnKey::RequestId => entry.request_id.as_deref().unwrap_or(""),
            ColumnKey::TraceId => entry.trace_id.as_deref().unwrap_or(""),
            ColumnKey::Message => entry.payload(),
            ColumnKey::Timestamp => entry.span_text(self.key()).unwrap_or(""),
        };
        if v.is_empty() { None } else { Some(v) }
    }

    /// The value of a column [`of_file`](Self::of_file), for a row whose
    /// Source File is named `source`.
    pub(crate) fn file_value(self, source: Option<&str>) -> Option<&str> {
        let v = match self {
            ColumnKey::LogName => source.map(crate::rotation_name::log_name),
            _ => source,
        };
        v.filter(|s| !s.is_empty())
    }
}
