use crate::model::{LogEntry, LogLevel};
use crate::parser::event::{LogEvent, SpanList};
use crate::parser::time;
pub use crate::parser::time::read_timestamp;
use rayon::prelude::*;
use regex::Regex;
use std::borrow::Cow;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

pub(crate) use crate::extract::LineConfig;
use crate::log_format::CompiledFormat;

static RE_STANDARD: LazyLock<Regex> = LazyLock::new(|| {
    // Matches: 2026-09-05 12:34:56.789 [INFO] [auth] Message
    // Matches: [2026-09-05T12:34:56.789Z] [WARN] [api] Message
    // Matches: 2026-09-05 12:34:56 ERROR: Something went wrong
    // Matches: 2026-09-05 12:34:56,789 ERROR [main] c.a.Service - Message (logback, log4j)
    Regex::new(r#"^(?:\[?(\d{4}[-/]\d{2}[-/]\d{2}[T ]\d{2}:\d{2}:\d{2}(?:[.,]\d+)?(?:Z|[+-]\d{2}:?\d{2})?)\]?\s+)?(?:\[?([A-Za-z]{1,7})\]?:?\s+)?(?:\[([a-zA-Z0-9_\-.]+)\]:?\s+)?((?s:.*))$"#)
        .unwrap()
});

static RE_STANDARD_NO_LEVEL: LazyLock<Regex> = LazyLock::new(|| {
    // The same line when the word after the timestamp is not a level. Every
    // part is optional and the message takes line breaks too (`(?s:…)`), so
    // it matches any text: a line read at offsets its file no longer has
    // may hold one.
    Regex::new(r#"^(?:\[?(\d{4}[-/]\d{2}[-/]\d{2}[T ]\d{2}:\d{2}:\d{2}(?:[.,]\d+)?(?:Z|[+-]\d{2}:?\d{2})?)\]?\s+)?(?:\[([a-zA-Z0-9_\-.]+)\]:?\s+)?((?s:.*))$"#)
        .unwrap()
});

static RE_PYTHON: LazyLock<Regex> = LazyLock::new(|| {
    // Python logging's default: 2026-09-05 12:34:56,789 - payments.api - WARNING - Message
    Regex::new(r#"^(\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}(?:[.,]\d+)?) - (\S+) - ([A-Za-z]+) - (.*)$"#)
        .unwrap()
});

static RE_ACCESS: LazyLock<Regex> = LazyLock::new(|| {
    // nginx / Apache common and combined:
    // 10.0.0.1 - bob [20/Oct/2026:10:00:01 +0000] "GET /health HTTP/1.1" 200 12 "-" "curl/8"
    Regex::new(r#"^\S+ \S+ \S+ \[(\d{2}/[A-Za-z]{3}/\d{4}:\d{2}:\d{2}:\d{2}(?: [+-]\d{4})?)\] ""#).unwrap()
});

static RE_LOGCAT: LazyLock<Regex> = LazyLock::new(|| {
    // 09-05 12:34:56.789  1234  5678 E AndroidRuntime: Message
    // 2026-09-05 12:34:56.789 +0700  1234  5678 E AndroidRuntime: Message (`-v year -v zone`)
    // A short tag is padded with spaces before its colon; the tag is read without them.
    Regex::new(
        r#"^((?:\d{4}-)?\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+(?:\s+[+-]\d{4})?)\s+\d+\s+\d+\s+([VDIWEF])\s+([^:]*[^\s:])\s*:\s+(.*)$"#,
    )
    .unwrap()
});

static RE_SYSLOG: LazyLock<Regex> = LazyLock::new(|| {
    // Sep  5 12:34:56 hostname process[1234]: Message
    Regex::new(r#"^([A-Z][a-z]{2}\s+\d+\s+\d{2}:\d{2}:\d{2})\s+([a-zA-Z0-9_\-]+)\s+([a-zA-Z0-9_\-]+)(?:\[\d+\])?:\s+(.*)$"#)
        .unwrap()
});

/// Whether Auto-detect reads `trimmed` (a line without its surrounding
/// whitespace) as an access log line.
pub(crate) fn is_access_line(trimmed: &str) -> bool {
    RE_ACCESS.is_match(trimmed)
}

// ─── Which logcat layout a file is in ────────────────────────────────────────
//
// Auto-detect of a whole file (openspec `logcat-advanced`): one regex per
// layout, tried in the order of design decision 5 on the first lines of a
// file; a layout is the file's when most of them match. It answers with the id
// of the built-in Log Format that reads the layout (`log_format::LOGCAT_*`,
// log_nsh `formats.rs`). `parse_line` is not touched: its per-line chain, with
// `may_be_logcat` ruling lines out before `RE_LOGCAT` runs, stays as it was.

/// The date of a line of a logcat layout that has one: with or without the
/// year and the zone, ms, µs or ns; seconds since 1970; seconds since boot.
const DETECT_DATE: &str = r"(?:\d{4}-)?\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+(?:\s+[+-]\d{4})?|\d{9,10}\.\d+|\d{1,8}\.\d+";

/// Lines of the head of a file looked at, and of those the non-empty ones judged.
const DETECT_LINES: usize = 200;
const DETECT_JUDGED: usize = 64;

struct LogcatLayoutRe {
    id: &'static str,
    re: Regex,
    /// Lines that must match at least (a layout with no date is little to
    /// go by: `I/Tag: msg` could be anything).
    min: usize,
}

/// In the order of design decision 5: threadtime, time, studio, brief, thread,
/// process, tag. `-v long` is told apart on its own (`is_long_logcat`).
static LOGCAT_LAYOUTS: LazyLock<Vec<LogcatLayoutRe>> = LazyLock::new(|| {
    use crate::adb::advanced::{LogcatLayout, STUDIO_FORMAT_ID};
    let d = DETECT_DATE;
    let id = |l: LogcatLayout| l.format_id().expect("the layout has a format");
    let layout = |id: &'static str, pattern: String, min: usize| LogcatLayoutRe { id, re: Regex::new(&pattern).unwrap(), min };
    vec![
        // 12-17 08:36:07.701  1234  5678 I Tag: msg, a uid before the pid with `-v uid`
        layout(id(LogcatLayout::Threadtime), format!(r"^(?:{d})\s+(?:\w+\s+)?\d+\s+\d+\s+[VDIWEF]\s+\S"), 1),
        // 12-17 08:36:07.701 D/Tag     ( 1234): msg
        layout(id(LogcatLayout::Time), format!(r"^(?:{d})\s+[VDIWEF]/[^(]*\(\s*(?:\w+:\s*)?\d+\):"), 1),
        // 2026-12-17 08:36:07.701  1234-5678  Tag  com.example.app  I  msg (the package may be hidden)
        layout(STUDIO_FORMAT_ID, r"^\d{4}-\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+\s+\d+-\d+\s+\S+\s+(?:\S{2,}\s+)?[VDIWEF]\s".to_string(), 1),
        // D/Tag     ( 1234): msg
        layout(id(LogcatLayout::Brief), r"^[VDIWEF]/[^(]*\(\s*(?:\w+:\s*)?\d+\):".to_string(), 3),
        // D( 1234) msg  (Tag). Before thread: `D( 1000: 1234) msg  (Tag)` (with
        // `-v uid`) has the shape of a thread line, and only the tag at the end tells.
        layout(id(LogcatLayout::Process), r"^[VDIWEF]\(\s*(?:\w+:\s*)?\d+\)\s.*\s\([^()\s][^()]*\)$".to_string(), 3),
        // D( 1234: 5678) msg
        layout(id(LogcatLayout::Thread), r"^[VDIWEF]\(\s*(?:\w+:\s*)?\d+:\s*\d+\)\s".to_string(), 3),
        // D/Tag     : msg
        layout(id(LogcatLayout::Tag), r"^[VDIWEF]/[^:\s]+\s*:\s".to_string(), 3),
    ]
});

/// `[ 12-17 08:36:07.701  1234: 5678 D/Tag ]`, the header line of a `-v long` record.
static RE_LOGCAT_LONG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^\[\s+(?:{DETECT_DATE})\s+(?:\w+:\s*)?\d+:\s*\d+\s+[VDIWEF]/\S.*\]$")).unwrap());

/// Whether `lines` (trimmed) are `-v long` records: a header, its message
/// lines, a blank line, and so on. A line that is neither a header nor
/// blank nor under one is no `-v long`.
fn is_long_logcat(lines: &[&str]) -> bool {
    let (mut headers, mut inside) = (0usize, false);
    for line in lines {
        if RE_LOGCAT_LONG.is_match(line) {
            headers += 1;
            inside = true;
        } else if line.is_empty() {
            inside = false;
        } else if !inside {
            return false;
        }
    }
    headers > 0
}

/// The id of the built-in Log Format that reads the logcat layout the first
/// lines `lines` are in (`builtin-logcat`, `builtin-logcat-time`, …,
/// `builtin-logcat-studio`), or `None` when they are in none: a syslog, a
/// python log, a standard log, `-v raw` (messages only). The lines of
/// `--------- beginning of main` are passed over. A layout is chosen when
/// 70% of the first non-empty lines match it (and three at least, for a layout
/// with no date); `-v long` when every line of the first records is part of one.
pub fn detect_logcat_format<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<&'static str> {
    let lines: Vec<&str> = lines.into_iter().take(DETECT_LINES).map(str::trim).filter(|l| !l.starts_with("---------")).collect();
    if is_long_logcat(&lines) {
        return crate::adb::advanced::LogcatLayout::Long.format_id();
    }
    let judged: Vec<&str> = lines.iter().copied().filter(|l| !l.is_empty()).take(DETECT_JUDGED).collect();
    if judged.is_empty() {
        return None;
    }
    LOGCAT_LAYOUTS
        .iter()
        .find(|layout| {
            let matching = judged.iter().filter(|l| layout.re.is_match(l)).count();
            matching >= layout.min && matching * 10 >= judged.len() * 7
        })
        .map(|layout| layout.id)
}

/// [`detect_logcat_format`] on the first bytes of a file; `cut` is whether
/// they are only the start of it, so its last line may be cut and is left out.
pub fn detect_logcat_format_in(head: &[u8], cut: bool) -> Option<&'static str> {
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let text = String::from_utf8_lossy(head);
    let mut lines: Vec<&str> = text.lines().collect();
    if cut && !text.ends_with('\n') {
        lines.pop();
    }
    detect_logcat_format(lines)
}

#[derive(Debug, Clone)]
pub struct ParseResult {
    pub entries: Vec<LogEntry>,
    pub max_chars: crate::column::FieldMaxChars,
}

/// Parse a whole text file by Auto-detect: its entries, and how wide each
/// field gets.
pub fn parse_text_bytes(bytes: &[u8]) -> anyhow::Result<ParseResult> {
    let content = String::from_utf8_lossy(bytes);
    let entries = parse_entries(&content, None, usize::MAX, |_| true).expect("never stopped");
    let max_chars = crate::column::FieldMaxChars::scan_entries(&entries);
    Ok(ParseResult { entries, max_chars })
}

/// The entry of every stored line (empty ones included) of `content`, read
/// with the Log Format `format` (`None`: Auto-detect) by a `LineParser`, on
/// several cores: `content` is cut into blocks of about `block_bytes` at line
/// breaks, each parsed on its own, numbered from where it starts in the file.
/// A block cannot tell whether the lines at its top without a time continue
/// a line of the block before: those are read again as Continuation Lines
/// when it does. The entries are those one `LineParser` gives reading every
/// line in order. `progress` hears the bytes parsed after each block (on the
/// calling thread); `None` when it answers false (stop).
pub(crate) fn parse_entries(
    content: &str,
    format: Option<Arc<CompiledFormat>>,
    block_bytes: usize,
    mut progress: impl FnMut(usize) -> bool,
) -> Option<Vec<LogEntry>> {
    let mut reader = LineParser::new();
    reader.set_format(format);
    let bytes = content.as_bytes();
    // Blocks end right after a line break, so they hold whole lines.
    let mut blocks: Vec<std::ops::Range<usize>> = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let want = start.saturating_add(block_bytes.max(1)).min(bytes.len());
        let end = if want == bytes.len() {
            want
        } else {
            memchr::memchr(b'\n', &bytes[want..]).map_or(bytes.len(), |at| want + at + 1)
        };
        blocks.push(start..end);
        start = end;
    }
    // The number of each block's first line.
    let mut first_line = Vec::with_capacity(blocks.len());
    let mut lines = 0usize;
    for block in &blocks {
        first_line.push(lines);
        lines += content[block.clone()].lines().count();
    }
    let workers = rayon::current_num_threads();
    let mut entries: Vec<LogEntry> = Vec::with_capacity(lines);
    let mut parent: Option<usize> = None;
    let mut done = 0usize;
    for round in (0..blocks.len()).collect::<Vec<_>>().chunks(workers) {
        let parsed: Vec<Vec<LogEntry>> = round
            .par_iter()
            .map(|&b| {
                let (text, first) = (&content[blocks[b].clone()], first_line[b]);
                let mut parser = reader.clone();
                text.lines().enumerate().map(|(i, line)| parser.parse(first + i + 1, line)).collect()
            })
            .collect();
        for (&b, block) in round.iter().zip(parsed) {
            // The lines at the top without a time continue the last line with
            // one, when an earlier block has it.
            let top = block.iter().position(|e| e.has_time).unwrap_or(block.len());
            for (i, mut entry) in block.into_iter().enumerate() {
                if i < top {
                    if parent.is_some() {
                        let mut again = reader.clone();
                        again.set_parent(parent);
                        entry = again.parse(entry.index, &entry.raw_line);
                    }
                } else if entry.has_time {
                    parent = Some(entry.index);
                }
                entries.push(entry);
            }
            done = blocks[b].end;
        }
        if !progress(done) {
            return None;
        }
    }
    Some(entries)
}

/// Parses lines one at a time, in order: a line without a time of its own
/// is a Continuation Line of the nearest line above that has one (its Parent
/// Line). Lines before the first time have no Parent Line. Every way of
/// parsing text goes through it.
#[derive(Debug, Clone, Default)]
pub struct LineParser {
    parent: Option<usize>,
    /// Fields read beyond Auto-detect (Detected Fields).
    config: Arc<LineConfig>,
    /// The Log Format of the file, if it has one.
    format: Option<Arc<CompiledFormat>>,
}

impl LineParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Read lines with `config` from now on.
    pub(crate) fn set_config(&mut self, config: Arc<LineConfig>) {
        self.config = config;
    }

    /// Read lines with the Log Format `format` from now on (`None`:
    /// Auto-detect).
    pub(crate) fn set_format(&mut self, format: Option<Arc<CompiledFormat>>) {
        self.format = format;
    }

    pub(crate) fn set_parent(&mut self, parent: Option<usize>) {
        self.parent = parent;
    }

    /// The entry for line number `index`.
    pub(crate) fn parse(&mut self, index: usize, line: &str) -> LogEntry {
        let mut event = parse_line(index, line, self.format.as_deref());
        if event.has_time {
            self.parent = Some(index);
        } else if let Some(p) = self.parent {
            event = event.into_continuation(p);
        }
        let mut entry = LogEntry::from_event(event);
        entry.extra = self.config.extra_spans(&entry);
        entry
    }
}

/// Byte range of a regex group, shifted by the leading whitespace that was
/// trimmed off the line before matching.
fn group_range(caps: &regex::Captures, i: usize, lead: usize) -> Option<Range<usize>> {
    caps.get(i).map(|m| m.start() + lead..m.end() + lead)
}

/// A line read with a Log Format, or `None` when the format does not match
/// it. Its `timestamp` field is read like the time Auto-detect finds, so the
/// line sorts, filters by time and starts Continuation Lines the same way.
/// The fields are placed by the format's capture groups, found once when it
/// was compiled; no map is built per line.
fn parse_with_format<'a>(index: usize, raw_line: &'a str, format: &CompiledFormat) -> Option<LogEvent<'a>> {
    let mut spans = SpanList::default();
    format.read_each(raw_line, |name, r| {
        if r.start < r.end {
            spans.push(name, r);
        }
    })?;
    let text = |name: &str| spans.get(name).map(|r| &raw_line[r.clone()]);
    let time_str = text("timestamp").unwrap_or_default();
    let parsed = text("timestamp").and_then(read_timestamp);
    let message = text("message").unwrap_or(raw_line);
    let request_id = text("requestId").map(Cow::Borrowed);
    let mut event = LogEvent::new(index, parsed.unwrap_or_else(|| infer_incrementing_timestamp(index)), time_str, message, raw_line);
    event.request_id = request_id;
    if spans.get("message").is_none() {
        spans.push(crate::model::intern("message"), 0..raw_line.len());
    }
    event.spans = spans;
    Some(if parsed.is_some() { event } else { event.without_time() })
}

