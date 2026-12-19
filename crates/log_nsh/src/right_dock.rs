//! The right dock: full height beside the center and the status bar, one panel at a time (Filter / Highlights / Columns).

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;
use crate::filter_hl::{Rule, RuleKind, rule_colors, time_ok};
use log_core::filter::ValueState;
use nsh_core::element::input;
use nsh_core::keymap::When;
use nsh_core::{DragEvent, DragValue};

/// Payload carried when dragging a Highlight Rule row (`nsh 0.10.0`).
#[derive(Clone, Copy)]
struct RuleDrag(u64);

/// Where the names in the dock's lists start: a Filter column's (after its
/// chevron and gap), the Time label, the Columns' names (inside their
/// `sp::SM` margin), and what an open Filter column shows under its name.
const NAME_X: f32 = 29.0;
/// The + of "Filter by column": 2 pt right of the chevrons above it, so the
/// thinner glyph reads in line with them (its own).
const ADD_X: f32 = 15.0;
/// A dock footer's button: wider than tall, as in the left dock's footer.
const FOOT_BTN_W: f32 = 26.0;
/// The dot on the Filter's footer button while it has conditions on: smaller
/// than `size::DOT`, it sits in the button's corner.
const ON_DOT: f32 = 5.0;
/// The Time Range row: its 22 pt fields with 3 pt above and below.
const TIME_ROW_H: f32 = 28.0;
/// Room for "Time" (12 pt) before the From field.
const TIME_LABEL_W: f32 = 42.0;
/// Tallest value list inside one Filter column island (~8.5 rows, so the
/// ninth peeks when more wait below; shorter lists shrink to fit).
const COLUMN_VALUES_MAX_H: f32 = size::BTN_SM * 8.5;
/// A Filter Value's checkbox, beside its 12 pt mono value.
const CHECK_BOX: f32 = 13.0;
/// The empty Highlights panel's hint inset (its own).
const HINT_X: f32 = 18.0;
/// A Highlight Palette swatch to pick (new rule, recolor).
const SWATCH: f32 = 18.0;
/// The swatches under a rule being recolored: past its grip, under its color.
const RECOLOR_X: f32 = 30.0;
/// Why a rule being edited was not taken: under its condition field.
const EDIT_ERR_X: f32 = 42.0;

pub fn right_dock(w: Ws) -> impl IntoElement {
    let Ws { side, panel, cols, fh, .. } = w;
    // `w.merged()` and `w.fmt_fields()` read `w.file`, which every Live batch
    // sets. As memos they tell the panels only when the answer changes, so a
    // batch does not make a panel's rows again (signal-placement 03).
    let merged = computed(move || w.merged());
    let fmt = computed(move || w.fmt_fields());
    // No Log Space open: nothing to filter, so no dock (⌘⌥B's choice is kept for later).
    // Settings, a Log Format and a Command page have no right dock: it is not shown there, and shows again on a Log Space.
    let on_page = computed(move || w.page.with(|p| matches!(p, Some(Page::Settings | Page::LogFormat(_) | Page::Command(_) | Page::Compare(_)))));
    when(move || side.get() && !w.tabs.with(|v| v.is_empty()) && !on_page.get(), move || {
        let body = dynamic(move || match panel.get() {
            Panel::Highlights => untracked(|| highlights(w)),
            Panel::Columns => {
                let c = cols.get();
                let row = move |label: String, on: bool, key: String| {
                    let k = key.clone();
                    row_btn()
                        .h(px(size::ROW_H))
                        .gap(px(sp::MD))
                        .pl(px(NAME_X - sp::SM))
                        .pr(px(sp::MD))
                        .mx(px(sp::SM))
                        .rounded(px(radius::MD))
                        .test_id(&format!("col-{key}"))
                        // Switched here, SOURCE no longer follows Settings' Source Column.
                        .on_press(move || cols.update(|c| c.flip(&k)))
                        .child(mono(label).flex_1().text_color(rgb(pal::FG.get())))
                        .child(switch(on))
                };
                let m = merged.get();
                // The columns of the Log Format the Log Space reads with, in its order (ADR-0022).
                let fields = fmt.get();
                let listed = Cols::listed(&fields, m);
                let fixed = |label: &'static str, note: &'static str, id: &'static str| {
                    view()
                        .h(px(size::ROW_H))
                        .flex_row()
                        .items_center()
                        .gap(px(sp::MD))
                        .pl(px(NAME_X - sp::SM))
                        .pr(px(sp::MD))
                        .mx(px(sp::SM))
                        .test_id(id)
                        .child(mono(label).flex_1().text_color(rgb(pal::FG.get())))
                        .child(ui(note).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
                };
                // "Show all" while a column of the format, or SOURCE, is off.
                let show_all = (c.hidden(&fields, m) > 0).then(|| {
                    pressable()
                        .h(px(size::BTN_SM))
                        .px(px(sp::MD))
                        .rounded(px(radius::MD))
                        .items_center()
                        .justify_center()
                        .label("Show every column of the Log Format")
                        .test_id("cols-show-all")
                        .on_press(move || w.show_all_columns())
                        .child(ui("Show all").text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())))
                });
                let mut list = view().child(head(Panel::Columns.label(), "", show_all));
                for (i, x) in listed.into_iter().enumerate() {
                    let r = match &x {
                        ViewCol::Time => fixed("TIMESTAMP", "always shown", "col-time"),
                        ViewCol::Source => row("SOURCE".into(), c.source, "source".into()),
                        x => row(x.name(), c.on(x.key()), x.key().to_string()),
                    };
                    list = list.child(if i == 0 { r.mt(px(sp::XS)) } else { r });
                }
                list.child(fixed("MESSAGE", "always shown", "col-message")).child(untracked(|| detected_columns(w, fmt)))
            }
            Panel::Filter => untracked(|| filter(w, merged)),
        });
        // The footer, in line with the status bar: a button per panel (pressing the
        // one that shows does nothing, so a stray click never closes the dock), then
        // the one that hides the dock.
        let mut footer = view()
            .h(px(size::SMALL_BAR_H))
            .flex_none()
            .flex_row()
            .items_center()
            .gap(px(sp::XXS))
            .px(px(sp::SM))
            .bg(rgb(pal::CHROME.get()))
            .border_t(px(1.0))
            .border_color(rgb(pal::LINE.get()))
            .test_id("right-dock-footer");
        for p in Panel::FOOTER {
            let on = move || panel.get() == p;
            footer = footer.child(
                box_btn(FOOT_BTN_W, size::BTN_SM, radius::MD)
                    .label(p.tip())
                    .test_id(p.button_id())
                    .on_press(move || panel.set(p))
                    .relative()
                    .child(icon(p.icon(), size::ICON).text_color(move || rgb(if on() { pal::ACCENT.get() } else { pal::MUTED.get() })))
                    // A dot while the Filter has conditions on.
                    .child(when(move || p == Panel::Filter && fh.active(w) > 0, move || view().absolute().top(px(sp::TINY)).right(px(sp::XS)).child(dynamic(move || dot(if fh.paused() { pal::GHOST.get() } else { pal::ACCENT.get() }, ON_DOT)))))
                    // A dot while a Highlight Template this Log Space left has changed and the Highlights panel does not show (no mark on the sidebar).
                    .child(when(move || p == Panel::Highlights && panel.get() != Panel::Highlights && crate::hl_ui::has_notice(w), move || view().absolute().top(px(sp::TINY)).right(px(sp::XS)).test_id("hl-changed-dot").child(dot(pal::ACCENT.get(), ON_DOT)))),
            );
        }
        let footer = footer.child(spacer()).child(
            box_btn(FOOT_BTN_W, size::BTN_SM, radius::MD)
                .label(format!("Hide the right dock  {}", crate::palette_ui::key_label("mod+alt+b")))
                .test_id("hide-right-dock")
                .on_press(move || side.set(false))
                .child(icon(ic::RIGHT_DOCK, size::ICON).text_color(rgb(pal::ACCENT.get()))),
        );
        view()
            .w(move || px(crate::bottom::dock_w(w, false)))
            .relative()
            .flex_none()
            .bg(rgb(pal::DOCK.get()))
            .border_l(px(1.0))
            .border_color(rgb(pal::LINE.get()))
            .test_id("right-dock")
            // Scrolls: a column lists all its values, as many as there are.
            .child(scroll().flex_1().min_h(px(0.0)).child(body))
            .child(footer)
            .child(crate::bottom::dock_splitter(w, false))
    })
}

