//! The Inspector, below the view: the current line exactly as stored, in full.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

pub fn inspector_dock(w: Ws) -> impl IntoElement {
    let Ws { file, selected, inspector, .. } = w;
    let selected_text = move || w.selected_text();
    when(move || inspector.get(), move || {
        view()
            .flex_none()
            .max_h(px(220.0))
            .bg(rgb(pal::BG))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE))
            .test_id("inspector")
            .child(
                view()
                    .h(px(28.0))
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .pl(px(8.0))
                    .pr(px(6.0))
                    .child(icon(ic::GRIP, 12.0).text_color(rgb(pal::FAINT)))
                    .child(ui("Inspector").text_size(px(12.0)).font_weight(FontWeight(600)))
                    // The file of the selected row (or of a one-file space).
                    .child(
                        mono(move || {
                            SharedString::from(match selected_text() {
                                Some((_, _, src)) => src,
                                None => file.with(|f| f.as_ref().and_then(|f| (f.space.files.len() == 1).then(|| f.space.files[0].name.clone())).unwrap_or_default()),
                            })
                        })
                        .text_size(px(11.5))
                        .text_color(rgb(pal::FAINT)),
                    )
                    .child(ui(move || SharedString::from(selected.get().map_or(String::new(), |n| format!("line {}", spaced(n + 1))))).text_size(px(12.0)).text_color(rgb(pal::FAINT)))
                    .child(spacer())
                    .child(icon_btn(ic::DOCK, "Move the Inspector", "inspector-dock", || false, || {}))
                    .child(icon_btn(ic::CLOSE, "Hide Inspector ⌘I", "inspector-close", || false, move || inspector.set(false))),
            )
            .child(dynamic(move || {
                let body = view().flex_row().pb(px(10.0)).pr(px(14.0));
                match selected_text() {
                    Some((n, line, _)) => body
                        .child(mono(spaced(n + 1)).w(px(64.0)).pr(px(10.0)).text_right().text_size(px(11.0)).text_color(rgb(pal::GHOST)))
                        // Its text can be selected, to paint it: M, H, or a right click.
                        .child(
                            view()
                                .flex_1()
                                .selectable(true)
                                .selection_menu(w.text_menu())
                                .on_text_selection_change({
                                    let line = line.clone();
                                    move |e: &TextSelectionEvent| w.text_selected(n, &line, 0, &e.text, e.start)
                                })
                                .test_id("inspector-text")
                                .child(crate::marks::painted(&line, 12.5, &w.paint_of(n, &line)).whitespace_normal()),
                        ),
                    None => body.pl(px(64.0)).child(text("Click a line to see all of its text here.").font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::FAINT))),
                }
            }))
    })
}
