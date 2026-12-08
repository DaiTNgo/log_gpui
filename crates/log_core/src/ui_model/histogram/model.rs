//! The Time Histogram of the open view as a plain view-model: its axis, its
//! counts, the drag under way. No UI framework in it.
//!
//! Every path that changes what the histogram counts (rows, Filter, the
//! Matches, the Focus Tab's lines, the axis) ends in a refresh, which
//! compares what the last count was for with what there is now: rows only
//! added at the end are added to the columns, anything else is counted again
//! on a worker thread. The model decides ([`HistogramModel::refresh`]); the
//! host does the reading and the scheduling (see `glue`).

use crate::filter::{FilterPass, PassFrom};
use crate::time_histogram::{self as th, Buckets, Grid, RowFacts, RowTimes, TimeAxis};
use crate::workspace::working_set::TabTarget;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Lines arriving redraw the histogram at most this often.
pub const APPEND_EVERY: Duration = Duration::from_millis(500);

/// Width assumed before the histogram was first drawn.
pub const DEFAULT_WIDTH: f32 = 800.0;

/// What a drag must move by (pixels) before it is not a click.
const CLICK_SLOP_PX: f32 = 3.0;

/// What a count was for: when it differs from what there is now, count again.
#[derive(Debug, Clone, PartialEq)]
pub struct CountKey {
    pub rows_epoch: u64,
    pub rows: usize,
    /// The Filter result (its list and length), with a Filter in effect.
    pub pass: Option<(usize, usize)>,
    /// The Matches' list and length.
    pub matches: (usize, usize),
    pub grid: Grid,
    pub full: Range<f64>,
}

impl CountKey {
    /// Whether `self` only has more rows than `before`, added at the end,
    /// with the same lists grown in place.
    pub fn only_appended_to(&self, before: &CountKey) -> bool {
        self.rows_epoch == before.rows_epoch
            && self.rows > before.rows
            && self.grid == before.grid
            && self.full == before.full
            && self.matches.0 == before.matches.0
            && self.matches.1 >= before.matches.1
            && match (self.pass, before.pass) {
                (Some(now), Some(then)) => now.0 == then.0 && now.1 >= then.1,
                (None, None) => true,
                _ => false,
            }
    }
}

/// A drag on the histogram, in times on the axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HistogramDrag {
    /// Pressed, not moved yet: a click unless it moves.
    Pressed { at: f64, x: f32, inside_range: bool },
    /// Choosing a new Time Range.
    Select { from: f64, to: f64 },
    /// Moving one edge of the Time Range; the other stays.
    Edge { fixed: f64, moving: f64 },
    /// Moving the whole Time Range by the distance from `grab`.
    Move { range: (f64, f64), grab: f64, now: f64 },
}

/// The Time Range as times, an open end `None`; `None` with no Time Range.
pub type TimeRange = Option<(Option<f64>, Option<f64>)>;

/// What letting go of the mouse does, for the host to apply (through the
/// Filter and Go to, which this group does not own).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Release {
    Nothing,
    /// Set the Time Range to `from..to` (whole columns).
    SetRange(f64, f64),
    /// A click outside the Time Range: clear it.
    ClearRange,
    /// A click: jump to the first row at or after this time.
    Jump(f64),
}

/// What the host tells a refresh about the open view.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewFacts {
    /// The span of the view's times, and while files are read, how far they
    /// are (`view_span`).
    pub span: Option<(Range<f64>, Option<f64>)>,
    /// The tab the axis is for: another tab starts from its own whole span.
    pub target: Option<TabTarget>,
    pub rows_epoch: u64,
    pub rows: usize,
    pub pass: Option<(usize, usize)>,
    pub matches: (usize, usize),
}

