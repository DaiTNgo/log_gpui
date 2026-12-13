//! The Bookmarks tab of the Focus Pane: a card per Bookmark (number, a note
//! to type, file : lines, time and Δt, × to remove, ⋮⋮ to reorder; a right
//! click offers "Move to ▸" another list and "Remove bookmark"), its lines
//! as stored, whatever columns show (a click on one goes to it in the view
//! and the Inspector; a line that left the Live Window shows dimmed as "no
//! longer held"), "↑ More above / ↓ More below", a "⋯" row for the lines in
//! between, which a click shows; and the blue "Adding to" strip while "+ Add
//! lines" is on.

use crate::file::clock;
use crate::kit::*;
use crate::marks::Bookmark;
use crate::state::*;
use nsh_core::prelude::*;
use nsh_core::element::input;

/// "Adding to 2 · note — + in the gutter and B add here  Done  Esc", while a
/// card's "+ Add lines" is on (under the view bar, and in the Focus Pane).
pub fn target_strip(w: Ws, id: &'static str) -> impl IntoElement {
    when(move || w.target().is_some(), move || {
        let note = move || w.target().and_then(|t| w.bookmarks().into_iter().find(|b| b.id == t)).map(|b| b.note).unwrap_or_default();
        view()
            .h(px(28.0))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .bg(rgb(pal::ACCENT_SOFT.get()))
            .border_b(px(1.0))
            .border_color(rgb(pal::ACCENT_RING.get()))
            .test_id(id)
            .child(icon(ic::PLUS, 12.0).text_color(rgb(pal::ACCENT.get())))
            .child(ui("Adding to").text_size(px(12.0)).text_color(rgb(pal::FG2.get())))
            .child(ui(move || SharedString::from(w.target().and_then(|t| w.bookmark_number(t)).map_or(String::new(), |n| n.to_string()))).text_size(px(12.0)).font_weight(FontWeight(700)).text_color(rgb(pal::ACCENT.get())))
            .child(ui(move || SharedString::from(note())).max_w(px(260.0)).truncate().text_size(px(12.0)).text_color(rgb(pal::FG2.get())))
            .child(ui("— + in the gutter and B add here").text_size(px(12.0)).text_color(rgb(pal::FAINT.get())))
            .child(spacer())
            .child(
                view()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(rgb(pal::ACCENT.get()))
                    .cursor_pointer()
                    .test_id(&format!("{id}-done"))
                    .on_press(move || w.end_target())
                    .child(ui("Done").text_size(px(12.0)).font_weight(FontWeight(600)).text_color(rgb(pal::BG.get()))),
            )
            .child(mono("Esc").text_size(px(10.5)).text_color(rgb(pal::FAINT.get())))
    })
}

/// A small text button of a card ("↑ More above", "+ Add lines").
fn text_btn(label: impl IntoReactive<SharedString>, id: String, press: impl Fn() + 'static) -> View {
    view()
        .px(px(6.0))
        .py(px(1.0))
        .rounded(px(4.0))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(pal::HOVER.get())))
        .test_id(&id)
        .on_press(press)
        .child(ui(label).text_size(px(11.5)).text_color(rgb(pal::ACCENT.get())))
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
        .h(px(20.0))
        .flex_row()
        .items_center()
        .opacity(if dim { 0.55 } else { 1.0 })
        .cursor_pointer()
        .hover(|s| s.bg(rgb(pal::ROW_HOVER.get())))
        .test_id(&format!("bm-{k}-line-{num}"))
        .on_press(move || w.show_line(row))
        .child(mono(spaced(num)).w(px(56.0)).pr(px(10.0)).text_right().text_size(px(11.0)).text_color(rgb(pal::GHOST.get())))
        .child(view().flex_1().min_w(px(0.0)).overflow_hidden().child(crate::marks::painted(&line, 12.0, &paint)))
        .child(when(move || can_x, move || {
            let rows = rows.clone();
            view()
                .w(px(20.0))
                .h(px(20.0))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .label("Remove this line from the bookmark")
                .test_id(&format!("bm-{k}-x-{num}"))
                .on_press(move || w.set_bookmark_rows(id, rows.iter().copied().filter(|&r| r != row).collect()))
                .child(icon(ic::CLOSE, 10.0).text_color(rgb(pal::FAINT.get())))
        }))
}

