//! Raw View: every file's text line by line, one collapsible File Section per
//! file. It ignores Filter, so Search here looks at every line of every
//! section.

use crate::search_expr::Matcher;

/// A line of a File Section that matches the Search Expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawMatch {
    pub section: usize,
    /// 0-based line within the section.
    pub line: usize,
}

/// Find the Matches in every line of every section, in section order.
pub fn search_sections<S: AsRef<str>>(matcher: &Matcher, sections: &[&[S]]) -> Vec<RawMatch> {
    let mut matches = Vec::new();
    for (section, lines) in sections.iter().enumerate() {
        for (line, text) in lines.iter().enumerate() {
            if matcher.is_match(text.as_ref()) {
                matches.push(RawMatch { section, line });
            }
        }
    }
    matches
}

/// The lines (0-based) of `lines` that match, read as a Scan reads them:
/// a file through its Line Index, on every core, with no copy of its text.
pub fn search_lines(matcher: &Matcher, lines: &RawLines) -> Vec<usize> {
    match lines {
        RawLines::Held(held) => held.iter().enumerate().filter(|(_, t)| matcher.is_match(t)).map(|(i, _)| i).collect(),
        RawLines::Indexed(file) => {
            let texts = file.texts();
            let m = matcher.clone();
            let find = move |first: usize, lines: &[&str]| -> Vec<u32> {
                lines.iter().enumerate().filter(|(_, l)| m.is_match(l)).map(|(i, _)| (first + i) as u32).collect()
            };
            crate::index::scan::scan_all(&texts, 0..file.len(), &find).lines.into_iter().map(|l| l as usize).collect()
        }
    }
}

/// Rows of the flat list that shows the sections: one header per section,
/// then its lines unless it is collapsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawRow {
    Header { section: usize },
    Line { section: usize, line: usize },
}

/// The row at `index` of the flat list. `sections` gives each section's line
/// count and whether it is collapsed.
pub fn row_at(sections: &[(usize, bool)], mut index: usize) -> Option<RawRow> {
    for (section, &(lines, collapsed)) in sections.iter().enumerate() {
        if index == 0 {
            return Some(RawRow::Header { section });
        }
        index -= 1;
        if collapsed {
            continue;
        }
        if index < lines {
            return Some(RawRow::Line { section, line: index });
        }
        index -= lines;
    }
    None
}

/// Total number of rows of the flat list.
pub fn row_count(sections: &[(usize, bool)]) -> usize {
    sections
        .iter()
        .map(|&(lines, collapsed)| 1 + if collapsed { 0 } else { lines })
        .sum()
}

/// Index in the flat list of line `line` of `section`, expanding is the
/// caller's job: `None` when the section is collapsed.
pub fn index_of_line(sections: &[(usize, bool)], section: usize, line: usize) -> Option<usize> {
    let mut index = 0;
    for (i, &(lines, collapsed)) in sections.iter().enumerate() {
        if i == section {
            return if collapsed || line >= lines { None } else { Some(index + 1 + line) };
        }
        index += 1 + if collapsed { 0 } else { lines };
    }
    None
}

/// The pieces of a text range of an editor holding `lines` joined by `\n`:
/// each line the range touches, with its 1-based number and the selected
/// bytes of that line. Line breaks themselves are not part of any piece.
pub fn pieces_from_range<S: AsRef<str>>(
    lines: &[S],
    range: std::ops::Range<usize>,
) -> Vec<(usize, std::ops::Range<usize>)> {
    let mut pieces = Vec::new();
    let mut offset = 0usize;
    for (i, line) in lines.iter().enumerate() {
        let len = line.as_ref().len();
        let start = range.start.max(offset);
        let end = range.end.min(offset + len);
        if start < end {
            pieces.push((i + 1, start - offset..end - offset));
        }
        offset += len + 1;
        if offset > range.end {
            break;
        }
    }
    pieces
}

/// The line (1-based) and the byte of it that an editor offset is at.
pub fn line_and_byte<S: AsRef<str>>(lines: &[S], cursor: usize) -> Option<(usize, usize)> {
    let mut offset = 0usize;
    for (i, line) in lines.iter().enumerate() {
        let len = line.as_ref().len();
        if cursor <= offset + len {
            return Some((i + 1, cursor - offset));
        }
        offset += len + 1;
    }
    None
}