/// Whether `key` is a field of the lines (a Log Format's or Detected), not a fixed column.
pub fn is_detected(key: &str) -> bool {
    !log_core::columns::BUILT_IN.iter().any(|(k, _)| *k == key)
}

/// Columns' "Detected" section: the fields of the lines, each a switch, off
/// at first; the field most lines hold on top, no count shown.
fn detected_columns(w: Ws, fmt: Memo<Vec<String>>) -> impl IntoElement {
    let fh = w.fh;
    // Only the names, in order: `fh.columns` is set on every Live batch and its
    // counts move, but the list changes only when a field comes or the order does.
    let names = computed(move || {
        // Not a column of the Log Format: those are listed above. Ordered by how many lines have it.
        let fields = fmt.get();
        let mut keys: Vec<(String, usize)> = fh.columns.with(|v| v.iter().filter(|c| is_detected(&c.key) && !fields.contains(&c.key)).map(|c| (c.key.clone(), c.lines)).collect());
        keys.sort_by(|a, b| b.1.cmp(&a.1));
        keys.into_iter().map(|(k, _)| k).collect::<Vec<String>>()
    });
    dynamic(move || {
        let keys = names.get();
        let mut v = view();
        if keys.is_empty() {
            return v;
        }
        v = v.child(ui("Detected").pl(px(NAME_X - sp::SM)).pt(px(sp::MD)).pb(px(sp::XXS)).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())).test_id("cols-detected"));
        for key in keys {
            let k2 = key.clone();
            let on = move || w.det_cols.with(|v| v.contains(&k2));
            let k3 = key.clone();
            v = v.child(
                row_btn()
                    .h(px(size::ROW_H))
                    .gap(px(sp::MD))
                    .pl(px(NAME_X - sp::SM))
                    .pr(px(sp::MD))
                    .mx(px(sp::SM))
                    .rounded(px(radius::MD))
                    .test_id(&format!("col-det-{key}"))
                    .on_press(move || {
                        let mut v = w.det_cols.get_untracked();
                        match v.iter().position(|x| *x == k3) {
                            Some(i) => {
                                v.remove(i);
                            }
                            None => v.push(k3.clone()),
                        }
                        w.det_cols.set(v);
                    })
                    .child(mono(key.clone()).flex_1().text_color(rgb(pal::FG.get())))
                    .child(dynamic(move || switch(on()))),
            );
        }
        v
    })
}

/// A panel's head line: its name, a summary, and an action on the right.
fn head(name: &'static str, sum: impl IntoReactive<SharedString>, action: Option<View>) -> View {
    let mut h = view()
        .h(px(size::TAB_BAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::MD))
        .pl(px(sp::XL))
        .pr(px(sp::MD))
        .border_b(px(1.0))
        .border_color(rgb(pal::CELL_LINE.get()))
        .test_id("panel-head")
        .child(ui(name).text_size(px(font::MONO)).font_weight(weight::semibold()).text_color(rgb(pal::FG.get())))
        .child(ui(sum).flex_1().truncate().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())).test_id("panel-sum"));
    if let Some(a) = action {
        h = h.child(a);
    }
    h
}

