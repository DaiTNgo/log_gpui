//! The Bookmarks tab of the Focus Pane: a card per Bookmark (number, a note
//! to type, file : lines, time and Δt, × to remove, ⋮⋮ to reorder; a right
//! click offers "Move to ▸" another list and "Remove bookmark"), its lines
//! as stored, whatever columns show (a click on one goes to it in the view
//! and the Inspector; a line that left the Live Window shows dimmed as "no
//! longer held"), "↑ More above / ↓ More below", a "⋯" row for the lines in
//! between, which a click shows; and the blue "Adding to" strip while "+ Add
//! lines" is on.

use crate::bottom::FpTab;
use crate::config_file::{esc, unesc};
use crate::file::clock;
use crate::kit::*;
use crate::marks::Bookmark;
use crate::state::*;
use nsh_core::prelude::*;
use nsh_core::element::input;
use std::path::PathBuf;

/// The note in the "Adding to" strip is cut short past this: one of a kind.
const STRIP_NOTE_MAX_W: f32 = 260.0;
/// A card line's number column (and the inset of the rows under it that
/// line up with its text): one of a kind, room for "1 284 902" in `font::CAP`.
const LINE_NO_W: f32 = 56.0;
/// A narrow card's note row starts under the note's place in a wide head
/// (after ⋮⋮ and the number): one of a kind.
const NOTE_INSET: f32 = 42.0;
/// The "⋯" row between lines of a card: one of a kind, lower than a line.
const GAP_ROW_H: f32 = 16.0;
/// The empty list's hint lines up with a card's text: one of a kind.
const EMPTY_INSET: f32 = 74.0;
/// "+ Add lines" / "Adding here" (and "+ Add" / "Adding" on a narrow card)
/// keep one width, so toggling the target moves nothing beside them.
const TARGET_W: f32 = 92.0;
const TARGET_W_NARROW: f32 = 64.0;

/// "Adding to 2 · note — + in the gutter and B add here  Done  Esc", while a
/// card's "+ Add lines" is on (over the top of the Main View's rows, of the
/// Focus Tab and of the Bookmarks tab). It lies over what is there, out of
/// the flow: turning it on or off moves no row, card or button. The caller
/// places it in the box whose top it covers.
pub fn target_strip(w: Ws, id: &'static str) -> impl IntoElement {
    when(move || w.target().is_some(), move || {
        let note = move || w.target().and_then(|t| w.bookmarks().into_iter().find(|b| b.id == t)).map(|b| b.note).unwrap_or_default();
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .right(px(0.0))
            .z_index(1)
            .h(px(size::SMALL_BAR_H))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(sp::MD))
            .px(px(sp::XL))
            .bg(rgb(pal::ACCENT_SOFT.get()))
            .border_b(px(1.0))
            .border_color(rgb(pal::ACCENT_RING.get()))
            .test_id(id)
            .child(icon(ic::PLUS, size::ICON_SM).text_color(rgb(pal::ACCENT.get())))
            .child(ui("Adding to").text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())))
            .child(ui(move || SharedString::from(w.target().and_then(|t| w.bookmark_number(t)).map_or(String::new(), |n| n.to_string()))).text_size(px(font::MONO)).font_weight(font::weight::bold()).text_color(rgb(pal::ACCENT.get())))
            .child(ui(move || SharedString::from(note())).max_w(px(STRIP_NOTE_MAX_W)).truncate().text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())))
            .child(ui("— + in the gutter and B add here").text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())))
            .child(spacer())
            .child(
                view()
                    .px(px(sp::MD))
                    .py(px(sp::XXS))
                    .rounded(px(radius::MD))
                    .bg(rgb(pal::ACCENT.get()))
                    .cursor_pointer()
                    .test_id(&format!("{id}-done"))
                    .on_press(move || w.end_target())
                    .child(ui("Done").text_size(px(font::MONO)).font_weight(font::weight::semibold()).text_color(rgb(pal::BG.get()))),
            )
            .child(mono("Esc").text_size(px(font::XS)).text_color(rgb(pal::FAINT.get())))
    })
}

