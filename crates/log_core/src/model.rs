use crate::marker::TextMarker;
use crate::text::Text;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LogLevel {
    Verbose,
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
    Unknown,
}

impl LogLevel {
    fn as_str(&self) -> &'static str {
        match self {
            LogLevel::Verbose => "VERBOSE",
            LogLevel::Debug => "DEBUG",
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
            LogLevel::Fatal => "FATAL",
            LogLevel::Unknown => "UNKNOWN",
        }
    }

    /// The level a word stands for when the whole word is a level name or
    /// abbreviation (`E`, `err`, `WARNING`), else `Unknown`. Allocates
    /// nothing: the word is folded to ASCII lowercase on the stack (a level
    /// name is ASCII, so a word with other characters is none).
    pub fn from_token(token: &str) -> Self {
        let word = token.trim().as_bytes();
        let mut buf = [0u8; 8];
        let Some(low) = buf.get_mut(..word.len()) else { return LogLevel::Unknown };
        for (to, from) in low.iter_mut().zip(word) {
            *to = from.to_ascii_lowercase();
        }
        match &*low {
            b"f" | b"fatal" | b"crit" | b"critical" => LogLevel::Fatal,
            b"e" | b"err" | b"error" => LogLevel::Error,
            b"w" | b"wrn" | b"warn" | b"warning" => LogLevel::Warn,
            b"i" | b"inf" | b"info" => LogLevel::Info,
            b"d" | b"dbg" | b"debug" => LogLevel::Debug,
            b"v" | b"verb" | b"verbose" | b"trace" => LogLevel::Verbose,
            _ => LogLevel::Unknown,
        }
    }

    /// The level a longer level text holds (`[ERROR]`, `warning:`): the
    /// first level name found in it, case ignored. ASCII text is searched
    /// in place; other text is uppercased per Unicode first (`ı` is `I`).
    fn from_str(s: &str) -> Self {
        const NAMES: [(&[&str], LogLevel); 6] = [
            (&["FATAL", "CRIT"], LogLevel::Fatal),
            (&["ERROR", "ERR"], LogLevel::Error),
            (&["WARN", "WRN"], LogLevel::Warn),
            (&["INFO", "INF"], LogLevel::Info),
            (&["DEBUG", "DBG"], LogLevel::Debug),
            (&["VERB", "TRACE"], LogLevel::Verbose),
        ];
        let find = |has: &dyn Fn(&str) -> bool| {
            NAMES.iter().find(|(names, _)| names.iter().any(|n| has(n))).map_or(LogLevel::Unknown, |(_, l)| *l)
        };
        if s.is_ascii() {
            let b = s.as_bytes();
            find(&|name: &str| b.windows(name.len()).any(|w| w.eq_ignore_ascii_case(name.as_bytes())))
        } else {
            let upper = s.to_uppercase();
            find(&|name: &str| upper.contains(name))
        }
    }
}

/// The byte range in `raw_line` of each field read from the line, by field
/// name. A line has a handful of them, so a plain list takes far less memory
/// than a map: each is 12 bytes (an id of the interned name and two `u32`
/// offsets), the names are kept once for the run, and the list is shared when
/// an entry is copied into a view. No spans (the usual case for `extra`) is
/// no allocation at all.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "HashMap<String, Range<usize>>", into = "HashMap<String, Range<usize>>")]
pub(crate) struct Spans(Option<std::sync::Arc<[PackedSpan]>>);

#[derive(Clone, Copy, PartialEq, Eq)]
struct PackedSpan {
    name: u32,
    start: u32,
    end: u32,
}

impl PackedSpan {
    fn new(name: &str, range: &Range<usize>) -> Self {
        let off = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        Self { name: name_id(name), start: off(range.start), end: off(range.end) }
    }

    fn range(self) -> Range<usize> {
        self.start as usize..self.end as usize
    }
}

struct NameTable {
    ids: HashMap<&'static str, u32>,
    names: Vec<&'static str>,
}

fn name_table() -> &'static std::sync::Mutex<NameTable> {
    static TABLE: std::sync::OnceLock<std::sync::Mutex<NameTable>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| std::sync::Mutex::new(NameTable { ids: HashMap::new(), names: Vec::new() }))
}

thread_local! {
    /// This thread's copy of the names known so far, so reading a name or an
    /// id takes no lock.
    static KNOWN: std::cell::RefCell<NameTable> =
        std::cell::RefCell::new(NameTable { ids: HashMap::new(), names: Vec::new() });
}