/// A small text button in the accent color.
fn link(label: impl IntoReactive<SharedString>, id: String, press: impl Fn() + 'static) -> View {
    row_btn()
        .h(px(size::BTN_SM))
        .gap(px(sp::XS))
        .px(px(sp::SM))
        .rounded(px(radius::MD))
        .test_id(&id)
        .on_press(press)
        .child(ui(label).text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())))
}

/// The checkbox of a Filter Value or Custom Value: empty (off), ticked in
/// accent (shows its rows), or crossed in grey (hides them). A press steps
/// through the three.
fn value_checkbox(state: ValueState) -> View {
    match state {
        ValueState::Off => checkbox(false, CHECK_BOX, pal::ACCENT.get(), ic::CHECK),
        ValueState::Show => checkbox(true, CHECK_BOX, pal::ACCENT.get(), ic::CHECK),
        ValueState::Hide => checkbox(true, CHECK_BOX, pal::MUTED.get(), ic::CLOSE),
    }
}

/// A value's text: muted while it hides its rows.
fn value_color(state: ValueState) -> u32 {
    if state == ValueState::Hide { pal::MUTED.get() } else { pal::FG.get() }
}

/// The Filter panel: the Time Range, a row per column, "+ Filter by column".
/// No counts: how many lines pass is read in the Focus Tab's Find bar.
fn filter(w: Ws, merged: Memo<bool>) -> View {
    let Ws { fh, time_from, time_to, .. } = w;
    // SOURCE means something only while several files show merged.
    let keys = computed(move || fh.shown.get().into_iter().filter(|k| k != "source" || merged.get()).collect::<Vec<String>>());
    let time_field = |placeholder: &'static str, sig: Signal<String>, id: &'static str| {
        input()
            .flex_1()
            .h(px(size::BTN_SM))
            .px(px(sp::SM))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(move || {
                let t = sig.get();
                rgb(if !time_ok(&t) { pal::ERROR.get() } else if t.trim().is_empty() { pal::LINE.get() } else { pal::ACCENT_RING.get() })
            })
            .bg(rgb(pal::BG.get()))
            .font_family(crate::kit::mono_family())
            .text_size(px(font::SM))
            .placeholder(placeholder)
            .value(sig)
            .on_change(move |s: &str| sig.set(s.to_string()))
            .test_id(&id)
    };
    // "paused" while the Filter is paused and has a condition, nothing otherwise:
    // the panel shows actions, not hints.
    let summary = move || {
        SharedString::from(if fh.active(w) > 0 && fh.paused() {
            "paused"
        } else {
            ""
        })
    };
    // "Clear all", while the Filter has a condition or a Time Range: every condition goes, with an Undo.
    let clear_all = dynamic(move || {
        if fh.active(w) == 0 {
            return view();
        }
        link("Clear all", "filter-clear-all".to_string(), move || fh.clear_all(w))
    });
    // Pause / Resume, while the Filter has a condition: every line goes to the Bottom View, the conditions are kept.
    let pause = dynamic(move || {
        if fh.active(w) == 0 {
            return view();
        }
        let paused = fh.paused();
        box_btn(size::BTN_SM, size::BTN_SM, radius::MD)
            .ml(px(sp::XS))
            .bg(if paused { rgb(pal::ACCENT_SOFT.get()) } else { no_ground() })
            .label(if paused { "Resume Filter" } else { "Pause Filter — every line goes to the Bottom View, conditions are kept" })
            .test_id("filter-pause")
            .on_press(move || fh.set_paused(!fh.paused()))
            .child(icon(if paused { "M5 3.5l7 4.5-7 4.5z" } else { "M5.5 3.5v9 M10.5 3.5v9" }, size::ICON_SM).text_color(rgb(if paused { pal::ACCENT.get() } else { pal::MUTED.get() })))
    });
    view()
        .child(head(Panel::Filter.label(), summary, Some(view().flex_row().items_center().child(clear_all).child(pause))))
        .child(
            view()
                .mt(px(sp::XS))
                .h(px(TIME_ROW_H))
                .label("Any time form a log line has, such as 10:30, 2026-12-08 10:30:00 or -15m")
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                .pl(px(NAME_X))
                .pr(px(sp::XL - sp::XS))
                .child(ui("Time").w(px(TIME_LABEL_W)).text_size(px(font::MONO)).text_color(rgb(pal::FG.get())))
                .child(time_field("from", time_from, "time-from"))
                .child(ui("–").text_color(rgb(pal::GHOST.get())))
                .child(time_field("to", time_to, "time-to"))
                // × while From or To has something: empties both, with an Undo.
                // Empty, its room stays, so the fields keep their width while typing.
                .child(dynamic(move || {
                    if time_from.get().trim().is_empty() && time_to.get().trim().is_empty() {
                        return view().w(px(size::BADGE_H)).h(px(size::BADGE_H)).flex_none();
                    }
                    box_btn(size::BADGE_H, size::BADGE_H, radius::MD)
                        .flex_none()
                        .label("Clear the Time Range")
                        .test_id("time-clear")
                        .on_press(move || fh.clear_time(w))
                        .child(icon(ic::CLOSE, size::ICON_XS).text_color(rgb(pal::MUTED.get())))
                })),
        )
        // An island per column, kept by its key: a Live batch changes neither
        // `shown` nor `merged`, so the islands stay, with their "Find or add value" field.
        .child(view().child(each(keys, |k: &String| k.clone(), move |k, _| untracked(|| column_row(w, k.get_untracked())))))
        .child(
            view()
                .mt(px(sp::XS))
                .h(px(size::ROW_H))
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                .pl(px(ADD_X))
                .cursor_pointer()
                .test_id("filter-by-column")
                .on_press(move || fh.adding.set(!fh.adding.get_untracked()))
                .child(icon(ic::PLUS, size::ICON_XS).text_color(rgb(pal::ACCENT.get())))
                .child(ui("Filter by column").text_size(px(font::MONO)).text_color(rgb(pal::ACCENT.get()))),
        )
        .child(when(move || fh.adding.get(), move || {
            dynamic(move || {
                let shown = fh.shown.get();
                let mut menu = view().mx(px(sp::LG)).mb(px(sp::MD)).py(px(sp::XS)).rounded(px(radius::MD)).border_1().border_color(rgb(pal::LINE.get())).bg(rgb(pal::BG.get())).test_id("filter-pick");
                let cols: Vec<_> = fh.columns.get().into_iter().filter(|c| !shown.contains(&c.key)).collect();
                if cols.is_empty() {
                    return view();
                }
                for c in cols {
                    let key = c.key.clone();
                    // The column's name only; dimmed on one that cannot be filtered (why: in its tooltip).
                    let mut item = view()
                        .h(px(size::BTN))
                        .flex_row()
                        .items_center()
                        .gap(px(sp::MD))
                        .px(px(sp::LG))
                        .test_id(&format!("fpick-{key}"))
                        .child(mono(c.name.clone()).flex_1().text_color(rgb(if c.overflow { pal::GHOST.get() } else { pal::FG.get() })));
                    if c.overflow {
                        const WHY: &str = "Too many values to filter (at most 1000). Search for it instead.";
                        // Not added: says why, in the tooltip and when picked.
                        item = item.label(WHY).on_press(move || w.say(WHY.to_string()));
                    } else {
                        item = item.cursor_pointer().hover_bg().on_press(move || {
                            let mut v = fh.shown.get_untracked();
                            v.push(key.clone());
                            fh.shown.set(v);
                            let mut o = fh.open.get_untracked();
                            o.push(key.clone());
                            fh.open.set(o);
                            fh.adding.set(false);
                        });
                    }
                    menu = menu.child(item);
                }
                menu
            })
        }))
}

