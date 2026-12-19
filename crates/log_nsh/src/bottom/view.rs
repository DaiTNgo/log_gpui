//! What the Bottom View draws: each column's tab row (every tab a grip that
//! drags its group), the open groups, the drag's preview layers and a
//! group's own window.

use super::dnd::{DropKind, bottom_touch, drag_left, drag_over, drop_group, drop_lift, edge_bands_but, lift, no_split_cols, splitter};
use super::layout::*;
use super::*;
use crate::bookmarks::{LIST_NAME_MAX, cancel_rename, close_list, commit_rename, list_name, new_list, open_list, start_rename};
use crate::kit::*;
use nsh_core::element::desktop::{popup_menu_at, window as app_window};
use nsh_core::{Cursor, TouchEvent};
use std::rc::Rc;

/// The name on list `n`'s tab: its name, or the field while it is renamed.
fn list_label(w: Ws, n: u32, open: bool, lit: impl Fn() -> bool + Copy + 'static) -> View {
    let id = if n == 1 { "fp-bookmarks".to_string() } else { format!("fp-bookmarks-{n}") };
    view().flex_row().items_center().min_w(px(0.0)).child(dynamic(move || {
        w.bottom.names.with(|_| ());
        let name = tab_text(ui(list_name(w, n)), open, lit).test_id(&format!("{id}-name"));
        if w.bottom.renaming.get() != Some(n) {
            return view().min_w(px(0.0)).child(name);
        }
        let always = KeyOptions { when: nsh_core::keymap::When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| cancel_rename(w));
        let field = element_ref();
        set_timeout(std::time::Duration::from_millis(30), move || field.focus());
        let t = w.bottom.rename_text;
        // The field lies over the name (kept in place, unseen), as wide as it:
        // renaming never widens the tab and moves nothing after it.
        view().min_w(px(0.0)).relative().child(name.opacity(0.0)).child(
            nsh_core::element::input()
                .absolute()
                .left(px(-sp::XS))
                .right(px(-sp::XS))
                .top(px(-sp::XXS))
                .h(px(size::BTN_XS))
                .px(px(sp::XS))
                .rounded(px(radius::SM))
                .border_1()
                .border_color(rgb(pal::ACCENT_BORDER.get()))
                .text_size(px(font::MONO))
                .label("List name")
                .drag_value(DragValue::new(NoDrag))
                .value(t)
                .on_change(move |s: &str| t.set(s.chars().take(LIST_NAME_MAX).collect()))
                .on_submit(move |_: &str| commit_rename(w))
                .element_ref(&field)
                .test_id(&format!("{id}-rename")),
        )
    }))
}

/// A press on list `n`'s tab: opens it; a double click edits its name.
fn press_list(w: Ws, n: u32, e: &PressEvent, open: impl Fn()) {
    if e.clicks == 2 {
        start_rename(w, n);
    } else if e.clicks < 2 {
        open();
    }
}

/// The place icon pressed: the places menu. It resizes and moves nothing by
/// itself. Made under the root, so the tab row drawn anew (a Live Log Space
/// that reconnects) does not drop what its items do.
fn place_menu(w: Ws, k: FpTab, at: Point<Points>) {
    w.root.run(|| {
        let _ = popup_menu_at(place_items(w, k, || {}), at);
    });
}

fn hide_label(k: FpTab) -> &'static str {
    match k {
        FpTab::Terminal => "Close Terminal",
        FpTab::Otel => "Hide OpenTelemetry",
        _ => "Hide Inspector",
    }
}

fn list_menu(w: Ws, n: u32, at: Point<Points>) {
    let one = w.bottom.lists.with_untracked(|v| v.len() < 2);
    let mut items = vec![MenuItem::new("Rename…").on_select(move || start_rename(w, n)), MenuItem::separator()];
    items.extend(place_items(w, FpTab::Bookmarks, move || w.bottom.list.set(n)));
    items.push(MenuItem::separator());
    items.push(MenuItem::new("Close list").disabled(one).on_select(move || close_list(w, n)));
    let _ = popup_menu_at(items, at);
}

// ----- the parts -------------------------------------------------------------------------

/// What part `k` shows, in whatever place.
fn body(w: Ws, k: FpTab) -> View {
    match k {
        FpTab::Focus => crate::focus_pane::focus_tab(w),
        FpTab::Bookmarks => crate::bookmarks::bookmarks_tab(w),
        FpTab::Terminal => crate::terminal::body(w),
        FpTab::Inspector => crate::inspector::body(w),
        FpTab::Otel => crate::otel_tab::body(w),
    }
}

fn btn(w: Ws, path: &'static str, label: impl Into<SharedString>, id: String, press: impl Fn(Ws, Point<Points>) + 'static) -> View {
    box_btn(size::BTN_SM, size::BTN_SM, radius::MD)
        .flex_shrink_0()
        .label(label.into())
        .test_id(&id)
        .on_press(move |e: &PressEvent| press(w, e.page_position))
        .child(icon(path, size::ICON_SM).text_color(rgb(pal::MUTED.get())))
}

