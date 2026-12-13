use std::borrow::Cow;
use std::ops::Range;

/// The byte range in the line of each field read from it, by name, while an
/// event is being built: a short list over interned names, not a map of
/// owned strings.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SpanList(Vec<(&'static str, Range<usize>)>);

impl SpanList {
    pub(crate) fn get(&self, name: &str) -> Option<&Range<usize>> {
        self.0.iter().find(|(n, _)| *n == name).map(|(_, r)| r)
    }

    /// Set the range of `name`, replacing the one it had.
    pub(crate) fn insert(&mut self, name: &str, range: Range<usize>) {
        match self.0.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = range,
            None => self.0.push((crate::model::intern(name), range)),
        }
    }

    /// Add the range of a name not in the list yet.
    pub(crate) fn push(&mut self, name: &'static str, range: Range<usize>) {
        debug_assert!(self.get(name).is_none(), "{name} is in the list already");
        self.0.push((name, range));
    }

    pub(crate) fn remove(&mut self, name: &str) {
        self.0.retain(|(n, _)| *n != name);
    }

    fn clear(&mut self) {
        self.0.clear();
    }

    /// The spans of an entry, in the order of their names.
    pub(crate) fn into_spans(mut self) -> crate::model::Spans {
        self.0.sort_unstable_by(|a, b| a.0.cmp(b.0));
        crate::model::Spans::from_pairs(self.0)
    }
}

/// A parsed log line, borrowing its text: every text it has is a stretch of
/// `raw_line` (or empty), so building one copies no text.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LogEvent<'a> {
    /// 1-based sequential line index in the log file
    pub(crate) index: usize,
    /// Unix timestamp in seconds (with subsecond precision)
    pub(crate) timestamp: f64,
    /// The time as written in the line
    pub(crate) time_str: &'a str,
    /// Human-readable primary payload line
    pub(crate) message: &'a str,
    /// Raw unparsed line content
    pub(crate) raw_line: &'a str,
    /// Whether `timestamp` was read from the line. Lines without a time of
    /// their own get a pseudo timestamp from their line number.
    pub(crate) has_time: bool,
    /// Byte range in `raw_line` of each field read from the line
    /// (`timestamp`, `level`, `module`, `message` and JSON keys). The text a
    /// cell shows is always `raw_line[span]`.
    pub(crate) spans: SpanList,
    /// Line number of the Parent Line when this is a Continuation Line.
    pub(crate) parent: Option<usize>,
    /// The level and module as values, for a line that has them but no span
    /// for them (a JSON value its key could not be placed for).
    pub(crate) level: Option<Cow<'a, str>>,
    pub(crate) module: Option<Cow<'a, str>>,
    /// The `requestId` the line holds (a JSON key, a Log Format's field).
    pub(crate) request_id: Option<Cow<'a, str>>,
}

impl<'a> LogEvent<'a> {
    pub(crate) fn new(index: usize, timestamp: f64, time_str: &'a str, message: &'a str, raw_line: &'a str) -> Self {
        Self {
            index,
            timestamp,
            time_str,
            message,
            raw_line,
            has_time: timestamp.is_finite() && timestamp > 0.0,
            spans: SpanList::default(),
            parent: None,
            level: None,
            module: None,
            request_id: None,
        }
    }

    /// The text of the field `name` as stored in the line.
    pub(crate) fn span_text(&self, name: &str) -> Option<&'a str> {
        let line: &'a str = self.raw_line;
        self.spans.get(name).and_then(|r| line.get(r.clone()))
    }

    /// Mark the timestamp as a pseudo value, not read from the line.
    pub(crate) fn without_time(mut self) -> Self {
        self.has_time = false;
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
        self.time_str = "";
        self.level = None;
        self.module = None;
        self.request_id = None;
        self.message = self.raw_line;
        self.spans.clear();
        self.spans.insert("message", 0..self.raw_line.len());
        self
    }
}