/// The span of the view's times from the first and last, and while files
/// are read (`reading`: the percent each is read), the span the whole is
/// guessed to reach.
pub fn view_span(first: f64, last: f64, reading: &[u8]) -> (Range<f64>, Option<f64>) {
    if reading.is_empty() {
        return (th::pad_span(first..last), None);
    }
    let percent = (reading.iter().map(|&p| u32::from(p)).sum::<u32>() / reading.len() as u32).clamp(1, 100);
    let end = first + (last - first) * 100.0 / f64::from(percent);
    (th::pad_span(first..end.max(last)), Some(last))
}

/// The class of every row of `rows`, from the files' line metadata: each
/// file is locked once for the whole pass.
pub fn build_classes(rows: &crate::index::view_rows::ViewRows, files: &[Option<Arc<crate::index::file::IndexedFile>>]) -> Vec<u8> {
    let guards: Vec<_> = files.iter().map(|f| f.as_ref().map(|f| f.indexed.data.read_recursive())).collect();
    rows.iter()
        .map(|packed| {
            let (file, pos) = crate::index::view_rows::unpack(packed);
            match guards.get(file).and_then(|g| g.as_ref()).and_then(|d| d.file.meta.get(pos)) {
                Some(m) => th::class_of(Some(m.level()), m.parent_dist > 0),
                None => th::class_of(None, false),
            }
        })
        .collect()
}

/// What a refresh decided.
#[derive(Debug, Clone, PartialEq)]
pub enum Refresh {
    /// Nothing to do: the counts are up to date (or being counted).
    Idle,
    /// Count everything again for the key.
    Recount(CountKey),
    /// Rows were added after those counted: see `append_step`.
    Append { counted: CountKey, key: CountKey },
}

/// What to do about rows added at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppendStep {
    /// Too soon after the last: refresh again after this long.
    Wait(Duration),
    /// Too soon, and a later refresh is already waiting.
    Pending,
    /// The classes are not those of the rows counted: count again.
    Recount,
    /// Count the rows from this one on.
    Add { from: usize },
}

/// Where the counts of a recount read the rows' times (on a worker thread).
pub trait ViewTimes: Send {
    fn with_times(&self, f: &mut dyn FnMut(&dyn RowTimes));
}

impl ViewTimes for Vec<f64> {
    fn with_times(&self, f: &mut dyn FnMut(&dyn RowTimes)) {
        f(self)
    }
}

/// The view's times as its Filter Index answers them.
pub struct IndexTimes {
    pub index: crate::filter_index::ViewIndex,
    pub rows: crate::index::view_rows::ViewRows,
}

impl ViewTimes for IndexTimes {
    fn with_times(&self, f: &mut dyn FnMut(&dyn RowTimes)) {
        f(&self.index.read(&self.rows))
    }
}

/// What a recount reads, taken from the host.
pub struct CountSource {
    pub times: Box<dyn ViewTimes>,
    /// Builds the class of every row, when those kept are not for the rows.
    pub rebuild_classes: Box<dyn FnOnce() -> Vec<u8> + Send>,
    pub pass: Option<FilterPass>,
    pub matches: Arc<crate::row_set::RowSet>,
}

/// A count to run on a worker thread: `run` it, then hand the result to
/// `HistogramModel::counted`.
pub struct RecountJob {
    generation: u64,
    epoch: u64,
    key: CountKey,
    axis: TimeAxis,
    classes: Option<Arc<Vec<u8>>>,
    source: CountSource,
}

/// The result of a `RecountJob`.
pub struct Counted {
    generation: u64,
    epoch: u64,
    key: CountKey,
    classes: Arc<Vec<u8>>,
    shown: Buckets,
}

impl RecountJob {
    pub fn run(self) -> Counted {
        let RecountJob { generation, epoch, key, axis, classes, source } = self;
        let classes = classes.unwrap_or_else(|| Arc::new((source.rebuild_classes)()));
        let mut shown = None;
        source.times.with_times(&mut |ts| {
            let facts = RowFacts { ts, class: &classes };
            shown = Some(th::count_buckets(facts, &axis, source.pass.as_ref().map(|p| p.from_row(0)), source.matches.iter()));
        });
        Counted { generation, epoch, key, classes, shown: shown.expect("with_times calls f") }
    }
}

