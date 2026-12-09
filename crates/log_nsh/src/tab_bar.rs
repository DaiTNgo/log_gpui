//! The tab bar: one tab per open Log Space.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

pub fn tab_bar(w: Ws) -> View {
    let Ws { spaces, file, status, .. } = w;
    let activate = move |sp: Option<SharedSpace>| w.activate(sp);
    let close_space = move |id: u64| w.close_space(id);
    view()
        .h(px(32.0))
        .flex_none()
        .flex_row()
        .items_stretch()
        .bg(rgb(pal::CHROME))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE))
        .test_id("tabbar")
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(2.0))
                .px(px(6.0))
                .border_r(px(1.0))
                .border_color(rgb(pal::LINE))
                .child(view().w(px(24.0)).items_center().child(ui("←").text_color(rgb(pal::MUTED))))
                .child(view().w(px(24.0)).items_center().child(ui("→").text_color(rgb(pal::GHOST)))),
        )
        // One tab per open Log Space; × closes it.
        .child(dynamic(move || {
            // A space's tab is current only while no page shows over it.
            let shown = if w.page.with(|p| p.is_some()) { None } else { file.with(|f| f.as_ref().map(|f| f.id)) };
            let mut row = view().flex_row().items_stretch().overflow_hidden();
            for sp in spaces.get() {
                let on = shown == Some(sp.id);
                let (pick, id) = (sp.clone(), sp.id);
                row = row.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .pl(px(12.0))
                        .pr(px(8.0))
                        .cursor_pointer()
                        .bg(rgb(if on { pal::BG } else { pal::CHROME }))
                        .border_r(px(1.0))
                        .border_color(rgb(pal::LINE))
                        .test_id(&format!("tab-{id}"))
                        .on_press(move || {
                            // Back from a page to the space it covered: keep its line and scroll.
                            if w.file.with(|f| f.as_ref().map(|f| f.id)) == Some(pick.id) {
                                w.page.set(None);
                            } else {
                                activate(Some(pick.clone()));
                            }
                        })
                        .child(dot(if on { pal::ACCENT } else { pal::GHOST }, 7.0))
                        .child(ui(sp.space.name.clone()).max_w(px(180.0)).truncate().text_color(rgb(if on { pal::FG } else { pal::MUTED })))
                        .child(
                            view()
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(4.0))
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(rgb(pal::HOVER)))
                                .label("Close Log Space")
                                .test_id(&format!("close-tab-{id}"))
                                .on_press(move || close_space(id))
                                .child(icon(ic::CLOSE, 8.0).text_color(rgb(pal::FAINT))),
                        ),
                );
            }
            // Then one tab per open page (Settings, a Log Format, a Device).
            let current = w.page.get();
            for p in w.pages.get() {
                let on = current.as_ref() == Some(&p);
                let (show, close) = (p.clone(), p.clone());
                row = row.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .pl(px(12.0))
                        .pr(px(8.0))
                        .cursor_pointer()
                        .bg(rgb(if on { pal::BG } else { pal::CHROME }))
                        .border_r(px(1.0))
                        .border_color(rgb(pal::LINE))
                        .test_id(&format!("tab-{}", p.test_id()))
                        .on_press(move || w.show_page(show.clone()))
                        .child(ui(p.label()).max_w(px(180.0)).truncate().text_color(rgb(if on { pal::FG } else { pal::MUTED })))
                        .child(
                            view()
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(4.0))
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(rgb(pal::HOVER)))
                                .label("Close")
                                .test_id(&format!("close-tab-{}", p.test_id()))
                                .on_press(move || w.close_page(&close))
                                .child(icon(ic::CLOSE, 8.0).text_color(rgb(pal::FAINT))),
                        ),
                );
            }
            let msg = status.get();
            if !msg.is_empty() && msg != "No Log Space" {
                row = row.child(view().flex_row().items_center().px(px(12.0)).child(ui(msg).text_color(rgb(pal::FAINT))));
            }
            row
        }))
}
