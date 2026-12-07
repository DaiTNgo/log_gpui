//! The Raw View's list of read-only File Sections (openspec change
//! `line-offset-index`, task 8.1), as a view-model. Every section's lines are
//! rows of one virtualized list, read from the file's Line Index as they are
//! drawn; nothing holds the file's whole text. A section has a header (when
//! there are several), the row of what a Remote File holds, and its Breaks
//! between its lines. Text is selected with the mouse within one section, to
//! copy it or paint it with a Marker.

use std::ops::Range;

/// A row of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawRow {
    Header { section: usize },
    /// What a Remote File holds, and what can be done about it.
    Actions { section: usize },
    /// The Break drawn above line `line` of the section.
    Break { section: usize, line: usize },
    Line { section: usize, line: usize },
}

/// How a section lays out in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SectionRows {
    start: usize,
    header: bool,
    actions: bool,
    collapsed: bool,
    lines: usize,
    /// Lines with a Break above them, ascending.
    breaks: Vec<usize>,
}

impl SectionRows {
    fn len(&self) -> usize {
        let body = if self.collapsed { 0 } else { usize::from(self.actions) + self.lines + self.breaks.len() };
        usize::from(self.header) + body
    }
}

/// The rows of the list: found by arithmetic, with no list of rows kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawRows {
    sections: Vec<SectionRows>,
    total: usize,
}

impl RawRows {
    /// `sections`: each one's line count, whether it is collapsed, whether
    /// it has an actions row, and the lines with a Break above them.
    pub fn new(sections: impl IntoIterator<Item = (usize, bool, bool, Vec<usize>)>) -> Self {
        let sections: Vec<_> = sections.into_iter().collect();
        let header = sections.len() > 1;
        let mut start = 0;
        let mut out = Vec::with_capacity(sections.len());
        for (lines, collapsed, actions, breaks) in sections {
            let rows = SectionRows { start, header, actions, collapsed: collapsed && header, lines, breaks };
            start += rows.len();
            out.push(rows);
        }
        Self { sections: out, total: start }
    }

    pub fn len(&self) -> usize {
        self.total
    }

    pub fn is_empty(&self) -> bool {
        self.total == 0
    }

    /// The row at `index`.
    pub fn row(&self, index: usize) -> Option<RawRow> {
        let section = self.sections.partition_point(|s| s.start <= index).checked_sub(1)?;
        let s = &self.sections[section];
        let mut at = index - s.start;
        if at >= s.len() {
            return None;
        }
        if s.header {
            if at == 0 {
                return Some(RawRow::Header { section });
            }
            at -= 1;
        }
        if s.actions {
            if at == 0 {
                return Some(RawRow::Actions { section });
            }
            at -= 1;
        }
        // The Break above line `b[i]` is row `b[i] + i` of the lines.
        let before = s.breaks.iter().enumerate().take_while(|(i, b)| **b + i <= at).count();
        if before > 0 && s.breaks[before - 1] + before - 1 == at {
            return Some(RawRow::Break { section, line: s.breaks[before - 1] });
        }
        Some(RawRow::Line { section, line: at - before })
    }

    /// The row of line `line` of `section`; `None` while it is collapsed.
    pub fn index_of_line(&self, section: usize, line: usize) -> Option<usize> {
        let s = self.sections.get(section)?;
        if s.collapsed || line >= s.lines {
            return None;
        }
        let breaks = s.breaks.partition_point(|&b| b <= line);
        Some(s.start + usize::from(s.header) + usize::from(s.actions) + breaks + line)
    }
}

/// Where in the Raw View's text: a byte of a line of a section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RawPos {
    pub section: usize,
    pub line: usize,
    pub byte: usize,
}

/// Text selected with the mouse, within one section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawSelection {
    pub anchor: RawPos,
    pub head: RawPos,
}

impl RawSelection {
    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn ordered(&self) -> (RawPos, RawPos) {
        if self.anchor <= self.head { (self.anchor, self.head) } else { (self.head, self.anchor) }
    }

    /// The bytes of line `line` of `section` it covers, `len` the line's
    /// length.
    pub fn on_line(&self, section: usize, line: usize, len: usize) -> Option<Range<usize>> {
        let (start, end) = self.ordered();
        if section != start.section || line < start.line || line > end.line || self.is_empty() {
            return None;
        }
        let from = if line == start.line { start.byte.min(len) } else { 0 };
        let to = if line == end.line { end.byte.min(len) } else { len };
        (from < to).then_some(from..to)
    }
}