/// The place icon of group `k` in the Bottom View: it opens the places
/// menu. A group is dragged by its tabs (`grip`), not by this.
fn place_btn(w: Ws, k: FpTab) -> View {
    let id = format!("{}-place", id_of(k));
    box_btn(size::BTN_SM, size::BTN_SM, radius::MD)
        .flex_shrink_0()
        .label(PLACE_TIP)
        .test_id(&id)
        .on_press(move |e: &PressEvent| place_menu(w, k, e.page_position))
        .child(icon(PLACE_ICON, size::ICON_SM).text_color(rgb(pal::MUTED.get())))
}

/// The native drag preview follows the pointer without a window-wide touch
/// overlay.  A quick click never shows it: NSH cancels the press only when a
/// drag has crossed its activation threshold.
fn drag_preview(k: FpTab) -> View {
    view()
        .flex_row()
        .items_center()
        .px(px(sp::MD))
        .py(px(sp::XS))
        .bg(rgb(pal::BG.get()))
        .border_1()
        .border_color(rgb(pal::ACCENT.get()))
        .rounded(px(radius::SM))
        .opacity(0.95)
        .child(ui(name_of(k)).text_color(rgb(pal::FG.get())).font_weight(font::weight::semibold()))
}

const SPLIT_ICON: &str = "M2 3h12v10H2z M8 3v10";
const DOCK_ICON: &str = "M2.5 4.5h8v8h-8z M5.5 4.5V2.5h8v8h-3";
/// The place icon: a maximize sign (it opens the places menu, it resizes nothing).
const PLACE_ICON: &str = "M2.5 6V2.5H6 M10 2.5h3.5V6 M13.5 10v3.5H10 M6 13.5H2.5V10";
const PLACE_TIP: &str = "Move: split, move to another column or a window (or drag a tab)";

/// The value a drag from a tab's × or a name being edited carries: no
/// place takes it, so pressing there and moving drags no group (and the
/// press is no click on ×).
pub(super) struct NoDrag;

/// How long a press on a tab lasts before its group is held up.
const LIFT_MS: f32 = 350.0;

/// A tab of group `k` made a grip of the whole group: dragging it carries
/// `k` (a quick press still opens it), and a long press holds the group up
/// at once (`lift`), before the pointer moves.
fn grip(w: Ws, k: FpTab, t: View) -> View {
    t.drag_value(DragValue::new(k))
        .drag_preview(drag_preview(k))
        .long_press_delay(LIFT_MS)
        .on_long_press(move |e: &PressEvent| lift(w, k, e.page_position.x.0, e.page_position.y.0))
        .on_press_up(move || drop_lift(w))
}

/// Group `k` is held up or dragged (read where it is drawn, never by a tab row being built).
fn held(w: Ws, k: FpTab) -> bool {
    w.bottom.lifted.with(|l| l.map(|(g, _, _)| g)) == Some(k) || w.bottom.dragged.get() == Some(k)
}
/// A tray with an arrow going up out of it: Export…
const EXPORT_ICON: &str = "M8 10V2.5 M5.2 5.2 8 2.5l2.8 2.7 M3 9.5v4h10v-4";

/// The buttons of group `k`, inside its box after its last tab:
/// Focus [+][copy][place], Bookmarks [+][export][place], the Terminal
/// [place], the Inspector Pretty and [place].
fn actions(w: Ws, k: FpTab) -> View {
    let id = id_of(k);
    let mut v = view().flex_row().items_center().gap(px(sp::XXS)).pl(px(sp::SM)).pr(px(sp::XS)).flex_shrink_0().test_id(&format!("bv-actions-{id}"));
    match k {
        FpTab::Focus => {
            v = v
                .child(btn(w, ic::PLUS, format!("New Focus Tab  {}", crate::palette_ui::key_label("mod+shift+f")), "new-focus-tab".into(), |w, _| crate::focus_pane::new_tab(w)))
                // Its other actions are in the tab's right-click menu.
                .child(btn(w, ic::COPY, format!("Copy the lines of this Focus Tab  {}", crate::palette_ui::key_label("shift+mod+c")), "fp-copy".into(), |w, _| crate::focus_pane::copy_lines(w)));
        }
        FpTab::Bookmarks => {
            // Export is always there (dimmed and inert while the list is
            // empty), so the list filling or emptying never moves the row.
            let some = move || !w.bookmarks().is_empty();
            v = v.child(btn(w, ic::PLUS, "New Bookmarks", "new-bookmarks".into(), |w, _| new_list(w))).child(
                view()
                    .flex_row()
                    .flex_shrink_0()
                    .opacity(move || if some() { 1.0 } else { alpha::DISABLED })
                    .test_id("bm-actions")
                    .child(btn(w, EXPORT_ICON, "Export…", "bm-export".into(), move |w, _| if some() { w.export_bookmarks() })),
            );
        }
        FpTab::Terminal | FpTab::Otel => {}
        FpTab::Inspector => {
            // Pretty: how the JSON of a line shows, before the place button.
            v = v.child(crate::inspector::pretty_switch(w));
        }
    }
    v.child(place_btn(w, k))
}