/// Read one line: with its Log Format when the format matches it, else by
/// Auto-detect.
pub(crate) fn parse_line_with<'a>(index: usize, raw_line: &'a str, format: Option<&CompiledFormat>) -> LogEvent<'a> {
    parse_line(index, raw_line, format)
}

/// Whether `b`, from its start, may be what `prefix` asks: each byte of
/// `prefix` is `d` for an ASCII digit or else itself. A character that is
/// not ASCII may be a Unicode digit or space to a regex (and shifts the
/// bytes after it): from it on, nothing is ruled out.
fn may_start_with(b: &[u8], prefix: &[u8]) -> bool {
    for (i, &p) in prefix.iter().enumerate() {
        match b.get(i) {
            Some(c) if !c.is_ascii() => return true,
            Some(&c) if (p == b'd' && c.is_ascii_digit()) || c == p => {}
            _ => return false,
        }
    }
    true
}

/// Cheap byte checks that tell a line cannot match a layout's regex, so the
/// regex is not run: they only rule out, never in.
fn may_be_python(b: &[u8]) -> bool {
    // `\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}(?:[.,]\d+)? - `
    may_start_with(b, b"dddd-dd-dd dd:dd:dd") && memchr::memmem::find(b, b" - ").is_some()
}

fn may_be_access(b: &[u8]) -> bool {
    // `^\S+ \S+ \S+ \[…\] "`
    memchr::memmem::find(b, b"] \"").is_some() && memchr::memchr(b'[', b).is_some()
}