fn remember(id: u32, name: &'static str) {
    KNOWN.with(|k| {
        let mut k = k.borrow_mut();
        k.ids.insert(name, id);
        if k.names.len() <= id as usize {
            k.names.resize(id as usize + 1, "");
        }
        k.names[id as usize] = name;
    });
}

/// The id of `name`, adding it to the table when `add` is set.
fn find_id(name: &str, add: bool) -> Option<u32> {
    if let Some(id) = KNOWN.with(|k| k.borrow().ids.get(name).copied()) {
        return Some(id);
    }
    let mut table = name_table().lock().unwrap_or_else(|e| e.into_inner());
    let id = match table.ids.get(name) {
        Some(&id) => id,
        None if add => {
            let leaked: &'static str = Box::leak(name.to_string().into_boxed_str());
            let id = table.names.len() as u32;
            table.names.push(leaked);
            table.ids.insert(leaked, id);
            id
        }
        None => return None,
    };
    let known: &'static str = table.names[id as usize];
    drop(table);
    remember(id, known);
    Some(id)
}

fn name_id(name: &str) -> u32 {
    find_id(name, true).expect("added")
}

/// The name behind an id made by `name_id`.
fn name_of(id: u32) -> &'static str {
    let cached = KNOWN.with(|k| k.borrow().names.get(id as usize).copied().filter(|n| !n.is_empty()));
    if let Some(name) = cached {
        return name;
    }
    let known = name_table().lock().unwrap_or_else(|e| e.into_inner()).names[id as usize];
    remember(id, known);
    known
}

/// The one copy of a field name, kept for the rest of the run: names come
/// from the fields of the logs read, so there are few of them.
pub(crate) fn intern(name: &str) -> &'static str {
    name_of(name_id(name))
}

/// Span names that are not fields of their own: the fixed cells, and the
/// JSON keys they were read from under another name.
const NOT_FIELDS: [&str; 6] = ["timestamp", "level", "module", "message", "time", "requestId"];

/// Whether `name` is a field a Field Column can show, not a fixed cell.
pub(crate) fn is_field_name(name: &str) -> bool {
    !NOT_FIELDS.contains(&name)
}

/// The name of a field read from lines: a JSON key, a field of a Log Format,
/// a Detected Field. Kept once for the whole run, so it is `Copy` and cheap
/// to compare; it orders by its text.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FieldKey(&'static str);

impl FieldKey {
    pub fn new(name: &str) -> Self {
        Self(intern(name))
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }
}

impl std::fmt::Debug for FieldKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

impl std::fmt::Display for FieldKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl Serialize for FieldKey {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for FieldKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Ok(FieldKey::new(&name))
    }
}

impl Spans {
    /// Spans by name, in the order of their names.
    pub(crate) fn from_map(map: &HashMap<String, Range<usize>>) -> Self {
        let mut pairs: Vec<(&str, &Range<usize>)> = map.iter().map(|(name, range)| (name.as_str(), range)).collect();
        pairs.sort_by(|a, b| a.0.cmp(b.0));
        Self::pack(pairs.iter().map(|(name, range)| PackedSpan::new(name, range)))
    }

    /// Spans from `(name, range)` pairs, kept in the given order.
    pub(crate) fn from_pairs(pairs: Vec<(&'static str, Range<usize>)>) -> Self {
        Self::pack(pairs.iter().map(|(name, range)| PackedSpan::new(name, range)))
    }

    fn pack(spans: impl ExactSizeIterator<Item = PackedSpan>) -> Self {
        if spans.len() == 0 { Self(None) } else { Self(Some(spans.collect())) }
    }

    fn packed(&self) -> &[PackedSpan] {
        self.0.as_deref().unwrap_or(&[])
    }

    /// The fields among the spans (not the fixed cells), by name.
    pub(crate) fn fields(&self) -> impl Iterator<Item = (FieldKey, Range<usize>)> + '_ {
        self.iter().filter(|(name, _)| is_field_name(name)).map(|(name, range)| (FieldKey(name), range))
    }

    pub(crate) fn get(&self, name: &str) -> Option<Range<usize>> {
        let id = find_id(name, false)?;
        self.packed().iter().find(|s| s.name == id).map(|s| s.range())
    }

    fn iter(&self) -> impl Iterator<Item = (&'static str, Range<usize>)> + '_ {
        self.packed().iter().map(|s| (name_of(s.name), s.range()))
    }
}

impl std::fmt::Debug for Spans {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl From<HashMap<String, Range<usize>>> for Spans {
    fn from(map: HashMap<String, Range<usize>>) -> Self {
        Self::from_map(&map)
    }
}

impl From<Spans> for HashMap<String, Range<usize>> {
    fn from(spans: Spans) -> Self {
        spans.iter().map(|(name, range)| (name.to_string(), range)).collect()
    }
}

fn default_true() -> bool {
    true
}

/// Which output of a Remote Command a line came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stream {
    Stdout,
    Stderr,
}

impl Stream {
    /// The Filter Value and Stream Column text.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Stream::Stdout => "stdout",
            Stream::Stderr => "stderr",
        }
    }
}

