//! What the Bottom View draws: the tab row, a part on a side with its bar,
//! and a part's own window.

use super::dnd::{grip, splitter};
use super::layout::*;
use super::*;
use crate::bookmarks::{LIST_NAME_MAX, cancel_rename, close_list, commit_rename, list_name, new_list, open_list, start_rename};
use crate::kit::*;
use nsh_core::element::desktop::{popup_menu_at, window as app_window};
use nsh_core::{TouchEvent, TouchPhase};

/// The name on list `n`'s tab: its name, or the field while it is renamed.
fn list_label(w: Ws, n: u32, open: bool) -> View {
    let id = if n == 1 { "fp-bookmarks".to_string() } else { format!("fp-bookmarks-{n}") };
    view().flex_row().items_center().min_w(px(0.0)).child(dynamic(move || {
        if w.bottom.renaming.get() != Some(n) {
            w.bottom.names.with(|_| ());
            return view().min_w(px(0.0)).child(tab_text(ui(list_name(w, n)), open).test_id(&format!("{id}-name")));
        }
        let always = KeyOptions { when: nsh_core::keymap::When::Always, ..KeyOptions::default() };
        on_key_with("escape", always, move |_| cancel_rename(w));
        let field = element_ref();
        set_timeout(std::time::Duration::from_millis(30), move || field.focus());
        let t = w.bottom.rename_text;
        view().child(
            nsh_core::element::input()
                .w(px(140.0))
                .h(px(20.0))
                .px(px(4.0))
                .rounded(px(3.0))
                .border_1()
                .border_color(rgb(pal::ACCENT_BORDER.get()))
                .text_size(px(12.0))
                .label("List name")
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
    if k == FpTab::Terminal { "Close Terminal" } else { "Hide Inspector" }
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
    }
}

fn btn(w: Ws, path: &'static str, label: &'static str, id: String, press: impl Fn(Ws, Point<Points>) + 'static) -> View {
    view()
        .w(px(22.0))
        .h(px(22.0))
        .rounded(px(4.0))
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(pal::HOVER.get())))
        .label(label)
        .test_id(&id)
        .on_press(move |e: &PressEvent| press(w, e.page_position))
        .child(icon(path, 12.0).text_color(rgb(pal::MUTED.get())))
}

const SPLIT_ICON: &str = "M2 3h12v10H2z M8 3v10";
const DOCK_ICON: &str = "M2.5 4.5h8v8h-8z M5.5 4.5V2.5h8v8h-3";
/// The place icon: a maximize sign (it opens the places menu, it resizes nothing).
const PLACE_ICON: &str = "M2.5 6V2.5H6 M10 2.5h3.5V6 M13.5 10v3.5H10 M6 13.5H2.5V10";
const PLACE_TIP: &str = "Move: left, right, new window";
const MORE_ICON: &str = "M3.5 8h.01 M8 8h.01 M12.5 8h.01";

/// The one set of buttons of the open group, after its last tab, filling the
/// rest of the row: what the Inspector shows, then [+][place][copy][⋯].
fn actions(w: Ws, k: FpTab) -> View {
    let id = id_of(k);
    let mut v = view().flex_1().min_w(px(0.0)).flex_row().items_center().gap(px(2.0)).pl(px(8.0)).pr(px(6.0)).my(px(4.0)).bg(rgb(pal::BG.get())).rounded(px(5.0)).test_id("bv-actions");
    if k == FpTab::Inspector {
        // Only the Inspector says more: the file and the line it shows, and the file's path.
        v = v.child(crate::inspector::where_text(w).flex_none().text_size(px(11.5)).text_color(rgb(pal::MUTED.get())));
        // The path takes the rest of the row and is cut short there, before the buttons.
        v = v.child(crate::inspector::path_text(w).ml(px(8.0)).flex_1().min_w(px(0.0)).text_size(px(11.5)).text_color(rgb(pal::FAINT.get())).truncate());
        // Pretty: how the JSON of a line shows, before the buttons of its place.
        v = v.child(crate::inspector::pretty_switch(w));
    } else if k == FpTab::Terminal {
        v = v.child(terminal_note(w)).child(spacer());
    } else {
        v = v.child(spacer());
    }
    match k {
        FpTab::Focus => v = v.child(btn(w, ic::PLUS, "New Focus Tab  ⌘⇧F", "new-focus-tab".into(), |w, _| crate::focus_pane::new_tab(w))),
        FpTab::Bookmarks => v = v.child(btn(w, ic::PLUS, "New Bookmarks", "new-bookmarks".into(), |w, _| new_list(w))),
        _ => {}
    }
    v = v.child(btn(w, PLACE_ICON, PLACE_TIP, format!("{id}-place"), move |w, at| place_menu(w, k, at)));
    match k {
        // Its other actions are in the tab's right-click menu.
        FpTab::Focus => v.child(btn(w, ic::COPY, "Copy the lines of this Focus Tab  ⇧⌘C", "fp-copy".into(), |w, _| crate::focus_pane::copy_lines(w))),
        FpTab::Bookmarks => v.child(when(move || !w.bookmarks().is_empty(), move || {
            view()
                .flex_row()
                .gap(px(2.0))
                .child(btn(w, ic::COPY, "Copy the bookmarked lines  ⇧⌘C", "bm-copy".into(), |w, _| w.copy_bookmarked()))
                .child(btn(w, MORE_ICON, "More actions on these lines", "bm-more".into(), |w, at| w.bookmarks_menu(at)))
        })),
        _ => v,
    }
}

/// A tab of the row: its name, × after it when it is open and its group has two tabs or more.
fn tab(label: Text, id: String, open: bool, in_group: impl Fn() -> bool + Copy + 'static, close: Option<(String, Box<dyn Fn()>)>) -> View {
    tab_of(tab_text(label, open), id, open, in_group, close)
}

/// A tab's name as it shows: darker and heavier on the open tab.
fn tab_text(label: Text, open: bool) -> Text {
    label.truncate().text_color(rgb(if open { pal::FG.get() } else { pal::MUTED.get() })).font_weight(FontWeight(if open { 500 } else { 400 }))
}

/// A tab of the row around `label` (its name, or a field for it). `open`:
/// the open tab of its group (darker name); `in_group` (tracked): its group
/// is the part the user works in (on white, the open tab underlined). Read
/// where it is drawn, so a change does not draw the row anew.
fn tab_of(label: impl IntoElement + 'static, id: String, open: bool, in_group: impl Fn() -> bool + Copy + 'static, close: Option<(String, Box<dyn Fn()>)>) -> View {
    let lit_id = id.clone();
    let mut t = view()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .pl(px(10.0))
        .pr(px(if close.is_some() { 4.0 } else { 10.0 }))
        .my(px(4.0))
        .max_w(px(200.0))
        .flex_shrink_0()
        .rounded(px(5.0))
        .cursor_pointer()
        .bg(move || rgb(if in_group() { pal::BG.get() } else { pal::DOCK.get() }))
        .relative()
        .test_id(&id)
        .child(label)
        // The accent line: the open tab of the part the user works in only.
        .child(when(move || open && in_group(), move || view().test_id(&format!("{lit_id}-lit")).absolute().left(px(10.0)).right(px(10.0)).bottom(px(-4.0)).h(px(2.0)).rounded(px(1.0)).bg(rgb(pal::ACCENT.get()))));
    if let Some((cid, f)) = close {
        t = t.child(
            view()
                .w(px(16.0))
                .h(px(16.0))
                .rounded(px(3.0))
                .items_center()
                .justify_center()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .label("Close tab  ⌘W")
                .test_id(&cid)
                .on_press(move || f())
                .child(icon(ic::CLOSE, 9.0).text_color(rgb(pal::MUTED.get()))),
        );
    }
    t
}

/// Focus Tab `i` (number `number`) of a row of `count`: its name, a funnel
/// while its Find Filter narrows it, and × on hover while there are two or
/// more (no key closes a Focus Tab: ⌘W is the Log Space's tab).
fn focus_tab(w: Ws, i: usize, number: u32, count: usize, open: bool, in_group: impl Fn() -> bool + Copy + 'static) -> View {
    let hover = signal(false);
    let funnel = when(move || crate::focus_pane::narrows(w, i), move || {
        view().label("Find Filter is on").test_id(&format!("focus-tab-{number}-funnel")).child(icon(ic::FILTER, 10.0).text_color(rgb(pal::ACCENT.get())))
    });
    let mut t = tab(ui(crate::focus_pane::tab_name(number, count)), format!("focus-tab-{number}"), open, in_group, None)
        .child(funnel)
        .on_mouse_enter(move |_: &MouseEvent| hover.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hover.set(false));
    if count > 1 {
        t = t.child(when(move || hover.get(), move || {
            view()
                .w(px(16.0))
                .h(px(16.0))
                .ml(px(-6.0))
                .mr(px(-6.0))
                .rounded(px(3.0))
                .items_center()
                .justify_center()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .label("Close tab")
                .test_id(&format!("focus-tab-{number}-close"))
                .on_press(move || crate::focus_pane::close_tab(w, i))
                .child(icon(ic::CLOSE, 9.0).text_color(rgb(pal::MUTED.get())))
        }));
    }
    t
}

/// The tab row: the four groups (each there with a tab in the row), split by
/// thin rules; the open group's buttons after its last tab; then a chip for
/// each part away in a window of its own.
fn tab_row(w: Ws) -> View {
    // The lit part is read by each tab where it is drawn: a press that
    // changes it must not draw the row anew and drop the tab being pressed.
    let lit_part = computed(move || active(w));
    let row = dynamic(move || {
        let _ = w.bottom.arrangement.get();
        let l = w.bottom.layout.get_untracked();
        let open = w.bottom.tab.get();
        let shows = w.focus_open.get();
        let tabs = w.fp.tabs.get();
        let active = w.fp.active.get();
        let lists = w.bottom.lists.get();
        let list = w.bottom.list.get();
        let live = present(w, FpTab::Terminal);
        untracked(|| {
            let mut v = view().flex_1().min_w(px(0.0)).flex_row().items_stretch();
            let mut first = true;
            for k in KINDS {
                if k == FpTab::Terminal && !live {
                    continue;
                }
                let tab_place = l.place(k) == Place::Tab;
                let in_group = shows && k == open && tab_place;
                // On white and underlined only while it is the part the user works in.
                let lit = move || in_group && lit_part.get() == Some(k);
                let mut group: Vec<View> = Vec::new();
                match k {
                    FpTab::Focus => {
                        // On a side or in a window, the whole group went there.
                        for (i, t) in tabs.iter().enumerate().filter(|_| tab_place) {
                            let is_open = in_group && i == active;
                            group.push(
                                focus_tab(w, i, t.number, tabs.len(), is_open, lit)
                                    .label("Focus Tab — the lines passing Filter and Search, looked through with its own Find")
                                    .on_press(move || crate::focus_pane::open_tab(w, i))
                                    .on_context_menu(move |e: &ContextMenuEvent| crate::focus_pane::tab_menu(w, i, e.page_position)),
                            );
                        }
                    }
                    FpTab::Bookmarks => {
                        let many = lists.len() > 1;
                        for &n in lists.iter().filter(|_| tab_place) {
                            let is_open = in_group && n == list;
                            let id = if n == 1 { "fp-bookmarks".to_string() } else { format!("fp-bookmarks-{n}") };
                            let close: Option<(String, Box<dyn Fn()>)> = (is_open && many).then(|| (format!("bm-list-{n}-close"), Box::new(move || close_list(w, n)) as Box<dyn Fn()>));
                            group.push(
                                tab_of(list_label(w, n, is_open), id, is_open, lit, close)
                                    .label("Bookmarks — lines kept by hand, with a note")
                                    .on_press(move |e: &PressEvent| press_list(w, n, e, || open_list(w, n)))
                                    .on_context_menu(move |e: &ContextMenuEvent| list_menu(w, n, e.page_position)),
                            );
                        }
                    }
                    FpTab::Terminal | FpTab::Inspector => {
                        if tab_place {
                            let tip = if k == FpTab::Terminal { "Terminal  ⌃` — / commands and ! on the Device" } else { "Inspector  ⌘I — the current line exactly as stored" };
                            group.push(
                                tab(ui(name_of(k)), format!("bv-tab-{}", id_of(k)), in_group, lit, None)
                                    .label(tip)
                                    .on_press(move || open_on(w, k))
                                    .on_context_menu(move |e: &ContextMenuEvent| place_menu(w, k, e.page_position)),
                            );
                        }
                    }
                }
                if group.is_empty() {
                    continue;
                }
                if !first {
                    v = v.child(view().w(px(1.0)).h(px(14.0)).mx(px(4.0)).self_center().bg(rgb(pal::LINE.get())));
                }
                first = false;
                for t in group {
                    v = v.child(t);
                }
                if in_group {
                    v = v.child(actions(w, k));
                }
            }
            for k in KINDS {
                if l.place(k) == Place::Window && (k != FpTab::Terminal || live) {
                    v = v.child(
                        view()
                            .flex_row()
                            .items_center()
                            .flex_shrink_0()
                            .my(px(6.0))
                            .ml(px(6.0))
                            .px(px(8.0))
                            .gap(px(6.0))
                            .rounded(px(4.0))
                            .border(px(1.0))
                            .border_color(rgb(pal::LINE.get()))
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(pal::HOVER.get())))
                            .label("In a window of its own — click to bring it back as a tab")
                            .test_id(&format!("bv-chip-{}", id_of(k)))
                            .on_press(move || move_to(w, k, Place::Tab))
                            .child(icon(DOCK_ICON, 12.0).text_color(rgb(pal::MUTED.get())))
                            .child(ui(format!("{} · own window", name_of(k))).text_size(px(12.0)).text_color(rgb(pal::MUTED.get()))),
                    );
                }
            }
            v
        })
    });
    view().h(px(34.0)).flex_none().flex_row().items_stretch().gap(px(2.0)).pl(px(8.0)).pr(px(6.0)).bg(rgb(pal::DOCK.get())).border_b(px(1.0)).border_color(rgb(pal::CELL_LINE.get())).test_id("bv-tabs").child(row)
}

