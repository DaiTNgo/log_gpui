//! Moving through the Main View by its landmarks, and the Time Gap mark.
//!
//! Next / Previous Bookmark stop at the first line of each run of lines
//! with a Bookmark bar in the gutter (every Bookmarks list of the Log Space
//! counts: the gutter draws them together). Next / Previous Break stop at
//! the line right under a Break of a Live Log Space. Both act like Next
//! Error: from the current line, the line found shown, and at the end the
//! status bar says so (no wrap).
//!
//! A Time Gap is a thin rule along the top edge of a row, with a label such
//! as "+12.4 s" starting in the gutter, when the line comes more than the
//! Time Gap setting after the nearest line above it with a time of its own
//! (not a Late Line, which has no mark and is not measured from).
//! It is worked out while the row is drawn, from the Line Index: nothing is
//! kept per line. It is not a row: no number, no Match, never copied.

use crate::cmd_ctx::{Ctx, NO_LOG};
use crate::duration_fmt::format_duration;
use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;
use serde_json::Value;
use std::collections::BTreeMap;

/// How far up a row looks for the line it is measured from (a long stack
/// trace past this has no mark), so drawing stays cheap.
pub const GAP_LOOKBACK: usize = 256;

// ----- Bookmarks ----------------------------------------------------------------

/// The first line of the next (or previous) run of Bookmark lines from
/// `from`; `rows` are every Bookmark's lines, sorted or not. With no current
/// line, Next looks from the first line and Previous from the last.
pub fn bookmark_stop<'a>(rows: impl IntoIterator<Item = &'a [usize]>, from: Option<usize>, forward: bool) -> Option<usize> {
    let mut all: Vec<usize> = rows.into_iter().flatten().copied().collect();
    all.sort_unstable();
    all.dedup();
    let starts = all.iter().enumerate().filter(|&(i, &r)| i == 0 || all[i - 1] + 1 != r).map(|(_, &r)| r);
    if forward {
        let mut starts = starts;
        match from {
            Some(f) => starts.find(|&r| r > f),
            None => starts.next(),
        }
    } else {
        match from {
            Some(f) => starts.filter(|&r| r < f).last(),
            None => starts.last(),
        }
    }
}

/// Next (or Previous) Bookmark of the Log Space of the View of `cx` (shown or not).
pub fn jump_bookmark(cx: &Ctx, forward: bool) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let id = v.file.with_untracked(|f| f.as_ref().map(|f| f.key())).ok_or(NO_LOG)?;
    let from = v.selected.get_untracked();
    let found = cx.w.marks.kept.with_untracked(|k| bookmark_stop(k.bookmarks.iter().filter(|b| b.space == id).map(|b| b.rows.as_slice()), from, forward));
    Ok(match found {
        Some(n) => {
            cx.show_line(n);
            Value::Null
        }
        None => cx.note(format!("No Bookmark {} this line", if forward { "after" } else { "before" })),
    })
}

// ----- Breaks -------------------------------------------------------------------

/// The line under the next (or previous) Break from `from`: a key of
/// `breaks`. With no current line, Next looks from the first line and
/// Previous from the last.
pub fn break_stop<T>(breaks: &BTreeMap<usize, T>, from: Option<usize>, forward: bool) -> Option<usize> {
    match (forward, from) {
        (true, Some(f)) => breaks.range(f + 1..).next().map(|(&k, _)| k),
        (true, None) => breaks.keys().next().copied(),
        (false, Some(f)) => breaks.range(..f).next_back().map(|(&k, _)| k),
        (false, None) => breaks.keys().next_back().copied(),
    }
}

/// Whether the tab shows a Live Log Space (merged: its Breaks are drawn).
pub fn shows_live(w: Ws) -> bool {
    crate::live::shown(w).is_some_and(|(_, part, _)| part.is_none())
}

/// Next (or Previous) Break of the Live Log Space of the View of `cx`
/// (shown or not). The line under it is selected; its row holds the Break,
/// so the Break shows above it.
pub fn jump_break(cx: &Ctx, forward: bool) -> Result<Value, String> {
    let v = cx.tab_view()?;
    let (id, part) = v.file.with_untracked(|f| f.as_ref().map(|f| (f.id, f.part))).ok_or(NO_LOG)?;
    let from = v.selected.get_untracked();
    // Merged only: a file shown alone draws no Break.
    let found = cx.w.live.info.with_untracked(|m| m.get(&id).filter(|_| part.is_none()).and_then(|info| break_stop(&info.breaks, from, forward)));
    Ok(match found {
        Some(n) => {
            cx.show_line(n);
            Value::Null
        }
        None => cx.note(format!("No Break {} this line", if forward { "after" } else { "before" })),
    })
}

