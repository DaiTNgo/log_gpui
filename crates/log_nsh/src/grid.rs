//! The Parsed View: its grid of rows, the column headers above it and the overview ruler beside it
//! (four lanes: Highlight, Level, Match, Marker; the Ruler Lens in `ruler_lens` shows over it).

use crate::file::{Cell, ParsedRow};
use std::borrow::Cow;
use crate::kit::*;
use crate::search::{Compiled, Finds, painted_marked, painted_message};
use crate::marks::CellAt;
use nsh_core::{TouchEvent, TouchPhase};
use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use crate::state::*;
use nsh_core::prelude::*;
use std::sync::{Arc, Mutex};

/// A row of the Main View at Density Comfortable: the 12 pt mono line with
/// room above and below (one of a kind; `prefs` picks it or `ROW_H_COMPACT`).
pub const ROW_H: f32 = 22.0;
/// The + in the gutter's 16 pt Bookmark button: between the `size::ICON_*`
/// steps, so it keeps a 2.5 pt edge inside the button.
const PLUS_ICON: f32 = 11.0;
/// The mark triangle in the gutter: smaller than any `font` step, so it stays a glyph beside the number.
const TRI_SIZE: f32 = 7.0;
const BLOCK: usize = 64;

/// How many blocks are kept: a screen of rows lies over two of them, and
/// the rows drawn ahead of a scroll over one more at either end.
const BLOCKS: usize = 4;

/// The aligned blocks of parsed rows of one space last read, so a screen of
/// rows is a read or two, not one per row, and drawing the rows on screen
/// again (another line selected, a scroll back) reads nothing.
#[derive(Default)]
pub(crate) struct Cache {
    /// The build read: a Live batch keeps it (rows added at the end), a
    /// build from scratch not.
    build: Build,
    /// How many rows the build read had.
    len: usize,
    /// Each block's first row and its rows, the one last used at the end.
    blocks: Vec<(usize, Vec<ParsedRow>)>,
}

/// Row `n` of `sp` (None past its end), read with its block if it is not kept.
pub(crate) fn with_row<T>(cache: &Mutex<Cache>, sp: &SharedSpace, n: usize, f: impl FnOnce(Option<&ParsedRow>) -> T) -> T {
    let mut c = cache.lock().unwrap();
    let start = n / BLOCK * BLOCK;
    if c.build != sp.build() {
        c.build = sp.build();
        c.blocks.clear();
    } else if c.len != sp.space.len() {
        // Rows added at the end (a Live batch): the rows kept stay; a block
        // cut at the old end is read again.
        c.blocks.retain(|(_, rows)| rows.len() == BLOCK);
    }
    c.len = sp.space.len();
    match c.blocks.iter().position(|(at, _)| *at == start) {
        Some(i) => {
            // To the end, the others keeping their order: the first is the one used longest ago.
            let b = c.blocks.remove(i);
            c.blocks.push(b);
        }
        None => {
            if c.blocks.len() == BLOCKS {
                c.blocks.remove(0);
            }
            c.blocks.push((start, sp.space.parsed(start, BLOCK)));
        }
    }
    f(c.blocks.last().and_then(|(_, rows)| rows.get(n - start)))
}

/// The test ids of a row's parts (`row-N`, `gutter-N`, `cell-time-N`,
/// `msg-N`, and the Focus Pane's `fp-row-N`, `fp-msg-N`, ...): only in
/// builds for tests (`testing`). They change with the row a recycled cell
/// shows, so each is a mount item every bind sends to the platform (6 of a
/// Main View row's 12); the app as shipped has none, and makes no string
/// for them. The frame probe switches them off
/// ([`crate::probe::without_row_ids`]) to measure the app as shipped.
pub(crate) trait RowId: Interactive {
    fn row_id(self, id: impl FnOnce() -> String) -> Self {
        if crate::probe::row_ids() { self.test_id(&id()) } else { self }
    }
}

impl<T: Interactive> RowId for T {}

// ----- the Parsed View grid -------------------------------------------------

// The gutter's width and each column's width before a space's lines are
// counted (`col_widths` then fits them to the longest value): the Main View's
// own, not steps of a scale.
pub(crate) const COL_GUTTER: f32 = 80.0;
pub(crate) const COL_TIME: f32 = 196.0;
pub(crate) const COL_LEVEL: f32 = 62.0;
pub(crate) const COL_MODULE: f32 = 160.0;
pub(crate) const COL_SOURCE: f32 = 130.0;
pub(crate) const COL_DETECTED: f32 = 110.0;

/// How wide each column is, in both views: the width set by hand, else (Auto)
/// as wide as the longest value it holds, never narrower than its header; not
/// narrower than `FLOOR`. A value wider than its column is cut ("…").
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct ColWidths {
    pub time: f32,
    pub source: f32,
    pub level: f32,
    pub module: f32,
    /// The other columns shown (a Log Format's fields, Detected Fields switched on), by key.
    pub det: Vec<(String, f32)>,
}

impl Default for ColWidths {
    fn default() -> Self {
        ColWidths { time: COL_TIME, source: COL_SOURCE, level: COL_LEVEL, module: COL_MODULE, det: Vec::new() }
    }
}

impl ColWidths {
    pub fn det(&self, key: &str) -> f32 {
        self.det.iter().find(|(k, _)| k == key).map_or(COL_DETECTED, |(_, w)| *w)
    }

    /// How wide the column of key `key` ([`ViewCol::key`]) is.
    pub fn of_key(&self, key: &str) -> f32 {
        match key {
            "time" => self.time,
            "source" => self.source,
            "level" => self.level,
            "module" => self.module,
            k => self.det(k),
        }
    }

    /// How wide column `c` is.
    pub fn of(&self, c: &ViewCol) -> f32 {
        match c {
            ViewCol::Time => self.time,
            ViewCol::Source => self.source,
            ViewCol::Level => self.level,
            ViewCol::Module => self.module,
            ViewCol::Field(k) | ViewCol::Detected(k) => self.det(k),
        }
    }
}

/// How wide a column's header is: its name (11 pt, semibold) and, for a
/// Detected Field, "detected", with the header's padding.
fn header_width(name: &str, detected: bool) -> f32 {
    2.0 * sp::MD + log_core::text_metrics::text_cells(name) as f32 * font::CAP_CHAR_W + if detected { sp::XS + DETECTED_TAG_W } else { 0.0 }
}

/// About how wide the "detected" tag of a Detected Field's header is: eight
/// sans characters of about 0.55 em at its size (`column_header`).
const DETECTED_TAG_W: f32 = 8.0 * 0.55 * font::XS;

/// The least a column is wide, Manual or Auto: room to press its Column
/// Resize Handle and to open its header's menu. There is no most.
pub(crate) const FLOOR: f32 = 40.0;

/// The text size the Main View's rows are drawn at now, which a Manual width
/// follows (`ManualWidth::font`): the Data Font Size setting.
fn font_now(_w: Ws) -> f32 {
    crate::kit::data_font::size()
}

/// What the widths of the columns remember while the window is open (none of
/// it is kept: a Log Space opened again counts its lines again).
#[derive(Default)]
pub(crate) struct WidthMemo {
    /// The text size and row height (Density) that `seen` is for: another one
    /// forgets it, so the Auto columns fit again.
    look: (u32, u32),
    /// The widest each Auto column has been in a Log Space (a view's
    /// `SharedSpace::key`), by column key: an Auto column grows with its
    /// longest value but does not shrink (Clear, a file taken out) until it is
    /// fit again.
    seen: std::collections::BTreeMap<u64, std::collections::BTreeMap<String, f32>>,
    /// What the last run of the width effect saw but the lines.
    basis: Option<Basis>,
    /// A frame is asked for, to show the widths that the lines gave.
    scheduled: bool,
}

/// What the widths of the columns depend on, but the lines: when it changes,
/// the user did it (or another Log Space shows), and the widths show at once.
#[derive(Clone, PartialEq)]
struct Basis {
    key: u64,
    look: (u32, u32),
    cols: Vec<ViewCol>,
    manual: std::collections::BTreeMap<String, ManualWidth>,
}

/// How wide a column is shown. `fit` is what Auto-fit gives it now, `seen`
/// the widest Auto has been (taken up to `fit`, never below the floor); a
/// Manual width, scaled to text size `font`, wins over Auto; the floor holds
/// for both.
pub(crate) fn shown_width(manual: Option<ManualWidth>, font: f32, fit: f32, seen: &mut f32) -> f32 {
    *seen = (*seen).max(fit.max(FLOOR));
    match manual {
        // (A width read from a file that is no width: Auto.)
        Some(m) if m.px > 0.0 && m.font > 0.0 => (m.px * font / m.font).max(FLOOR),
        _ => *seen,
    }
}

/// The widths of the shown space's columns, from the longest value of each
/// (counted when the lines were indexed: nothing is read), the widths set by
/// hand taking the place of those.
pub(crate) fn col_widths(w: Ws) -> ColWidths {
    measure(w).0
}