/// The tab row's height, and its tabs' (the row less its top inset).
const ROW_H: f32 = size::BOTTOM_ROW_H;
const TAB_H: f32 = size::BOTTOM_TAB_H;
/// The widest a tab of the row grows before its name is cut short: one of a kind.
const TAB_MAX_W: f32 = 200.0;
/// The × glyph inside a tab's 16 pt close slot: one of a kind, a point
/// under `size::ICON_XS` so it sits inside the slot's hover square.
const CLOSE_GLYPH: f32 = 9.0;

/// The strip a group's box sits on: its boxes stand on its bottom line.
fn strip() -> View {
    view().h(px(ROW_H)).flex_none().flex_row().items_end().gap(px(sp::MD)).px(px(sp::MD)).bg(rgb(pal::DOCK.get())).border_b(px(1.0)).border_color(rgb(pal::LINE.get()))
}

/// The box of group `k` in a strip, square-cornered: its tabs side by
/// side, split by rules as tall as the box, then, while it is the open
/// group (`open`), its buttons after one more rule. Nothing in it appears on hover, so the row
/// never shifts under the pointer. The open group's box may narrow (the
/// Inspector's "file · line" is cut short); the others keep their width.
fn group_box(w: Ws, k: FpTab, tabs: Vec<View>, acts: Option<Rc<dyn Fn() -> View>>, open: bool, show_acts: impl Fn() -> bool + 'static) -> View {
    let id = id_of(k);
    let mut b = view()
        .flex_row()
        .items_stretch()
        .relative()
        .h(px(TAB_H))
        .border_t(px(1.0))
        .border_l(px(1.0))
        .border_r(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::DOCK.get()))
        // Slid along the tab row while a drag there shows a new order (read here only: nothing is built again).
        .left(move || px(w.bottom.rail_dx.with(|a| a[idx(k)])))
        // Dimmed while held up or dragged: it stays where it is until the drop.
        .opacity(move || if held(w, k) { alpha::DISABLED } else { 1.0 })
        .test_id(&format!("bv-group-{id}"));
    b = if open { b.flex_shrink(1.0).min_w(px(0.0)) } else { b.flex_shrink_0() };
    let mut tab_row_inner = view().flex_row().items_stretch().h_full();
    for (i, t) in tabs.into_iter().enumerate() {
        if i > 0 {
            tab_row_inner = tab_row_inner.child(rule());
        }
        tab_row_inner = tab_row_inner.child(t);
    }
    let tab_strip = if open {
        view().flex_shrink(1.0).min_w(px(0.0)).h_full().child(scroll().horizontal().scrollbar(false).flex_1().min_w(px(0.0)).h_full().child(tab_row_inner))
    } else {
        tab_row_inner
    };
    b = b.child(tab_strip);
    match acts {
        Some(a) if open => b.child(when(show_acts, move || view().flex_row().items_stretch().flex_shrink_0().child(rule()).child(a()))),
        _ => b,
    }
}

/// The rule between two tabs of a box, and before its buttons: as tall as
/// the box and of its edge's color, so a box reads as cells.
fn rule() -> View {
    view().w(px(1.0)).flex_none().bg(rgb(pal::LINE.get()))
}

/// A tab of the row: its name, × on hover when its group has two tabs or more.
fn tab(label: Text, id: String, open: bool, lit: impl Fn() -> bool + Copy + 'static, close: Close) -> View {
    tab_of(tab_text(label, open, lit), id, open, lit, close)
}

/// A tab's × slot: `None` for a tab that never closes (Terminal,
/// Inspector); `Some(None)` for one that could but is alone in its group (its
/// room kept, nothing in it, so a second tab made or closed never changes
/// its width); `Some(Some((id, close)))` for × on hover.
type Close = Option<Option<(String, Box<dyn Fn()>)>>;

/// A tab's name as it shows: dark on the open tab while its group is the
/// part the user works in, muted otherwise. One weight for every tab, so
/// opening another never changes a tab's width.
fn tab_text(label: Text, open: bool, lit: impl Fn() -> bool + 'static) -> Text {
    label.truncate().text_color(move || rgb(if open && lit() { pal::FG.get() } else { pal::MUTED.get() }))
}

