//! The Ruler Lens: a picture that shows while the pointer is on the overview
//! ruler, the stretch of rows around the pointer drawn larger (spec
//! `ruler-lens`). Two kinds of picture, by how many rows the window holds:
//! Wide (more than `ruler::NARROW_MAX`): the ruler's four lanes again, in the
//! ruler's neutral colors, over 30 small stretches; Narrow: one strip per row,
//! as the Main View draws it, in the user's own colors. No numbers and no
//! legend: the one text is the time (or the line) at the pointer.
//!
//! The pure part (`wide`, `narrow`, `clock`) is here and tested; `Lens::attach`
//! wires it to the ruler's column.

use crate::ruler::{self as rl, LENS_STRETCHES};
use crate::state::Ws;
use nsh_core::prelude::*;
use std::ops::Range;

/// The size of the picture, in points.
const BOX_W: f32 = 72.0;
const BOX_H: f32 = 132.0;
/// The room between the picture and the ruler.
const GAP: f32 = 6.0;

/// What a Wide picture draws: a step of darkness (0 none) for each of the
/// `LENS_STRETCHES` small stretches of each lane; Level also says whether the
/// stretch has more errors than warns.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Wide {
    pub highlight: Vec<u8>,
    pub level: Vec<(u8, bool)>,
    pub matches: Vec<u8>,
    pub marker: Vec<bool>,
}

/// What a Wide picture is counted from: prefix counts and the per-row arrays
/// the app already keeps. Nothing here reads the text of a row.
pub struct Sources<'a> {
    /// (errors, warns) before row `r`.
    pub level_before: &'a dyn Fn(usize) -> [u32; 2],
    /// Matches before row `r` (0 without a Search).
    pub match_before: &'a dyn Fn(usize) -> usize,
    /// The place of the rule that won each row (`filter_hl::Paints::bytes`).
    pub paint: &'a [u8],
    /// The places of the pinned rules that are on.
    pub pinned: &'a [u8],
    /// The rows that hold a Marker, ascending.
    pub markers: &'a [usize],
    /// Whether the Filter lets row `r` through (None: no Filter, every row counts). Applies to Highlight;
    /// `level_before` and `match_before` are of those rows already.
    pub keep: Option<&'a dyn Fn(usize) -> bool>,
}

/// The Wide picture of `window`.
pub fn wide(window: &Range<usize>, s: &Sources) -> Wide {
    let n = LENS_STRETCHES;
    let errors = rl::count_by_prefix(window.clone(), n, |r| (s.level_before)(r)[0] as usize);
    let warns = rl::count_by_prefix(window.clone(), n, |r| (s.level_before)(r)[1] as usize);
    let total: Vec<u32> = errors.iter().zip(&warns).map(|(e, w)| e + w).collect();
    let max = total.iter().copied().max().unwrap_or(0);
    let level = total.iter().zip(errors.iter().zip(&warns)).map(|(t, (e, w))| (rl::step(*t, max), e >= w)).collect();
    let matches = rl::steps_of(&rl::count_by_prefix(window.clone(), n, |r| (s.match_before)(r)));
    let highlight = if s.pinned.is_empty() {
        vec![0; n]
    } else if let Some(keep) = s.keep {
        let hit = window.clone().filter(|r| keep(*r) && s.paint.get(*r).is_some_and(|b| s.pinned.contains(b))).map(|r| r - window.start);
        rl::steps_of(&rl::count_rows(hit, window.len(), n))
    } else {
        rl::steps_of(&rl::count_pinned(s.paint, s.pinned, window.clone(), n))
    };
    let mut marker = vec![false; n];
    let len = window.len().max(1);
    let from = s.markers.partition_point(|r| *r < window.start);
    for r in s.markers[from..].iter().take_while(|r| **r < window.end) {
        marker[((r - window.start) * n / len).min(n - 1)] = true;
    }
    Wide { highlight, level, matches, marker }
}

/// One row of a Narrow picture, as the Main View would draw it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct NarrowRow {
    /// The background of the rule that won the row.
    pub tint: Option<u32>,
    /// 0 other, 1 warn, 2 error.
    pub level: u8,
    /// The color of the Marker on the row (the first of them).
    pub marker: Option<u32>,
    /// A Match of the Search is on the row.
    pub found: bool,
}

