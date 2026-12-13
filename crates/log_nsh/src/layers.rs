//! Coloured spans laid over a line's text: Syntax Color, Search's and Find's
//! hits, Markers and Text Highlights. [`layer`] cuts the text where any span
//! starts or ends and says, for each piece, which span of each layer holds
//! it; [`render`] draws the pieces as one text, each painted as its caller
//! decides (which layer wins, and the test ids of its painted stretches).

use crate::kit::radius;
use nsh_core::prelude::*;
use std::ops::Range;

/// A stretch of the text (bytes) and a value (most often a color).
pub type Span = (Range<usize>, u32);

/// A piece of the text and, per layer in order, the value of the first span
/// of that layer holding all of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub range: Range<usize>,
    pub on: Vec<Option<u32>>,
}

/// The bytes `within` of `s` cut wherever a span of `layers` starts or ends
/// (clamped to `within`); a cut that is not on a char boundary is dropped,
/// so no character is split. Empty pieces are left out.
pub fn layer(s: &str, within: Range<usize>, layers: &[&[Span]]) -> Vec<Segment> {
    let clamp = |c: usize| c.clamp(within.start, within.end);
    let mut cuts = vec![within.start, within.end];
    for (r, _) in layers.iter().flat_map(|l| l.iter()) {
        cuts.extend([clamp(r.start), clamp(r.end)]);
    }
    cuts.retain(|&c| s.is_char_boundary(c));
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .filter(|w| w[0] < w[1])
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let on = layers.iter().map(|l| l.iter().find(|(r, _)| r.start <= a && b <= r.end).map(|t| t.1)).collect();
            Segment { range: a..b, on }
        })
        .collect()
}

/// Search's or Find's hits (`Compiled::ranges`) as spans, `color` giving the
/// value of each from its phrase index.
pub fn hit_spans(hits: &[(usize, usize, usize)], color: impl Fn(usize) -> u32) -> Vec<Span> {
    hits.iter().map(|&(a, b, i)| (a..b, color(i))).collect()
}

/// How one piece is drawn: its text color, the color behind it, and a test
/// id (a named piece is a hit: rounded).
#[derive(Default, PartialEq, Eq)]
pub struct Paint {
    pub fg: Option<u32>,
    pub bg: Option<u32>,
    pub id: Option<String>,
}

/// The pieces of `s` as children of `out`, each drawn as `paint` says from
/// its layers' values; a piece with nothing painted keeps `out`'s color.
pub fn render(s: &str, out: Text, segs: &[Segment], mut paint: impl FnMut(&[Option<u32>]) -> Paint) -> Text {
    segs.iter().fold(out, |out, seg| {
        let piece = SharedString::from(s[seg.range.clone()].to_string());
        let p = paint(&seg.on);
        if p == Paint::default() {
            return out.child(piece);
        }
        let mut t = text(piece);
        if let Some(c) = p.fg {
            t = t.text_color(rgb(c));
        }
        if let Some(c) = p.bg {
            t = t.bg(rgb(c));
        }
        if let Some(id) = p.id {
            t = t.rounded(px(radius::XS)).test_id(&id);
        }
        out.child(t)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(s: &str, within: Range<usize>, layers: &[&[Span]]) -> Vec<(Range<usize>, Vec<Option<u32>>)> {
        layer(s, within, layers).into_iter().map(|g| (g.range, g.on)).collect()
    }

    #[test]
    fn no_spans_is_one_piece() {
        assert_eq!(cut("abc", 0..3, &[&[]]), vec![(0..3, vec![None])]);
        assert_eq!(cut("", 0..0, &[&[]]), vec![]);
    }

    #[test]
    fn overlapping_layers_cut_at_every_edge() {
        let a: &[Span] = &[(0..4, 1)];
        let b: &[Span] = &[(2..6, 2)];
        assert_eq!(
            cut("abcdefgh", 0..8, &[a, b]),
            vec![(0..2, vec![Some(1), None]), (2..4, vec![Some(1), Some(2)]), (4..6, vec![None, Some(2)]), (6..8, vec![None, None])]
        );
    }

    #[test]
    fn the_first_span_of_a_layer_wins() {
        let a: &[Span] = &[(0..3, 1), (0..3, 2)];
        assert_eq!(cut("abc", 0..3, &[a]), vec![(0..3, vec![Some(1)])]);
    }

    #[test]
    fn empty_and_outside_spans_paint_nothing() {
        let a: &[Span] = &[(1..1, 1), (5..9, 2)];
        // An empty span still cuts (as before), but paints neither side.
        assert_eq!(cut("abc", 0..3, &[a]), vec![(0..1, vec![None]), (1..3, vec![None])]);
    }

    #[test]
    fn spans_are_clamped_to_within() {
        let a: &[Span] = &[(0..4, 7)];
        assert_eq!(cut("abcdef", 2..6, &[a]), vec![(2..4, vec![Some(7)]), (4..6, vec![None])]);
    }

    #[test]
    fn a_cut_inside_a_character_is_dropped() {
        // "é" is bytes 1..3; a span ending at 2 splits it.
        let a: &[Span] = &[(0..2, 1)];
        assert_eq!(cut("aéb", 0..4, &[a]), vec![(0..4, vec![None])]);
        let b: &[Span] = &[(1..3, 1)];
        assert_eq!(cut("aéb", 0..4, &[b]), vec![(0..1, vec![None]), (1..3, vec![Some(1)]), (3..4, vec![None])]);
    }
}