/// A tab of a box around `label` (its name, or a field for it), full
/// height. `open`: the open tab of its group, on the ground of what it
/// shows and over the strip's line, so it joins it. `lit` (tracked): its
/// group is the part the user works in (read where it is drawn, so a
/// change does not draw the row anew). `close`: × while the pointer is on
/// it, its room kept while hidden (see [`Close`]).
fn tab_of(label: impl IntoElement + 'static, id: String, open: bool, lit: impl Fn() -> bool + Copy + 'static, close: Close) -> View {
    let lit_id = id.clone();
    let hover = signal(false);
    let mut t = view()
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .pl(px(sp::XL))
        .pr(px(if close.is_some() { sp::SM } else { sp::XL }))
        .max_w(px(TAB_MAX_W))
        .flex_shrink_0()
        .cursor_pointer()
        .relative()
        .test_id(&id)
        .on_mouse_enter(move |_: &MouseEvent| hover.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hover.set(false))
        .child(label)
        // Marks the open tab of the part the user works in (nothing to see: its name is dark).
        .child(when(move || open && lit(), move || view().test_id(&format!("{lit_id}-lit")).absolute().left(px(0.0)).bottom(px(0.0)).w(px(1.0)).h(px(1.0))));
    let close = match close {
        Some(c) => {
            // Its room is kept while alone or hidden: never a shift.
            t = t.child(view().w(px(size::ICON_LG)).h(px(size::ICON_LG)).flex_none().test_id(&format!("{id}-slot")));
            c
        }
        None => None,
    };
    // The open tab: the ground of what it shows, over the strip's line. Another: a
    // shade darker under the pointer (lighter on a dark Theme), square like the tab.
    t = if open { t.bg(rgb(pal::BG.get())).mb(px(-1.0)) } else { t.hover(|s| s.bg(rgb(pal::hovered(pal::DOCK.get())))) }; // token-ok: -1 lays the open tab over the strip's 1 pt line
    if let Some((cid, f)) = close {
        // Its room is kept while hidden: the pointer coming on never shifts the row.
        let f = Rc::new(f);
        t = t.child(view().absolute().right(px(sp::SM)).top(px(0.0)).bottom(px(0.0)).w(px(size::ICON_LG)).justify_center().child(when(move || hover.get(), move || {
            let f = f.clone();
            // A shade darker than the tab under it (the open tab's ground, or another's under the pointer).
            let ground = if open { pal::BG.get() } else { pal::hovered(pal::DOCK.get()) };
            view()
                .w(px(size::ICON_LG))
                .h(px(size::ICON_LG))
                .rounded(px(radius::SM))
                .items_center()
                .justify_center()
                .hover(move |s| s.bg(rgb(pal::blend(ground, pal::FG.get(), alpha::HOVER_STRONG))))
                .label("Close tab")
                .test_id(&cid)
                .drag_value(DragValue::new(NoDrag))
                .on_press(move || f())
                .child(icon(ic::CLOSE, CLOSE_GLYPH).text_color(rgb(pal::MUTED.get())))
        })));
    }
    t
}

/// Focus Tab `i` (number `number`) of a row of `count`: its name, a funnel
/// while its Find Filter narrows it, and × on hover while there are two or
/// more (no key closes a Focus Tab: ⌘W is the Log Space's tab).
fn focus_tab(w: Ws, i: usize, number: u32, count: usize, open: bool, lit: impl Fn() -> bool + Copy + 'static) -> View {
    let funnel = when(move || crate::focus_pane::narrows(w, i), move || {
        view().label("Find Filter is on").test_id(&format!("focus-tab-{number}-funnel")).child(icon(ic::FILTER, size::ICON_XS).text_color(rgb(pal::ACCENT.get())))
    });
    let close: Close = Some((count > 1).then(|| (format!("focus-tab-{number}-close"), Box::new(move || crate::focus_pane::close_tab(w, i)) as Box<dyn Fn()>)));
    let name = tab_text(ui(crate::focus_pane::tab_name(number)), open, lit);
    tab_of(view().flex_row().items_center().gap(px(sp::XS)).min_w(px(0.0)).child(name).child(funnel), format!("focus-tab-{number}"), open, lit, close)
}