/// The texts of an entry that does not have them in its line.
#[derive(Debug, Clone, Default)]
pub(crate) struct OwnTexts {
    time_str: Text,
    tag: Text,
    level_text: Text,
    payload: Text,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    /// 1-based sequential line index in the log file
    pub(crate) index: usize,
    /// Unix timestamp in seconds (with subsecond precision)
    pub(crate) timestamp: f64,
    /// Whether `timestamp` was read from the line (a continuation line or a
    /// line without a time has only a pseudo timestamp).
    #[serde(default = "default_true")]
    pub(crate) has_time: bool,
    /// The output of a Remote Command the line came from (`None` for the
    /// lines of files). A line's own: a Continuation Line never inherits it.
    #[serde(default)]
    pub(crate) stream: Option<Stream>,
    /// Log severity level, as understood from the level text of the line
    pub level: LogLevel,
    /// Byte range in `raw_line` of each field read from the line.
    #[serde(default)]
    pub(crate) spans: Spans,
    /// Fields read from the line beyond those `spans` has (`key=value`
    /// Detected Fields). A field `spans` already has keeps its value there.
    /// Worked out again when the Detected Fields turned on change.
    #[serde(skip)]
    pub(crate) extra: Spans,
    /// Line number of the Parent Line when this is a Continuation Line.
    #[serde(default)]
    pub(crate) parent: Option<usize>,
    /// The line's time is its Arrival Time (the time the app read it, for a
    /// Live file with no times of its own): the time as the TIMESTAMP cell
    /// shows it, which is not in `raw_line`. `timestamp` holds it too.
    #[serde(skip)]
    pub(crate) arrival: Option<Text>,
    /// Raw unparsed line content: the one copy of the line's text. The time,
    /// level text, tag and payload are read from it by `spans`.
    pub raw_line: Text,
    /// Texts that are not stretches of `raw_line`: only entries made by hand
    /// (`LogEntry::new`, a setter) have them; a parsed entry reads its texts
    /// from `raw_line` and has none.
    #[serde(skip)]
    pub(crate) own: Option<std::sync::Arc<OwnTexts>>,
    /// Colors the user painted on stretches of this line's text.
    #[serde(default)]
    pub(crate) markers: Vec<TextMarker>,
    /// Request ID for distributed tracing investigation
    pub(crate) request_id: Option<String>,
    /// Trace ID
    pub(crate) trace_id: Option<String>,
    /// Generation of the file the line was read in; line numbers start again
    /// from 1 in each Generation.
    #[serde(default)]
    pub(crate) generation: u32,
    /// A Break drawn just above this row: the file was not continuous here.
    /// Not part of the line; it has no line number and is never copied.
    #[serde(skip)]
    pub(crate) break_before: Option<std::sync::Arc<crate::live::BreakMark>>,
    /// A Break drawn just below this row: the lines of a Remote Copy end here
    /// before the end of the file (the read was cancelled or hit a limit).
    #[serde(skip)]
    pub(crate) break_after: Option<std::sync::Arc<crate::live::BreakMark>>,
    /// `file_id` of the Source File when the entry belongs to a Log Space.
    #[serde(skip)]
    pub(crate) file_id: Option<std::sync::Arc<str>>,
    /// Display name of the Source File, shown in the Source Column. Only set
    /// on the rows of a Log Space's merged timeline.
    #[serde(skip)]
    pub(crate) source: Option<std::sync::Arc<str>>,
}

impl LogEntry {
    pub fn new(
        index: usize,
        timestamp: f64,
        time_str: String,
        tag: String,
        level: LogLevel,
        payload: String,
        raw_line: String,
    ) -> Self {
        Self {
            index,
            timestamp,
            has_time: timestamp.is_finite() && timestamp > 0.0,
            stream: None,
            level,
            spans: Spans::default(),
            extra: Spans::default(),
            parent: None,
            arrival: None,
            raw_line: raw_line.into(),
            own: Some(std::sync::Arc::new(OwnTexts {
                time_str: time_str.into(),
                tag: tag.into(),
                level_text: if level == LogLevel::Unknown { Text::default() } else { level.as_str().into() },
                payload: payload.into(),
            })),
            markers: Vec::new(),
            request_id: None,
            trace_id: None,
            generation: 0,
            break_before: None,
            break_after: None,
            file_id: None,
            source: None,
        }
    }
}