/// One line of a card: its number in the file and its stored text (whole,
/// whatever columns show). A click on it goes to it in the view; × takes it
/// out of the Bookmark. `dim` is a line in a gap, shown but not kept.
fn card_line(w: Ws, b: &Bookmark, k: usize, row: usize, dim: bool) -> View {
    let Some(sp) = w.file.get() else { return view() };
    let (line, _) = sp.space.raw(row).unwrap_or_default();
    let num = sp.space.place(row).map_or(row + 1, |(_, l)| l + 1);
    let paint = w.paint_of(row, &line);
    let (id, rows) = (b.id, b.rows.clone());
    let can_x = !dim && b.len() > 1;
    view()
        .h(px(size::BTN_XS))
        .flex_row()
        .items_center()
        .opacity(if dim { alpha::DISABLED } else { 1.0 })
        .cursor_pointer()
        .hover(|s| s.bg(rgb(pal::ROW_HOVER.get())))
        .test_id(&format!("bm-{k}-line-{num}"))
        .on_press(move || w.show_line(row))
        .child(mono(spaced(num)).w(px(LINE_NO_W)).pr(px(sp::LG)).text_right().text_size(px(font::CAP)).text_color(rgb(pal::GHOST.get())))
        .child(view().flex_1().min_w(px(0.0)).overflow_hidden().child(crate::marks::painted(&line, font::MONO, &paint).truncate()))
        .child(when(move || can_x, move || {
            let rows = rows.clone();
            view()
                .w(px(size::BTN_XS))
                .h(px(size::BTN_XS))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .label("Remove this line from the bookmark")
                .test_id(&format!("bm-{k}-x-{num}"))
                .on_press(move || w.set_bookmark_rows(id, rows.iter().copied().filter(|&r| r != row).collect()))
                .child(icon(ic::CLOSE, size::ICON_XS).text_color(rgb(pal::FAINT.get())))
        }))
}

/// A line of a card that left the Live Window: the number it had and "no
/// longer held", dimmed; no click, no text to copy; × still takes it out.
fn gone_line(w: Ws, b: &Bookmark, k: usize, g: &crate::marks::Gone) -> View {
    let (id, file, seq, num) = (b.id, g.file, g.seq, g.line);
    let can_x = b.len() > 1;
    view()
        .h(px(size::BTN_XS))
        .flex_row()
        .items_center()
        .opacity(alpha::DISABLED)
        .test_id(&format!("bm-{k}-gone-{num}"))
        .child(mono(spaced(num)).w(px(LINE_NO_W)).pr(px(sp::LG)).text_right().text_size(px(font::CAP)).text_color(rgb(pal::GHOST.get())))
        .child(ui("no longer held").flex_1().text_size(px(font::MONO)).italic().text_color(rgb(pal::FAINT.get())))
        .child(when(move || can_x, move || {
            view()
                .w(px(size::BTN_XS))
                .h(px(size::BTN_XS))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .label("Remove this line from the bookmark")
                .test_id(&format!("bm-{k}-gone-x-{num}"))
                .on_press(move || w.remove_gone_line(id, file, seq))
                .child(icon(ic::CLOSE, size::ICON_XS).text_color(rgb(pal::FAINT.get())))
        }))
}

/// "10:00:12 · 2.4 s": the time of the card's first line held, then the Δt
/// of its lines when two of them or more have a timestamp.
fn card_time(w: Ws, b: &Bookmark) -> String {
    let time = w.file.with(|f| f.as_ref().and_then(|f| b.rows.first().and_then(|&r| f.space.parsed(r, 1).first().map(|r| clock(&r.time))))).unwrap_or_default();
    match w.bookmark_span(b) {
        Some(span) if time.is_empty() => span.text(),
        Some(span) => format!("{time} · {}", span.text()),
        None => time,
    }
}

/// The least width of a card whose head is one row.
const CARD_ONE_ROW_W: f32 = 520.0;

