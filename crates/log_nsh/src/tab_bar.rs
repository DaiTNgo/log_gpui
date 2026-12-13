//! The tab bar: the tabs of Log Spaces and File Views (`Ws::tabs`: a Log
//! Space and each of its files shown alone have tabs of their own) then one
//! per page. ✕ closes a tab; its Log Space stays in the sidebar.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

pub fn tab_bar(w: Ws) -> View {
    let Ws { spaces, tabs, file, status, .. } = w;
    view()
        .h(px(32.0))
        .flex_none()
        .flex_row()
        .items_stretch()
        .bg(rgb(pal::CHROME.get()))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("tabbar")
        // The tabs of Log Spaces and File Views; × closes one (its Log Space stays).
        .child(dynamic(move || {
            // A tab is current only while no page shows over it.
            let shown = if w.page.with(|p| p.is_some()) { None } else { file.with(|f| f.as_ref().map(|f| (f.id, f.part))) };
            let mut row = view().flex_row().items_stretch().overflow_hidden();
            for (i, t) in tabs.get().into_iter().enumerate() {
                let (id, part) = (t.space, t.part);
                let on = shown == Some((id, part));
                // A File View's tab is its file's name.
                let name = spaces
                    .with(|v| {
                        v.iter().find(|e| e.id == id).map(|e| match part {
                            None => e.name.clone(),
                            Some(p) => e.loaded.as_ref().and_then(|sp| sp.files.get(p).map(|f| f.name.clone())).or_else(|| e.names.get(p).cloned()).unwrap_or_default(),
                        })
                    })
                    .unwrap_or_default();
                let key = match part {
                    None => id.to_string(),
                    Some(p) => format!("{id}-{p}"),
                };
                row = row.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .pl(px(12.0))
                        .pr(px(8.0))
                        .cursor_pointer()
                        .bg(rgb(if on { pal::BG.get() } else { pal::CHROME.get() }))
                        .border_r(px(1.0))
                        .border_color(rgb(pal::LINE.get()))
                        .test_id(&format!("tab-{key}"))
                        .on_press(move || {
                            // Back from a page to the tab it covered: keep its line and scroll.
                            if w.file.with(|f| f.as_ref().map(|f| (f.id, f.part))) == Some((id, part)) {
                                w.page.set(None);
                            } else {
                                w.activate_tab(i);
                            }
                        })
                        .child(match part {
                            None => dot(if on { pal::ACCENT.get() } else { pal::GHOST.get() }, 7.0),
                            Some(_) => view().flex_none().child(icon(ic::FILE, 11.0).text_color(rgb(if on { pal::ACCENT.get() } else { pal::GHOST.get() }))),
                        })
                        .child(ui(name).max_w(px(180.0)).truncate().text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })))
                        .child(
                            view()
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(4.0))
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                                .label("Close Tab")
                                .test_id(&format!("close-tab-{key}"))
                                .on_press(move || w.close_tab(i))
                                .child(icon(ic::CLOSE, 8.0).text_color(rgb(pal::FAINT.get()))),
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
                        .bg(rgb(if on { pal::BG.get() } else { pal::CHROME.get() }))
                        .border_r(px(1.0))
                        .border_color(rgb(pal::LINE.get()))
                        .test_id(&format!("tab-{}", p.test_id()))
                        .on_press(move || w.show_page(show.clone()))
                        .child(ui(p.label()).max_w(px(180.0)).truncate().text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })))
                        .child(
                            view()
                                .w(px(18.0))
                                .h(px(18.0))
                                .rounded(px(4.0))
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                                .label("Close")
                                .test_id(&format!("close-tab-{}", p.test_id()))
                                .on_press(move || w.close_page(&close))
                                .child(icon(ic::CLOSE, 8.0).text_color(rgb(pal::FAINT.get()))),
                        ),
                );
            }
            let msg = status.get();
            if !msg.is_empty() && msg != "No Log Space" {
                row = row.child(view().flex_row().items_center().px(px(12.0)).child(ui(msg).text_color(rgb(pal::FAINT.get()))));
            }
            row
        }))
}
