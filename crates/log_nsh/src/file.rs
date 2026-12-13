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

/// One Parsed View row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedRow {
    pub time: String,
    pub level: String,
    pub level_color: u32,
    /// The gutter tick id of an Error / Warn row ([`ERROR_MARK`] / [`WARN_MARK`]), none for the others.
    pub marker: Option<u32>,
    pub tag: String,
    pub message: String,
    /// The name of the row's file (the SOURCE column of a merged Log Space).
    pub source: String,
    /// The line's fields that are not fixed cells (a Log Format's, Detected
    /// Fields), by key: what the Detected columns of Columns show.
    pub fields: Vec<(&'static str, String)>,
    /// Where each cell's text starts in the stored line (bytes), when the
    /// line was split into it: what a Marker on a cell counts from.
    pub at: CellsAt,
    /// The line as stored (shared, not copied): what Markers and Text
    /// Highlights are found in, read with the row, not again for each draw.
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

/// Where the cells of a [`ParsedRow`] start in the stored line, `None` for
/// a cell whose text is not a stretch of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CellsAt {
    pub time: Option<usize>,
    pub level: Option<usize>,
    pub tag: Option<usize>,
    pub message: Option<usize>,
    /// One per field of `fields`, in its order.
    pub fields: Vec<Option<usize>>,
}

/// Where `part` starts in `line`, when it is a stretch of it (not a copy).
fn offset_in(line: &str, part: &str) -> Option<usize> {
    let (l, p) = (line.as_ptr() as usize, part.as_ptr() as usize);
    (p >= l && p + part.len() <= l + line.len() && !part.is_empty()).then(|| p - l)
}

impl ParsedRow {
    /// The cells of a parsed line; `source` is its file's name.
    pub fn of(e: &log_core::model::LogEntry, source: String) -> ParsedRow {
        let line: &str = &e.raw_line;
        let fields: Vec<(&'static str, &str)> = e.fields().map(|(k, v)| (k.as_str(), v)).collect();
        ParsedRow {
            time: e.time_str().to_string(),
            level: e.level_text().to_string(),
            level_color: level_color(e.level),
            marker: level_marker(e.level),
            tag: e.tag().to_string(),
            message: e.payload().to_string(),
            source,
            at: CellsAt {
                time: offset_in(line, e.time_str()),
                level: offset_in(line, e.level_text()),
                tag: offset_in(line, e.tag()),
                message: offset_in(line, e.payload()),
                fields: fields.iter().map(|(_, v)| offset_in(line, v)).collect(),
            },
            fields: fields.into_iter().map(|(k, v)| (k, v.to_string())).collect(),
            raw: e.raw_line.clone(),
            syntax: Syntax::default(),
        }
    }

    /// Syntax Color of MESSAGE in the palette in use: tokenized the first
    /// time, kept with the row.
    pub fn message_syntax(&self) -> Vec<(Range<usize>, u32)> {
        colored(self.syntax.message.get_or_init(|| kinds_of(&self.message)))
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
                if let Some(t) = clock_ms(&r.time) {
                    st.first_ms.get_or_insert(t);
                    st.last_ms = Some(t);
                }
                for (k, at) in label_at.iter().enumerate() {
                    if *at == line {
                        st.labels[k] = clock(&r.time);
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
            if let Some(i) = rows.iter().position(|r| clock_ms(&r.time).is_some_and(|t| t >= target)) {
                return Some((from + i, rows[i].time.clone()));
            }
            from += rows.len();
        }
        None
    }

    /// The same lines parsed (time, level, tag, message).
    pub fn parsed(&self, from: usize, count: usize) -> Vec<ParsedRow> {
        let to = (from + count).min(self.len());
        let mut parser = LineParser::new();
        read_entries(self.source.as_ref() as &dyn ByteSource, &self.index, from..to, &mut parser)
            .unwrap_or_default()
            .iter()
            .map(|e| ParsedRow::of(e, String::new()))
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
        assert_eq!(cut(r.at.level, &r.level), Some("ERROR"));
        assert_eq!(cut(r.at.time, &r.time), Some(r.time.as_str()));
        // An empty cell has no place: nothing in it to paint.
        assert_eq!(cut(r.at.tag, &r.tag), if r.tag.is_empty() { None } else { Some(r.tag.as_str()) });
        assert_eq!(cut(r.at.message, &r.message), Some(r.message.as_str()));
    }

    #[test]
    fn fields_know_where_they_are_in_the_line() {
        let line = r#"{"ts":"2026-10-20T10:00:01Z","level":"error","msg":"db down","user":"db","db":"orders"}"#;
        let (_g, f) = file(&format!("{line}\n"));
        let r = &f.parsed(0, 1)[0];
        assert_eq!(r.at.fields.len(), r.fields.len());
        assert!(!r.fields.is_empty(), "{r:?}");
        for ((k, v), at) in r.fields.iter().zip(&r.at.fields) {
            let at = at.unwrap_or_else(|| panic!("{k} has no place"));
            assert_eq!(&line[at..at + v.len()], v, "{k}");
        }
        // "db" is in the line many times: the field's own place, not the first one.
        if let Some(i) = r.fields.iter().position(|(k, _)| *k == "user") {
            assert_eq!(r.at.fields[i], line.find(r#""user":"db""#).map(|p| p + 8));
        }
    }

    #[test]
    fn parses_an_iso_line_into_cells() {
        let (_g, f) = file("2026-10-20 10:00:01.123 ERROR billing.gateway timeout\n");
        let rows = f.parsed(0, 1);
        println!("{rows:?}");
        assert_eq!(rows[0].level, "ERROR");
        assert!(rows[0].message.contains("timeout"));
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