/// The tabs of group `k` where it was moved (a side, its own window):
/// a press opens one there; × on the open one while there are two or more;
/// + adds one. The Terminal and the Inspector have one tab: their name.
/// On a side (`side`) they are lit only while it is the part the user
/// works in; in its own window, always.
fn group_tabs(w: Ws, k: FpTab, side: bool) -> View {
    let lit_part = computed(move || !side || active(w) == Some(k));
    let lit = move || lit_part.get();
    view().flex_1().min_w(px(0.0)).flex_row().items_stretch().child(dynamic(move || {
        let mut v = view().flex_row().items_stretch().gap(px(2.0));
        if !matches!(k, FpTab::Focus | FpTab::Bookmarks) {
            return v.child(tab(ui(name_of(k)), format!("{}-name", id_of(k)), true, lit, None).on_press(move || {
                focus_part(w, k);
                if k == FpTab::Terminal {
                    crate::terminal::focus(w);
                }
            }));
        }
        if k == FpTab::Focus {
            let tabs = w.fp.tabs.get();
            let active = w.fp.active.get();
            for (i, t) in tabs.iter().enumerate() {
                let open = i == active;
                v = v.child(focus_tab(w, i, t.number, tabs.len(), open, lit).on_press(move || {
                    focus_part(w, k);
                    crate::focus_pane::switch_tab(w, i)
                }));
            }
            v = v.child(btn(w, ic::PLUS, "New Focus Tab  ⌘⇧F", "new-focus-tab".into(), |w, _| crate::focus_pane::new_tab(w)).self_center());
        } else {
            let lists = w.bottom.lists.get();
            let list = w.bottom.list.get();
            let many = lists.len() > 1;
            for &n in &lists {
                let open = n == list;
                let id = if n == 1 { "fp-bookmarks".to_string() } else { format!("fp-bookmarks-{n}") };
                let close: Option<(String, Box<dyn Fn()>)> = (open && many).then(|| (format!("bm-list-{n}-close"), Box::new(move || close_list(w, n)) as Box<dyn Fn()>));
                v = v.child(tab_of(list_label(w, n, open), id, open, lit, close).on_press(move |e: &PressEvent| {
                    focus_part(w, k);
                    press_list(w, n, e, || w.bottom.list.set(n))
                }).on_context_menu(move |e: &ContextMenuEvent| list_menu(w, n, e.page_position)));
            }
            v = v.child(btn(w, ic::PLUS, "New Bookmarks", "new-bookmarks".into(), |w, _| new_list(w)).self_center());
        }
        v
    }))
}

