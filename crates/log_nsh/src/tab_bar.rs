//! The tab bar: the tabs of Log Spaces and File Views (`Ws::tabs`: a Log
//! Space and each of its files shown alone have tabs of their own), the
//! user's first, then each Agent Group (ADR-0025): its chip (name, colour,
//! busy mark; a press folds or unfolds it, its menu has Follow agent and
//! Close group) and, unfolded, its Agent Tabs; then one tab per page. ✕
//! closes a tab (an Agent Tab's while the pointer is on it); its Log Space
//! stays in the sidebar. A tab is one of a kind by its Log Space, file and
//! Agent Group (`TabRef`). While an Agent Tab shows, "Apply to my view"
//! sits at the bar's end.
//!
//! Nothing on the bar changes width on hover or when a group's agent
//! starts or ends a call: the × of an Agent Tab and the chip's busy mark
//! keep their room.

use crate::agent_group::{AgentGroup, GROUPS_MAX, group_colors};
use crate::kit::*;
use crate::saved::TabRef;
use crate::start::tip;
use crate::state::*;
use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;

/// The widest a tab's name gets before it is cut: a long name truncates
/// instead of widening its tab. One of a kind (only tabs have it).
const TAB_NAME_MAX_W: f32 = 180.0;
/// The widest an Agent Group's name gets on its chip. One of a kind.
const CHIP_NAME_MAX_W: f32 = 140.0;
/// A File View tab's file icon: a little under `size::ICON_SM`, so it is no
/// taller than the 7 pt dot of a Log Space tab next to it. One of a kind.
const TAB_FILE_ICON: f32 = 11.0;
/// The × of a tab: smaller than `size::ICON_XS`, light next to the name. One of a kind.
const TAB_CLOSE_ICON: f32 = 8.0;
/// The band of an Agent Group's colour along the top of its chip and
/// Agent Tabs, drawing them together. One of a kind.
const GROUP_BAND_H: f32 = 2.0;

pub fn tab_bar(w: Ws) -> View {
    let Ws { spaces, tabs, .. } = w;
    // Each tab's name, in `Ws::tabs` order, as a memo: a Live batch writes
    // `spaces` (the counts of its Log Space), not a name, so the tabs are not
    // drawn again for it (signal-placement 07). A File View's tab is its file's name.
    let names = computed(move || {
        tabs.with(|ts| {
            spaces.with(|v| {
                ts.iter()
                    .map(|t| {
                        v.iter()
                            .find(|e| e.id == t.space)
                            .map(|e| match t.part {
                                None => e.name.clone(),
                                Some(p) => e.loaded.as_ref().and_then(|sp| sp.files.get(p).map(|f| f.name.clone())).or_else(|| e.names.get(p).cloned()).unwrap_or_default(),
                            })
                            .unwrap_or_default()
                    })
                    .collect::<Vec<String>>()
            })
        })
    });
    view().h(px(size::TAB_BAR_H)).flex_none().flex_row().items_stretch().bg(rgb(pal::CHROME.get())).border_b(px(1.0)).border_color(rgb(pal::LINE.get())).test_id("tabbar").child(dynamic(move || tabs_row(w, names)))
}