/// [`col_widths`] and what it depended on.
fn measure(w: Ws) -> (ColWidths, Basis) {
    let cols = w.view_cols();
    let manual = w.cols.with(|c| c.widths.clone());
    let font = font_now(w);
    let look = (font.to_bits(), w.set.prefs.with(|p| p.row_h()).to_bits());
    let found = w.file.with(|f| f.as_ref().map(|f| (f.key(), f.space.max_chars())));
    let basis = Basis { key: found.as_ref().map_or(0, |(k, _)| *k), look, cols: cols.clone(), manual: manual.clone() };
    let Some((key, max)) = found else { return (ColWidths::default(), basis) };
    let det: Vec<&ViewCol> = cols.iter().filter(|c| matches!(c, ViewCol::Field(_) | ViewCol::Detected(_))).collect();
    // A cell's padding (8 on each side), and a character to spare.
    let fit = |chars: usize, name: &str, detected: bool| (2.0 * sp::MD + (chars as f32 + 1.0) * crate::kit::data_font::char_w()).max(header_width(name, detected)).max(FLOOR).ceil();
    let widths = w.width_memo.with(|memo| {
        if memo.look != look {
            memo.look = look;
            memo.seen.clear();
        }
        let seen = memo.seen.entry(key).or_default();
        let mut one = |k: &str, fit: f32| shown_width(manual.get(k).copied(), font, fit, seen.entry(k.to_string()).or_insert(0.0));
        ColWidths {
            // With a Clock Offset in force, room for it beside the time (` +1.20s`); and room for
            // the ↩ of a Late Line.
            time: one("time", fit(max.timestamp + crate::live::ui::time_extra_chars(w) + late_extra_chars(w), "TIMESTAMP", false)),
            source: one("source", fit(max.source, "SOURCE", false)),
            level: one("level", fit(max.level, "LEVEL", false)),
            module: one("module", fit(max.module, "MODULE", false)),
            det: det
                .iter()
                .map(|c| {
                    let k = c.key();
                    let chars = max.fields.get(&log_core::model::FieldKey::new(k)).copied().unwrap_or(0);
                    (k.to_string(), one(k, fit(chars, &c.name(), matches!(c, ViewCol::Detected(_)))))
                })
                .collect(),
        }
    });
    (widths, basis)
}

/// The mark in front of the time of a Late Line.
const LATE_MARK: &str = "\u{21A9}";

/// How many more characters the TIMESTAMP column needs for the mark of a Late Line: the mark
/// and a space, in a Log Space of several files whose Row Order is not Time (the only ones
/// that have Late Lines). Not tracked.
fn late_extra_chars(w: Ws) -> usize {
    let any = w.file.with_untracked(|f| f.as_ref().is_some_and(|f| f.space.is_merged() && !f.space.row_order().is_time()));
    if any { 2 } else { 0 }
}

/// What the TIMESTAMP cell of a Late Line says when hovered: how much earlier than the newest line above it is.
pub(crate) fn late_tip(secs: f64) -> String {
    format!("{} earlier than the newest line above", crate::duration_fmt::format_duration((secs * 1000.0).round() as i64, true))
}

/// The width effect's work (`lib.rs`): the widths of the columns now into
/// `w.widths`. What the user did (a width set, a column switched, another Log
/// Space) shows at once; what the lines gave (a Live batch, an index that
/// goes on) is gathered into one change for the next frame, so a burst of
/// batches draws the rows once.
pub(crate) fn refresh_widths(w: Ws) {
    let (widths, basis) = measure(w);
    let by_user = w.width_memo.with(|m| {
        let same = m.basis.as_ref() == Some(&basis);
        if !same {
            m.basis = Some(basis);
        }
        !same
    });
    if w.widths.with_untracked(|v| *v == widths) {
        return;
    }
    if by_user {
        w.widths.set(widths);
        return;
    }
    if w.width_memo.with(|m| std::mem::replace(&mut m.scheduled, true)) {
        return;
    }
    // Under the window's owner, not this effect's: its next run would end the wait.
    w.root.run(|| {
        request_animation_frame(move |_| {
            w.width_memo.with(|m| m.scheduled = false);
            show_widths(w);
        });
    });
}

/// The widths of the columns now into `w.widths`, if they are not there.
fn show_widths(w: Ws) {
    let widths = untracked(|| col_widths(w));
    if w.widths.with_untracked(|v| *v != widths) {
        w.widths.set(widths);
    }
}

/// How wide column `key` is shown now (what a drag of its handle starts from).
pub(crate) fn column_width(w: Ws, key: &str) -> f32 {
    w.widths.with_untracked(|wd| wd.of_key(key))
}

/// Column `key` is `px` wide from now on, by hand (not below the floor), at
/// the text size now; shown at once, in both views.
pub(crate) fn set_width(w: Ws, key: &str, px: f32) {
    let px = if px.is_finite() { px.max(FLOOR) } else { FLOOR };
    let font = font_now(w);
    w.cols.update(|c| c.set_width(key, px, font));
    show_widths(w);
}

/// Column `key` (None: every column) back to Auto-fit: as wide as its longest
/// value, however wide it has been; shown at once.
pub(crate) fn auto_fit(w: Ws, key: Option<&str>) {
    // Counted again from the longest value now (`measure` sets it back to the fit).
    if let Some(space) = w.file.with_untracked(|f| f.as_ref().map(|f| f.key())) {
        w.width_memo.with(|m| {
            if let Some(seen) = m.seen.get_mut(&space) {
                match key {
                    Some(k) => {
                        seen.remove(k);
                    }
                    None => seen.clear(),
                }
            }
        });
    }
    w.cols.update(|c| match key {
        Some(k) => c.auto_fit(k),
        None => c.auto_fit_all(),
    });
    show_widths(w);
}

/// What a row's gutter shows besides its number (the lines selected in the
/// gutter it reads itself, so a drag does not build the rows again).
#[derive(Clone, Copy, Default)]
pub(crate) struct GutterState {
    /// The line is shown in the Inspector.
    pub current: bool,
    /// The line is in a Bookmark (a blue bar).
    pub kept: bool,
}

/// A view's gutter: how a place in its list maps to a row, and its own
/// signals. The grid's list is the rows; the Focus Pane's is `fp.shown`.
#[derive(Clone, Copy)]
pub(crate) struct Gutter {
    /// The rows of the list, in its order (none: place `i` is row `i`).
    pub shown: Option<Signal<Arc<Vec<usize>>>>,
    /// Where a Shift-click range starts, and a drag (place in the list, y in the window).
    pub anchor: Signal<Option<usize>>,
    pub drag: Signal<Option<(usize, f32)>>,
    /// The row whose gutter the mouse is over (it shows +).
    pub hover: Signal<Option<usize>>,
    pub row_h: f32,
    /// The Focus Pane's: ids `fp-gutter-N` / `fp-add-N`, the keyboard goes
    /// there, the pane keeps its own selection and the Main View follows.
    pub pane: bool,
}

impl Gutter {
    pub fn grid(w: Ws) -> Self {
        let m = w.marks;
        Gutter { shown: None, anchor: m.anchor, drag: m.drag, hover: m.hover, row_h: ROW_H, pane: false }
    }

    fn len(self, w: Ws) -> usize {
        match self.shown {
            Some(s) => s.with_untracked(|v| v.len()),
            None => w.line_count(),
        }
    }

    /// The rows at places `lo..=hi` of the list.
    fn rows(self, lo: usize, hi: usize) -> Vec<usize> {
        match self.shown {
            Some(s) => s.with_untracked(|v| v[lo.min(v.len())..=hi.min(v.len().saturating_sub(1))].to_vec()),
            None => (lo..=hi).collect(),
        }
    }

    /// A click on the gutter of the line at `at` in the list (row `n`): one
    /// line; with Shift the lines of the list from the last click; with ⌘
    /// (Ctrl elsewhere) that line added or taken out.
    fn press(self, w: Ws, at: usize, n: usize, shift: bool, add: bool) {
        let lines = w.marks.lines;
        if !self.pane {
            // The keyboard is in the Main View: ⌘F goes to Search.
            w.fp.keys_here.set(false);
        }
        if shift {
            let from = self.anchor.get_untracked().unwrap_or(at);
            lines.set(self.rows(from.min(at), from.max(at)));
        } else if add {
            let mut v = lines.get_untracked();
            match v.binary_search(&n) {
                Ok(i) => {
                    v.remove(i);
                }
                Err(i) => v.insert(i, n),
            }
            lines.set(v);
            self.anchor.set(Some(at));
        } else {
            lines.set(vec![n]);
            self.anchor.set(Some(at));
        }
        if self.pane {
            w.fp.sel.set(lines.get_untracked());
            w.fp.from_pane.set(true);
            w.fp.keys_here.set(true);
        }
        w.selected.set(Some(n));
        if self.pane {
            w.list.scroll_to_index(n as u32, percentage(0.3), px(0.0), false);
        }
    }

    /// The mouse, held down since the gutter at `from` in the list (at `y0`),
    /// is at `y`: the lines from there to the row it is over are selected.
    fn drag_to(self, w: Ws, y: f32) {
        let Some((from, y0)) = self.drag.get_untracked() else { return };
        let len = self.len(w);
        if len == 0 {
            return;
        }
        let to = (from as i64 + ((y - y0) / self.row_h).round() as i64).clamp(0, len as i64 - 1) as usize;
        if to == from && w.marks.lines.with_untracked(|v| v.len() <= 1) {
            return;
        }
        let rows = self.rows(from.min(to), from.max(to));
        if self.pane {
            w.fp.sel.set(rows.clone());
        }
        w.marks.lines.set(rows);
        self.anchor.set(Some(from));
    }

    /// The +: bookmarks the line, or the lines selected when it is one of them.
    fn bookmark(self, w: Ws, n: usize) {
        if !self.pane {
            return w.bookmark_lines(Some(n));
        }
        let lines = w.marks.lines.get_untracked();
        let rows = if lines.contains(&n) { lines } else { vec![n] };
        w.marks.lines.set(rows.clone());
        w.fp.sel.set(rows);
        w.bookmark_lines(None);
    }
}

