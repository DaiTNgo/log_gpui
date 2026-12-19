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
//! Left of each tab's name, one sign at most (live-tab-watch decision 5):
//! the Watch eye of a tab that reads while another shows (with its new
//! ERRORs in red), else the New Lines Sign of a Live tab left whose files
//! changed, else the Live dot of the Live tab shown; without one, the
//! tab's mark.
//!
//! Nothing on the bar changes width on hover, when a group's agent starts
//! or ends a call, or when a tab's sign comes or goes: the × of an Agent
//! Tab, the chip's busy mark and the sign slot keep their room.

use crate::agent_group::{AgentGroup, GROUPS_MAX, group_colors};
use crate::kit::*;
use crate::saved::TabRef;
use crate::start::tip;
use crate::state::*;
use nsh_core::element::desktop::{MenuItem, popup_menu};
use nsh_core::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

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
    // The shown tab, kept in sight of the strip each time the user shows a
    // tab (`tab_reveal`); a rebuild of the tabs alone does not move the
    // strip, so a scroll the user made by hand stays until then.
    let reveal_slot: Rc<RefCell<Option<nsh_core::element::ElementRef>>> = Default::default();
    effect({
        let reveal_slot = reveal_slot.clone();
        move || {
            w.tab_reveal.get();
            let reveal_slot = reveal_slot.clone();
            // Next tick, once the tabs are drawn again with the new shown tab.
            set_timeout(Duration::from_millis(16), move || {
                if let Some(r) = reveal_slot.borrow().as_ref() {
                    r.reveal(nsh_core::RevealOptions::default().horizontal(nsh_core::ScrollAlignment::Nearest).vertical(nsh_core::ScrollAlignment::Nearest).animated(false));
                }
            });
        }
    });
    view()
        .relative()
        .h(px(size::TAB_BAR_H))
        .flex_none()
        .flex_row()
        .items_stretch()
        .bg(rgb(pal::CHROME.get()))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("tabbar")
        .child(dynamic(move || tabs_row(w, names, reveal_slot.clone())))
        .child(dynamic(move || {
            let Some(pct) = w.load_pct.get() else {
                return view().absolute().pointer_events(PointerEvents::None);
            };
            let fill = f32::from(pct.clamp(6, 100)) / 100.0;
            view()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .h(px(sp::XXS))
                .bg(rgb(pal::LINE_SOFT.get()))
                .pointer_events(PointerEvents::None)
                .test_id("loading-bar")
                .child(
                    view()
                        .h_full()
                        .w(percentage(fill))
                        .rounded(px(radius::XS))
                        .bg(rgb(pal::ACCENT.get()))
                        .test_id("loading-bar-fill"),
                )
        }))
}