/// The tab row of column `c`: a box for each group there with its tabs, the
/// open group's buttons inside its box; in the first column drawn, then a
/// chip for each group away in a window of its own.
fn tab_row(w: Ws, c: usize, first: bool) -> View {
    // The lit part is read by each tab where it is drawn: a press that
    // changes it must not draw the row anew and drop the tab being pressed.
    let lit_part = computed(move || active(w));
    let row = dynamic(move || {
        let _ = w.bottom.arrangement.get();
        let l = w.bottom.layout.get_untracked();
        let open = open_in(w, c);
        let shows = w.focus_open.get();
        // Only what the groups of this column show: a column without the
        // Focus Tabs is not drawn anew when they change (a Live Log Space
        // changes them often), nor one without Bookmarks when its lists do,
        // so a press on its buttons is never dropped half way.
        let here = l.column(c);
        let (tabs, active) = if here.contains(&FpTab::Focus) { (w.fp.tabs.get(), w.fp.active.get()) } else { (Vec::new(), 0) };
        let (lists, list) = if here.contains(&FpTab::Bookmarks) { (w.bottom.lists.get(), w.bottom.list.get()) } else { (Vec::new(), 0) };
        let pres = presence(w);
        untracked(|| {
            let mut v = view().flex_1().min_w(px(0.0)).h_full().flex_row().items_end().gap(px(sp::MD));
            for k in l.column(c) {
                if !pres[idx(k)] {
                    continue;
                }
                let in_group = shows && k == open;
                // Its open tab's name is dark only while it is the part the user works in.
                let lit = move || in_group && lit_part.get() == Some(k);
                let mut group: Vec<View> = Vec::new();
                match k {
                    FpTab::Focus => {
                        for (i, t) in tabs.iter().enumerate() {
                            let is_open = in_group && i == active;
                            group.push(grip(w, k,
                                focus_tab(w, i, t.number, tabs.len(), is_open, lit)
                                    .label("Focus Tab — the lines passing Filter and Search, looked through with its own Find")
                                    .on_press(move || crate::focus_pane::open_tab(w, i))
                                    .on_context_menu(move |e: &ContextMenuEvent| crate::focus_pane::tab_menu(w, i, e.page_position)),
                            ));
                        }
                    }
                    FpTab::Bookmarks => {
                        let many = lists.len() > 1;
                        for &n in &lists {
                            let is_open = in_group && n == list;
                            let id = if n == 1 { "fp-bookmarks".to_string() } else { format!("fp-bookmarks-{n}") };
                            let close: Close = Some(many.then(|| (format!("bm-list-{n}-close"), Box::new(move || close_list(w, n)) as Box<dyn Fn()>)));
                            group.push(grip(w, k,
                                tab_of(list_label(w, n, is_open, lit), id, is_open, lit, close)
                                    .label("Bookmarks — lines kept by hand, with a note")
                                    .on_press(move |e: &PressEvent| press_list(w, n, e, || open_list(w, n)))
                                    .on_context_menu(move |e: &ContextMenuEvent| list_menu(w, n, e.page_position)),
                            ));
                        }
                    }
                    FpTab::Terminal | FpTab::Inspector | FpTab::Otel => {
                        let tip = match k {
                            FpTab::Terminal => format!("Terminal  {} — / commands and ! on the Device", crate::palette_ui::key_label("ctrl+`")),
                            FpTab::Otel => "OpenTelemetry — the traces of this Log Space, and their spans' lines".to_string(),
                            _ => format!("Inspector  {} — the current line exactly as stored", crate::palette_ui::key_label("mod+i")),
                        };
                        group.push(grip(w, k,
                            tab(ui(name_of(k)), format!("bv-tab-{}", id_of(k)), in_group, lit, None)
                                .label(tip)
                                .on_press(move || open_on(w, k))
                                .on_context_menu(move |e: &ContextMenuEvent| place_menu(w, k, e.page_position)),
                        ));
                    }
                }
                v = v.child(group_box(w, k, group, Some(Rc::new(move || actions(w, k))), in_group, move || lit_part.get() == Some(k)).element_ref(&w.bottom.group_refs[idx(k)]));
            }
            if first {
                for k in l.order {
                    if l.slot(k) == Slot::Window && pres[idx(k)] {
                        v = v.child(
                            row_btn()
                                .flex_shrink_0()
                                .self_center()
                                .mt(px(-sp::XS))
                                .h(px(size::BTN_SM))
                                .px(px(sp::MD))
                                .gap(px(sp::SM))
                                .rounded(px(radius::MD))
                                .border(px(1.0))
                                .border_color(rgb(pal::LINE.get()))
                                .label("In a window of its own — click to bring it back")
                                .test_id(&format!("bv-chip-{}", id_of(k)))
                                .on_press(move || move_to(w, k, MoveTo::First))
                                .child(icon(DOCK_ICON, size::ICON_SM).text_color(rgb(pal::MUTED.get())))
                                .child(ui(format!("{} · own window", name_of(k))).text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get()))),
                        );
                    }
                }
            }
            v
        })
    });
    strip().test_id(&format!("bv-tabs-{c}")).element_ref(&w.bottom.bar_refs[c]).child(row)
}

/// The box of group `k` in its own window: its tabs, a press opens one
/// there; × on hover while there are two or more. The Terminal and the
/// Inspector have one tab: their name. The box holds only + (the window's
/// head has the rest); its open tab is always dark.
fn group_tabs(w: Ws, k: FpTab) -> View {
    let lit = move || true;
    let acts: Option<Rc<dyn Fn() -> View>> = match k {
        FpTab::Focus => Some(Rc::new(move || view().flex_row().items_center().px(px(sp::XS)).child(btn(w, ic::PLUS, format!("New Focus Tab  {}", crate::palette_ui::key_label("mod+shift+f")), "new-focus-tab".into(), |w, _| crate::focus_pane::new_tab(w))))),
        FpTab::Bookmarks => Some(Rc::new(move || view().flex_row().items_center().px(px(sp::XS)).child(btn(w, ic::PLUS, "New Bookmarks", "new-bookmarks".into(), |w, _| new_list(w))))),
        _ => None,
    };
    view().flex_1().min_w(px(0.0)).h_full().flex_row().items_end().child(dynamic(move || {
        let mut tabs: Vec<View> = Vec::new();
        match k {
            FpTab::Terminal | FpTab::Inspector | FpTab::Otel => {
                tabs.push(tab(ui(name_of(k)), format!("{}-name", id_of(k)), true, lit, None).on_press(move || {
                    focus_part(w, k);
                    if k == FpTab::Terminal {
                        crate::terminal::focus(w);
                    }
                }));
            }
            FpTab::Focus => {
                let all = w.fp.tabs.get();
                let active = w.fp.active.get();
                for (i, t) in all.iter().enumerate() {
                    let open = i == active;
                    tabs.push(focus_tab(w, i, t.number, all.len(), open, lit).on_press(move || {
                        focus_part(w, k);
                        crate::focus_pane::switch_tab(w, i)
                    }));
                }
            }
            FpTab::Bookmarks => {
                let lists = w.bottom.lists.get();
                let list = w.bottom.list.get();
                let many = lists.len() > 1;
                for &n in &lists {
                    let open = n == list;
                    let id = if n == 1 { "fp-bookmarks".to_string() } else { format!("fp-bookmarks-{n}") };
                    let close: Close = Some(many.then(|| (format!("bm-list-{n}-close"), Box::new(move || close_list(w, n)) as Box<dyn Fn()>)));
                    tabs.push(tab_of(list_label(w, n, open, lit), id, open, lit, close).on_press(move |e: &PressEvent| {
                        focus_part(w, k);
                        press_list(w, n, e, || w.bottom.list.set(n))
                    }).on_context_menu(move |e: &ContextMenuEvent| list_menu(w, n, e.page_position)));
                }
            }
        }
        let acts = acts.clone();
        untracked(move || group_box(w, k, tabs, acts, true, lit))
    }))
}

