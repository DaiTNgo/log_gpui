//! The arithmetic of the overview ruler and its Lens, apart from any view
//! (openspec `ruler-density-and-lens`): how many stretches the ruler has,
//! how dark a stretch is drawn, how rows are counted into stretches, which
//! rows the Lens shows, and which Marker a click is near enough to take.
//!
//! The ruler answers "where should I look", so it draws how much of a thing
//! lies in a stretch (a few steps of darkness), never how many.

use std::ops::Range;

/// A stretch of the ruler is this many pixels tall.
pub const PX_PER_STRETCH: f32 = 2.0;
/// Fewest and most stretches a ruler has, whatever its height.
pub const MIN_STRETCHES: usize = 8;
pub const MAX_STRETCHES: usize = 1024;

/// How many steps of darkness a stretch is drawn in (1 is the palest that
/// still shows, `STEPS` the darkest); 0 is nothing drawn.
pub const STEPS: u8 = 6;

/// The lanes of the ruler, left to right, as `(left, width)` in pixels inside
/// the `size::RULER_W` strip: Highlight, Level, Match, Marker.
pub const LANE_HIGHLIGHT: (f32, f32) = (1.0, 3.0);
pub const LANE_LEVEL: (f32, f32) = (5.0, 4.0);
pub const LANE_MATCH: (f32, f32) = (10.0, 2.0);
pub const LANE_MARKER: (f32, f32) = (12.0, 2.0);
/// A Marker's stripe is at least this tall, and a click this near it takes it.
pub const MARKER_H: f32 = 2.0;
pub const MARKER_SNAP_PX: f32 = 3.0;

/// At most this many Highlight Rules are pinned to the ruler.
pub const MAX_PINNED: usize = 3;

/// How many stretches a ruler `height` pixels tall has.
pub fn stretches_for_height(height: f32) -> usize {
    if !height.is_finite() || height <= 0.0 {
        return MIN_STRETCHES;
    }
    ((height / PX_PER_STRETCH) as usize).clamp(MIN_STRETCHES, MAX_STRETCHES)
}

/// How dark a stretch of `count` rows is drawn, against `max`, the most rows
/// any stretch of its lane holds: 0 for none, else 1..=`STEPS`. A stretch with
/// at least one row is never 0, so a lone error shows faintly beside a
/// cluster. In steps, not a ramp, so a Live batch that adds a few rows leaves
/// most stretches in the step they were in and the lane is not made again.
pub fn step(count: u32, max: u32) -> u8 {
    if count == 0 || max == 0 {
        return 0;
    }
    let count = count.min(max) as u64;
    // Linear in 1..=STEPS, the top step only for the fullest stretch.
    let s = (count * STEPS as u64).div_ceil(max as u64);
    s.clamp(1, STEPS as u64) as u8
}

/// The steps of a whole lane.
pub fn steps_of(counts: &[u32]) -> Vec<u8> {
    let max = counts.iter().copied().max().unwrap_or(0);
    counts.iter().map(|c| step(*c, max)).collect()
}

/// The stretch of `stretches` that row `row` of `rows` is in: `row * stretches / rows`.
pub fn stretch_of(row: usize, rows: usize, stretches: usize) -> usize {
    if rows == 0 || stretches == 0 {
        return 0;
    }
    ((row as u128 * stretches as u128) / rows as u128).min(stretches as u128 - 1) as usize
}

/// The first row of stretch `b` of `stretches` over `range`: the least row `r`
/// (from the start of `range`) with `r * stretches >= b * len`.
pub fn stretch_start(b: usize, range: &Range<usize>, stretches: usize) -> usize {
    let len = range.len();
    if stretches == 0 {
        return range.start;
    }
    range.start + (b * len).div_ceil(stretches).min(len)
}

/// How many of the things before each row there are, per stretch of `range`:
/// `before(r)` is the count of things in rows before `r` (a prefix count: a
/// Search's `RowSet::partition_point`, a level's running total). Reads
/// `before` twice per stretch, not once per row.
pub fn count_by_prefix(range: Range<usize>, stretches: usize, before: impl Fn(usize) -> usize) -> Vec<u32> {
    (0..stretches)
        .map(|b| {
            let (lo, hi) = (stretch_start(b, &range, stretches), stretch_start(b + 1, &range, stretches));
            before(hi).saturating_sub(before(lo)) as u32
        })
        .collect()
}