/// The small bar of the part on a side, as tall as the tab row beside it:
/// ⋮⋮, its tabs, the place icon (Back to tab is in its menu).
fn split_bar(w: Ws, k: FpTab) -> View {
    let id = id_of(k);
    view()
        .h(px(34.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .pl(px(4.0))
        .pr(px(4.0))
        .bg(rgb(pal::DOCK.get()))
        .border_b(px(1.0))
        .border_color(rgb(pal::CELL_LINE.get()))
        .child(grip(w, k))
        .child(group_tabs(w, k, true))
        .child(spacer())
        .child(btn(w, PLACE_ICON, PLACE_TIP, format!("{id}-place"), move |w, at| place_menu(w, k, at)))
}

/// The head of a part's own window: its tabs, then the place icon and ×
/// (Inspector, Terminal) or Back to a tab.
fn head(w: Ws, k: FpTab) -> View {
    let mut h = view().h(px(30.0)).flex_none().flex_row().items_center().gap(px(6.0)).pl(px(10.0)).pr(px(4.0)).bg(rgb(pal::CHROME.get())).border_b(px(1.0)).border_color(rgb(pal::LINE.get()));
    h = h.child(group_tabs(w, k, false));
    if k == FpTab::Terminal {
        h = h.child(terminal_note(w));
    }
    h = h.child(spacer());
    if matches!(k, FpTab::Inspector | FpTab::Terminal) {
        // The places menu, and × that hides the part.
        let id = id_of(k);
        h.child(btn(w, PLACE_ICON, PLACE_TIP, format!("{id}-head-place"), move |w, at| place_menu(w, k, at)))
            .child(btn(w, ic::CLOSE, hide_label(k), format!("{id}-head-close"), move |w, _| hide(w, k)))
    } else {
        h.child(btn(w, SPLIT_ICON, "Back to a tab of the Bottom View", format!("{}-to-tab", id_of(k)), move |w, _| move_to(w, k, Place::Tab)))
    }
}

/// "Lines it causes in api-prod show in the view above": what the Terminal's head says.
fn terminal_note(w: Ws) -> View {
    view()
        .flex_row()
        .min_w(px(0.0))
        .overflow_hidden()
        .ml(px(6.0))
        .test_id("term-note")
        .child(ui("Lines it causes in ").text_size(px(11.5)).text_color(rgb(pal::FAINT.get())))
        .child(ui(move || SharedString::from(w.space_name())).text_size(px(11.5)).font_weight(FontWeight(600)).text_color(rgb(pal::FG2.get())))
        .child(ui(" show in the view above").truncate().text_size(px(11.5)).text_color(rgb(pal::FAINT.get())))
}

/// The Bottom View: its top edge resizes it; the part on its left or right
/// takes the full height, and beside it the tab row over the open tab.
pub fn bottom_view(w: Ws) -> impl IntoElement {
    when(move || w.focus_open.get(), move || {
        view()
            .flex_none()
            .relative()
            .h(move || px(w.bottom.layout.with(|l| l.bottom_h)))
            .bg(rgb(pal::BG.get()))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE.get()))
            .test_id("focus")
            .element_ref(&w.bottom.view_ref)
            .child(splitter(w, true, "Drag to resize the Bottom View", "bv-splitter", move || Grab::Bottom(w.bottom.layout.with_untracked(|l| l.bottom_h)), |g| matches!(g, Grab::Bottom(_))).top(px(-3.0)))
            .child(view().flex_1().min_h(px(0.0)).flex_row().child(dynamic(move || {
                let (left, right, center) = sides(w);
                // With nothing left for the tab row, the last part fills the rest.
                let n = left.len() + right.len();
                untracked(|| {
                    // The tab row and the open tab: one column beside the part on a side, which is full height.
                    let open = view()
                        .flex_1()
                        .min_w(move || px(if n > 0 { min_width(w.bottom.tab.get()) } else { 0.0 }))
                        .overflow_hidden()
                        .flex_col()
                        .element_ref(&w.bottom.center_ref)
                        .on_touch(move |e: &TouchEvent| {
                            if e.phase == TouchPhase::Start {
                                focus_part(w, w.bottom.tab.get_untracked());
                            }
                        })
                        .child(tab_row(w)).child(view().flex_1().min_h(px(0.0)).child(dynamic(move || {
                        let k = w.bottom.tab.get();
                        let ok = present(w, k) && place(w, k) == Place::Tab;
                        untracked(|| if ok { body(w, k) } else { view() })
                    })));
                    let fills = |i: usize| !center && i + 1 == n;
                    let mut row = view().flex_1().min_w(px(0.0)).flex_row();
                    for (i, &k) in left.iter().enumerate() {
                        row = row.child(side_part(w, k, true, fills(i)));
                    }
                    if center || n == 0 {
                        row = row.child(open);
                    }
                    for (i, &k) in right.iter().enumerate() {
                        row = row.child(side_part(w, k, false, fills(left.len() + i)));
                    }
                    row
                })
            })))
    })
}

