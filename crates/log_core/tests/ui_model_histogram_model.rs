//! The Time Histogram view-model (task 3.5 of migrate-to-native-shell):
//! counted on a worker thread from the rows' times and levels, and a drag or
//! a click on it turns into a Time Range or a jump. Migrated from
//! `log_gpui/tests/time_histogram_test.rs`.
//!
//! The model runs on a `Toy` host that holds the rows as plain vectors and
//! implements `HistogramHost`; the host's side of drag-sets-the-Time-Range
//! (Filter narrows the Focus Pane, the click selects the row) goes through
//! ports that belong to other groups and is covered at join step J.
//!
//! Run with `cargo test -p log_core --features testing --test
//! ui_model_histogram_model`.
#![cfg(feature = "testing")]

use log_core::filter::{FilterPass, PassFrom};
use log_core::time_histogram::{self as th, CONTINUATION, NeedsRecount};
use log_core::ui_model::histogram::{self as hm, CountKey, CountSource, HistogramHost, HistogramModel, Refresh, Release, ViewFacts};
use log_core::ui_model::Cx;
use log_core::ui_model::testing::{TestApp, TestModel};
use log_core::workspace::log_space::{ImportSource, LogSpaceKind};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// 2026-10-19 10:00:00 UTC.
const TEN: f64 = 1_792_404_000.0;
const OTHER: u8 = 0;
const WARN: u8 = 1;
const ERROR: u8 = 2;

fn at(minute: f64) -> f64 {
    TEN + minute * 60.0
}

/// A host with the rows as vectors: each row's time (`NAN`: none) and class.
#[derive(Default)]
struct Toy {
    h: HistogramModel,
    times: Vec<f64>,
    classes: Vec<u8>,
    epoch: u64,
    pass: Option<Arc<Vec<usize>>>,
    matches: Arc<Vec<usize>>,
    shown: bool,
}

impl Toy {
    fn push(&mut self, time: f64, class: u8) {
        self.times.push(time);
        self.classes.push(class);
    }

    /// An hour of lines, one a minute: every fourth an ERROR with a stack
    /// line under it.
    fn hour() -> Toy {
        let mut toy = Toy { shown: true, ..Toy::default() };
        for m in 0..60 {
            let error = m % 4 == 1;
            toy.push(at(f64::from(m)), if error { ERROR } else { OTHER });
            if error {
                toy.push(at(f64::from(m)), CONTINUATION);
            }
        }
        toy
    }

    fn totals(&self) -> [u32; 3] {
        self.h.shown.counts.iter().fold([0; 3], |a, c| [a[0] + c[0], a[1] + c[1], a[2] + c[2]])
    }

    fn sum(&self) -> u32 {
        self.totals().iter().sum()
    }

    fn anchor_day(&self) -> f64 {
        (self.times[0] / 86_400.0).floor() * 86_400.0
    }
}

impl TestModel for Toy {
    fn open(_dir: &Path, _cx: &mut Cx<Self>) -> Self {
        Toy { shown: true, ..Toy::default() }
    }

    fn create_log_space(&mut self, _: &str, _: LogSpaceKind, _: &[ImportSource], _: &mut Cx<Self>) {}

    fn set_warm_tab_budget_mb(&mut self, _: usize) {}
}

impl HistogramHost for Toy {
    fn histogram_mut(&mut self) -> &mut HistogramModel {
        &mut self.h
    }

    fn histogram_view(&self) -> Option<ViewFacts> {
        let mut timed = self.times.iter().copied().filter(|t| !t.is_nan());
        let first = timed.next()?;
        let last = self.times.iter().copied().filter(|t| !t.is_nan()).last().unwrap_or(first);
        if !self.shown {
            return None;
        }
        let key = |l: &Arc<Vec<usize>>| (Arc::as_ptr(l) as usize, l.len());
        Some(ViewFacts {
            span: Some(hm::view_span(first, last, &[])),
            target: None,
            rows_epoch: self.epoch,
            rows: self.times.len(),
            pass: self.pass.as_ref().map(key),
            matches: key(&self.matches),
        })
    }

    fn rows_epoch(&self) -> u64 {
        self.epoch
    }

    fn count_source(&self, rebuild: bool) -> CountSource {
        let classes = rebuild.then(|| self.classes.clone());
        CountSource {
            times: Box::new(self.times.clone()),
            rebuild_classes: Box::new(move || classes.unwrap_or_default()),
            pass: self.pass.clone().map(FilterPass::Rows),
            matches: self.matches.clone(),
        }
    }

    fn added_classes(&self, rows: Range<usize>) -> Vec<u8> {
        self.classes[rows].to_vec()
    }

