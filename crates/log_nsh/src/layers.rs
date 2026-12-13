//! Coloured spans laid over a line's text: Syntax Color, Search's and Find's
//! hits, Markers and Text Highlights. [`layer`] cuts the text where any span
//! starts or ends and says, for each piece, which span of each layer holds
//! it; [`render`] draws the pieces as one text, each painted as its caller
//! decides (which layer wins, and the test ids of its painted stretches).

use crate::kit::radius;
use nsh_core::prelude::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::ops::Range;

/// A stretch of the text (bytes) and a value (most often a color).
pub type Span = (Range<usize>, u32);

/// The most layers [`layer`] takes (the Focus Pane's: Syntax Color,
/// Search, Find, Markers).
pub const MAX_LAYERS: usize = 4;

/// A piece of the text and, per layer in order, the value of the first span
/// of that layer holding all of it (`None` past the layers given).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub range: Range<usize>,
    pub on: [Option<u32>; MAX_LAYERS],
}

/// The bytes `within` of `s` cut wherever a span of `layers` starts or ends
/// (clamped to `within`); a cut that is not on a char boundary is dropped,
/// so no character is split. Empty pieces are left out.
///
/// With no span at all it is one piece and nothing more is made. Else each
/// layer is swept once along the cuts (its spans by start, the ones begun in
/// a heap by their order): O(S log S), not a scan of every span per piece.
pub fn layer(s: &str, within: Range<usize>, layers: &[&[Span]]) -> Vec<Segment> {
    assert!(layers.len() <= MAX_LAYERS, "at most {MAX_LAYERS} layers");
    let whole = |a: usize, b: usize| a < b && s.is_char_boundary(a) && s.is_char_boundary(b);
    if layers.iter().all(|l| l.is_empty()) {
        return if whole(within.start, within.end) { vec![Segment { range: within, on: [None; MAX_LAYERS] }] } else { Vec::new() };
    }
    let clamp = |c: usize| c.clamp(within.start, within.end);
    let total: usize = layers.iter().map(|l| l.len()).sum();
    let mut cuts = Vec::with_capacity(2 + 2 * total);
    cuts.extend([within.start, within.end]);
    for (r, _) in layers.iter().flat_map(|l| l.iter()) {
        cuts.extend([clamp(r.start), clamp(r.end)]);
    }
    cuts.retain(|&c| s.is_char_boundary(c));
    cuts.sort_unstable();
    cuts.dedup();
    let mut sweeps: Vec<Sweep> = layers.iter().map(|l| Sweep::new(l)).collect();
    cuts.windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let mut on = [None; MAX_LAYERS];
            for (i, sw) in sweeps.iter_mut().enumerate() {
                on[i] = sw.holding(a, b);
            }
            Segment { range: a..b, on }
        })
        .collect()
}

/// One layer swept along the cuts, left to right: which of its spans hold
/// the piece `a..b` now. Spans join when the sweep reaches their start and
/// leave once it is past their end; the first (lowest index) still in wins.
struct Sweep<'a> {
    spans: &'a [Span],
    /// Indexes of `spans`, by start.
    by_start: Vec<usize>,
    next: usize,
    /// The spans begun, lowest index on top.
    begun: BinaryHeap<Reverse<usize>>,
}

impl<'a> Sweep<'a> {
    fn new(spans: &'a [Span]) -> Self {
        let mut by_start: Vec<usize> = (0..spans.len()).collect();
        by_start.sort_by_key(|&i| spans[i].0.start);
        Sweep { spans, by_start, next: 0, begun: BinaryHeap::new() }
    }

    /// The value of the first span holding all of `a..b`; pieces come in
    /// order (`a` and `b` never go back).
    fn holding(&mut self, a: usize, b: usize) -> Option<u32> {
        while let Some(&i) = self.by_start.get(self.next) {
            if self.spans[i].0.start > a {
                break;
            }
            self.begun.push(Reverse(i));
            self.next += 1;
        }
        // A span ending before `b` holds no later piece either.
        while let Some(&Reverse(i)) = self.begun.peek() {
            if self.spans[i].0.end >= b {
                return Some(self.spans[i].1);
            }
            self.begun.pop();
        }
        None
    }
}