/// The tabs, the chips, the pages' tabs and the status note, then (an
/// Agent Tab showing) "Apply to my view" at the end. Tracked.
fn tabs_row(w: Ws, names: Memo<Vec<String>>, reveal_slot: Rc<RefCell<Option<nsh_core::element::ElementRef>>>) -> View {
    let Ws { tabs, status, .. } = w;
    // A tab is current only while no page shows over it.
    let shown = if w.page.with(|p| p.is_some()) { None } else { w.shown_tab_tracked() };
    let groups = w.groups.list.get();
    let colors = group_colors();
    let all: Vec<(usize, TabRef)> = tabs.get().into_iter().enumerate().collect();
    let names = names.get();
    let name_of = |i: usize| names.get(i).cloned().unwrap_or_default();
    // The reveal target of the shown tab, when it is drawn (none while a page covers it or its chip folds it).
    *reveal_slot.borrow_mut() = None;
    let reveal_for = |i: usize| -> Option<nsh_core::element::ElementRef> {
        if shown != Some(i) {
            return None;
        }
        let r = element_ref();
        *reveal_slot.borrow_mut() = Some(r.clone());
        Some(r)
    };
    // Sized to its tabs (`flex_none`): the scroll view around it clips and scrolls them.
    let mut row = view().flex_row().items_stretch().h_full().flex_none();
    // The user's tabs.
    for (i, t) in all.iter().filter(|(_, t)| t.is_user()) {
        row = row.child(log_tab(w, *i, *t, name_of(*i), shown == Some(*i), None, reveal_for(*i)));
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
                row = row.child(log_tab(w, *i, *t, name_of(*i), shown == Some(*i), Some(color), reveal_for(*i)));
            }
        }
    }
    // An Agent Tab whose group is not in the table (made without one, as a test does): no chip.
    for (i, t) in all.iter().filter(|(_, t)| t.group.is_some_and(|g| !groups.iter().any(|x| x.id == g))) {
        row = row.child(log_tab(w, *i, *t, name_of(*i), shown == Some(*i), Some(pal::GHOST.get()), reveal_for(*i)));
    }
    // Then one tab per open page (Settings, a Log Format, a Device).
    let current = w.page.get();
    for p in w.pages.get() {
        let on = current.as_ref() == Some(&p);
        let (show, close) = (p.clone(), p.clone());
        // A Compare tab is named by its two Runs, and carries the Compare sign.
        let name = match &p {
            Page::Compare(id) => crate::compare::label(w, *id),
            other => other.label(),
        };
        let mut tab = view()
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
            });
        if matches!(p, Page::Compare(_)) {
            tab = tab.child(icon(ic::COMPARE, size::ICON_SM).text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })));
        }
        row = row.child(
            tab.child(ui(name).max_w(px(TAB_NAME_MAX_W)).truncate().text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })))
                .child(close_box("Close", format!("close-tab-{}", p.test_id()), move || w.close_page(&close))),
        );
    }
    let msg = status.get();
    let loading = w.load_pct.get();
    // The tabs scroll sideways when they are wider than the bar; the status and "Apply to my view" stay put.
    let strip = scroll().horizontal().scrollbar(false).flex_shrink(1.0).min_w(px(0.0)).h_full().test_id("tabbar-scroll").child(row);
    let mut bar = view().flex_1().min_w(px(0.0)).flex_row().items_stretch().child(strip);
    if (!msg.is_empty() && msg != "No Log Space") || loading.is_some() {
        let mut status_slot = view().flex_none().flex_row().items_center().gap(px(sp::SM)).px(px(sp::XL));
        if loading.is_some() {
            status_slot = status_slot.child(
                view()
                    .w(px(sp::SM))
                    .h(px(sp::SM))
                    .flex_none()
                    .rounded(px(radius::FULL))
                    .bg(rgb(pal::ACCENT.get())),
            );
        }
        if !msg.is_empty() && msg != "No Log Space" {
            status_slot = status_slot.child(
                ui(msg.clone())
                    .text_size(px(font::SM))
                    .text_color(rgb(if loading.is_some() { pal::MUTED.get() } else { pal::FAINT.get() }))
                    .test_id("tabbar-status"),
            );
        }
        if let Some(pct) = loading.filter(|&p| p > 0 && !msg.ends_with('%')) {
            status_slot = status_slot.child(
                mono(format!("{pct}%"))
                    .text_size(px(font::XS))
                    .text_color(rgb(pal::ACCENT.get())),
            );
        }
        bar = bar.child(status_slot);
    }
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
        .cursor_pointer()
        .hover_in_hover_bg()
        .label(label)
        .test_id(&id)
        .on_press(press)
        .child(icon(ic::CLOSE, TAB_CLOSE_ICON).text_color(rgb(pal::FAINT.get())))
}