/// The gutter of the line at `at` in the list (row `n`, shown as `number`):
/// the Error / Warn triangle, then the number, right-aligned. A click or a
/// drag selects whole lines (Shift-click a range, ⌘-click one more);
/// hovering shows a + that bookmarks the line.
#[allow(clippy::too_many_arguments)]
pub(crate) fn gutter(w: Ws, g: Gutter, at: usize, n: usize, number: usize, marker: Option<u32>, s: GutterState) -> View {
    let lines = w.marks.lines;
    let hover = g.hover;
    let picked = move || lines.with(|v| v.binary_search(&n).is_ok());
    let pre = if g.pane { "fp-" } else { "" };
    let g_view = view()
        .w(px(COL_GUTTER))
        .h_full()
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .pl(px(if marker.is_some() { sp::SM } else { sp::SM + sp::MD + sp::XS }))
        .pr(px(sp::MD))
        .relative()
        // Clear unless the line is picked: the row's ground (hover, current, a Highlight Rule) shows through.
        .bg(move || if picked() { rgb(pal::ACCENT_SOFT.get()) } else { rgba(0) })
        // The gutter's right edge: the line is the gutter's own border (no view of its own), an accent
        // edge on the current line, which hovering does not take away. An overlay would cover the accent.
        .border_r(px(if s.current { sp::XXS } else { sp::HAIR }))
        .border_color(rgb(if s.current { pal::ACCENT.get() } else { pal::LINE_FAINT.get() }))
        .cursor_pointer()
        .label("Click, drag or Shift-click to select lines")
        .row_id(|| format!("{pre}gutter-{}", n + 1))
        .on_press(move |e: &PressEvent| {
            let (m, p) = (e.modifiers, crate::picker::Platform::current());
            // ⌃-click on a Mac opens the lines' menu: the selection stays as it is.
            if p.is_secondary_click(m.cmd, m.ctrl) {
                return;
            }
            g.press(w, at, n, m.shift, p.adds_to_selection(m.cmd, m.ctrl))
        })
        // A drag: the moves come to the gutter it started on; the rows passed are the distance over the row height.
        .on_touch(move |e: &TouchEvent| {
            let Some(p) = e.points.iter().find(|p| p.changed).or(e.points.first()) else { return };
            let plain = !(e.modifiers.shift || e.modifiers.cmd || e.modifiers.ctrl);
            match e.phase {
                TouchPhase::Start if plain => g.drag.set(Some((at, p.page.y.0))),
                TouchPhase::Move => g.drag_to(w, p.page.y.0),
                TouchPhase::End | TouchPhase::Cancel => g.drag.set(None),
                _ => {}
            }
        })
        .on_mouse_enter(move |_: &MouseEvent| hover.set(Some(n)))
        .on_mouse_leave(move |_: &MouseEvent| {
            if hover.get() == Some(n) {
                hover.set(None);
            }
        });
    // In a Bookmark: a blue bar at its left edge (`s` is the row's, made again when it changes).
    let g_view = if s.kept { g_view.child(view().absolute().left(px(0.0)).top(px(0.0)).bottom(px(0.0)).w(px(sp::TINY)).bg(rgb(pal::KEPT.get()))) } else { g_view };
    // The triangle's room, 8 wide: one view, only on a row with a Marker. Without one its room is
    // added to the left padding, so the number's box (and the + over it) is where it was.
    let g_view = match marker {
        Some(c) => g_view.child(text("▲").w(px(sp::MD)).text_center().text_size(px(TRI_SIZE)).text_color(rgb(crate::file::mark_color(c)))),
        None => g_view,
    };
    g_view
        .child(when(move || hover.get() == Some(n) && (!s.kept || w.target().is_some()), move || {
            let tip = if g.pane { "Bookmark this line  B".to_string() } else { match w.target().and_then(|t| w.bookmark_number(t)) {
                Some(k) => format!("Add to bookmark {k}  B"),
                None if picked() && lines.with(|v| v.len() > 1) => "Bookmark the selected lines  B".to_string(),
                None => "Bookmark this line  B".to_string(),
            } };
            view()
                .absolute()
                .left(px(sp::TINY))
                .top(px(sp::TINY))
                .w(px(size::ICON_LG))
                .h(px(size::ICON_LG))
                .rounded(px(radius::MD))
                .items_center()
                .justify_center()
                .bg(rgb(pal::ACCENT.get()))
                .cursor_pointer()
                .label(tip)
                .test_id(&format!("{}-{}", if g.pane { "fp-add" } else { "bm-add" }, n + 1))
                .on_press(move || g.bookmark(w, n))
                .child(icon(ic::PLUS, PLUS_ICON).text_color(rgb(pal::BG.get())))
        }))
        .child(mono(format!("{number}")).flex_1().text_right().text_size(px(font::CAP)).text_color(move || rgb(if s.current || picked() { pal::ACCENT.get() } else { pal::FAINT.get() })))
}

/// A column's cell: the painted text itself is the cell (one view, not a view
/// around a text), `w` wide, a value too long for it cut at its edge with "…".
/// The row's `items_center` centres it.
pub(crate) fn cell(body: Text, w: f32) -> Text {
    body.w(px(w)).flex_none().px(px(sp::MD)).overflow_hidden().truncate()
}

/// The MESSAGE cell: the painted text itself, as wide as its text (never
/// stretched over the row). The renderer draws a text into a picture as wide
/// as its view: stretched to the widest MESSAGE of the file (100,000 points
/// for one long line), every row cost tens of MB however short its own text.
pub(crate) fn message_cell(body: Text) -> Text {
    body.flex_none().px(px(sp::MD))
}

/// Markers and Text Highlights of a cell: `paint` (bytes of the stored
/// line, colors) in bytes of the cell's text, which is `len` long at `at`.
pub(crate) fn cell_paint(paint: &[(std::ops::Range<usize>, u32)], at: Option<usize>, len: usize) -> Vec<(std::ops::Range<usize>, u32)> {
    let Some(at) = at else { return Vec::new() };
    paint.iter().filter(|(r, _)| r.end > at && r.start < at + len).map(|(r, c)| (r.start.max(at) - at..r.end.min(at + len) - at, *c)).collect()
}

/// A cell whose text can be selected, inside it only: to copy it (⌘C), or
/// paint it (M, H, the Selection Menu a right click on it opens). `shown`
/// is at `at` of row `n`'s stored line; `name` tells the row's cells apart.
/// The handler keeps where the text is, not a copy of it: it is read when a
/// selection comes, not each time the row is bound. `body` (a `cell`) is the
/// selectable area itself, so a selection stays in it.
pub(crate) fn text_cell(body: Text, w: Ws, n: usize, name: Cow<'static, str>, shown: CellText, at: CellAt) -> Text {
    body.selectable(true).selection_menu(move || w.text_menu()).on_text_selection_change(move |e: &TextSelectionEvent| w.text_selected(n, &name, shown.text(), at, &e.text, e.start))
}

/// What a selectable cell shows, as its selection handler finds it again:
/// shared with the row (its stored line, its file's name), not copied.
#[derive(Clone, Debug)]
pub(crate) enum CellText {
    /// A cell of the row whose stored line is the `Text`.
    Of(log_core::text::Text, Cell),
    /// Not text of the line: the file's name (SOURCE).
    Name(Arc<str>),
}

impl CellText {
    /// `c`, a cell of `r`.
    pub(crate) fn of(r: &ParsedRow, c: &Cell) -> Self {
        CellText::Of(r.raw.clone(), c.clone())
    }

    /// The whole stored line of `r` (a stack trace line's MESSAGE).
    pub(crate) fn line(r: &ParsedRow) -> Self {
        CellText::Of(r.raw.clone(), Cell::Line { at: 0, len: r.raw.len() as u32 })
    }

    pub(crate) fn text(&self) -> &str {
        match self {
            CellText::Of(raw, c) => c.text(raw),
            CellText::Name(s) => s,
        }
    }
}

/// Where a cell is in the stored line: known from the split, else found.
pub(crate) fn at_or(known: Option<usize>, last: bool) -> CellAt {
    match known {
        Some(at) => CellAt::At(at),
        None if last => CellAt::FindLast,
        None => CellAt::Find,
    }
}

/// What a Focus Tab line needs on top of a Main View line (`parsed_row`'s
/// `pane`): its place in the list apart from its line, the pane's gutter
/// (ids `fp-`), whether it continues the line above (a stack trace line:
/// "_" in every column but MESSAGE, which shows the whole stored line), and
/// the tab's Find, painted over Search's Matches. The ids and cell names a
/// Focus line has are `fp-` ones (tests and selections rely on them).
#[derive(Clone, Copy)]
pub(crate) struct PaneRow<'a> {
    /// The place of the line in the pane's list.
    pub at: usize,
    pub gutter: Gutter,
    pub cont: bool,
    pub find: Option<&'a Compiled>,
    /// The line holds the find ↑↓ stands on.
    pub find_here: bool,
}