/// One column of the Filter as a bounded-height island: its header (name and ×
/// to remove it); expanded, a pinned "Find or add value" field over a
/// scrollable value list (`COLUMN_VALUES_MAX_H`) with "+ Add" and Custom Values
/// at the top, followed by every detected value most frequent first (no counts).
fn column_row(w: Ws, key: String) -> View {
    let fh = w.fh;
    let k1 = key.clone();
    let k2 = key.clone();
    let k_name = key.clone();
    let island_id = format!("fisland-{key}");
    // Only the column's display name: `fh.columns` updates row counts on every
    // Live batch, which must not remake the island header.
    let name = computed(move || fh.columns.with(|c| c.iter().find(|c| c.key == k_name).map_or_else(|| k_name.to_uppercase(), |i| i.name.clone())));
    let is_open = move || fh.open.with(|o| o.contains(&k1));
    let header = dynamic(move || {
        let key = k2.clone();
        let open = fh.open.with(|o| o.contains(&key));
        let k = key.clone();
        let k_rm = key.clone();
        let toggle = view()
            .flex_1()
            .min_w(px(0.0))
            .h(px(size::ROW_H))
            .flex_row()
            .items_center()
            .gap(px(sp::SM))
            .pl(px(sp::MD))
            .cursor_pointer()
            .test_id(&format!("fcol-{key}"))
            .on_press(move || {
                let mut o = fh.open.get_untracked();
                if let Some(i) = o.iter().position(|x| *x == k) {
                    o.remove(i);
                } else {
                    o.push(k.clone());
                }
                fh.open.set(o);
            })
            .child(icon(if open { ic::CHEV_DOWN } else { ic::CHEV_RIGHT }, size::ICON_XS).text_color(rgb(pal::MUTED.get())))
            .child(mono(name.get()).flex_1().min_w(px(0.0)).truncate().text_color(rgb(pal::FG.get())));
        let mut row = view()
            .h(px(size::ROW_H))
            .flex_row()
            .items_center()
            .gap(px(sp::XS))
            .pr(px(sp::XS))
            .hover_bg()
            // Its column is not in the Log Format any more: kept, matching nothing.
            .opacity({
                let key = key.clone();
                move || if w.column_gone(&key) { alpha::DIM } else { 1.0_f32 }
            })
            .child(toggle);
        if open {
            row = row.border_b(px(1.0)).border_color(rgb(pal::CELL_LINE.get()));
        }
        row.child(
            inner_box_btn(size::BTN_XS, size::BTN_XS, radius::MD)
                .flex_none()
                .label("Remove the column from the Filter")
                .test_id(&format!("fremove-{key}"))
                .on_press(move || {
                    let k = k_rm.clone();
                    fh.edit(|f| f.clear_column(&k));
                    fh.shown.set(fh.shown.get_untracked().into_iter().filter(|x| *x != k).collect());
                    fh.open.set(fh.open.get_untracked().into_iter().filter(|x| *x != k).collect());
                })
                .child(icon(ic::CLOSE, size::ICON_XS).text_color(rgb(pal::MUTED.get()))),
        )
    });
    let k3 = key.clone();
    view()
        .mx(px(sp::LG))
        .mt(px(sp::SM))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .overflow_hidden()
        .test_id(&island_id)
        .child(header)
        .child(when(is_open, move || untracked(|| expanded(w, k3.clone()))))
}

