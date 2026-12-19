//! A file opened through `log_core`'s Line Index: the UI keeps the index and
//! reads the text of the rows on screen again from the file (no row text is
//! kept). No nsh in here.

use log_core::index::{DiskSource, FileIndex, HandleBudget, ByteSource, index_source, read_entries, read_lines};
use log_core::model::LogLevel;
use log_core::parser::LineParser;
use log_core::syntax_color::{Scope, TokenKind, tokenize};
use std::io;
use std::ops::Range;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use crate::kit::pal;

/// A colored stretch of a row: byte offsets in the row's text, `0xRRGGBB`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub color: u32,
}

/// One Parsed View row. Its cells are stretches of the stored line
/// (`raw`), not copies of it; only a cell whose text is not in the line (a
/// text the reader made) keeps its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedRow {
    pub time: Cell,
    /// `time` is the Arrival Time of the line (when the app read it), not a
    /// time written in it: the TIMESTAMP cell shows it in muted italics.
    pub arrival: bool,
    pub level: Cell,
    pub level_color: u32,
    /// The gutter tick id of an Error / Warn row ([`ERROR_MARK`] / [`WARN_MARK`]), none for the others.
    pub marker: Option<u32>,
    pub tag: Cell,
    pub message: Cell,
    /// The name of the row's file (the SOURCE column of a merged Log Space),
    /// one for the whole file.
    pub source: Arc<str>,
    /// The line's fields that are not fixed cells (a Log Format's, Detected
    /// Fields), by key: what the Detected columns of Columns show.
    pub fields: Vec<(&'static str, Cell)>,
    /// The line as stored (shared, not copied): what the cells are read
    /// from, and what Markers and Text Highlights are found in.
    pub raw: log_core::text::Text,
    /// Syntax Color of MESSAGE and of the stored line, kept with the row.
    pub syntax: Syntax,
}

/// Token kinds of a whole text, by bytes.
type Kinds = Vec<(Range<usize>, TokenKind)>;

/// The Syntax Color of a row, kept with it: the token kinds of its whole
/// MESSAGE (and of its whole stored line, which the Focus Pane shows for a
/// stack trace line), worked out the first time the row is drawn with
/// Syntax Color on and not again while the row is kept (`grid::Cache`, the
/// Focus Pane's lines read). Kinds, not colors: each draw colors them from
/// the palette in use, so a theme changed shows at once.
#[derive(Debug, Clone, Default)]
pub struct Syntax {
    message: OnceLock<Kinds>,
    line: OnceLock<Kinds>,
}

/// Always equal: it is worked out from the row's text, which the row's
/// other fields compare.
impl PartialEq for Syntax {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Syntax {}

/// The token kinds of `text`, given whole to the tokenizer (never the
/// part on screen only).
fn kinds_of(text: &str) -> Kinds {
    #[cfg(any(test, feature = "testing"))]
    crate::probe::row_syntax();
    tokenize(text, Scope::Line).into_iter().map(|t| (t.range, t.kind)).collect()
}

fn colored(kinds: &Kinds) -> Vec<(Range<usize>, u32)> {
    kinds.iter().map(|(r, k)| (r.clone(), token_color(*k))).collect()
}

/// The text of a [`ParsedRow`] cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    /// Bytes `at..at + len` of the stored line.
    Line { at: u32, len: u32 },
    /// A text that is not a stretch of the stored line (or is empty).
    Own(log_core::text::Text),
}

impl Default for Cell {
    fn default() -> Self {
        Cell::Own(Default::default())
    }
}

impl Cell {
    /// `part` as a cell of `line`: its place when it is a stretch of it,
    /// else a text of its own.
    fn of(line: &str, part: &str) -> Cell {
        match offset_in(line, part) {
            Some(at) => Cell::Line { at: at as u32, len: part.len() as u32 },
            None => Cell::Own(part.into()),
        }
    }

    /// Where the cell's text starts in the stored line (bytes), `None` when
    /// it is not a stretch of it: what a Marker on a cell counts from.
    pub fn at(&self) -> Option<usize> {
        match self {
            Cell::Line { at, .. } => Some(*at as usize),
            Cell::Own(_) => None,
        }
    }