/// A row; `hl` is the Search whose Matches are painted in its cells. Each
/// cell's text can be selected (`text_cell`), with its Markers painted.
/// `pane`: the row of a Focus Tab (`PaneRow`), else of the Main View.
#[allow(clippy::too_many_arguments)]
pub(crate) fn parsed_row(w: Ws, n: usize, r: &ParsedRow, g: GutterState, layout: &[ViewCol], hl: Option<&Compiled>, look: Look, pane: Option<PaneRow<'_>>) -> View {
    let selected = g.current;
    let in_pane = pane.is_some();
    let cont = pane.is_some_and(|p| p.cont);
    let finds = match pane {
        Some(p) => Finds { find: p.find, here: p.find_here, named: true },
        None => Finds::default(),
    };
    // Markers and Text Highlights, in bytes of the stored line (read with
    // the row: nothing is read again to paint it).
    let raw = w.has_paint().then_some(r.raw.as_str());
    let paint = raw.map(|raw| w.paint_of(n, raw)).unwrap_or_default();
    let marks = |at: CellAt, shown: &str| cell_paint(&paint, raw.and_then(|raw| at.resolve(raw, shown)), shown.len());
    // What a cell is called in a selection: the pane's with `fp-`.
    let named = |name: Cow<'static, str>| -> Cow<'static, str> {
        if !in_pane {
            return name;
        }
        match &*name {
            "time" => "fp-time".into(),
            "source" => "fp-source".into(),
            "level" => "fp-level".into(),
            "module" => "fp-module".into(),
            "msg" => "fp-msg".into(),
            key => format!("fp-{key}").into(),
        }
    };
    // `bold`: the weight of the text, when the column sets one (LEVEL).
    let one = |width: f32, name: Cow<'static, str>, text: CellText, at: CellAt, color: u32, bold: Option<bool>| -> Text {
        if cont {
            return cell(mono("_").text_color(rgb(pal::GHOST.get())), width);
        }
        let shown = text.text();
        let body = painted_marked(shown, color, hl, selected, || if in_pane { format!("fp-{}-{name}", n + 1) } else { format!("hit-{n}-{name}") }, &marks(at, shown), finds);
        let body = match bold {
            Some(true) => body.font_weight(weight::semibold()),
            Some(false) => body.font_weight(weight::normal()),
            None => body,
        };
        let id = || if in_pane { format!("fp-{name}-{}", n + 1) } else { format!("cell-{name}-{}", n + 1) };
        text_cell(cell(body, width).row_id(id), w, n, named(name), text, at)
    };
    let wd = w.widths.get();
    // The gutter: the pane's shows the line's number in its file.
    let lead = match pane {
        Some(p) => {
            let ln = w.file.with_untracked(|f| f.as_ref().and_then(|f| f.space.place(n)).map_or(n + 1, |(_, l)| l + 1));
            gutter(w, p.gutter, p.at, n, ln, if cont { None } else { r.marker }, g)
        }
        None => gutter(w, Gutter::grid(w), n, n, n + 1, r.marker, g),
    };
    let mut row = view()
        .h(px(look.row_h))
        .flex_row()
        .items_center()
        .bg(rgb(if selected { pal::SELECTED.get() } else { pal::BG.get() }))
        .hover(move |s| s.bg(rgb(pal::hovered(if selected { pal::SELECTED.get() } else { pal::BG.get() }))))
        .child(lead);
    for c in layout {
        row = row.child(match c {
            // A Device with a Clock Offset: the time moved by it, the offset beside it (not a stretch of the stored line).
            ViewCol::Time => {
                // A Late Line (its time is earlier than the newest above it, in a Row Order that is not
                // Time): the time muted, ↩ before it, and how late it is on hover. A Clock Offset is
                // never beside it: it applies in Time only, where there are no Late Lines.
                let late = w.file.with_untracked(|f| f.as_ref().and_then(|f| f.space.late(n)));
                let time = match (late, crate::live::ui::shifted_time(w, r)) {
                    (Some(secs), _) => {
                        let shown = format!("{LATE_MARK} {}", r.time.text(&r.raw));
                        one(wd.time, "time".into(), CellText::Name(shown.into()), CellAt::Outside, pal::FAINT.get(), None).tooltip(crate::start::tip(late_tip(secs)))
                    }
                    (None, Some(shifted)) => one(wd.time, "time".into(), CellText::Name(shifted.into()), CellAt::Outside, pal::MUTED.get(), None),
                    (None, None) => one(wd.time, "time".into(), CellText::of(r, &r.time), at_or(r.time.at(), false), pal::MUTED.get(), None),
                };
                // An Arrival Time (when the app read the line, not a time written in it) is in italics.
                if r.arrival { time.italic() } else { time }
            }
            ViewCol::Source => {
                let c = if look.value_colors { value_color(&r.source) } else { pal::SOURCE.get() };
                one(wd.source, "source".into(), CellText::Name(r.source.clone()), CellAt::Outside, c, None)
            }
            ViewCol::Level => one(wd.level, "level".into(), CellText::of(r, &r.level), at_or(r.level.at(), false), r.level_color, Some(r.marker.is_some())),
            ViewCol::Module => {
                let c = if look.value_colors { value_color(r.tag()) } else { pal::SYN_MODULE.get() };
                one(wd.module, "module".into(), CellText::of(r, &r.tag), at_or(r.tag.at(), false), c, None)
            }
            ViewCol::Field(key) | ViewCol::Detected(key) => {
                // The row's own key (`&'static`) names it: nothing copied.
                let (name, text) = match r.fields.iter().find(|(k, _)| k == key) {
                    Some((k, c)) => (Cow::Borrowed(*k), CellText::of(r, c)),
                    None => (Cow::Owned(key.clone()), CellText::Of(r.raw.clone(), Cell::default())),
                };
                let at = at_or(r.field(key).1, false);
                let c = if look.value_colors { value_color(text.text()) } else { pal::FG2.get() };
                let cell = one(wd.det(key), name, text, at, c, None);
                // A Logcat line's `pid`: the name of its process on hover (said, not written into the cell).
                match key.as_str() {
                    "pid" if !cont => match crate::live::ui::process_name_of_row(w, r) {
                        Some(name) => cell.tooltip(crate::start::tip(name)),
                        None => cell,
                    },
                    _ => cell,
                }
            }
        });
    }
    {
        // A stack trace line shows its whole stored text.
        let (text, at) = if cont { (CellText::line(r), CellAt::At(0)) } else { (CellText::of(r, &r.message), at_or(r.message.at(), true)) };
        let msg = text.text();
        // Syntax Color: worked out the first time the row is drawn, kept with it.
        let syn = match (look.syntax, cont) {
            (false, _) => Vec::new(),
            (true, true) => r.line_syntax(),
            (true, false) => r.message_syntax(),
        };
        let hit_id = || if in_pane { format!("fp-{}", n + 1) } else { format!("hit-{n}") };
        let id = || if in_pane { format!("fp-msg-{}", n + 1) } else { format!("msg-{}", n + 1) };
        if msg.len() <= crate::search::PIECES_AFTER {
            let body = painted_message(msg, crate::kit::data_font::size(), &syn, hl, selected, hit_id, &marks(at, msg), finds);
            row = row.child(text_cell(message_cell(body).row_id(id), w, n, named("msg".into()), text, at));
        } else {
            // A long MESSAGE, whole, in pieces side by side: only the pieces in sight are drawn
            // (`search::painted_pieces`). Each is selectable on its own, at its place in the line.
            let base = at.resolve(r.raw.as_str(), msg);
            let mut cell_v = view().flex_none().h_full().flex_row().items_center().px(px(sp::MD)).row_id(id);
            for (range, body) in crate::search::painted_pieces(msg, crate::kit::data_font::size(), &syn, hl, selected, hit_id, &marks(at, msg), finds) {
                let (shown, place) = match base {
                    Some(b) => (CellText::Of(r.raw.clone(), Cell::Line { at: (b + range.start) as u32, len: range.len() as u32 }), CellAt::At(b + range.start)),
                    None => (CellText::Name(msg[range].into()), CellAt::Outside),
                };
                cell_v = cell_v.child(text_cell(body.flex_none(), w, n, named("msg".into()), shown, place));
            }
            row = row.child(cell_v);
        }
    }
    row
}

/// How rows are drawn, from Settings: Density's row height and Syntax Color.
#[derive(Clone, Copy)]
pub(crate) struct Look {
    pub row_h: f32,
    pub syntax: bool,
    /// Value Colors: each value of MODULE and SOURCE in a color of its own.
    pub value_colors: bool,
}

impl Look {
    /// The Settings now (not tracked: a list reads them when it is built; `look_key` says when to build it again).
    pub(crate) fn now(w: Ws) -> Look {
        w.set.prefs.with_untracked(|p| Look { row_h: p.row_h(), syntax: p.switch("syntaxColor"), value_colors: p.switch("valueColors") })
    }
}

/// Density, Syntax Color and Value Colors as a memo: a list built under a
/// `dynamic` that reads it is built again when one of them changes, in both
/// views (the Main View's rows and a Focus Tab's).
pub(crate) fn look_key(w: Ws) -> Memo<(u32, bool, bool)> {
    computed(move || w.set.prefs.with(|p| (p.row_h().to_bits(), p.switch("syntaxColor"), p.switch("valueColors"))))
}

/// Value Colors: the steady color of a value (`log_core::value_color`; the same text, the same color, every run).
pub(crate) fn value_color(v: &str) -> u32 {
    let v = v.trim();
    if v.is_empty() || log_core::value_color::is_plain_value(v) {
        return pal::FG2.get();
    }
    log_core::value_color::value_rgb(v, pal::tone(), &LEVEL_HUES)
}

/// Hues a Value Color keeps away from (30° each side): the red of errors
/// (and the crimson next to it) and the amber of warnings, so that a MODULE
/// or SOURCE never reads as a level.
const LEVEL_HUES: [f32; 3] = [345.0, 3.0, 35.0];