/// What a finished count did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counting {
    /// Stale: not shown.
    Dropped,
    /// Shown; `refresh` again for rows that came while counting.
    Shown { refresh: bool },
}

/// One column under the pointer, for a tooltip.
#[derive(Debug, Clone, PartialEq)]
pub struct HoverColumn {
    pub index: usize,
    pub start: f64,
    pub end: f64,
    /// Parent Lines by class: other, warn, error.
    pub counts: [u32; 3],
    /// Of those, the ones passing the Filter.
    pub filtered: Option<[u32; 3]>,
    pub matched: bool,
}

/// The Time Histogram of the open view.
#[derive(Debug, Clone)]
pub struct HistogramModel {
    /// The axis of the view, shared by its histogram and the Focus Pane's.
    pub axis: Option<TimeAxis>,
    /// The tab the axis is for.
    axis_for: Option<TabTarget>,
    /// The counts of the view's rows.
    pub shown: Arc<Buckets>,
    /// Each row's class (`time_histogram::class_of`), built with the counts.
    classes: Arc<Vec<u8>>,
    /// `rows_epoch` the classes are for.
    classes_epoch: Option<u64>,
    /// What the shown counts are for, and what the count under way is for.
    counted: Option<CountKey>,
    asked: Option<CountKey>,
    /// The newest count asked for, and the newest shown.
    generation: u64,
    applied: u64,
    /// When appended lines were last added, and whether a later redraw is
    /// waiting.
    appended_at: Option<Instant>,
    append_waiting: bool,
    /// Width of the strip's axis in pixels (0 before it was first drawn).
    width: f32,
    /// While files are read: the time the read lines reach. The axis after
    /// it is drawn dim.
    pub indexed_to: Option<f64>,
    pub drag: Option<HistogramDrag>,
    /// The strip is folded to its thin form.
    pub collapsed: bool,
    /// The pointer over the strip, as a fraction of its width (0..=1).
    pub hover: Option<f32>,
}

impl Default for HistogramModel {
    fn default() -> Self {
        Self {
            axis: None,
            axis_for: None,
            shown: Arc::default(),
            classes: Arc::default(),
            classes_epoch: None,
            counted: None,
            asked: None,
            generation: 0,
            applied: 0,
            appended_at: None,
            append_waiting: false,
            width: 0.0,
            indexed_to: None,
            drag: None,
            collapsed: false,
            hover: None,
        }
    }
}

impl HistogramModel {
    /// The width counts are made for.
    pub fn width(&self) -> f32 {
        if self.width > 0.0 { self.width } else { DEFAULT_WIDTH }
    }

    /// The strip was drawn `width` pixels wide. `true` if that changed: the
    /// step follows the width, so `refresh` again.
    pub fn set_width(&mut self, width: f32) -> bool {
        let changed = (self.width - width).abs() > f32::EPSILON;
        self.width = width;
        changed
    }

    /// Bring the axis up to date with the view and decide what to do about
    /// the counts. Cheap when nothing changed.
    pub fn refresh(&mut self, v: &ViewFacts) -> Refresh {
        let Some((span, indexed_to)) = v.span.clone() else { return Refresh::Idle };
        self.indexed_to = indexed_to;
        let width = self.width();
        let axis = match self.axis.take() {
            Some(mut axis) if self.axis_for == v.target => {
                if span.start < axis.full.start || span.end > axis.full.end {
                    let shows_all = axis.shows_all();
                    let grown = th::grow_full(&th::grow_full(&axis.full, span.start), span.end);
                    // While reading, the axis is the estimate itself.
                    axis.full = if indexed_to.is_some() { span.start.min(grown.start)..span.end } else { grown };
                    let visible = if shows_all { axis.full.clone() } else { axis.visible.clone() };
                    axis.set_visible(visible, width);
                } else if th::Step::for_width(&axis.visible, width) != axis.step {
                    let visible = axis.visible.clone();
                    axis.set_visible(visible, width);
                }
                axis
            }
            _ => {
                self.axis_for = v.target.clone();
                self.counted = None;
                self.asked = None;
                self.drag = None;
                TimeAxis::new(span, width)
            }
        };
        let key = CountKey {
            rows_epoch: v.rows_epoch,
            rows: v.rows,
            pass: v.pass,
            matches: v.matches,
            grid: axis.grid(),
            full: axis.full.clone(),
        };
        self.axis = Some(axis);
        if self.asked.as_ref() == Some(&key) {
            return Refresh::Idle;
        }
        if let Some(counted) = self.counted.clone().filter(|c| key.only_appended_to(c)) {
            if self.asked.as_ref() == Some(&counted) {
                return Refresh::Append { counted, key };
            }
        }
        Refresh::Recount(key)
    }