fn expanded(w: Ws, key: String) -> View {
    let fh = w.fh;
    let q = signal(fh.find_of(&key));
    let k_find = key.clone();
    let k_add = key.clone();
    let k_list = key.clone();
    let k_vals = key.clone();
    // Only (display, folded), in frequency order: `fh.columns` updates its counts
    // on every Live batch, which must not remake every value row while the values
    // and their order stay the same.
    let values = computed(move || {
        fh.columns.with(|c| {
            c.iter()
                .find(|c| c.key == k_vals)
                .map(|i| i.values.iter().map(|(d, f, _)| (d.clone(), f.clone())).collect::<Vec<_>>())
                .unwrap_or_default()
        })
    });
    let add = move || {
        let t = q.get_untracked();
        if !t.trim().is_empty() {
            fh.edit(|f| {
                f.add_custom(&k_add, &t);
            });
            q.set(String::new());
            fh.set_find(&k_add, String::new());
        }
    };
    let add2 = add.clone();
    let focused = signal(false);
    view()
        .child(
            view()
                .px(px(sp::SM))
                .pt(px(sp::SM))
                .pb(px(sp::XS))
                .child(
                    input()
                        .h(px(size::BTN_SM))
                        .px(px(sp::SM))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(move || rgb(if focused.get() { pal::ACCENT_RING.get() } else { pal::LINE.get() }))
                        .on_focus(move || focused.set(true))
                        .on_blur(move || focused.set(false))
                        .bg(rgb(pal::BG.get()))
                        .font_family(crate::kit::mono_family())
                        .text_size(px(font::SM))
                        .placeholder("Find or add value…")
                        .label("Find or add a value")
                        .value(q)
                        .on_change(move |s: &str| {
                            q.set(s.to_string());
                            fh.set_find(&k_find, s.to_string());
                        })
                        .on_submit(move |_: &str| add())
                        .test_id(&format!("ffind-{key}")),
                ),
        )
        .child(
            scroll()
                .max_h(px(COLUMN_VALUES_MAX_H))
                .test_id(&format!("flist-{key}"))
                .child(dynamic(move || {
                    let key = k_list.clone();
                    let ql = q.get().trim().to_lowercase();
                    let values = values.get();
                    let (col, custom) = fh.filter.with(|f| f.column(&key).map_or((None, vec![]), |c| (Some(c.clone()), c.customs())));
                    let mut list = view().px(px(sp::SM)).pb(px(sp::XS));
                    let exact = values.iter().any(|v| v.0.to_lowercase() == ql) || custom.iter().any(|(t, _)| t.to_lowercase() == ql);
                    if !ql.is_empty() && !exact {
                        let add = add2.clone();
                        let typed = q.get_untracked().trim().to_string();
                        list = list.child(link(format!("+ Add “{typed}”"), format!("fadd-{key}"), move || add()));
                    }
                    for (t, state) in custom.into_iter().filter(|(t, _)| ql.is_empty() || t.to_lowercase().contains(&ql)) {
                        let k = key.clone();
                        let t2 = t.clone();
                        list = list.child(
                            row_btn()
                                .h(px(size::BTN_SM))
                                .gap(px(sp::SM))
                                .px(px(sp::XS))
                                .rounded(px(radius::MD))
                                .test_id(&format!("fcustom-{key}-{t}"))
                                .on_press(move || fh.edit(|f| f.cycle_custom(&k, &t2)))
                                .child(value_checkbox(state))
                                .child(mono(format!("“{t}”")).flex_1().truncate().text_color(rgb(value_color(state)))),
                        );
                    }
                    for (display, folded) in values.into_iter().filter(|v| ql.is_empty() || v.0.to_lowercase().contains(&ql)) {
                        let state = col.as_ref().map_or(ValueState::Off, |c| c.value_state(&folded));
                        let k = key.clone();
                        let d = display.clone();
                        list = list.child(
                            row_btn()
                                .h(px(size::BTN_SM))
                                .gap(px(sp::SM))
                                .px(px(sp::XS))
                                .rounded(px(radius::MD))
                                .test_id(&format!("fval-{key}-{folded}"))
                                .on_press(move || fh.edit(|f| f.cycle_value(&k, &d)))
                                .child(value_checkbox(state))
                                .child(mono(display).flex_1().truncate().text_color(rgb(value_color(state)))),
                        );
                    }
                    list
                })),
        )
}

