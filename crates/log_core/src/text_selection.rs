//! A text selection across rows, counted in bytes of each row's stored line.
//!
//! The Parsed View uses it: a position is a row
//! (its position in the rows shown) and a byte of that row's `raw_line`.

#[cfg(test)]
use crate::text_metrics::char_cells;

/// The byte offset in `text` of the character whose cell contains `x`, when
/// every cell is `char_width` wide. A character takes as many cells as
/// `text_metrics::char_cells` says (two for CJK and emoji, none for a
/// combining mark), so the hit-test follows the glyphs and agrees with
/// `text_metrics::text_cells`. A position never falls between a character
/// and the marks that combine with it.
#[cfg(test)]
pub(crate) fn byte_at_x(text: &str, x: f32, char_width: f32) -> usize {
    if x <= 0.0 {
        return 0;
    }
    let mut cursor = 0.0;
    let mut chars = text.char_indices().peekable();
    while let Some((byte, ch)) = chars.next() {
        let w = char_width * char_cells(ch) as f32;
        if x < cursor + w / 2.0 {
            return byte;
        }
        cursor += w;
        if x < cursor {
            let mut end = byte + ch.len_utf8();
            while let Some(&(b, c)) = chars.peek().filter(|&&(_, c)| char_cells(c) == 0) {
                end = b + c.len_utf8();
                chars.next();
            }
            return end;
        }
    }
    text.len()
}