/// The head of a part's own window: its box, then the place icon and ×
/// (Inspector, Terminal) or Back to a tab.
fn head(w: Ws, k: FpTab) -> View {
    let mut h = strip().gap(px(sp::SM)).child(group_tabs(w, k));
    if k == FpTab::Terminal {
        h = h.child(terminal_note(w).self_center().mb(px(-sp::SM)));
    }
    let buttons = view().flex_row().items_center().gap(px(sp::XXS)).self_center().mb(px(-sp::SM));
    let buttons = if matches!(k, FpTab::Inspector | FpTab::Terminal | FpTab::Otel) {
        // The places menu, and × that hides the part.
        let id = id_of(k);
        buttons
            .child(btn(w, PLACE_ICON, PLACE_TIP, format!("{id}-head-place"), move |w, at| place_menu(w, k, at)))
            .child(btn(w, ic::CLOSE, hide_label(k), format!("{id}-head-close"), move |w, _| hide(w, k)))
    } else {
        buttons.child(btn(w, SPLIT_ICON, "Back to the Bottom View", format!("{}-to-tab", id_of(k)), move |w, _| move_to(w, k, MoveTo::First)))
    };
    h.child(buttons)
}

/// Where the lines the Terminal causes show: "Lines it causes in api-prod
/// show in the view above" in its own window.
fn terminal_note(w: Ws) -> View {
    view()
        .flex_row()
        .min_w(px(0.0))
        .overflow_hidden()
        .gap(px(sp::XS))
        .ml(px(sp::SM))
        .label("Lines a command causes show in this Log Space, in the view above")
        .test_id("term-note")
        .child(ui("Lines it causes in").text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())))
        .child(ui(move || SharedString::from(w.space_name())).truncate().text_size(px(font::SM)).font_weight(font::weight::semibold()).text_color(rgb(pal::FG2.get())))
        .child(ui("show in the view above").truncate().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())))
}

/// The first size of a part's own window: one of a kind, room for a
/// Focus Tab's rows or the Terminal's prompt and some lines.
const OWN_WINDOW_W: f32 = 560.0;
const OWN_WINDOW_H: f32 = 320.0;

/// The gap around the Bottom View's islands and between them (while there are two columns or more).
const GAP: f32 = sp::SM;

/// A column of the Bottom View on the ground of what it shows; an island
/// (edged, rounded) while `split`, there being two columns or more.
fn island(split: bool) -> View {
    let v = view().flex_col().bg(rgb(pal::BG.get())).overflow_hidden();
    if split { v.border_1().border_color(rgb(pal::LINE.get())).rounded(px(radius::XL)) } else { v }
}

/// The Bottom View: its top edge resizes it; its columns side by side, each
/// a tab row over its open group, the last one filling the rest.
pub fn bottom_view(w: Ws) -> impl IntoElement {
    when(move || w.focus_open.get(), move || {
        // Islands only while there are two columns or more: then each is
        // one, on the window's own ground, a gap between them and around them.
        let split = computed(move || cols(w).len() > 1);
        let (frame, insert) = drop_zone(w);
        let (proxy, bands, grabbing) = lift_layers(w);
        view()
            .flex_none()
            .relative()
            .h(move || px(w.bottom.layout.with(|l| l.bottom_h)))
            .bg(move || rgb(if split.get() { pal::WELL.get() } else { pal::BG.get() }))
            .p(move || px(if split.get() { GAP } else { 0.0 }))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE.get()))
            .flex_col()
            .test_id("focus")
            .element_ref(&w.bottom.view_ref)
            .can_drop(|value: &DragValue| value.downcast_ref::<FpTab>().is_some())
            .on_drag_over(move |event: &DragEvent| {
                if let Some(&group) = event.value.downcast_ref::<FpTab>() {
                    drag_over(w, group, event.position.x.0, event.position.y.0);
                }
            })
            .on_drag_leave(move |_: &DragEvent| drag_left(w))
            .on_drop(move |event: &DragEvent| {
                if let Some(&group) = event.value.downcast_ref::<FpTab>() {
                    drop_group(w, group, event.position.x.0, event.position.y.0);
                }
            })
            .on_touch(move |e: &TouchEvent| bottom_touch(w, e))
            .child(splitter(w, true, "Drag to resize the Bottom View", "bv-splitter", move || Grab::Bottom(w.bottom.layout.with_untracked(|l| l.bottom_h)), |g| matches!(g, Grab::Bottom(_))).top(move || px(if split.get() { 0.0 } else { -3.0 })))
            .child(view().flex_1().min_h(px(0.0)).flex_row().child(dynamic(move || {
                let drawn = cols(w);
                untracked(|| {
                    let n = drawn.len();
                    let mut row = view().flex_1().min_w(px(0.0)).overflow_hidden().flex_row().gap(px(GAP));
                    for (i, (c, _)) in drawn.iter().enumerate() {
                        row = row.child(column(w, *c, i == 0, i + 1 == n, n > 1));
                    }
                    row
                })
            })))
            .child(bands)
            .child(frame)
            .child(insert)
            .child(proxy)
            .child(grabbing)
    })
}

