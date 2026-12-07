//! The paint of a cell: the paint on its text is composed from layers. What
//! each cell shows and where it sits (`TextCell`, `cell_text`, `Hit`,
//! `hit_cell`, ...) is the view-model's, in `log_core::ui_model::view::cells`.

pub use log_core::ui_model::view::cells::*;

use crate::text_selection::floor_char_boundary;
use gpui::{HighlightStyle, Hsla};
use std::ops::Range;

/// One paint on the text of a cell, as a range of the cell's text.
#[derive(Debug, Clone)]
pub struct Layer {
    pub range: Range<usize>,
    pub background: Option<Hsla>,
    pub color: Option<Hsla>,
}

/// Flatten layers into the non-overlapping highlights `StyledText` takes. A
/// later layer paints over an earlier one.
pub fn compose(text: &str, layers: &[Layer]) -> Vec<(Range<usize>, HighlightStyle)> {
    let len = text.len();
    let mut cuts: Vec<usize> = vec![0, len];
    let clamped: Vec<(Range<usize>, &Layer)> = layers
        .iter()
        .filter_map(|l| {
            let start = floor_char_boundary(text, l.range.start.min(len));
            let end = floor_char_boundary(text, l.range.end.min(len));
            (start < end).then_some((start..end, l))
        })
        .collect();
    for (r, _) in &clamped {
        cuts.push(r.start);
        cuts.push(r.end);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let mut style = HighlightStyle::default();
        let mut painted = false;
        for (r, layer) in &clamped {
            if r.start <= a && b <= r.end {
                if layer.background.is_some() {
                    style.background_color = layer.background;
                    painted = true;
                }
                if layer.color.is_some() {
                    style.color = layer.color;
                    painted = true;
                }
            }
        }
        if painted {
            out.push((a..b, style));
        }
    }
    out
}
