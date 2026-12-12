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
use crate::state::{Undo, Ws};
use log_core::marker::{TextMarker, add_marker};
use log_core::palette::{HighlightColor, Hue, Shade, Tone};
use log_core::text_highlight::{HighlightMatcher, TextHighlight, add_text_highlight};
use nsh_core::element::desktop::{MenuItem, popup_menu, popup_menu_at};
use nsh_core::prelude::*;

/// The colors of "Mark here" and "Everywhere", in the order M cycles them.
pub const SWATCHES: [Hue; 6] = [Hue::Orange, Hue::Amber, Hue::Green, Hue::Cyan, Hue::Purple, Hue::Pink];
pub const SWATCH_NAMES: [&str; 6] = ["Orange", "Amber", "Green", "Cyan", "Purple", "Pink"];

/// What "… rows where…" of the selection menu does with the selected text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowsWhere {
    ShowOnly,
    Hide,
    Highlight,
}

pub fn swatch(i: usize) -> HighlightColor {
    HighlightColor::palette(SWATCHES[i % SWATCHES.len()], Shade::Medium)
}

pub fn paint_rgb(c: &HighlightColor) -> u32 {
    c.rgb(Tone::Light)
}

/// Lines kept by hand in one Log Space, with a note.
#[derive(Clone, PartialEq, Debug)]
pub struct Bookmark {
    pub id: u64,
    pub space: u64,
    /// Rows of the space's view, sorted, no repeats.
    pub rows: Vec<usize>,
    pub note: String,
    /// The Bookmarks list of the Bottom View it is in (the first is 1).
    pub list: u32,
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
    pub markers: Vec<RowMarks>,
    pub highlights: Vec<TextHighlight>,
    /// The swatch M paints with: the one used last.
    pub color: usize,
}

/// Text selected in a cell or the Inspector: a row, and bytes of its stored text.
#[derive(Clone, PartialEq, Debug)]
pub struct TextSel {
    pub space: u64,
    pub row: usize,
    pub range: std::ops::Range<usize>,
    pub text: String,
}

/// Which tab the Focus Pane (the Bottom View) shows: the Terminal and the
/// Inspector are tabs there too while `panels` puts them in a tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FpTab {
    Focus,
    Bookmarks,
    Terminal,
    Inspector,
}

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
    pub text_sel: Signal<Option<TextSel>>,
    pub tab: Signal<FpTab>,
    /// The gaps opened in Bookmark cards: (Bookmark, the row after the gap).
    pub open_gaps: Signal<Vec<(u64, usize)>>,
    /// The Bookmark whose ⋮⋮ is held, to reorder.
    pub card_drag: Signal<Option<u64>>,
    /// Text Highlights switched off in the Highlights panel (by key): kept, not painted.
    pub hl_off: Signal<Vec<String>>,
}