/// One Bookmark's card; `k` is its number (1-based).
fn card(w: Ws, b: Bookmark, k: usize) -> View {
    let marks = w.marks;
    let id = b.id;
    let is_target = w.target() == Some(id);
    let (file, lo, hi) = w.range_of(&b);
    let time = card_time(w, &b);
    let range = if hi != lo { format!(": {}–{}", spaced(lo), spaced(hi)) } else { format!(": {}", spaced(lo)) };

    // Its head: one row while the card is wide enough; narrower, the note
    // goes to a row of its own and the file, range and time are cut with "…".
    let wide = signal(true);
    let note = b.note.clone();
    let head = view().border_b(px(1.0)).border_color(rgb(pal::LINE_SOFT.get())).child(dynamic(move || {
        let wide = wide.get();
        let (file, range, time, note) = (file.clone(), range.clone(), time.clone(), note.clone());
        untracked(|| {
            let grip = view()
                .cursor_pointer()
                .flex_shrink_0()
                .label("Drag to reorder")
                .test_id(&format!("bm-{k}-grip"))
                .on_press_down(move || marks.card_drag.set(Some(id)))
                .child(icon(ic::GRIP, size::ICON_SM).text_color(rgb(pal::FAINT.get())));
            let number = ui(k.to_string()).flex_shrink_0().text_size(px(font::MONO)).font_weight(font::weight::bold()).text_color(rgb(pal::ACCENT.get()));
            let note = input()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(font::MD))
                .placeholder("Why these lines matter…")
                .label("Note")
                .value(note)
                .on_change(move |s: &str| w.set_note(id, s.to_string()))
                .test_id(&format!("bm-{k}-note"));
            let place = view()
                .flex_row()
                .items_center()
                .gap(px(sp::MD))
                .min_w(px(0.0))
                .flex_shrink(1.0)
                .overflow_hidden()
                .child(mono(file).truncate().flex_shrink(1.0).min_w(px(0.0)).text_size(px(font::SM)).text_color(rgb(pal::SYN_IDENT.get())))
                .child(mono(range).flex_shrink_0().text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())).test_id(&format!("bm-{k}-range")))
                .child(mono(time).truncate().flex_shrink(1.0).min_w(px(0.0)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id(&format!("bm-{k}-time")));
            let target = view()
                .px(px(sp::MD))
                .min_w(px(if wide { TARGET_W } else { TARGET_W_NARROW }))
                .h(px(size::BTN_SM))
                .flex_shrink_0()
                .justify_center()
                .items_center()
                .rounded(px(radius::MD))
                .border_1()
                .border_color(rgb(if is_target { pal::ACCENT.get() } else { pal::ACCENT_WASH_EDGE.get() }))
                .bg(rgb(if is_target { pal::ACCENT.get() } else { pal::BG.get() }))
                .cursor_pointer()
                .label("Make this the bookmark that + and B add to")
                .test_id(&format!("bm-{k}-target"))
                .on_press(move || w.toggle_target(id))
                .child(ui(match (is_target, wide) {
                    (true, true) => "Adding here",
                    (true, false) => "Adding",
                    (false, true) => "+ Add lines",
                    (false, false) => "+ Add",
                }).text_size(px(font::SM)).text_color(rgb(if is_target { pal::BG.get() } else { pal::ACCENT.get() })));
            let remove = box_btn(size::BTN, size::BTN, radius::MD)
                .flex_shrink_0()
                .label("Remove bookmark")
                .test_id(&format!("bm-{k}-remove"))
                .on_press(move || w.remove_bookmark(id))
                .child(icon(ic::CLOSE, size::ICON_SM).text_color(rgb(pal::MUTED.get())));
            let row = || view().h(px(size::FIELD_H)).flex_row().items_center().gap(px(sp::MD)).px(px(sp::MD));
            if wide {
                row().child(grip).child(number).child(note).child(place).child(target).child(remove)
            } else {
                view()
                    .child(row().child(grip).child(number).child(place.flex_1()).child(target).child(remove))
                    .child(view().h(px(size::ROW_H)).flex_row().items_center().pl(px(NOTE_INSET)).pr(px(sp::MD)).child(note))
            }
        })
    }));

    // The lines, with a "⋯" where lines of the same file are left out.
    let open = marks.open_gaps.get();
    let file_of = |r: usize| w.file.with(|f| f.as_ref().and_then(|f| f.space.place(r)).map(|(g, _)| g));
    let mut body = view().py(px(sp::XXS));
    // Lines that left the Live Window were its oldest: first.
    for g in &b.gone {
        body = body.child(gone_line(w, &b, k, g));
    }
    if !b.rows.is_empty() {
        let rows = b.rows.clone();
        body = body.child(view().flex_row().pl(px(LINE_NO_W)).child(text_btn("↑ More above", format!("bm-{k}-above"), move || {
            if let Some(r) = w.neighbour(rows[0], false) {
                let mut v = rows.clone();
                v.insert(0, r);
                w.set_bookmark_rows(id, v);
            }
        })));
    }
    let first_file = b.rows.first().and_then(|&r| file_of(r));
    for (i, &row) in b.rows.iter().enumerate() {
        if i > 0 {
            let prev = b.rows[i - 1];
            let between: Vec<usize> = (prev + 1..row).filter(|&r| file_of(r) == first_file).collect();
            if !between.is_empty() {
                if open.contains(&(id, row)) {
                    for r in between {
                        body = body.child(card_line(w, &b, k, r, true));
                    }
                } else {
                    let gaps = marks.open_gaps;
                    body = body.child(
                        pressable()
                            .h(px(GAP_ROW_H))
                            .pl(px(LINE_NO_W))
                            .justify_center()
                            .label("Show the lines in between")
                            .test_id(&format!("bm-{k}-gap-{i}"))
                            .on_press(move || gaps.update(|v| v.push((id, row))))
                            .child(mono("⋯").text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get()))),
                    );
                }
            }
        }
        body = body.child(card_line(w, &b, k, row, false));
    }
    if !b.rows.is_empty() {
        let rows = b.rows.clone();
        body = body.child(view().flex_row().pl(px(LINE_NO_W)).child(text_btn("↓ More below", format!("bm-{k}-below"), move || {
            if let Some(r) = w.neighbour(*rows.last().unwrap(), true) {
                let mut v = rows.clone();
                v.push(r);
                w.set_bookmark_rows(id, v);
            }
        })));
    }

    view()
        .flex_none()
        .mx(px(sp::XL))
        .mt(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(if is_target { pal::ACCENT.get() } else { pal::CELL_LINE.get() }))
        .bg(rgb(pal::BG.get()))
        .test_id(&format!("bm-card-{k}"))
        // Narrower than its one-row head needs: the head takes two rows.
        .on_layout(move |b: &Bounds<Points>| {
            let now = b.size.width.0 >= CARD_ONE_ROW_W;
            if wide.get_untracked() != now {
                wide.set(now);
            }
        })
        .on_context_menu(move |e: &ContextMenuEvent| w.card_menu(id, e.page_position))
        // Holding ⋮⋮ of another card and coming over this one moves that card here.
        .on_mouse_enter(move |e: &MouseEvent| {
            if let Some(from) = marks.card_drag.get() {
                if e.pressed_button.is_some() {
                    w.move_bookmark(from, id);
                } else {
                    marks.card_drag.set(None);
                }
            }
        })
        .on_mouse_up(move |_: &MouseEvent| marks.card_drag.set(None))
        .child(head)
        .child(body)
}