    /// Rows were added after those counted (`counted`): at most twice a
    /// second.
    pub fn append_step(&mut self, counted: &CountKey, rows_epoch: u64, now: Instant) -> AppendStep {
        if let Some(at) = self.appended_at.filter(|at| now.duration_since(*at) < APPEND_EVERY) {
            if self.append_waiting {
                return AppendStep::Pending;
            }
            self.append_waiting = true;
            return AppendStep::Wait(APPEND_EVERY - now.duration_since(at));
        }
        if self.classes.len() != counted.rows || self.classes_epoch != Some(rows_epoch) {
            return AppendStep::Recount;
        }
        AppendStep::Add { from: counted.rows }
    }

    /// The wait of `AppendStep::Wait` is over.
    pub fn waited(&mut self) {
        self.append_waiting = false;
    }

    /// Add the rows `from..key.rows` to the columns. `added` are their
    /// classes; `times`, `pass` (from `from` on) and `matches` (from `from`
    /// on) are as of now. `Err` when one falls outside the axis: count again.
    #[allow(clippy::too_many_arguments)]
    pub fn add_rows(
        &mut self,
        key: CountKey,
        from: usize,
        added: Vec<u8>,
        times: &dyn RowTimes,
        pass: Option<PassFrom<'_>>,
        matches: impl IntoIterator<Item = usize>,
        now: Instant,
    ) -> Result<(), th::NeedsRecount> {
        Arc::make_mut(&mut self.classes).extend(added);
        let Some(axis) = self.axis.as_ref() else { return Ok(()) };
        let facts = RowFacts { ts: times, class: &self.classes };
        Arc::make_mut(&mut self.shown).append(facts, axis, from, pass, matches)?;
        self.appended_at = Some(now);
        self.counted = Some(key.clone());
        self.asked = Some(key);
        Ok(())
    }

    /// Whether a count for `key` has to build the rows' classes again (the
    /// rows changed other than at the end).
    pub fn needs_classes(&self, key: &CountKey, rows_epoch: u64) -> bool {
        !(self.classes_epoch == Some(rows_epoch) && self.classes.len() == key.rows)
    }

    /// Ask for a count of everything for `key`; a count asked for after it
    /// makes its result stale. `source` is for `needs_classes`. `None`
    /// without an axis.
    pub fn begin_recount(&mut self, key: CountKey, rows_epoch: u64, source: CountSource) -> Option<RecountJob> {
        let axis = self.axis.clone()?;
        self.generation += 1;
        self.asked = Some(key.clone());
        let kept = (!self.needs_classes(&key, rows_epoch)).then(|| self.classes.clone());
        Some(RecountJob { generation: self.generation, epoch: rows_epoch, key, axis, classes: kept, source })
    }