// ----- Time Gap -----------------------------------------------------------------

/// The label of a Time Gap between a line at `cur_us` and the line with a
/// time above it at `prev_us` (µs), or `None`: under or at `threshold_s`
/// seconds, zero or negative (clocks of two files apart), or the setting at 0.
/// `subsecond`: the file's times have a part under a second ("+12.4 s").
pub fn gap_label(prev_us: i64, cur_us: i64, threshold_s: u64, subsecond: bool) -> Option<String> {
    let ms = (cur_us - prev_us) / 1000;
    if threshold_s == 0 || ms <= 0 || ms as u64 <= threshold_s.saturating_mul(1000) {
        return None;
    }
    Some(format!("+{}", format_duration(ms, subsecond)))
}

/// Whether a time cell has a part under a second (`10:00:12.500`, `,500`).
pub fn has_subsecond(time: &str) -> bool {
    time.rsplit(':').next().is_some_and(|s| s.contains(['.', ',']))
}

/// The Time Gap label of row `n`, whose time cell is `time`: from the
/// nearest row above with a time of its own (Continuation Lines, Late Lines
/// and lines without a time passed over, at most [`GAP_LOOKBACK`] rows up).
/// A Late Line has no mark itself.
pub fn row_gap(sp: &SharedSpace, n: usize, time: &str, threshold_s: u64) -> Option<String> {
    if threshold_s == 0 || n == 0 {
        return None;
    }
    let (Some(cur), false) = sp.space.row_time(n)? else { return None };
    if sp.space.late(n).is_some() {
        return None;
    }
    let prev = (n.saturating_sub(GAP_LOOKBACK)..n).rev().find_map(|k| match sp.space.row_time(k) {
        Some((Some(t), false)) if sp.space.late(k).is_none() => Some(Some(t)),
        Some(_) => None,
        None => Some(None),
    })??;
    gap_label(prev, cur, threshold_s, has_subsecond(time))
}