fn may_be_logcat(b: &[u8]) -> bool {
    // `^\d{2}-\d{2}\s+`, or `^\d{4}-\d{2}-\d{2}\s+` with the year
    may_start_with(b, b"dd-dd") || may_start_with(b, b"dddd-dd-dd")
}

fn may_be_syslog(b: &[u8]) -> bool {
    // `^[A-Z][a-z]{2}\s+`: the classes are ASCII only.
    b.len() > 3 && b[0].is_ascii_uppercase() && b[1].is_ascii_lowercase() && b[2].is_ascii_lowercase()
}

/// Detect the format of a single line and produce a structured `LogEvent`.
/// What a cell shows is always a span of `raw_line`; nothing is made up.
fn parse_line<'a>(index: usize, raw_line: &'a str, format: Option<&CompiledFormat>) -> LogEvent<'a> {
    if let Some(event) = format.and_then(|f| parse_with_format(index, raw_line, f)) {
        return event;
    }
    let line_trimmed = raw_line.trim();
    let lead = raw_line.len() - raw_line.trim_start().len();
    let whole = 0..raw_line.len();
    let b = line_trimmed.as_bytes();

    if line_trimmed.is_empty() {
        return LogEvent::new(index, infer_incrementing_timestamp(index), "", "", raw_line)
            .without_time()
            .with_span("message", Some(whole));
    }

    // Try parsing JSON log line first
    if line_trimmed.starts_with('{') && line_trimmed.ends_with('}') {
        if let Some(event) = parse_json_log_event(index, line_trimmed, raw_line) {
            return event;
        }
    }

    // Try Python logging's default format. Its level sits after the logger,
    // so it is a level only when the word is one.
    if let Some(caps) = may_be_python(b)
        .then(|| RE_PYTHON.captures(line_trimmed))
        .flatten()
        .filter(|caps| LogLevel::from_token(&caps[3]) != LogLevel::Unknown)
    {
        if let Some(timestamp) = read_timestamp(&caps[1]) {
            let time = caps.get(1).map_or("", |m| m.as_str());
            let message = caps.get(4).map_or("", |m| m.as_str());
            return LogEvent::new(index, timestamp, time, message, raw_line)
                .with_span("timestamp", group_range(&caps, 1, lead))
                .with_span("level", group_range(&caps, 3, lead))
                .with_span("module", group_range(&caps, 2, lead))
                .with_span("message", group_range(&caps, 4, lead));
        }
    }

    // Try an access log line: its time is in brackets after the client; the
    // whole line stays the message, as written.
    if let Some(caps) = may_be_access(b).then(|| RE_ACCESS.captures(line_trimmed)).flatten() {
        if let Some(timestamp) = read_timestamp(&caps[1]) {
            let time = caps.get(1).map_or("", |m| m.as_str());
            return LogEvent::new(index, timestamp, time, raw_line, raw_line)
                .with_span("timestamp", group_range(&caps, 1, lead))
                .with_span("message", Some(whole));
        }
    }

    // Try Logcat format
    if let Some(caps) = may_be_logcat(b).then(|| RE_LOGCAT.captures(line_trimmed)).flatten() {
        let time_str = caps.get(1).map_or("", |m| m.as_str());
        let payload = caps.get(4).map_or("", |m| m.as_str());
        // Without a year (`09-05 …`) it is read in a fixed one so files
        // compare; with one (`-v year`), as written, its zone dropped.
        let parsed = if time_str.as_bytes().get(4) == Some(&b'-') {
            read_timestamp(time_str)
        } else {
            time::read_logcat(time_str)
        };
        let timestamp = parsed.unwrap_or_else(|| infer_incrementing_timestamp(index));
        let event = LogEvent::new(index, timestamp, time_str, payload, raw_line)
            .with_span("timestamp", group_range(&caps, 1, lead))
            .with_span("level", group_range(&caps, 2, lead))
            .with_span("module", group_range(&caps, 3, lead))
            .with_span("message", group_range(&caps, 4, lead));
        return if parsed.is_some() { event } else { event.without_time() };
    }

    // Try Syslog format
    if let Some(caps) = may_be_syslog(b).then(|| RE_SYSLOG.captures(line_trimmed)).flatten() {
        let time_str = caps.get(1).map_or("", |m| m.as_str());
        let payload = caps.get(4).map_or("", |m| m.as_str());
        let parsed = time::read_syslog(time_str);
        let timestamp = parsed.unwrap_or_else(|| infer_incrementing_timestamp(index));
        let event = LogEvent::new(index, timestamp, time_str, payload, raw_line)
            .with_span("timestamp", group_range(&caps, 1, lead))
            .with_span("module", group_range(&caps, 3, lead))
            .with_span("message", group_range(&caps, 4, lead));
        return if parsed.is_some() { event } else { event.without_time() };
    }

    // Standard timestamped / tagged format. The level is only a level when
    // the word is one; otherwise the word belongs to the message.
    let with_level = RE_STANDARD.captures(line_trimmed).filter(|caps| {
        // A lone letter (`E`) is only a level after a timestamp: "I think"
        // at the start of a line is a sentence.
        caps.get(2).is_none_or(|m| {
            LogLevel::from_token(m.as_str()) != LogLevel::Unknown
                && (m.as_str().len() > 1 || caps.get(1).is_some())
        })
    });
    let (caps, level_group, tag_group, msg_group) = match with_level {
        Some(caps) => (caps, Some(2), 3, 4),
        None => (
            RE_STANDARD_NO_LEVEL
                .captures(line_trimmed)
                .expect("RE_STANDARD_NO_LEVEL matches every line"),
            None,
            2,
            3,
        ),
    };
    let ts_group = 1;

    let mut timestamp = infer_incrementing_timestamp(index);
    let mut has_time = false;
    let mut time_str = "";
    if let Some(ts_match) = caps.get(ts_group) {
        time_str = ts_match.as_str();
        if let Some(t) = read_timestamp(time_str) {
            timestamp = t;
            has_time = true;
        }
    }

    let level_range = level_group.and_then(|g| group_range(&caps, g, lead));
    let tag_range = group_range(&caps, tag_group, lead);
    let mut msg_range = group_range(&caps, msg_group, lead).filter(|r| !r.is_empty());
    // A line with nothing recognised in it is all message, as written.
    if caps.get(ts_group).is_none() && level_range.is_none() && tag_range.is_none() {
        msg_range = Some(0..raw_line.len());
    }
    let msg_range = msg_range.unwrap_or(0..raw_line.len());
    let payload = &raw_line[msg_range.clone()];

    let event = LogEvent::new(index, timestamp, time_str, payload, raw_line)
        .with_span("timestamp", group_range(&caps, ts_group, lead))
        .with_span("level", level_range)
        .with_span("module", tag_range)
        .with_span("message", Some(msg_range));
    if has_time { event } else { event.without_time() }
}