    /// A count is done. It is shown unless a newer one was shown already or
    /// it is not on the axis's columns any more.
    pub fn counted(&mut self, done: Counted, rows_epoch_now: u64) -> Counting {
        let Counted { generation, epoch, key, classes, shown } = done;
        if generation <= self.applied || self.axis.as_ref().map(|a| a.grid()) != Some(key.grid) || epoch != rows_epoch_now {
            return Counting::Dropped;
        }
        self.applied = generation;
        self.classes = classes;
        self.classes_epoch = Some(epoch);
        self.shown = Arc::new(shown);
        self.counted = Some(key);
        let refresh = generation == self.generation;
        if refresh {
            // Rows that came while counting are added now.
            self.asked = self.counted.clone();
        }
        Counting::Shown { refresh }
    }

    /// Show the part of the axis from `visible` (zoom); nothing else changes.
    pub fn set_visible(&mut self, visible: Range<f64>) {
        let width = self.width();
        if let Some(axis) = self.axis.as_mut() {
            axis.set_visible(visible, width);
        }
    }

    /// Zoom by `factor` around the time `at` (⌘ + scroll).
    pub fn zoom(&mut self, at: f64, factor: f64) {
        let width = self.width();
        if let Some(axis) = self.axis.as_mut() {
            axis.zoom(at, factor, width);
        }
    }

    /// "Show all": the whole axis.
    pub fn show_all(&mut self) {
        if let Some(full) = self.axis.as_ref().map(|a| a.full.clone()) {
            self.set_visible(full);
        }
    }

    /// Fold the strip, or open it again.
    pub fn toggle_collapsed(&mut self) {
        self.collapsed = !self.collapsed;
    }

    /// The first line with no time, for the label in the corner.
    pub fn first_untimed(&self) -> Option<usize> {
        self.shown.first_untimed
    }

    /// The start of the column holding `at` (`at` itself off the grid): what
    /// a click jumps to.
    pub fn column_start(&self, at: f64) -> Option<f64> {
        let grid = self.axis.as_ref()?.grid();
        Some(grid.column_of(at).map_or(at, |c| grid.start_of(c)))
    }

    // ---------------------------------------------------- the mouse

    /// The time at `frac` (0..=1) across the visible part of the axis.
    pub fn time_at_fraction(&self, frac: f32) -> Option<f64> {
        let v = &self.axis.as_ref()?.visible;
        Some(v.start + f64::from(frac.clamp(0.0, 1.0)) * (v.end - v.start))
    }

    /// Where time `t` is across the strip, as a fraction (may be outside
    /// 0..=1 when `t` is off the visible part).
    pub fn fraction_of(&self, t: f64) -> Option<f32> {
        let v = &self.axis.as_ref()?.visible;
        Some(((t - v.start) / (v.end - v.start).max(1e-9)) as f32)
    }

    /// How near an edge of the Time Range a press takes that edge, for a
    /// strip `width` pixels wide: `edge_px` pixels as a span of time.
    pub fn edge_span(&self, edge_px: f32, width: f32) -> f64 {
        let Some(axis) = self.axis.as_ref() else { return 0.0 };
        f64::from(edge_px / width.max(1.0)) * (axis.visible.end - axis.visible.start)
    }

    /// The pointer moved over the strip (`None`: it left).
    pub fn set_hover(&mut self, frac: Option<f32>) {
        self.hover = frac.map(|f| f.clamp(0.0, 1.0));
    }

    /// The column under the pointer, for a tooltip.
    pub fn hover_column(&self) -> Option<HoverColumn> {
        let at = self.time_at_fraction(self.hover?)?;
        let grid = self.shown.grid.or_else(|| self.axis.as_ref().map(|a| a.grid()))?;
        let index = grid.column_of(at)?;
        Some(HoverColumn {
            index,
            start: grid.start_of(index),
            end: grid.start_of(index + 1),
            counts: self.shown.counts.get(index).copied().unwrap_or([0; 3]),
            filtered: self.shown.filtered.as_ref().and_then(|f| f.get(index).copied()),
            matched: self.shown.matched.get(index).copied().unwrap_or(false),
        })
    }

