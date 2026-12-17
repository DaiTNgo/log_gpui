//! How long between lines: the Δt of a Line Selection (the status bar) and
//! the Time band of the Inspector (the current line against the line above
//! it, the line above of the same MODULE, of the same file, and the first
//! line or the last Break). Timestamps are read from the Line Index
//! (`Space::own_time`); a Continuation Line goes by its Parent Line's.
//! No nsh in here.

use crate::duration_fmt::format_duration;
use crate::space::Space;

/// How far back the Time band looks for a line of the same MODULE or file.
pub const LOOK_BACK: usize = 200_000;

/// A Line Selection up to this many rows is read on the spot; a bigger one
/// is read from its ends when that is enough (`selection_span_quick`), else
/// in the background.
pub const SCAN_NOW: usize = 20_000;

/// A length of time between two timestamps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub ms: i64,
    /// Either timestamp has parts of a second: the seconds get a decimal.
    pub subsecond: bool,
}

impl Span {
    /// From `from_us` to `to_us` (µs).
    pub fn between(from_us: i64, to_us: i64) -> Self {
        Span { ms: (to_us - from_us) / 1000, subsecond: from_us % 1_000_000 != 0 || to_us % 1_000_000 != 0 }
    }

    /// "2.4 s": as the status bar writes it, after "Δt".
    pub fn text(self) -> String {
        format_duration(self.ms, self.subsecond)
    }

    /// "+12 ms", "−300 ms": as the Time band writes it.
    pub fn signed(self) -> String {
        if self.ms < 0 { self.text() } else { format!("+{}", self.text()) }
    }
}

/// Row `n`'s timestamp as it goes by (its Parent Line's for a Continuation Line).
pub fn time_of(space: &Space, n: usize) -> Option<i64> {
    space.own_time(space.timed_row(n)?)
}

// ----- the Δt of a Line Selection ---------------------------------------------

/// Between the earliest and the latest timestamp of `rows` (min and max, so
/// rows far apart or files with clocks apart never give a negative); None
/// when none of them has a timestamp. Reads every row.
pub fn selection_span(space: &Space, rows: &[usize]) -> Option<Span> {
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for &r in rows {
        if let Some(t) = time_of(space, r) {
            lo = lo.min(t);
            hi = hi.max(t);
        }
    }
    (lo <= hi).then(|| Span::between(lo, hi))
}

/// The Δt of a Bookmark's card: between the earliest and the latest
/// timestamp of `rows`, when two lines of them or more have one (a
/// Continuation Line goes by its Parent Line's, so a Parent Line and its
/// Continuation Lines count once). None otherwise.
pub fn card_span(space: &Space, rows: &[usize]) -> Option<Span> {
    let mut timed: Vec<(usize, i64)> = rows.iter().filter_map(|&r| space.timed_row(r).and_then(|t| Some((t, space.own_time(t)?)))).collect();
    timed.sort_unstable();
    timed.dedup_by_key(|(t, _)| *t);
    if timed.len() < 2 {
        return None;
    }
    let lo = timed.iter().map(|(_, t)| *t).min()?;
    let hi = timed.iter().map(|(_, t)| *t).max()?;
    Some(Span::between(lo, hi))
}

/// `selection_span` without reading every row, when its ends are enough:
/// the rows are one run in a one-file view, so the first and the last timed
/// rows of the run stand for it. None when that is not so (read it all, in
/// the background); Some(None) when the run has no timestamp.
pub fn selection_span_quick(space: &Space, rows: &[usize]) -> Option<Option<Span>> {
    let (&first, &last) = (rows.first()?, rows.last()?);
    if space.is_merged() || last - first + 1 != rows.len() {
        return None;
    }
    let lo = (first..=last).find_map(|r| time_of(space, r));
    let hi = (first..=last).rev().find_map(|r| time_of(space, r));
    Some(match (lo, hi) {
        (Some(a), Some(b)) => Some(Span::between(a.min(b), a.max(b))),
        _ => None,
    })
}