/// A time written as a number since 1970 (zap, pino, bunyan): seconds,
/// milliseconds, microseconds or nanoseconds, told apart by size.
fn epoch_seconds(n: f64) -> Option<f64> {
    let seconds = match n {
        n if !n.is_finite() || n <= 0.0 => return None,
        n if n >= 1e17 => n / 1e9,
        n if n >= 1e14 => n / 1e6,
        n if n >= 1e11 => n / 1e3,
        n => n,
    };
    // A small number is a duration or a count, not a time (before 1973).
    (seconds >= 1e8).then_some(seconds)
}

/// Deterministic pseudo-timestamp for formats without a parseable timestamp.
fn infer_incrementing_timestamp(index: usize) -> f64 {
    index as f64 * 0.001
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// Index just after the closing quote of the string starting at `i`.
fn string_end(b: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return j + 1,
            _ => j += 1,
        }
    }
    b.len()
}

/// Index just after the object or array starting at `i`.
fn container_end(b: &[u8], i: usize) -> usize {
    let mut depth = 0usize;
    let mut j = i;
    while j < b.len() {
        match b[j] {
            b'"' => {
                j = string_end(b, j);
                continue;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return j + 1;
                }
            }
            _ => {}
        }
        j += 1;
    }
    b.len()
}

/// The text of a JSON string `quoted` (quotes included): borrowed when it
/// has no escape.
fn json_str(quoted: &str) -> Option<Cow<'_, str>> {
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
    if !inner.contains('\\') {
        return Some(Cow::Borrowed(inner));
    }
    serde_json::from_str::<String>(quoted).ok().map(Cow::Owned)
}

/// Byte range of each top-level value of a JSON object line, by key. A
/// string value is the text between its quotes, escapes kept as written;
/// every other value is its whole token. A later key of the same name
/// replaces an earlier one.
fn json_value_spans(line: &str) -> SpanList {
    let b = line.as_bytes();
    let mut spans = SpanList::default();
    let mut i = skip_ws(b, 0);
    if b.get(i) != Some(&b'{') {
        return spans;
    }
    i += 1;
    loop {
        i = skip_ws(b, i);
        match b.get(i) {
            Some(b',') => {
                i += 1;
                continue;
            }
            Some(b'"') => {}
            _ => return spans,
        }
        let key_end = string_end(b, i);
        let Some(key) = line.get(i..key_end).and_then(json_str) else {
            return spans;
        };
        i = skip_ws(b, key_end);
        if b.get(i) != Some(&b':') {
            return spans;
        }
        i = skip_ws(b, i + 1);
        let Some(&first) = b.get(i) else { return spans };
        let (range, end) = match first {
            b'"' => {
                let end = string_end(b, i);
                (i + 1..end.saturating_sub(1).max(i + 1), end)
            }
            b'{' | b'[' => {
                let end = container_end(b, i);
                (i..end, end)
            }
            _ => {
                let mut end = i;
                while end < b.len() && !matches!(b[end], b',' | b'}') && !b[end].is_ascii_whitespace() {
                    end += 1;
                }
                (i..end, end)
            }
        };
        spans.insert(&key, range);
        i = end;
    }
}