    /// The cell's text, `raw` being its row's stored line.
    pub fn text<'a>(&'a self, raw: &'a str) -> &'a str {
        match self {
            Cell::Line { at, len } => raw.get(*at as usize..(*at + *len) as usize).unwrap_or(""),
            Cell::Own(t) => t,
        }
    }
}

/// Where `part` starts in `line`, when it is a stretch of it (not a copy).
fn offset_in(line: &str, part: &str) -> Option<usize> {
    let (l, p) = (line.as_ptr() as usize, part.as_ptr() as usize);
    (p >= l && p + part.len() <= l + line.len() && !part.is_empty() && line.len() <= u32::MAX as usize).then(|| p - l)
}

impl ParsedRow {
    /// The cells of a parsed line; `source` is its file's name.
    pub fn of(e: &log_core::model::LogEntry, source: Arc<str>) -> ParsedRow {
        let line: &str = &e.raw_line;
        ParsedRow {
            time: Cell::of(line, e.time_str()),
            arrival: e.is_arrival(),
            level: Cell::of(line, e.level_text()),
            level_color: level_color(e.level),
            marker: level_marker(e.level),
            tag: Cell::of(line, e.tag()),
            message: Cell::of(line, e.payload()),
            source,
            fields: e.fields().map(|(k, v)| (k.as_str(), Cell::of(line, v))).collect(),
            raw: e.raw_line.clone(),
            syntax: Syntax::default(),
        }
    }

    pub fn time(&self) -> &str {
        self.time.text(&self.raw)
    }

    pub fn level(&self) -> &str {
        self.level.text(&self.raw)
    }

    pub fn tag(&self) -> &str {
        self.tag.text(&self.raw)
    }

    pub fn message(&self) -> &str {
        self.message.text(&self.raw)
    }

    /// The field `key`: its text and its place in the line, `("", None)`
    /// when the row has none.
    pub fn field(&self, key: &str) -> (&str, Option<usize>) {
        self.fields.iter().find(|(k, _)| *k == key).map_or(("", None), |(_, c)| (c.text(&self.raw), c.at()))
    }

    /// Syntax Color of MESSAGE in the palette in use: tokenized the first
    /// time, kept with the row.
    pub fn message_syntax(&self) -> Vec<(Range<usize>, u32)> {
        colored(self.syntax.message.get_or_init(|| kinds_of(self.message())))
    }

    /// Syntax Color of the whole stored line, as `message_syntax`.
    pub fn line_syntax(&self) -> Vec<(Range<usize>, u32)> {
        colored(self.syntax.line.get_or_init(|| kinds_of(self.raw.as_str())))
    }
}

/// Counts of one stretch of the file for the overview ruler.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bucket {
    pub errors: usize,
    pub warns: usize,
    pub others: usize,
}

/// What one pass over the whole file tells the status bar, the ruler, the Contents dock and Go to time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub errors: usize,
    pub warns: usize,
    /// Equal stretches of lines, in file order.
    pub buckets: Vec<Bucket>,
    /// The time of the first line of each label stretch (`labels` of them), empty where unknown.
    pub labels: Vec<String>,
    /// The clock (ms since midnight, [`clock_ms`]) of the first and the last line that has one.
    pub first_ms: Option<u64>,
    pub last_ms: Option<u64>,
}

/// Milliseconds since midnight of a time cell or a typed time: `10:04`,
/// `10:04:12`, `10:04:12.118` (or `,118`), with any date before it
/// (`2026-10-20 10:04`, `2026-10-20T10:04:12Z`). None if it is not one.
pub fn clock_ms(time: &str) -> Option<u64> {
    let t = time.trim().rsplit([' ', 'T']).next()?;
    let t = t.trim_end_matches('Z');
    let mut parts = t.split(':');
    let (h, m) = (parts.next()?, parts.next()?);
    let sec = parts.next();
    if parts.next().is_some() {
        return None;
    }
    let num = |s: &str, max: u64| -> Option<u64> {
        if s.is_empty() || s.len() > 2 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok().filter(|n| *n <= max)
    };
    let (h, m) = (num(h, 23)?, num(m, 59)?);
    let (s, ms) = match sec {
        None => (0, 0),
        Some(sec) => {
            let (whole, frac) = match sec.split_once(['.', ',']) {
                Some((w, f)) => (w, Some(f)),
                None => (sec, None),
            };
            let ms = match frac {
                None => 0,
                Some(f) if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) => format!("{:0<3}", &f[..f.len().min(3)]).parse().ok()?,
                Some(_) => return None,
            };
            (num(whole, 59)?, ms)
        }
    };
    Some(((h * 60 + m) * 60 + s) * 1000 + ms)
}

