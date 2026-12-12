//! How wide text is in the UI's fonts, as the UI measured it: the advance of
//! the monospace font and the width of each Column Header label. Column
//! fitting (`column::compute_column_width`) reads it; the UI sets it once the
//! theme's fonts are known (`set_char_ratio`, `set_header_ratio`).
//!
//! Until measured (and in tests) the defaults below stand in.
//!
//! It also says how many monospace cells text takes (`char_cells`,
//! `text_cells`): the one measure that hit-testing, the widest line and
//! Column sizing all use.

use std::sync::atomic::{AtomicU32, Ordering};

use unicode_width::UnicodeWidthChar;

use crate::column::PinnableColumn;

/// Used until measured (and in tests): the advance of Menlo / SF Mono.
pub const DEFAULT_RATIO: f32 = 0.6;

/// Advance of one character as a fraction of the font size, as `f32` bits.
static CHAR_RATIO: AtomicU32 = AtomicU32::new(DEFAULT_RATIO.to_bits());

/// Width in pixels of one character at `font_size`, for fitting a column to a
/// number of characters.
pub fn char_width(font_size: f32) -> f32 {
    f32::from_bits(CHAR_RATIO.load(Ordering::Relaxed)) * font_size
}

/// Set the advance of one character, as a fraction of the font size.
pub fn set_char_ratio(ratio: f32) {
    CHAR_RATIO.store(ratio.to_bits(), Ordering::Relaxed);
}

/// Font size of the Column Header labels (`text_xs`: 0.75rem at 16px).
pub const HEADER_FONT_SIZE: f32 = 12.0;

/// Used until measured (and in tests): uppercase semibold UI text runs wider
/// than a monospace character.
const DEFAULT_HEADER_RATIO: f32 = 0.72;

/// Width of each Column Header label as a fraction of the font size, as
/// `f32` bits, indexed like `PinnableColumn::ALL`. Zero until measured.
static HEADER_RATIOS: [AtomicU32; PinnableColumn::ALL.len()] =
    [const { AtomicU32::new(0) }; PinnableColumn::ALL.len()];

/// Set the width of the label of the fixed column at `index` (as
/// `PinnableColumn::fixed_index` gives it), as a fraction of the font size.
pub fn set_header_ratio(index: usize, ratio: f32) {
    HEADER_RATIOS[index].store(ratio.to_bits(), Ordering::Relaxed);
}

/// Width in pixels of the label of `col`'s Column Header.
pub fn header_label_width(col: PinnableColumn) -> f32 {
    let measured = col
        .fixed_index()
        .map_or(0.0, |i| f32::from_bits(HEADER_RATIOS[i].load(Ordering::Relaxed)));
    let ratio = if measured > 0.0 { measured } else { col.title_chars() as f32 * DEFAULT_HEADER_RATIO };
    ratio * HEADER_FONT_SIZE
}

/// Width in pixels of any Column Header text (a column name),
/// estimated from the cells it takes.
pub fn header_text_width(text: &str) -> f32 {
    text_cells(text) as f32 * DEFAULT_HEADER_RATIO * HEADER_FONT_SIZE
}

/// How many monospace cells `ch` takes: wide characters (CJK, Hangul,
/// fullwidth forms, emoji) two, combining marks and other zero-width
/// characters none, the rest one. A control character (a tab among them)
/// counts as one, as a single glyph or space is drawn for it.
pub fn char_cells(ch: char) -> usize {
    ch.width().unwrap_or(1)
}

/// How many monospace cells `text` takes: the sum of `char_cells` of its
/// characters, so it agrees with hit-testing character by character
/// (`text_selection::byte_at_x`).
pub fn text_cells(text: &str) -> usize {
    text.chars().map(char_cells).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw_view::{RawLines, WidestLines};
    use crate::text::Text;
    use crate::text_selection::byte_at_x;
    use std::sync::Arc;

    const CJK: &str = "日本語のログ";
    const EMOJI: &str = "ok 🚀🔥 done";
    /// `e` + COMBINING ACUTE ACCENT, twice: four characters, two cells.
    const COMBINING: &str = "e\u{301}e\u{301}";

    #[test]
    fn cells_of_wide_emoji_combining_and_control_characters() {
        assert_eq!(text_cells(CJK), 12);
        assert_eq!(text_cells("ｆｕｌｌ"), 8, "fullwidth forms");
        assert_eq!(text_cells(EMOJI), 12);
        assert_eq!(text_cells(COMBINING), 2);
        assert_eq!(char_cells('\t'), 1, "a tab is one cell, as before");
        assert_eq!(char_cells('\u{1b}'), 1);
    }

    #[test]
    fn hit_testing_and_the_widest_line_agree() {
        let w = 8.0;
        for text in [CJK, EMOJI, COMBINING, "plain ascii"] {
            let end = text_cells(text) as f32 * w;
            assert_eq!(byte_at_x(text, end - 0.1, w), text.len(), "{text:?}: the last cell ends the text");
            assert!(byte_at_x(text, end - w - 0.1, w) < text.len(), "{text:?}: a cell earlier is inside it");
        }
        // The CJK line is widest in cells though shortest in characters.
        let lines = RawLines::Held(Arc::new(vec![Text::from("a".repeat(10)), Text::from(CJK), Text::from(COMBINING)]));
        let mut widest = WidestLines::default();
        widest.update(&lines);
        assert_eq!(widest.top()[0].line, 1);
        assert_eq!(widest.top()[0].cells, text_cells(CJK));
    }

    #[test]
    fn hit_testing_never_splits_a_combining_mark_from_its_letter() {
        // Right half of the first `é`: after its mark, not between the two.
        assert_eq!(byte_at_x(COMBINING, 6.0, 8.0), 3);
        assert_eq!(byte_at_x(COMBINING, 3.0, 8.0), 0);
        assert_eq!(byte_at_x(COMBINING, 11.0, 8.0), 3);
        assert_eq!(byte_at_x(COMBINING, 13.0, 8.0), 6);
    }

    #[test]
    fn header_width_counts_cells() {
        assert_eq!(header_text_width("日本"), header_text_width("abcd"));
    }
}