fn parse_json_log_event<'a>(index: usize, json_text: &'a str, raw_line: &'a str) -> Option<LogEvent<'a>> {
    let object = json::read_object(json_text)?;
    let key_spans = json_value_spans(raw_line);
    let text_of = |key: &str| key_spans.get(key).map(|r| &raw_line[r.clone()]);
    let str_of = |key: &str| match object.get(key) {
        Some(json::Value::Str(s)) => Some(s),
        _ => None,
    };

    let mut timestamp = infer_incrementing_timestamp(index);
    let mut has_time = false;
    let mut time_str = "";
    let mut time_key: Option<&str> = None;
    for key in ["timestamp", "time", "@timestamp", "datetime", "date", "ts"] {
        let read = match object.get(key) {
            Some(json::Value::Str(val)) => read_timestamp(val),
            Some(json::Value::Number(n)) => epoch_seconds(*n),
            _ => continue,
        };
        time_str = text_of(key).unwrap_or_default();
        time_key = Some(key);
        if let Some(t) = read {
            timestamp = t;
            has_time = true;
        }
        break;
    }

    let first_str = |keys: &[&'static str]| keys.iter().copied().find(|k| str_of(k).is_some());
    let level_key = first_str(&["level", "severity", "loglevel", "log_level"]);
    let tag_key = first_str(&["service", "tag", "logger", "module", "component", "caller"]);
    let msg_key = first_str(&["message", "msg", "log", "payload", "text"]);
    let payload = msg_key.and_then(text_of).unwrap_or(raw_line);

    let mut event = LogEvent::new(index, timestamp, time_str, payload, raw_line);
    if !has_time {
        event = event.without_time();
    }
    // The level and module as values: what the entry shows when their key
    // has no span.
    event.level = str_of("level").cloned();
    event.module = str_of("module").cloned();
    event.request_id = str_of("requestId").cloned();

    // Canonical fields, in the text the line has for them.
    let canonical = [("timestamp", time_key), ("level", level_key), ("module", tag_key), ("message", msg_key)]
        .map(|(name, key)| (name, key.and_then(|k| key_spans.get(k)).cloned()));

    // Every raw JSON key is a span. A `null` value is no value: its key has
    // no span.
    event.spans = key_spans;
    for key in object.null_keys() {
        event.spans.remove(key);
    }
    for (name, range) in canonical {
        if let Some(range) = range {
            event.spans.insert(name, range);
        }
    }
    if msg_key.is_none() {
        event.spans.insert("message", 0..raw_line.len());
    }
    Some(event)
}

/// Reading a JSON object line as `serde_json::Value` would (the same lines
/// are valid, the same values read), keeping only what the parser looks at:
/// each top-level key with a string (borrowed unless it has escapes), a
/// number, `null`, or another value.
mod json {
    use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
    use std::borrow::Cow;
    use std::fmt;

    #[derive(Debug)]
    pub(super) enum Value<'a> {
        Str(Cow<'a, str>),
        /// A number, as `serde_json::Number::as_f64` reads it.
        Number(f64),
        Null,
        /// `true`, `false`, an object or an array.
        Other,
    }

    pub(super) struct Object<'a>(Vec<(Cow<'a, str>, Value<'a>)>);

    impl<'a> Object<'a> {
        /// The value of `key`: the last one, as a map keeps.
        pub(super) fn get(&self, key: &str) -> Option<&Value<'a>> {
            self.0.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
        }

        /// Each key whose value (the last of its name) is `null`. Only the
        /// `null` entries look for a later key of their name.
        pub(super) fn null_keys(&self) -> impl Iterator<Item = &str> {
            self.0
                .iter()
                .enumerate()
                .filter(|(_, (_, v))| matches!(v, Value::Null))
                .filter(|(i, (k, _))| !self.0[i + 1..].iter().any(|(later, _)| later == k))
                .map(|(_, (k, _))| k.as_ref())
        }
    }

    /// `text` read as a JSON object; `None` when it is not valid JSON or not
    /// an object.
    pub(super) fn read_object(text: &str) -> Option<Object<'_>> {
        serde_json::from_str::<Top>(text).ok()?.0
    }

    struct Top<'a>(Option<Object<'a>>);

    /// Any value, checked as `serde_json::Value` would read it, kept as
    /// nothing.
    struct Checked;

    struct Key<'a>(Cow<'a, str>);

    impl<'de> Deserialize<'de> for Top<'de> {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct V;
            impl<'de> Visitor<'de> for V {
                type Value = Top<'de>;
                fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    f.write_str("a JSON value")
                }
                fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Top<'de>, A::Error> {
                    let mut entries = Vec::with_capacity(map.size_hint().unwrap_or(8));
                    while let Some(Key(key)) = map.next_key::<Key>()? {
                        entries.push((key, map.next_value::<Value>()?));
                    }
                    Ok(Top(Some(Object(entries))))
                }
                fn visit_bool<E>(self, _: bool) -> Result<Top<'de>, E> {
                    Ok(Top(None))
                }
                fn visit_i64<E>(self, _: i64) -> Result<Top<'de>, E> {
                    Ok(Top(None))
                }
                fn visit_u64<E>(self, _: u64) -> Result<Top<'de>, E> {
                    Ok(Top(None))
                }
                fn visit_f64<E>(self, _: f64) -> Result<Top<'de>, E> {
                    Ok(Top(None))
                }
                fn visit_str<E>(self, _: &str) -> Result<Top<'de>, E> {
                    Ok(Top(None))
                }
                fn visit_unit<E>(self) -> Result<Top<'de>, E> {
                    Ok(Top(None))
                }
                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Top<'de>, A::Error> {
                    while seq.next_element::<Checked>()?.is_some() {}
                    Ok(Top(None))
                }
            }
            d.deserialize_any(V)
        }
    }

    impl<'de> Deserialize<'de> for Key<'de> {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct V;
            impl<'de> Visitor<'de> for V {
                type Value = Key<'de>;
                fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    f.write_str("a key")
                }
                fn visit_borrowed_str<E>(self, s: &'de str) -> Result<Key<'de>, E> {
                    Ok(Key(Cow::Borrowed(s)))
                }
                fn visit_str<E>(self, s: &str) -> Result<Key<'de>, E> {
                    Ok(Key(Cow::Owned(s.to_string())))
                }
                fn visit_string<E>(self, s: String) -> Result<Key<'de>, E> {
                    Ok(Key(Cow::Owned(s)))
                }
            }
            d.deserialize_str(V)
        }
    }

    impl<'de> Deserialize<'de> for Value<'de> {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct V;
            impl<'de> Visitor<'de> for V {
                type Value = Value<'de>;
                fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    f.write_str("a JSON value")
                }
                fn visit_bool<E>(self, _: bool) -> Result<Value<'de>, E> {
                    Ok(Value::Other)
                }
                fn visit_i64<E>(self, n: i64) -> Result<Value<'de>, E> {
                    Ok(Value::Number(n as f64))
                }
                fn visit_u64<E>(self, n: u64) -> Result<Value<'de>, E> {
                    Ok(Value::Number(n as f64))
                }
                fn visit_f64<E>(self, n: f64) -> Result<Value<'de>, E> {
                    // `serde_json::Value` keeps no number that is not finite.
                    Ok(if n.is_finite() { Value::Number(n) } else { Value::Null })
                }
                fn visit_borrowed_str<E>(self, s: &'de str) -> Result<Value<'de>, E> {
                    Ok(Value::Str(Cow::Borrowed(s)))
                }
                fn visit_str<E>(self, s: &str) -> Result<Value<'de>, E> {
                    Ok(Value::Str(Cow::Owned(s.to_string())))
                }
                fn visit_string<E>(self, s: String) -> Result<Value<'de>, E> {
                    Ok(Value::Str(Cow::Owned(s)))
                }
                fn visit_unit<E>(self) -> Result<Value<'de>, E> {
                    Ok(Value::Null)
                }
                fn visit_none<E>(self) -> Result<Value<'de>, E> {
                    Ok(Value::Null)
                }
                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value<'de>, A::Error> {
                    while seq.next_element::<Checked>()?.is_some() {}
                    Ok(Value::Other)
                }
                fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value<'de>, A::Error> {
                    // A nested object's keys are checked, not kept.
                    while map.next_entry::<IgnoredKey, Checked>()?.is_some() {}
                    Ok(Value::Other)
                }
            }
            d.deserialize_any(V)
        }
    }

    impl<'de> Deserialize<'de> for Checked {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct V;
            impl<'de> Visitor<'de> for V {
                type Value = Checked;
                fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    f.write_str("a JSON value")
                }
                fn visit_bool<E>(self, _: bool) -> Result<Checked, E> {
                    Ok(Checked)
                }
                fn visit_i64<E>(self, _: i64) -> Result<Checked, E> {
                    Ok(Checked)
                }
                fn visit_u64<E>(self, _: u64) -> Result<Checked, E> {
                    Ok(Checked)
                }
                fn visit_f64<E>(self, _: f64) -> Result<Checked, E> {
                    Ok(Checked)
                }
                fn visit_str<E>(self, _: &str) -> Result<Checked, E> {
                    Ok(Checked)
                }
                fn visit_unit<E>(self) -> Result<Checked, E> {
                    Ok(Checked)
                }
                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Checked, A::Error> {
                    while seq.next_element::<Checked>()?.is_some() {}
                    Ok(Checked)
                }
                fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Checked, A::Error> {
                    while map.next_entry::<IgnoredKey, Checked>()?.is_some() {}
                    Ok(Checked)
                }
            }
            d.deserialize_any(V)
        }
    }

    /// A key read and dropped (checked as a string, as `Value` reads one).
    struct IgnoredKey;

    impl<'de> Deserialize<'de> for IgnoredKey {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct V;
            impl<'de> Visitor<'de> for V {
                type Value = IgnoredKey;
                fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    f.write_str("a key")
                }
                fn visit_str<E: de::Error>(self, _: &str) -> Result<IgnoredKey, E> {
                    Ok(IgnoredKey)
                }
            }
            d.deserialize_str(V)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parsing in blocks gives the entries one `LineParser` gives reading
    /// every line in order, Continuation Lines across block edges included.
    #[test]
    fn blocks_parse_like_one_line_parser() {
        let content = "stray line before any time\n\
            2026-09-05 00:00:00.000 [INFO] [api] start\n\
            \x20   at com.example.Foo.bar(Foo.java:42)\n\
            \n\
            \x20   at com.example.Foo.baz(Foo.java:43)\n\
            {\"ts\":\"2026-09-05T10:00:09Z\",\"level\":\"warn\",\"user\":\"u2\"}\n\
            continued\n\
            Sep  5 12:34:56 host app[12]: syslog line\n\
            more\n";
        let mut parser = LineParser::new();
        let expected: Vec<LogEntry> =
            content.lines().enumerate().map(|(i, line)| parser.parse(i + 1, line)).collect();
        let key = |e: &LogEntry| (e.index, e.parent, e.has_time, e.timestamp, e.level, e.raw_line.to_string());
        let want: Vec<_> = expected.iter().map(key).collect();
        for block_bytes in [1, 7, 40, 64, 100, usize::MAX] {
            let got = parse_entries(content, None, block_bytes, |_| true).unwrap();
            assert_eq!(got.iter().map(key).collect::<Vec<_>>(), want, "block_bytes {block_bytes}");
        }
        let whole = parse_text_bytes(content.as_bytes()).unwrap().entries;
        assert_eq!(whole.iter().map(key).collect::<Vec<_>>(), want);
        assert!(want.iter().any(|w| w.1.is_some()), "has Continuation Lines");
    }

    /// The byte checks before each layout's regex never rule out a line the
    /// regex matches, Unicode digits and spaces included.
    #[test]
    fn prefix_checks_only_rule_out_lines_the_regex_does_not_match() {
        let lines = [
            "2026-09-05 12:34:56,789 - payments.api - WARNING - Message",
            "２０２６-09-05 12:34:56 - x - INFO - fullwidth",
            "2026-09-05 12:34:56.789 [INFO] [auth] Message",
            "10.0.0.1 - bob [20/Oct/2026:10:00:01 +0000] \"GET / HTTP/1.1\" 200 1",
            "09-05 12:34:56.789  1234  5678 E AndroidRuntime: Message",
            "2026-09-05 12:34:56.789 +0700  1234  5678 W HWUI    : year and zone",
            "٠٩-٠٥ 12:34:56.789  1234  5678 E Arabic: digits",
            "Sep  5 12:34:56 hostname process[1234]: Message",
            "Sep\u{a0}5 12:34:56 host proc: nbsp",
            "I think so",
            "",
        ];
        for line in lines {
            let b = line.as_bytes();
            assert!(may_be_python(b) || !RE_PYTHON.is_match(line), "{line:?} python");
            assert!(may_be_access(b) || !RE_ACCESS.is_match(line), "{line:?} access");
            assert!(may_be_logcat(b) || !RE_LOGCAT.is_match(line), "{line:?} logcat");
            assert!(may_be_syslog(b) || !RE_SYSLOG.is_match(line), "{line:?} syslog");
        }
        let standard = b"2026-09-05 12:34:56.789 [INFO] [auth] Message";
        assert!(!may_be_access(standard) && !may_be_syslog(standard));
        // An ISO date may start a `-v year` logcat line: the regex rules it out.
        assert!(!RE_LOGCAT.is_match(std::str::from_utf8(standard).unwrap()));
    }

    /// Auto-detect reads `logcat -v year -v zone` lines: the time with its
    /// year, the tag without the spaces logcat pads it with.
    #[test]
    fn auto_detect_reads_logcat_with_year_and_zone() {
        let line = "2026-12-17 08:36:07.717 +0700  1231  1273 W HWUI    : Image decoding logging dropped!";
        let e = parse_line_with(0, line, None);
        assert!(e.has_time);
        assert_eq!(e.span_text("timestamp"), Some("2026-12-17 08:36:07.717 +0700"));
        assert_eq!(e.span_text("level"), Some("W"));
        assert_eq!(e.span_text("module"), Some("HWUI"));
        assert_eq!(e.span_text("message"), Some("Image decoding logging dropped!"));
        assert_eq!(e.timestamp, read_timestamp("2026-12-17 08:36:07.717").unwrap());
        // The old form keeps its fixed year.
        let old = parse_line_with(1, "09-05 12:34:56.789  1234  5678 E AndroidRuntime: boom", None);
        assert_eq!(old.span_text("module"), Some("AndroidRuntime"));
        assert!(old.has_time);
        for l in include_str!("testdata/logcat_year_zone.txt").lines().filter(|l| !l.starts_with("---")) {
            let e = parse_line_with(0, l, None);
            assert!(e.span_text("module").is_some_and(|m| m == m.trim() && !m.is_empty()), "{l}");
        }
    }

    /// A Log Format places its fields by capture group: the same spans
    /// `CompiledFormat::read` finds by name, empty ones dropped.
    #[test]
    fn a_log_format_reads_fields_by_capture_index() {
        let format = crate::log_format::compile_template(crate::log_format::BUILT_IN[0].1).unwrap();
        let line = r#"  10.0.0.1 - - [20/Oct/2026:10:00:01 +0000] "GET /health HTTP/1.1" 200 12 "-" "curl/8""#;
        let event = parse_with_format(3, line, &format).expect("matches");
        let mut want: Vec<(String, Range<usize>)> =
            format.read(line).unwrap().into_iter().filter(|(_, r)| r.start < r.end).collect();
        want.push(("message".to_string(), 0..line.len()));
        want.sort_by(|a, b| a.0.cmp(&b.0));
        let entry = LogEntry::from_event(event);
        let got: Vec<(String, Range<usize>)> = want.iter().map(|(n, _)| (n.clone(), entry.spans.get(n).unwrap())).collect();
        assert_eq!(got, want);
        assert_eq!(entry.time_str(), "20/Oct/2026:10:00:01 +0000");
        assert!(entry.has_time);
        assert!(parse_with_format(1, "no match", &format).is_none());
    }

    /// JSON lines are valid exactly when `serde_json::Value` reads them, and
    /// keep its values: the last of a repeated key, escapes decoded.
    #[test]
    fn json_lines_read_as_serde_json_values_do() {
        for text in [
            r#"{"a":1e400,"msg":"x"}"#,
            r#"{"a":"\ud800","msg":"x"}"#,
            r#"{"a":[1,{"b":null}],"msg":"x"}"#,
            r#"{"msg":"a","msg":"b"}"#,
            r#"{"m\u0073g":"esc \"q\""}"#,
            r#"{"a":1,}"#,
            r#"{"a" 1}"#,
            "{}",
        ] {
            let valid = serde_json::from_str::<serde_json::Value>(text).is_ok();
            assert_eq!(json::read_object(text).is_some(), valid, "{text}");
        }
        let line = r#"{"msg":"first","msg":"second","m\u0073g2":"x","level":null,"level":"in\u0066o","requestId":"r-1"}"#;
        let entry = LineParser::new().parse(1, line);
        assert_eq!(entry.payload(), "second");
        assert_eq!(entry.level_text(), "in\\u0066o", "the level as written");
        assert_eq!(entry.request_id.as_deref(), Some("r-1"));
        assert!(entry.spans.get("msg2").is_some(), "an escaped key is decoded");
        assert!(entry.spans.get("level").is_some(), "a null replaced by a value is a value");
    }

    /// A key whose last value is `null` has no span; one whose `null` is
    /// replaced keeps its span; a nested object's keys are not spans.
    #[test]
    fn json_null_values_have_no_span() {
        let line = r#"{"ts":"2026-09-05T10:00:09Z","a":null,"b":null,"b":"x","c":"y","c":null,"n":{"key":1,"z":null},"msg":"m"}"#;
        let entry = LineParser::new().parse(1, line);
        assert!(entry.spans.get("a").is_none());
        assert_eq!(entry.spans.get("b").map(|r| &line[r]), Some("x"));
        assert!(entry.spans.get("c").is_none());
        assert_eq!(entry.spans.get("n").map(|r| &line[r]), Some(r#"{"key":1,"z":null}"#));
        assert!(entry.spans.get("key").is_none() && entry.spans.get("z").is_none());
        assert_eq!(entry.spans.get("timestamp").map(|r| &line[r]), Some("2026-09-05T10:00:09Z"));
        assert_eq!(entry.payload(), "m");

        // No null: every key is a span.
        let line = r#"{"a":"1","b":2,"msg":"m"}"#;
        let entry = LineParser::new().parse(1, line);
        assert_eq!(entry.spans.get("a").map(|r| &line[r]), Some("1"));
        assert_eq!(entry.spans.get("b").map(|r| &line[r]), Some("2"));
    }
}

/// Auto-detect of a file's logcat layout, and `-v long` records
/// (openspec `logcat-advanced`). The samples are in `adb/testdata`.
#[cfg(test)]
mod logcat_layout_detect_tests {
    use super::*;
    use crate::adb::advanced::{LogcatLayout, STUDIO_FORMAT_ID};
    use crate::log_format::{LOGCAT_BRIEF_TEMPLATE, LOGCAT_LONG_TEMPLATE, compile_template};

    fn id(l: LogcatLayout) -> Option<&'static str> {
        l.format_id()
    }

    #[test]
    fn every_layout_of_a_file_is_detected() {
        let samples = [
            (include_str!("../adb/testdata/logcat_threadtime.txt"), id(LogcatLayout::Threadtime)),
            (include_str!("../adb/testdata/logcat_threadtime_usec.txt"), id(LogcatLayout::Threadtime)),
            (include_str!("../adb/testdata/logcat_threadtime_nsec_zone_uid.txt"), id(LogcatLayout::Threadtime)),
            (include_str!("../adb/testdata/logcat_threadtime_epoch.txt"), id(LogcatLayout::Threadtime)),
            (include_str!("../adb/testdata/logcat_threadtime_monotonic.txt"), id(LogcatLayout::Threadtime)),
            (include_str!("../adb/testdata/logcat_uid_app_lines.txt"), id(LogcatLayout::Threadtime)),
            (include_str!("testdata/logcat_year_zone.txt"), id(LogcatLayout::Threadtime)),
            (include_str!("../adb/testdata/logcat_time.txt"), id(LogcatLayout::Time)),
            (include_str!("../adb/testdata/logcat_time_year_zone_usec.txt"), id(LogcatLayout::Time)),
            (include_str!("../adb/testdata/logcat_time_uid.txt"), id(LogcatLayout::Time)),
            (include_str!("../adb/testdata/logcat_time_epoch.txt"), id(LogcatLayout::Time)),
            (include_str!("../adb/testdata/logcat_time_monotonic.txt"), id(LogcatLayout::Time)),
            (include_str!("../adb/testdata/logcat_studio.txt"), Some(STUDIO_FORMAT_ID)),
            (include_str!("../adb/testdata/logcat_studio_no_package.txt"), Some(STUDIO_FORMAT_ID)),
            (include_str!("../adb/testdata/logcat_brief.txt"), id(LogcatLayout::Brief)),
            (include_str!("../adb/testdata/logcat_brief_uid.txt"), id(LogcatLayout::Brief)),
            (include_str!("../adb/testdata/logcat_thread.txt"), id(LogcatLayout::Thread)),
            (include_str!("../adb/testdata/logcat_thread_uid.txt"), id(LogcatLayout::Thread)),
            (include_str!("../adb/testdata/logcat_process.txt"), id(LogcatLayout::Process)),
            (include_str!("../adb/testdata/logcat_process_uid.txt"), id(LogcatLayout::Process)),
            (include_str!("../adb/testdata/logcat_tag.txt"), id(LogcatLayout::Tag)),
            (include_str!("../adb/testdata/logcat_long.txt"), id(LogcatLayout::Long)),
            (include_str!("../adb/testdata/logcat_long_year_zone_usec.txt"), id(LogcatLayout::Long)),
            (include_str!("../adb/testdata/logcat_long_uid.txt"), id(LogcatLayout::Long)),
            // `raw` is messages only: no layout to find.
            (include_str!("../adb/testdata/logcat_raw.txt"), None),
        ];
        for (text, want) in samples {
            assert_eq!(detect_logcat_format(text.lines()), want, "{:?}", text.lines().next());
        }
    }

    #[test]
    fn other_logs_are_not_taken_for_logcat() {
        let logs: [&[&str]; 8] = [
            &[
                "Sep  5 12:34:56 host sshd[812]: Accepted publickey for bob",
                "Sep  5 12:34:57 host sshd[812]: pam_unix(sshd:session): session opened for user bob",
                "Sep  5 12:35:01 host CRON[901]: (root) CMD (run-parts /etc/cron.hourly)",
                "Sep  5 12:35:02 host kernel: eth0: link up",
            ],
            &["ERROR:root:boom", "WARNING:payments.api:slow call", "INFO:uvicorn:started", "DEBUG:x:y"],
            &[
                "2026-09-05 12:34:56,789 - payments.api - WARNING - slow",
                "2026-09-05 12:34:57,001 - payments.api - INFO - ok",
                "2026-09-05 12:34:58,500 - db - ERROR - down",
            ],
            &[
                "2026-09-05 12:34:56.789 [INFO] [auth] Message",
                "2026-09-05 12:34:57.001 [WARN] [api] Slow",
                "2026-09-05T12:34:57.500Z ERROR boom",
            ],
            &[
                "2026-12-07 10:05:12.481  INFO 4121 --- [nio-8080-exec-3] c.s.api.CheckoutController : POST /checkout took 182ms",
                "2026-12-07 10:05:12.482  INFO 4121 --- [nio-8080-exec-3] c.s.api.CheckoutController : done",
                "2026-12-07 10:05:12.483  WARN 4121 --- [nio-8080-exec-4] c.s.api.Slow : slow",
            ],
            &[
                r#"10.20.8.4 - - [07/Dec/2026:10:05:12 +0000] "GET /health HTTP/1.1" 200 3 "-" "curl/8""#,
                r#"10.20.8.4 - - [07/Dec/2026:10:05:13 +0000] "GET /health HTTP/1.1" 200 3 "-" "curl/8""#,
                r#"10.20.8.4 - - [07/Dec/2026:10:05:14 +0000] "GET /health HTTP/1.1" 200 3 "-" "curl/8""#,
            ],
            // Two lines that look like `tag` are too little to go by.
            &["E/foo: bar", "E/foo: baz"],
            // Prose with a line or two that looks like one.
            &["I/O error: disk", "see the docs", "for more", "on the matter", "E/foo: bar"],
        ];
        for lines in logs {
            assert_eq!(detect_logcat_format(lines.iter().copied()), None, "{lines:?}");
        }
        assert_eq!(detect_logcat_format(std::iter::empty()), None);
        assert_eq!(detect_logcat_format(["", "---------", "   "]), None);
    }

    #[test]
    fn most_of_the_first_lines_must_match() {
        let brief = "I/Tag( 12): msg";
        let other = "just text";
        let mix = |b: usize, o: usize| std::iter::repeat_n(brief, b).chain(std::iter::repeat_n(other, o)).collect::<Vec<_>>();
        assert_eq!(detect_logcat_format(mix(3, 0)), id(LogcatLayout::Brief));
        assert_eq!(detect_logcat_format(mix(7, 3)), id(LogcatLayout::Brief), "70%");
        assert_eq!(detect_logcat_format(mix(6, 4)), None);
        // Only the first lines count; a file that goes on in another layout is still the first's.
        let mut lines = mix(70, 0);
        lines.extend(std::iter::repeat_n(other, 500));
        assert_eq!(detect_logcat_format(lines), id(LogcatLayout::Brief));
        // The buffer lines of logcat are passed over, a leading blank too.
        assert_eq!(
            detect_logcat_format(["--------- beginning of main", "", brief, brief, brief, "--------- beginning of system", brief]),
            id(LogcatLayout::Brief)
        );
    }

    #[test]
    fn the_head_of_a_file_is_read_without_its_cut_last_line() {
        let text = include_str!("../adb/testdata/logcat_threadtime.txt");
        assert_eq!(detect_logcat_format_in(text.as_bytes(), false), id(LogcatLayout::Threadtime));
        let cut = &text.as_bytes()[..text.len() - 20];
        assert_eq!(detect_logcat_format_in(cut, true), id(LogcatLayout::Threadtime));
        // One line, cut: nothing to go by.
        assert_eq!(detect_logcat_format_in(b"12-17 08:36:07.701  626  65", true), None);
        // A byte order mark in front.
        let mut bom = b"\xEF\xBB\xBF".to_vec();
        bom.extend_from_slice(text.as_bytes());
        assert_eq!(detect_logcat_format_in(&bom, false), id(LogcatLayout::Threadtime));
    }

    #[test]
    fn the_detected_ids_are_the_layouts_ids() {
        // `LOGCAT_LAYOUTS` is in decision 5's order, one per layout but `long` and `raw`.
        let ids: Vec<&str> = LOGCAT_LAYOUTS.iter().map(|l| l.id).collect();
        assert_eq!(
            ids,
            [
                "builtin-logcat",
                "builtin-logcat-time",
                STUDIO_FORMAT_ID,
                "builtin-logcat-brief",
                "builtin-logcat-process",
                "builtin-logcat-thread",
                "builtin-logcat-tag",
            ]
        );
    }

    /// A brief file has no dates: no line has a time, as in any file without one.
    #[test]
    fn a_brief_file_has_no_timestamps() {
        let format = Arc::new(compile_template(LOGCAT_BRIEF_TEMPLATE).unwrap());
        let text = include_str!("../adb/testdata/logcat_brief.txt");
        let entries = parse_entries(text, Some(format), usize::MAX, |_| true).unwrap();
        assert_eq!(entries.len(), text.lines().count());
        assert!(entries.iter().all(|e| !e.has_time && !e.is_continuation()), "no time, and none a Continuation Line");
        let first = &entries[0];
        assert_eq!((first.level_text(), first.tag(), first.span_text("pid")), ("I", "ActivityManager", Some("626")));
    }

    /// A `-v long` record is a header line (its time, pid, tid, level and tag)
    /// and the message lines and blank line under it, which Rule 19 gives
    /// the header's values: one block of rows, the next header starts the next.
    #[test]
    fn a_long_record_is_one_block_under_its_header() {
        let format = Arc::new(compile_template(LOGCAT_LONG_TEMPLATE).unwrap());
        let text = include_str!("../adb/testdata/logcat_long.txt");
        let entries = parse_entries(text, Some(format), usize::MAX, |_| true).unwrap();
        assert_eq!(entries.len(), 20, "6 headers, 8 message lines, 6 blank lines");
        // The fifth record's message has three lines: lines 14, 15 and 16 (rows 13..=15).
        let header = &entries[12];
        assert!(header.has_time && !header.is_continuation());
        assert_eq!(header.time_str(), "12-17 08:36:08.103");
        assert_eq!((header.level_text(), header.tag()), ("E", "AndroidRuntime"));
        assert_eq!((header.span_text("pid"), header.span_text("tid")), (Some("5019"), Some("5019")));
        let message: Vec<&str> = entries[13..16].iter().map(|e| e.payload()).collect();
        assert_eq!(message, ["FATAL EXCEPTION: main", "Process: com.example.app, PID: 5019", "java.lang.IllegalStateException: boom: not ready"]);
        for row in &entries[13..17] {
            assert_eq!(row.parent, Some(13), "{:?}: under the header", row.raw_line);
            assert!(!row.has_time);
        }
        assert_eq!(entries[16].raw_line.as_str(), "", "the blank line ends the record");
        // The next record's header is a Parent Line of its own.
        let next = &entries[17];
        assert!(next.has_time && next.parent.is_none());
        assert_eq!(next.tag(), "Choreographer");
        // Every record is a block: each row is a header or has the header above as its parent.
        let mut parent = None;
        for e in &entries {
            if e.has_time {
                parent = Some(e.index);
            } else {
                assert_eq!(e.parent, parent, "line {}", e.index);
            }
        }
    }
}