/// The Narrow picture of `window`: reads the rows of the window and no others.
pub fn narrow(window: &Range<usize>, tint: impl Fn(usize) -> Option<u32>, level: impl Fn(usize) -> u8, marker: impl Fn(usize) -> Option<u32>, found: impl Fn(usize) -> bool) -> Vec<NarrowRow> {
    window.clone().map(|r| NarrowRow { tint: tint(r), level: level(r), marker: marker(r), found: found(r) }).collect()
}

/// `HH:MM:SS` of a time in microseconds (as the rows have it: the clock of the log).
pub fn clock(us: i64) -> String {
    let s = (us / 1_000_000).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
}

/// Where the picture's top is, in a ruler `height` tall with the pointer at `y`:
/// centered on the pointer, kept inside the ruler.
pub fn box_top(y: f32, height: f32) -> f32 {
    (y - BOX_H / 2.0).clamp(0.0, (height - BOX_H).max(0.0))
}

/// The first row of `window` at which an error is: `errors_before(r)` is how
/// many errors there are in the rows before `r` (a prefix count). Found by
/// halving, so it reads `errors_before` about 2 * log2(window) times, not once
/// per row. None when the window holds no error.
pub fn first_error(window: &Range<usize>, errors_before: impl Fn(usize) -> u32) -> Option<usize> {
    let base = errors_before(window.start);
    if window.is_empty() || errors_before(window.end) == base {
        return None;
    }
    let (mut lo, mut hi) = (window.start, window.end - 1);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if errors_before(mid + 1) > base {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Some(lo)
}

/// Everything one picture needs.
#[derive(Clone, PartialEq, Debug)]
pub struct Shot {
    pub window: Range<usize>,
    pub picture: Picture,
    /// The time at the pointer, or the line when the log has no times.
    pub label: String,
    /// Where the pointer is in the picture, 0..1.
    pub at: f32,
    /// When (or which line) the first error of the window is, if it has one.
    pub first_error: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Picture {
    Wide(Wide),
    Narrow(Vec<NarrowRow>),
}

/// The state of the lens of one window: where the pointer is on the ruler
/// (None: not on it, or dragging), the size the user chose with ⌥ + wheel
/// (None: the default), and the ruler's height.
#[derive(Clone, Copy)]
pub struct Lens {
    y: Signal<Option<f32>>,
    size: Signal<Option<usize>>,
    height: Signal<f32>,
}

impl Lens {
    pub fn new() -> Self {
        Self { y: signal(None), size: signal(None), height: signal(0.0) }
    }

    /// The picture for the pointer where it is now, counted from what `w` keeps.
    fn shot(self, w: Ws) -> Option<Shot> {
        let y = self.y.get()?;
        let h = self.height.get();
        let rows = w.line_count();
        if rows == 0 || h <= 0.0 {
            return None;
        }
        let center = rl::row_at(y, h, rows);
        let size = self.size.get().map_or_else(|| rl::window_default(rows), |s| s.clamp(rl::WINDOW_MIN.min(rows), rl::window_max(rows).max(rl::WINDOW_MIN.min(rows))));
        let window = rl::window(center, rows, size);
        let space = w.file.with(|f| f.as_ref().map(|f| f.space.clone()))?;
        let place = |row: usize| match crate::time_delta::time_of(&space, row) {
            Some(us) => clock(us),
            None => format!("line {}", row + 1),
        };
        let label = place(center);
        // The levels count the rows the Filter lets through when there is a Filter (as the ruler's
        // Level lane and the status bar do): a running total over the window's rows, made once.
        let passing = crate::grid::passing_rows(w);
        let running: Option<Vec<[u32; 2]>> = passing.as_ref().map(|rows| {
            let mut cum = vec![[0u32; 2]; window.len() + 1];
            let mut acc = [0u32; 2];
            let (lo, hi) = (rows.partition_point(window.start), rows.partition_point(window.end));
            let mut hits = (lo..hi).filter_map(|i| rows.get(i)).peekable();
            for (i, r) in window.clone().enumerate() {
                if hits.peek() == Some(&r) {
                    hits.next();
                    match space.level_at(r) {
                        2 => acc[0] += 1,
                        1 => acc[1] += 1,
                        _ => {}
                    }
                }
                cum[i + 1] = acc;
            }
            cum
        });
        let level_before = |r: usize| match &running {
            Some(c) => c[r.saturating_sub(window.start).min(window.len())],
            None => space.level_prefix(r),
        };
        let first_error = first_error(&window, |r| level_before(r)[0]).map(place);
        let at = (center - window.start) as f32 / window.len().max(1) as f32;
        let space_key = w.file.with(|f| f.as_ref().map(|f| f.key()))?;
        // The rows that hold a Marker, with the color of the first.
        let mut markers: Vec<(usize, u32)> = w.marks.kept.with(|k| {
            k.markers.iter().filter(|m| m.space == space_key).filter_map(|m| Some((m.row, crate::marks::paint_rgb(&m.marks.first()?.color)))).collect()
        });
        markers.sort_unstable_by_key(|m| m.0);
        let picture = w.fh.paints.with(|p| {
            let paint: &[u8] = p.as_ref().map_or(&[], |p| p.bytes());
            let matches_before = |r: usize| search_before(w, r);
            let keep = passing.as_ref().map(|rows| move |r: usize| rows.binary_search(&r).is_ok());
            match rl::mode(window.len()) {
                rl::LensMode::Wide => {
                    let pinned: Vec<u64> = w.fh.rules.with(|v| v.iter().filter(|r| r.on && r.pinned).map(|r| r.id).collect());
                    let places = p.as_ref().map(|p| p.places_of(&pinned)).unwrap_or_default();
                    let rows_with: Vec<usize> = markers.iter().map(|m| m.0).collect();
                    Picture::Wide(wide(&window, &Sources { level_before: &level_before, match_before: &matches_before, paint, pinned: &places, markers: &rows_with, keep: keep.as_ref().map(|k| k as &dyn Fn(usize) -> bool) }))
                }
                rl::LensMode::Narrow => Picture::Narrow(narrow(
                    &window,
                    |r| p.as_ref().and_then(|p| p.color_at(r)),
                    |r| if passing.as_ref().is_none_or(|rows| rows.binary_search(&r).is_ok()) { space.level_at(r) } else { 0 },
                    |r| markers.binary_search_by_key(&r, |m| m.0).ok().map(|i| markers[i].1),
                    |r| matches_before(r + 1) > matches_before(r),
                )),
            }
        });
        Some(Shot { window, picture, label, at, first_error })
    }

    /// `view`, the column of the overview ruler and its bar, with the lens
    /// on it: the pointer on it shows the picture to its left and a band over
    /// the ruler for the rows it draws; ⌥ + wheel changes the window.
    pub fn attach(self, w: Ws, view: View) -> View {
        let Lens { y, size, height } = self;
        let shot = computed(move || self.shot(w));
        view.on_layout(move |b: &Bounds<Points>| {
            if (height.get_untracked() - b.size.height.0).abs() > 0.5 {
                height.set(b.size.height.0);
            }
        })
        .on_mouse_enter(move |e: &MouseEvent| y.set(on_ruler(e)))
        .on_mouse_move(move |e: &MouseEvent| {
            let at = on_ruler(e);
            if y.get_untracked() != at {
                y.set(at);
            }
        })
        .on_mouse_leave(move |_: &MouseEvent| y.set(None))
        .on_wheel(move |e: &nsh_core::WheelEvent| {
            if !e.modifiers.alt {
                return;
            }
            let dy = e.delta.points(Points(40.0)).y.0;
            if dy == 0.0 {
                return;
            }
            let rows = w.line_count();
            let now = size.get_untracked().unwrap_or_else(|| rl::window_default(rows));
            // Up is closer (a smaller window), down is farther.
            size.set(Some(rl::zoom(now, if dy < 0.0 { -1 } else { 1 }, rows)));
        })
        // The rows the picture draws, over the ruler.
        .child(
            view_band(w, shot),
        )
        // The picture, to the left of the ruler, out of the layout and taking no mouse.
        .child(dynamic(move || {
            let Some(s) = shot.get() else { return Vec::<View>::new() };
            vec![picture(&s, self.y.get().unwrap_or(0.0), height.get())]
        }))
    }
}

/// A press or a move with a button down is a drag (the thumb's): the lens is not shown then.
fn on_ruler(e: &MouseEvent) -> Option<f32> {
    if e.pressed_button.is_some() { None } else { Some(e.position.y.0) }
}

/// Matches before row `r`, for the window `w` shows.
fn search_before(w: Ws, r: usize) -> usize {
    w.search.found.with(|m| m.rows.partition_point(r))
}

/// The band over the ruler for the rows the picture draws.
fn view_band(w: Ws, shot: Memo<Option<Shot>>) -> View {
    view().absolute().left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0)).pointer_events(PointerEvents::None).child(dynamic(move || {
        let Some(s) = shot.get() else { return Vec::<View>::new() };
        let rows = w.line_count().max(1) as f32;
        let top = s.window.start as f32 / rows;
        let len = s.window.len() as f32 / rows;
        let accent = crate::kit::pal::ACCENT.get();
        vec![
            view()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .top(relative(top))
                .h(relative(len))
                .min_h(px(3.0))
                .bg(rgba((accent << 8) | 0x38))
                .border_1()
                .border_color(rgba((accent << 8) | 0x90))
                .test_id("ruler-lens-band"),
        ]
    }))
}