    /// The mouse went down on the histogram at time `at`, `x` pixels from
    /// the left. Near an edge of the Time Range it takes that edge, inside
    /// it the whole range; else it is a click until it moves.
    pub fn mouse_down(&mut self, at: f64, x: f32, edge: f64, range: TimeRange) {
        self.drag = Some(match range {
            Some((Some(from), Some(to))) if (at - from).abs() <= edge => HistogramDrag::Edge { fixed: to, moving: at },
            Some((Some(from), Some(to))) if (at - to).abs() <= edge => HistogramDrag::Edge { fixed: from, moving: at },
            Some((from, to)) => {
                let inside = from.is_none_or(|f| at >= f) && to.is_none_or(|t| at <= t);
                HistogramDrag::Pressed { at, x, inside_range: inside }
            }
            None => HistogramDrag::Pressed { at, x, inside_range: false },
        });
    }

    /// The mouse moved to time `at` (`x` pixels from the left) while down.
    pub fn mouse_drag(&mut self, at: f64, x: f32, range: TimeRange) {
        let Some(drag) = self.drag else { return };
        self.drag = Some(match drag {
            HistogramDrag::Pressed { at: start, x: x0, inside_range } if (x - x0).abs() > CLICK_SLOP_PX => {
                match (inside_range, range) {
                    (true, Some((Some(from), Some(to)))) => HistogramDrag::Move { range: (from, to), grab: start, now: at },
                    _ => HistogramDrag::Select { from: start, to: at },
                }
            }
            HistogramDrag::Pressed { .. } => drag,
            HistogramDrag::Select { from, .. } => HistogramDrag::Select { from, to: at },
            HistogramDrag::Edge { fixed, .. } => HistogramDrag::Edge { fixed, moving: at },
            HistogramDrag::Move { range, grab, .. } => HistogramDrag::Move { range, grab, now: at },
        });
    }

    /// The mouse went up: a drag sets the Time Range once; a click jumps to
    /// its column, or clears the Time Range when outside it
    /// (`range_active`).
    pub fn mouse_up(&mut self, range_active: bool) -> Release {
        let Some(drag) = self.drag.take() else { return Release::Nothing };
        if let Some((from, to)) = self.drag_range(drag) {
            return Release::SetRange(from, to);
        }
        let HistogramDrag::Pressed { at, inside_range, .. } = drag else { return Release::Nothing };
        if range_active && !inside_range {
            Release::ClearRange
        } else {
            self.column_start(at).map_or(Release::Nothing, Release::Jump)
        }
    }

    /// The Time Range a drag makes, on whole columns: none for a click.
    pub fn drag_range(&self, drag: HistogramDrag) -> Option<(f64, f64)> {
        let axis = self.axis.as_ref()?;
        let step = axis.step.seconds();
        let floor = |t: f64| (t / step).floor() * step;
        let ceil = |t: f64| (t / step).ceil() * step;
        let (from, to) = match drag {
            HistogramDrag::Pressed { .. } => return None,
            HistogramDrag::Select { from, to } => (floor(from.min(to)), ceil(from.max(to))),
            HistogramDrag::Edge { fixed, moving } => {
                let moving = (moving / step).round() * step;
                (fixed.min(moving), fixed.max(moving))
            }
            HistogramDrag::Move { range, grab, now } => {
                let by = ((now - grab) / step).round() * step;
                (range.0 + by, range.1 + by)
            }
        };
        (to > from).then_some((from, to))
    }

    /// The Time Range a drag under way would set, to draw while dragging.
    pub fn drag_preview(&self) -> Option<(f64, f64)> {
        let drag = self.drag?;
        if matches!(drag, HistogramDrag::Pressed { .. }) {
            return None;
        }
        self.drag_range(drag)
    }

    /// The From and To texts for a Time Range of `from`..`to` set from the
    /// histogram, as the user would type them.
    pub fn time_range_texts(&self, from: f64, to: f64, anchor_day: f64) -> (String, String) {
        let (from, to) = (from.min(to), from.max(to));
        let step = self.axis.as_ref().map_or(th::Step(1.0), |a| a.step);
        th::format_time_range(from, to, anchor_day, step)
    }
}
