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

// ----- the cards, a row of a virtual list per part --------------------------------
// A card is drawn as consecutive rows of one virtual list (its head, each of
// its lines, its "⋯" gaps, "↑ More above" / "↓ More below" and its bottom
// edge), each with the card's sides: a Bookmark of thousands of lines
// ("Bookmark All Lines") makes only the rows in sight. The rows are worked
// out from the Bookmarks with no line read ([`items`]).

/// The card a row belongs to: its Bookmark, its number (1-based) and
/// whether "+ Add lines" is on for it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Card {
    pub id: u64,
    pub k: usize,
    pub target: bool,
}

/// What a row of the Bookmarks tab shows of its card.
#[derive(Clone, PartialEq, Debug)]
pub enum Part {
    /// The head: number, note, file : lines, time, + Add lines, ×. `shape`
    /// (lines held, first and last, lines gone) draws it again when they change.
    Head { shape: (usize, Option<usize>, Option<usize>, usize) },
    /// A line that left the Live Window.
    Gone { file: usize, seq: i64, line: usize, can_x: bool },
    Above,
    /// A line held (`dim`: one of a gap opened, shown but not kept).
    Line { row: usize, dim: bool, can_x: bool },
    /// "⋯": lines of the same file left out before row `row` (the `i`th line).
    Gap { i: usize, row: usize },
    Below,
    /// The card's bottom edge.
    End,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub card: Card,
    pub part: Part,
}

/// Whether the rows between `prev` and `row` (both out) hold a line of the
/// card's file (`in_file`): with one file, whether there is any row between
/// them, in O(1); else the first such row ends the look. No row is collected.
pub fn gap_has_lines(prev: usize, row: usize, one_file: bool, in_file: impl Fn(usize) -> bool) -> bool {
    row > prev + 1 && (one_file || (prev + 1..row).any(in_file))
}

/// The rows of the Bookmarks tab for `list` (the shown space's Bookmarks,
/// in order): `target` is the Bookmark + and B add to, `open` the gaps
/// opened, `file_of` the file of a row (`one_file`: the view has one).
pub fn items<'a>(list: impl IntoIterator<Item = &'a Bookmark>, target: Option<u64>, open: &[(u64, usize)], one_file: bool, file_of: impl Fn(usize) -> Option<usize>) -> Vec<Item> {
    let mut out = Vec::new();
    for (i, b) in list.into_iter().enumerate() {
        let card = Card { id: b.id, k: i + 1, target: target == Some(b.id) };
        let mut push = |part: Part| out.push(Item { card, part });
        push(Part::Head { shape: (b.rows.len(), b.rows.first().copied(), b.rows.last().copied(), b.gone.len()) });
        // Lines that left the Live Window were its oldest: first.
        for g in &b.gone {
            push(Part::Gone { file: g.file, seq: g.seq, line: g.line, can_x: b.len() > 1 });
        }
        if !b.rows.is_empty() {
            push(Part::Above);
        }
        let first_file = b.rows.first().and_then(|&r| file_of(r));
        let in_file = |r: usize| file_of(r) == first_file;
        let can_x = b.len() > 1;
        for (i, &row) in b.rows.iter().enumerate() {
            if i > 0 {
                let prev = b.rows[i - 1];
                if gap_has_lines(prev, row, one_file, in_file) {
                    if open.contains(&(b.id, row)) {
                        for r in (prev + 1..row).filter(|&r| one_file || in_file(r)) {
                            push(Part::Line { row: r, dim: true, can_x: false });
                        }
                    } else {
                        push(Part::Gap { i, row });
                    }
                }
            }
            push(Part::Line { row, dim: false, can_x });
        }
        if !b.rows.is_empty() {
            push(Part::Below);
        }
        push(Part::End);
    }
    out
}

/// The rows of Bookmark `id` now (read when a button is pressed).
fn rows_of(w: Ws, id: u64) -> Vec<usize> {
    w.marks.kept.with_untracked(|k| k.bookmarks.iter().find(|b| b.id == id).map(|b| b.rows.to_vec())).unwrap_or_default()
}

/// One line of a card: its number in the file and its stored text (whole,
/// whatever columns show). A click on it goes to it in the view; × takes it
/// out of the Bookmark. `dim` is a line in a gap, shown but not kept.
fn card_line(w: Ws, c: Card, row: usize, dim: bool, can_x: bool) -> View {
    // Untracked: the row's `dynamic` tracks `build`, so a Live batch that only
    // adds rows at the end does not make the line again (its `when(can_x)` too).
    let Some(sp) = w.file.get_untracked() else { return view() };
    let (line, _) = sp.space.raw(row).unwrap_or_default();
    let num = sp.space.place(row).map_or(row + 1, |(_, l)| l + 1);
    let paint = w.paint_of(row, &line);
    let (id, k) = (c.id, c.k);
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
            view()
                .w(px(size::BTN_XS))
                .h(px(size::BTN_XS))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .label("Remove this line from the bookmark")
                .test_id(&format!("bm-{k}-x-{num}"))
                .on_press(move || w.set_bookmark_rows(id, rows_of(w, id).into_iter().filter(|&r| r != row).collect()))
                .child(icon(ic::CLOSE, size::ICON_XS).text_color(rgb(pal::FAINT.get())))
        }))
}