/// The tab's body: the cards, or how to make one.
pub fn bookmarks_tab(w: Ws) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .test_id("bookmarks")
        .child(target_strip(w, "fp-target-strip"))
        .child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
            w.marks.kept.with(|_| ());
            let list = w.bookmarks();
            if list.is_empty() {
                return view().pt(px(sp::XL2)).pl(px(EMPTY_INSET)).child(
                    ui("Hover a line and press + in its gutter. For several lines, select them in the gutter and press B.")
                        .text_size(px(font::MD))
                        .text_color(rgb(pal::FAINT.get()))
                        .test_id("bm-empty"),
                );
            }
            let mut v = view().pb(px(sp::LG));
            for (i, b) in list.into_iter().enumerate() {
                v = v.child(card(w, b, i + 1));
            }
            v
        })))
}

// ----- the Bookmarks lists -------------------------------------------------------------
// The lists are tabs of the Bottom View (their signals are on `w.bottom`);
// opening, adding, closing and renaming them, and `bottom_tabs.tsv`, are here.

/// What `bottom_tabs.tsv` keeps: the Bookmarks lists, the open one, and
/// the names given to them.
#[derive(Clone, PartialEq, Debug)]
pub struct Tabs {
    pub lists: Vec<u32>,
    pub list: u32,
    pub names: Vec<(u32, String)>,
}

/// The longest name of a Bookmarks list.
pub const LIST_NAME_MAX: usize = 40;