/// The Highlights panel: New rule, then the rules with their switch and remove button.
fn highlights(w: Ws) -> View {
    let fh = w.fh;
    let sum = move || {
        let off = w.marks.hl_off.get();
        let texts = w.marks.kept.with(|k| k.highlights.iter().filter(|h| !off.contains(&h.key())).count());
        SharedString::from(format!("{} on", fh.rules.with(|r| r.iter().filter(|r| r.on).count()) + texts))
    };
    let new_btn = row_btn()
        .h(px(size::BTN_SM))
        .gap(px(sp::XS))
        .px(px(sp::SM))
        .rounded(px(radius::MD))
        .label("New Highlight Rule")
        .test_id("hl-new")
        .on_press(move || {
            fh.new_open.set(!fh.new_open.get_untracked());
            fh.new_err.set(String::new());
        })
        .child(icon(ic::PLUS, size::ICON_XS).text_color(rgb(pal::ACCENT.get())))
        .child(ui("New rule").text_size(px(font::SM)).text_color(rgb(pal::ACCENT.get())));
    // The picker of the Highlight Template this Log Space follows sits in the title, before New rule.
    let actions = view().flex_row().items_center().gap(px(sp::XS)).child(crate::hl_ui::picker_button(w)).child(new_btn);
    view()
        .on_context_menu(move |_: &ContextMenuEvent| crate::hl_ui::section_menu(w))
        .child(head(Panel::Highlights.label(), sum, Some(actions)))
        .child(untracked(|| crate::hl_ui::extras(w)))
        .child(when(move || fh.new_open.get(), move || untracked(|| new_rule(w))))
        .child(dynamic(move || {
            let rules = fh.rules.get();
            if rules.is_empty() {
                return view().pt(px(sp::LG)).px(px(HINT_X)).child(text("A Highlight Rule paints every row that matches it.").font_family(SANS).text_size(px(font::SM)).text_color(rgb(pal::HINT.get())));
            }
            // Built again when a rule starts or ends being edited or recolored,
            // not while its field is typed in.
            let (editing, recolor) = (fh.editing.get(), fh.recolor.get());
            let mut list = view().pt(px(sp::XS)).test_id("hl-rules");
            for r in rules {
                let id = r.id;
                list = list.child(rule_row(w, r, editing == Some(id)));
                if recolor == Some(id) {
                    list = list.child(recolor_row(w, id));
                }
            }
            list
        }))
        // Esc closes the field of a rule being edited, or its swatches.
        .child(when(move || fh.editing.get().is_some() || fh.recolor.get().is_some(), move || {
            let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
            on_key_with("escape", always, move |_| {
                fh.cancel_edit();
                fh.recolor.set(None);
            });
            view()
        }))
        // The Text Highlights (H): the text painted everywhere, each with its switch.
        .child(dynamic(move || {
            let hs = w.marks.kept.with(|k| k.highlights.clone());
            let mut list = view();
            if hs.is_empty() {
                return list;
            }
            list = list.child(ui("Text Highlights  H").pl(px(sp::XL2)).pt(px(sp::LG)).pb(px(sp::XXS)).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())).test_id("hl-texts"));
            let off = w.marks.hl_off.get();
            for h in hs {
                let key = h.key();
                let on = !off.contains(&key);
                let (k1, k2) = (key.clone(), key.clone());
                list = list.child(
                    view()
                        .h(px(size::ROW_H))
                        .flex_row()
                        .items_center()
                        .gap(px(sp::MD))
                        .pl(px(sp::XL2))
                        .pr(px(sp::SM))
                        .mx(px(sp::SM))
                        .rounded(px(radius::MD))
                        .hover_bg()
                        .opacity(if on { 1.0 } else { alpha::INACTIVE })
                        .label("Text Highlight — paints the text everywhere")
                        .child(view().w(px(size::ICON_SM)).h(px(size::ICON_SM)).rounded(px(radius::SM)).flex_none().bg(rgb(crate::marks::paint_rgb(&h.color))))
                        .child(mono(h.text.clone()).flex_1().truncate().text_color(rgb(pal::FG.get())))
                        .child(view().cursor_pointer().test_id(&format!("hl-text-{key}")).on_press(move || w.flip_text_highlight(&k1)).child(switch(on)))
                        .child(
                            inner_box_btn(size::BTN_XS, size::BTN_XS, radius::MD)
                                .label("Remove the highlight everywhere")
                                .test_id(&format!("hl-text-remove-{key}"))
                                .on_press(move || w.remove_text_highlight(&k2))
                                .child(icon(ic::CLOSE, size::ICON_XS).text_color(rgb(pal::MUTED.get()))),
                        ),
                );
            }
            list
        }))
}

fn new_rule(w: Ws) -> View {
    let fh = w.fh;
    let add = move || fh.add_rule(w);
    let mut swatches = view().flex_row().items_center().gap(px(sp::SM));
    for (i, c) in rule_colors().iter().copied().enumerate() {
        swatches = swatches.child(
            view()
                .w(px(SWATCH))
                .h(px(SWATCH))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .bg(rgb(c))
                .border_2()
                .border_color(move || if fh.new_color.get() == c { rgb(pal::FG2.get()) } else { rgb(pal::BG.get()) })
                .test_id(&format!("hl-color-{i}"))
                .on_press(move || fh.new_color.set(c)),
        );
    }
    view()
        .mx(px(sp::LG))
        .my(px(sp::MD))
        .p(px(sp::MD))
        .gap(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .child(
            input()
                .h(px(size::BTN))
                .px(px(sp::SM))
                .rounded(px(radius::MD))
                .border_1()
                .border_color(move || rgb(if fh.new_err.get().is_empty() { pal::LINE.get() } else { pal::ERROR.get() }))
                .font_family(crate::kit::mono_family())
                .text_size(px(font::SM))
                .placeholder("LEVEL = ERROR, or timeout && payment")
                .label("A column value (LEVEL = ERROR) or words to find in the line")
                .value(fh.new_text)
                .on_change(move |s: &str| {
                    fh.new_text.set(s.to_string());
                    fh.new_err.set(String::new());
                })
                .on_submit(move |_: &str| add())
                .test_id("hl-new-input"),
        )
        .child(swatches.child(spacer()).child(link("Add", "hl-add".to_string(), add)))
        .child(why_line(fh.new_err, "hl-error"))
}

/// How tall a rule's row is, and the max width of its drag preview.
const RULE_ROW: f32 = size::ROW_H;
const RULE_PREVIEW_MAX_W: f32 = 220.0;

fn rule_preview(color: u32, condition: String) -> View {
    view()
        .h(px(RULE_ROW))
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .px(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::ACCENT.get()))
        .bg(rgb(pal::BG.get()))
        .test_id("hl-drag-preview")
        .child(view().w(px(size::ICON_SM)).h(px(size::ICON_SM)).rounded(px(radius::SM)).flex_none().bg(rgb(color)))
        .child(mono(condition).max_w(px(RULE_PREVIEW_MAX_W)).truncate().text_color(rgb(pal::FG.get())))
}

