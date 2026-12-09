//! The Focus Pane: collapsed to its tab strip by default.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

pub fn focus_pane(w: Ws) -> View {
    let Ws { focus_open, query, .. } = w;
    view()
        .flex_none()
        .h(move || px(if focus_open.get() { 300.0 } else { 33.0 }))
        .bg(rgb(pal::BG))
        .border_t(px(1.0))
        .border_color(rgb(pal::LINE))
        .test_id("focus")
        .child(
            view()
                .h(px(32.0))
                .flex_none()
                .flex_row()
                .items_stretch()
                .bg(rgb(pal::CHROME))
                .border_b(px(1.0))
                .border_color(rgb(pal::LINE))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .px(px(12.0))
                        .max_w(px(280.0))
                        .cursor_pointer()
                        .bg(move || rgb(if focus_open.get() { pal::BG } else { pal::CHROME }))
                        .border_r(px(1.0))
                        .border_color(rgb(pal::LINE))
                        .test_id("focus-tab")
                        .on_press(move || focus_open.set(!focus_open.get()))
                        .child(icon(ic::SEARCH, 13.0).text_color(rgb(pal::MUTED)))
                        .child(
                            mono(move || {
                                let q = query.get();
                                SharedString::from(if q.is_empty() { "(empty)".to_string() } else { q })
                            })
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(rgb(pal::FG2)),
                        ),
                )
                .child(view().justify_center().ml(px(4.0)).child(icon_btn(ic::PLUS, "New Focus Tab ⌘⇧F", "new-focus-tab", || false, || {})))
                .child(spacer())
                .child(
                    view().justify_center().mr(px(6.0)).child(
                        view()
                            .w(px(24.0))
                            .h(px(24.0))
                            .rounded(px(5.0))
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(pal::HOVER)))
                            .test_id("toggle-focus")
                            .on_press(move || focus_open.set(!focus_open.get()))
                            .child(dynamic(move || icon(if focus_open.get() { ic::CHEV_DOWN } else { ic::CHEV_UP }, 10.0).text_color(rgb(pal::MUTED)))),
                    ),
                ),
        )
        .child(when(move || focus_open.get(), move || {
            view().flex_1().pt(px(14.0)).pl(px(74.0)).child(
                text(move || {
                    SharedString::from(if query.get().is_empty() {
                        "Type a Search Expression above: this Focus Tab lists the lines passing Filter and that Search."
                    } else {
                        "Search is not wired in log_nsh yet."
                    })
                })
                .font_family(SANS)
                .text_size(px(12.5))
                .text_color(rgb(pal::FAINT)),
            )
        }))
}