    fn append_counts(&mut self, key: CountKey, from: usize, added: Vec<u8>, now: Instant) -> Result<(), NeedsRecount> {
        let pass = self.pass.as_ref().map(|p| PassFrom::Rows(&p[p.partition_point(|&r| r < from)..]));
        let matches = &self.matches[self.matches.partition_point(|&r| r < from)..];
        self.h.add_rows(key, from, added, &self.times, pass, matches, now)
    }
}

fn open(toy: Toy) -> TestApp<Toy> {
    let mut app = TestApp::<Toy>::open();
    app.model = toy;
    app.run(|m, cx| hm::refresh(m, cx));
    app
}

#[test]
fn counts_parent_lines_by_level_on_the_views_span() {
    let mut app = open(Toy::hour());
    let axis = app.model.h.axis.as_ref().expect("an axis");
    assert_eq!(axis.full, TEN..TEN + 59.0 * 60.0);
    // Stack lines are not counted: 15 ERROR lines, 45 others.
    assert_eq!(app.model.totals(), [45, 0, 15]);
    assert_eq!(app.model.h.shown.untimed, 0);
    assert!(app.model.h.shown.filtered.is_none());
    assert!(app.take_dirty(), "the counts are drawn");

    // Filter: ERROR only. The columns keep every line, the solid part the ERRORs.
    app.model.pass = Some(Arc::new((0..app.model.times.len()).filter(|&r| app.model.classes[r] == ERROR).collect()));
    app.run(|m, cx| hm::refresh(m, cx));
    let filtered = app.model.h.shown.filtered.as_ref().expect("Filter counts");
    let sum = filtered.iter().fold([0; 3], |a, c| [a[0] + c[0], a[1] + c[1], a[2] + c[2]]);
    assert_eq!(sum, [0, 0, 15]);
    assert_eq!(app.model.totals(), [45, 0, 15]);
}

#[test]
fn a_drag_sets_the_time_range() {
    let mut app = open(Toy::hour());
    let h = &mut app.model.h;
    let edge = h.edge_span(4.0, 800.0);

    // Drag from 10:30 to 10:35: nothing narrows until it is let go.
    h.mouse_down(at(30.0), 100.0, edge, None);
    assert!(matches!(h.drag, Some(hm::HistogramDrag::Pressed { .. })));
    h.mouse_drag(at(35.0), 200.0, None);
    assert!(matches!(h.drag, Some(hm::HistogramDrag::Select { .. })));
    let preview = h.drag_preview().expect("a band to draw");
    assert_eq!(preview, (at(30.0), at(35.0)));
    let Release::SetRange(from, to) = h.mouse_up(false) else { panic!("a drag sets the range") };
    assert_eq!((from, to), (at(30.0), at(35.0)));
    assert!(h.drag.is_none());
    let anchor = app.model.anchor_day();
    let (from_text, to_text) = app.model.h.time_range_texts(to, from, anchor);
    assert_eq!((from_text.as_str(), to_text.as_str()), ("10:30:00", "10:35:00"), "as typed, whichever way it was dragged");

    // Drag the right edge to 10:40.
    let range = Some((Some(at(30.0)), Some(at(35.0))));
    let h = &mut app.model.h;
    h.mouse_down(at(35.0), 200.0, edge, range);
    assert!(matches!(h.drag, Some(hm::HistogramDrag::Edge { .. })));
    h.mouse_drag(at(40.0), 260.0, range);
    assert_eq!(h.mouse_up(true), Release::SetRange(at(30.0), at(40.0)));

    // Press inside the range and drag: the whole range moves.
    h.mouse_down(at(32.0), 120.0, edge, range);
    h.mouse_drag(at(34.0), 160.0, range);
    assert!(matches!(h.drag, Some(hm::HistogramDrag::Move { .. })));
    assert_eq!(h.mouse_up(true), Release::SetRange(at(32.0), at(37.0)));
}

#[test]
fn a_click_jumps_to_its_column_or_clears_the_range() {
    let mut app = open(Toy::hour());
    let h = &mut app.model.h;
    let edge = h.edge_span(4.0, 800.0);
    let range = Some((Some(at(30.0)), Some(at(45.0))));

    // A click inside the range jumps to its column (the range is kept).
    h.mouse_down(at(33.0) + 0.5, 150.0, edge, range);
    h.mouse_drag(at(33.0) + 0.5, 151.0, range);
    let Release::Jump(start) = h.mouse_up(true) else { panic!("a click jumps") };
    let row = th::first_row_at(&app.model.times, start, true).expect("a row");
    assert_eq!(app.model.times[row], at(33.0), "the first row of the column of 10:33:00");

    // A click outside the range clears it.
    let h = &mut app.model.h;
    h.mouse_down(at(5.0), 20.0, edge, range);
    assert_eq!(h.mouse_up(true), Release::ClearRange);

    // With no range a click anywhere jumps.
    h.mouse_down(at(5.0), 20.0, edge, None);
    assert!(matches!(h.mouse_up(false), Release::Jump(_)));
    assert_eq!(h.mouse_up(false), Release::Nothing, "nothing under way");
}