/// `line_and_byte` read from the editor's own text instead of walking every
/// line: `lines` is how many lines the editor holds. The editor's rope finds
/// the line in time that grows with the log of the text, so a caret at the
/// end of a million lines costs no more than one at the top.
pub fn line_and_byte_in_rope(rope: &gpui_component::input::Rope, cursor: usize, lines: usize) -> Option<(usize, usize)> {
    use gpui_component::input::RopeExt as _;
    if cursor > rope.len() {
        return None;
    }
    let row = rope.offset_to_position(cursor).line as usize;
    (row < lines).then(|| (row + 1, cursor - rope.line_start_offset(row)))
}

/// Byte offset in the editor text of the start of each line.
pub fn line_starts<S: AsRef<str>>(lines: &[S]) -> Vec<usize> {
    let mut offset = 0usize;
    lines
        .iter()
        .map(|l| {
            let start = offset;
            offset += l.as_ref().len() + 1;
            start
        })
        .collect()
}

/// The lines of a file in the Raw View: held, or read from the file when
/// shown.
#[derive(Clone)]
pub enum RawLines {
    Held(std::sync::Arc<Vec<gpui::SharedString>>),
    Indexed(std::sync::Arc<crate::index::file::IndexedFile>),
}

impl Default for RawLines {
    fn default() -> Self {
        Self::Held(Default::default())
    }
}

impl RawLines {
    pub fn len(&self) -> usize {
        match self {
            Self::Held(lines) => lines.len(),
            Self::Indexed(file) => file.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The text of line `i` (0-based).
    pub fn get(&self, i: usize) -> Option<gpui::SharedString> {
        match self {
            Self::Held(lines) => lines.get(i).cloned(),
            Self::Indexed(file) => file.line(i),
        }
    }

    /// How long line `i` is, in bytes: nothing is read.
    pub fn line_len(&self, i: usize) -> Option<usize> {
        match self {
            Self::Held(lines) => lines.get(i).map(|l| l.len()),
            Self::Indexed(file) => file.line_len(i),
        }
    }

    /// The `k` longest lines in bytes from line `from` on, longest first
    /// (ties by line number), as (line, bytes). Nothing is read.
    fn longest_from(&self, from: usize, k: usize) -> Vec<(usize, usize)> {
        match self {
            Self::Held(lines) => {
                let mut by_len: Vec<(usize, usize)> =
                    lines.iter().enumerate().skip(from).map(|(i, l)| (i, l.len())).collect();
                let order = |a: &(usize, usize), b: &(usize, usize)| b.1.cmp(&a.1).then(a.0.cmp(&b.0));
                if k < by_len.len() {
                    if k == 0 {
                        return Vec::new();
                    }
                    by_len.select_nth_unstable_by(k - 1, order);
                    by_len.truncate(k);
                }
                by_len.sort_by(order);
                by_len
            }
            Self::Indexed(file) => {
                file.longest_lines_from(from, k).into_iter().map(|(i, len)| (i, len as usize)).collect()
            }
        }
    }

    /// Every line: what is held, or read from the file now.
    pub fn all(&self) -> std::sync::Arc<Vec<gpui::SharedString>> {
        match self {
            Self::Held(lines) => lines.clone(),
            Self::Indexed(file) => file.all_lines(),
        }
    }
}

/// A line kept as one of the widest of its section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Widest {
    pub line: usize,
    /// Its length in bytes (a line break included, for an indexed file):
    /// never fewer than its cells, which bounds the lines not read.
    pub bytes: usize,
    pub cells: usize,
}

/// Which lines a [`WidestLines`] was found in, held weakly: the text or the
/// file is let go of as usual, and the address is not reused while held.
enum LinesSource {
    Held(std::sync::Weak<Vec<gpui::SharedString>>),
    Indexed(std::sync::Weak<crate::index::file::IndexedFile>),
}

impl LinesSource {
    fn of(lines: &RawLines) -> Self {
        match lines {
            RawLines::Held(l) => Self::Held(std::sync::Arc::downgrade(l)),
            RawLines::Indexed(f) => Self::Indexed(std::sync::Arc::downgrade(f)),
        }
    }