/// Part `k` on a side of the Bottom View, full height and as wide as its
/// own width (narrower when the row runs out of room); its splitter is the
/// edge toward the tab row. `fills`: it takes the rest of the row instead,
/// with no splitter (no tab row is left beside it).
fn side_part(w: Ws, k: FpTab, left: bool, fills: bool) -> View {
    let side = if left { "left" } else { "right" };
    let id = id_of(k);
    let mut v = view()
        .relative()
        .bg(rgb(pal::BG.get()))
        .border_color(rgb(pal::LINE.get()))
        .element_ref(&w.bottom.part_refs[idx(k)])
        .test_id(&format!("split-{id}"))
        // A press anywhere in it makes it the part the user works in.
        .on_touch(move |e: &TouchEvent| {
            if e.phase == TouchPhase::Start {
                focus_part(w, k);
            }
        });
    v = if fills { v.flex_1().min_w(px(min_width(k))) } else { v.flex_shrink(1.0).min_w(px(min_width(k))).w(move || px(w.bottom.layout.with(|l| l.width(k)))) };
    v = if left { v.border_r(px(1.0)) } else { v.border_l(px(1.0)) };
    // What it shows is cut at its edges; its splitter is not.
    v = v.child(view().flex_1().min_h(px(0.0)).min_w(px(0.0)).overflow_hidden().child(split_bar(w, k).test_id(&format!("{side}-{id}"))).child(body(w, k)));
    if fills {
        return v;
    }
    let splitter = splitter(w, false, "Drag to resize the part on the side; double-click to give every part the same width", &format!("split-splitter-{id}"), move || Grab::Split(k, w.bottom.layout.with_untracked(|l| l.width(k)), left), move |g| matches!(g, Grab::Split(o, ..) if o == k))
        .on_press(move |e: &PressEvent| {
            if e.clicks == 2 {
                share_widths(w);
            }
        });
    let splitter = if left { splitter.right(px(-3.0)) } else { splitter.left(px(-3.0)) };
    v.child(splitter)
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
                .default_size(size(px(560.0), px(320.0)))
                .restore_bounds(true)
                .open(move || place(w, k) == Place::Window)
                .on_open_change(move |_| move_to(w, k, Place::Tab))
                .content(move || {
                    // Built again for a new Theme, like the main window.
                    view().flex_1().child(dynamic(move || {
                        w.theme.generation.get();
                        untracked(move || {
                            let v = view().flex_1().bg(rgb(pal::BG.get())).text_color(rgb(pal::FG.get())).test_id(&format!("window-{}", id_of(k)));
                            if k != FpTab::Terminal {
                                return v.child(head(w, k)).child(body(w, k));
                            }
                            v.child(when(move || present(w, k), move || view().flex_1().min_h(px(0.0)).child(head(w, k)).child(body(w, k))))
                                .child(when(move || !present(w, k), move || ui(crate::terminal::NO_DEVICE).p(px(16.0)).text_color(rgb(pal::FAINT.get())).test_id("window-term-none")))
                        })
                    }))
                }),
        );
    }
    v
}