/// A Highlight Rule in the list: its grip (while the pointer is on the row),
/// its color (pressed: the swatches to pick another), its condition (a
/// double click edits it in place), its switch and its ×. No count of the
/// rows it paints. One on a column the Log Space shown has not is dimmed.
fn rule_row(w: Ws, r: Rule, editing: bool) -> View {
    let fh = w.fh;
    let id = r.id;
    // Read in the row's own bindings (opacity, tooltip), not here: `column_gone`
    // reads `w.file`, which every Live batch sets, and the list is built tracked.
    // (column, its name as typed) of a rule on a column.
    let on_column = match &r.kind {
        RuleKind::Column(h) => Some((h.condition.column.clone(), r.text.split(" = ").next().unwrap_or(&h.condition.column).to_string())),
        _ => None,
    };
    let gone_name = {
        let on_column = on_column.clone();
        move || on_column.as_ref().filter(|(c, _)| w.column_gone(c)).map(|(_, name)| name.clone())
    };
    let is_gone = move || on_column.as_ref().is_some_and(|(c, _)| w.column_gone(c));
    let on = r.on;
    let pinned = r.pinned;
    let grip = view()
        .w(px(size::ICON_XS))
        .h(px(size::BTN_XS))
        .flex_none()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .label("Drag to reorder: the rule on top wins")
        .test_id(&format!("hl-grip-{id}"))
        .drag_value(DragValue::new(RuleDrag(id)))
        .drag_preview(rule_preview(r.color, r.text.clone()))
        .child(icon(ic::GRIP, size::ICON_XS).text_color(move || rgba(if fh.hover.get() == Some(id) { (pal::FAINT.get() << 8) | 0xFF } else { 0 })));
    let swatch = view()
        .w(px(size::ICON_SM))
        .h(px(size::ICON_SM))
        .rounded(px(radius::SM))
        .flex_none()
        .cursor_pointer()
        .bg(rgb(r.color))
        .label("Change the color")
        .test_id(&format!("hl-swatch-{id}"))
        .on_press(move || {
            fh.cancel_edit();
            fh.recolor.set(if fh.recolor.get_untracked() == Some(id) { None } else { Some(id) });
        });
    let condition = if editing {
        view()
            .flex_1()
            .min_w(px(0.0))
            .child(
                input()
                    .h(px(size::BTN_SM))
                    .px(px(sp::SM))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(move || rgb(if fh.edit_err.get().is_empty() { pal::ACCENT_RING.get() } else { pal::ERROR.get() }))
                    .bg(rgb(pal::BG.get()))
                    .font_family(crate::kit::mono_family())
                    .text_size(px(font::SM))
                    .label("The rule's condition: Enter keeps it, Esc leaves it as it was")
                    .value(fh.edit_text)
                    .auto_focus(true)
                    .select_text_on_focus(true)
                    .on_change(move |s: &str| {
                        fh.edit_text.set(s.to_string());
                        fh.edit_err.set(String::new());
                    })
                    // Enter keeps the focus: a condition it cannot take leaves the field open.
                    .submit_behavior(nsh_core::SubmitBehavior::Submit)
                    .on_submit(move |_: &str| fh.commit_edit(w))
                    .on_key_press(move |k: &str| {
                        if k == "Escape" {
                            fh.cancel_edit();
                        }
                    })
                    // A press elsewhere: as Esc.
                    .on_blur(move || {
                        if fh.editing.get_untracked() == Some(id) {
                            fh.cancel_edit();
                        }
                    })
                    .test_id("hl-edit-input"),
            )
    } else {
        view()
            .flex_1()
            .min_w(px(0.0))
            .h(px(size::BTN_XS))
            .justify_center()
            .label("Double-click to edit")
            .test_id(&format!("hl-text-{id}"))
            .drag_value(DragValue::new(RuleDrag(id)))
            .drag_preview(rule_preview(r.color, r.text.clone()))
            .on_press(move |e: &PressEvent| {
                if e.clicks >= 2 {
                    fh.start_edit(id);
                }
            })
            .child(mono(r.text.clone()).truncate().text_color(rgb(pal::FG.get())))
    };
    let row = view()
        .relative()
        .h(px(RULE_ROW))
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .pl(px(sp::XS))
        .pr(px(sp::SM))
        .mx(px(sp::SM))
        .rounded(px(radius::MD))
        .hover_bg()
        // Off, or on a column the Log Space shown has not (it paints nothing there): dimmed.
        .opacity(move || if is_gone() { alpha::DIM } else if !on { alpha::INACTIVE } else { 1.0_f32 })
        .label(move || match gone_name() {
            Some(c) => SharedString::from(format!("This Log Space has no column {c}")),
            None => SharedString::from("Highlight Rule — tints the rows"),
        })
        .test_id(&format!("hl-row-{id}"))
        .can_drop(move |val: &DragValue| val.downcast_ref::<RuleDrag>().is_some_and(|d| d.0 != id))
        .on_drag_over(move |ev: &DragEvent| {
            let Some(&RuleDrag(from_id)) = ev.value.downcast_ref::<RuleDrag>() else { return };
            let below = fh.rules.with_untracked(|v| {
                let from = v.iter().position(|x| x.id == from_id)?;
                let to = v.iter().position(|x| x.id == id)?;
                (from != to).then_some(from < to)
            });
            if let Some(below) = below
                && fh.drop_over.get_untracked() != Some((id, below))
            {
                fh.drop_over.set(Some((id, below)));
            }
        })
        .on_drag_leave(move |_: &DragEvent| {
            if fh.drop_over.get_untracked().is_some_and(|(t, _)| t == id) {
                fh.drop_over.set(None);
            }
        })
        .on_drop(move |ev: &DragEvent| {
            fh.drop_over.set(None);
            let Some(&RuleDrag(from_id)) = ev.value.downcast_ref::<RuleDrag>() else { return };
            if let Some(to) = fh.rules.with_untracked(|v| v.iter().position(|x| x.id == id)) {
                fh.move_rule(w, from_id, to);
            }
        })
        .on_context_menu(move |_: &ContextMenuEvent| crate::hl_ui::rule_menu(w, id))
        .on_mouse_enter(move |_: &MouseEvent| fh.hover.set(Some(id)))
        .on_mouse_leave(move |_: &MouseEvent| {
            if fh.hover.get_untracked() == Some(id) {
                fh.hover.set(None);
            }
        })
        .child(grip)
        .child(swatch)
        .child(condition)
        .child(view().cursor_pointer().test_id(&format!("hl-rule-{id}")).on_press(move || fh.flip_rule(w, id)).child(switch(r.on)))
        .child(
            inner_box_btn(size::BTN_XS, size::BTN_XS, radius::MD)
                .label(if pinned { "Unpin from the ruler" } else { "Pin to the ruler: its rows show on the overview ruler" })
                .test_id(&format!("hl-pin-{id}"))
                .on_press(move || fh.pin_rule(w, id))
                .child(icon(ic::PIN, size::ICON_XS).text_color(rgb(if pinned { pal::ACCENT.get() } else { pal::FAINT.get() }))),
        )
        .child(
            inner_box_btn(size::BTN_XS, size::BTN_XS, radius::MD)
                .label("Remove the rule")
                .test_id(&format!("hl-remove-{id}"))
                .on_press(move || fh.remove_rule(w, id))
                .child(icon(ic::CLOSE, size::ICON_XS).text_color(rgb(pal::MUTED.get()))),
        )
        .child(when(
            move || fh.drop_over.get().is_some_and(|(t, _)| t == id),
            move || {
                let below = fh.drop_over.get().is_some_and(|(_, b)| b);
                let line = view()
                    .absolute()
                    .left(px(sp::XS))
                    .right(px(sp::XS))
                    .h(px(sp::XXS))
                    .bg(rgb(pal::ACCENT.get()))
                    .test_id(&format!("hl-drop-{id}"));
                if below { line.bottom(px(0.0)) } else { line.top(px(0.0)) }
            },
        ));
    if !editing {
        return row;
    }
    // Why Enter could not take what is typed, under the field.
    view().child(row).child(why_line(fh.edit_err, "hl-edit-error").pl(px(EDIT_ERR_X)).pr(px(sp::XL)).pb(px(sp::XS)))
}