/// A line of a card that left the Live Window: the number it had and "no
/// longer held", dimmed; no click, no text to copy; × still takes it out.
fn gone_line(w: Ws, c: Card, file: usize, seq: i64, num: usize, can_x: bool) -> View {
    let (id, k) = (c.id, c.k);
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
    let time = w.file.with_untracked(|f| f.as_ref().and_then(|f| b.rows.first().and_then(|&r| f.space.parsed(r, 1).first().map(|r| clock(r.time()))))).unwrap_or_default();
    match w.bookmark_span(b) {
        Some(span) if time.is_empty() => span.text(),
        Some(span) => format!("{time} · {}", span.text()),
        None => time,
    }
}

/// The least width of a card whose head is one row.
const CARD_ONE_ROW_W: f32 = 520.0;

/// A card's head. Its note is bound to the Bookmark's (a memo): typing in
/// it, or ⌘Z, changes the field's text and draws nothing again.
fn card_head(w: Ws, c: Card) -> View {
    let marks = w.marks;
    let Card { id, k, target: is_target } = c;
    let Some((file, lo, hi, time, by)) = marks.kept.with_untracked(|kept| {
        let b = kept.bookmarks.iter().find(|b| b.id == id)?;
        let (file, lo, hi) = w.range_of(b);
        Some((file, lo, hi, card_time(w, b), b.by.clone()))
    }) else {
        return view();
    };
    let range = if hi != lo { format!(": {}–{}", spaced(lo), spaced(hi)) } else { format!(": {}", spaced(lo)) };
    let note = computed(move || marks.kept.with(|kept| kept.bookmarks.iter().find(|b| b.id == id).map(|b| b.note.clone()).unwrap_or_default()));

    // One row while the card is wide enough; narrower, the note goes to a
    // row of its own and the file, range and time are cut with "…".
    let wide = signal(true);
    view()
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        // Narrower than its one-row head needs: the head takes two rows.
        .on_layout(move |b: &Bounds<Points>| {
            let now = b.size.width.0 >= CARD_ONE_ROW_W;
            if wide.get_untracked() != now {
                wide.set(now);
            }
        })
        .child(dynamic(move || {
            let wide = wide.get();
            let (file, range, time, by) = (file.clone(), range.clone(), time.clone(), by.clone());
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
                    .value(move || note.get())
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
                // Made by an agent: its name, small and faint, cut first.
                let place = match by {
                    Some(agent) => place.child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(sp::XS))
                            .min_w(px(0.0))
                            .flex_shrink(1.0)
                            .label(format!("Made by {agent}"))
                            .test_id(&format!("bm-{k}-by"))
                            .child(icon(ic::AGENT, size::ICON_XS).text_color(rgb(pal::FAINT.get())))
                            .child(ui(agent).truncate().min_w(px(0.0)).text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
                    ),
                    None => place,
                };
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
        }))
}

/// One row of the list: its part of the card, between the card's sides
/// (the head with its top edge, `End` with its bottom one). Every row of a
/// card is `bm-card-{k}`, takes the card's right click and its drag.
fn item_view(w: Ws, item: Item) -> View {
    let marks = w.marks;
    let Item { card, part } = item;
    let Card { id, k, target } = card;
    let inner = match &part {
        Part::Head { .. } => card_head(w, card),
        &Part::Gone { file, seq, line, can_x } => gone_line(w, card, file, seq, line, can_x),
        Part::Above => view().flex_row().pl(px(LINE_NO_W)).child(text_btn("↑ More above", format!("bm-{k}-above"), move || {
            let rows = rows_of(w, id);
            if let Some(r) = rows.first().and_then(|&f| w.neighbour(f, false)) {
                let mut v = rows;
                v.insert(0, r);
                w.set_bookmark_rows(id, v);
            }
        })),
        &Part::Line { row, dim, can_x } => card_line(w, card, row, dim, can_x),
        &Part::Gap { i, row } => {
            let gaps = marks.open_gaps;
            pressable()
                .h(px(GAP_ROW_H))
                .pl(px(LINE_NO_W))
                .justify_center()
                .label("Show the lines in between")
                .test_id(&format!("bm-{k}-gap-{i}"))
                .on_press(move || gaps.update(|v| v.push((id, row))))
                .child(mono("⋯").text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())))
        }
        Part::Below => view().flex_row().pl(px(LINE_NO_W)).child(text_btn("↓ More below", format!("bm-{k}-below"), move || {
            let rows = rows_of(w, id);
            if let Some(r) = rows.last().and_then(|&l| w.neighbour(l, true)) {
                let mut v = rows;
                v.push(r);
                w.set_bookmark_rows(id, v);
            }
        })),
        Part::End => view().h(px(sp::XXS)),
    };
    let v = view()
        .flex_none()
        .mx(px(sp::XL))
        .border_l(px(1.0))
        .border_r(px(1.0))
        .border_color(rgb(if target { pal::ACCENT.get() } else { pal::CELL_LINE.get() }))
        .bg(rgb(pal::BG.get()))
        .test_id(&format!("bm-card-{k}"))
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
        .child(inner);
    match part {
        Part::Head { .. } => v.mt(px(sp::MD)).border_t(px(1.0)).rounded_t(px(radius::MD)),
        Part::End => v.border_b(px(1.0)).rounded_b(px(radius::MD)),
        _ => v,
    }
}

