//! Lines selected in the gutter, Bookmarks and Markers: what the user keeps
//! and paints by hand. The gutter selects whole lines (click, drag,
//! Shift-click for a range, ⌘-click to add one); B bookmarks them, ⇧B adds
//! them to the most recent Bookmark. Text selected in a cell is for color:
//! M paints a Marker there (M again changes its color), H paints the same
//! text everywhere (a Text Highlight). Every change can be undone with ⌘Z;
//! nothing asks for a confirmation.
//!
//! The state is one [`Marks`] handle on [`Ws`]; what it keeps that Undo
//! restores is one value, [`Kept`], so a change is "keep a copy, change,
//! say so with Undo".

use crate::file::clock;
use crate::palette_ui::stroke_label;
use crate::picker::Platform;
use crate::state::{SharedSpace, Undo, Ws};
use log_core::marker::{TextMarker, add_marker_by};
use log_core::palette::{HighlightColor, Hue, Shade};
use log_core::text_highlight::{HighlightMatcher, TextHighlight, add_text_highlight};
use nsh_core::element::desktop::{MenuItem, popup_menu, popup_menu_at};
use nsh_core::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// The colors of "Mark here" and "Everywhere", in the order M cycles them.
pub const SWATCHES: [Hue; 6] = [Hue::Orange, Hue::Amber, Hue::Green, Hue::Cyan, Hue::Purple, Hue::Pink];
pub const SWATCH_NAMES: [&str; 6] = ["Orange", "Amber", "Green", "Cyan", "Purple", "Pink"];

/// Where a cell's text is in its row's stored line (bytes), to count a
/// Marker on it from there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CellAt {
    /// Known from splitting the line into cells.
    At(usize),
    /// Not known: where the text is in the line, if it is there once.
    Find,
    /// Not known: the last place the text is in the line (a message ends it).
    FindLast,
    /// Not text of the line (the SOURCE column's file name): copied, not painted.
    Outside,
}

impl CellAt {
    /// Where `shown` starts in `raw`.
    pub fn resolve(self, raw: &str, shown: &str) -> Option<usize> {
        match self {
            CellAt::At(at) => Some(at),
            CellAt::Find if !shown.is_empty() => raw.find(shown).filter(|&i| raw[i + 1..].find(shown).is_none()),
            CellAt::FindLast if !shown.is_empty() => raw.rfind(shown),
            _ => None,
        }
    }
}

/// What the Selection Menu offers besides Copy (the system's): the colors
/// when the text is in one line, and the removals of what it is on.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TextMenu {
    pub colors: bool,
    /// The selection is on a Marker.
    pub marker: bool,
    /// The selection is on this Text Highlight (its key).
    pub highlight: Option<String>,
}

/// The items of the Selection Menu after Copy; `None` is a separator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextAct {
    Mark,
    Everywhere,
    Color,
    RemoveMarker,
    RemoveHighlight,
}

impl TextAct {
    /// Its menu label, the shortcut as `platform` writes it.
    pub fn label(self, platform: Platform) -> String {
        match self {
            TextAct::Mark => "Mark here  M".to_string(),
            TextAct::Everywhere => "Highlight everywhere  H".to_string(),
            TextAct::Color => format!("Color…  {}", stroke_label("mod+shift+h", platform)),
            TextAct::RemoveMarker => "Remove marker".to_string(),
            TextAct::RemoveHighlight => "Remove highlight".to_string(),
        }
    }
}

/// Copy, then the colors, then the removals: what the menu adds to Copy.
pub fn text_menu_items(m: &TextMenu) -> Vec<Option<TextAct>> {
    if !m.colors {
        return Vec::new();
    }
    let mut out = vec![Some(TextAct::Mark), Some(TextAct::Everywhere), None, Some(TextAct::Color)];
    if m.marker || m.highlight.is_some() {
        out.push(None);
    }
    if m.marker {
        out.push(Some(TextAct::RemoveMarker));
    }
    if m.highlight.is_some() {
        out.push(Some(TextAct::RemoveHighlight));
    }
    out
}

/// The Selection Menu of `sel`, with what is kept now.
fn text_menu_of(k: &Kept, sel: &TextSel) -> TextMenu {
    let over = |r: &std::ops::Range<usize>| r.start < sel.range.end && sel.range.start < r.end;
    let marker = k.markers.iter().any(|m| m.space == sel.space && m.row == sel.row && m.marks.iter().any(|t| over(&t.range)));
    let text = log_core::unicode_text::fold(&sel.text);
    let highlight = k.highlights.iter().map(|h| h.key()).find(|key| !key.is_empty() && (text.contains(key.as_str()) || key.contains(text.as_str())));
    TextMenu { colors: true, marker, highlight }
}

/// "Add to Bookmark ▸": the Bookmark used last first (with ⇧B), then the
/// others by number, each with its note.
pub fn add_to_items(bms: &[Bookmark], last: Option<u64>, platform: Platform) -> Vec<(u64, String)> {
    let shift_b = stroke_label("shift+b", platform);
    let label = |i: usize, b: &Bookmark| {
        let note = if b.note.is_empty() { String::new() } else { format!(" · {}", b.note) };
        let key = if Some(b.id) == last { format!("  {shift_b}") } else { String::new() };
        format!("Bookmark {}{note}{key}", i + 1)
    };
    let mut out: Vec<(u64, String)> = bms.iter().enumerate().filter(|(_, b)| Some(b.id) == last).map(|(i, b)| (b.id, label(i, b))).collect();
    out.extend(bms.iter().enumerate().filter(|(_, b)| Some(b.id) != last).map(|(i, b)| (b.id, label(i, b))));
    out
}

/// "Move to ▸" of a card in list `from`: the other lists, in the order of their tabs.
pub fn move_to_items(lists: &[u32], from: u32) -> Vec<u32> {
    lists.iter().copied().filter(|&n| n != from).collect()
}

pub fn swatch(i: usize) -> HighlightColor {
    HighlightColor::palette(SWATCHES[i % SWATCHES.len()], Shade::Medium)
}

pub fn paint_rgb(c: &HighlightColor) -> u32 {
    c.rgb(crate::kit::pal::tone())
}

/// A value its copies share until one of them changes it (copy on write):
/// a copy costs nothing, and two copies of one value are equal at once,
/// unread. What reads a part of [`Kept`] that a change left alone (a
/// Bookmark's lines when its note is typed) sees it unchanged in O(1).
#[derive(Debug, Default)]
pub struct Shared<T>(Arc<T>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(Arc::clone(&self.0))
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0) || *self.0 == *o.0
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

/// Changing it copies the value first while another copy holds it.
impl<T: Clone> std::ops::DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T> From<T> for Shared<T> {
    fn from(v: T) -> Self {
        Shared(Arc::new(v))
    }
}