/// Column `c` of the Bottom View: its tab row over its open group's body.
/// `first`: it holds the chips of the groups in a window of their own.
/// `last`: it fills the rest of the row and has no splitter; any other is
/// as wide as its own width (narrower when the row runs out of room) with
/// its splitter on its right edge. `split`: an island among others.
fn column(w: Ws, c: usize, first: bool, last: bool, split: bool) -> View {
    let least = move || px(w.bottom.layout.with(|l| l.min_col_width(c, untracked(|| presence(w)))));
    let mut v = view().relative().element_ref(&w.bottom.col_refs[c]).test_id(&format!("bv-col-{c}"));
    v = if last { v.flex_1().min_w(least) } else { v.flex_shrink(1.0).min_w(least).w(move || px(w.bottom.layout.with(|l| l.width(c)))) };
    let body_of = view().flex_1().min_h(px(0.0)).child(dynamic(move || {
        let k = open_in(w, c);
        let ok = present(w, k) && slot(w, k).col() == Some(c);
        untracked(|| if ok { body(w, k) } else { view() })
    }));
    v = v.child(island(split).flex_1().min_h(px(0.0)).min_w(px(0.0)).child(tab_row(w, c, first)).child(body_of));
    if last {
        return v;
    }
    let splitter = splitter(w, false, "Drag to resize the column; double-click to give every column the same width", &format!("col-splitter-{c}"), move || Grab::Split(c, w.bottom.layout.with_untracked(|l| l.width(c))), move |g| matches!(g, Grab::Split(o, _) if o == c))
        .on_press(move |e: &PressEvent| {
            if e.clicks == 2 {
                share_widths(w);
            }
        });
    v.child(splitter.right(px(-GAP)))
}

/// Where a drop would put the dragged group, while the drag is over such a
/// place: an accent frame over what it would take, saying what the drop
/// does, and on a tab row where it would go in. Outside the columns built
/// from the layout, so showing it builds nothing again (the place icon
/// being dragged stays); it takes no touches.
fn drop_zone(w: Ws) -> (impl IntoElement, impl IntoElement) {
    let rel = move |r: Rect| w.bottom.shown_at.get().map(|s| Rect { x: r.x - s.x, y: r.y - s.y, ..r });
    let zone = computed(move || w.bottom.plan.with(|p| p.and_then(|p| p.zone)).and_then(rel));
    let line = computed(move || w.bottom.plan.with(|p| p.and_then(|p| p.line)).and_then(rel));
    let label = computed(move || w.bottom.plan.with(|p| p.map_or("", |p| p.kind.label())));
    let at = move |m: Memo<Option<Rect>>, f: fn(Rect) -> f32| move || px(m.with(|z| z.map_or(0.0, f)));
    let frame = when(move || zone.with(|z| z.is_some()), move || {
            view()
                .absolute()
                .left(at(zone, |r| r.x))
                .top(at(zone, |r| r.y))
                .w(at(zone, |r| r.w))
                .h(at(zone, |r| r.h))
                .border(px(2.0))
                .border_color(rgb(pal::ACCENT.get()))
                .rounded(px(radius::XL))
                .bg(rgba(pal::accent_a(0x22)))
                .items_center()
                .justify_center()
                .pointer_events(PointerEvents::None)
                .test_id("bv-drop-zone")
                // A join has no word: the frame and the insertion line are enough.
                .child(when(move || !label.with(|l| l.is_empty()), move || {
                    view()
                        .px(px(sp::LG))
                        .py(px(sp::XS))
                        .rounded(px(radius::FULL))
                        .bg(rgb(pal::ACCENT.get()))
                        .test_id("bv-drop-label")
                        .child(ui(move || SharedString::from(label.get())).font_weight(font::weight::semibold()).text_color(rgb(pal::BG.get())))
                }))
    });
    let insert = when(move || line.with(|z| z.is_some()), move || {
            view()
                .absolute()
                .left(at(line, |r| r.x))
                .top(at(line, |r| r.y))
                .w(at(line, |r| r.w))
                .h(at(line, |r| r.h))
                .rounded(px(radius::XS))
                .bg(rgb(pal::ACCENT.get()))
                .pointer_events(PointerEvents::None)
                .test_id("bv-drop-line")
    });
    (frame, insert)
}

