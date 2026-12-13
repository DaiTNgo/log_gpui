//! The view bar: Search, which takes all the room Go to time leaves, then Go to time.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;
use crate::file::{GoTo, fmt_clock};
use nsh_core::element::input;

/// Go to time, right of Search: jumps to the first line at or after a moment, never narrows.
pub fn go_to_field(w: Ws) -> View {
    let Ws { gt_q, gt_field, .. } = w;
    let go_to_time = move || w.go_to_time();
    let gt_read = move || w.gt_read();
    let gt_target = move || w.gt_target();
    // Red while the text is no time, or a time outside the file; blue while it is one.
    let wrong = move || {
        let (g, span) = gt_read();
        match g {
            GoTo::Bad => true,
            GoTo::At(t) => span.is_some_and(|(a, b)| t < a || t > b),
            GoTo::Empty => false,
        }
    };
    let has = move || !gt_q.get().trim().is_empty();
    let tip = move || {
        let (g, span) = gt_read();
        let spans = span.map(|(a, b)| format!("{} – {}", fmt_clock(a), fmt_clock(b))).unwrap_or_else(|| "no times".to_string());
        SharedString::from(match g {
            GoTo::Empty => "Go to time  ⌃G — the first line at or after it. 10:42, 10:42:07, 2026-12-08 10:42, -15m".to_string(),
            GoTo::Bad => "Not a time: try 10:42, 10:42:07, 2026-12-08 10:42 or -15m".to_string(),
            GoTo::At(t) if gt_target().is_some() => format!("Enter goes to the first line at or after {}", fmt_clock(t)),
            GoTo::At(_) => format!("Outside this view: it spans {spans}"),
        })
    };
    view()
        .w(px(186.0))
        .flex_none()
        .h(px(30.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .pl(px(9.0))
        .pr(px(5.0))
        .rounded(px(7.0))
        .border_1()
        .border_color(move || rgb(if wrong() { pal::ERROR_EDGE.get() } else if has() { pal::ACCENT_RING.get() } else { pal::LINE.get() }))
        .bg(rgb(pal::BG.get()))
        .test_id("go-to-time")
        .tooltip(view().px(px(8.0)).py(px(4.0)).rounded(px(5.0)).bg(rgb(pal::FG.get())).child(ui(tip).text_size(px(11.5)).text_color(rgb(pal::BG.get()))))
        .child(icon(ic::CLOCK, 14.0).text_color(move || rgb(if wrong() { pal::ERROR.get() } else if has() { pal::ACCENT.get() } else { pal::MUTED.get() })))
        .child(
            input()
                .flex_1()
                .min_w(px(0.0))
                .font_family(MONO)
                .text_size(px(12.5))
                .placeholder("Go to time")
                .label("Go to time")
                .value(gt_q)
                .on_change(move |s: &str| gt_q.set(s.to_string()))
                .on_submit(move |_: &str| go_to_time())
                .element_ref(&gt_field)
                .test_id("go-to-time-input"),
        )
        .child(dynamic(move || {
            if has() {
                let ok = gt_target().is_some();
                view()
                    .w(px(24.0))
                    .h(px(22.0))
                    .rounded(px(5.0))
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(pal::HOVER.get())))
                    .opacity(if ok { 1.0 } else { 0.6 })
                    .label("Go to time")
                    .test_id("go-to-time-go")
                    .on_press(move || go_to_time())
                    .child(ui("↵").text_size(px(12.0)).text_color(rgb(if ok { pal::ACCENT.get() } else { pal::ERROR.get() })))
            } else {
                view().mr(px(3.0)).px(px(4.0)).rounded(px(3.0)).border_1().border_color(rgb(pal::LINE.get())).child(mono("⌃G").text_size(px(10.5)).text_color(rgb(pal::FAINT.get())))
            }
        }))
}
/// Search, left of Go to time: a Search Expression (or one regex with `.*`), each
/// Phrase on its color; red with a wavy underline while it is wrong, the
/// Matches of the last valid Search staying. ↑↓, Enter and ⇧Enter move between
/// the Matches. The clock before `.*` opens its Search History.
pub fn search_field(w: Ws) -> View {
    use crate::history::{self, Which};
    let Ws { regex, query, search, .. } = w;
    let me = element_ref();
    let bad = move || search.error.with(|e| e.is_some());
    let step = move |forward: bool| crate::search::step(w, forward);
    let tip = move || {
        SharedString::from(match search.error.get() {
            Some(b) => b.message,
            None if regex.get() => "Search — one regex over the whole line. ↑↓ or Enter / ⇧Enter for the next / previous match".to_string(),
            None => "Search — && and || combine, ( ) group, \"quotes\" keep a phrase. ↑↓ or Enter / ⇧Enter for the next / previous match".to_string(),
        })
    };
    // The text again, under the input: each Phrase on its color, the wrong part underlined.
    let backdrop = dynamic(move || {
        let q = query.get();
        let segs = crate::search::field_segments(&q, regex.get(), search.error.get().as_ref());
        let mut t = mono("").text_size(px(13.0)).text_color(rgba(0));
        for (r, bg, ud) in segs {
            let mut s = text(SharedString::from(q[r].to_string()));
            if let Some(c) = bg {
                s = s.bg(rgb(c)).rounded(px(2.0));
            }
            if ud {
                s = s.underline().text_decoration_wavy().text_decoration_color(rgb(pal::ERROR.get())).test_id("search-wrong");
            }
            t = t.child(s);
        }
        view().absolute().top(px(0.0)).bottom(px(0.0)).left(px(0.0)).right(px(0.0)).justify_center().pointer_events(PointerEvents::None).child(t)
    });
    let arrow = move |glyph: &'static str, label: &'static str, id: &'static str, forward: bool| {
        view()
            .w(px(22.0))
            .h(px(22.0))
            .rounded(px(5.0))
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(pal::HOVER.get())))
            .label(label)
            .test_id(id)
            .on_press(move || step(forward))
            .child(ui(glyph).text_color(rgb(pal::MUTED.get())))
    };
    view()
        .flex_1()
        .min_w(px(350.0))
        .h(px(30.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .pl(px(10.0))
        .pr(px(5.0))
        .rounded(px(7.0))
        .border_1()
        .border_color(move || rgb(if bad() { pal::ERROR_EDGE.get() } else if regex.get() { pal::ACCENT_RING.get() } else { pal::LINE.get() }))
        .bg(rgb(pal::BG.get()))
        .element_ref(&me)
        .test_id("search-field")
        .tooltip(view().px(px(8.0)).py(px(4.0)).rounded(px(5.0)).bg(rgb(pal::FG.get())).child(ui(tip).text_size(px(11.5)).text_color(rgb(pal::BG.get()))))
        .child(icon(ic::SEARCH, 14.0).text_color(move || rgb(if bad() { pal::ERROR.get() } else { pal::MUTED.get() })))
        .child(
            view().flex_1().min_w(px(0.0)).h_full().relative().justify_center().child(backdrop).child(
                input()
                    .font_family(MONO)
                    .text_size(px(13.0))
                    .placeholder(move || if regex.get() { "Regex — e.g. timeout|refused".to_string() } else { "Search — use && and || to combine".to_string() })
                    .label("Search")
                    .value(query)
                    .on_change(move |s: &str| query.set(s.to_string()))
                    // Enter goes to the next Match and the field keeps the focus, for the next Enter.
                    .submit_behavior(nsh_core::SubmitBehavior::Submit)
                    // Enter (and the focus leaving) writes the Search History entry.
                    .on_submit(move |_: &str| {
                        step(true);
                        history::note(w, Which::Search);
                    })
                    .on_focus(move || search.focused.set(true))
                    .on_blur(move || {
                        search.focused.set(false);
                        history::note(w, Which::Search);
                    })
                    .element_ref(&search.field)
                    .test_id("search"),
            ),
        )
        .child(
            mono(move || SharedString::from(crate::search::position(w).unwrap_or_default()))
                .text_size(px(11.5))
                .text_color(move || rgb(if bad() { pal::GHOST.get() } else { pal::MUTED.get() }))
                .test_id("search-count"),
        )
        .child(arrow("↑", "Previous match  ⇧Enter", "search-prev", false))
        .child(arrow("↓", "Next match  Enter", "search-next", true))
        .child(history::button(w, Which::Search))
        .child(
            view()
                .w(px(26.0))
                .h(px(24.0))
                .rounded(px(5.0))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(move || if regex.get() { rgb(pal::ACCENT_SOFT.get()) } else { rgba(0) })
                .label("Regex")
                .test_id("regex")
                .on_press(move || regex.set(!regex.get()))
                .child(mono(".*").font_weight(FontWeight(600)).text_color(move || rgb(if regex.get() { pal::ACCENT.get() } else { pal::MUTED.get() }))),
        )
        .child(history::list(w, Which::Search, me, 420.0))
}

pub fn view_bar(w: Ws) -> View {
    view()
        .h(px(44.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .pl(px(14.0))
        .pr(px(10.0))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("viewbar")
        .child(search_field(w))
        .child(go_to_field(w))
        .child(crate::live::ui::top_buttons(w))
}