// ----- the Time band ----------------------------------------------------------

/// What a look back for a row found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    At(usize),
    /// None above, up to the first row.
    Absent,
    /// None within the limit.
    TooFar,
}

/// Looks back from row `base` (not counting it), over at most `limit` rows,
/// for the nearest row with a timestamp of its own that `hit` takes
/// (Continuation Lines are passed over).
pub fn back(space: &Space, base: usize, limit: usize, mut hit: impl FnMut(usize) -> bool) -> Back {
    let stop = base.saturating_sub(limit);
    for r in (stop..base).rev() {
        if space.own_time(r).is_some() && hit(r) {
            return Back::At(r);
        }
    }
    if stop == 0 { Back::Absent } else { Back::TooFar }
}

/// What the looks back in the background found for a row of the band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looked {
    /// The line above of the same MODULE (Absent when the row has none).
    pub module: Back,
    /// The line above of the same file (Absent in a one-file view).
    pub file: Back,
}

/// The looks back for row `n` (by its timed row), over at most `limit` rows
/// each (blocking: lines are read again for their MODULE).
pub fn look(space: &Space, n: usize, limit: usize) -> Looked {
    let Some(base) = space.timed_row(n) else { return Looked { module: Back::Absent, file: Back::Absent } };
    let m = space.module_of(base);
    let module = if m.is_empty() { Back::Absent } else { back(space, base, limit, |r| space.module_of(r) == m) };
    let file = match space.at(base) {
        Some((f, _)) if space.is_merged() => back(space, base, limit, |r| space.at(r).is_some_and(|(g, _)| g == f)),
        _ => Back::Absent,
    };
    Looked { module, file }
}

/// The fourth row of the band: the first line (a Static Log Space), or the
/// last Break above (a Live one: the row drawn under it, if any).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    First,
    Break(Option<usize>),
}

/// Which row of the band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Prev,
    Module,
    File,
    First,
    Break,
}

impl Kind {
    pub fn test_id(self) -> &'static str {
        match self {
            Kind::Prev => "time-prev",
            Kind::Module => "time-module",
            Kind::File => "time-file",
            Kind::First => "time-first",
            Kind::Break => "time-break",
        }
    }
}

/// What a row of the band says after its label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The row it is measured from, and how long since.
    At(usize, Span),
    /// The look back is running: "…".
    Looking,
    /// Not found within the limit: "none nearby".
    NoneNearby,
    /// Nothing to measure from (no timestamp, no line above, no MODULE, no
    /// Break): "—". The row stays, so the band keeps its height.
    Nothing,
}

impl Mark {
    pub fn text(&self) -> String {
        match self {
            Mark::At(_, s) => s.signed(),
            Mark::Looking => "…".to_string(),
            Mark::NoneNearby => "none nearby".to_string(),
            Mark::Nothing => "—".to_string(),
        }
    }

    /// The row a press goes to.
    pub fn row(&self) -> Option<usize> {
        match self {
            Mark::At(r, _) => Some(*r),
            _ => None,
        }
    }
}

/// One row of the band.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Since {
    pub kind: Kind,
    pub label: String,
    pub mark: Mark,
}