/// Rows counted into stretches one by one: `rows` are ascending rows of
/// `0..total` (those a Highlight Rule paints, those that pass a Filter).
/// The errors and warns among `rows` (ascending, of a Log Space of `total`
/// rows), in `stretches` equal stretches of it and in all; `level(r)` is 0
/// other, 1 warn, 2 error. For the rows a Filter lets through: reads the level
/// of those rows only (a byte each), once.
pub fn count_levels(rows: impl Iterator<Item = usize>, total: usize, stretches: usize, level: impl Fn(usize) -> u8) -> (Vec<[u32; 2]>, [u32; 2]) {
    let mut out = vec![[0u32; 2]; stretches];
    let mut all = [0u32; 2];
    if stretches == 0 {
        return (out, all);
    }
    for r in rows.filter(|r| *r < total) {
        let k = match level(r) {
            2 => 0,
            1 => 1,
            _ => continue,
        };
        out[stretch_of(r, total, stretches)][k] += 1;
        all[k] += 1;
    }
    (out, all)
}

pub fn count_rows(rows: impl Iterator<Item = usize>, total: usize, stretches: usize) -> Vec<u32> {
    let mut out = vec![0u32; stretches];
    if stretches == 0 {
        return out;
    }
    for r in rows.filter(|r| *r < total) {
        out[stretch_of(r, total, stretches)] += 1;
    }
    out
}

/// Of the bytes `paints` (one per row, the place of the rule that won the row,
/// from 1; 0 none), those in `pinned` (places) counted into stretches over `range`.
pub fn count_pinned(paints: &[u8], pinned: &[u8], range: Range<usize>, stretches: usize) -> Vec<u32> {
    let end = range.end.min(paints.len());
    let range = range.start.min(end)..end;
    let mut out = vec![0u32; stretches];
    if stretches == 0 || pinned.is_empty() {
        return out;
    }
    let mut keep = [false; 256];
    for p in pinned {
        keep[*p as usize] = true;
    }
    let len = range.len();
    for (i, byte) in paints[range.clone()].iter().enumerate() {
        if keep[*byte as usize] {
            out[stretch_of(i, len, stretches)] += 1;
        }
    }
    out
}

/// The row at height `y` of a ruler `height` tall, over `rows` rows.
pub fn row_at(y: f32, height: f32, rows: usize) -> usize {
    if rows == 0 || height <= 0.0 {
        return 0;
    }
    let f = (y / height).clamp(0.0, 1.0);
    ((f * rows as f32) as usize).min(rows - 1)
}

/// Where a row is on a ruler `height` tall, over `rows` rows.
pub fn y_of(row: usize, height: f32, rows: usize) -> f32 {
    if rows == 0 {
        return 0.0;
    }
    row as f32 / rows as f32 * height
}