impl RawRows {
    /// The row under a vertical offset `y` (from the top of the list's content),
    /// kept inside the rows. `None` when there are no rows.
    pub fn row_index_at(&self, y: f32, row_height: f32) -> Option<usize> {
        if self.is_empty() || row_height <= 0.0 {
            return None;
        }
        Some(((y / row_height).floor().max(0.0) as usize).min(self.len() - 1))
    }

    /// The line a pointer on row `index` stands on: above the first line or
    /// on a header, the nearest line below, else the nearest above.
    pub fn nearest_line(&self, index: usize) -> Option<(usize, usize)> {
        (index..self.len()).chain((0..index.min(self.len())).rev()).find_map(|i| match self.row(i)? {
            RawRow::Line { section, line } => Some((section, line)),
            _ => None,
        })
    }
}

/// What releasing the mouse button in the list did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListPointerUp {
    /// Nothing was being selected.
    Nothing,
    /// A drag: the selection stays for the Selection Menu to paint.
    Dragged,
    /// A click on a byte of a line: the selection was cleared.
    Click(RawPos),
}

/// The head a drag reaches at `pos`, kept within the section it started in:
/// past it, the end (or start) of that section. `anchor_lines` is the number
/// of lines of the anchor's section.
pub fn drag_head(anchor: RawPos, pos: RawPos, anchor_lines: usize) -> RawPos {
    if pos.section == anchor.section {
        pos
    } else if pos.section > anchor.section {
        RawPos { section: anchor.section, line: anchor_lines.saturating_sub(1), byte: usize::MAX }
    } else {
        RawPos { section: anchor.section, line: 0, byte: 0 }
    }
}

/// Whether `pos` is inside the selected text (a right-click outside drops it).
pub fn selection_contains(sel: &RawSelection, pos: RawPos) -> bool {
    let (start, end) = sel.ordered();
    pos.section == sel.anchor.section
        && (start.line, start.byte) <= (pos.line, pos.byte)
        && (pos.line, pos.byte) <= (end.line, end.byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_found_with_headers_actions_and_breaks() {
        // Two sections: 3 lines with a Break above line 1, and 2 lines with
        // an actions row.
        let rows = RawRows::new([(3, false, false, vec![1]), (2, false, true, vec![])]);
        let all: Vec<RawRow> = (0..rows.len()).filter_map(|i| rows.row(i)).collect();
        use RawRow::*;
        assert_eq!(
            all,
            [
                Header { section: 0 },
                Line { section: 0, line: 0 },
                Break { section: 0, line: 1 },
                Line { section: 0, line: 1 },
                Line { section: 0, line: 2 },
                Header { section: 1 },
                Actions { section: 1 },
                Line { section: 1, line: 0 },
                Line { section: 1, line: 1 },
            ]
        );
        for (i, row) in all.iter().enumerate() {
            if let Line { section, line } = row {
                assert_eq!(rows.index_of_line(*section, *line), Some(i));
            }
        }
    }

    #[test]
    fn one_section_has_no_header_and_does_not_collapse() {
        let rows = RawRows::new([(2, true, false, vec![0, 1])]);
        let all: Vec<RawRow> = (0..rows.len()).filter_map(|i| rows.row(i)).collect();
        use RawRow::*;
        assert_eq!(
            all,
            [Break { section: 0, line: 0 }, Line { section: 0, line: 0 }, Break { section: 0, line: 1 }, Line { section: 0, line: 1 }]
        );
    }

    #[test]
    fn a_collapsed_section_is_its_header() {
        let rows = RawRows::new([(5, true, true, vec![]), (1, false, false, vec![])]);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.row(1), Some(RawRow::Header { section: 1 }));
        assert_eq!(rows.index_of_line(0, 0), None);
    }

    #[test]
    fn a_selection_covers_whole_lines_between_its_ends() {
        let sel = RawSelection {
            anchor: RawPos { section: 0, line: 3, byte: 2 },
            head: RawPos { section: 0, line: 1, byte: 4 },
        };
        assert_eq!(sel.on_line(0, 1, 10), Some(4..10));
        assert_eq!(sel.on_line(0, 2, 10), Some(0..10));
        assert_eq!(sel.on_line(0, 3, 10), Some(0..2));
        assert_eq!(sel.on_line(0, 4, 10), None);
        assert_eq!(sel.on_line(1, 2, 10), None);
    }
}
