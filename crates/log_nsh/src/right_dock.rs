//! The right dock: full height beside the center and the status bar, one panel at a time (Filter / Highlights / Columns).

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;
use nsh_core::element::input;

pub fn right_dock(w: Ws) -> impl IntoElement {
    let Ws { side, panel, cols, time_from, time_to, .. } = w;
    let merged = move || w.merged();
    when(move || side.get(), move || {
        // A panel's head line: its name, a summary, and an action on the right.
        let head = |name: &'static str, sum: String, action: Option<View>| {
            let mut h = view()
                .h(px(32.0))
                .flex_none()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .pl(px(12.0))
                .pr(px(8.0))
                .border_b(px(1.0))
                .border_color(rgb(pal::CELL_LINE))
                .test_id("panel-head")
                .child(ui(name).text_size(px(12.0)).font_weight(FontWeight(600)).text_color(rgb(pal::FG)))
                .child(ui(sum).flex_1().truncate().text_size(px(11.5)).text_color(rgb(pal::FAINT)));
            if let Some(a) = action {
                h = h.child(a);
            }
            h
        };
        let body = dynamic(move || match panel.get() {
            Panel::Highlights => view()
                .child(head(
                    Panel::Highlights.label(),
                    "0 on".to_string(),
                    Some(
                        view()
                            .h(px(22.0))
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .px(px(6.0))
                            .rounded(px(4.0))
                            .hover(|s| s.bg(rgb(pal::HOVER)))
                            .label("New Highlight Rule")
                            .child(icon(ic::PLUS, 10.0).text_color(rgb(pal::ACCENT)))
                            .child(ui("New rule").text_size(px(11.5)).text_color(rgb(pal::ACCENT))),
                    ),
                ))
                .child(view().pt(px(10.0)).px(px(18.0)).child(text("A Highlight Rule paints every row that matches it.").font_family(SANS).text_size(px(11.5)).text_color(rgb(pal::HINT)))),
            Panel::Columns => {
                let c = cols.get();
                let row = move |label: &'static str, on: bool, id: &'static str, flip: fn(&mut Cols)| {
                    view()
                        .h(px(26.0))
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .pl(px(23.0))
                        .pr(px(8.0))
                        .mx(px(6.0))
                        .rounded(px(5.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(pal::HOVER)))
                        .test_id(id)
                        .on_press(move || {
                            let mut c = cols.get();
                            flip(&mut c);
                            cols.set(c);
                        })
                        .child(mono(label).flex_1().text_color(rgb(pal::FG)))
                        .child(switch(on))
                };
                let m = merged();
                let shown = 1 + (m && c.source) as usize + c.level as usize + c.module as usize + c.message as usize;
                view()
                    .child(head(Panel::Columns.label(), format!("{shown} shown"), None))
                    .child(
                        view()
                            .mt(px(4.0))
                            .h(px(26.0))
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .pl(px(23.0))
                            .pr(px(8.0))
                            .mx(px(6.0))
                            .child(mono("TIMESTAMP").flex_1().text_color(rgb(pal::FG)))
                            .child(ui("pinned").text_size(px(11.0)).text_color(rgb(pal::FAINT))),
                    )
                    .child(when(move || merged(), move || row("SOURCE", cols.get().source, "col-source", |c| c.source = !c.source)))
                    .child(row("LEVEL", c.level, "col-level", |c| c.level = !c.level))
                    .child(row("MODULE", c.module, "col-module", |c| c.module = !c.module))
                    .child(row("MESSAGE", c.message, "col-message", |c| c.message = !c.message))
            }
            Panel::Filter => {
                let time_field = |placeholder: &'static str, sig: Signal<String>| {
                    input()
                        .flex_1()
                        .h(px(22.0))
                        .px(px(6.0))
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(rgb(pal::LINE))
                        .bg(rgb(pal::BG))
                        .font_family(MONO)
                        .text_size(px(11.5))
                        .placeholder(placeholder)
                        .value(sig)
                        .on_change(move |s: &str| sig.set(s.to_string()))
                };
                view()
                    .child(head(Panel::Filter.label(), "No conditions — every line shows".to_string(), None))
                    .child(
                        view()
                            .mt(px(4.0))
                            .h(px(28.0))
                            .label("Any time form a log line has, such as 10:30, 2026-12-08 10:30:00 or -15m")
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .pl(px(29.0))
                            .pr(px(14.0))
                            .child(ui("Time").w(px(42.0)).text_size(px(12.0)).text_color(rgb(pal::FG)))
                            .child(time_field("from", time_from))
                            .child(ui("–").text_color(rgb(pal::GHOST)))
                            .child(time_field("to", time_to)),
                    )
                    .child(
                        view()
                            .h(px(26.0))
                            .flex_row()
                            .items_center()
                            .gap(px(7.0))
                            .pl(px(15.0))
                            .child(icon(ic::PLUS, 10.0).text_color(rgb(pal::ACCENT)))
                            .child(ui("Filter by column").text_size(px(12.0)).text_color(rgb(pal::ACCENT))),
                    )
            }
        });
        // The footer, in line with the status bar: a button per panel (pressing the
        // one that shows does nothing, so a stray click never closes the dock), then
        // the one that hides the dock.
        let mut footer = view()
            .h(px(28.0))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .px(px(6.0))
            .bg(rgb(pal::CHROME))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE))
            .test_id("right-dock-footer");
        for p in Panel::FOOTER {
            let on = move || panel.get() == p;
            footer = footer.child(
                view()
                    .w(px(26.0))
                    .h(px(22.0))
                    .rounded(px(4.0))
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(move || if on() { rgb(pal::ACCENT_SOFT) } else { rgba(0) })
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .label(p.tip())
                    .test_id(p.button_id())
                    .on_press(move || panel.set(p))
                    .child(icon(p.icon(), 14.0).text_color(move || rgb(if on() { pal::ACCENT } else { pal::MUTED }))),
            );
        }
        let footer = footer.child(spacer()).child(
            view()
                .w(px(26.0))
                .h(px(22.0))
                .rounded(px(4.0))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER)))
                .label("Hide the right dock  ⌘⌥B")
                .test_id("hide-right-dock")
                .on_press(move || side.set(false))
                .child(icon(ic::RIGHT_DOCK, 14.0).text_color(rgb(pal::ACCENT))),
        );
        view()
            .w(px(320.0))
            .flex_none()
            .bg(rgb(pal::DOCK))
            .border_l(px(1.0))
            .border_color(rgb(pal::LINE))
            .test_id("right-dock")
            .child(view().flex_1().min_h(px(0.0)).child(body))
            .child(footer)
    })
}