/// The rows of row `n`'s Time band, in their fixed order: the same rows for
/// every line of a Log Space (Prev, Module, File on a merged view, then First
/// or Break), so moving the current line never moves the text under the band.
/// A row with nothing to measure from says "—" ([`Mark::Nothing`]).
/// `looked`: what the looks back found (None while they run).
pub fn band(space: &Space, n: usize, origin: Origin, looked: Option<Looked>) -> Vec<Since> {
    let base = space.timed_row(n);
    let t = base.and_then(|b| space.own_time(b));
    let at = |r: usize| match t {
        Some(t) => space.own_time(r).map_or(Mark::Nothing, |from| Mark::At(r, Span::between(from, t))),
        None => Mark::Nothing,
    };
    let found = |b: Option<Back>| match (t, b) {
        (None, _) => Mark::Nothing,
        (Some(_), None) => Mark::Looking,
        (Some(_), Some(Back::At(r))) => at(r),
        (Some(_), Some(Back::TooFar)) => Mark::NoneNearby,
        (Some(_), Some(Back::Absent)) => Mark::Nothing,
    };
    let mut out = Vec::new();
    let mut push = |kind: Kind, label: String, mark: Mark| out.push(Since { kind, label, mark });
    let prev = match base {
        Some(b) if t.is_some() => match back(space, b, LOOK_BACK, |_| true) {
            Back::At(r) => at(r),
            _ => Mark::Nothing,
        },
        _ => Mark::Nothing,
    };
    push(Kind::Prev, "Since previous line".into(), prev);
    let m = space.module_of(base.unwrap_or(n));
    let module_label = if m.is_empty() { "Since previous line of its module".to_string() } else { format!("Since previous {m} line") };
    push(Kind::Module, module_label, if m.is_empty() { Mark::Nothing } else { found(looked.map(|l| l.module)) });
    if space.is_merged() {
        push(Kind::File, "Since previous line of this file".into(), found(looked.map(|l| l.file)));
    }
    match origin {
        Origin::First => {
            let first = base.and_then(|b| (0..b).find(|&r| space.own_time(r).is_some()));
            push(Kind::First, "Since first line".into(), first.map_or(Mark::Nothing, at));
        }
        Origin::Break(b) => {
            let from = match (b, base) {
                (Some(b), Some(base)) if b <= base => (b..=base).find(|&r| space.own_time(r).is_some()),
                _ => None,
            };
            push(Kind::Break, "Since last Break".into(), from.map_or(Mark::Nothing, at));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::SpaceFile;
    use log_core::space_view::ParsedFile;

    fn space(files: &[(&str, &str)]) -> Space {
        let files = files.iter().map(|(name, text)| SpaceFile::read(name.to_string(), name.into(), ParsedFile::from_text(text))).collect();
        Space::of_read("s".into(), files, crate::space::Reading::default(), 4, 2)
    }

    const ONE: &str = "2026-12-08 10:00:00.000 INFO [DB] open\n\
2026-12-08 10:00:01.000 INFO [API] request\n\
2026-12-08 10:00:01.240 INFO [DB] query\n\
    at db.Pool.run\n\
2026-12-08 10:00:01.252 WARN [API] slow\n\
2026-12-08 10:14:32.100 INFO [DB] close\n";

    fn said(b: &[Since]) -> Vec<(String, String)> {
        b.iter().map(|s| (s.label.clone(), s.mark.text())).collect()
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn a_line_in_a_one_file_static_space() {
        let s = space(&[("api.log", ONE)]);
        let b = band(&s, 4, Origin::First, Some(look(&s, 4, LOOK_BACK)));
        assert_eq!(said(&b), pairs(&[("Since previous line", "+12 ms"), ("Since previous API line", "+252 ms"), ("Since first line", "+1.3 s")]));
        assert_eq!(b.iter().map(|s| s.mark.row()).collect::<Vec<_>>(), vec![Some(2), Some(1), Some(0)]);
        let b = band(&s, 5, Origin::First, Some(look(&s, 5, LOOK_BACK)));
        assert_eq!(said(&b), pairs(&[("Since previous line", "+14 m 30 s"), ("Since previous DB line", "+14 m 30 s"), ("Since first line", "+14 m 32 s")]));
    }

    #[test]
    fn the_first_line_has_nothing_to_measure_from() {
        let s = space(&[("api.log", ONE)]);
        let b = band(&s, 0, Origin::First, Some(look(&s, 0, LOOK_BACK)));
        assert_eq!(said(&b), pairs(&[("Since previous line", "—"), ("Since previous DB line", "—"), ("Since first line", "—")]), "the same rows, nothing measured");
        assert!(b.iter().all(|s| s.mark.row().is_none()));
    }

    #[test]
    fn a_continuation_line_goes_by_its_parent_line() {
        let s = space(&[("api.log", ONE)]);
        let looked = Some(look(&s, 3, LOOK_BACK));
        assert_eq!(band(&s, 3, Origin::First, looked), band(&s, 2, Origin::First, looked));
        assert_eq!(said(&band(&s, 3, Origin::First, looked))[0], ("Since previous line".to_string(), "+240 ms".to_string()));
    }

    #[test]
    fn no_timestamp_the_same_rows_with_nothing() {
        let s = space(&[("plain.log", "just text\nmore text\n")]);
        let b = band(&s, 1, Origin::First, None);
        assert_eq!(b.iter().map(|s| s.kind).collect::<Vec<_>>(), vec![Kind::Prev, Kind::Module, Kind::First]);
        assert!(b.iter().all(|s| s.mark == Mark::Nothing), "{b:?}");
    }

    #[test]
    fn looking_then_none_nearby() {
        let s = space(&[("api.log", ONE)]);
        let b = band(&s, 4, Origin::First, None);
        assert_eq!(b[1].mark, Mark::Looking);
        assert_eq!(b[1].mark.text(), "…");
        // DB above row 5 is 3 rows up: a limit of 2 does not reach it.
        let looked = look(&s, 5, 2);
        assert_eq!(looked.module, Back::TooFar);
        let b = band(&s, 5, Origin::First, Some(looked));
        assert_eq!((b[1].label.as_str(), b[1].mark.text(), b[1].mark.row()), ("Since previous DB line", "none nearby".to_string(), None));
    }

    #[test]
    fn many_files_add_of_this_file_and_no_module_no_module_row() {
        let api = "2026-12-08 10:00:00.000 INFO [API] a\n2026-12-08 10:00:03.000 INFO [API] b\n";
        let worker = "2026-12-08 10:00:01.000 INFO plain one\n2026-12-08 10:00:02.500 INFO plain two\n";
        let s = space(&[("api.log", api), ("worker.log", worker)]);
        // Rows: api a, worker one, worker two, api b.
        let b = band(&s, 3, Origin::First, Some(look(&s, 3, LOOK_BACK)));
        assert_eq!(
            said(&b),
            pairs(&[("Since previous line", "+500 ms"), ("Since previous API line", "+3 s"), ("Since previous line of this file", "+3 s"), ("Since first line", "+3 s")])
        );
        let b = band(&s, 2, Origin::First, Some(look(&s, 2, LOOK_BACK)));
        assert_eq!(b.iter().map(|s| s.kind).collect::<Vec<_>>(), vec![Kind::Prev, Kind::Module, Kind::File, Kind::First], "no MODULE: its row stays");
        assert_eq!(b[1].mark, Mark::Nothing);
        // The look back answering "absent" keeps the row: "…" becomes "—".
        let looking = band(&s, 0, Origin::First, None);
        let answered = band(&s, 0, Origin::First, Some(look(&s, 0, LOOK_BACK)));
        assert_eq!(looking.len(), answered.len());
        assert_eq!(looking[1].mark, Mark::Looking);
        assert_eq!(answered[1].mark, Mark::Nothing);
    }

    #[test]
    fn live_since_last_break_and_none_without_one() {
        let s = space(&[("app.log", ONE)]);
        let b = band(&s, 5, Origin::Break(Some(2)), Some(look(&s, 5, LOOK_BACK)));
        assert_eq!(b.last().map(|s| (s.kind, s.mark.text())), Some((Kind::Break, "+14 m 30 s".to_string())));
        assert!(!b.iter().any(|s| s.kind == Kind::First));
        let b = band(&s, 5, Origin::Break(None), Some(look(&s, 5, LOOK_BACK)));
        assert!(!b.iter().any(|s| s.kind == Kind::First));
        assert_eq!(b.last().map(|s| (s.kind, s.mark.clone())), Some((Kind::Break, Mark::Nothing)), "no Break: its row says —");
    }

    #[test]
    fn selection_span_runs_far_apart_continuations_and_none() {
        let s = space(&[("api.log", ONE)]);
        assert_eq!(selection_span(&s, &[1, 2]).map(Span::text), Some("240 ms".into()));
        assert_eq!(selection_span(&s, &[0, 5]).map(Span::text), Some("14 m 32 s".into()));
        // A Continuation Line counts as its Parent Line's time.
        assert_eq!(selection_span(&s, &[3, 4]).map(Span::text), Some("12 ms".into()));
        assert_eq!(selection_span_quick(&s, &[1, 2, 3, 4]), Some(selection_span(&s, &[1, 2, 3, 4])));
        assert_eq!(selection_span_quick(&s, &[1, 4]), None, "not one run");
        let plain = space(&[("plain.log", "just text\nmore text\n")]);
        assert_eq!(selection_span(&plain, &[0, 1]), None);
        assert_eq!(selection_span_quick(&plain, &[0, 1]), Some(None));
    }

    #[test]
    fn card_span_needs_two_timed_lines() {
        let s = space(&[("api.log", ONE)]);
        assert_eq!(card_span(&s, &[1, 4]).map(Span::text), Some("252 ms".into()));
        assert_eq!(card_span(&s, &[0, 5]).map(Span::text), Some("14 m 32 s".into()));
        assert_eq!(card_span(&s, &[2]), None, "one line");
        // A Parent Line and its Continuation Line are one time.
        assert_eq!(card_span(&s, &[2, 3]), None);
        assert_eq!(card_span(&s, &[3, 4]).map(Span::text), Some("12 ms".into()));
        let plain = space(&[("plain.log", "just text\nmore text\n")]);
        assert_eq!(card_span(&plain, &[0, 1]), None);
        let two = space(&[("t.log", "2026-12-08 10:00:12.500 INFO a\n2026-12-08 10:00:14.900 INFO b\n")]);
        assert_eq!(card_span(&two, &[0, 1]).map(Span::text), Some("2.4 s".into()));
    }

    #[test]
    fn a_later_line_above_gives_a_minus() {
        let s = Span::between(1_300_000, 1_000_000);
        assert_eq!(s.signed(), "\u{2212}300 ms");
        assert_eq!(Span::between(0, 12_000).signed(), "+12 ms");
    }

    #[test]
    fn a_late_line_is_measured_from_the_row_above_with_a_minus() {
        use log_core::index::view_rows::{ViewRows, pack};
        // Received: 10:00:00 (a), 09:59:58 (b, a Late Line), 10:00:09 (a).
        let files = vec![
            SpaceFile::read("a.log".into(), "a.log".into(), ParsedFile::from_text("2026-12-08 10:00:00 INFO a one\n2026-12-08 10:00:09 INFO a three\n")),
            SpaceFile::read("b.log".into(), "b.log".into(), ParsedFile::from_text("2026-12-08 09:59:58 INFO b late\n")),
        ];
        let rows = ViewRows::Merged(vec![pack(0, 0), pack(1, 0), pack(0, 1)].into());
        let s = Space::of_arrival_with("r".into(), files, rows, crate::space::Reading::default(), vec![None, None], 4, 2);
        assert_eq!(s.late(1), Some(2.0));
        let b = band(&s, 1, Origin::First, Some(look(&s, 1, LOOK_BACK)));
        assert_eq!(said(&b)[0], ("Since previous line".to_string(), "\u{2212}2 s".to_string()));
        assert_eq!(b[0].mark.row(), Some(0));
        // The next row compares with the row above it, the Late Line.
        let b = band(&s, 2, Origin::First, Some(look(&s, 2, LOOK_BACK)));
        assert_eq!(said(&b)[0], ("Since previous line".to_string(), "+11 s".to_string()));
    }
}
