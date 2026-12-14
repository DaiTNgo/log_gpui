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
    /// The agent that painted it; None: the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// Paint `color` on `range` of one line's Markers. Markers never overlap: an
/// older Marker under the new one is cut, and the part under it takes the new
/// color. Returns false (and changes nothing) for an empty range.
pub fn add_marker(markers: &mut Vec<TextMarker>, range: Range<usize>, color: HighlightColor) -> bool {
    add_marker_by(markers, range, color, None)
}

/// [`add_marker`], the new Marker painted by `by` (an agent's name; None:
/// the user). What is left of a Marker it cuts keeps its own.
pub fn add_marker_by(markers: &mut Vec<TextMarker>, range: Range<usize>, color: HighlightColor, by: Option<String>) -> bool {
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
            next.push(TextMarker { range: m.range.start..range.start, color: m.color.clone(), by: m.by.clone() });
        }
        if m.range.end > range.end {
            next.push(TextMarker { range: range.end..m.range.end, color: m.color, by: m.by });
        }
    }
    next.push(TextMarker { range, color, by });
    next.sort_by_key(|m| m.range.start);
    *markers = next;
    true
}