/// `36_000_000` -> `10:00:00`.
pub fn fmt_clock(ms: u64) -> String {
    format!("{:02}:{:02}:{:02}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60)
}

/// What the Go to time field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoTo {
    Empty,
    /// Not a time this field reads.
    Bad,
    /// A clock, in ms since midnight.
    At(u64),
}

/// Reads the Go to time field: a clock ([`clock_ms`]) or `-15m` / `-30s` / `-2h`
/// back from `newest` (the clock of the file's newest line).
pub fn parse_go_to(q: &str, newest: Option<u64>) -> GoTo {
    let q = q.trim();
    if q.is_empty() {
        return GoTo::Empty;
    }
    if let Some(back) = q.strip_prefix('-') {
        let back = back.trim();
        let Some(unit) = back.chars().last() else { return GoTo::Bad };
        let step = match unit {
            's' => 1000,
            'm' => 60_000,
            'h' => 3_600_000,
            _ => return GoTo::Bad,
        };
        let n: u64 = match back[..back.len() - 1].trim().parse() {
            Ok(n) => n,
            Err(_) => return GoTo::Bad,
        };
        return match newest {
            Some(t) => GoTo::At(t.saturating_sub(n * step)),
            None => GoTo::Bad,
        };
    }
    clock_ms(q).map_or(GoTo::Bad, GoTo::At)
}

/// The clock part of a timestamp cell (`2026-10-20 10:04:12.118` -> `10:04:12`).
pub fn clock(time: &str) -> String {
    let t = time.rsplit([' ', 'T']).next().unwrap_or(time);
    t.chars().take(8).collect()
}

pub struct LogFile {
    source: Arc<DiskSource>,
    index: FileIndex,
}


/// The text color of a level: only Error / Fatal and Warn are colored, so
/// that they stand out of the lines around them.
pub fn level_color(level: LogLevel) -> u32 {
    match level {
        LogLevel::Fatal | LogLevel::Error => pal::LV_ERROR.get(),
        LogLevel::Warn => pal::LV_WARN.get(),
        LogLevel::Info => pal::LV_INFO.get(),
        _ => pal::LV_DEBUG.get(),
    }
}

/// The gutter tick of a row and what "next error / warning" looks for: an
/// id, not a color (a row keeps it while the Theme changes); [`mark_color`]
/// gives the color to draw.
pub const ERROR_MARK: u32 = u32::MAX;
pub const WARN_MARK: u32 = u32::MAX - 1;

/// The color of a gutter tick in the Theme in use.
pub fn mark_color(mark: u32) -> u32 {
    match mark {
        ERROR_MARK => pal::ERROR.get(),
        WARN_MARK => pal::WARN_DOT.get(),
        other => other,
    }
}

/// The gutter tick of a row: red for Error / Fatal, orange for Warn.
pub fn level_marker(level: LogLevel) -> Option<u32> {
    match level {
        LogLevel::Fatal | LogLevel::Error => Some(ERROR_MARK),
        LogLevel::Warn => Some(WARN_MARK),
        _ => None,
    }
}

fn token_color(kind: TokenKind) -> u32 {
    match kind {
        TokenKind::Timestamp => pal::SYN_TIME.get(),
        TokenKind::Level(l) => level_color(l),
        TokenKind::StackTrace => pal::SYN_STACK.get(),
        TokenKind::CausedBy => pal::SYN_CAUSED.get(),
        TokenKind::Module => pal::SYN_MODULE.get(),
        TokenKind::Number => pal::SYN_NUMBER.get(),
        TokenKind::String => pal::SYN_STRING.get(),
        TokenKind::Identifier => pal::SYN_IDENT.get(),
        TokenKind::Key => pal::SYN_KEY.get(),
    }
}