    fn is(&self, lines: &RawLines) -> bool {
        match (self, lines) {
            (Self::Held(w), RawLines::Held(l)) => std::ptr::eq(w.as_ptr(), std::sync::Arc::as_ptr(l)),
            (Self::Indexed(w), RawLines::Indexed(f)) => std::ptr::eq(w.as_ptr(), std::sync::Arc::as_ptr(f)),
            _ => false,
        }
    }

    fn alive(&self) -> bool {
        match self {
            Self::Held(w) => w.strong_count() > 0,
            Self::Indexed(w) => w.strong_count() > 0,
        }
    }
}

/// The line measured widest in the font, and what it was measured for.
struct Measured {
    font: gpui::SharedString,
    size: u32,
    lines: Vec<usize>,
    best: Option<(usize, f32)>,
}

/// The few lines of a section that draw widest, kept between renders: they
/// are found once, then only lines added since are looked at, and the font
/// measures them again only when they change.
#[derive(Default)]
pub struct WidestLines {
    source: Option<LinesSource>,
    /// Lines looked at, and the last one's length then (a live file's last
    /// line may have been cut off and grown since).
    len: usize,
    last_bytes: Option<usize>,
    top: Vec<Widest>,
    measured: Option<Measured>,
}

impl WidestLines {
    /// How many lines are kept, widest by cells first.
    pub const KEPT: usize = 4;
    /// Lines read at first, by bytes, before reading more if they may hide
    /// a wider one.
    const FIRST_LOOK: usize = 16;
    /// Lines read at most from an indexed file in one look: past that the
    /// widest may be missed, as reading more would stall the view.
    const MOST_READ: usize = 256;

    /// The lines kept, widest first.
    pub fn top(&self) -> &[Widest] {
        &self.top
    }

    /// Whether the lines these were found in are still held by anyone.
    pub fn alive(&self) -> bool {
        self.source.as_ref().is_some_and(LinesSource::alive)
    }

    /// Bring these up to `lines`: only the lines added since (and the last
    /// one looked at) when they are the same lines grown, otherwise all.
    pub fn update(&mut self, lines: &RawLines) {
        let len = lines.len();
        let last_bytes = len.checked_sub(1).and_then(|l| lines.line_len(l));
        let grown = self.source.as_ref().is_some_and(|s| s.is(lines))
            && len >= self.len
            && self.top.iter().filter(|w| w.line + 1 < self.len).all(|w| lines.line_len(w.line) == Some(w.bytes));
        if grown && len == self.len && last_bytes == self.last_bytes {
            return;
        }
        let from = if grown {
            self.len.saturating_sub(1)
        } else {
            *self = Self { source: Some(LinesSource::of(lines)), ..Self::default() };
            0
        };
        self.top.retain(|w| w.line < from);
        self.look(lines, from);
        self.len = len;
        self.last_bytes = last_bytes;
    }

    /// Read the lines from `from` on, longest in bytes first, until no line
    /// left can be wider: a line has no more cells than bytes.
    fn look(&mut self, lines: &RawLines, from: usize) {
        let most = match lines {
            RawLines::Held(_) => usize::MAX,
            RawLines::Indexed(_) => Self::MOST_READ,
        };
        let (mut k, mut seen) = (Self::FIRST_LOOK.min(most), 0);
        loop {
            let candidates = lines.longest_from(from, k);
            for &(line, bytes) in candidates.iter().skip(seen) {
                if self.top.len() == Self::KEPT && bytes <= self.top[Self::KEPT - 1].cells {
                    return;
                }
                let Some(text) = lines.get(line) else { continue };
                let cells = display_cells(text.trim_end_matches(['\r', '\n']));
                self.top.push(Widest { line, bytes, cells });
                self.top.sort_by(|a, b| b.cells.cmp(&a.cells).then(a.line.cmp(&b.line)));
                self.top.truncate(Self::KEPT);
            }
            if candidates.len() < k || k >= most {
                return;
            }
            seen = candidates.len();
            k = k.saturating_mul(4).min(most);
        }
    }