/// What the rows of the tab are worked out from: the Bookmarks shown,
/// without their notes (their lines shared, not copied), and the one + and
/// B add to. Typing a note leaves it equal, found so in O(Bookmarks).
#[derive(Clone, PartialEq, Default)]
struct Shown {
    target: Option<u64>,
    list: Vec<Bookmark>,
}

/// Bookmark `b` without its note: a copy of what its card's rows show.
fn without_note(b: &Bookmark) -> Bookmark {
    Bookmark { rows: b.rows.clone(), gone: b.gone.clone(), note: String::new(), by: b.by.clone(), ..*b }
}

/// The tab's body: the cards, or how to make one; a virtual list of their
/// rows ([`items`], a memo of [`Shown`]: a note typed leaves that equal, so
/// the rows are neither worked out nor compared again, and nothing is drawn
/// again; a line added draws the rows that changed).
pub fn bookmarks_tab(w: Ws) -> View {
    let marks = w.marks;
    let shown = computed(move || {
        let Some(space) = w.space_id() else { return Shown::default() };
        let list = w.bottom.list.get();
        marks.kept.with(|k| Shown {
            target: k.target,
            list: k.bookmarks.iter().filter(|b| b.space == space && b.list == list).map(without_note).collect(),
        })
    });
    let rows = computed(move || {
        let open = marks.open_gaps.get();
        // `build`, not `file`: a Live batch only adds rows at the end, and the rows
        // this reads (their files) stay as they were.
        let _ = w.build.get();
        let sp = w.file.get_untracked();
        let one_file = sp.as_ref().is_some_and(|f| f.space.files.len() == 1);
        let file_of = |r: usize| sp.as_ref().and_then(|f| f.space.place(r)).map(|(g, _)| g);
        shown.with(|s| items(&s.list, s.target, &open, one_file, file_of))
    });
    let list = nsh_core::element::list(move || rows.with(Vec::len), move |at| {
        let item = computed(move || rows.with(|v| v.get(at.index()).cloned()));
        view().child(dynamic(move || match item.get() {
            Some(item) => {
                // The cards read the file untracked (`card_head`, `card_line`): this is
                // what makes them again, and only when the Log Space is replaced, not
                // for a Live batch, which would take the Note field's caret.
                let _ = w.build.get();
                item_view(w, item)
            }
            None => view(),
        }))
    })
    .estimated_item_size(px(size::BTN_XS))
    .content_padding_bottom(px(sp::LG))
    .empty(
        view().pt(px(sp::XL2)).pl(px(EMPTY_INSET)).child(
            ui("Hover a line and press + in its gutter. For several lines, select them in the gutter and press B.")
                .text_size(px(font::MD))
                .text_color(rgb(pal::FAINT.get()))
                .test_id("bm-empty"),
        ),
    )
    .flex_1()
    .min_h(px(0.0));
    view().flex_1().min_h(px(0.0)).relative().test_id("bookmarks").child(target_strip(w, "fp-target-strip")).child(list)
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
    let Some(t) = log_core::fail::read_text(&tabs_file(), "bookmark tabs").and_then(|s| Tabs::from_text(&s)) else { return };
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
    rename_list(w, n, &w.bottom.rename_text.get_untracked());
}

