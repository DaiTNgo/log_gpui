//! The tab bar: the tabs of Log Spaces and File Views (`Ws::tabs`: a Log
//! Space and each of its files shown alone have tabs of their own) then one
//! per page. ✕ closes a tab; its Log Space stays in the sidebar.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

/// The widest a tab's name gets before it is cut: a long name truncates
/// instead of widening its tab. One of a kind (only tabs have it).
const TAB_NAME_MAX_W: f32 = 180.0;
/// A File View tab's file icon: a little under `size::ICON_SM`, so it is no
/// taller than the 7 pt dot of a Log Space tab next to it. One of a kind.
const TAB_FILE_ICON: f32 = 11.0;
/// The × of a tab: smaller than `size::ICON_XS`, light next to the name. One of a kind.
const TAB_CLOSE_ICON: f32 = 8.0;

pub fn tab_bar(w: Ws) -> View {
    let Ws { spaces, tabs, status, .. } = w;
    // Each tab with its name, as a memo: a Live batch writes `spaces` (the counts of its Log
    // Space), not a name, so the tabs are not drawn again for it.
    let named = computed(move || {
        tabs.with(|ts| {
            spaces.with(|v| {
                ts.iter()
                    .map(|t| {
                        let (id, part) = (t.space, t.part);
                        // A File View's tab is its file's name.
                        let name = v
                            .iter()
                            .find(|e| e.id == id)
                            .map(|e| match part {
                                None => e.name.clone(),
                                Some(p) => e.loaded.as_ref().and_then(|sp| sp.files.get(p).map(|f| f.name.clone())).or_else(|| e.names.get(p).cloned()).unwrap_or_default(),
                            })
                            .unwrap_or_default();
                        (*t, name)
                    })
                    .collect::<Vec<(crate::saved::TabRef, String)>>()
            })
        })
    });
    view()
        .h(px(size::TAB_BAR_H))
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
            let shown = if w.page.with(|p| p.is_some()) { None } else { w.view_key_tracked() };
            let mut row = view().flex_row().items_stretch().overflow_hidden();
            for (i, (t, name)) in named.get().into_iter().enumerate() {
                let (id, part) = (t.space, t.part);
                let on = shown == Some((id, part));
                let key = match part {
                    None => id.to_string(),
                    Some(p) => format!("{id}-{p}"),
                };
                row = row.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(sp::SM))
                        .pl(px(sp::XL))
                        .pr(px(sp::MD))
                        .cursor_pointer()
                        .bg(rgb(if on { pal::BG.get() } else { pal::CHROME.get() }))
                        .border_r(px(1.0))
                        .border_color(rgb(pal::LINE.get()))
                        .test_id(&format!("tab-{key}"))
                        .on_press(move || {
                            // Back from a page to the tab it covered: keep its line and scroll.
                            if w.view_key_tracked() == Some((id, part)) {
                                w.page.set(None);
                            } else {
                                w.activate_tab(i);
                            }
                        })
                        .child(match part {
                            None => dot(if on { pal::ACCENT.get() } else { pal::GHOST.get() }, size::DOT),
                            Some(_) => view().flex_none().child(icon(ic::FILE, TAB_FILE_ICON).text_color(rgb(if on { pal::ACCENT.get() } else { pal::GHOST.get() }))),
                        })
                        .child(ui(name).max_w(px(TAB_NAME_MAX_W)).truncate().text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })))
                        .child(
                            view()
                                .w(px(size::BADGE_H))
                                .h(px(size::BADGE_H))
                                .rounded(px(radius::MD))
                                .items_center()
                                .justify_center()
                                .hover_bg()
                                .label("Close Tab")
                                .test_id(&format!("close-tab-{key}"))
                                .on_press(move || w.close_tab(i))
                                .child(icon(ic::CLOSE, TAB_CLOSE_ICON).text_color(rgb(pal::FAINT.get()))),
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
                        .gap(px(sp::SM))
                        .pl(px(sp::XL))
                        .pr(px(sp::MD))
                        .cursor_pointer()
                        .bg(rgb(if on { pal::BG.get() } else { pal::CHROME.get() }))
                        .border_r(px(1.0))
                        .border_color(rgb(pal::LINE.get()))
                        .test_id(&format!("tab-{}", p.test_id()))
                        .on_press(move || w.show_page(show.clone()))
                        .child(ui(p.label()).max_w(px(TAB_NAME_MAX_W)).truncate().text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })))
                        .child(
                            view()
                                .w(px(size::BADGE_H))
                                .h(px(size::BADGE_H))
                                .rounded(px(radius::MD))
                                .items_center()
                                .justify_center()
                                .hover_bg()
                                .label("Close")
                                .test_id(&format!("close-tab-{}", p.test_id()))
                                .on_press(move || w.close_page(&close))
                                .child(icon(ic::CLOSE, TAB_CLOSE_ICON).text_color(rgb(pal::FAINT.get()))),
                        ),
                );
            }
            let msg = status.get();
            if !msg.is_empty() && msg != "No Log Space" {
                row = row.child(view().flex_row().items_center().px(px(sp::XL)).child(ui(msg).text_color(rgb(pal::FAINT.get()))));
            }
            row
        }))
}
