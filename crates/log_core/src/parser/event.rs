use std::collections::HashMap;
use std::ops::Range;

/// A typed value extracted from a structured log field.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LogValue {
    Str(String),
    Number(f64),
    Bool(bool),
    Null,
}

impl LogValue {
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            LogValue::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// The byte range in the line of each field read from it, by name, while an
/// event is being built: a short list over interned names, not a map of
/// owned strings.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SpanList(Vec<(&'static str, Range<usize>)>);

impl SpanList {
    pub(crate) fn from_map(map: &HashMap<String, Range<usize>>) -> Self {
        Self(map.iter().map(|(name, range)| (crate::model::intern(name), range.clone())).collect())
    }

    fn get(&self, name: &str) -> Option<&Range<usize>> {
        self.0.iter().find(|(n, _)| *n == name).map(|(_, r)| r)
    }

    /// Set the range of `name`, replacing the one it had.
    pub(crate) fn insert(&mut self, name: &str, range: Range<usize>) {
        match self.0.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = range,
            None => self.0.push((crate::model::intern(name), range)),
        }
    }

    pub(crate) fn remove(&mut self, name: &str) {
        self.0.retain(|(n, _)| *n != name);
    }

    fn clear(&mut self) {
        self.0.clear();
    }

    /// The spans of an entry, in the order of their names.
    pub(crate) fn to_spans(&self) -> crate::model::Spans {
        let mut pairs = self.0.clone();
        pairs.sort_by(|a, b| a.0.cmp(b.0));
        crate::model::Spans::from_pairs(pairs)
    }
}

/// A parsed log line. `fields` holds the values discovered in the line (JSON
/// keys, a Log Format's fields) — never hard-coded onto the event.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LogEvent {
    /// 1-based sequential line index in the log file
    pub(crate) index: usize,
    /// Unix timestamp in seconds (with subsecond precision)
    pub(crate) timestamp: f64,
    /// Formatted time string (e.g. 10:32:02.441)
    pub(crate) time_str: String,
    /// Dynamic structured fields keyed by field name
    fields: HashMap<String, LogValue>,
    /// Human-readable primary payload line
    pub(crate) message: String,
    /// Raw unparsed line content
    pub(crate) raw_line: String,
    /// Whether `timestamp` was read from the line. Lines without a time of
    /// their own get a pseudo timestamp from their line number.
    pub(crate) has_time: bool,
    /// Byte range in `raw_line` of each field read from the line
    /// (`timestamp`, `level`, `module`, `message` and JSON keys). The text a
    /// cell shows is always `raw_line[span]`.
    pub(crate) spans: SpanList,
    /// Line number of the Parent Line when this is a Continuation Line.
    pub(crate) parent: Option<usize>,
}

impl LogEvent {
    pub(crate) fn new(
        index: usize,
        timestamp: f64,
        time_str: String,
        message: String,
        raw_line: String,
    ) -> Self {
        Self {
            index,
            timestamp,
            time_str,
            fields: HashMap::new(),
            message,
            raw_line,
            has_time: timestamp.is_finite() && timestamp > 0.0,
            spans: SpanList::default(),
            parent: None,
        }
    }

    /// The text of the field `name` as stored in the line.
    pub(crate) fn span_text(&self, name: &str) -> Option<&str> {
        self.spans.get(name).and_then(|r| self.raw_line.get(r.clone()))
    }

    /// Mark the timestamp as a pseudo value, not read from the line.
    pub(crate) fn without_time(mut self) -> Self {
        self.has_time = false;
        self
    }

    /// Fill the field map with the level and module exactly as written in
    /// the line. A value the line does not have is left out.
    pub(crate) fn with_metadata(mut self, level: Option<&str>, tag: Option<&str>) -> Self {
        if let Some(level) = level {
            self.fields.insert("level".to_string(), LogValue::Str(level.to_string()));
        }
        if let Some(tag) = tag {
            self.fields.insert("module".to_string(), LogValue::Str(tag.to_string()));
        }
        if !self.time_str.is_empty() {
            self.fields
                .insert("time".to_string(), LogValue::Str(self.time_str.clone()));
        }
        self
    }

    /// Record the byte range of a field in `raw_line`.
    pub(crate) fn with_span(mut self, name: &str, range: Option<Range<usize>>) -> Self {
        if let Some(range) = range {
            self.spans.insert(name, range);
        }
        self
    }

    /// Turn this event into a Continuation Line of `parent`: only the message
    /// is its own, covering the whole line.
    pub(crate) fn into_continuation(mut self, parent: usize) -> Self {
        self.parent = Some(parent);
        self.time_str = String::new();
        self.fields.clear();
        self.message = self.raw_line.clone();
        self.spans.clear();
        self.spans.insert("message", 0..self.raw_line.len());
        self
    }

    /// Insert a structured field value, overwriting any existing entry.
    pub(crate) fn set_field(&mut self, name: &str, value: LogValue) {
        self.fields.insert(name.to_string(), value);
    }

    pub(crate) fn get_field(&self, name: &str) -> Option<&LogValue> {
        self.fields.get(name)
    }
}

/// Convert a `serde_json::Value` into a `LogValue`, recursing into simple
/// containers only; nested objects/arrays collapse to a JSON string.
pub(crate) fn json_to_log_value(value: &serde_json::Value) -> LogValue {
    match value {
        serde_json::Value::Null => LogValue::Null,
        serde_json::Value::Bool(b) => LogValue::Bool(*b),
        serde_json::Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                LogValue::Number(f)
            } else {
                LogValue::Str(n.to_string())
            }
        }
        serde_json::Value::String(s) => LogValue::Str(s.clone()),
        other => LogValue::Str(other.to_string()),
    }
}