impl<T> Shared<T> {
    /// Whether `o` is a copy of this very value (not only an equal one).
    pub fn same(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

impl<'a, A> IntoIterator for &'a Shared<Vec<A>> {
    type Item = &'a A;
    type IntoIter = std::slice::Iter<'a, A>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<A> FromIterator<A> for Shared<Vec<A>> {
    fn from_iter<I: IntoIterator<Item = A>>(it: I) -> Self {
        Shared(Arc::new(it.into_iter().collect()))
    }
}

/// Lines kept by hand in one Log Space, with a note.
#[derive(Clone, PartialEq, Debug)]
pub struct Bookmark {
    pub id: u64,
    pub space: u64,
    /// Rows of the space's view, sorted, no repeats: the lines still held.
    /// Shared by its copies: typing a note copies none of them.
    pub rows: Shared<Vec<usize>>,
    pub note: String,
    /// The Bookmarks list of the Bottom View it is in (the first is 1).
    pub list: u32,
    /// Lines of a Live Log Space that left its Live Window: no longer held,
    /// kept where they were (the card says so; nothing copies them).
    pub gone: Shared<Vec<Gone>>,
    /// The agent that made it (its card names it); None: the user.
    pub by: Option<String>,
}

/// A line of a Bookmark that left the Live Window: its file (place in the
/// Live Log Space and name), its place among every line that file held,
/// and the number it showed with when it was last held.
#[derive(Clone, PartialEq, Debug)]
pub struct Gone {
    pub file: usize,
    pub seq: i64,
    pub line: usize,
    pub name: String,
}

impl Bookmark {
    /// A Bookmark of `rows` (sorted, no repeats) in list `list`, made by
    /// `by` (an agent's name; None: the user).
    pub fn new(id: u64, space: u64, rows: Vec<usize>, note: String, list: u32, by: Option<String>) -> Self {
        Bookmark { id, space, rows: rows.into(), note, list, gone: Default::default(), by }
    }

    /// Its lines, held or not.
    pub fn len(&self) -> usize {
        self.rows.len() + self.gone.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The Markers of one row of one space.
#[derive(Clone, PartialEq, Debug)]
pub struct RowMarks {
    pub space: u64,
    pub row: usize,
    pub marks: Vec<TextMarker>,
}

/// Everything Undo restores: Bookmarks (and which one + and B add to),
/// Markers and Text Highlights.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Kept {
    pub bookmarks: Vec<Bookmark>,
    pub next_id: u64,
    /// "+ Add lines": the Bookmark that + and B add to while set.
    pub target: Option<u64>,
    /// The Bookmark made or changed last: ⇧B adds to it.
    pub last: Option<u64>,
    /// Shared by its copies: the row lookup of Markers ([`Marks::row_marks`])
    /// is built again only when they change, not for a Bookmark or a Text
    /// Highlight.
    pub markers: Shared<Vec<RowMarks>>,
    pub highlights: Vec<TextHighlight>,
    /// The swatch M paints with: the one used last.
    pub color: usize,
}

impl Kept {
    /// Bookmarks `rows` (sorted) of `space`: each run of rows next to each
    /// other is one Bookmark, with `note`, in list `list`, made by `by` (an
    /// agent's name; None: the user). The last one made is the one ⇧B adds
    /// to. Returns their ids.
    pub fn bookmark_runs(&mut self, space: u64, rows: &[usize], note: &str, list: u32, by: Option<&str>) -> Vec<u64> {
        let mut ids = Vec::new();
        for run in runs(rows) {
            let id = self.next_id;
            self.next_id += 1;
            self.bookmarks.push(Bookmark::new(id, space, run, note.to_string(), list, by.map(str::to_string)));
            self.last = Some(id);
            ids.push(id);
        }
        ids
    }

    /// Paints a Marker of `color` on `range` (bytes of the stored text) of
    /// row `row` of `space`, made by `by` (an agent's name; None: the user).
    /// Returns false (and changes nothing) for an empty range.
    pub fn mark(&mut self, space: u64, row: usize, range: std::ops::Range<usize>, color: HighlightColor, by: Option<String>) -> bool {
        if range.is_empty() {
            return false;
        }
        let at = match self.markers.iter().position(|m| m.space == space && m.row == row) {
            Some(i) => i,
            None => {
                self.markers.push(RowMarks { space, row, marks: Vec::new() });
                self.markers.len() - 1
            }
        };
        add_marker_by(&mut self.markers[at].marks, range, color, by)
    }
}

/// Text selected in a cell or the Inspector: a row, and bytes of its stored text.
#[derive(Clone, PartialEq, Debug)]
pub struct TextSel {
    pub space: u64,
    pub row: usize,
    pub range: std::ops::Range<usize>,
    pub text: String,
}

/// The Bottom View's parts live with the Bottom View (`bottom`).
pub use crate::bottom::FpTab;

#[derive(Clone, Copy)]
pub struct Marks {
    pub kept: Signal<Kept>,
    /// Lines selected in the gutter (rows of the shown space), sorted.
    pub lines: Signal<Vec<usize>>,
    /// Where a Shift-click range starts.
    pub anchor: Signal<Option<usize>>,
    /// The row a gutter drag started on and where (y in the window), while the button is down.
    pub drag: Signal<Option<(usize, f32)>>,
    /// The row whose gutter the mouse is over (it shows +).
    pub hover: Signal<Option<usize>>,
    /// The text selected in a line, to paint (none when it is not in one line).
    pub text_sel: Signal<Option<TextSel>>,
    /// Any text selected in a cell or the Inspector, and where (what ⌘C copies).
    pub sel_text: Signal<Option<(String, String)>>,
    /// What the Selection Menu offers for `text_sel`.
    pub menu: Memo<TextMenu>,
    /// The gaps opened in Bookmark cards: (Bookmark, the row after the gap).
    pub open_gaps: Signal<Vec<(u64, usize)>>,
    /// The Bookmark whose ⋮⋮ is held, to reorder.
    pub card_drag: Signal<Option<u64>>,
    /// Text Highlights switched off in the Highlights panel (by key): kept, not painted.
    pub hl_off: Signal<Vec<String>>,
    /// The Text Highlights switched on, compiled once: again only when they
    /// or their switches change, not for each row drawn.
    pub hl_on: Memo<OnHighlights>,
    /// Each row's Markers by space and row: found at once, not looked for.
    pub row_marks: Memo<RowMarkIndex>,
}

/// The Text Highlights switched on and their matcher, compiled from them.
/// Two are the same when their Text Highlights are.
#[derive(Clone, Default)]
pub struct OnHighlights {
    pub list: Vec<TextHighlight>,
    pub matcher: Arc<HighlightMatcher>,
}

impl PartialEq for OnHighlights {
    fn eq(&self, o: &Self) -> bool {
        self.list == o.list
    }
}

impl OnHighlights {
    pub fn of(list: Vec<TextHighlight>) -> Self {
        let matcher = Arc::new(HighlightMatcher::new(&list));
        OnHighlights { list, matcher }
    }
}

/// The Markers of [`Kept`] by (space, row).
pub type RowMarkIndex = Arc<HashMap<(u64, usize), Vec<TextMarker>>>;

/// [`RowMarkIndex`] of `markers`; a row listed twice keeps its first.
pub fn row_mark_index(markers: &[RowMarks]) -> RowMarkIndex {
    let mut m = HashMap::with_capacity(markers.len());
    for r in markers {
        m.entry((r.space, r.row)).or_insert_with(|| r.marks.clone());
    }
    Arc::new(m)
}

impl Marks {
    pub fn new() -> Self {
        let kept = signal(if crate::probe::paint_seeded() { probe_kept() } else { Kept { next_id: 1, ..Kept::default() } });
        let text_sel: Signal<Option<TextSel>> = signal(None);
        let hl_off: Signal<Vec<String>> = signal(Vec::new());
        // The ones switched on, then compiled from them: a change of the
        // Bookmarks or Markers (in `kept` too) compiles nothing.
        // The Markers alone: a copy of a shared value, unchanged (and equal
        // at once) when Bookmarks or Text Highlights change.
        let markers = computed(move || kept.with(|k| k.markers.clone()));
        let hl_list = computed(move || hl_off.with(|off| kept.with(|k| k.highlights.iter().filter(|h| !off.contains(&h.key())).cloned().collect::<Vec<_>>())));
        Marks {
            kept,
            lines: signal(Vec::new()),
            anchor: signal(None),
            drag: signal(None),
            hover: signal(None),
            text_sel,
            sel_text: signal(None),
            menu: computed(move || text_sel.with(|s| s.as_ref().map(|s| kept.with(|k| text_menu_of(k, s)))).unwrap_or_default()),
            open_gaps: signal(Vec::new()),
            card_drag: signal(None),
            hl_off,
            hl_on: computed(move || OnHighlights::of(hl_list.get())),
            row_marks: computed(move || markers.with(|m| row_mark_index(m))),
        }
    }
}

/// What the frame probe starts with (`probe::seed_paint`): Text Highlights
/// found in most of its rows, and Markers on 5,000 rows of a space never
/// shown (each row looks them up).
fn probe_kept() -> Kept {
    let mut k = Kept { next_id: 1, ..Kept::default() };
    for (i, t) in ["took", "user=u1", "orders", "gateway", "id=4"].into_iter().enumerate() {
        add_text_highlight(&mut k.highlights, t, swatch(i));
    }
    k.markers = (0..5000).map(|row| RowMarks { space: u64::MAX, row, marks: vec![TextMarker { range: 0..4, color: swatch(0), by: None }] }).collect();
    k
}

/// Splits sorted rows into runs of rows next to each other.
pub fn runs(rows: &[usize]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for &r in rows {
        match out.last_mut() {
            Some(run) if *run.last().unwrap() + 1 == r => run.push(r),
            _ => out.push(vec![r]),
        }
    }
    out
}

fn merge_rows(into: &mut Vec<usize>, more: &[usize]) {
    into.extend_from_slice(more);
    into.sort_unstable();
    into.dedup();
}

/// UTF-16 offset `at` of `s` as a byte offset.
fn utf16_to_byte(s: &str, at: u32) -> usize {
    let mut n = 0u32;
    for (b, c) in s.char_indices() {
        if n >= at {
            return b;
        }
        n += c.len_utf16() as u32;
    }
    s.len()
}

impl Ws {
    /// The view the rows count in: a space merged, or one of its files alone
    /// (its rows are numbered on their own, so it keeps its own marks).
    pub(crate) fn space_id(self) -> Option<u64> {
        // Through `build`: a Live batch does not change it.
        self.build.with(|b| b.map(|b| b.key))
    }

    /// The Bookmarks of the shown space, in their order.
    pub fn bookmarks(self) -> Vec<Bookmark> {
        let Some(id) = self.space_id() else { return Vec::new() };
        let list = self.bottom.list.get();
        self.marks.kept.with(|k| k.bookmarks.iter().filter(|b| b.space == id && b.list == list).cloned().collect())
    }

    /// Whether row `n` of the shown space is in a Bookmark.
    pub fn in_bookmark(self, n: usize) -> bool {
        let Some(id) = self.space_id() else { return false };
        self.marks.kept.with(|k| k.bookmarks.iter().any(|b| b.space == id && b.rows.binary_search(&n).is_ok()))
    }

    /// The place (1-based) of Bookmark `id` among the shown space's.
    pub fn bookmark_number(self, id: u64) -> Option<usize> {
        self.bookmarks().iter().position(|b| b.id == id).map(|i| i + 1)
    }

    /// Keeps a copy of what Undo restores, changes it, and says so with Undo.
    pub fn change_kept(self, toast: impl Into<String>, f: impl FnOnce(&mut Kept)) {
        let before = self.marks.kept.get();
        let mut after = before.clone();
        f(&mut after);
        if after == before {
            return;
        }
        self.marks.kept.set(after);
        self.did(toast.into(), Undo::Marks(before));
    }

    /// What B and the gutter's + act on: the selected lines when `n` is one
    /// of them (or none is given), else `n` alone.
    fn lines_for(self, n: Option<usize>) -> Vec<usize> {
        let sel = self.marks.lines.get();
        match n {
            Some(n) if !sel.contains(&n) => vec![n],
            _ if !sel.is_empty() => sel,
            Some(n) => vec![n],
            None => self.selected.get().map(|n| vec![n]).unwrap_or_default(),
        }
    }

    /// B (or the gutter's +): bookmarks the lines; each run of lines next to
    /// each other is one Bookmark. While "+ Add lines" is on, they go into
    /// that Bookmark instead.
    pub fn bookmark_lines(self, n: Option<usize>) {
        let rows = self.lines_for(n);
        let Some(space) = self.space_id() else { return };
        if rows.is_empty() {
            return;
        }
        let target = self.marks.kept.with(|k| k.target.filter(|t| k.bookmarks.iter().any(|b| b.id == *t && b.space == space)));
        match target {
            Some(t) => self.add_to_bookmark(t, rows),
            None => {
                // Lines selected in a Focus Tab get its Search and Filter as their note.
                let note = crate::focus_pane::note_for(self, &rows);
                let list = self.bottom.list.get_untracked();
                self.change_kept("Bookmarked", |k| {
                    k.bookmark_runs(space, &rows, &note, list, None);
                });
                self.marks.lines.set(Vec::new());
            }
        }
    }

    /// ⇧B: adds the lines to the Bookmark made or changed last.
    pub fn add_to_last(self) {
        let Some(space) = self.space_id() else { return };
        let last = self.marks.kept.with(|k| k.last.filter(|l| k.bookmarks.iter().any(|b| b.id == *l && b.space == space)));
        match last {
            Some(id) => self.add_to_bookmark(id, self.lines_for(None)),
            None => self.bookmark_lines(None),
        }
    }

    /// B (⇧B: `to_last`) for a View not on screen (an Agent Tab in the
    /// background): `rows` of its Log Space `space` (a `SharedSpace::key`)
    /// become Bookmarks, one per run of lines, by `by`; or join the one
    /// made or changed last there. The window's gutter lines and "+ Add
    /// lines" are the user's: left as they are.
    pub fn bookmark_rows_in(self, space: u64, rows: &[usize], to_last: bool, by: Option<&str>) {
        if rows.is_empty() {
            return;
        }
        let last = if to_last { self.marks.kept.with_untracked(|k| k.last.filter(|l| k.bookmarks.iter().any(|b| b.id == *l && b.space == space))) } else { None };
        match last {
            Some(id) => self.change_kept("Added to a bookmark", |k| {
                if let Some(b) = k.bookmarks.iter_mut().find(|b| b.id == id) {
                    merge_rows(&mut b.rows, rows);
                }
                k.last = Some(id);
            }),
            None => {
                let list = self.bottom.list.get_untracked();
                self.change_kept("Bookmarked", |k| {
                    k.bookmark_runs(space, rows, "", list, by);
                });
            }
        }
    }

    pub fn add_to_bookmark(self, id: u64, rows: Vec<usize>) {
        if rows.is_empty() {
            return;
        }
        self.add_rows_to_bookmark(id, &rows);
        self.marks.lines.set(Vec::new());
    }

    /// `rows` join Bookmark `id` (it becomes the one ⇧B adds to), with an
    /// Undo; the gutter's lines stay as they are.
    pub fn add_rows_to_bookmark(self, id: u64, rows: &[usize]) {
        let n = self.bookmark_number(id).unwrap_or(0);
        self.change_kept(format!("Added to bookmark {n}"), |k| {
            if let Some(b) = k.bookmarks.iter_mut().find(|b| b.id == id) {
                merge_rows(&mut b.rows, rows);
            }
            k.last = Some(id);
        });
    }

    pub fn remove_bookmark(self, id: u64) {
        self.change_kept("Bookmark removed", |k| {
            k.bookmarks.retain(|b| b.id != id);
            if k.target == Some(id) {
                k.target = None;
            }
            if k.last == Some(id) {
                k.last = k.bookmarks.last().map(|b| b.id);
            }
        });
    }

    /// Sets the rows of Bookmark `id` (a line taken out, lines added around
    /// it); with no line left, held or not, it goes.
    pub fn set_bookmark_rows(self, id: u64, rows: Vec<usize>) {
        if rows.is_empty() && self.marks.kept.with_untracked(|k| k.bookmarks.iter().find(|b| b.id == id).is_none_or(|b| b.gone.is_empty())) {
            return self.remove_bookmark(id);
        }
        self.change_kept("Bookmark changed", |k| {
            if let Some(b) = k.bookmarks.iter_mut().find(|b| b.id == id) {
                b.rows = rows.into();
            }
        });
    }

    /// × on a line no longer held: it leaves Bookmark `id` (which goes with no line left).
    pub fn remove_gone_line(self, id: u64, file: usize, seq: i64) {
        let last = self.marks.kept.with_untracked(|k| k.bookmarks.iter().find(|b| b.id == id).is_some_and(|b| b.len() == 1 && b.gone.iter().any(|g| g.file == file && g.seq == seq)));
        if last {
            return self.remove_bookmark(id);
        }
        self.change_kept("Bookmark changed", |k| {
            if let Some(b) = k.bookmarks.iter_mut().find(|b| b.id == id) {
                b.gone.retain(|g| !(g.file == file && g.seq == seq));
            }
        });
    }

    /// "Move to ▸": Bookmark `id` goes to the end of list `to`, with its
    /// lines and note; Target and the Bookmark used last stay.
    pub fn move_to_list(self, id: u64, to: u32) {
        let name = crate::bookmarks::list_name(self, to);
        self.change_kept(format!("Moved to {name}"), |k| {
            let Some(at) = k.bookmarks.iter().position(|b| b.id == id && b.list != to) else { return };
            let mut b = k.bookmarks.remove(at);
            b.list = to;
            k.bookmarks.push(b);
        });
    }

    /// The right-click menu of a card: "Move to ▸" (the other lists, by
    /// name, while there are two or more), then "Remove bookmark".
    pub fn card_menu(self, id: u64, at: Point<Points>) {
        let mut items = Vec::new();
        let moves: Vec<MenuItem> = move_to_items(&self.bottom.lists.get_untracked(), self.marks.kept.with_untracked(|k| k.bookmarks.iter().find(|b| b.id == id).map(|b| b.list)).unwrap_or(1))
            .into_iter()
            .map(|n| MenuItem::new(crate::bookmarks::list_name(self, n)).on_select(move || self.move_to_list(id, n)))
            .collect();
        if !moves.is_empty() {
            items.push(MenuItem::submenu("Move to", moves));
            items.push(MenuItem::separator());
        }
        items.push(MenuItem::new("Remove bookmark").on_select(move || self.remove_bookmark(id)));
        let _ = popup_menu_at(items, at);
    }

    /// The note is typed letter by letter: it changes without a toast; the
    /// copy Undo restores is the one before the first letter.
    pub fn set_note(self, id: u64, note: String) {
        self.marks.kept.update(|k| {
            if let Some(b) = k.bookmarks.iter_mut().find(|b| b.id == id) {
                b.note = note;
            }
        });
    }

    /// Moves Bookmark `id` to where Bookmark `to` is.
    pub fn move_bookmark(self, id: u64, to: u64) {
        if id == to {
            return;
        }
        self.change_kept("Bookmark moved", |k| {
            let (Some(from), Some(at)) = (k.bookmarks.iter().position(|b| b.id == id), k.bookmarks.iter().position(|b| b.id == to)) else { return };
            let b = k.bookmarks.remove(from);
            k.bookmarks.insert(at, b);
        });
    }

    /// "+ Add lines" on a card: + and B add to it until Done or Esc.
    pub fn toggle_target(self, id: u64) {
        self.marks.kept.update(|k| k.target = if k.target == Some(id) { None } else { Some(id) });
    }

    pub fn end_target(self) {
        if self.marks.kept.with(|k| k.target.is_some()) {
            self.marks.kept.update(|k| k.target = None);
        }
    }

    pub fn target(self) -> Option<u64> {
        let space = self.space_id()?;
        self.marks.kept.with(|k| k.target.filter(|t| k.bookmarks.iter().any(|b| b.id == *t && b.space == space)))
    }

    /// The nearest row before `row` (or after it) from the same file.
    pub fn neighbour(self, row: usize, after: bool) -> Option<usize> {
        let sp = self.file.get()?;
        let (f, _) = sp.space.place(row)?;
        const LOOK: usize = 100_000;
        if after {
            (row + 1..sp.space.len().min(row + 1 + LOOK)).find(|&r| sp.space.place(r).is_some_and(|(g, _)| g == f))
        } else {
            (row.saturating_sub(LOOK)..row).rev().find(|&r| sp.space.place(r).is_some_and(|(g, _)| g == f))
        }
    }

    /// The text of the selected lines (or of the line shown in the Inspector), one per line.
    pub fn lines_text(self, rows: &[usize]) -> String {
        let Some(sp) = self.file.get() else { return String::new() };
        lines_text_in(&sp, rows)
    }

    pub fn copy_lines(self) {
        let rows = self.lines_for(None);
        if rows.is_empty() {
            return;
        }
        let _ = set_clipboard_text(self.lines_text(&rows));
        self.say(format!("Copied {}", crate::kit::plural(rows.len(), "line")));
    }

    /// ⌘C: the text selected in a cell or the Inspector; else the lines
    /// selected in the gutter, as "Copy lines".
    pub fn copy(self) {
        match self.marks.sel_text.get_untracked() {
            Some((_, text)) => {
                let _ = set_clipboard_text(text);
            }
            None => self.copy_lines(),
        }
    }

    /// The Line Menu, of a right click on a line that is not on selected
    /// text: on the selected lines when it is one of them, else on it alone
    /// (it becomes the selection).
    pub fn lines_menu(self, n: usize, at: Point<Points>) {
        if !self.marks.lines.with(|v| v.contains(&n)) {
            self.marks.lines.set(vec![n]);
            self.marks.anchor.set(Some(n));
        }
        let count = self.marks.lines.with(|v| v.len());
        let mut items = vec![
            MenuItem::new(if count == 1 { "Copy line".to_string() } else { format!("Copy {count} lines") }).on_select(move || self.copy_lines()),
            MenuItem::separator(),
            MenuItem::new("Bookmark  B").on_select(move || self.bookmark_lines(None)),
        ];
        let last = self.marks.kept.with(|k| k.last);
        let add: Vec<MenuItem> = add_to_items(&self.bookmarks(), last, Platform::current())
            .into_iter()
            .map(|(id, label)| MenuItem::new(label).on_select(move || self.add_to_bookmark(id, self.lines_for(None))))
            .collect();
        if !add.is_empty() {
            items.push(MenuItem::submenu("Add to Bookmark", add));
        }
        let _ = popup_menu_at(items, at);
    }

    // ----- Markers and Text Highlights ---------------------------------------

    /// What a selectable cell or the Inspector (`cell` says which) reports:
    /// `start` (UTF-16) in `shown`, which is at `at` of row `n`'s stored
    /// text. Text over two lines, or not in the line, is copied, not painted.
    pub fn text_selected(self, n: usize, cell: &str, shown: &str, at: CellAt, text: &str, start: Option<u32>) {
        let Marks { text_sel, sel_text, .. } = self.marks;
        let from = format!("{n}:{cell}");
        if text.is_empty() {
            // Another cell's selection may have come first: only this cell's goes.
            if sel_text.with_untracked(|s| s.as_ref().is_some_and(|(f, _)| *f == from)) {
                sel_text.set(None);
                text_sel.set(None);
            }
            return;
        }
        sel_text.set(Some((from, text.to_string())));
        // Selecting text in a row makes it the current line (a drag is no click).
        if self.selected.get_untracked() != Some(n) {
            self.selected.set(Some(n));
        }
        let offset = match at {
            CellAt::At(o) => Some(o),
            CellAt::Outside => None,
            _ => self.file.with_untracked(|f| f.as_ref().and_then(|f| f.space.raw(n))).and_then(|(raw, _)| at.resolve(&raw, shown)),
        };
        let (Some(space), Some(offset)) = (self.space_id(), offset) else { return text_sel.set(None) };
        if text.contains('\n') {
            return text_sel.set(None);
        }
        let begin = match start {
            Some(s) => utf16_to_byte(shown, s),
            None => shown.find(text).unwrap_or(0),
        };
        let end = (begin + text.len()).min(shown.len());
        text_sel.set(Some(TextSel { space, row: n, range: offset + begin..offset + end, text: text.to_string() }));
    }

    /// M: a Marker on the selected text in the color used last; on a
    /// Marker already there, the next color.
    pub fn mark_here(self, swatch_at: Option<usize>) {
        let Some(sel) = self.marks.text_sel.get() else { return self.say("Select some text in a line first, then press M".into()) };
        self.mark_range(sel.space, sel.row, sel.range, swatch_at, None);
    }

    /// M on `range` (bytes of the stored text) of row `row` of `space` (a
    /// `SharedSpace::key`): a Marker in swatch `swatch_at`, or the color used
    /// last (on a Marker already there, the next color), made by `by`. With
    /// an Undo. The swatch it painted with.
    pub fn mark_range(self, space: u64, row: usize, range: std::ops::Range<usize>, swatch_at: Option<usize>, by: Option<&str>) -> usize {
        let mut painted = 0;
        self.change_kept("Marked", |k| {
            let i = k.markers.iter().position(|m| m.space == space && m.row == row);
            let same = i.and_then(|i| k.markers[i].marks.iter().position(|m| m.range == range));
            let color = match (swatch_at, same) {
                (Some(c), _) => c,
                (None, Some(j)) => {
                    let now = &k.markers[i.unwrap()].marks[j].color;
                    (0..SWATCHES.len()).find(|&c| &swatch(c) == now).map_or(k.color, |c| c + 1) % SWATCHES.len()
                }
                (None, None) => k.color,
            };
            k.color = color;
            painted = color;
            k.mark(space, row, range.clone(), swatch(color), by.map(str::to_string));
        });
        painted
    }

    /// H: the selected text painted everywhere (a Text Highlight); H again changes its color.
    pub fn mark_everywhere(self, swatch_at: Option<usize>) {
        let Some(sel) = self.marks.text_sel.get() else { return self.say("Select some text in a line first, then press H".into()) };
        self.change_kept("Highlighted everywhere", |k| {
            let key = log_core::unicode_text::fold(&sel.text);
            let now = k.highlights.iter().find(|h| h.key() == key).map(|h| h.color.clone());
            let color = match (swatch_at, now) {
                (Some(c), _) => c,
                (None, Some(now)) => (0..SWATCHES.len()).find(|&c| swatch(c) == now).map_or(k.color, |c| c + 1) % SWATCHES.len(),
                (None, None) => k.color,
            };
            k.color = color;
            add_text_highlight(&mut k.highlights, &sel.text, swatch(color));
        });
    }

    /// "Remove marker": the Markers under the selected text go.
    pub fn remove_marker(self) {
        let Some(sel) = self.marks.text_sel.get_untracked() else { return };
        self.remove_markers(sel.space, sel.row, sel.range);
    }

    /// The Markers of row `row` of `space` that overlap `range` (bytes of
    /// the stored text) go, with an Undo. How many went.
    pub fn remove_markers(self, space: u64, row: usize, range: std::ops::Range<usize>) -> usize {
        let mut gone = 0;
        self.change_kept("Marker removed", |k| {
            for m in k.markers.iter_mut().filter(|m| m.space == space && m.row == row) {
                let before = m.marks.len();
                m.marks.retain(|t| t.range.end <= range.start || t.range.start >= range.end);
                gone += before - m.marks.len();
            }
            k.markers.retain(|m| !m.marks.is_empty());
        });
        gone
    }

    /// The painted stretches of row `n` (bytes of its stored text, colors):
    /// its Markers over the Text Highlights.
    pub fn paint_of(self, n: usize, raw: &str) -> Vec<(std::ops::Range<usize>, u32)> {
        let Some(space) = self.space_id() else { return Vec::new() };
        let mut out: Vec<(std::ops::Range<usize>, u32)> = self.marks.hl_on.with(|h| h.matcher.ranges(raw).into_iter().map(|r| (r.range, paint_rgb(&r.color))).collect());
        self.marks.row_marks.with(|m| {
            for t in m.get(&(space, n)).into_iter().flatten() {
                out.retain(|(r, _)| r.end <= t.range.start || r.start >= t.range.end);
                out.push((t.range.clone(), paint_rgb(&t.color)));
            }
        });
        out.sort_by_key(|(r, _)| r.start);
        out
    }

    /// Switches the Text Highlight `key` on or off (the Highlights panel).
    pub fn flip_text_highlight(self, key: &str) {
        let mut v = self.marks.hl_off.get_untracked();
        match v.iter().position(|k| k == key) {
            Some(i) => {
                v.remove(i);
            }
            None => v.push(key.to_string()),
        }
        self.marks.hl_off.set(v);
    }

    /// Removes the Text Highlight `key` everywhere (⌘Z brings it back).
    pub fn remove_text_highlight(self, key: &str) {
        let key = key.to_string();
        self.change_kept("Removed the highlight everywhere", |k| k.highlights.retain(|h| h.key() != key));
    }

    /// Whether any Text Highlight is on or any Marker kept: else rows paint nothing.
    pub fn has_paint(self) -> bool {
        self.marks.hl_on.with(|h| !h.list.is_empty()) || self.marks.row_marks.with(|m| !m.is_empty())
    }

    /// The Selection Menu: what a right click on selected text adds to the
    /// system's menu (Copy is the system's). It reads what is selected, so
    /// it changes with it. A selection menu takes plain items only, so
    /// Color… shows the six colors in a menu of its own.
    pub fn text_menu(self) -> Vec<MenuItem> {
        let m = self.marks.menu.get();
        text_menu_items(&m)
            .into_iter()
            .map(|a| match a {
                None => MenuItem::separator(),
                Some(a) => MenuItem::new(a.label(Platform::current())).on_select(move || match a {
                    TextAct::Mark => self.mark_here(None),
                    TextAct::Everywhere => self.mark_everywhere(None),
                    TextAct::Color => self.color_menu(),
                    TextAct::RemoveMarker => self.remove_marker(),
                    TextAct::RemoveHighlight => {
                        if let Some(key) = self.marks.menu.get_untracked().highlight {
                            self.remove_text_highlight(&key);
                        }
                    }
                }),
            })
            .collect()
    }

    /// Color… (⌘⇧H) without a color: the six colors, for a Marker here or
    /// the text everywhere. Each item runs Color… again with its color
    /// (`more_cmds::highlight_color`).
    pub fn color_menu(self) {
        if self.marks.text_sel.get_untracked().is_none() {
            return self.say("Select some text in a line first, then pick its color".into());
        }
        let pick = move |color: &'static str, everywhere: bool| {
            let cx = crate::cmd_ctx::Ctx::shown(self).with_args(serde_json::json!({ "color": color, "everywhere": everywhere }));
            let _ = crate::more_cmds::highlight_color(&cx);
        };
        let mut items = Vec::new();
        for name in SWATCH_NAMES {
            items.push(MenuItem::new(format!("Mark here in {name}")).on_select(move || pick(name, false)));
        }
        items.push(MenuItem::separator());
        for name in SWATCH_NAMES {
            items.push(MenuItem::new(format!("Everywhere in {name}")).on_select(move || pick(name, true)));
        }
        let _ = popup_menu(items);
    }

    // ----- the Bookmarks tab's actions ----------------------------------------

    /// The Bookmarks as Markdown: a heading per Bookmark with its note, its
    /// lines in a code block (lines no longer held are left out).
    pub fn bookmarks_markdown(self) -> String {
        let Some(sp) = self.file.get() else { return String::new() };
        bookmarks_markdown_in(&sp, &self.bookmarks(), &self.space_name(), &[])
    }

    /// A Bookmark's file and the file's line numbers (1-based) of its first
    /// and last line (lines no longer held count by the number they had).
    /// Reads `file` untracked: a card tracks `build` instead, so a Live batch
    /// that only adds rows does not make it again.
    pub fn range_of(self, b: &Bookmark) -> (String, usize, usize) {
        let Some(sp) = self.file.get_untracked() else { return (String::new(), 0, 0) };
        range_in(&sp, b)
    }

    /// The card's Δt: from the earliest to the latest timestamp of its lines
    /// still held, with two of them or more.
    /// Reads `file` untracked, like [`Ws::range_of`].
    pub fn bookmark_span(self, b: &Bookmark) -> Option<crate::time_delta::Span> {
        self.file.with_untracked(|f| f.as_ref().and_then(|f| crate::time_delta::card_span(&f.space, &b.rows)))
    }

    pub fn copy_bookmarked(self) {
        let rows: Vec<usize> = self.bookmarks().iter().flat_map(|b| b.rows.iter().copied()).collect();
        let _ = set_clipboard_text(self.lines_text(&rows));
        self.say("Copied the bookmarked lines".into());
    }

    pub fn copy_markdown(self) {
        let n = self.bookmarks().len();
        let _ = set_clipboard_text(self.bookmarks_markdown());
        self.say(format!("Copied {} with notes as Markdown", crate::kit::plural(n, "bookmark")));
    }

    /// Export…: the Bookmarks saved as `<name>.md`, the Markdown with every
    /// note and the whole lines, beside the pictures of the list. The user
    /// picks one name; its `.md` or `.png` is dropped ([`export_names`]), so
    /// what is written never depends on the extension typed. The lines are
    /// read and written off the UI thread (`write_off_ui`).
    pub fn export_bookmarks(self) {
        if untracked(|| self.bookmarks()).is_empty() {
            return self.say("No bookmarks to export".into());
        }
        let name = format!("{}-bookmarks", self.space_name());
        self.root.run(|| {
            spawn(async move {
                let dialog = nsh_core::file_dialog::SaveDialog::new().file_name(name).title("Export the bookmarks");
                if let Ok(Some(path)) = pick_save_path(dialog).await {
                    let Some(sp) = self.file.get_untracked() else { return };
                    let list = untracked(|| self.bookmarks());
                    let title = self.space_name();
                    let names = export_names(&path);
                    // The pictures: laid out here (the text measurer and the Markers are
                    // the UI thread's), drawn by the engine, written with the Markdown
                    // off the UI thread. Where none can be drawn the Markdown is
                    // written all the same, with no link to a picture.
                    let pictures = untracked(|| {
                        let rows = crate::bookmarks_image::rows(&sp, &list, |n, raw| self.paint_of(n, raw));
                        crate::bookmarks_image::pictures(&rows, crate::bookmarks_image::PICTURE_W, &|font, text| measure_text(font, text).0)
                    });
                    let (pngs, no_picture) = match crate::bookmarks_image::render(&pictures).await {
                        Ok(pngs) => (pngs, None),
                        Err(why) => (Vec::new(), Some(why)),
                    };
                    let count = pngs.len();
                    let links: Vec<String> = (1..=count).filter_map(|i| names.image(i).file_name().map(|n| n.to_string_lossy().into_owned())).collect();
                    let to = names.clone();
                    let r = write_off_ui(move || {
                        for (i, png) in pngs.iter().enumerate() {
                            std::fs::write(to.image(i + 1), png)?;
                        }
                        std::fs::write(&to.markdown, bookmarks_markdown_in(&sp, &list, &title, &links))
                    })
                    .await;
                    match r {
                        Ok(()) => self.say(match no_picture {
                            None => format!("Saved the bookmarks to {} with {}", names.markdown.display(), crate::kit::plural(count, "picture")),
                            Some(why) => {
                                log::warn!("export bookmarks: no picture: {why}");
                                format!("Saved the bookmarks to {}; no picture could be drawn ({why})", names.markdown.display())
                            }
                        }),
                        Err(e) => {
                            log::warn!("export bookmarks failed: ({}): {}", names.markdown.display(), log_core::fail::describe(&e));
                            self.say(format!("Could not save: {e}"));
                        }
                    }
                }
            })
        });
    }

    pub fn bookmarks_menu(self, at: Point<Points>) {
        let items = vec![
            MenuItem::new("Copy as Markdown").on_select(move || self.copy_markdown()),
            MenuItem::new("Export…").on_select(move || self.export_bookmarks()),
        ];
        let _ = popup_menu_at(items, at);
    }
}

// ----- exports, off the UI thread ----------------------------------------------

/// The files an Export… of the Bookmarks writes, from the path the user picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportNames {
    /// The path without its `.md` or `.png` (any other extension stays part of the name).
    pub stem: std::path::PathBuf,
    /// `<stem>.md`.
    pub markdown: std::path::PathBuf,
}

impl ExportNames {
    /// `<stem>-<n>.png`, `n` from 1.
    pub fn image(&self, n: usize) -> std::path::PathBuf {
        let mut s = self.stem.clone().into_os_string();
        s.push(format!("-{n}.png"));
        s.into()
    }
}

/// The names of an Export… to `picked`: a `.md` or `.png` the user typed is
/// dropped, so `incident.md` gives `incident.md` and `incident-1.png`, never
/// `incident.md.png`; the extension does not choose what is written.
pub fn export_names(picked: &std::path::Path) -> ExportNames {
    let drop = picked.extension().is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("png"));
    let stem = if drop { picked.with_extension("") } else { picked.to_path_buf() };
    let mut md = stem.clone().into_os_string();
    md.push(".md");
    ExportNames { stem, markdown: md.into() }
}

