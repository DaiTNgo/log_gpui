//! A file opened through `log_core`'s Line Index: the UI keeps the index and
//! reads the text of the rows on screen again from the file (no row text is
//! kept). No nsh in here.

use log_core::index::{DiskSource, FileIndex, HandleBudget, LineSource, index_source, read_entries, read_lines};
use log_core::model::LogLevel;
use log_core::parser::LineParser;
use log_core::syntax_color::{Scope, TokenKind, tokenize};
use std::io;
use std::path::Path;
use std::sync::Arc;

/// A colored stretch of a row: byte offsets in the row's text, `0xRRGGBB`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub color: u32,
}

/// One Parsed View row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedRow {
    pub time: String,
    pub level: String,
    pub level_color: u32,
    /// The gutter tick of an Error / Warn row (`0xRRGGBB`), none for the others.
    pub marker: Option<u32>,
    pub tag: String,
    pub message: String,
}

/// Counts of one stretch of the file for the Time Histogram and the overview ruler.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bucket {
    pub errors: usize,
    pub warns: usize,
    pub others: usize,
}

/// What one pass over the whole file tells the status bar, the histogram and the ruler.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub errors: usize,
    pub warns: usize,
    /// Equal stretches of lines, in file order.
    pub buckets: Vec<Bucket>,
    /// The time of the first line of each label stretch (`labels` of them), empty where unknown.
    pub labels: Vec<String>,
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

/// Text on the light workspace (the "Paper" palette of the redesign canvas).
pub const DEFAULT_COLOR: u32 = 0x1F2430;

/// Temporary palette: task 4.3 maps the app's theme and Syntax Color colors.
pub fn level_color(level: LogLevel) -> u32 {
    match level {
        LogLevel::Fatal | LogLevel::Error => 0xC2362F,
        LogLevel::Warn => 0xA35C00,
        LogLevel::Info => 0x1D5BD6,
        _ => 0x6E7787,
    }
}

pub const ERROR_MARK: u32 = 0xC2362F;
pub const WARN_MARK: u32 = 0xD98A1E;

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
        TokenKind::Timestamp => 0x5B6474,
        TokenKind::Level(l) => level_color(l),
        TokenKind::StackTrace => 0x6E7787,
        TokenKind::CausedBy => 0xC2362F,
        TokenKind::Module => 0x1D4FB0,
        TokenKind::Number => 0x9A5B00,
        TokenKind::String => 0x1F7A4D,
        TokenKind::Identifier => 0x7A3EB1,
        TokenKind::Key => 0xB4235A,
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
        read_lines(self.source.as_ref() as &dyn LineSource, &self.index.lines, from..to).unwrap_or_default()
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

    /// The same lines parsed (time, level, tag, message).
    pub fn parsed(&self, from: usize, count: usize) -> Vec<ParsedRow> {
        let to = (from + count).min(self.len());
        let mut parser = LineParser::new();
        read_entries(self.source.as_ref() as &dyn LineSource, &self.index, from..to, &mut parser)
            .unwrap_or_default()
            .iter()
            .map(|e| ParsedRow {
                time: e.time_str().to_string(),
                level: e.level_text().to_string(),
                level_color: level_color(e.level),
                marker: level_marker(e.level),
                tag: e.tag().to_string(),
                message: e.payload().to_string(),
            })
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
    fn parses_an_iso_line_into_cells() {
        let (_g, f) = file("2026-10-20 10:00:01.123 ERROR billing.gateway timeout\n");
        let rows = f.parsed(0, 1);
        println!("{rows:?}");
        assert_eq!(rows[0].level, "ERROR");
        assert!(rows[0].message.contains("timeout"));
    }
}