    /// Which kept line draws widest in `font` at `size`, and how wide:
    /// `measure` is asked again only when the lines kept, the font or the
    /// size changed.
    pub fn widest_drawn(
        &mut self,
        lines: &RawLines,
        font: &gpui::SharedString,
        size: f32,
        measure: impl Fn(&str) -> f32,
    ) -> Option<(usize, f32)> {
        let kept: Vec<usize> = self.top.iter().map(|w| w.line).collect();
        if let Some(m) = &self.measured
            && m.font == *font
            && m.size == size.to_bits()
            && m.lines == kept
        {
            return m.best;
        }
        let mut best: Option<(usize, f32)> = None;
        for &line in &kept {
            let Some(text) = lines.get(line) else { continue };
            let width = measure(text.trim_end_matches(['\r', '\n']));
            if best.is_none_or(|(_, w)| width > w) {
                best = Some((line, width));
            }
        }
        self.measured = Some(Measured { font: font.clone(), size: size.to_bits(), lines: kept, best });
        best
    }
}

/// How many monospace cells `text` takes: wide characters (CJK, fullwidth,
/// emoji) take two, the rest one. An estimate for choosing the widest line.
pub fn display_cells(text: &str) -> usize {
    text.chars()
        .map(|c| match c as u32 {
            0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1F64F
            | 0x1F900..=0x1F9FF
            | 0x20000..=0x3FFFD => 2,
            0x0300..=0x036F | 0x200B..=0x200F | 0xFE00..=0xFE0F => 0,
            _ => 1,
        })
        .sum()
}

#[cfg(test)]
mod widest_tests {
    use super::*;
    use gpui::SharedString;
    use std::sync::Arc;

    fn widest(lines: Vec<String>) -> WidestLines {
        let lines = RawLines::Held(Arc::new(lines.into_iter().map(SharedString::from).collect()));
        let mut w = WidestLines::default();
        w.update(&lines);
        w
    }

    #[test]
    fn wide_characters_count_two_cells() {
        // 20 CJK chars: 60 bytes, 40 cells, wider than 35 ASCII ones.
        let w = widest(vec!["a".repeat(35), "日".repeat(20)]);
        assert_eq!(w.top()[0], Widest { line: 1, bytes: 60, cells: 40 });
        let w = widest(vec!["a".repeat(45), "日".repeat(20), "b".repeat(50)]);
        assert_eq!(w.top()[0].line, 2);
    }

    #[test]
    fn a_line_short_in_bytes_is_still_found_widest() {
        // Twenty lines of Vietnamese: 300 bytes, 100 cells each; the ASCII
        // line is only the 21st longest in bytes but the widest.
        let mut lines = vec!["ế".repeat(100); 20];
        lines.push("x".repeat(200));
        let w = widest(lines);
        assert_eq!(w.top()[0], Widest { line: 20, bytes: 200, cells: 200 });
    }

    #[test]
    fn the_font_measures_once_until_something_changes() {
        let lines = RawLines::Held(Arc::new(vec!["ab".into(), "abcd".into()]));
        let mut w = WidestLines::default();
        w.update(&lines);
        let font = SharedString::from("Menlo");
        let calls = std::cell::Cell::new(0);
        let measure = |t: &str| {
            calls.set(calls.get() + 1);
            t.len() as f32
        };
        assert_eq!(w.widest_drawn(&lines, &font, 12.0, measure), Some((1, 4.0)));
        assert_eq!(w.widest_drawn(&lines, &font, 12.0, measure), Some((1, 4.0)));
        assert_eq!(calls.get(), 2, "two lines measured once");
        w.widest_drawn(&lines, &font, 13.0, measure);
        assert_eq!(calls.get(), 4, "measured again at another size");
    }

    #[test]
    fn other_lines_are_looked_at_again() {
        let mut w = WidestLines::default();
        w.update(&RawLines::Held(Arc::new(vec!["abc".into()])));
        assert_eq!(w.top()[0].line, 0);
        w.update(&RawLines::Held(Arc::new(vec!["a".into(), "abcdef".into()])));
        assert_eq!(w.top()[0], Widest { line: 1, bytes: 6, cells: 6 });
    }
}
