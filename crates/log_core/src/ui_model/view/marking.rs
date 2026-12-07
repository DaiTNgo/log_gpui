//! Markers painted on text in the Parsed View: which pieces of which lines a
//! selection covers. A Marker belongs to a line of a file, so it shows in the
//! Raw View and in every Log Space or File View holding that file.

use crate::text_selection::TextSelection;
use std::ops::Range;

/// A piece of the selection on one line: the line's entry and the bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinePiece {
    pub entry_ix: usize,
    pub range: Range<usize>,
}

/// The pieces of `selection`, one per line that has selected text. `line_at`
/// gives, for a position shown, the entry and the length of its stored line.
pub fn selection_pieces(
    selection: Option<TextSelection>,
    line_at: impl Fn(usize) -> Option<(usize, usize)>,
) -> Vec<LinePiece> {
    let Some(sel) = selection else { return Vec::new() };
    let (start, end) = sel.ordered();
    let mut pieces = Vec::new();
    for row in start.row..=end.row {
        let Some((entry_ix, len)) = line_at(row) else { continue };
        if let Some(range) = sel.range_in_row(row, len) {
            pieces.push(LinePiece { entry_ix, range });
        }
    }
    pieces
}