impl LogEntry {
    /// The text of the field `name` in the line, empty when it has none.
    fn text_of(&self, name: &str) -> &str {
        self.span_text(name).unwrap_or("")
    }

    /// The time as written in the line (empty when it has none); an Arrival
    /// Time as the cell shows it (`index::arrival::arrival_text`).
    pub fn time_str(&self) -> &str {
        if let Some(arrival) = &self.arrival {
            return arrival;
        }
        match &self.own {
            Some(own) => &own.time_str,
            None => self.text_of("timestamp"),
        }
    }

    /// The Tag / Service / Logger name as written in the line.
    pub fn tag(&self) -> &str {
        match &self.own {
            Some(own) => &own.tag,
            None => self.text_of("module"),
        }
    }

    /// The level exactly as written in the line (`err`, `E`, `ERROR`); empty
    /// when the line has none.
    pub fn level_text(&self) -> &str {
        match &self.own {
            Some(own) => &own.level_text,
            None => self.text_of("level"),
        }
    }

    /// The message of the line.
    pub fn payload(&self) -> &str {
        match &self.own {
            Some(own) => &own.payload,
            None => self.text_of("message"),
        }
    }

    /// This line's time is `us` (µs, on the clock of the lines' own times):
    /// the time the app read it. Its text is not changed.
    pub fn set_arrival(&mut self, us: i64) {
        self.timestamp = crate::index::meta::seconds(us);
        self.has_time = true;
        self.arrival = Some(crate::index::arrival::arrival_text(us).into());
    }

    /// Whether the time of this line is an Arrival Time, not one written in it.
    pub fn is_arrival(&self) -> bool {
        self.arrival.is_some()
    }

    /// Whether this line continues the line above it (a stack trace line).
    pub(crate) fn is_continuation(&self) -> bool {
        self.parent.is_some()
    }

    /// Where the field `name` is in the line: read with the line, or else
    /// as a Detected Field.
    pub(crate) fn span(&self, name: &str) -> Option<Range<usize>> {
        self.spans.get(name).or_else(|| self.extra.get(name))
    }

    /// The text of the field `name` exactly as stored in the line.
    pub(crate) fn span_text(&self, name: &str) -> Option<&str> {
        self.span(name).and_then(|r| self.raw_line.get(r.clone()))
    }

    /// Each field of the line (not the fixed cells) with its text: the ones
    /// read with the line by name, then the Detected Fields.
    pub fn fields(&self) -> impl Iterator<Item = (FieldKey, &str)> {
        let rules = self.extra.fields().filter(|(key, _)| self.spans.get(key.as_str()).is_none());
        self.spans.fields().chain(rules).filter_map(|(key, r)| Some((key, self.raw_line.get(r.clone())?)))
    }

    /// The entry of a parsed line. Every text it shows is read from the
    /// line itself through its spans; only the line's text is copied.
    pub(crate) fn from_event(event: crate::parser::event::LogEvent<'_>) -> Self {
        let level_span = event.span_text("level");
        let module_span = event.span_text("module");
        let level_text = level_span.or(event.level.as_deref()).unwrap_or("");
        let tag = module_span.or(event.module.as_deref()).unwrap_or("");
        let level = match LogLevel::from_token(level_text) {
            LogLevel::Unknown if !level_text.is_empty() => LogLevel::from_str(level_text),
            known => known,
        };
        // An event can have texts its spans do not give (a JSON level its
        // key could not be placed for): keep them. A parsed line rarely does.
        let own = (event.span_text("timestamp").unwrap_or("") != event.time_str
            || event.span_text("message").unwrap_or("") != event.message
            || module_span.unwrap_or("") != tag
            || level_span.unwrap_or("") != level_text)
            .then(|| {
                std::sync::Arc::new(OwnTexts {
                    time_str: event.time_str.into(),
                    tag: tag.into(),
                    level_text: level_text.into(),
                    payload: event.message.into(),
                })
            });
        Self {
            index: event.index,
            timestamp: event.timestamp,
            has_time: event.has_time,
            stream: None,
            level,
            spans: event.spans.into_spans(),
            extra: Spans::default(),
            parent: event.parent,
            arrival: None,
            raw_line: event.raw_line.into(),
            own,
            markers: Vec::new(),
            request_id: event.request_id.map(Cow::into_owned),
            trace_id: None,
            generation: 0,
            break_before: None,
            break_after: None,
            file_id: None,
            source: None,
        }
    }
}
