//! Markers: colors the user paints on a stretch of text in one line, and the
//! Level Marker the Gutter shows for error and warning lines.

use crate::palette::HighlightColor;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// A color painted on `range` (bytes of the line's stored text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextMarker {
    pub range: Range<usize>,
    pub color: HighlightColor,
}

/// Paint `color` on `range` of one line's Markers. Markers never overlap: an
/// older Marker under the new one is cut, and the part under it takes the new
/// color. Returns false (and changes nothing) for an empty range.
pub fn add_marker(markers: &mut Vec<TextMarker>, range: Range<usize>, color: HighlightColor) -> bool {
    if range.start >= range.end {
        return false;
    }
    let mut next = Vec::with_capacity(markers.len() + 2);
    for m in markers.drain(..) {
        if m.range.end <= range.start || m.range.start >= range.end {
            next.push(m);
            continue;
        }
        if m.range.start < range.start {
            next.push(TextMarker { range: m.range.start..range.start, color: m.color.clone() });
        }
        if m.range.end > range.end {
            next.push(TextMarker { range: range.end..m.range.end, color: m.color });
        }
    }
    next.push(TextMarker { range, color });
    next.sort_by_key(|m| m.range.start);
    *markers = next;
    true
}

