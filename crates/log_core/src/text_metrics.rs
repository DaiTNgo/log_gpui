//! How wide text is in the UI's fonts, as the UI measured it: the advance of
//! the monospace font and the width of each Column Header label. Column
//! fitting (`column::compute_column_width`) reads it; the UI sets it once the
//! theme's fonts are known (`set_char_ratio`, `set_header_ratio`).
//!
//! Until measured (and in tests) the defaults below stand in.

use std::sync::atomic::{AtomicU32, Ordering};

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
/// estimated from its length.
pub fn header_text_width(text: &str) -> f32 {
    text.chars().count() as f32 * DEFAULT_HEADER_RATIO * HEADER_FONT_SIZE
}