impl Tabs {
    pub fn to_text(&self) -> String {
        let lists: Vec<String> = self.lists.iter().map(u32::to_string).collect();
        let mut s = format!("lists\t{}\nlist\t{}\n", lists.join(" "), self.list);
        for (n, name) in self.names.iter().filter(|(n, _)| self.lists.contains(n)) {
            s += &format!("name\t{n}\t{}\n", esc(name));
        }
        s
    }

    /// What `to_text` wrote; `None` when it holds no list (keep the
    /// defaults). The `tab` and `active` lines of an older file (its Focus
    /// Tabs) are passed over.
    pub fn from_text(text: &str) -> Option<Self> {
        let mut t = Tabs { lists: Vec::new(), list: 1, names: Vec::new() };
        let mut any = false;
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["lists", v] => {
                    any = true;
                    t.lists = v.split(' ').filter_map(|x| x.parse().ok()).filter(|&n| n > 0).collect();
                }
                ["list", n] => t.list = n.parse().unwrap_or(1),
                ["name", n, name] => {
                    let name = unesc(name);
                    if let (Ok(n), false) = (n.parse::<u32>(), name.trim().is_empty()) {
                        t.names.retain(|(m, _)| *m != n);
                        t.names.push((n, name));
                    }
                }
                _ => {}
            }
        }
        if !any {
            return None;
        }
        t.lists.sort_unstable();
        t.lists.dedup();
        if t.lists.is_empty() {
            t.lists.push(1);
        }
        if !t.lists.contains(&t.list) {
            t.list = t.lists[0];
        }
        let lists = t.lists.clone();
        t.names.retain(|(n, _)| lists.contains(n));
        Some(t)
    }
}

pub fn tabs_file() -> PathBuf {
    crate::config_file::path("bottom_tabs.tsv")
}

/// The Bookmarks lists as they are now.
fn tabs_now(w: Ws) -> Tabs {
    Tabs { lists: w.bottom.lists.get(), list: w.bottom.list.get(), names: w.bottom.names.get() }
}

/// Puts back what `bottom_tabs.tsv` kept.
fn load_tabs(w: Ws) {
    let Some(t) = std::fs::read_to_string(tabs_file()).ok().and_then(|s| Tabs::from_text(&s)) else { return };
    w.bottom.lists.set(t.lists);
    w.bottom.list.set(t.list);
    w.bottom.names.set(t.names);
}

/// The Bookmarks list `n` opens (in its place).
pub fn open_list(w: Ws, n: u32) {
    w.bottom.list.set(n);
    crate::bottom::open_on(w, FpTab::Bookmarks);
}

/// + in Bookmarks: a new, empty list at the end of the group.
pub fn new_list(w: Ws) {
    let n = w.bottom.lists.with_untracked(|v| v.iter().max().copied().unwrap_or(0)) + 1;
    w.bottom.lists.update(|v| v.push(n));
    open_list(w, n);
}

/// Close list (× of a list, while there are two or more): its Bookmarks
/// move, in their order, to the end of the first list left; none is
/// removed and nothing is asked. ⌘Z opens the list again with its name and
/// its Bookmarks.
pub fn close_list(w: Ws, n: u32) {
    let lists = w.bottom.lists.get_untracked();
    if lists.len() < 2 || !lists.contains(&n) {
        return;
    }
    let rest: Vec<u32> = lists.iter().copied().filter(|&x| x != n).collect();
    let to = rest[0];
    let undo = Undo::Lists { kept: w.marks.kept.get_untracked(), lists, list: w.bottom.list.get_untracked(), names: w.bottom.names.get_untracked() };
    let to_name = list_name(w, to);
    let mut moved = 0;
    w.marks.kept.update(|k| {
        let (mut theirs, others): (Vec<_>, Vec<_>) = std::mem::take(&mut k.bookmarks).into_iter().partition(|b| b.list == n);
        moved = theirs.len();
        for b in &mut theirs {
            b.list = to;
        }
        k.bookmarks = others;
        k.bookmarks.extend(theirs);
    });
    if w.bottom.list.get_untracked() == n {
        w.bottom.list.set(to);
    }
    w.bottom.lists.set(rest);
    w.bottom.names.update(|v| v.retain(|(m, _)| *m != n));
    if w.bottom.renaming.get_untracked() == Some(n) {
        w.bottom.renaming.set(None);
    }
    let text = match moved {
        0 => "Bookmarks list closed".to_string(),
        1 => format!("Moved 1 bookmark to {to_name}"),
        m => format!("Moved {m} bookmarks to {to_name}"),
    };
    w.did(text, undo);
}