/// The Time Gap mark: a 1 px rule along the row's top edge and its label
/// over it, starting in the gutter (it may run into the TIMESTAMP cell).
pub fn gap_mark(label: String, n: usize) -> View {
    view()
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .top(px(0.0))
        .h(px(1.0))
        .bg(rgb(pal::TRACK_OFF.get()))
        .label(format!("{label} since the line before"))
        .test_id(&format!("gap-{}", n + 1))
        .child(
            view()
                .absolute()
                .left(px(sp::XXL))
                .top(px(0.0))
                .px(px(sp::TINY))
                .bg(rgb(pal::BG.get()))
                .child(text(label).font_family(SANS).text_size(px(font::XS)).line_height(px(font::CAP)).text_color(rgb(pal::FAINT.get()))),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: i64 = 1_000_000;

    #[test]
    fn bookmark_stops_at_the_start_of_each_run() {
        let a: Vec<usize> = (240..=260).collect();
        let b = vec![900];
        let lists = || [a.as_slice(), b.as_slice()];
        assert_eq!(bookmark_stop(lists(), Some(100), true), Some(240));
        assert_eq!(bookmark_stop(lists(), Some(240), true), Some(900), "the whole run in one go");
        assert_eq!(bookmark_stop(lists(), Some(900), false), Some(240));
        assert_eq!(bookmark_stop(lists(), Some(250), false), Some(240), "inside a run: its start");
        assert_eq!(bookmark_stop(lists(), Some(900), true), None, "no wrap");
        assert_eq!(bookmark_stop(lists(), Some(240), false), None);
        assert_eq!(bookmark_stop(lists(), None, true), Some(240));
        assert_eq!(bookmark_stop(lists(), None, false), Some(900));
    }

    #[test]
    fn bookmarks_side_by_side_are_one_stop() {
        let a = vec![10, 11];
        let b = vec![12, 13];
        let c = vec![11, 20];
        assert_eq!(bookmark_stop([a.as_slice(), b.as_slice(), c.as_slice()], Some(0), true), Some(10));
        assert_eq!(bookmark_stop([a.as_slice(), b.as_slice(), c.as_slice()], Some(10), true), Some(20));
    }

    #[test]
    fn break_stop_is_the_line_under_the_break() {
        let breaks: BTreeMap<usize, &str> = [(5_000, "rotated"), (7_000, "connection lost")].into_iter().collect();
        assert_eq!(break_stop(&breaks, Some(1_200), true), Some(5_000));
        assert_eq!(break_stop(&breaks, Some(5_000), true), Some(7_000));
        assert_eq!(break_stop(&breaks, Some(7_000), true), None);
        assert_eq!(break_stop(&breaks, Some(5_000), false), None);
        assert_eq!(break_stop(&breaks, Some(9_000), false), Some(7_000));
        assert_eq!(break_stop(&breaks, None, true), Some(5_000));
        assert_eq!(break_stop(&breaks, None, false), Some(7_000));
    }

    #[test]
    fn gap_over_the_threshold_has_a_label() {
        let at = |h: i64, m: i64, s: i64, ms: i64| ((h * 3600 + m * 60 + s) * 1000 + ms) * 1000;
        assert_eq!(gap_label(at(10, 0, 0, 100), at(10, 0, 12, 500), 5, true).as_deref(), Some("+12.4 s"));
        assert_eq!(gap_label(at(10, 0, 0, 100), at(10, 0, 3, 0), 5, true), None, "under");
        assert_eq!(gap_label(0, 5 * S, 5, false), None, "at the threshold");
        assert_eq!(gap_label(0, 12 * S, 5, false).as_deref(), Some("+12 s"), "a file with whole seconds");
        assert_eq!(gap_label(0, 200 * S, 5, false).as_deref(), Some("+3 m 20 s"));
        assert_eq!(gap_label(0, 20 * S, 5, false).as_deref(), Some("+20 s"));
        assert_eq!(gap_label(0, 12 * S, 0, false), None, "0 turns it off");
        assert_eq!(gap_label(12 * S, 0, 5, false), None, "clocks apart");
        assert_eq!(gap_label(12 * S, 12 * S, 0, false), None);
        assert_eq!(gap_label(0, 12_400_000, 30, true), None, "a higher threshold");
    }

    #[test]
    fn subsecond_reads_the_time_cell() {
        assert!(has_subsecond("2026-12-08 10:00:12.500"));
        assert!(has_subsecond("10:00:12,5"));
        assert!(!has_subsecond("2026-12-08 10:00:12"));
        assert!(!has_subsecond("2026-12-08T10:00:12Z"));
    }

    /// A Received Log Space of two files, the text of `a` and of `b`, its
    /// rows the (file, line) pairs of `order`.
    fn received(a: &str, b: &str, order: &[(usize, usize)]) -> SharedSpace {
        use crate::space::{Reading, Space, SpaceFile};
        use log_core::index::view_rows::{ViewRows, pack};
        use log_core::space_view::ParsedFile;
        let files = vec![SpaceFile::read("a.log".into(), "h:/a".into(), ParsedFile::from_text(a)), SpaceFile::read("b.log".into(), "h:/b".into(), ParsedFile::from_text(b))];
        let rows = ViewRows::Merged(order.iter().map(|&(f, l)| pack(f, l)).collect::<Vec<_>>().into());
        SharedSpace { id: 1, space: std::sync::Arc::new(Space::of_arrival_with("r".into(), files, rows, Reading::default(), vec![None, None], 4, 2)), part: None }
    }

    #[test]
    fn a_late_line_has_no_gap_and_the_next_row_measures_from_the_line_above_it() {
        // Row 0 10:00:00 (a), row 1 09:59:58 (b, late), row 2 10:00:09 (a); threshold 5 s.
        let sp = received("2026-12-08 10:00:00 INFO a one\n2026-12-08 10:00:09 INFO a three\n", "2026-12-08 09:59:58 INFO b late\n", &[(0, 0), (1, 0), (0, 1)]);
        assert_eq!(sp.space.late(1), Some(2.0));
        assert_eq!(row_gap(&sp, 1, "2026-12-08 09:59:58", 5), None, "a Late Line has no mark");
        assert_eq!(row_gap(&sp, 2, "2026-12-08 10:00:09", 5).as_deref(), Some("+9 s"), "measured from row 0, not from the Late Line");
    }
}
