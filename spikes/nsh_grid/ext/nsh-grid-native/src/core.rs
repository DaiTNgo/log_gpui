//! The spike's grid model: no nsh in here. A file indexed with the repo's own
//! Line Index, and the rows (text and colored spans) the grid shows, colored
//! by the repo's own Syntax Color and Text Highlight code.

use crate::index::handles::HandleBudget;
use crate::index::line_index::{LineIndex, line_text};
use crate::index::source::{DiskSource, LineSource};
use crate::palette::{HighlightColor, Hue, Shade, Tone};
use crate::syntax_color::{Scope, TokenKind, tokenize};
use crate::text_highlight::{HighlightMatcher, TextHighlight, add_text_highlight};
use std::io;
use std::path::Path;
use std::sync::{Arc, RwLock};

/// A colored stretch of a row: UTF-16 offsets (what a JS string indexes by)
/// and `0xRRGGBB`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanData {
    pub start: u32,
    pub end: u32,
    pub color: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RowData {
    pub text: String,
    pub spans: Vec<SpanData>,
}

/// Search and Highlight, as the spike has them: the Highlight is a repo
/// `TextHighlight`; the Search a second one (the app's Search compiles a
/// regex-capable expression, `search_expr.rs`, which is not in the shim).
#[derive(Default)]
struct Terms {
    highlight: String,
    search: String,
    highlight_matcher: HighlightMatcher,
    search_matcher: HighlightMatcher,
}

pub struct GridCore {
    source: Arc<DiskSource>,
    index: RwLock<LineIndex>,
    terms: RwLock<Terms>,
}

const DEFAULT_RGB: u32 = 0xD4D4D4;

fn token_rgb(kind: TokenKind) -> u32 {
    use crate::model::LogLevel as L;
    match kind {
        TokenKind::Timestamp => 0x808080,
        TokenKind::Level(L::Fatal | L::Error) => 0xF14C4C,
        TokenKind::Level(L::Warn) => 0xE5C07B,
        TokenKind::Level(L::Info) => 0x61AFEF,
        TokenKind::Level(_) => 0x98C379,
        TokenKind::StackTrace => 0x9A8A8A,
        TokenKind::CausedBy => 0xF14C4C,
        TokenKind::Module => 0x56B6C2,
        TokenKind::Number => 0xD19A66,
        TokenKind::String => 0x98C379,
        TokenKind::Identifier => 0xC678DD,
        TokenKind::Key => 0xE06C75,
    }
}

impl GridCore {
    /// Opens `path` and indexes every line (blocking; `index_progress`
    /// is called with the lines found so far every ~64 MB).
    pub fn open(path: &Path, mut index_progress: impl FnMut(usize)) -> io::Result<Self> {
        let source = Arc::new(DiskSource::on_demand(path, HandleBudget::shared()));
        let total = source.len()?;
        let mut index = LineIndex::new();
        let mut buf = vec![0u8; 8 << 20];
        let mut offset = 0u64;
        let mut line_start = 0u64; // start of the line cut by the chunk's end
        let mut since_report = 0u64;
        while offset < total {
            let n = source.read_at(offset, &mut buf)?;
            if n == 0 {
                break;
            }
            for nl in memchr::memchr_iter(b'\n', &buf[..n]) {
                let end = offset + nl as u64 + 1;
                index.push(end - line_start);
                line_start = end;
            }
            offset += n as u64;
            since_report += n as u64;
            if since_report >= 64 << 20 {
                since_report = 0;
                index_progress(index.len());
            }
        }
        if line_start < total {
            index.push(total - line_start);
        }
        index.shrink_to_fit();
        index_progress(index.len());
        source.release();
        let mut terms = Terms::default();
        terms.highlight_matcher = HighlightMatcher::new(&[]);
        Ok(Self { source, index: RwLock::new(index), terms: RwLock::new(terms) })
    }

    pub fn len(&self) -> usize {
        self.index.read().unwrap().len()
    }

    pub fn heap_bytes(&self) -> usize {
        self.index.read().unwrap().heap_bytes()
    }

    /// The longest line: its number and length in bytes.
    pub fn longest(&self) -> Option<(usize, u64)> {
        self.index.read().unwrap().longest()
    }

    /// The `n` longest lines from `from` on, as `(line, bytes)`.
    pub fn longest_n_from(&self, from: usize, n: usize) -> Vec<(usize, u64)> {
        self.index.read().unwrap().longest_n_from(from, n)
    }