/// The Column Header of the Main View (`id` "columns") or of the Bottom
/// View ("fp-columns"): the same columns, in the same order. A right click
/// on a column's header: "Hide column" (not on TIMESTAMP or MESSAGE),
/// "Auto-fit all columns" and "Columns…". Every column but MESSAGE has a
/// Column Resize Handle at its right edge (`col_resize`, test id
/// `<id>-resize-<key>`). "+N hidden" at its end while columns are switched off.
pub(crate) fn column_header(w: Ws, layout: &[ViewCol], hidden: usize, id: &'static str) -> View {
    let head = |name: String, tag: &'static str, w: Option<f32>| {
        let v = view()
            .h_full()
            .flex_row()
            .items_center()
            .gap(px(sp::XS))
            .px(px(sp::MD))
            .overflow_hidden()
            .border_r(px(1.0))
            .border_color(rgb(pal::CELL_LINE.get()))
            .child(cap(name).flex_shrink(1.0).min_w(px(0.0)).truncate())
            .child(text(tag).font_family(SANS).text_size(px(font::XS)).text_color(rgb(pal::FAINT.get())));
        match w {
            Some(w) => v.w(px(w)).flex_none(),
            None => v.flex_1(),
        }
    };
    // The menu of a right click on the header of column `key` (`hideable`:
    // not TIMESTAMP or MESSAGE, which always show); its id `<id>-head-<key>`.
    let menu = move |v: View, key: String, hideable: bool| {
        v.test_id(&format!("{id}-head-{key}")).on_context_menu(move |e: &ContextMenuEvent| {
            let mut items = Vec::new();
            if hideable {
                let k = key.clone();
                items.push(MenuItem::new("Hide column").on_select(move || w.hide_column(&k)));
            }
            items.push(MenuItem::new("Auto-fit all columns").on_select(move || crate::col_resize::auto_fit_all(w)));
            items.push(MenuItem::new("Columns…").on_select(move || crate::palette_ui::show_panel(w, Panel::Columns)));
            let _ = popup_menu_at(items, e.page_position);
        })
    };
    let wd = w.widths.get();
    let mut h = view()
        .h(px(size::COL_HEADER_H))
        .flex_none()
        .flex_row()
        .bg(rgb(pal::DOCK.get()))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id(id)
        .child(view().w(px(COL_GUTTER)).flex_none());
    for c in layout {
        let tag = if matches!(c, ViewCol::Detected(_)) { "detected" } else { "" };
        let mut v = head(c.name(), tag, Some(wd.of(c)));
        if *c == ViewCol::Time {
            v = v.border_color(rgb(pal::LINE.get()));
        }
        // The Column Resize Handle at the cell's right edge (MESSAGE has none).
        let v = v.relative().child(crate::col_resize::handle(w, id, c.key()));
        h = h.child(menu(v, c.key().to_string(), *c != ViewCol::Time));
    }
    // MESSAGE, and at its end "+N hidden", which opens Columns.
    let mut message = head("MESSAGE".into(), "", None);
    if hidden > 0 {
        message = message.child(spacer()).child(
            pressable()
                .h(px(size::BADGE_H))
                .px(px(sp::SM))
                .rounded(px(radius::MD))
                .items_center()
                .justify_center()
                .label("Columns switched off: show Columns")
                .test_id(&format!("{id}-hidden"))
                .on_press(move || crate::palette_ui::show_panel(w, Panel::Columns))
                .child(ui(format!("+{hidden} hidden")).text_size(px(font::XS)).text_color(rgb(pal::ACCENT.get()))),
        );
    }
    h.child(menu(message, "message".into(), false))
}

/// What every row of a list reads that a Live batch sets again (a new
/// build, the Search compiled again) but does not change: memos made once
/// for the list, so the batch draws only the rows it changes.
#[derive(Clone, Copy)]
pub(crate) struct ListMemos {
    /// The columns shown, in order.
    pub layout: Memo<Vec<ViewCol>>,
    /// The Search whose Matches the rows paint.
    pub hl: Memo<crate::search::SameSearch>,
    /// The build of the shown space: none yet, nothing to draw.
    build: Memo<Option<Build>>,
}

impl ListMemos {
    /// `search_on`: whether Search's Matches are painted in this list (the
    /// Bottom View: the Setting Search Highlight); read by the memo, so a
    /// change draws again.
    pub(crate) fn new(w: Ws, search_on: fn(Ws) -> bool) -> Self {
        let Ws { build, search, .. } = w;
        ListMemos {
            layout: computed(move || w.view_cols()),
            hl: computed(move || crate::search::SameSearch(if search_on(w) { search.found.with(|f| f.compiled.clone()) } else { None })),
            build,
        }
    }
}

/// What a row reads, as memos: whether it is the current line and in a
/// Bookmark, so another line chosen (a click, ↑↓ held down) draws again the
/// two rows it changes, not every row on screen; and the color a Highlight
/// Rule gives it. The list's (`ListMemos`) are at hand. Made once per list
/// item; `line` is the row's line (None: it shows none).
#[derive(Clone, Copy)]
pub(crate) struct RowMemos {
    /// The line is the current line (the one the Inspector shows).
    pub current: Memo<bool>,
    /// The line is in a Bookmark.
    pub kept: Memo<bool>,
    /// The color a Highlight Rule that matches the line paints its background in.
    pub paint: Memo<Option<u32>>,
    pub layout: Memo<Vec<ViewCol>>,
    pub hl: Memo<crate::search::SameSearch>,
    build: Memo<Option<Build>>,
}

impl RowMemos {
    /// `line`: the row's line (tracked through what it reads).
    pub(crate) fn new(w: Ws, line: impl Fn() -> Option<usize> + Copy + 'static, list: ListMemos) -> Self {
        let Ws { build, selected, marks, fh, .. } = w;
        RowMemos {
            current: computed(move || line().is_some_and(|n| selected.get() == Some(n))),
            kept: computed(move || line().is_some_and(|n| marks.kept.with(|_| w.in_bookmark(n)))),
            paint: computed(move || line().and_then(|n| fh.paints.with(|p| p.as_ref().and_then(|p| build.with(|b| b.and_then(|b| p.color(b.key, n))))))),
            layout: list.layout,
            hl: list.hl,
            build: list.build,
        }
    }

    /// The space is built (tracked through `build`: a Live batch that only
    /// adds rows does not draw the row again). Before, a row draws nothing.
    pub(crate) fn built(&self) -> bool {
        self.build.get().is_some()
    }
}

/// `row` on the ground a Highlight Rule gives its line (`paint`), hovering
/// lightening it; the current line keeps its own ground.
pub(crate) fn with_ground(row: View, paint: Option<u32>, current: bool) -> View {
    match paint {
        Some(c) if !current => {
            let c = crate::filter_hl::row_ground(c);
            row.bg(rgb(c)).hover(move |s| s.bg(rgb(pal::hovered(c))))
        }
        _ => row,
    }
}

/// The parts of a frame that tell the Main View's from a Focus Tab's: the
/// test ids and the bar's label.
#[derive(Clone, Copy)]
pub(crate) struct FrameIds {
    /// The view that scrolls sideways ("hscroll" / "fp-hscroll").
    pub hscroll: &'static str,
    /// The Column Header ("columns" / "fp-columns").
    pub columns: &'static str,
    /// The horizontal bar ("hbar" / "fp-hbar") and what it is for.
    pub hbar: &'static str,
    pub hbar_label: &'static str,
    /// The box that holds the rows and the rules, if it has an id.
    pub rows: Option<&'static str>,
    /// Whose sideways scroll and Column Resize guide line this is.
    pub pane: crate::col_resize::Pane,
}

/// What a list of rows sits in, in both views: a view that scrolls sideways
/// (`hscroll`, `hscroll_w` its width) with the Column Header and, under it,
/// the rows (`list`) with the columns' rules over them (`rows_h` tall), as
/// wide as the columns (`content_width`), and the horizontal bar over its
/// bottom. The overview ruler and the vertical bar are beside it, not in it.
pub(crate) fn frame(w: Ws, ids: FrameIds, hscroll: ElementRef, hscroll_w: Signal<f32>, rows_h: impl Fn() -> f32 + 'static, list: impl IntoElement) -> View {
    // The header and the rows scroll sideways together (MESSAGE as wide as
    // the widest one); the bar shows while scrolling, over the rows' bottom
    // (no column is pinned).
    let rows = view().flex_1().min_h(px(0.0)).relative();
    let rows = match ids.rows {
        Some(id) => rows.test_id(id),
        None => rows,
    };
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .relative()
        .child(
            scroll()
                .horizontal()
                .scrollbar(false)
                .element_ref(&hscroll)
                .flex_1()
                .min_h(px(0.0))
                .on_layout(move |b: &Bounds<Points>| hscroll_w.set(b.size.width.0))
                .on_scroll(move |e: &ScrollEvent| crate::col_resize::scrolled(ids.pane, e.offset.x.0))
                .test_id(ids.hscroll)
                .child(
                    view()
                        .w(move || Length::from(px(content_width(w))))
                        .min_w(relative(1.0))
                        .h_full()
                        .relative()
                        .child({
                            // The layout as a memo: a Live batch (it reads `file`) leaves the header as it is.
                            let head = computed(move || (w.view_cols(), w.cols_hidden()));
                            dynamic(move || {
                                let (cols, hidden) = head.get();
                                column_header(w, &cols, hidden, ids.columns)
                            })
                        })
                        // The columns' rules, once for all rows, over them (after them).
                        .child(rows.child(list).child(col_rules(w, rows_h)))
                        // The guide line of a Column Resize Handle held, over the header and the rows.
                        .child(crate::col_resize::guide(ids.pane)),
                ),
        )
        .child(bar(hscroll, nsh_core::geometry::Axis::Horizontal, ids.hbar, ids.hbar_label))
}

/// The vertical bar of a list that has no overview ruler beside it (a Focus
/// Tab's): a strip as wide as the ruler would be, at the right edge of the
/// view it is placed in and under its Column Header, so the thumb is the
/// Main View's. `target` is the list; `id` is the bar's.
pub(crate) fn vbar_over(target: ElementRef, id: &str, label: &'static str) -> View {
    view()
        .absolute()
        .top(px(size::COL_HEADER_H))
        .bottom(px(0.0))
        .right(px(0.0))
        .w(px(size::RULER_W))
        .pointer_events(PointerEvents::BoxNone)
        .child(bar(target, nsh_core::geometry::Axis::Vertical, id, label))
}