impl Marks {
    pub fn new() -> Self {
        Marks {
            kept: signal(Kept { next_id: 1, ..Kept::default() }),
            lines: signal(Vec::new()),
            anchor: signal(None),
            drag: signal(None),
            hover: signal(None),
            text_sel: signal(None),
            tab: signal(FpTab::Focus),
            open_gaps: signal(Vec::new()),
            card_drag: signal(None),
            hl_off: signal(Vec::new()),
        }
    }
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
    fn space_id(self) -> Option<u64> {
        self.file.with(|f| f.as_ref().map(|f| f.key()))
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

    // ----- lines selected in the gutter --------------------------------------

    /// A click in the gutter: one line; with Shift the lines from the last
    /// click; with ⌘ (Ctrl elsewhere) that line added or taken out.
    pub fn gutter_press(self, n: usize, shift: bool, add: bool) {
        let Marks { lines, anchor, .. } = self.marks;
        if shift {
            let from = anchor.get().unwrap_or(n);
            lines.set((from.min(n)..=from.max(n)).collect());
        } else if add {
            let mut v = lines.get();
            match v.binary_search(&n) {
                Ok(i) => {
                    v.remove(i);
                }
                Err(i) => v.insert(i, n),
            }
            lines.set(v);
            anchor.set(Some(n));
        } else {
            lines.set(vec![n]);
            anchor.set(Some(n));
        }
        self.selected.set(Some(n));
    }

    /// The mouse went down on a gutter, at `y` in the window: a drag from there selects lines.
    pub fn gutter_down(self, n: usize, y: f32) {
        self.marks.drag.set(Some((n, y)));
    }

    /// The mouse, held down, is at `y` in the window: the lines from where
    /// it went down to the row it is over are selected.
    pub fn gutter_drag_to(self, y: f32, row_h: f32) {
        let Marks { lines, drag, anchor, .. } = self.marks;
        let Some((from, y0)) = drag.get() else { return };
        let last = self.line_count().saturating_sub(1) as i64;
        let to = (from as i64 + ((y - y0) / row_h).round() as i64).clamp(0, last.max(0)) as usize;
        if to == from && lines.with(|v| v.len() <= 1) {
            return;
        }
        lines.set((from.min(to)..=from.max(to)).collect());
        anchor.set(Some(from));
    }

    pub fn gutter_up(self) {
        self.marks.drag.set(None);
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
                    for run in runs(&rows) {
                        let id = k.next_id;
                        k.next_id += 1;
                        k.bookmarks.push(Bookmark { id, space, rows: run, note: note.clone(), list });
                        k.last = Some(id);
                    }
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

    pub fn add_to_bookmark(self, id: u64, rows: Vec<usize>) {
        if rows.is_empty() {
            return;
        }
        let n = self.bookmark_number(id).unwrap_or(0);
        self.change_kept(format!("Added to bookmark {n}"), |k| {
            if let Some(b) = k.bookmarks.iter_mut().find(|b| b.id == id) {
                merge_rows(&mut b.rows, &rows);
            }
            k.last = Some(id);
        });
        self.marks.lines.set(Vec::new());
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

    /// Sets the rows of Bookmark `id` (a line taken out, lines added around it).
    pub fn set_bookmark_rows(self, id: u64, rows: Vec<usize>) {
        if rows.is_empty() {
            return self.remove_bookmark(id);
        }
        self.change_kept("Bookmark changed", |k| {
            if let Some(b) = k.bookmarks.iter_mut().find(|b| b.id == id) {
                b.rows = rows;
            }
        });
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
        rows.iter().filter_map(|&r| sp.space.raw(r).map(|(t, _)| t)).collect::<Vec<_>>().join("\n")
    }

    /// Open in new tab: `rows` of the shown Log Space as a Log Space of
    /// their own ("api-prod · bookmarks"), read from a copy kept under the
    /// config folder; the files they came from are unchanged.
    pub fn open_lines_in_tab(self, rows: &[usize], what: &str) {
        if rows.is_empty() {
            return self.say("No lines to open".into());
        }
        let name = format!("{} · {what}", self.space_name());
        let dir = crate::picker::config_dir().join("tabs");
        let path = dir.join(format!("{}-{}.log", what, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())));
        let text = self.lines_text(rows) + "\n";
        match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, text)) {
            Ok(()) => {
                let taken = self.names_taken();
                let name = crate::space::numbered(&name, &taken);
                self.open_space_as(vec![path], None, Some(name.clone()), vec![name]);
            }
            Err(e) => self.say(format!("Could not open the lines: {e}")),
        }
    }

    pub fn copy_lines(self) {
        let rows = self.lines_for(None);
        if rows.is_empty() {
            return;
        }
        let _ = set_clipboard(self.lines_text(&rows));
        self.say(format!("Copied {} line{}", rows.len(), if rows.len() == 1 { "" } else { "s" }));
    }