    /// Text Highlight and Search terms; empty text clears them. Cheap when
    /// nothing changed.
    pub fn set_terms(&self, highlight: &str, search: &str) {
        {
            let t = self.terms.read().unwrap();
            if t.highlight == highlight && t.search == search {
                return;
            }
        }
        let mut t = self.terms.write().unwrap();
        t.highlight = highlight.to_string();
        t.search = search.to_string();
        let mut list = Vec::<TextHighlight>::new();
        add_text_highlight(&mut list, highlight, HighlightColor::palette(Hue::Amber, Shade::Medium));
        t.highlight_matcher = HighlightMatcher::new(&list);
        let mut list = Vec::<TextHighlight>::new();
        add_text_highlight(&mut list, search, HighlightColor::palette(Hue::Orange, Shade::Strong));
        t.search_matcher = HighlightMatcher::new(&list);
    }

    /// The raw bytes of lines `from..from+count`, one read, with their ends.
    fn read_lines(&self, from: usize, count: usize) -> Vec<(Vec<u8>, usize)> {
        let index = self.index.read().unwrap();
        let to = (from + count).min(index.len());
        if from >= to {
            return Vec::new();
        }
        let Some(range) = index.byte_range(from, to) else { return Vec::new() };
        let lens = index.lens(from, to);
        drop(index);
        let bytes = self.source.read_range(range.start, (range.end - range.start) as usize).unwrap_or_default();
        let mut out = Vec::with_capacity(lens.len());
        let mut at = 0usize;
        for len in lens {
            let end = (at + len as usize).min(bytes.len());
            out.push((bytes[at..end].to_vec(), 0));
            at = end;
        }
        out
    }

    /// Row `n`: text and colored spans.
    pub fn row(&self, n: usize) -> RowData {
        self.rows(n, 1).pop().unwrap_or_default()
    }

    /// Rows `from..from+count` (one file read for all of them).
    pub fn rows(&self, from: usize, count: usize) -> Vec<RowData> {
        let terms = self.terms.read().unwrap();
        self.read_lines(from, count)
            .into_iter()
            .map(|(bytes, _)| render(&terms, &bytes))
            .collect()
    }

    /// Lines per time bin: the clock time (`HH:MM:SS.mmm`, the 12 bytes from
    /// the 11th) of every line, a line without one (a stack trace line)
    /// counted at the time of the line before. The file is read once, in
    /// blocks of lines, through the Line Index.
    pub fn histogram(&self, bins: usize) -> Vec<u32> {
        let n = self.len();
        let mut times: Vec<u32> = Vec::with_capacity(n);
        let mut last = 0u32;
        let step = 65_536;
        let mut from = 0;
        while from < n {
            let to = (from + step).min(n);
            let (range, lens) = {
                let index = self.index.read().unwrap();
                (index.byte_range(from, to), index.lens(from, to))
            };
            let Some(range) = range else { break };
            let bytes = self.source.read_range(range.start, (range.end - range.start) as usize).unwrap_or_default();
            let mut at = 0usize;
            for len in lens {
                let end = (at + len as usize).min(bytes.len());
                let line = &bytes[at..end];
                if line.len() >= 23 && line[0].is_ascii_digit() && line[13] == b':' {
                    let d = |i: usize| (line[i] - b'0') as u32;
                    let h = d(11) * 10 + d(12);
                    let m = d(14) * 10 + d(15);
                    let sec = d(17) * 10 + d(18);
                    let ms = d(20) * 100 + d(21) * 10 + d(22);
                    last = ((h * 60 + m) * 60 + sec) * 1000 + ms;
                }
                times.push(last);
                at = end;
            }
            from = to;
        }
        let mut out = vec![0u32; bins];
        let (Some(&t0), Some(&t1)) = (times.iter().find(|t| **t > 0).or(times.first()), times.last()) else {
            return out;
        };
        let span = (t1.saturating_sub(t0) as u64) + 1;
        for t in times {
            let b = ((t.saturating_sub(t0)) as u64 * bins as u64 / span) as usize;
            out[b.min(bins - 1)] += 1;
        }
        out
    }

    /// Plain text of row `n` (no spans), for copying.
    pub fn text(&self, n: usize) -> String {
        self.read_lines(n, 1)
            .pop()
            .map(|(b, _)| String::from_utf8_lossy(line_text(&b)).into_owned())
            .unwrap_or_default()
    }
}