/// What shows while a group is held up by a long press or dragged, outside
/// the columns built from the layout (showing it builds no tab again, so
/// the tab pressed stays the drag's source); none takes a touch's place in
/// a drop. `proxy`: the group's name at the pointer while it is held and
/// has not moved (the same view as Native Shell's preview, anchored the
/// same way, so it takes over without a jump). `bands`: each column's edge
/// bands, faint, where a drop makes a new column. `grabbing`: the closed
/// hand over the Bottom View while the drag is on it.
fn lift_layers(w: Ws) -> (impl IntoElement, impl IntoElement, impl IntoElement) {
    let b = w.bottom;
    let held = computed(move || b.lifted.with(|l| l.is_some()) || b.dragged.with(|d| d.is_some()));
    let rel = move |r: Rect| b.shown_at.get().map(|s| Rect { x: r.x - s.x, y: r.y - s.y, ..r });
    let proxy = dynamic(move || {
        let Some((k, x, y)) = b.lifted.get() else { return view() };
        let at = b.shown_at.get_untracked().map_or((x, y), |s| (x - s.x, y - s.y));
        untracked(|| drag_preview(k).absolute().left(px(at.0)).top(px(at.1)).pointer_events(PointerEvents::None).test_id("bv-lift-proxy"))
    });
    // Over a tab row the drop joins it: no band says anything there.
    let joining = computed(move || b.plan.with(|p| p.is_some_and(|p| p.kind == DropKind::Join)));
    let bands = dynamic(move || {
        if !held.get() || joining.get() {
            return view();
        }
        let Some(k) = b.lifted.with(|l| l.map(|(g, _, _)| g)).or_else(|| b.dragged.get()) else { return view() };
        let skip = no_split_cols(w, k);
        let rects: Vec<(usize, Rect, Rect)> =
            edge_bands_but(&b.col_at.get(), &b.bar_at.get(), &skip).into_iter().filter_map(|(c, l, r)| Some((c, rel(l)?, rel(r)?))).collect();
        untracked(|| {
            let mut v = view().absolute().left(px(0.0)).top(px(0.0)).w(px(0.0)).h(px(0.0)).pointer_events(PointerEvents::None);
            for (c, left, right) in rects {
                for (r, side) in [(left, "left"), (right, "right")] {
                    v = v.child(
                        view()
                            .absolute()
                            .left(px(r.x + 2.0))
                            .top(px(r.y + 2.0))
                            .w(px((r.w - 4.0).max(0.0)))
                            .h(px((r.h - 4.0).max(0.0)))
                            .border(px(1.0))
                            .border_dashed()
                            .border_color(rgb(pal::LINE.get()))
                            .rounded(px(radius::XL))
                            .pointer_events(PointerEvents::None)
                            .test_id(&format!("bv-edge-{c}-{side}")),
                    );
                }
            }
            v
        })
    });
    // The closed hand needs a view of its own over the Bottom View: a drop
    // is found by the destinations' frames, not by what is under the
    // pointer, so it takes nothing from the drag.
    let grabbing = when(move || b.dragged.with(|d| d.is_some()), move || {
        view().absolute().left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0)).cursor(Cursor::Grabbing).test_id("bv-grabbing")
    });
    (proxy, bands, grabbing)
}

/// A window of its own for each part in that place (titled with its name
/// only). Closing the window brings the part back as a tab. The Terminal's
/// stays while a Log Space without a Device shows, and says so.
pub fn windows(w: Ws) -> impl IntoElement {
    let mut v = view().absolute().w(px(0.0)).h(px(0.0));
    for k in KINDS {
        v = v.child(
            app_window()
                .id(format!("bottom-{}", key_of(k)))
                // A Focus Tab's window says what it lists: Search (and its Find with the Find Filter on).
                .title(move || if k == FpTab::Focus { crate::focus_pane::open_window_title(w) } else { name_of(k).to_string() })
                .default_size(size(px(OWN_WINDOW_W), px(OWN_WINDOW_H)))
                .restore_bounds(true)
                .open(move || slot(w, k) == Slot::Window)
                .on_open_change(move |_| move_to(w, k, MoveTo::First))
                .content(move || {
                    // Built again for a new Theme, like the main window.
                    view().flex_1().child(dynamic(move || {
                        w.theme.generation.get();
                        untracked(move || {
                            let v = view().flex_1().bg(rgb(pal::BG.get())).text_color(rgb(pal::FG.get())).test_id(&format!("window-{}", id_of(k)));
                            if !matches!(k, FpTab::Terminal | FpTab::Otel) {
                                return v.child(head(w, k)).child(body(w, k));
                            }
                            v.child(when(move || present(w, k), move || view().flex_1().min_h(px(0.0)).child(head(w, k)).child(body(w, k))))
                                .child(when(move || !present(w, k), move || ui(absent_text(k)).p(px(sp::XXL)).text_color(rgb(pal::FAINT.get())).test_id(&format!("window-{}-none", id_of(k)))))
                        })
                    }))
                }),
        );
    }
    v
}