/// The Marker a click at `y` takes: the nearest of `marker_ys` (heights of the
/// stripes) within `tol` pixels, as its index; None when none is near.
pub fn snap_marker(y: f32, marker_ys: &[f32], tol: f32) -> Option<usize> {
    marker_ys
        .iter()
        .enumerate()
        .map(|(i, m)| (i, (m - y).abs()))
        .filter(|(_, d)| *d <= tol)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

// ---- The Lens ----------------------------------------------------------

/// A window of this many rows or fewer is shown row by row (Narrow); a larger
/// one in stretches (Wide).
pub const NARROW_MAX: usize = 300;
/// The Wide Lens shows its window in this many small stretches.
pub const LENS_STRETCHES: usize = 30;
/// The window a Lens opens at, as a share of the rows.
pub const WINDOW_SHARE: f32 = 0.06;
/// The widest a window gets, as a share of the rows (so a hover costs a bounded read).
pub const WINDOW_MAX_SHARE: f32 = 0.10;
/// The narrowest, in rows.
pub const WINDOW_MIN: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensMode {
    Wide,
    Narrow,
}

/// The mode a window of `len` rows is shown in.
pub fn mode(len: usize) -> LensMode {
    if len <= NARROW_MAX { LensMode::Narrow } else { LensMode::Wide }
}

/// The widest a window can get over `rows` rows.
pub fn window_max(rows: usize) -> usize {
    let wide = ((rows as f32 * WINDOW_MAX_SHARE) as usize).max(NARROW_MAX + 1);
    wide.min(rows)
}

/// The window a Lens opens at: 6% of the rows, but always a Wide one if the
/// file has the rows for it.
pub fn window_default(rows: usize) -> usize {
    let w = ((rows as f32 * WINDOW_SHARE) as usize).max(NARROW_MAX + 1);
    w.min(window_max(rows)).min(rows)
}

/// A window of `size` rows around `center`, kept inside `0..rows`: it
/// slides at either end rather than shrink.
pub fn window(center: usize, rows: usize, size: usize) -> Range<usize> {
    let size = size.min(rows);
    let start = center.saturating_sub(size / 2).min(rows - size);
    start..start + size
}

/// The size of the window after `clicks` of wheel (positive: a wider window,
/// each click a half again), kept between `WINDOW_MIN` and `window_max`.
pub fn zoom(size: usize, clicks: i32, rows: usize) -> usize {
    let mut s = size.max(1) as f32;
    for _ in 0..clicks.unsigned_abs().min(64) {
        s = if clicks > 0 { s * 1.5 } else { s / 1.5 };
    }
    let hi = window_max(rows).max(WINDOW_MIN.min(rows));
    let lo = WINDOW_MIN.min(rows);
    (s.round() as usize).clamp(lo, hi.max(lo))
}

/// The row a click at fraction `f` (0..1) down a Lens's body of `window`
/// takes: in Narrow the row under the pointer, in Wide the first row of the
/// small stretch under it.
pub fn lens_target(f: f32, window: &Range<usize>) -> usize {
    let len = window.len();
    if len == 0 {
        return window.start;
    }
    let f = f.clamp(0.0, 0.999_999);
    match mode(len) {
        LensMode::Narrow => window.start + (f * len as f32) as usize,
        LensMode::Wide => {
            let b = (f * LENS_STRETCHES as f32) as usize;
            stretch_start(b, window, LENS_STRETCHES)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_follow_the_height_within_bounds() {
        assert_eq!(stretches_for_height(360.0), 180);
        assert_eq!(stretches_for_height(720.0), 360);
        assert_eq!(stretches_for_height(0.0), MIN_STRETCHES);
        assert_eq!(stretches_for_height(f32::NAN), MIN_STRETCHES);
        assert_eq!(stretches_for_height(100_000.0), MAX_STRETCHES);
    }

    #[test]
    fn a_stretch_with_rows_is_never_blank_and_the_fullest_is_darkest() {
        assert_eq!(step(0, 400), 0);
        assert_eq!(step(1, 400), 1, "a lone error still shows");
        assert_eq!(step(400, 400), STEPS);
        assert_eq!(step(5, 0), 0);
        let s = steps_of(&[0, 1, 400]);
        assert_eq!(s, vec![0, 1, STEPS]);
        assert!(step(200, 400) > step(1, 400) && step(200, 400) < step(400, 400));
    }

    #[test]
    fn a_few_more_rows_leave_most_stretches_in_their_step() {
        // A Live batch adds 3 rows to a stretch of 400 of a lane whose fullest is 400.
        let before: Vec<u8> = (1..=50).map(|c| step(c * 8, 400)).collect();
        let after: Vec<u8> = (1..=50).map(|c| step(c * 8 + 3, 403)).collect();
        let same = before.iter().zip(&after).filter(|(a, b)| a == b).count();
        assert!(same >= 40, "{same} of 50 stretches kept their step");
    }

    #[test]
    fn rows_are_counted_into_stretches_by_prefix() {
        // 1,000 rows, a set that holds every 10th: 100 in all, 10 per stretch of 100.
        let set: Vec<usize> = (0..1000).step_by(10).collect();
        let before = |r: usize| set.partition_point(|x| *x < r);
        let c = count_by_prefix(0..1000, 10, before);
        assert_eq!(c, vec![10; 10]);
        assert_eq!(c.iter().sum::<u32>(), 100);
    }

    #[test]
    fn a_range_not_from_zero_is_counted_the_same_way() {
        let set: Vec<usize> = (500..600).collect();
        let before = |r: usize| set.partition_point(|x| *x < r);
        let c = count_by_prefix(400..700, 3, before);
        assert_eq!(c, vec![0, 100, 0]);
    }

    #[test]
    fn counting_row_by_row_agrees_with_counting_by_prefix() {
        let set: Vec<usize> = (0..997).filter(|r| r % 7 == 0 || r % 31 == 0).collect();
        let before = |r: usize| set.partition_point(|x| *x < r);
        assert_eq!(count_rows(set.iter().copied(), 997, 50), count_by_prefix(0..997, 50, before));
    }

    #[test]
    fn five_million_rows_make_the_stretches_the_height_asks_for() {
        let rows = 5_000_000;
        let c = count_by_prefix(0..rows, 180, |r| r);
        assert_eq!(c.len(), 180);
        assert!(c.iter().all(|n| (27_000..28_500).contains(n)), "{:?}", &c[..3]);
        assert_eq!(stretch_of(rows - 1, rows, 180), 179);
    }

    #[test]
    fn pinned_paints_count_only_the_pinned_rules() {
        // Places 1 and 2 are rules; 3 is another. Pin 2 only.
        let paints: Vec<u8> = (0..100).map(|i| (i % 4) as u8).collect();
        let c = count_pinned(&paints, &[2], 0..100, 4);
        assert_eq!(c.iter().sum::<u32>(), 25);
        assert!(count_pinned(&paints, &[], 0..100, 4).iter().all(|n| *n == 0));
        // A range past the end of the paints does not panic.
        assert_eq!(count_pinned(&paints, &[1], 90..500, 2).iter().sum::<u32>(), 2);
    }

    #[test]
    fn a_window_slides_at_the_ends_and_keeps_its_size() {
        assert_eq!(window(0, 10_000, 600), 0..600);
        assert_eq!(window(9_999, 10_000, 600), 9_400..10_000);
        assert_eq!(window(5_000, 10_000, 600), 4_700..5_300);
        assert_eq!(window(2, 50, 600), 0..50, "a file shorter than the window");
    }

    #[test]
    fn the_lens_opens_wide_when_the_file_has_the_rows_for_it() {
        assert_eq!(window_default(5_000_000), 300_000);
        assert_eq!(mode(window_default(5_000_000)), LensMode::Wide);
        assert_eq!(mode(window_default(3_000)), LensMode::Wide, "6% of 3k is under the Narrow limit: raised");
        assert_eq!(window_default(100), 100);
        assert_eq!(mode(window_default(100)), LensMode::Narrow, "a tiny file has no wider window");
    }

    #[test]
    fn the_wheel_zooms_between_the_modes_and_stays_inside_the_bounds() {
        let rows = 1_000_000;
        let w = window_default(rows);
        assert!(zoom(w, 1, rows) > w);
        let mut s = w;
        for _ in 0..40 {
            s = zoom(s, -1, rows);
        }
        assert_eq!(s, WINDOW_MIN);
        assert_eq!(mode(s), LensMode::Narrow);
        let mut s = w;
        for _ in 0..40 {
            s = zoom(s, 1, rows);
        }
        assert_eq!(s, window_max(rows));
    }

    #[test]
    fn a_click_takes_the_nearest_marker_inside_the_snap_distance() {
        let ys = [10.0, 100.0, 103.0];
        assert_eq!(snap_marker(101.5, &ys, MARKER_SNAP_PX), Some(1), "equally near: the first of them");
        assert_eq!(snap_marker(104.0, &ys, MARKER_SNAP_PX), Some(2));
        assert_eq!(snap_marker(50.0, &ys, MARKER_SNAP_PX), None);
        assert_eq!(snap_marker(12.9, &ys, MARKER_SNAP_PX), Some(0));
        assert_eq!(snap_marker(13.1, &ys, MARKER_SNAP_PX), None);
    }

    #[test]
    fn the_lens_jump_is_the_row_in_narrow_and_the_small_stretch_start_in_wide() {
        let narrow = 1000..1200;
        assert_eq!(lens_target(0.5, &narrow), 1100);
        assert_eq!(lens_target(0.0, &narrow), 1000);
        assert_eq!(lens_target(1.0, &narrow), 1199);
        let wide = 0..3000;
        // 30 small stretches of 100 rows: halfway is the 16th, starting at row 1500.
        assert_eq!(lens_target(0.5, &wide), 1500);
        assert_eq!(lens_target(0.0, &wide), 0);
    }

    #[test]
    fn rows_and_heights_map_back_and_forth() {
        assert_eq!(row_at(180.0, 360.0, 1000), 500);
        assert_eq!(row_at(-5.0, 360.0, 1000), 0);
        assert_eq!(row_at(400.0, 360.0, 1000), 999);
        assert!((y_of(500, 360.0, 1000) - 180.0).abs() < 1e-3);
        assert_eq!(row_at(10.0, 360.0, 0), 0);
    }

    #[test]
    fn levels_are_counted_among_the_rows_a_filter_lets_through() {
        // 100 rows; errors on 5, 6, 55 and warns on 6 (as error), 7, 90; the Filter lets 0..10 and 50..60 through.
        let level = |r: usize| match r {
            5 | 6 | 55 => 2,
            7 | 90 => 1,
            _ => 0,
        };
        let rows = (0..10).chain(50..60);
        let (by, all) = count_levels(rows, 100, 10, level);
        assert_eq!(all, [3, 1], "the error and the warn of 90 are outside");
        assert_eq!(by[0], [2, 1], "rows 0..10: errors 5 and 6, warn 7");
        assert_eq!(by[5], [1, 0], "rows 50..60: error 55");
        assert_eq!(by[9], [0, 0], "the warn on row 90 is not let through");
        // No Filter: every row.
        let (_, every) = count_levels(0..100, 100, 10, level);
        assert_eq!(every, [3, 2]);
        // Rows past the end are ignored; no stretches: nothing.
        assert_eq!(count_levels([5, 500].into_iter(), 100, 10, level).1, [1, 0]);
        assert_eq!(count_levels(0..100, 100, 0, level).1, [0, 0]);
    }
}