fn render(terms: &Terms, raw: &[u8]) -> RowData {
    let text = String::from_utf8_lossy(line_text(raw)).into_owned();
    // priority: 0 syntax, 1 highlight, 2 search
    let mut painted: Vec<(usize, usize, u8, u32)> = Vec::new();
    for t in tokenize(&text, Scope::Line) {
        painted.push((t.range.start, t.range.end, 0, token_rgb(t.kind)));
    }
    for r in terms.highlight_matcher.ranges(&text) {
        painted.push((r.range.start, r.range.end, 1, r.color.rgb(Tone::Dark)));
    }
    for r in terms.search_matcher.ranges(&text) {
        painted.push((r.range.start, r.range.end, 2, r.color.rgb(Tone::Dark)));
    }
    let spans = if painted.is_empty() {
        Vec::new()
    } else {
        let mut points: Vec<usize> = painted.iter().flat_map(|p| [p.0, p.1]).collect();
        points.sort_unstable();
        points.dedup();
        let mut bytes_spans: Vec<(usize, usize, u32)> = Vec::new();
        for w in points.windows(2) {
            let (s, e) = (w[0], w[1]);
            let Some(top) = painted.iter().filter(|p| p.0 <= s && e <= p.1).max_by_key(|p| p.2) else {
                continue;
            };
            match bytes_spans.last_mut() {
                Some(last) if last.1 == s && last.2 == top.3 => last.1 = e,
                _ => bytes_spans.push((s, e, top.3)),
            }
        }
        if text.is_ascii() {
            bytes_spans.into_iter().map(|(s, e, c)| SpanData { start: s as u32, end: e as u32, color: c }).collect()
        } else {
            let utf16 = |b: usize| text[..b].encode_utf16().count() as u32;
            bytes_spans.into_iter().map(|(s, e, c)| SpanData { start: utf16(s), end: utf16(e), color: c }).collect()
        }
    };
    RowData { text, spans }
}

pub const DEFAULT_COLOR: u32 = DEFAULT_RGB;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn file(lines: &[&str]) -> (tempfile::NamedTempFile, GridCore) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        for l in lines {
            writeln!(f, "{l}").unwrap();
        }
        let core = GridCore::open(f.path(), |_| {}).unwrap();
        (f, core)
    }

    #[test]
    fn indexes_and_reads_rows() {
        let (_f, g) = file(&["2024-05-01 10:00:00.000 INFO  a.B - took 12ms", "second", "third"]);
        assert_eq!(g.len(), 3);
        assert_eq!(g.row(1).text, "second");
        let r = g.rows(0, 3);
        assert_eq!(r.len(), 3);
        assert!(!r[0].spans.is_empty(), "syntax color found tokens");
        assert_eq!(g.longest().unwrap().0, 0);
    }

    #[test]
    fn highlight_and_search_paint_over_syntax() {
        let (_f, g) = file(&["2024-05-01 10:00:00.000 INFO  a.B - took 12ms"]);
        g.set_terms("took", "12ms");
        let spans = g.row(0).spans;
        assert!(spans.iter().any(|s| s.color == HighlightColor::palette(Hue::Orange, Shade::Strong).rgb(Tone::Dark)));
        assert!(spans.iter().any(|s| s.color == HighlightColor::palette(Hue::Amber, Shade::Medium).rgb(Tone::Dark)));
    }

    /// Pure-Rust cost of the work a `Grid.rows` call does, without nsh: run
    /// `cargo test --release -- --ignored --nocapture native_rows_cost`
    /// with `data/big.log` in place.
    #[test]
    #[ignore]
    fn native_rows_cost() {
        let path = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/big.log"));
        let t = std::time::Instant::now();
        let g = GridCore::open(path, |_| {}).unwrap();
        println!("NATIVE index {} lines in {:?}, index mem {} bytes", g.len(), t.elapsed(), g.heap_bytes());
        g.set_terms("took", "error");
        let n = g.len();
        for (label, terms) in [("no terms", false), ("highlight+search", true)] {
            if !terms {
                g.set_terms("", "");
            } else {
                g.set_terms("took", "error");
            }
            let iters = 2000usize;
            let t = std::time::Instant::now();
            for i in 0..iters {
                std::hint::black_box(g.rows((i * 7919) % (n - 60), 60));
            }
            println!("NATIVE rows(60) {label}: {:?}/call", t.elapsed() / iters as u32);
            let t = std::time::Instant::now();
            for i in 0..iters * 10 {
                std::hint::black_box(g.row((i * 7919) % n));
            }
            println!("NATIVE row(1) {label}: {:?}/call", t.elapsed() / (iters * 10) as u32);
        }
    }
}