/// The Parsed View: every row of the space shown, read a block at a time.
pub fn grid(w: Ws) -> impl IntoElement {
    let Ws { file, selected, list, .. } = w;
    let line_count = move || w.line_count();
    let cache = Arc::new(Mutex::new(Cache::default()));
    // The memos every row reads (`ListMemos`, `RowMemos`), and the Time Gap's setting.
    let list_memos = ListMemos::new(w, |_| true);
    let gap_s = computed(move || w.set.prefs.with(|p| p.number("timeGap")));
    let look = Look::now(w);
    let row_h = look.row_h;
    nsh_core::element::list(line_count, move |at| {
        let cache = cache.clone();
        // A click on a line's text only changes the line the Inspector shows: the lines selected in the gutter stay.
        // A row under a Break (a rotated file, a connection back) is as tall as both.
        view()
            .min_h(px(row_h))
            .on_press(move || {
                // The keyboard is in the Main View: ⌘F goes to Search.
                w.fp.keys_here.set(false);
                selected.set(Some(at.index()))
            })
            .on_context_menu(move |e: &ContextMenuEvent| w.lines_menu(at.index(), e.page_position))
            .child({
            let memos = RowMemos::new(w, move || Some(at.index()), list_memos);
            // A Break above the row explains the quiet before it: no Time Gap then.
            let brk = computed(move || crate::live::ui::row_break_text(w, at.index()));
            dynamic(move || crate::probe::row(|| {
            let n = at.index();
            #[cfg(any(test, feature = "testing"))]
            crate::probe::main_row(n);
            if !memos.built() {
                return view().h(px(row_h));
            }
            let Some(sp) = file.get_untracked() else { return view().h(px(row_h)) };
            let g = GutterState { current: memos.current.get(), kept: memos.kept.get() };
            let layout = memos.layout.get();
            let hl = memos.hl.get().0;
            let paint = memos.paint.get();
            let brk = crate::live::ui::break_of(n, brk.get());
            let gap_s = gap_s.get();
            let (row, gap) = with_row(&cache, &sp, n, |r| match r {
                Some(r) => {
                    let gap = if brk.is_none() { crate::view_nav::row_gap(&sp, n, r.time(), gap_s) } else { None };
                    (parsed_row(w, n, r, g, &layout, hl.as_deref(), look, None), gap)
                }
                None => (view().h(px(row_h)), None),
            });
            let row = with_ground(row, paint, g.current).row_id(|| format!("row-{n}"));
            // The Time Gap: over the row's top edge, not a row of its own.
            let row = match gap {
                Some(label) => row.relative().child(crate::view_nav::gap_mark(label, n)),
                None => row,
            };
            match brk {
                Some(b) => view().child(b).child(row),
                None => row,
            }
        }))})
    })
    .estimated_item_size(px(row_h))
    // Each row's line: in a Live Log Space, what stays the same while rows
    // are merged in above it or older lines leave (`Space::row_key`), so the
    // list keeps the line in view where it is (live-keep-place); elsewhere
    // its place, as with no keys.
    .key_at(move |n| file.with(|f| f.as_ref().and_then(|f| f.space.row_key(n))).map_or((0u64, n as i64), |(uid, seq)| (uid, seq)))
    // The bar beside the view (`bar`) shows instead of the platform's indicator.
    .scrollbar(false)
    // A Live Log Space: Breaks above and below the rows; the view stays at
    // the newest row as lines come, until the user scrolls up.
    .header(crate::live::ui::top_break(w))
    .footer(view().flex_none().child(crate::live::ui::bottom_break(w)).child(hbar_room(w, w.hscroll_w)))
    .follow_end(px(row_h))
    .on_viewable_items_change(move |e: &nsh_core::element::ViewableItems| crate::live::viewed(w, e.viewable))
    .size_full()
    .element_ref(&list)
    // The Log Terminal's panel is as wide as this view, half as high, when maximized.
    .on_layout(move |b: &Bounds<Points>| {
        let main = w.live.terminal.main;
        let now = (b.size.width.0, b.size.height.0);
        let (mw, mh) = main.get_untracked();
        if (mw - now.0).abs() > 0.5 || (mh - now.1).abs() > 0.5 {
            main.set(now);
        }
    })
    .test_id("grid")
}

/// The vertical rule of TIMESTAMP's right edge, drawn once over all of a view's
/// rows (not a border on each row). It lies over the rows, in the view that
/// scrolls sideways, so it goes with them, and takes no mouse; it follows its
/// column's place and width as they change, and shows only while the column does.
/// (The Gutter's edge is the Gutter's own border: an overlay would cover the
/// current line's accent edge.) It is `rows_h` tall (the rows it lies over), no
/// taller than its parent, so it ends with the last row of a short file.
pub(crate) fn col_rules(w: Ws, rows_h: impl Fn() -> f32 + 'static) -> View {
    // Where TIMESTAMP's right edge is: past the Gutter and the columns before it.
    let time_x = computed(move || {
        let cols = w.view_cols();
        let at = cols.iter().position(|c| *c == ViewCol::Time)?;
        Some(w.widths.with(|wd| COL_GUTTER + cols[..at].iter().map(|c| wd.of(c)).sum::<f32>() + wd.time - 1.0))
    });
    view()
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .top(px(0.0))
        .h(move || Length::from(px(rows_h())))
        .max_h(relative(1.0))
        .pointer_events(PointerEvents::None)
        .test_id("col-rules")
        .child(when(move || time_x.get().is_some(), move || {
            view()
                .absolute()
                .left(move || Length::from(px(time_x.get().unwrap_or(0.0))))
                .top(px(0.0))
                .bottom(px(0.0))
                .w(px(1.0))
                .bg(move || rgb(pal::LINE.get()))
                .test_id("col-rule-time")
        }))
}

/// How wide the Main View's header and rows are, to scroll sideways: the
/// columns shown, and MESSAGE as wide as the widest one, all of it (no
/// cap: every character of every row can be scrolled into view, and a
/// Match in it seen). Never less than the view: MESSAGE then fills it.
pub(crate) fn content_width(w: Ws) -> f32 {
    let wd = w.widths.get();
    let fixed = COL_GUTTER + w.view_cols().iter().map(|c| wd.of(c)).sum::<f32>();
    let widest = w.file.with(|f| f.as_ref().map_or(0, |f| f.space.widest_message())) as f32;
    // MESSAGE's padding (8 on each side), and a character to spare.
    fixed + 2.0 * sp::MD + (widest + 1.0) * crate::kit::data_font::char_w()
}

/// A scroll bar of the Main View, over what it scrolls, in the app's look
/// (`kit::bars`): it shows while the view scrolls and while the pointer is
/// on it, then fades; its thumb is dragged, its track pressed. The vertical
/// one lies over the overview ruler (under the Column Header), its thumb as
/// wide as the ruler and see-through, so the marks stay in view, as Zed's
/// editor does; the horizontal one is a thin pill over the rows' bottom.
pub(crate) fn bar(target: ElementRef, axis: nsh_core::geometry::Axis, id: &str, label: &'static str) -> View {
    use crate::kit::bars;
    use nsh_core::geometry::Axis;
    let vertical = axis == Axis::Vertical;
    let thumb = if vertical {
        bars::ruler_thumb_class()
    } else {
        bars::thumb_class()
    };
    let bar = nsh_base::scrollbar()
        .scroll(target)
        .axis(axis)
        .mode(bars::MAIN_MODE)
        .motion(bars::motion())
        .min_thumb_length(px(bars::MIN_THUMB))
        .accessibility_label(label)
        .thumb_class(thumb)
        .size_full();
    let v = view().absolute().pointer_events(PointerEvents::BoxNone).test_id(id);
    let v = if vertical {
        v.top(px(0.0)).bottom(px(0.0)).left(px(1.0)).right(px(0.0)).py(px(1.0)).px(px(1.0))
    } else {
        v.left(px(0.0)).right(px(0.0)).bottom(px(0.0)).h(px(HBAR_H)).p(px(sp::TINY))
    };
    v.child(bar)
}

/// How tall the horizontal bar is (`bar`): the room `hbar_room` leaves.
const HBAR_H: f32 = size::SCROLL_TRACK;

/// Room under the last row for the horizontal bar, while the rows are wider
/// than `view_w` (the sideways scroll view's width): scrolled to the end, the
/// last row lies above the bar, not under it, as Zed's editor leaves room
/// under its last line. None while nothing scrolls sideways.
pub(crate) fn hbar_room(w: Ws, view_w: Signal<f32>) -> View {
    let wide = computed(move || content_width(w) > view_w.get() + 0.5);
    view().flex_none().h(move || Length::from(px(if wide.get() { HBAR_H } else { 0.0 }))).test_id("hbar-room")
}

/// `color` as a lane draws a stretch of `step` (1..=`STEPS`): laid over the
/// ruler's ground at an alpha that grows with the step, so a stretch with one
/// row is pale and the fullest is the lane's own color.
pub(crate) fn lane_color(color: u32, step: u8) -> u32 {
    use crate::ruler::STEPS;
    let alpha = 0.30 + 0.70 * (step.clamp(1, STEPS) - 1) as f32 / (STEPS - 1) as f32;
    pal::blend(pal::RULER.get(), color, alpha)
}

/// A stripe of one lane: stretch `i` of `n`, `left`/`width` pixels in from the strip's left edge.
fn lane_stripe(lane: (f32, f32), i: usize, n: usize, color: u32) -> View {
    view().absolute().left(px(lane.0)).w(px(lane.1)).top(relative(i as f32 / n as f32)).h(relative(1.0 / n as f32)).bg(rgb(color))
}