/// The tabs, the chips, the pages' tabs and the status note, then (an
/// Agent Tab showing) "Apply to my view" at the end. Tracked.
fn tabs_row(w: Ws, names: Memo<Vec<String>>) -> View {
    let Ws { tabs, status, .. } = w;
    // A tab is current only while no page shows over it.
    let shown = if w.page.with(|p| p.is_some()) { None } else { w.shown_tab_tracked() };
    let groups = w.groups.list.get();
    let colors = group_colors();
    let all: Vec<(usize, TabRef)> = tabs.get().into_iter().enumerate().collect();
    let names = names.get();
    let name_of = |i: usize| names.get(i).cloned().unwrap_or_default();
    let mut row = view().flex_row().items_stretch().overflow_hidden().min_w(px(0.0)).flex_shrink(1.0);
    // The user's tabs.
    for (i, t) in all.iter().filter(|(_, t)| t.is_user()) {
        row = row.child(log_tab(w, *i, *t, name_of(*i), shown == Some(*i), None));
    }
    // Each Agent Group: its chip, then its Agent Tabs unless folded.
    for g in &groups {
        let color = colors[g.color % GROUPS_MAX];
        let mine: Vec<&(usize, TabRef)> = all.iter().filter(|(_, t)| t.group == Some(g.id)).collect();
        // Folded over the tab that shows: the chip stands for it.
        let lit = !g.open && mine.iter().any(|(i, _)| shown == Some(*i));
        row = row.child(group_chip(w, g, mine.len(), color, lit));
        if g.open {
            for (i, t) in mine {
                row = row.child(log_tab(w, *i, *t, name_of(*i), shown == Some(*i), Some(color)));
            }
        }
    }
    // An Agent Tab whose group is not in the table (made without one, as a test does): no chip.
    for (i, t) in all.iter().filter(|(_, t)| t.group.is_some_and(|g| !groups.iter().any(|x| x.id == g))) {
        row = row.child(log_tab(w, *i, *t, name_of(*i), shown == Some(*i), Some(pal::GHOST.get())));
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
                .flex_none()
                .cursor_pointer()
                .bg(rgb(if on { pal::BG.get() } else { pal::CHROME.get() }))
                .border_r(px(1.0))
                .border_color(rgb(pal::LINE.get()))
                .test_id(&format!("tab-{}", p.test_id()))
                .on_press(move || {
                    w.follow_off();
                    w.show_page(show.clone())
                })
                .child(ui(p.label()).max_w(px(TAB_NAME_MAX_W)).truncate().text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })))
                .child(close_box("Close", format!("close-tab-{}", p.test_id()), move || w.close_page(&close))),
        );
    }
    let msg = status.get();
    if !msg.is_empty() && msg != "No Log Space" {
        row = row.child(view().flex_row().items_center().px(px(sp::XL)).child(ui(msg).text_color(rgb(pal::FAINT.get()))));
    }
    let mut bar = view().flex_1().min_w(px(0.0)).flex_row().items_stretch().child(row);
    // An Agent Tab shows: its view can go to the user's tab.
    if let Some(view_id) = shown.and_then(|i| all.get(i)).filter(|(_, t)| !t.is_user()).map(|(_, t)| t.view) {
        bar = bar.child(spacer()).child(
            view().flex_none().flex_row().items_center().px(px(sp::MD)).tooltip(tip("Copy this Agent Tab's Filter, Time Range, Search and columns to your tab of this Log Space")).child(text_btn(
                "Apply to my view",
                "apply-to-my-view",
                move || w.apply_to_my_view(view_id),
            )),
        );
    }
    bar
}

/// A tab's × box (`label` for screen readers), always there.
fn close_box(label: &'static str, id: String, press: impl Fn() + 'static) -> View {
    view()
        .w(px(size::BADGE_H))
        .h(px(size::BADGE_H))
        .flex_none()
        .rounded(px(radius::MD))
        .items_center()
        .justify_center()
        .hover_bg()
        .label(label)
        .test_id(&id)
        .on_press(press)
        .child(icon(ic::CLOSE, TAB_CLOSE_ICON).text_color(rgb(pal::FAINT.get())))
}

/// The tab `t` (at `i` in `Ws::tabs`), named `name`, showing (`on`) or
/// not. `group`: an Agent Tab's group colour (its dot and band; × only
/// while the pointer is on it, its room kept); None: the user's tab.
fn log_tab(w: Ws, i: usize, t: TabRef, name: String, on: bool, group: Option<u32>) -> View {
    let (id, part) = (t.space, t.part);
    let key = match (t.group, part) {
        (Some(_), _) => format!("v{}", t.view.0),
        (None, None) => id.to_string(),
        (None, Some(p)) => format!("{id}-{p}"),
    };
    let mark = match group {
        Some(c) => c,
        None if on => pal::ACCENT.get(),
        None => pal::GHOST.get(),
    };
    let hover = signal(false);
    let mut tab = view()
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .pl(px(sp::XL))
        .pr(px(sp::MD))
        .flex_none()
        .relative()
        .cursor_pointer()
        .bg(rgb(if on { pal::BG.get() } else { pal::CHROME.get() }))
        .border_r(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id(&format!("tab-{key}"))
        .on_press(move || {
            // Back from a page to the tab it covered: keep its line and scroll.
            if w.shown_tab() == Some(i) {
                w.page.set(None);
            } else {
                // The user goes elsewhere: no group leads the window any more.
                w.follow_off();
                w.activate_tab(i);
            }
        })
        .on_context_menu(move |_: &ContextMenuEvent| tab_menu(w, i))
        .child(match part {
            None => dot(mark, size::DOT),
            Some(_) => view().flex_none().child(icon(ic::FILE, TAB_FILE_ICON).text_color(rgb(mark))),
        })
        .child(ui(name.clone()).max_w(px(TAB_NAME_MAX_W)).truncate().text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })));
    // A tab that reads while another shows says so, with its new ERRORs
    // (what the tab's Watch sign shows is live-tab-watch group 4's).
    if let Some(why) = crate::live::watch_of(w, &t) {
        tab = tab.label(move || {
            let how = match why {
                crate::live::Reason::Command => "reads while its tab is open (Remote Command)",
                _ => "on Watch",
            };
            SharedString::from(match crate::live::new_errors(w, &t) {
                0 => format!("{name} — {how}"),
                n => format!("{name} — {how} · {} new {}", n, if n == 1 { "ERROR" } else { "ERRORs" }),
            })
        });
    }
    let close_id = format!("close-tab-{key}");
    match group {
        None => tab.child(close_box("Close Tab", close_id, move || w.close_tab(i))),
        Some(c) => {
            tab = tab.on_mouse_enter(move |_: &MouseEvent| hover.set(true)).on_mouse_leave(move |_: &MouseEvent| hover.set(false)).child(band(c));
            // × while the pointer is on it; its room is kept, so nothing moves.
            tab.child(view().w(px(size::BADGE_H)).h(px(size::BADGE_H)).flex_none().child(when(
                move || hover.get(),
                move || {
                    let close_id = close_id.clone();
                    close_box("Close Agent Tab", close_id, move || w.close_tab(i))
                },
            )))
        }
    }
}