/// Rows `rows` of `sp` as stored, one a line (blocking: they are read).
pub fn lines_text_in(sp: &SharedSpace, rows: &[usize]) -> String {
    rows.iter().filter_map(|&r| sp.space.raw(r).map(|(t, _)| t)).collect::<Vec<_>>().join("\n")
}

/// A Bookmark's file and its first and last line numbers ([`Ws::range_of`]).
pub fn range_in(sp: &SharedSpace, b: &Bookmark) -> (String, usize, usize) {
    let line = |r: usize| sp.space.place(r).map_or(r + 1, |(_, l)| l + 1);
    let mut nums: Vec<usize> = b.gone.iter().map(|g| g.line).chain(b.rows.iter().map(|&r| line(r))).collect();
    nums.sort_unstable();
    let file = match b.rows.first() {
        Some(&r) => sp.space.place(r).map(|(f, _)| sp.space.files[f].name.clone()).unwrap_or_default(),
        None => b.gone.first().map(|g| g.name.clone()).unwrap_or_default(),
    };
    (file, nums.first().copied().unwrap_or(0), nums.last().copied().unwrap_or(0))
}

/// "10:00:12 · 2.4 s": the time of a card's first line held, then the Δt of
/// its lines when two of them or more have a timestamp. What the card's head
/// shows ([`crate::bookmarks`]) and the Markdown's step heading (blocking:
/// it reads the lines).
pub fn card_time_in(sp: &SharedSpace, b: &Bookmark) -> String {
    let time = b.rows.first().and_then(|&r| sp.space.parsed(r, 1).first().map(|r| clock(r.time()))).unwrap_or_default();
    match crate::time_delta::card_span(&sp.space, &b.rows) {
        Some(span) if time.is_empty() => span.text(),
        Some(span) => format!("{time} · {}", span.text()),
        None => time,
    }
}