/// The rows the Filter lets through, when there is a Filter on the Log Space
/// shown (tracked: what draws from it is made again when the Filter's rows are).
/// None: no Filter, or its rows are not worked out yet for this Log Space, so
/// every row counts.
pub(crate) fn passing_rows(w: Ws) -> Option<Arc<log_core::row_set::RowSet>> {
    let key = w.file.with(|f| f.as_ref().map(|f| f.key()))?;
    w.fh.passing.with(|p| match p {
        Some(p) if p.space == key => match &p.rows {
            log_core::filter::FilterPass::Rows(r) => Some(r.clone()),
            log_core::filter::FilterPass::All { .. } => None,
        },
        _ => None,
    })
}

/// Errors and warns of the shown Log Space: of the rows the Filter lets
/// through when it has one (so a Filter on a MODULE says how many errors that
/// module has), else of all rows, from the counts made when it was read.
/// None while no Log Space is shown. Tracked.
pub(crate) fn level_totals(w: Ws) -> Option<[usize; 2]> {
    let rows = passing_rows(w);
    let whole = w.stats.with(|s| s.as_ref().map(|s| [s.errors, s.warns]));
    let Some(rows) = rows else { return whole };
    let space = w.file.with(|f| f.as_ref().map(|f| f.space.clone()))?;
    let total = space.len();
    let (_, all) = crate::ruler::count_levels((0..rows.len()).filter_map(|i| rows.get(i)), total, 1, |r| space.level_at(r));
    Some([all[0] as usize, all[1] as usize])
}

/// The rows of the shown Log Space that hold a Marker, ascending.
fn marker_rows(w: Ws) -> impl Fn() -> Vec<usize> + Copy {
    let rows = computed(move || {
        let Some(space) = w.file.with(|f| f.as_ref().map(|f| f.key())) else { return Vec::new() };
        let mut rows: Vec<usize> = w.marks.kept.with(|k| k.markers.iter().filter(|m| m.space == space).map(|m| m.row).collect());
        rows.sort_unstable();
        rows.dedup();
        rows
    });
    move || rows.get()
}

/// The overview ruler: four lanes, left to right (spec `overview-ruler`).
/// Highlight (the rules pinned to it, in gray), Level (Error red, Warn
/// amber), Match (Search's, the accent) and Marker (a thin stripe in the text
/// color). The first three are drawn by how much a stretch holds, in steps of
/// darkness against the fullest stretch of the lane; a Marker is a point.
/// The user's own colors (a rule's, a Marker's) are not on the ruler: dozens
/// of them cannot mix in a few pixels, and the ruler says where, not which.
///
/// The stretches follow the ruler's height (one per 2 px), counted from what
/// the app keeps per row (levels, the paint of each row, Search's rows), so
/// the cost is the pixels, not the lines. Each lane is its own View and is
/// made again only when its own steps change.
/// Views, not a canvas: a canvas drew no faster (`tests/ruler_cost.rs`)
/// and has to draw again whenever the ruler's height changes.
pub fn ruler(w: Ws) -> impl IntoElement {
    use crate::ruler as rl;
    let Ws { stats, search, .. } = w;
    let height = signal(0.0f32);
    let stretches = computed(move || rl::stretches_for_height(height.get()));
    // Level: (step, the stretch has more errors than warns).
    let level = computed(move || {
        let n = stretches.get();
        // Counted again when the counts are (an open, a Live batch) and when the Filter's rows are.
        stats.with(|_| ());
        // The rows the Filter lets through, as the Matches are; else every row, from the levels kept.
        let b: Vec<[u32; 2]> = match (passing_rows(w), w.file.with(|f| f.as_ref().map(|f| f.space.clone()))) {
            (Some(rows), Some(space)) => rl::count_levels((0..rows.len()).filter_map(|i| rows.get(i)), space.len(), n, |r| space.level_at(r)).0,
            (_, Some(space)) => space.level_stretches(n).iter().map(|x| [x.errors as u32, x.warns as u32]).collect(),
            _ => Vec::new(),
        };
        let max = b.iter().map(|x| x[0] + x[1]).max().unwrap_or(0);
        b.iter().map(|x| (rl::step(x[0] + x[1], max), x[0] >= x[1])).collect::<Vec<(u8, bool)>>()
    });
    let matches = computed(move || {
        let n = stretches.get();
        let total = w.line_count();
        search.found.with(|m| rl::steps_of(&rl::count_by_prefix(0..total, n, |r| m.rows.partition_point(r))))
    });
    let highlight = computed(move || {
        let n = stretches.get();
        let pinned: Vec<u64> = w.fh.rules.with(|v| v.iter().filter(|r| r.on && r.pinned).map(|r| r.id).collect());
        if pinned.is_empty() {
            return Vec::new();
        }
        // Over the rows the Filter lets through when there is a Filter, as the other lanes.
        let rows = passing_rows(w);
        let total = w.line_count();
        w.fh.paints.with(|p| {
            p.as_ref()
                .map(|p| {
                    let places = p.places_of(&pinned);
                    match &rows {
                        Some(rows) => {
                            let hit = (0..rows.len()).filter_map(|i| rows.get(i)).filter(|r| p.bytes().get(*r).is_some_and(|b| places.contains(b)));
                            rl::steps_of(&rl::count_rows(hit, total, n))
                        }
                        None => rl::steps_of(&rl::count_pinned(p.bytes(), &places, 0..p.bytes().len(), n)),
                    }
                })
                .unwrap_or_default()
        })
    });
    let markers = marker_rows(w);
    view()
        .w(px(size::RULER_W))
        .h_full()
        .flex_none()
        .relative()
        .bg(move || rgb(pal::RULER.get()))
        .border_l(px(1.0))
        .border_color(move || rgb(pal::LINE_SOFT.get()))
        .on_layout(move |b: &Bounds<Points>| {
            if (height.get_untracked() - b.size.height.0).abs() > 0.5 {
                height.set(b.size.height.0);
            }
        })
        .test_id("ruler")
        // Highlight: the pinned rules, in gray.
        .child(dynamic(move || {
            let steps = highlight.get();
            let n = steps.len().max(1);
            steps.iter().enumerate().filter(|(_, s)| **s > 0).map(|(i, s)| lane_stripe(rl::LANE_HIGHLIGHT, i, n, lane_color(pal::MUTED.get(), *s))).collect::<Vec<View>>()
        }))
        // Level: errors and warns.
        .child(dynamic(move || {
            let levels = level.get();
            let n = levels.len().max(1);
            let (error, warn) = (pal::ERROR.get(), pal::WARN.get());
            let marks: Vec<View> = levels.iter().enumerate().filter(|(_, (s, _))| *s > 0).map(|(i, (s, e))| lane_stripe(rl::LANE_LEVEL, i, n, lane_color(if *e { error } else { warn }, *s))).collect();
            #[cfg(any(test, feature = "testing"))]
            crate::probe::ruler_marks(marks.len());
            marks
        }))
        // The Matches, over the errors.
        .child(dynamic(move || {
            let steps = matches.get();
            let n = steps.len().max(1);
            let color = pal::RULER_MATCH.get();
            let ticks: Vec<View> = steps.iter().enumerate().filter(|(_, s)| **s > 0).map(|(i, s)| lane_stripe(rl::LANE_MATCH, i, n, lane_color(color, *s)).test_id("ruler-match")).collect();
            #[cfg(any(test, feature = "testing"))]
            crate::probe::ruler_matches(ticks.len());
            ticks
        }))
        // The Markers: a stripe each, whole, on top.
        .child(dynamic(move || {
            let rows = markers();
            let total = w.line_count();
            let n = rl::MAX_STRETCHES;
            let mut at: Vec<usize> = rows.iter().map(|r| rl::stretch_of(*r, total, n)).collect();
            at.dedup();
            let fg = pal::FG.get();
            at.into_iter().map(|i| view().absolute().left(px(rl::LANE_MARKER.0)).w(px(rl::LANE_MARKER.1)).top(relative(i as f32 / n as f32)).h(px(rl::MARKER_H)).bg(rgb(fg)).test_id("ruler-marker")).collect::<Vec<View>>()
        }))
}

