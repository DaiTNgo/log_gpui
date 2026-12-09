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
        .border_color(move || rgb(if wrong() { 0xE5A39D } else if has() { 0x9DB8F0 } else { pal::LINE }))
        .bg(rgb(pal::BG))
        .test_id("go-to-time")
        .tooltip(view().px(px(8.0)).py(px(4.0)).rounded(px(5.0)).bg(rgb(pal::FG)).child(ui(tip).text_size(px(11.5)).text_color(rgb(pal::BG))))
        .child(icon(ic::CLOCK, 14.0).text_color(move || rgb(if wrong() { pal::ERROR } else if has() { pal::ACCENT } else { pal::MUTED })))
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
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .opacity(if ok { 1.0 } else { 0.6 })
                    .label("Go to time")
                    .test_id("go-to-time-go")
                    .on_press(move || go_to_time())
                    .child(ui("↵").text_size(px(12.0)).text_color(rgb(if ok { pal::ACCENT } else { pal::ERROR })))
            } else {
                view().mr(px(3.0)).px(px(4.0)).rounded(px(3.0)).border_1().border_color(rgb(pal::LINE)).child(mono("⌃G").text_size(px(10.5)).text_color(rgb(pal::FAINT)))
            }
        }))
}
pub fn view_bar(w: Ws) -> View {
    let Ws { regex, query, .. } = w;
    view()
        .h(px(44.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .pl(px(14.0))
        .pr(px(10.0))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE_SOFT))
        .bg(rgb(pal::BG))
        .test_id("viewbar")
        .child(
            view()
                .flex_1()
                .min_w(px(320.0))
                .h(px(30.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .pl(px(10.0))
                .pr(px(5.0))
                .rounded(px(7.0))
                .border_1()
                .border_color(rgb(pal::LINE))
                .bg(rgb(pal::BG))
                .child(icon(ic::SEARCH, 14.0).text_color(rgb(pal::MUTED)))
                .child(
                    input()
                        .flex_1()
                        .font_family(MONO)
                        .text_size(px(13.0))
                        .placeholder("Search")
                        .value(query)
                        .on_change(move |s: &str| query.set(s.to_string()))
                        .test_id("search"),
                )
                .child(view().w(px(24.0)).items_center().child(ui("↑").text_color(rgb(pal::MUTED))))
                .child(view().w(px(24.0)).items_center().child(ui("↓").text_color(rgb(pal::MUTED))))
                .child(
                    view()
                        .w(px(26.0))
                        .h(px(24.0))
                        .rounded(px(5.0))
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(move || if regex.get() { rgb(pal::ACCENT_SOFT) } else { rgba(0) })
                        .label("Regex")
                        .test_id("regex")
                        .on_press(move || regex.set(!regex.get()))
                        .child(mono(".*").font_weight(FontWeight(600)).text_color(move || rgb(if regex.get() { pal::ACCENT } else { pal::MUTED }))),
                ),
        )
        .child(go_to_field(w))
        .child(crate::actions::more_button(w))
}