/// [`render`] of [`layer`]: with no span at all, the text is one plain
/// piece of `out` and nothing is cut, looked up or painted.
pub fn render_layers(s: &str, out: Text, within: Range<usize>, layers: &[&[Span]], paint: impl FnMut(&[Option<u32>]) -> Paint) -> Text {
    if layers.iter().all(|l| l.is_empty()) {
        let whole = within.start < within.end && s.is_char_boundary(within.start) && s.is_char_boundary(within.end);
        return if whole { out.child(SharedString::from(s[within].to_string())) } else { out };
    }
    render(s, out, &layer(s, within, layers), paint)
}

/// Search's or Find's hits (`Compiled::ranges`) as spans, `color` giving the
/// value of each from its phrase index.
pub fn hit_spans(hits: &[(usize, usize, usize)], color: impl Fn(usize) -> u32) -> Vec<Span> {
    hits.iter().map(|&(a, b, i)| (a..b, color(i))).collect()
}

/// How one piece is drawn: its text color, the color behind it, whether
/// it is a hit (rounded), and a test id (in builds for tests only).
#[derive(Default, PartialEq, Eq)]
pub struct Paint {
    pub fg: Option<u32>,
    pub bg: Option<u32>,
    pub hit: bool,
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
        if p.hit {
            t = t.rounded(px(radius::XS));
        }
        if let Some(id) = p.id {
            t = t.test_id(&id);
        }
        out.child(t)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(s: &str, within: Range<usize>, layers: &[&[Span]]) -> Vec<(Range<usize>, Vec<Option<u32>>)> {
        layer(s, within, layers).into_iter().map(|g| (g.range, g.on[..layers.len()].to_vec())).collect()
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

    /// The scan `layer` did before its sweep (ticket 05): for each piece,
    /// the first span of each layer holding it, looked for among them all.
    fn scanned(s: &str, within: Range<usize>, layers: &[&[Span]]) -> Vec<(Range<usize>, Vec<Option<u32>>)> {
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
            .map(|w| (w[0]..w[1], layers.iter().map(|l| l.iter().find(|(r, _)| r.start <= w[0] && w[1] <= r.end).map(|t| t.1)).collect()))
            .collect()
    }

    #[test]
    fn the_sweep_paints_as_the_scan_did() {
        // Overlapping, nested, repeated, empty and outside spans, in any
        // order, over text with multi-byte characters: the same pieces and
        // the same winner in each.
        let s = "aé b—c ldé x日本 zz";
        let mut seed = 0x9e37_79b9_u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        for _ in 0..2000 {
            let layers: Vec<Vec<Span>> = (0..1 + next(MAX_LAYERS))
                .map(|_| {
                    (0..next(9))
                        .map(|k| {
                            let a = next(s.len() + 3);
                            (a..a + next(12), k as u32 + 1)
                        })
                        .collect()
                })
                .collect();
            let refs: Vec<&[Span]> = layers.iter().map(Vec::as_slice).collect();
            let a = next(s.len() / 2);
            let within = a..a + next(s.len() - a + 1);
            assert_eq!(cut(s, within.clone(), &refs), scanned(s, within.clone(), &refs), "{within:?} {layers:?}");
        }
    }

    #[test]
    fn no_spans_at_all_is_one_piece_without_a_sweep() {
        assert_eq!(layer("abc", 0..3, &[&[], &[], &[]]), vec![Segment { range: 0..3, on: [None; MAX_LAYERS] }]);
        assert_eq!(cut("aéb", 1..3, &[&[], &[]]), vec![(1..3, vec![None, None])]);
        // A bound inside a character: nothing, as with spans.
        assert!(layer("aéb", 2..4, &[&[]]).is_empty());
        assert!(layer("abc", 2..2, &[&[]]).is_empty());
    }
}