    /// The menu of a right click on a line: on the selected lines when it is one of them.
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
        let bms = self.bookmarks();
        let last = self.marks.kept.with(|k| k.last);
        for (i, b) in bms.iter().enumerate() {
            let id = b.id;
            let note = if b.note.is_empty() { String::new() } else { format!(" · {}", b.note) };
            let key = if Some(id) == last { "  ⇧B" } else { "" };
            items.push(MenuItem::new(format!("Add to bookmark {}{note}{key}", i + 1)).on_select(move || self.add_to_bookmark(id, self.lines_for(None))));
        }
        // The Log Format of the line's file.
        if let Some(path) = self.file.with_untracked(|f| f.as_ref().and_then(|sp| sp.space.place(n).and_then(|(fi, _)| sp.space.files.get(fi).map(|f| f.path.clone())))) {
            items.push(MenuItem::separator());
            items.push(MenuItem::new("Log Format…").on_select(move || crate::log_format_ui::open_file_format(self, &path)));
        }
        let _ = popup_menu_at(items, at);
    }

    // ----- Markers and Text Highlights ---------------------------------------

    /// What a selectable cell or the Inspector reports: `start` (UTF-16) in
    /// `shown`, which starts at byte `offset` of row `n`'s stored text.
    pub fn text_selected(self, n: usize, shown: &str, offset: usize, text: &str, start: Option<u32>) {
        let Some(space) = self.space_id() else { return };
        if text.is_empty() || text.contains('\n') {
            self.marks.text_sel.set(None);
            return;
        }
        // Selecting text in a row makes it the current line (a drag is no click).
        if self.selected.get_untracked() != Some(n) {
            self.selected.set(Some(n));
        }
        let begin = match start {
            Some(s) => utf16_to_byte(shown, s),
            None => shown.find(text).unwrap_or(0),
        };
        let end = (begin + text.len()).min(shown.len());
        self.marks.text_sel.set(Some(TextSel { space, row: n, range: offset + begin..offset + end, text: text.to_string() }));
    }

    /// M: a Marker on the selected text in the color used last; on a
    /// Marker already there, the next color.
    pub fn mark_here(self, swatch_at: Option<usize>) {
        let Some(sel) = self.marks.text_sel.get() else { return self.say("Select some text in a line first, then press M".into()) };
        self.change_kept("Marked", |k| {
            let i = k.markers.iter().position(|m| m.space == sel.space && m.row == sel.row);
            let same = i.and_then(|i| k.markers[i].marks.iter().position(|m| m.range == sel.range));
            let color = match (swatch_at, same) {
                (Some(c), _) => c,
                (None, Some(j)) => {
                    let now = &k.markers[i.unwrap()].marks[j].color;
                    (0..SWATCHES.len()).find(|&c| &swatch(c) == now).map_or(k.color, |c| c + 1) % SWATCHES.len()
                }
                (None, None) => k.color,
            };
            k.color = color;
            let row = match i {
                Some(i) => &mut k.markers[i],
                None => {
                    k.markers.push(RowMarks { space: sel.space, row: sel.row, marks: Vec::new() });
                    k.markers.last_mut().unwrap()
                }
            };
            add_marker(&mut row.marks, sel.range.clone(), swatch(color));
        });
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

    /// The painted stretches of row `n` (bytes of its stored text, colors):
    /// its Markers over the Text Highlights.
    pub fn paint_of(self, n: usize, raw: &str) -> Vec<(std::ops::Range<usize>, u32)> {
        let Some(space) = self.space_id() else { return Vec::new() };
        self.marks.kept.with(|k| {
            let mut out: Vec<(std::ops::Range<usize>, u32)> = Vec::new();
            let off = self.marks.hl_off.get();
            let on: Vec<TextHighlight> = k.highlights.iter().filter(|h| !off.contains(&h.key())).cloned().collect();
            if !on.is_empty() {
                for r in HighlightMatcher::new(&on).ranges(raw) {
                    out.push((r.range, paint_rgb(&r.color)));
                }
            }
            if let Some(m) = k.markers.iter().find(|m| m.space == space && m.row == n) {
                for t in &m.marks {
                    out.retain(|(r, _)| r.end <= t.range.start || r.start >= t.range.end);
                    out.push((t.range.clone(), paint_rgb(&t.color)));
                }
            }
            out.sort_by_key(|(r, _)| r.start);
            out
        })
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

    pub fn has_paint(self) -> bool {
        self.marks.kept.with(|k| !k.highlights.is_empty() || !k.markers.is_empty())
    }

    /// The items a right click on selected text adds to the system's menu
    /// (Copy is the system's). A selection menu takes plain items only, so
    /// Color… shows the six colors in a menu of its own.
    pub fn text_menu(self) -> Vec<MenuItem> {
        vec![
            MenuItem::new("Mark here  M").on_select(move || self.mark_here(None)),
            MenuItem::new("Everywhere  H").on_select(move || self.mark_everywhere(None)),
            MenuItem::separator(),
            MenuItem::new("Color…  ⌘⇧H").on_select(move || self.color_menu()),
            MenuItem::separator(),
            MenuItem::new("Show only rows where…").on_select(move || self.rows_where(RowsWhere::ShowOnly)),
            MenuItem::new("Hide rows where…").on_select(move || self.rows_where(RowsWhere::Hide)),
            MenuItem::new("Highlight rows where…").on_select(move || self.rows_where(RowsWhere::Highlight)),
        ]
    }

    /// Color… (⌘⇧H): the six colors, for a Marker here or the text everywhere.
    pub fn color_menu(self) {
        if self.marks.text_sel.get_untracked().is_none() {
            return self.say("Select some text in a line first, then pick its color".into());
        }
        let mut items = Vec::new();
        for (i, name) in SWATCH_NAMES.iter().enumerate() {
            items.push(MenuItem::new(format!("Mark here in {name}")).on_select(move || self.mark_here(Some(i))));
        }
        items.push(MenuItem::separator());
        for (i, name) in SWATCH_NAMES.iter().enumerate() {
            items.push(MenuItem::new(format!("Everywhere in {name}")).on_select(move || self.mark_everywhere(Some(i))));
        }
        let _ = popup_menu(items);
    }

    /// Show only / Hide / Highlight rows whose MESSAGE has the selected text:
    /// a condition of the Filter, or a Highlight Rule; the right dock shows it.
    pub fn rows_where(self, how: RowsWhere) {
        let Some(sel) = self.marks.text_sel.get_untracked() else { return self.say("Select some text in a line first".into()) };
        let text = sel.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let fh = self.fh;
        match how {
            RowsWhere::ShowOnly | RowsWhere::Hide => {
                let hide = how == RowsWhere::Hide;
                fh.edit(|f| f.apply_from_selection(log_core::highlight::MESSAGE_COLUMN, &text, true, hide));
                let mut shown = fh.shown.get_untracked();
                if !shown.iter().any(|k| k == log_core::highlight::MESSAGE_COLUMN) {
                    shown.push(log_core::highlight::MESSAGE_COLUMN.to_string());
                    fh.shown.set(shown);
                }
                self.panel.set(crate::state::Panel::Filter);
                self.say(format!("Filter: {} rows where MESSAGE has “{text}”", if hide { "hides" } else { "shows only" }));
            }
            RowsWhere::Highlight => {
                if let Err(e) = fh.add_rule_text(&format!("MESSAGE = {text}")) {
                    return self.say(e);
                }
                self.panel.set(crate::state::Panel::Highlights);
                self.say(format!("Highlighted rows where MESSAGE has “{text}”"));
            }
        }
        self.side.set(true);
    }

    // ----- the Bookmarks tab's actions ----------------------------------------

    /// The Bookmarks as Markdown: a heading per Bookmark with its note, its lines in a code block.
    pub fn bookmarks_markdown(self) -> String {
        let Some(sp) = self.file.get() else { return String::new() };
        let mut out = String::new();
        for (i, b) in self.bookmarks().iter().enumerate() {
            let (file, lo, hi) = self.range_of(b);
            let time = sp.space.parsed(b.rows[0], 1).first().map(|r| clock(&r.time)).unwrap_or_default();
            let note = if b.note.is_empty() { String::new() } else { format!(" — {}", b.note) };
            out.push_str(&format!("### {}. {file} : {}{}{} {time}\n\n```\n", i + 1, lo, if hi != lo { format!("–{hi}") } else { String::new() }, note));
            out.push_str(&self.lines_text(&b.rows));
            out.push_str("\n```\n\n");
        }
        out
    }

    /// A Bookmark's file and the file's line numbers (1-based) of its first and last line.
    pub fn range_of(self, b: &Bookmark) -> (String, usize, usize) {
        let Some(sp) = self.file.get() else { return (String::new(), 0, 0) };
        let line = |r: usize| sp.space.place(r).map_or(r + 1, |(_, l)| l + 1);
        let file = sp.space.place(b.rows[0]).map(|(f, _)| sp.space.files[f].name.clone()).unwrap_or_default();
        (file, line(b.rows[0]), line(*b.rows.last().unwrap()))
    }

    pub fn copy_bookmarked(self) {
        let rows: Vec<usize> = self.bookmarks().iter().flat_map(|b| b.rows.clone()).collect();
        let _ = set_clipboard(self.lines_text(&rows));
        self.say("Copied the bookmarked lines".into());
    }

    pub fn copy_markdown(self) {
        let n = self.bookmarks().len();
        let _ = set_clipboard(self.bookmarks_markdown());
        self.say(format!("Copied {n} bookmark{} with notes as Markdown", if n == 1 { "" } else { "s" }));
    }

    /// Export…: the bookmarked lines saved to a file the user picks (`.md` gives the Markdown).
    pub fn export_bookmarks(self) {
        let name = format!("{}-bookmarks.log", self.space_name());
        self.root.run(|| {
            spawn(async move {
                let dialog = nsh_core::file_dialog::SaveDialog::new().file_name(name).title("Export the bookmarked lines");
                if let Ok(Some(path)) = pick_save_path(dialog).await {
                    let md = path.extension().is_some_and(|e| e == "md");
                    let body = if md {
                        self.bookmarks_markdown()
                    } else {
                        let rows: Vec<usize> = self.bookmarks().iter().flat_map(|b| b.rows.clone()).collect();
                        self.lines_text(&rows) + "\n"
                    };
                    match std::fs::write(&path, body) {
                        Ok(()) => self.say(format!("Saved the bookmarked lines to {}", path.display())),
                        Err(e) => self.say(format!("Could not save: {e}")),
                    }
                }
            })
        });
    }

    pub fn bookmarks_menu(self, at: Point<Points>) {
        let items = vec![
            MenuItem::new("Copy as Markdown").on_select(move || self.copy_markdown()),
            MenuItem::new("Export lines…").on_select(move || self.export_bookmarks()),
            MenuItem::new("Open in new tab").on_select(move || {
                let rows: Vec<usize> = self.bookmarks().iter().flat_map(|b| b.rows.clone()).collect();
                self.open_lines_in_tab(&rows, "bookmarks")
            }),
        ];
        let _ = popup_menu_at(items, at);
    }
}

/// The keys of line selection, Bookmarks and Markers (bound in the root component).
/// B, ⇧B, M, H and ⌘⇧H are commands of the palette's registry (`more_cmds`), which binds them.
pub fn keys(w: Ws) {
    on_key("mod+z", move |_| w.undo());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_split_where_rows_are_not_next_to_each_other() {
        assert_eq!(runs(&[1, 2, 3, 7, 9, 10]), vec![vec![1, 2, 3], vec![7], vec![9, 10]]);
        assert!(runs(&[]).is_empty());
    }

    #[test]
    fn utf16_offsets_become_bytes() {
        assert_eq!(utf16_to_byte("aé b", 2), 3);
        assert_eq!(utf16_to_byte("abc", 9), 3);
    }
}

/// Text with Syntax Color, and `paint` (bytes of `line`, colors) behind it:
/// Markers and Text Highlights.
pub(crate) fn painted(line: &str, size: f32, paint: &[(std::ops::Range<usize>, u32)]) -> nsh_core::element::Text {
    use crate::file::{DEFAULT_COLOR, spans_of};
    use crate::kit::mono;
    if paint.is_empty() {
        return crate::kit::colored(line, size);
    }
    let spans = spans_of(line);
    let mut cuts: Vec<usize> = vec![0, line.len()];
    for s in &spans {
        cuts.extend([s.start, s.end]);
    }
    for (r, _) in paint {
        cuts.extend([r.start.min(line.len()), r.end.min(line.len())]);
    }
    cuts.retain(|&c| line.is_char_boundary(c));
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = mono("").text_size(px(size)).text_color(rgb(DEFAULT_COLOR));
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let color = spans.iter().find(|s| s.start <= a && b <= s.end).map_or(DEFAULT_COLOR, |s| s.color);
        let mut piece = text(SharedString::from(line[a..b].to_string())).text_color(rgb(color));
        if let Some((_, bg)) = paint.iter().find(|(r, _)| r.start <= a && b <= r.end) {
            piece = piece.bg(rgb(*bg));
        }
        out = out.child(piece);
    }
    out
}