#[test]
fn zoom_changes_the_axis_only() {
    let mut app = open(Toy::hour());
    let (pass, matches) = (app.model.pass.clone(), app.model.matches.clone());
    app.run(|m, cx| {
        m.h.set_visible(at(20.0)..at(50.0));
        hm::refresh(m, cx);
        cx.notify();
    });
    let axis = app.model.h.axis.as_ref().unwrap();
    assert_eq!(axis.visible, at(20.0)..at(50.0));
    assert!(!axis.shows_all());
    // Only the lines from 10:20 to 10:50 are on the columns now.
    assert_eq!(app.model.sum(), 31);
    assert_eq!((app.model.pass.clone(), app.model.matches.clone()), (pass, matches));
    app.run(|m, cx| {
        m.h.show_all();
        hm::refresh(m, cx);
    });
    assert!(app.model.h.axis.as_ref().unwrap().shows_all());
    assert_eq!(app.model.sum(), 45 + 15);
}

#[test]
fn zoom_around_a_time_keeps_it_in_view() {
    let mut app = open(Toy::hour());
    let before = app.model.h.axis.as_ref().unwrap().visible.clone();
    app.model.h.zoom(at(30.0), 0.5);
    let after = app.model.h.axis.as_ref().unwrap().visible.clone();
    assert!(after.end - after.start < before.end - before.start);
    assert!(after.contains(&at(30.0)));
}

#[test]
fn no_histogram_without_times_or_when_turned_off() {
    // No line with a time: no axis, nothing counted.
    let mut untimed = Toy { shown: true, ..Toy::default() };
    for _ in 0..20 {
        untimed.push(f64::NAN, OTHER);
    }
    let mut app = open(untimed);
    assert!(app.model.h.axis.is_none());

    // Turned off: refresh leaves the model as it was.
    let mut toy = Toy::hour();
    toy.shown = false;
    let mut app2 = open(toy);
    assert!(app2.model.h.axis.is_none());
    app2.model.shown = true;
    app2.run(|m, cx| hm::refresh(m, cx));
    assert!(app2.model.h.axis.is_some(), "on again: counted");
    app.run(|m, cx| hm::refresh(m, cx));
    assert!(app.model.h.axis.is_none());
}

#[test]
fn live_lines_are_added_to_the_columns() {
    let line = |i: usize| (i as f64 * 2.0 + TEN, [OTHER, ERROR, WARN, OTHER, OTHER][i % 5]);
    let mut toy = Toy { shown: true, ..Toy::default() };
    for i in 0..200 {
        let (t, c) = line(i);
        toy.push(t, c);
    }
    let mut app = open(toy);
    assert_eq!(app.model.sum(), 200);

    let send = |app: &mut TestApp<Toy>, range: Range<usize>| {
        app.run(|m, cx| {
            for i in range {
                let (t, c) = line(i);
                m.push(t, c);
            }
            hm::refresh(m, cx);
        });
    };

    // Past the end of the axis: it grows, with room for the next lines.
    send(&mut app, 200..210);
    let full = app.model.h.axis.as_ref().unwrap().full.clone();
    assert_eq!(app.model.sum(), 210);

    // Within that room: added to the columns, at most twice a second.
    send(&mut app, 210..220);
    assert_eq!(app.model.sum(), 220);
    assert_eq!(app.model.h.axis.as_ref().unwrap().full, full, "the axis stayed");

    // Lines right after are held back until the half second is over.
    send(&mut app, 220..225);
    assert_eq!(app.model.sum(), 220, "not yet");
    assert_eq!(app.pending_timers(), 1, "a redraw is waiting");
    send(&mut app, 225..230);
    assert_eq!(app.pending_timers(), 1, "one wait is enough");
    app.advance(Duration::from_millis(100));
    assert_eq!(app.model.sum(), 220);
    app.advance(Duration::from_millis(500));
    assert_eq!(app.model.sum(), 230);
    assert!(app.take_dirty());

    let levels = app.model.totals();
    // ERROR every fifth line, WARN every fifth.
    assert_eq!((levels[1], levels[2]), (46, 46));
}