/// Undo of Close list: the lists, their names and the Bookmarks as they were.
pub fn put_lists_back(w: Ws, kept: crate::marks::Kept, lists: Vec<u32>, list: u32, names: Vec<(u32, String)>) {
    w.marks.kept.set(kept);
    w.bottom.lists.set(lists);
    w.bottom.names.set(names);
    w.bottom.list.set(list);
}

/// The name of Bookmarks list `n`: the one given to it, else "Bookmarks"
/// (the first) or "Bookmarks N".
pub fn list_name(w: Ws, n: u32) -> String {
    w.bottom.names.with_untracked(|v| v.iter().find(|(m, _)| *m == n).map(|(_, s)| s.clone())).unwrap_or_else(|| default_list_name(n))
}

pub fn default_list_name(n: u32) -> String {
    if n == 1 { "Bookmarks".to_string() } else { format!("Bookmarks {n}") }
}

/// A name as typed, kept: trimmed, at most [`LIST_NAME_MAX`] characters;
/// None when empty (the default name comes back).
pub fn clean_list_name(typed: &str) -> Option<String> {
    let t: String = typed.trim().chars().take(LIST_NAME_MAX).collect();
    let t = t.trim_end().to_string();
    (!t.is_empty()).then_some(t)
}

/// Double click on a list's tab name, or "Rename…": its name becomes a field.
pub fn start_rename(w: Ws, n: u32) {
    w.bottom.rename_text.set(list_name(w, n));
    w.bottom.renaming.set(Some(n));
}

/// Enter: the name typed is kept (empty: the default name).
pub fn commit_rename(w: Ws) {
    let Some(n) = w.bottom.renaming.get_untracked() else { return };
    w.bottom.renaming.set(None);
    let name = clean_list_name(&w.bottom.rename_text.get_untracked());
    w.bottom.names.update(|v| {
        v.retain(|(m, _)| *m != n);
        if let Some(name) = name {
            v.push((n, name));
        }
    });
}

/// Esc: the name stays as it was.
pub fn cancel_rename(w: Ws) {
    w.bottom.renaming.set(None);
}
/// Puts back what `bottom_tabs.tsv` kept, then keeps the lists whenever they change.
pub fn keep_lists(w: Ws) {
    load_tabs(w);
    effect(move || {
        let text = tabs_now(w).to_text();
        crate::config_file::write_to(&tabs_file(), &text);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_text_round_trip() {
        let t = Tabs { lists: vec![1, 2, 4], list: 4, names: vec![(2, "db\ttimeout".into())] };
        assert_eq!(Tabs::from_text(&t.to_text()), Some(t.clone()));
        // A name of a list not there is not kept.
        let t2 = Tabs { names: vec![(3, "gone".into())], ..t.clone() };
        assert!(Tabs::from_text(&t2.to_text()).unwrap().names.is_empty());
        // No Focus Tab is written.
        assert!(!t.to_text().contains("tab\t") && !t.to_text().contains("active"), "{}", t.to_text());
        // No list kept: the defaults stay.
        assert_eq!(Tabs::from_text(""), None);
        // An older file's Focus Tabs are passed over; a list not there opens the first.
        let t = Tabs::from_text("tab\t2\t0001\tq\t\nactive\t9\nlists\t3 2\nlist\t7\n").unwrap();
        assert_eq!((t.lists, t.list), (vec![2, 3], 2));
    }

    #[test]
    fn a_list_name_is_trimmed_cut_at_40_and_empty_is_the_default() {
        assert_eq!(clean_list_name("  db timeout "), Some("db timeout".to_string()));
        assert_eq!(clean_list_name("   "), None);
        assert_eq!(clean_list_name(&"x".repeat(60)).map(|s| s.chars().count()), Some(LIST_NAME_MAX));
        assert_eq!(default_list_name(1), "Bookmarks");
        assert_eq!(default_list_name(3), "Bookmarks 3");
    }
}