/// One stripe of a lane of the picture: stretch `i` of `n`.
fn stripe(left: f32, width: f32, i: usize, n: usize, color: u32) -> View {
    view().absolute().left(px(left)).w(px(width)).top(relative(i as f32 / n as f32)).h(relative(1.0 / n as f32)).bg(rgb(color))
}

/// The picture of `s`, beside a ruler `height` tall with the pointer at `y`.
fn picture(s: &Shot, y: f32, height: f32) -> View {
    use crate::kit::pal;
    let ground = pal::RULER.get();
    let body = match &s.picture {
        Picture::Wide(wd) => {
            let n = LENS_STRETCHES;
            let mut v = view().absolute().left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0));
            let lane = |steps: &[u8], color: u32, left: f32, width: f32, mut v: View| {
                for (i, st) in steps.iter().enumerate().filter(|(_, st)| **st > 0) {
                    v = v.child(stripe(left, width, i, n, crate::grid::lane_color(color, *st)));
                }
                v
            };
            v = lane(&wd.highlight, pal::MUTED.get(), 8.0, 14.0, v);
            for (i, (st, errors)) in wd.level.iter().enumerate().filter(|(_, (st, _))| *st > 0) {
                v = v.child(stripe(24.0, 18.0, i, n, crate::grid::lane_color(if *errors { pal::ERROR.get() } else { pal::WARN.get() }, *st)));
            }
            v = lane(&wd.matches, pal::RULER_MATCH.get(), 44.0, 10.0, v);
            for (i, _) in wd.marker.iter().enumerate().filter(|(_, m)| **m) {
                v = v.child(stripe(56.0, 10.0, i, n, pal::FG.get()).min_h(px(2.0)));
            }
            v.test_id("ruler-lens-wide")
        }
        Picture::Narrow(rows) => {
            let n = rows.len().max(1);
            let mut v = view().absolute().left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0));
            for (i, r) in rows.iter().enumerate() {
                if let Some(c) = r.tint {
                    v = v.child(stripe(8.0, BOX_W - 16.0, i, n, crate::kit::pal::blend(ground, c, 0.55)));
                }
                match r.level {
                    2 => v = v.child(stripe(0.0, 5.0, i, n, pal::ERROR.get())),
                    1 => v = v.child(stripe(0.0, 5.0, i, n, pal::WARN.get())),
                    _ => {}
                }
                if let Some(c) = r.marker {
                    v = v.child(stripe(BOX_W - 8.0, 6.0, i, n, c).min_h(px(2.0)));
                }
                if r.found {
                    v = v.child(stripe(BOX_W - 14.0, 4.0, i, n, pal::RULER_MATCH.get()).min_h(px(1.0)));
                }
            }
            v.test_id("ruler-lens-narrow")
        }
    };
    let top = box_top(y, height);
    view()
        .absolute()
        .right(px(crate::kit::size::RULER_W + GAP))
        .top(px(top))
        .w(px(BOX_W))
        .h(px(BOX_H))
        .pointer_events(PointerEvents::None)
        .rounded(px(crate::kit::radius::MD))
        .overflow_hidden()
        .bg(rgb(ground))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .test_id("ruler-lens")
        .child(body)
        // Where the pointer is.
        .child(view().absolute().left(px(0.0)).right(px(0.0)).top(relative(s.at)).h(px(1.0)).bg(rgb(pal::FG.get())).test_id("ruler-lens-at"))
        .child(
            view()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .items_center()
                .justify_center()
                .bg(rgba((ground << 8) | 0xD8))
                // Where the first error of the window is: a time, with the Error's red, no count.
                .child(match &s.first_error {
                    Some(t) => view()
                        .flex_row()
                        .items_center()
                        .gap(px(crate::kit::sp::XS))
                        .child(view().w(px(6.0)).h(px(6.0)).rounded(px(3.0)).bg(rgb(pal::ERROR.get())).test_id("ruler-lens-error-dot"))
                        .child(crate::kit::ui(t.clone()).text_size(px(crate::kit::font::XS)).text_color(rgb(pal::FG.get())))
                        .test_id("ruler-lens-error"),
                    None => view(),
                })
                .child(crate::kit::ui(s.label.clone()).text_size(px(crate::kit::font::XS)).text_color(rgb(pal::FG2.get())))
                .test_id("ruler-lens-label"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: usize) -> [u32; 2] {
        [0, 0]
    }

    #[test]
    fn the_wide_picture_has_thirty_stretches_a_lane_and_reads_no_row() {
        // A million rows, a window of 60 000: counted from two prefix reads per stretch.
        let reads = std::cell::Cell::new(0usize);
        let level = |r: usize| {
            reads.set(reads.get() + 1);
            [(r / 1000) as u32, 0]
        };
        let m = |r: usize| r / 100;
        let w = wide(&(500_000..560_000), &Sources { level_before: &level, match_before: &m, paint: &[], pinned: &[], markers: &[], keep: None });
        assert_eq!((w.level.len(), w.matches.len(), w.highlight.len(), w.marker.len()), (30, 30, 30, 30));
        assert!(reads.get() <= 4 * 31, "only the prefix counts were read, {} times", reads.get());
        assert!(w.level.iter().all(|(s, errors)| *s > 0 && *errors));
        assert!(w.highlight.iter().all(|s| *s == 0), "no pinned rule: an empty lane");
    }

    #[test]
    fn a_cluster_shows_darker_than_a_lone_error_and_a_lone_error_still_shows() {
        // Errors: 40 in the 4th stretch of 30 (rows 120..160), one in the last (row 899).
        let mut errs = vec![0u8; 900];
        for e in errs.iter_mut().take(160).skip(120) {
            *e = 1;
        }
        errs[899] = 1;
        let level = |r: usize| [errs[..r.min(900)].iter().map(|e| *e as u32).sum::<u32>(), 0];
        let w = wide(&(0..900), &Sources { level_before: &level, match_before: &|_| 0, paint: &[], pinned: &[], markers: &[], keep: None });
        assert_eq!(w.level[4].0, rl::STEPS, "the cluster: the darkest");
        assert!(w.level[29].0 >= 1 && w.level[29].0 < w.level[4].0, "a lone error: pale, but there");
        assert_eq!(w.level[10].0, 0, "no error: nothing");
    }

    #[test]
    fn pinned_rules_and_markers_are_in_their_stretch() {
        // 600 rows, the rule at place 2 on rows 300..330 (the 15th stretch of 20 rows), a Marker on row 41.
        let mut paint = vec![0u8; 600];
        for p in paint.iter_mut().take(330).skip(300) {
            *p = 2;
        }
        let w = wide(&(0..600), &Sources { level_before: &none, match_before: &|_| 0, paint: &paint, pinned: &[2], markers: &[41], keep: None });
        assert!(w.highlight[15] > 0 && w.highlight[14] == 0 || w.highlight[14] > 0, "the rule's stretch has a step");
        assert!(w.highlight[0] == 0);
        assert!(w.marker[2], "row 41 of 600 is in the stretch 41 * 30 / 600 = 2");
        assert_eq!(w.marker.iter().filter(|m| **m).count(), 1);
        // Another rule's rows are not counted.
        let other = wide(&(0..600), &Sources { level_before: &none, match_before: &|_| 0, paint: &paint, pinned: &[1], markers: &[], keep: None });
        assert!(other.highlight.iter().all(|s| *s == 0));
    }

    #[test]
    fn the_narrow_picture_reads_only_the_rows_of_the_window() {
        let read = std::cell::RefCell::new(Vec::new());
        let rows = narrow(
            &(1_000_000..1_000_200),
            |r| {
                read.borrow_mut().push(r);
                (r % 2 == 0).then_some(0xFF8800)
            },
            |r| if r == 1_000_010 { 2 } else { 0 },
            |r| (r == 1_000_020).then_some(0x00AA00),
            |r| r == 1_000_030,
        );
        assert_eq!(rows.len(), 200);
        assert!(read.borrow().iter().all(|r| (1_000_000..1_000_200).contains(r)));
        assert_eq!(rows[10].level, 2);
        assert_eq!(rows[20].marker, Some(0x00AA00));
        assert!(rows[30].found && !rows[31].found);
        assert_eq!(rows[0].tint, Some(0xFF8800));
        assert_eq!(rows[1].tint, None, "a row no rule won is not tinted");
    }

    #[test]
    fn a_filter_limits_the_highlight_lane_to_its_rows() {
        // 600 rows, the pinned rule (place 2) on rows 300..330; the Filter lets through rows 300..310 only.
        let mut paint = vec![0u8; 600];
        for p in paint.iter_mut().take(330).skip(300) {
            *p = 2;
        }
        let all = wide(&(0..600), &Sources { level_before: &none, match_before: &|_| 0, paint: &paint, pinned: &[2], markers: &[], keep: None });
        let keep = |r: usize| (300..310).contains(&r);
        let some = wide(&(0..600), &Sources { level_before: &none, match_before: &|_| 0, paint: &paint, pinned: &[2], markers: &[], keep: Some(&keep) });
        assert!(all.highlight[16] > 0, "rows 320..340 hold the rule without a Filter");
        assert_eq!(some.highlight[16], 0, "the Filter does not let them through");
        assert_eq!(some.highlight[15], rl::STEPS, "the rows it lets through: the fullest stretch of the lane");
        let none_through = wide(&(0..600), &Sources { level_before: &none, match_before: &|_| 0, paint: &paint, pinned: &[2], markers: &[], keep: Some(&|_| false) });
        assert!(none_through.highlight.iter().all(|s| *s == 0));
    }

    #[test]
    fn the_first_error_of_a_window_is_found_by_halving() {
        // Errors on rows 300, 301 and 700 of a million rows.
        let errs = [300usize, 301, 700];
        let reads = std::cell::Cell::new(0u32);
        let before = |r: usize| {
            reads.set(reads.get() + 1);
            errs.iter().filter(|e| **e < r).count() as u32
        };
        assert_eq!(first_error(&(0..1_000_000), &before), Some(300));
        assert!(reads.get() < 50, "halving: {} reads", reads.get());
        assert_eq!(first_error(&(301..1_000_000), &before), Some(301), "the window's own first, not the file's");
        assert_eq!(first_error(&(302..1_000_000), &before), Some(700));
        assert_eq!(first_error(&(701..1_000_000), &before), None, "no error in the window");
        assert_eq!(first_error(&(0..300), &before), None, "the error on the edge is outside");
        assert_eq!(first_error(&(300..301), &before), Some(300), "a window of one row");
        assert_eq!(first_error(&(5..5), &before), None, "an empty window");
    }

    #[test]
    fn the_clock_is_hours_minutes_seconds_and_the_picture_stays_inside_the_ruler() {
        assert_eq!(clock(37_926_000_000), "10:32:06");
        assert_eq!(clock(0), "00:00:00");
        assert_eq!(clock(-1_000_000), "23:59:59");
        assert_eq!(box_top(0.0, 600.0), 0.0, "at the top: not above it");
        assert_eq!(box_top(600.0, 600.0), 600.0 - BOX_H, "at the bottom: not below it");
        assert_eq!(box_top(300.0, 600.0), 300.0 - BOX_H / 2.0);
        assert_eq!(box_top(10.0, 50.0), 0.0, "a ruler shorter than the picture");
    }
}