/// Syntax Color of a whole stored line (Raw View).
pub fn spans_of(line: &str) -> Vec<Span> {
    tokenize(line, Scope::Line).into_iter().map(|t| Span { start: t.range.start, end: t.range.end, color: token_color(t.kind) }).collect()
}

impl LogFile {
    /// Opens `path` and indexes every line (blocking: run it off the UI thread).
    pub fn open(path: &Path) -> io::Result<Self> {
        let source = Arc::new(DiskSource::on_demand(path, HandleBudget::shared()));
        let index = index_source(source.as_ref(), None)?;
        Ok(Self { source, index })
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    pub fn heap_bytes(&self) -> usize {
        self.index.heap_bytes()
    }

    /// The text of lines `from..from + count` (0-based), one read.
    pub fn raw(&self, from: usize, count: usize) -> Vec<String> {
        let to = (from + count).min(self.len());
        read_lines(self.source.as_ref() as &dyn ByteSource, &self.index.lines, from..to).unwrap_or_default()
    }

    /// Error / Warn counts over the whole file, in `buckets` stretches, and `labels`
    /// evenly spaced clock labels (blocking: run it off the UI thread).
    pub fn stats(&self, buckets: usize, labels: usize) -> Stats {
        const CHUNK: usize = 4096;
        let n = self.len();
        let mut st = Stats { buckets: vec![Bucket::default(); buckets.max(1)], ..Stats::default() };
        let label_at: Vec<usize> = (0..labels).map(|i| if labels > 1 { i * n.saturating_sub(1) / (labels - 1) } else { 0 }).collect();
        st.labels = vec![String::new(); labels];
        let mut from = 0;
        while from < n {
            let rows = self.parsed(from, CHUNK);
            if rows.is_empty() {
                break;
            }
            for (i, r) in rows.iter().enumerate() {
                let line = from + i;
                let b = &mut st.buckets[line * buckets / n.max(1)];
                match r.marker {
                    Some(ERROR_MARK) => {
                        st.errors += 1;
                        b.errors += 1;
                    }
                    Some(_) => {
                        st.warns += 1;
                        b.warns += 1;
                    }
                    None => b.others += 1,
                }
                if let Some(t) = clock_ms(r.time()) {
                    st.first_ms.get_or_insert(t);
                    st.last_ms = Some(t);
                }
                for (k, at) in label_at.iter().enumerate() {
                    if *at == line {
                        st.labels[k] = clock(r.time());
                    }
                }
            }
            from += rows.len();
        }
        st
    }

    /// The first line whose clock is at or after `target` (ms since midnight), and
    /// its time cell; lines without a time are passed over (blocking: run it off
    /// the UI thread).
    pub fn first_at_or_after(&self, target: u64) -> Option<(usize, String)> {
        const CHUNK: usize = 4096;
        let mut from = 0;
        while from < self.len() {
            let rows = self.parsed(from, CHUNK);
            if rows.is_empty() {
                break;
            }
            if let Some(i) = rows.iter().position(|r| clock_ms(r.time()).is_some_and(|t| t >= target)) {
                return Some((from + i, rows[i].time().to_string()));
            }
            from += rows.len();
        }
        None
    }

    /// The same lines parsed (time, level, tag, message).
    pub fn parsed(&self, from: usize, count: usize) -> Vec<ParsedRow> {
        let to = (from + count).min(self.len());
        let mut parser = LineParser::new();
        let source: Arc<str> = Arc::from("");
        read_entries(self.source.as_ref() as &dyn ByteSource, &self.index, from..to, &mut parser)
            .unwrap_or_default()
            .iter()
            .map(|e| ParsedRow::of(e, source.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn file(text: &str) -> (tempfile_path::Guard, LogFile) {
        let g = tempfile_path::Guard::new(text);
        let f = LogFile::open(&g.path).unwrap();
        (g, f)
    }

    /// A scratch file in the temp dir, removed on drop (no dev-dependency).
    mod tempfile_path {
        use std::io::Write;
        pub struct Guard {
            pub path: std::path::PathBuf,
        }
        impl Guard {
            pub fn new(text: &str) -> Self {
                let path = std::env::temp_dir().join(format!("log_nsh_{}_{:?}.log", std::process::id(), std::thread::current().id()));
                std::fs::File::create(&path).unwrap().write_all(text.as_bytes()).unwrap();
                Guard { path }
            }
        }
        impl Drop for Guard {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }

    #[test]
    fn indexes_and_reads_rows() {
        let _ = std::io::stdout().flush();
        let (_g, f) = file("0 [main] INFO a.B  - one\n12 [main] ERROR a.C  - two\n");
        assert_eq!(f.len(), 2);
        assert_eq!(f.raw(1, 5), vec!["12 [main] ERROR a.C  - two".to_string()]);
        assert_eq!(f.parsed(0, 2).len(), 2);
    }

    #[test]
    fn stats_count_errors_and_warnings_per_bucket() {
        let (_g, f) = file("2026-10-20 10:00:01.123 ERROR a x\n2026-10-20 10:00:02.123 WARN a y\n2026-10-20 10:00:03.123 INFO a z\n2026-10-20 10:00:04.123 INFO a w\n");
        let st = f.stats(2, 2);
        assert_eq!((st.errors, st.warns), (1, 1));
        assert_eq!(st.buckets[0], Bucket { errors: 1, warns: 1, others: 0 });
        assert_eq!(st.buckets[1].others, 2);
        assert_eq!(st.labels, vec!["10:00:01".to_string(), "10:00:04".to_string()]);
    }

    #[test]
    fn reads_clocks_and_go_to_times() {
        assert_eq!(clock_ms("10:04"), Some(36_240_000));
        assert_eq!(clock_ms("2026-10-20 10:04:12.118"), Some(36_252_118));
        assert_eq!(clock_ms("2026-10-20T10:04:12,5Z"), Some(36_252_500));
        assert_eq!(clock_ms("24:00"), None);
        assert_eq!(clock_ms("10:4x"), None);
        assert_eq!(clock_ms("hello"), None);
        assert_eq!(parse_go_to("", None), GoTo::Empty);
        assert_eq!(parse_go_to("10:05:30", None), GoTo::At(36_330_000));
        assert_eq!(parse_go_to("2026-12-08 10:06", None), GoTo::At(36_360_000));
        assert_eq!(parse_go_to("-15m", Some(36_000_000)), GoTo::At(35_100_000));
        assert_eq!(parse_go_to("-15m", None), GoTo::Bad);
        assert_eq!(parse_go_to("-15x", Some(1)), GoTo::Bad);
        assert_eq!(parse_go_to("soon", None), GoTo::Bad);
        assert_eq!(fmt_clock(36_330_000), "10:05:30");
    }

    #[test]
    fn finds_the_first_line_at_or_after_a_time() {
        let (_g, f) = file("2026-10-20 10:00:01.123 INFO a x\n  at stack\n2026-10-20 10:00:05.000 WARN a y\n2026-10-20 10:00:09.000 INFO a z\n");
        assert_eq!(f.first_at_or_after(clock_ms("10:00:02").unwrap()).map(|(n, _)| n), Some(2));
        assert_eq!(f.first_at_or_after(clock_ms("10:00:05").unwrap()).map(|(n, _)| n), Some(2));
        assert_eq!(f.first_at_or_after(clock_ms("10:01").unwrap()), None);
        let st = f.stats(2, 2);
        assert_eq!((st.first_ms, st.last_ms), (clock_ms("10:00:01.123"), clock_ms("10:00:09")));
    }

    #[test]
    fn cells_know_where_they_are_in_the_line() {
        let line = "2026-10-20 10:00:01.123 ERROR billing.gateway timeout";
        let (_g, f) = file(&format!("{line}\n"));
        let r = &f.parsed(0, 1)[0];
        let cut = |at: Option<usize>, s: &str| at.map(|a| &line[a..a + s.len()]);
        assert_eq!(cut(r.level.at(), r.level()), Some("ERROR"));
        assert_eq!(cut(r.time.at(), r.time()), Some(r.time()));
        // An empty cell has no place: nothing in it to paint.
        assert_eq!(cut(r.tag.at(), r.tag()), if r.tag().is_empty() { None } else { Some(r.tag()) });
        assert_eq!(cut(r.message.at(), r.message()), Some(r.message()));
        // Stretches of the line, not copies.
        assert!(matches!((&r.time, &r.level, &r.message), (Cell::Line { .. }, Cell::Line { .. }, Cell::Line { .. })), "{r:?}");
    }

    #[test]
    fn fields_know_where_they_are_in_the_line() {
        let line = r#"{"ts":"2026-10-20T10:00:01Z","level":"error","msg":"db down","user":"db","db":"orders"}"#;
        let (_g, f) = file(&format!("{line}\n"));
        let r = &f.parsed(0, 1)[0];
        assert!(!r.fields.is_empty(), "{r:?}");
        for (k, c) in &r.fields {
            let at = c.at().unwrap_or_else(|| panic!("{k} has no place"));
            let v = c.text(&r.raw);
            assert_eq!(&line[at..at + v.len()], v, "{k}");
        }
        // "db" is in the line many times: the field's own place, not the first one.
        if r.fields.iter().any(|(k, _)| *k == "user") {
            assert_eq!(r.field("user"), ("db", line.find(r#""user":"db""#).map(|p| p + 8)));
        }
        assert_eq!(r.field("none"), ("", None));
    }

    /// Each cell of `r` shows what `e` gives for it, a stretch of the line or not.
    fn shows_as_entry(r: &ParsedRow, e: &log_core::model::LogEntry) {
        assert_eq!((r.time(), r.level(), r.tag(), r.message()), (e.time_str(), e.level_text(), e.tag(), e.payload()));
        let fields: Vec<(&str, &str)> = e.fields().map(|(k, v)| (k.as_str(), v)).collect();
        let cells: Vec<(&str, &str)> = r.fields.iter().map(|(k, c)| (*k, c.text(&r.raw))).collect();
        assert_eq!(cells, fields);
        assert_eq!(&*r.raw, &*e.raw_line);
    }

    #[test]
    fn cells_show_their_text_whether_or_not_it_is_in_the_line() {
        // A Log Format with fields: every cell a stretch of the line.
        let format = log_core::log_format::LogFormat { id: "api".into(), name: "api".into(), template: "%{TIMESTAMP:timestamp} %{LEVEL:level} %{INT:pid} %{NOTSPACE:module} %{GREEDY:message}".into(), globs: Vec::new(), reader: None, mapping_gone: false };
        let g = tempfile_path::Guard::new("2026-12-08 10:00:01.000 INFO 42 checkout api one\n");
        let e = crate::formats::parsed_as(&g.path, Some(&format)).unwrap().entry(0).unwrap();
        let r = ParsedRow::of(&e, Arc::from("api.log"));
        shows_as_entry(&r, &e);
        assert_eq!((r.field("pid"), r.tag(), &*r.source), (("42", Some(29)), "checkout", "api.log"));
        assert!(r.fields.iter().all(|(_, c)| matches!(c, Cell::Line { .. })), "{r:?}");
        // A time (and level) the reader made, not in the line: kept as its own text.
        let e = log_core::model::LogEntry::new(1, 1.0, "10:00:01".into(), "api".into(), LogLevel::Warn, "the payload".into(), "the payload".into());
        let r = ParsedRow::of(&e, Arc::from(""));
        shows_as_entry(&r, &e);
        assert_eq!((r.time(), r.time.at(), r.level(), r.level.at()), ("10:00:01", None, "WARN", None));
        assert!(matches!(r.time, Cell::Own(_)));
    }

    #[test]
    fn parses_an_iso_line_into_cells() {
        let (_g, f) = file("2026-10-20 10:00:01.123 ERROR billing.gateway timeout\n");
        let rows = f.parsed(0, 1);
        println!("{rows:?}");
        assert_eq!(rows[0].level(), "ERROR");
        assert!(rows[0].message().contains("timeout"));
    }

    #[test]
    fn error_and_warn_marks_are_non_rgb_ids_mapped_to_theme_tokens() {
        assert!(ERROR_MARK > 0xFF_FFFF);
        assert!(WARN_MARK > 0xFF_FFFF);
        assert_ne!(ERROR_MARK, WARN_MARK);
        assert_eq!(mark_color(ERROR_MARK), pal::ERROR.get());
        assert_eq!(mark_color(WARN_MARK), pal::WARN_DOT.get());
    }
}