#[test]
fn rows_that_left_the_view_are_counted_again() {
    let mut app = open(Toy::hour());
    // The rows changed other than at the end: a new epoch, one line fewer.
    app.run(|m, cx| {
        m.epoch += 1;
        m.times.remove(0);
        m.classes.remove(0);
        hm::refresh(m, cx);
    });
    assert_eq!(app.model.sum(), 59);
}

#[test]
fn a_count_that_came_after_a_newer_one_is_dropped() {
    let mut toy = Toy::hour();
    toy.shown = true;
    // Two counts asked for before either is shown: only the newest shows.
    let mut app = TestApp::<Toy>::open();
    app.model = toy;
    let facts = app.model.histogram_view().unwrap();
    let h = &mut app.model.h;
    let Refresh::Recount(key) = h.refresh(&facts) else { panic!("a first count") };
    let epoch = facts.rows_epoch;
    let source = |m: &Toy| m.count_source(true);
    let job1 = {
        let s = source(&Toy::hour());
        h.begin_recount(key.clone(), epoch, s).unwrap()
    };
    let job2 = {
        let s = source(&Toy::hour());
        h.begin_recount(key, epoch, s).unwrap()
    };
    let (done1, done2) = (job1.run(), job2.run());
    assert!(matches!(h.counted(done2, epoch), hm::Counting::Shown { refresh: true }));
    assert!(matches!(h.counted(done1, epoch), hm::Counting::Dropped));
}

#[test]
fn lines_of_one_instant_get_a_thin_column() {
    let mut toy = Toy { shown: true, ..Toy::default() };
    // 2026-07-08 11:04:07.312, five lines.
    let instant = 1_783_508_647.312;
    for class in [OTHER, OTHER, OTHER, WARN, ERROR] {
        toy.push(instant, class);
    }
    let app = open(toy);
    let axis = app.model.h.axis.as_ref().expect("an axis");
    assert_eq!(axis.full.end - axis.full.start, 60.0, "a minute around the instant");
    let counts = &app.model.h.shown.counts;
    assert!(counts.len() > 1);
    assert_eq!(counts.iter().filter(|c| c.iter().sum::<u32>() > 0).count(), 1, "one column holds them all");
    assert_eq!(app.model.sum(), 5);
}

#[test]
fn lines_with_no_time_are_counted_apart_and_can_be_jumped_to() {
    let mut toy = Toy::hour();
    toy.push(f64::NAN, OTHER);
    toy.push(f64::NAN, OTHER);
    let first_untimed = toy.times.len() - 2;
    let app = open(toy);
    assert_eq!(app.model.h.shown.untimed, 2);
    assert_eq!(app.model.h.first_untimed(), Some(first_untimed));
    assert_eq!(app.model.sum(), 60);
}

#[test]
fn hover_and_fractions_give_a_custom_draw_what_it_needs() {
    let mut app = open(Toy::hour());
    let h = &mut app.model.h;
    let visible = h.axis.as_ref().unwrap().visible.clone();
    // Pixel to time and back, as fractions of the strip.
    assert_eq!(h.time_at_fraction(0.0), Some(visible.start));
    assert_eq!(h.time_at_fraction(1.5), Some(visible.end), "clamped");
    let mid = h.time_at_fraction(0.5).unwrap();
    assert!((h.fraction_of(mid).unwrap() - 0.5).abs() < 1e-6);
    // A tooltip for the column under the pointer.
    assert!(h.hover_column().is_none());
    h.set_hover(Some(h.fraction_of(at(1.0) + 1.0).unwrap()));
    let column = h.hover_column().expect("a column");
    assert!(column.start <= at(1.0) + 1.0 && at(1.0) + 1.0 < column.end);
    assert_eq!(column.counts.iter().sum::<u32>(), 1, "the ERROR of 10:01");
    assert_eq!(column.counts[2], 1);
    h.set_hover(None);
    assert!(h.hover_column().is_none());
    // The strip's width follows its drawing; a change asks for a refresh.
    assert!(h.set_width(400.0));
    assert!(!h.set_width(400.0));
    assert_eq!(h.width(), 400.0);
}

#[test]
fn folding_toggles_without_touching_the_counts() {
    let mut app = open(Toy::hour());
    let before = app.model.h.shown.clone();
    app.run(|m, cx| {
        m.h.toggle_collapsed();
        cx.notify();
    });
    assert!(app.model.h.collapsed);
    assert!(Arc::ptr_eq(&before, &app.model.h.shown));
    app.model.h.toggle_collapsed();
    assert!(!app.model.h.collapsed);
}