/// A code fence longer than any run of backticks in `body`, so a log line
/// with ``` in it does not end the block.
fn fence_for(body: &str) -> String {
    let (mut run, mut longest) = (0usize, 0usize);
    for c in body.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    "`".repeat((longest + 1).max(3))
}

/// The Bookmarks `list` as Markdown ([`Ws::bookmarks_markdown`]; blocking):
/// one step per Bookmark, in the order of the Bookmarks tab. Its heading has
/// the number, the file and line range, the time and the Δt; the note is its
/// own quote, "Why these lines matter", not part of the heading; the lines
/// still held follow in a code block with their numbers in the file, whole
/// (lines no longer held are left out). `images` are the files of the
/// list's picture ([`crate::bookmarks_image`]), linked at the top; none for
/// the clipboard, which has no files beside it.
pub fn bookmarks_markdown_in(sp: &SharedSpace, list: &[Bookmark], title: &str, images: &[String]) -> String {
    let mut out = format!("# {title} — Bookmarks\n\n");
    for image in images {
        out.push_str(&format!("![Bookmarks]({image})\n\n"));
    }
    for (i, b) in list.iter().enumerate() {
        let (file, lo, hi) = range_in(sp, b);
        let range = if hi != lo { format!("{lo}–{hi}") } else { lo.to_string() };
        out.push_str(&format!("## Step {} · {file} : {range}", i + 1));
        let time = card_time_in(sp, b);
        if !time.is_empty() {
            out.push_str(&format!(" · {time}"));
        }
        if let Some(by) = &b.by {
            out.push_str(&format!(" · by {by}"));
        }
        out.push_str("\n\n");
        if !b.note.trim().is_empty() {
            for (n, line) in b.note.lines().enumerate() {
                let head = if n == 0 { "**Why these lines matter:** " } else { "" };
                out.push_str(&format!("> {head}{line}\n"));
            }
            out.push('\n');
        }
        if !b.rows.is_empty() {
            let numbered: Vec<(usize, String)> = b.rows.iter().filter_map(|&r| sp.space.raw(r).map(|(t, _)| (sp.space.place(r).map_or(r + 1, |(_, l)| l + 1), t.to_string()))).collect();
            let width = numbered.iter().map(|(n, _)| n.to_string().len()).max().unwrap_or(1);
            let body = numbered.iter().map(|(n, t)| format!("{n:>width$}  {t}")).collect::<Vec<_>>().join("\n");
            let fence = fence_for(&body);
            out.push_str(&format!("{fence}\n{body}\n{fence}\n\n"));
        }
    }
    out
}