/// A line of a card that left the Live Window: the number it had and "no
/// longer held", dimmed; no click, no text to copy; × still takes it out.
fn gone_line(w: Ws, b: &Bookmark, k: usize, g: &crate::marks::Gone) -> View {
    let (id, file, seq, num) = (b.id, g.file, g.seq, g.line);
    let can_x = b.len() > 1;
    view()
        .h(px(20.0))
        .flex_row()
        .items_center()
        .opacity(0.55)
        .test_id(&format!("bm-{k}-gone-{num}"))
        .child(mono(spaced(num)).w(px(56.0)).pr(px(10.0)).text_right().text_size(px(11.0)).text_color(rgb(pal::GHOST.get())))
        .child(ui("no longer held").flex_1().text_size(px(12.0)).italic().text_color(rgb(pal::FAINT.get())))
        .child(when(move || can_x, move || {
            view()
                .w(px(20.0))
                .h(px(20.0))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .label("Remove this line from the bookmark")
                .test_id(&format!("bm-{k}-gone-x-{num}"))
                .on_press(move || w.remove_gone_line(id, file, seq))
                .child(icon(ic::CLOSE, 10.0).text_color(rgb(pal::FAINT.get())))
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

/// One Bookmark's card; `k` is its number (1-based).
fn card(w: Ws, b: Bookmark, k: usize) -> View {
    let marks = w.marks;
    let id = b.id;
    let is_target = w.target() == Some(id);
    let (file, lo, hi) = w.range_of(&b);
    let time = card_time(w, &b);
    let range = if hi != lo { format!(": {}–{}", spaced(lo), spaced(hi)) } else { format!(": {}", spaced(lo)) };

    let head = view()
        .h(px(30.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(8.0))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .child(
            view()
                .cursor_pointer()
                .label("Drag to reorder")
                .test_id(&format!("bm-{k}-grip"))
                .on_press_down(move || marks.card_drag.set(Some(id)))
                .child(icon(ic::GRIP, 12.0).text_color(rgb(pal::FAINT.get()))),
        )
        .child(ui(k.to_string()).text_size(px(12.0)).font_weight(FontWeight(700)).text_color(rgb(pal::ACCENT.get())))
        .child(
            input()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(12.5))
                .placeholder("Why these lines matter…")
                .label("Note")
                .value(b.note.clone())
                .on_change(move |s: &str| w.set_note(id, s.to_string()))
                .test_id(&format!("bm-{k}-note")),
        )
        .child(mono(file).text_size(px(11.5)).text_color(rgb(pal::SYN_IDENT.get())))
        .child(mono(range).text_size(px(11.5)).text_color(rgb(pal::MUTED.get())).test_id(&format!("bm-{k}-range")))
        .child(mono(time).text_size(px(11.5)).text_color(rgb(pal::FAINT.get())).test_id(&format!("bm-{k}-time")))
        .child(
            view()
                .px(px(8.0))
                .h(px(22.0))
                .justify_center()
                .rounded(px(5.0))
                .border_1()
                .border_color(rgb(if is_target { pal::ACCENT.get() } else { pal::ACCENT_WASH_EDGE.get() }))
                .bg(rgb(if is_target { pal::ACCENT.get() } else { pal::BG.get() }))
                .cursor_pointer()
                .label("Make this the bookmark that + and B add to")
                .test_id(&format!("bm-{k}-target"))
                .on_press(move || w.toggle_target(id))
                .child(ui(if is_target { "Adding here" } else { "+ Add lines" }).text_size(px(11.5)).text_color(rgb(if is_target { pal::BG.get() } else { pal::ACCENT.get() }))),
        )
        .child(
            view()
                .w(px(24.0))
                .h(px(24.0))
                .rounded(px(5.0))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .label("Remove bookmark")
                .test_id(&format!("bm-{k}-remove"))
                .on_press(move || w.remove_bookmark(id))
                .child(icon(ic::CLOSE, 12.0).text_color(rgb(pal::MUTED.get()))),
        );

    // The lines, with a "⋯" where lines of the same file are left out.
    let open = marks.open_gaps.get();
    let file_of = |r: usize| w.file.with(|f| f.as_ref().and_then(|f| f.space.place(r)).map(|(g, _)| g));
    let mut body = view().py(px(2.0));
    // Lines that left the Live Window were its oldest: first.
    for g in &b.gone {
        body = body.child(gone_line(w, &b, k, g));
    }
    if !b.rows.is_empty() {
        let rows = b.rows.clone();
        body = body.child(view().flex_row().pl(px(56.0)).child(text_btn("↑ More above", format!("bm-{k}-above"), move || {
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
                        view()
                            .h(px(16.0))
                            .pl(px(56.0))
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(pal::HOVER.get())))
                            .label("Show the lines in between")
                            .test_id(&format!("bm-{k}-gap-{i}"))
                            .on_press(move || gaps.update(|v| v.push((id, row))))
                            .child(mono("⋯").text_size(px(12.0)).text_color(rgb(pal::FAINT.get()))),
                    );
                }
            }
        }
        body = body.child(card_line(w, &b, k, row, false));
    }
    if !b.rows.is_empty() {
        let rows = b.rows.clone();
        body = body.child(view().flex_row().pl(px(56.0)).child(text_btn("↓ More below", format!("bm-{k}-below"), move || {
            if let Some(r) = w.neighbour(*rows.last().unwrap(), true) {
                let mut v = rows.clone();
                v.push(r);
                w.set_bookmark_rows(id, v);
            }
        })));
    }

    view()
        .flex_none()
        .mx(px(12.0))
        .mt(px(8.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(if is_target { pal::ACCENT.get() } else { pal::CELL_LINE.get() }))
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
        .child(head)
        .child(body)
}

/// The tab's body: the cards, or how to make one.
pub fn bookmarks_tab(w: Ws) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .test_id("bookmarks")
        .child(target_strip(w, "fp-target-strip"))
        .child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
            w.marks.kept.with(|_| ());
            let list = w.bookmarks();
            if list.is_empty() {
                return view().pt(px(14.0)).pl(px(74.0)).child(
                    ui("Hover a line and press + in its gutter. For several lines, select them in the gutter and press B.")
                        .text_size(px(12.5))
                        .text_color(rgb(pal::FAINT.get()))
                        .test_id("bm-empty"),
                );
            }
            let mut v = view().pb(px(10.0));
            for (i, b) in list.into_iter().enumerate() {
                v = v.child(card(w, b, i + 1));
            }
            v
        })))
}