/// Why a Highlight Rule could not be taken, under its field. Its line is kept
/// while the field is open (a no-break space while there is nothing to say), so the
/// rules below do not move as the message comes and goes (ticket 18).
fn why_line(err: Signal<String>, id: &'static str) -> View {
    view().child(dynamic(move || {
        let e = err.get();
        if e.is_empty() {
            // A no-break space: a line of text, but not a blank "text" to tests.
            return ui("\u{a0}").text_size(px(font::CAP));
        }
        ui(e).text_size(px(font::CAP)).text_color(rgb(pal::ERROR.get())).test_id(id)
    }))
}

/// The swatches under a rule whose color was pressed: its color outlined;
/// one pressed paints the rule with it.
fn recolor_row(w: Ws, id: u64) -> View {
    let fh = w.fh;
    let now = fh.rules.with_untracked(|v| v.iter().find(|r| r.id == id).map(|r| r.color));
    let mut swatches = view().flex_row().items_center().gap(px(sp::SM)).pl(px(RECOLOR_X)).pt(px(sp::XXS)).pb(px(sp::SM)).test_id(&format!("hl-recolor-{id}"));
    for (i, c) in rule_colors().iter().copied().enumerate() {
        swatches = swatches.child(
            view()
                .w(px(SWATCH))
                .h(px(SWATCH))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .bg(rgb(c))
                .border_2()
                .border_color(rgb(if now == Some(c) { pal::FG2.get() } else { pal::BG.get() }))
                .test_id(&format!("hl-recolor-{id}-{i}"))
                .on_press(move || fh.set_rule_color(w, id, c)),
        );
    }
    swatches
}

/// In the status bar while the Filter has conditions on and its panel does not
/// show (the dock hidden, or another panel up): "Filter" or "Filter paused",
/// no number (its tooltip says the conditions); pressing it shows the Filter panel.
pub fn filter_chip(w: Ws) -> AnyElement {
    let Ws { fh, side, panel, .. } = w;
    dynamic(move || {
        if fh.active(w) == 0 || (side.get() && panel.get() == Panel::Filter) {
            return view();
        }
        let desc = fh.describe(w);
        let paused = fh.paused();
        let c = if paused { pal::FAINT.get() } else { pal::ACCENT.get() };
        row_btn()
            .gap(px(sp::SM))
            .ml(px(sp::LG))
            .px(px(sp::MD))
            .py(px(sp::XXS))
            .rounded(px(radius::MD))
            .label(if paused { format!("Filter is paused — open the Filter panel  {}", crate::palette_ui::key_label("mod+alt+1")) } else { format!("Filter: {desc} — open the Filter panel  {}", crate::palette_ui::key_label("mod+alt+1")) })
            .test_id("filter-chip")
            .on_press(move || {
                side.set(true);
                panel.set(Panel::Filter);
            })
            .child(icon(ic::FILTER, size::ICON_SM).text_color(rgb(c)))
            .child(ui(if paused { "Filter paused" } else { "Filter" }).text_size(px(font::MONO)).text_color(rgb(c)))
    })
}