/// The menu of tab `i`: Watch (a tab of a Live Log Space that follows no
/// Remote Command), then Close Tab and Close Other Tabs.
fn tab_menu(w: Ws, i: usize) {
    let Some(t) = w.tabs.with_untracked(|v| v.get(i).copied()) else { return };
    let mut items = Vec::new();
    if crate::live::can_watch(w, &t) {
        items.push(MenuItem::new("Watch").checked(t.watch).on_select(move || crate::live::toggle_watch(w, i)));
        items.push(MenuItem::separator());
    }
    items.push(MenuItem::new("Close Tab").on_select(move || w.close_tab(i)));
    if t.is_user() {
        items.push(MenuItem::new("Close Other Tabs").on_select(move || w.close_other_tabs(i)));
    }
    let _ = popup_menu(items);
}

/// The band of an Agent Group's colour along the top of its chip or tab.
fn band(color: u32) -> View {
    view().absolute().top(px(0.0)).left(px(0.0)).right(px(0.0)).h(px(GROUP_BAND_H)).bg(rgb(color))
}

/// The chip of group `g` (with `count` Agent Tabs) in its colour: a press
/// folds or unfolds it, ⋯ or a right-click opens its menu. `lit`: folded
/// over the tab that shows. Its busy mark keeps its room, idle or not.
fn group_chip(w: Ws, g: &AgentGroup, count: usize, color: u32, lit: bool) -> View {
    let (id, n) = (g.id, g.id.0);
    let busy = g.busy > 0;
    let says = format!("Agent Group {} · {} · {}", g.name, plural(count, "Agent Tab"), if busy { "working" } else { "idle" });
    view()
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .pl(px(sp::LG))
        .pr(px(sp::XS))
        .flex_none()
        .relative()
        .cursor_pointer()
        .bg(rgb(if lit { pal::BG.get() } else { pal::CHROME.get() }))
        .hover(move |s| s.bg(rgb(pal::hovered(if lit { pal::BG.get() } else { pal::CHROME.get() }))))
        .border_r(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .label(says.clone())
        .tooltip(tip(says))
        .test_id(&format!("group-{n}"))
        .on_press(move || w.flip_group_open(id))
        .on_context_menu(move |_: &ContextMenuEvent| group_menu(w, id))
        .child(band(color))
        .child(icon(if g.open { ic::CHEV_DOWN } else { ic::CHEV_RIGHT }, size::ICON_XS).text_color(rgb(pal::MUTED.get())))
        .child(view().flex_none().child(icon(ic::AGENT, size::ICON_SM).text_color(rgb(color))))
        .child(ui(g.name.clone()).max_w(px(CHIP_NAME_MAX_W)).truncate().text_color(rgb(pal::FG2.get())))
        .child(busy_mark(n, busy, color))
        .child(
            box_btn(size::BADGE_H, size::BADGE_H, radius::MD)
                .flex_none()
                .label("Agent Group menu")
                .test_id(&format!("group-menu-{n}"))
                .on_press(move || group_menu(w, id))
                .child(icon(ic::DOTS, size::ICON_SM).text_color(rgb(pal::MUTED.get()))),
        )
}

/// The chip's busy mark, always the same box: a dot of the group's colour
/// while a call of its agent runs, an empty ring while it is idle.
fn busy_mark(n: u32, busy: bool, color: u32) -> View {
    let mark = view().w(px(size::DOT)).h(px(size::DOT)).flex_none().rounded(px(radius::FULL));
    if busy { mark.bg(rgb(color)).label("Working").test_id(&format!("group-{n}-busy")) } else { mark.border(px(1.0)).border_color(rgb(pal::GHOST.get())).label("Idle").test_id(&format!("group-{n}-idle")) }
}

/// The chip's menu: Follow agent (ticked while on), Close group.
fn group_menu(w: Ws, id: crate::state::GroupId) {
    let Some(g) = w.group(id) else { return };
    let follow = g.follow;
    let items = vec![MenuItem::new("Follow agent").checked(follow).on_select(move || w.set_follow(id, !follow)), MenuItem::separator(), MenuItem::new("Close group").on_select(move || w.close_group(id))];
    let _ = popup_menu(items);
}