/// Runs `write` (reading lines and writing a file) on a thread of the
/// blocking pool, not the UI thread: an export of many lines does not
/// freeze the window. A write that could not run says so as an error.
pub async fn write_off_ui(write: impl FnOnce() -> std::io::Result<()> + Send + 'static) -> std::io::Result<()> {
    #[cfg(any(test, feature = "testing"))]
    let write = {
        let ui = std::thread::current().id();
        move || {
            crate::probe::export_on(std::thread::current().id() != ui);
            write()
        }
    };
    blocking(write).await.unwrap_or_else(|e| Err(std::io::Error::other(e.to_string())))
}

/// The keys of line selection, Bookmarks and Markers (bound in the root component).
/// B, ⇧B, M, H and ⌘⇧H are commands of the palette's registry (`more_cmds`), which binds them.
pub fn keys(w: Ws) {
    on_key("mod+z", move |_| w.undo());
    on_key("mod+c", move |_| w.copy());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::SpaceFile;
    use log_core::space_view::ParsedFile;

    const API: &str = "2026-12-08 10:00:00.000 INFO [DB] open\n\
2026-12-08 10:00:01.000 INFO [API] request\n\
2026-12-08 10:00:01.240 ERROR [DB] query failed\n\
    at db.Pool.run\n\
2026-12-08 10:00:01.252 WARN [API] slow\n";

    fn shared(text: &str) -> SharedSpace {
        let files = vec![SpaceFile::read("api.log".to_string(), "api.log".into(), ParsedFile::from_text(text))];
        SharedSpace { id: 1, space: Arc::new(crate::space::Space::of_read("s".into(), files, crate::space::Reading::default(), 4, 2)), part: None }
    }

    fn bookmark(rows: &[usize], note: &str) -> Bookmark {
        Bookmark::new(1, 1, rows.to_vec(), note.to_string(), 1, None)
    }

    #[test]
    fn the_markdown_has_a_step_per_bookmark_with_its_note_apart_from_the_heading() {
        let sp = shared(API);
        let md = bookmarks_markdown_in(&sp, &[bookmark(&[1, 2], "the gateway fails\nbefore the retry"), bookmark(&[4], "")], "payments", &[]);
        assert!(md.starts_with("# payments — Bookmarks\n\n"), "{md}");
        // The heading: number, file, range, first time, Δt. The note is not in it.
        assert!(md.contains("## Step 1 · api.log : 2–3 · 10:00:01 · 240 ms\n\n"), "{md}");
        assert!(md.contains("> **Why these lines matter:** the gateway fails\n> before the retry\n\n"), "{md}");
        // The lines, numbered as in the file, whole.
        assert!(md.contains("```\n2  2026-12-08 10:00:01.000 INFO [API] request\n3  2026-12-08 10:00:01.240 ERROR [DB] query failed\n```\n"), "{md}");
        // No note: no quote; one line: no Δt.
        let step2 = md.split("## Step 2").nth(1).expect("a second step");
        assert!(step2.starts_with(" · api.log : 5 · 10:00:01\n"), "{step2}");
        assert!(!step2.contains("Why these lines matter"), "{step2}");
    }

    #[test]
    fn a_long_line_is_not_cut_in_the_markdown() {
        let long = format!("2026-12-08 10:00:00.000 ERROR {}", "x".repeat(600));
        let sp = shared(&long);
        let md = bookmarks_markdown_in(&sp, &[bookmark(&[0], "n")], "s", &[]);
        assert!(md.contains(&"x".repeat(600)), "the 600 characters are all there");
    }

    #[test]
    fn lines_no_longer_held_stay_out_of_the_code_block_but_in_the_range() {
        let sp = shared(API);
        let mut b = bookmark(&[4], "why");
        b.gone = vec![Gone { file: 0, seq: 0, line: 1, name: "api.log".into() }].into();
        let md = bookmarks_markdown_in(&sp, &[b], "s", &[]);
        assert!(md.contains("## Step 1 · api.log : 1–5"), "the range counts the line that left: {md}");
        assert_eq!(md.matches("```").count(), 2, "one block: {md}");
        // Every line gone: the step and its note stay, no block.
        let mut all_gone = bookmark(&[], "still why");
        all_gone.gone = vec![Gone { file: 0, seq: 0, line: 7, name: "api.log".into() }].into();
        let md = bookmarks_markdown_in(&sp, &[all_gone], "s", &[]);
        assert!(md.contains("## Step 1 · api.log : 7") && md.contains("still why") && !md.contains("```"), "{md}");
    }

    #[test]
    fn the_pictures_are_linked_for_an_export_and_not_for_the_clipboard() {
        let sp = shared(API);
        let list = [bookmark(&[1], "n")];
        let with = bookmarks_markdown_in(&sp, &list, "s", &["s-1.png".to_string(), "s-2.png".to_string()]);
        assert!(with.contains("![Bookmarks](s-1.png)\n\n![Bookmarks](s-2.png)\n\n## Step 1"), "{with}");
        assert!(!bookmarks_markdown_in(&sp, &list, "s", &[]).contains("!["));
    }

    #[test]
    fn a_fence_is_longer_than_the_backticks_in_the_lines() {
        assert_eq!(fence_for("plain"), "```");
        assert_eq!(fence_for("has ``` inside"), "````");
        let sp = shared("2026-12-08 10:00:00.000 INFO ```code``` here\n");
        let md = bookmarks_markdown_in(&sp, &[bookmark(&[0], "")], "s", &[]);
        assert!(md.contains("````\n1  2026-12-08 10:00:00.000 INFO ```code``` here\n````\n"), "{md}");
    }

    #[test]
    fn an_export_drops_the_md_or_png_the_user_typed_and_nothing_else() {
        let n = export_names(std::path::Path::new("/t/incident.md"));
        assert_eq!((n.markdown.to_str(), n.image(1).to_str()), (Some("/t/incident.md"), Some("/t/incident-1.png")));
        let n = export_names(std::path::Path::new("/t/incident.PNG"));
        assert_eq!((n.markdown.to_str(), n.image(2).to_str()), (Some("/t/incident.md"), Some("/t/incident-2.png")));
        let n = export_names(std::path::Path::new("/t/payments-bookmarks"));
        assert_eq!((n.markdown.to_str(), n.image(1).to_str()), (Some("/t/payments-bookmarks.md"), Some("/t/payments-bookmarks-1.png")));
        // Another extension is part of the name: the extension chooses nothing.
        let n = export_names(std::path::Path::new("/t/run.v2"));
        assert_eq!(n.markdown.to_str(), Some("/t/run.v2.md"));
    }

    #[test]
    fn runs_split_where_rows_are_not_next_to_each_other() {
        assert_eq!(runs(&[1, 2, 3, 7, 9, 10]), vec![vec![1, 2, 3], vec![7], vec![9, 10]]);
        assert!(runs(&[]).is_empty());
    }

    #[test]
    fn bookmarks_and_markers_made_by_an_agent_name_it() {
        let mut k = Kept::default();
        let ids = k.bookmark_runs(1, &[2, 3, 7], "why", 1, Some("Claude Code"));
        assert_eq!(ids.len(), 2);
        assert_eq!(k.last, ids.last().copied());
        assert!(k.bookmarks.iter().all(|b| b.by.as_deref() == Some("Claude Code") && b.note == "why"));
        k.bookmark_runs(1, &[9], "", 1, None);
        assert_eq!(k.bookmarks.last().unwrap().by, None);
        // A Marker cut by another keeps who made what is left of it.
        assert!(k.mark(1, 4, 0..10, swatch(0), Some("Claude Code".into())));
        assert!(k.mark(1, 4, 2..4, swatch(1), None));
        let by: Vec<Option<&str>> = k.markers[0].marks.iter().map(|m| m.by.as_deref()).collect();
        assert_eq!(by, [Some("Claude Code"), None, Some("Claude Code")]);
        assert!(!k.mark(1, 5, 3..3, swatch(0), None));
        assert_eq!(k.markers.len(), 1, "an empty range adds no row");
    }

    #[test]
    fn a_cell_is_found_in_its_line_once_or_last() {
        let raw = "10:00 ERROR DB DB down";
        assert_eq!(CellAt::At(6).resolve(raw, "ERROR"), Some(6));
        assert_eq!(CellAt::Find.resolve(raw, "ERROR"), Some(6));
        assert_eq!(CellAt::Find.resolve(raw, "DB"), None, "twice: not a guess");
        assert_eq!(CellAt::FindLast.resolve(raw, "DB down"), Some(15));
        assert_eq!(CellAt::Outside.resolve(raw, "ERROR"), None);
    }

    #[test]
    fn the_selection_menu_has_copy_colors_and_removals_only() {
        let labels = |m: &TextMenu| text_menu_items(m).into_iter().map(|a| a.map_or("—".to_string(), |a| a.label(Platform::MacOs))).collect::<Vec<_>>();
        // Over two lines (or not in a line): Copy alone.
        assert!(text_menu_items(&TextMenu::default()).is_empty());
        let plain = TextMenu { colors: true, ..TextMenu::default() };
        assert_eq!(labels(&plain), vec!["Mark here  M", "Highlight everywhere  H", "—", "Color…  ⌘⇧H"]);
        assert_eq!(TextAct::Color.label(Platform::Windows), "Color…  Ctrl+Shift+H");
        let on = TextMenu { colors: true, marker: true, highlight: Some("timeout".into()) };
        assert_eq!(labels(&on)[4..], ["—", "Remove marker", "Remove highlight"]);
        for l in labels(&on) {
            assert!(!l.contains("rows where") && !l.contains("Show only") && !l.contains("Hide"), "{l}");
        }
    }

    #[test]
    fn the_selection_menu_sees_the_marker_and_highlight_it_is_on() {
        let sel = TextSel { space: 1, row: 4, range: 6..11, text: "ERROR".into() };
        let mut k = Kept::default();
        assert_eq!(text_menu_of(&k, &sel), TextMenu { colors: true, ..TextMenu::default() });
        k.markers.push(RowMarks { space: 1, row: 4, marks: vec![TextMarker { range: 8..10, color: swatch(0), by: None }] });
        add_text_highlight(&mut k.highlights, "err", swatch(1));
        let m = text_menu_of(&k, &sel);
        assert!(m.marker);
        assert_eq!(m.highlight.as_deref(), Some("err"));
        let other = TextSel { row: 5, text: "INFO".into(), ..sel };
        assert_eq!(text_menu_of(&k, &other), TextMenu { colors: true, ..TextMenu::default() });
    }

    #[test]
    fn add_to_bookmark_lists_the_last_used_first() {
        let bm = |id, note: &str| Bookmark { id, space: 1, rows: vec![id as usize].into(), note: note.into(), list: 1, gone: Default::default(), by: None };
        let bms = vec![bm(10, ""), bm(11, "timeouts"), bm(12, "")];
        assert_eq!(add_to_items(&bms, Some(11), Platform::MacOs), vec![(11, "Bookmark 2 · timeouts  ⇧B".to_string()), (10, "Bookmark 1".to_string()), (12, "Bookmark 3".to_string())]);
        assert_eq!(add_to_items(&bms, Some(11), Platform::Windows)[0].1, "Bookmark 2 · timeouts  Shift+B");
        assert!(add_to_items(&[], None, Platform::MacOs).is_empty());
    }

    #[test]
    fn move_to_lists_the_other_lists_only() {
        assert_eq!(move_to_items(&[1, 2, 4], 2), vec![1, 4]);
        assert!(move_to_items(&[1], 1).is_empty(), "one list: no Move to");
    }

    #[test]
    fn utf16_offsets_become_bytes() {
        assert_eq!(utf16_to_byte("aé b", 2), 3);
        assert_eq!(utf16_to_byte("abc", 9), 3);
    }

    #[test]
    fn the_highlight_matcher_is_compiled_again_only_when_highlights_change() {
        let rt = nsh_core::element::Runtime::default();
        let _in = rt.enter();
        let (_owner, m) = nsh_core::element::reactive::create_root(Marks::new);
        let matcher = || m.hl_on.with(|h| h.matcher.clone());
        assert!(m.hl_on.with(|h| h.list.is_empty()));
        m.kept.update(|k| {
            add_text_highlight(&mut k.highlights, "timeout", swatch(0));
            add_text_highlight(&mut k.highlights, "conn", swatch(1));
        });
        let first = matcher();
        assert_eq!(first.ranges("conn timeout").len(), 2);
        assert!(Arc::ptr_eq(&first, &matcher()), "read again: the same");
        // Bookmarks and Markers are in `kept` too: nothing is compiled again.
        m.kept.update(|k| {
            k.bookmarks.push(Bookmark { id: 1, space: 1, rows: vec![3].into(), note: String::new(), list: 1, gone: Default::default(), by: None });
            k.markers.push(RowMarks { space: 1, row: 3, marks: vec![TextMarker { range: 0..2, color: swatch(2), by: None }] });
        });
        assert!(Arc::ptr_eq(&first, &matcher()), "a Bookmark or Marker compiles nothing");
        // A switch or a color does.
        m.hl_off.set(vec!["conn".into()]);
        let off = matcher();
        assert!(!Arc::ptr_eq(&first, &off));
        assert_eq!(off.ranges("conn timeout").len(), 1);
        m.hl_off.set(Vec::new());
        m.kept.update(|k| {
            add_text_highlight(&mut k.highlights, "conn", swatch(3));
        });
        let recolored = matcher();
        assert!(!Arc::ptr_eq(&off, &recolored));
        assert_eq!(recolored.ranges("conn").first().map(|r| r.color.clone()), Some(swatch(3)));
    }

    #[test]
    fn markers_are_found_by_space_and_row() {
        let mk = |space, row, c| RowMarks { space, row, marks: vec![TextMarker { range: 0..1, color: swatch(c), by: None }] };
        let ix = row_mark_index(&[mk(1, 3, 0), mk(2, 3, 1), mk(1, 4, 2), mk(1, 3, 4)]);
        assert_eq!(ix.len(), 3);
        assert_eq!(ix.get(&(1, 3)).map(|m| m[0].color.clone()), Some(swatch(0)), "the first, as the scan found it");
        assert_eq!(ix.get(&(2, 3)).map(|m| m[0].color.clone()), Some(swatch(1)));
        assert!(!ix.contains_key(&(2, 4)));
        // Kept up to date with the Markers.
        let rt = nsh_core::element::Runtime::default();
        let _in = rt.enter();
        let (_owner, m) = nsh_core::element::reactive::create_root(Marks::new);
        assert!(m.row_marks.with(|i| i.is_empty()));
        m.kept.update(|k| k.markers.push(mk(7, 9, 5)));
        assert_eq!(m.row_marks.with(|i| i.get(&(7, 9)).cloned()), Some(mk(7, 9, 5).marks));
        // A Bookmark, its note or a Text Highlight builds no lookup again.
        let index = m.row_marks.with(Arc::clone);
        m.kept.update(|k| k.bookmarks.push(Bookmark { id: 1, space: 7, rows: vec![9].into(), note: String::new(), list: 1, gone: Default::default(), by: None }));
        m.kept.update(|k| k.bookmarks[0].note = "why".into());
        m.kept.update(|k| {
            add_text_highlight(&mut k.highlights, "timeout", swatch(1));
        });
        assert!(Arc::ptr_eq(&index, &m.row_marks.with(Arc::clone)), "the same lookup");
        // A Marker does.
        m.kept.update(|k| k.markers.push(mk(7, 10, 2)));
        assert!(!Arc::ptr_eq(&index, &m.row_marks.with(Arc::clone)));
        assert!(m.row_marks.with(|i| i.contains_key(&(7, 10))));
    }
}

/// Text with Syntax Color, and `paint` (bytes of `line`, colors) behind it:
/// Markers and Text Highlights.
pub(crate) fn painted(line: &str, size: f32, paint: &[(std::ops::Range<usize>, u32)]) -> nsh_core::element::Text {
    use crate::file::spans_of;
    use crate::kit::pal;
    use crate::kit::mono;
    if paint.is_empty() {
        return crate::kit::colored(line, size);
    }
    let syn: Vec<crate::layers::Span> = spans_of(line).into_iter().map(|sp| (sp.start..sp.end, sp.color)).collect();
    let out = mono("").text_size(px(size)).text_color(rgb(pal::SYN_TEXT.get()));
    crate::layers::render_layers(line, out, 0..line.len(), &[&syn, paint], |on| crate::layers::Paint { fg: on[0], bg: on[1], hit: false, id: None })
}