/// Over the vertical bar (which takes presses on the ruler): a press on a
/// Marker's stripe, or within 3 px above or below it, scrolls to the Marker's
/// line; anywhere else the bar keeps the press (spec `overview-ruler`, "Bấm
/// trên ruler").
pub fn ruler_marker_hits(w: Ws) -> View {
    use crate::ruler as rl;
    let markers = marker_rows(w);
    view().absolute().top(px(0.0)).bottom(px(0.0)).left(px(0.0)).right(px(0.0)).pointer_events(PointerEvents::BoxNone).child(dynamic(move || {
        let rows = markers();
        let total = w.line_count();
        let n = rl::MAX_STRETCHES;
        let mut seen = std::collections::BTreeSet::new();
        rows.into_iter()
            .filter(|r| seen.insert(rl::stretch_of(*r, total, n)))
            .map(|row| {
                let at = rl::stretch_of(row, total, n) as f32 / n as f32;
                view().absolute().top(relative(at)).left(px(rl::LANE_MARKER.0 - 2.0)).w(px(rl::LANE_MARKER.1 + 4.0)).h(px(0.0)).pointer_events(PointerEvents::BoxNone).child(
                    view()
                        .absolute()
                        .top(px(-rl::MARKER_SNAP_PX))
                        .left(px(0.0))
                        .right(px(0.0))
                        .h(px(2.0 * rl::MARKER_SNAP_PX + rl::MARKER_H))
                        .cursor_pointer()
                        .test_id("ruler-marker-hit")
                        .on_press(move || w.show_line(row)),
                )
            })
            .collect::<Vec<View>>()
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::space::Space;

    /// A space of `lines` rows, in a file of its own.
    pub(crate) fn space_of(tag: &str, lines: usize) -> SharedSpace {
        let p = std::env::temp_dir().join(format!("log_nsh_rows_{tag}_{}.log", std::process::id()));
        let text: String = (0..lines).map(|i| format!("2026-12-08 10:{:02}:{:02}.000 INFO api line {i}\n", i / 60 % 60, i % 60)).collect();
        std::fs::write(&p, text).unwrap();
        let space = Space::open("rows".into(), std::slice::from_ref(&p), 4, 2).unwrap();
        let _ = std::fs::remove_file(&p);
        SharedSpace { id: 1, space: Arc::new(space), part: None }
    }

    fn screen(cache: &Mutex<Cache>, sp: &SharedSpace, rows: std::ops::Range<usize>) -> usize {
        crate::probe::take();
        for n in rows {
            let msg = with_row(cache, sp, n, |r| r.map(|r| r.message().to_string()));
            assert_eq!(msg.as_deref(), Some(format!("api line {n}").as_str()));
        }
        crate::probe::take().parsed
    }

    #[test]
    fn a_redraw_of_the_rows_on_screen_reads_nothing() {
        let sp = space_of("grid", 1000);
        let cache = Mutex::new(Cache::default());
        // A screen of 40 rows over a block edge (rows 100..140: blocks 64 and 128).
        assert_eq!(screen(&cache, &sp, 100..140), 2);
        // Drawn again (another line chosen, a Search typed): no read.
        assert_eq!(screen(&cache, &sp, 100..140), 0);
        // Scrolled down and back: the block below (192) is read, then nothing.
        assert_eq!(screen(&cache, &sp, 160..200), 1);
        assert_eq!(screen(&cache, &sp, 100..140), 0);
        assert_eq!(screen(&cache, &sp, 120..160), 0);
        // Down the whole space: never more than 4 blocks of 64 kept.
        for start in (0..1000).step_by(40) {
            screen(&cache, &sp, start..(start + 40).min(1000));
            let c = cache.lock().unwrap();
            assert!(c.blocks.len() <= BLOCKS, "{} blocks", c.blocks.len());
            assert!(c.blocks.iter().all(|(_, r)| r.len() <= BLOCK));
        }
        // Another build of the space: read again.
        let other = space_of("grid2", 1000);
        assert_eq!(screen(&cache, &other, 960..1000), 1);
    }

    /// Draws rows `rows` with Syntax Color; how many rows were tokenized.
    fn colored(cache: &Mutex<Cache>, sp: &SharedSpace, rows: std::ops::Range<usize>) -> usize {
        crate::probe::take();
        for n in rows {
            let syn = with_row(cache, sp, n, |r| r.map(|r| r.message_syntax()));
            assert!(syn.is_some_and(|s| !s.is_empty()), "row {n} colored");
        }
        crate::probe::take().row_syntax
    }

    #[test]
    fn syntax_color_is_worked_out_once_per_row_kept() {
        let sp = space_of("grid_syn", 1000);
        let cache = Mutex::new(Cache::default());
        assert_eq!(colored(&cache, &sp, 100..140), 40);
        // Drawn again (another line chosen, a Search typed): none tokenized.
        assert_eq!(colored(&cache, &sp, 100..140), 0);
        // Scrolled down and back: only the rows not drawn yet.
        assert_eq!(colored(&cache, &sp, 120..160), 20);
        assert_eq!(colored(&cache, &sp, 100..160), 0);
        // A block dropped: its rows go with it, and are tokenized when read again.
        for start in (256..1000).step_by(64) {
            with_row(&cache, &sp, start, |_| ());
        }
        assert_eq!(colored(&cache, &sp, 100..140), 40);
    }

    #[test]
    fn a_hit_keeps_the_others_in_the_order_last_used() {
        let sp = space_of("grid_lru", 1000);
        let cache = Mutex::new(Cache::default());
        // Blocks A, B, C, D read in that order, then A used again.
        for n in [0, 64, 128, 192, 0] {
            with_row(&cache, &sp, n, |_| ());
        }
        let order = |c: &Mutex<Cache>| c.lock().unwrap().blocks.iter().map(|(at, _)| *at).collect::<Vec<_>>();
        assert_eq!(order(&cache), vec![64, 128, 192, 0]);
        // A miss drops B, the one used longest ago, not D.
        with_row(&cache, &sp, 256, |_| ());
        assert_eq!(order(&cache), vec![128, 192, 0, 256]);
        assert_eq!(screen(&cache, &sp, 192..256), 0);
    }

    #[test]
    fn a_live_batch_reads_only_the_block_it_ends() {
        use crate::space::{Reading, SpaceFile};
        use log_core::index::BytesSource;
        use log_core::index::file::IndexedFile;
        use log_core::space_view::ParsedFile;
        let line = |i: usize| format!("2026-12-08 10:{:02}:{:02}.000 INFO api line {i}\n", i / 60 % 60, i % 60);
        let src = Arc::new(BytesSource::new((0..1000).map(line).collect::<String>().into_bytes()));
        let file = ParsedFile::from_indexed(IndexedFile::index_now(src.clone(), Default::default()).unwrap());
        let s = crate::space::Space::of_read("live".into(), vec![SpaceFile::read("app.log".into(), "h:/a".into(), file.clone())], Reading::default(), 4, 2);
        let sp = SharedSpace { id: 1, space: Arc::new(s), part: None };
        let cache = Mutex::new(Cache::default());
        // The newest rows on screen (blocks 896 and 960, cut at 1000).
        assert_eq!(screen(&cache, &sp, 950..1000), 2);
        src.append((1000..1010).map(line).collect::<String>().as_bytes());
        file.indexed.as_ref().unwrap().extend().unwrap();
        let next = SharedSpace { id: 1, space: Arc::new(sp.space.appended(&[1000]).expect("appended")), part: None };
        // The rows kept are not read again; the block cut at the old end is.
        assert_eq!(screen(&cache, &next, 950..960), 0);
        assert_eq!(screen(&cache, &next, 960..1010), 1);
        assert_eq!(screen(&cache, &next, 950..1010), 0);
    }

    #[test]
    fn a_width_set_by_hand_wins_over_auto_and_nothing_is_narrower_than_the_floor() {
        let hand = |px| Some(ManualWidth { px, font: 12.0 });
        let mut seen = 0.0;
        // Auto fits the value; by hand it is as set, however long the value is.
        assert_eq!(shown_width(None, 12.0, 200.0, &mut seen), 200.0);
        assert_eq!(shown_width(hand(90.0), 12.0, 200.0, &mut seen), 90.0);
        assert_eq!(shown_width(hand(500.0), 12.0, 200.0, &mut seen), 500.0);
        // The floor holds for both.
        assert_eq!(shown_width(hand(10.0), 12.0, 200.0, &mut seen), FLOOR);
        assert_eq!(shown_width(None, 12.0, 5.0, &mut 0.0), FLOOR);
        // A width that is no width is Auto.
        assert_eq!(shown_width(hand(0.0), 12.0, 200.0, &mut 0.0), 200.0);
        assert_eq!(shown_width(Some(ManualWidth { px: 90.0, font: 0.0 }), 12.0, 200.0, &mut 0.0), 200.0);
    }

    #[test]
    fn a_width_set_by_hand_follows_the_text_size() {
        let m = Some(ManualWidth { px: 140.0, font: 12.0 });
        assert_eq!(shown_width(m, 12.0, 0.0, &mut 0.0), 140.0);
        assert_eq!(shown_width(m, 15.0, 0.0, &mut 0.0), 175.0);
        assert_eq!(shown_width(m, 6.0, 0.0, &mut 0.0), 70.0);
        // ... but not below the floor.
        assert_eq!(shown_width(m, 2.0, 0.0, &mut 0.0), FLOOR);
    }

    #[test]
    fn an_auto_column_grows_with_its_longest_value_and_does_not_shrink() {
        let mut seen = 0.0;
        assert_eq!(shown_width(None, 12.0, 120.0, &mut seen), 120.0);
        assert_eq!(shown_width(None, 12.0, 260.0, &mut seen), 260.0);
        // Clear, or a file taken out: the longest value is shorter now.
        assert_eq!(shown_width(None, 12.0, 80.0, &mut seen), 260.0);
        assert_eq!(shown_width(None, 12.0, 0.0, &mut seen), 260.0);
        // Longer again than ever.
        assert_eq!(shown_width(None, 12.0, 300.0, &mut seen), 300.0);
        // Fit again (what `auto_fit` does: forget `seen`): as wide as the value now.
        seen = 0.0;
        assert_eq!(shown_width(None, 12.0, 80.0, &mut seen), 80.0);
        // A column by hand keeps the width while `seen` follows the values.
        let mut seen = 0.0;
        let m = Some(ManualWidth { px: 100.0, font: 12.0 });
        assert_eq!(shown_width(m, 12.0, 300.0, &mut seen), 100.0);
        assert_eq!(seen, 300.0);
    }

    #[test]
    fn a_column_is_found_by_its_key() {
        let w = ColWidths { time: 1.0, source: 2.0, level: 3.0, module: 4.0, det: vec![("pid".into(), 5.0)] };
        let by_key: Vec<f32> = ["time", "source", "level", "module", "pid", "other"].iter().map(|k| w.of_key(k)).collect();
        assert_eq!(by_key, vec![1.0, 2.0, 3.0, 4.0, 5.0, COL_DETECTED]);
        assert_eq!(w.of(&ViewCol::Field("pid".into())), w.of_key("pid"));
    }

    #[test]
    fn a_late_line_says_how_much_earlier_it_is_than_the_newest_line_above() {
        assert_eq!(late_tip(1.4), "1.4 s earlier than the newest line above");
        assert_eq!(late_tip(0.25), "250 ms earlier than the newest line above");
        assert_eq!(late_tip(125.0), "2 m 05 s earlier than the newest line above");
    }
}