/// Bookmarks list `n` takes the name `typed` (cleaned; empty: its default
/// name again). Its name now.
pub fn rename_list(w: Ws, n: u32, typed: &str) -> String {
    let name = clean_list_name(typed);
    w.bottom.names.update(|v| {
        v.retain(|(m, _)| *m != n);
        if let Some(name) = name {
            v.push((n, name));
        }
    });
    list_name(w, n)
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

    fn bm(id: u64, rows: Vec<usize>) -> Bookmark {
        Bookmark { id, space: 1, rows: rows.into(), note: String::new(), list: 1, gone: Default::default(), by: None }
    }

    fn parts(v: &[Item]) -> Vec<Part> {
        v.iter().map(|i| i.part.clone()).collect()
    }

    #[test]
    fn a_card_is_a_row_per_part_and_a_gap_shows_only_with_lines_of_its_file() {
        // One file: 2, 3, 6 — a gap before 6 (4–5), none between 2 and 3.
        let b = bm(7, vec![2, 3, 6]);
        let v = items([&b], Some(7), &[], true, |_| Some(0));
        let line = |row| Part::Line { row, dim: false, can_x: true };
        assert_eq!(parts(&v), vec![Part::Head { shape: (3, Some(2), Some(6), 0) }, Part::Above, line(2), line(3), Part::Gap { i: 2, row: 6 }, line(6), Part::Below, Part::End]);
        assert!(v.iter().all(|i| i.card == Card { id: 7, k: 1, target: true }));
        // Opened: the lines in between, dimmed, instead of "⋯".
        let v = items([&b], None, &[(7, 6)], true, |_| Some(0));
        let dim = |row| Part::Line { row, dim: true, can_x: false };
        assert_eq!(parts(&v)[4..6], [dim(4), dim(5)]);
        // Two files: the rows between that are of the other file make no gap.
        let other = |r: usize| Some(if r == 4 || r == 5 { 1 } else { 0 });
        assert!(!items([&b], None, &[], false, other).iter().any(|i| matches!(i.part, Part::Gap { .. })));
        let mixed = |r: usize| Some(if r == 4 { 1 } else { 0 });
        let v = items([&b], None, &[(7, 6)], false, mixed);
        assert_eq!(parts(&v)[4], dim(5));
    }

    /// Typing a note into a card of a Bookmark of many lines leaves what the
    /// rows are worked out from equal (its lines shared, not copied): the
    /// rows are not worked out again. A line taken out does.
    #[test]
    fn a_note_typed_works_out_no_row_again() {
        use std::cell::Cell;
        use std::rc::Rc;
        let rt = nsh_core::element::Runtime::default();
        let _in = rt.enter();
        let runs = Rc::new(Cell::new(0usize));
        let counted = runs.clone();
        let (_owner, (marks, rows)) = nsh_core::element::reactive::create_root(move || {
            let marks = crate::marks::Marks::new();
            let shown = computed(move || marks.kept.with(|k| Shown { target: k.target, list: k.bookmarks.iter().map(without_note).collect() }));
            let rows = computed(move || {
                counted.set(counted.get() + 1);
                shown.with(|s| items(&s.list, s.target, &[], true, |_| Some(0)))
            });
            (marks, rows)
        });
        marks.kept.update(|k| k.bookmarks.push(bm(1, (0..100_000).collect())));
        let before = marks.kept.with(|k| k.bookmarks[0].rows.clone());
        assert_eq!(rows.with(Vec::len), 100_000 + 4);
        let first = runs.get();
        for note in ["w", "wh", "why"] {
            marks.kept.update(|k| k.bookmarks[0].note = note.into());
            assert_eq!(rows.with(Vec::len), 100_000 + 4);
        }
        assert_eq!(runs.get(), first, "a note works out no row");
        assert!(marks.kept.with(|k| k.bookmarks[0].rows.same(&before)), "its lines are not copied");
        marks.kept.update(|k| {
            k.bookmarks[0].rows.pop();
        });
        assert_eq!(rows.with(Vec::len), 100_000 + 3);
        assert_eq!(runs.get(), first + 1);
    }

    #[test]
    fn a_bookmark_of_every_line_checks_its_gaps_in_constant_time() {
        // 200 000 lines next to each other: no gap, and no row between is looked at.
        let b = bm(1, (0..200_000).collect());
        let looked = std::cell::Cell::new(0usize);
        let v = items([&b], None, &[], false, |_| {
            looked.set(looked.get() + 1);
            Some(0)
        });
        assert_eq!(v.len(), 200_000 + 4);
        // `file_of` is asked once, for the first line's file: never for a row between.
        assert_eq!(looked.get(), 1);
        // One file: a gap of a million rows is known to hold lines without looking at one.
        assert!(gap_has_lines(0, 1_000_001, true, |_| unreachable!()));
        assert!(!gap_has_lines(5, 6, false, |_| unreachable!()));
        // Several files: the first row of the file ends the look.
        let n = std::cell::Cell::new(0);
        assert!(gap_has_lines(0, 1_000_000, false, |r| {
            n.set(n.get() + 1);
            r == 3
        }));
        assert_eq!(n.get(), 3);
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