/// The tab `t` (at `i` in `Ws::tabs`), named `name`, showing (`on`) or
/// not. `group`: an Agent Tab's group colour (its dot and band; × only
/// while the pointer is on it, its room kept); None: the user's tab.
fn log_tab(w: Ws, i: usize, t: TabRef, name: String, on: bool, group: Option<u32>, reveal: Option<nsh_core::element::ElementRef>) -> View {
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
        .on_context_menu(move |_: &ContextMenuEvent| tab_menu(w, i));
    if let Some(r) = &reveal {
        tab = tab.element_ref(r);
    }
    // One sign at most, in a slot of one size whatever it shows.
    let sign = computed(move || sign_of(w, &t, on));
    tab = tab.child(sign_slot(sign, part, mark, &key)).child(ui(name.clone()).max_w(px(TAB_NAME_MAX_W)).truncate().text_color(rgb(if on { pal::FG.get() } else { pal::MUTED.get() })));
    // A tab of a Live Log Space says what its sign shows: it reads while
    // another shows (with its new ERRORs), or its files have new lines.
    if w.spaces.with_untracked(|v| v.iter().any(|e| e.id == id && e.kind == crate::saved::SpaceKind::Live)) {
        tab = tab.label(move || SharedString::from(tab_says(&name, sign.get())));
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

/// What a tab's sign slot shows: one sign at most, the first that holds
/// (live-tab-watch decision 5). A Compare tab's sign will come first, once
/// the `compare-runs` change has Compare tabs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sign {
    /// It reads while another tab shows (on Watch, or its Log Space follows
    /// a Remote Command), with the new ERRORs it has not shown.
    Watch(crate::live::Reason, u64),
    /// Its files changed since it was left (the New Lines Sign).
    NewLines,
    /// The tab shown, of a Live Log Space.
    Live,
}

/// The sign of tab `t` (`on`: it shows). Tracked.
fn sign_of(w: Ws, t: &TabRef, on: bool) -> Option<Sign> {
    // compare-runs: `Sign::Compare` for a Compare tab goes here, before Watch.
    if let Some(why) = crate::live::watch_of(w, t) {
        return Some(Sign::Watch(why, crate::live::new_errors(w, t)));
    }
    if !on && crate::live::has_new_lines(w, t.space) {
        return Some(Sign::NewLines);
    }
    if on && crate::live::is_live(w, t.space) {
        return Some(Sign::Live);
    }
    None
}

/// What a tab of a Live Log Space named `name` says to a screen reader.
fn tab_says(name: &str, sign: Option<Sign>) -> String {
    match sign {
        Some(Sign::Watch(why, n)) => {
            let how = match why {
                crate::live::Reason::Command => "reads while its tab is open (Remote Command or Browser Console)",
                crate::live::Reason::Terminal => "reads while its tab is open (a command runs in its Log Terminal)",
                _ => "on Watch",
            };
            match n {
                0 => format!("{name} — {how}"),
                n => format!("{name} — {how} · {}", new_errors_text(n)),
            }
        }
        Some(Sign::NewLines) => format!("{name} — new lines since you left this tab"),
        Some(Sign::Live) | None => name.to_string(),
    }
}

/// `3 new ERRORs`.
fn new_errors_text(n: u64) -> String {
    format!("{n} new {}", if n == 1 { "ERROR" } else { "ERRORs" })
}

/// The count on a Watch sign: `99+` past 99.
fn count_text(n: u64) -> String {
    if n > 99 { "99+".to_string() } else { n.to_string() }
}

/// The slot left of a tab's name: its [`Sign`] when it has one, else its
/// mark (`mark`: a dot, or a File View's file icon, of that colour). One
/// size whatever it shows, so the tab never changes width when a sign
/// comes or goes; the Watch sign's count of new ERRORs lies over the eye's
/// corner and takes no room.
fn sign_slot(sign: Memo<Option<Sign>>, part: Option<usize>, mark: u32, key: &str) -> View {
    let key = key.to_string();
    view().w(px(size::ICON_SM)).h(px(size::ICON_SM)).flex_none().relative().test_id(&format!("tab-sign-{key}")).child(dynamic(move || {
        let slot = || view().w(px(size::ICON_SM)).h(px(size::ICON_SM)).flex_none().relative().items_center().justify_center();
        let file = |color: u32| view().flex_none().child(icon(ic::FILE, TAB_FILE_ICON).text_color(rgb(color)));
        match sign.get() {
            Some(Sign::Watch(why, n)) => {
                let says = match why {
                    crate::live::Reason::Command => "Reads while its tab is open (Remote Command or Browser Console: they have no file to read again)",
                    crate::live::Reason::Terminal => "Reads while its tab is open: a command runs in its Log Terminal, and its output has no file to read again",
                    _ => "On Watch — reads while another tab is shown",
                };
                let tip_text = if n == 0 { says.to_string() } else { format!("{says} · {}", new_errors_text(n)) };
                let mut v = slot().tooltip(tip(tip_text)).test_id(&format!("tab-watch-{key}")).child(icon(ic::EYE, size::ICON_SM).text_color(rgb(pal::ACCENT.get())));
                if n > 0 {
                    v = v.child(
                        view()
                            .absolute()
                            .top(px(-sp::SM))
                            .right(px(-sp::SM))
                            .min_w(px(size::ICON_SM))
                            .h(px(size::ICON_SM))
                            .px(px(sp::XXS))
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::FULL))
                            .bg(rgb(pal::ERROR.get()))
                            .test_id(&format!("tab-errors-{key}"))
                            .child(ui(count_text(n)).text_size(px(font::XS)).line_height(px(size::ICON_SM)).font_weight(font::weight::semibold()).text_color(rgb(pal::BG.get()))),
                    );
                }
                v
            }
            Some(Sign::NewLines) => slot().tooltip(tip("New lines since you left this tab")).test_id(&format!("tab-new-lines-{key}")).child(dot(pal::ACCENT.get(), size::DOT)),
            Some(Sign::Live) => slot().tooltip(tip("Live — new lines come in as they are written")).test_id(&format!("tab-live-{key}")).child(match part {
                None => dot(pal::OK_DOT.get(), size::DOT),
                Some(_) => file(pal::OK_DOT.get()),
            }),
            None => slot().child(match part {
                None => dot(mark, size::DOT),
                Some(_) => file(mark),
            }),
        }
    }))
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
    // A Live Log Space with a file waiting to reconnect: try at once.
    if crate::live::can_reconnect(w, t.space) {
        let id = t.space;
        items.push(MenuItem::new("Reconnect").on_select(move || crate::live::retry_space(w, id)));
        items.push(MenuItem::separator());
    }
    items.push(MenuItem::new("Close Tab").on_select(move || w.close_tab(i)));
    if t.is_user() {
        items.push(MenuItem::new("Compare…").on_select(move || crate::compare::picker::open(w, Some(t.space))));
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
            inner_box_btn(size::BADGE_H, size::BADGE_H, radius::MD)
                .flex_none()
                .label("Agent Group menu")
                .test_id(&format!("group-menu-{n}"))
                .on_press(move || group_menu(w, id))
                .child(more_dots(size::ICON).text_color(rgb(pal::FG2.get()))),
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
