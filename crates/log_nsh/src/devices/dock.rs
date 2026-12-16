//! The Devices panel of the left dock: one flat list sorted by name (no
//! groups, nothing nested), a filter on top (name, address, kind or tag:
//! `lab adb`), and the ▾ menu: Quick Connect, Import from ~/.ssh/config,
//! Add Device.
//!
//! A row says only what a Device is: its kind's icon with the connection's
//! dot, its name, its short address. A click opens its tab on Device
//! Settings; a double click opens it connecting. Closing the tab disconnects.
//! A right click opens its menu: Duplicate, Copy address, Delete Device…
//! (which asks on the row itself). Above them all is the built-in This
//! Computer row ([`this_row`]): not a Device, no dot, no tab.

use super::{Conn, open, open_settings};
use crate::device::{Device, Kind};
use crate::kit::*;
use crate::state::*;
use nsh_core::element::{ElementRef, input, overlay};
use nsh_core::overlay::{Align, Placement};
use nsh_core::keymap::When;
use nsh_core::prelude::*;

/// Icons of the connection kinds (16×16, stroked); SSH is the dock's own.
pub(crate) mod kic {
    pub const ADB: &str = "M4.5 1.5h7v13h-7z M7 12.5h2";
    pub const SERIAL: &str = "M3 5h10v6H3z M5 5V3 M8 5V3 M11 5V3 M5 11v2 M8 11v2 M11 11v2";
    pub const TELNET: &str = "M2 3h12v10H2z M4.5 6l2 2-2 2 M8 10.5h3.5";
    /// A window with a title bar and its three dots.
    pub const BROWSER: &str = "M2 3h12v10H2z M2 6h12 M4 4.5h.01 M6 4.5h.01";
}

pub fn kind_icon(k: Kind) -> &'static str {
    match k {
        Kind::Ssh => ic::DEVICES,
        Kind::Adb => kic::ADB,
        Kind::Serial => kic::SERIAL,
        Kind::Telnet => kic::TELNET,
        Kind::Browser => kic::BROWSER,
    }
}

pub fn dot_color(c: Conn) -> u32 {
    match c {
        Conn::On => pal::OK_DOT.get(),
        Conn::Lost => pal::WARN_DOT.get(),
        Conn::Connecting => pal::ACCENT_RING.get(),
        Conn::Off => pal::CONTROL_EDGE.get(),
    }
}

/// The width of the ▾ menu and of Quick Connect's card: room for the
/// longest item ("Import from ~/.ssh/config…") and its hint. One of a kind.
const MENU_CARD_W: f32 = 234.0;
/// A ▾ menu item: two lines (the item and its hint). One of a kind.
const MENU_ITEM_H: f32 = 40.0;

/// The panel under the dock's head (its ▾ menu and Quick Connect float: [`add_menu`]).
pub fn panel(w: Ws) -> View {
    let Ws { dev, .. } = w;
    let field = |id: &'static str, placeholder: &'static str, sig: Signal<String>| {
        input()
            .flex_1()
            .h(px(size::ROW_H))
            .px(px(sp::MD))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(rgb(pal::LINE.get()))
            .bg(rgb(pal::BG.get()))
            .font_family(SANS)
            .text_size(px(font::MONO))
            .placeholder(placeholder)
            .value(sig)
            .on_change(move |s: &str| sig.set(s.to_string()))
            .test_id(id)
    };
    let q = dev.q;
    let filter = view().flex_none().flex_row().items_center().gap(px(sp::SM)).px(px(sp::MD)).pt(px(sp::MD)).pb(px(sp::XS)).child(icon(ic::SEARCH, size::ICON_SM).text_color(rgb(pal::FAINT.get()))).child(field("dev-filter", "Filter: name, address, kind or tag", q));

    // Built again only when the Devices or the filter change: a row stays
    // the same view while its tab opens or connects, so a double click on it
    // counts as one.
    let list = dynamic(move || {
        let all = dev.list.get();
        let q = q.get();
        let mut v = view().py(px(sp::XS)).test_id("dev-list");
        // This Computer first, before every saved Device, unless the filter does not find it.
        let this = crate::program_log::matches_filter(crate::os_words::this_computer_here(), &q);
        if this {
            v = v.child(this_row(w));
        }
        if all.is_empty() {
            let btn = |label: &'static str, id: &'static str, go: Box<dyn Fn()>| {
                row_btn()
                    .mx(px(sp::MD))
                    .h(px(size::SMALL_BAR_H))
                    .gap(px(sp::SM))
                    .px(px(sp::LG))
                    .rounded(px(radius::MD))
                    .test_id(id)
                    .on_press(move || go())
                    .child(icon(ic::PLUS, size::ICON_XS).text_color(rgb(pal::ACCENT.get())))
                    .child(ui(label).text_color(rgb(pal::ACCENT.get())))
            };
            return v
                .child(text("No Devices yet").font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())).px(px(sp::XL2)).pt(px(sp::LG)).pb(px(sp::SM)))
                .child(btn("Import from ~/.ssh/config…", "dev-import", Box::new(move || super::import_ssh_config(w))))
                .child(btn("Add Device…", "dev-add", Box::new(move || super::add_device(w))));
        }
        let found: Vec<Device> = all.into_iter().filter(|d| d.matches(&q)).collect();
        if found.is_empty() {
            // Only This Computer matches: its row is the whole list.
            if this {
                return v;
            }
            return v.child(text(format!("No Device matches “{}”", q.trim())).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get())).p(px(sp::XL)).test_id("dev-none"));
        }
        for d in found {
            v = v.child(row(w, d));
        }
        v
    });

    view().flex_1().min_h(px(0.0)).test_id("devices-panel").child(filter).child(scroll().flex_1().min_h(px(0.0)).child(list))
}

/// The ▾ menu of the dock's head and its Quick Connect field, while the
/// Devices panel shows: they float under the ▾ (`anchor`), over the panel,
/// and push nothing down.
pub fn add_menu(w: Ws, anchor: ElementRef) -> View {
    let Ws { dev, open_menu, .. } = w;
    // Quick Connect: `user@host[:port][:/path]`, Enter opens it. It floats
    // under the ▾ too, like the menu, over the panel.
    let quick = when(move || dev.quick.get().is_some(), move || {
        let typed = signal(dev.quick.get_untracked().unwrap_or_default());
        let card = view()
            .w(px(MENU_CARD_W))
            .p(px(sp::MD))
            .gap(px(sp::XS))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(rgb(pal::LINE.get()))
            .bg(rgb(pal::BG.get()))
            .test_id("dev-quick-card")
            .child(ui("Quick Connect").text_size(px(font::CAP)).font_weight(font::weight::semibold()).text_color(rgb(pal::MUTED.get())))
            .child(
                view().flex_row().gap(px(sp::SM)).child(
                    input()
                        .flex_1()
                        .h(px(size::ROW_H))
                        .px(px(sp::MD))
                        .rounded(px(radius::MD))
                        .border_1()
                        .border_color(rgb(pal::ACCENT_BORDER.get()))
                        .bg(rgb(pal::BG.get()))
                        .font_family(MONO)
                        .text_size(px(font::SM))
                        .placeholder("user@host[:port][:/path]")
                        .value(typed)
                        .on_change(move |s: &str| typed.set(s.to_string()))
                        .auto_focus(true)
                        .on_submit(move |s: &str| super::quick_connect(w, s))
                        .test_id("dev-quick"),
                ),
            )
            .child(
                text("Opens the Device with that address, saving it when it is new.")
                    .font_family(SANS)
                    .text_size(px(font::CAP))
                    .text_color(rgb(pal::HINT.get())),
            );
        overlay()
            .anchor(&anchor)
            .placement(Placement::Bottom)
            .align(Align::End)
            .offset(Points(sp::XS))
            .on_press_outside(move |_: &Point<Points>| dev.quick.set(None))
            .on_cancel(move || dev.quick.set(None))
            .child(card)
    });

    view().child(quick).child(when(move || open_menu.get(), move || {
        let item = |label: &'static str, hint: &'static str, key: String, id: &'static str, go: Box<dyn Fn()>| {
            row_btn()
                .h(px(MENU_ITEM_H))
                .gap(px(sp::MD))
                .px(px(sp::LG))
                .test_id(id)
                .on_press(move || {
                    open_menu.set(false);
                    go();
                })
                .child(view().flex_1().child(ui(label).text_color(rgb(pal::FG.get()))).child(ui(hint).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get()))))
                .child(mono(key).text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
        };
        let card = view()
            .w(px(MENU_CARD_W))
            .py(px(sp::XS))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(rgb(pal::LINE.get()))
            .bg(rgb(pal::BG.get()))
            .test_id("dev-menu")
            .child(item("Quick Connect…", "user@host, opened at once", crate::palette_ui::key_label("mod+shift+o"), "dev-menu-quick", Box::new(move || dev.quick.set(Some(String::new())))))
            .child(item("Import from ~/.ssh/config…", "every Host that is not a Device yet", String::new(), "dev-menu-import", Box::new(move || super::import_ssh_config(w))))
            .child(item("Add Device…", "SSH, ADB, Serial, Telnet or Browser", String::new(), "dev-menu-add", Box::new(move || super::add_device(w))));
        overlay()
            .anchor(&anchor)
            .placement(Placement::Bottom)
            .align(Align::End)
            .offset(Points(sp::XS))
            .on_press_outside(move |_: &Point<Points>| open_menu.set(false))
            .on_cancel(move || open_menu.set(false))
            .child(card)
    }))
}

/// The This Computer row: a built-in row, not a saved Device. Its computer icon
/// and name, no status dot and no address. A click or a double click opens the
/// Open picker at its section with Follow on (no tab); a right click opens its
/// menu, "Follow output of a program…" only ([`crate::this_computer`]).
fn this_row(w: Ws) -> View {
    let name = crate::os_words::this_computer_here();
    view()
        .h(px(size::ROW_H))
        .flex_row()
        .items_center()
        .gap(px(sp::SM))
        .pl(px(sp::LG))
        .pr(px(sp::LG))
        .bg(rgb(pal::DOCK.get()))
        .border_l(px(sp::XXS))
        .border_color(rgb(pal::DOCK.get()))
        .hover_bg()
        .cursor_pointer()
        .label(format!("{name} · files on this computer\nClick or double-click: Follow its files · Right click: Follow output of a program…"))
        .test_id("dev-this-computer")
        .on_press(move || crate::this_computer::click(w))
        .on_context_menu(move |e: &ContextMenuEvent| crate::this_computer::row_menu(w, e.page_position))
        .child(view().flex_none().w(px(size::ICON_LG)).h(px(size::ICON_LG)).child(icon(ic::COMPUTER, size::ICON).text_color(rgb(pal::MUTED.get()))))
        .child(ui(name).flex_1().min_w(px(0.0)).truncate().text_color(rgb(pal::FG.get())))
}

/// One Device: its kind's icon with the connection's dot, its name (one
/// weight whether its tab shows or not: ticket 25), its short address. Click: its Settings. Double click: connect. Right click:
/// its menu ([`super::row_menu`]); while it asks "Delete …?", the question.
fn row(w: Ws, d: Device) -> View {
    let name = d.name.clone();
    let n = d.name.clone();
    // What the row shows of the Device's runtime state: the connection, and why it failed while it
    // is off. A memo, so a transfer chunk or another Device's write does not make the row again.
    // Read after the Delete? branch below, which therefore keeps its own overlay while one runs.
    let state = {
        let n = n.clone();
        computed(move || w.dev.rt.with(|m| m.get(&n).map(|r| (r.conn, if r.conn == Conn::Off { r.error.clone() } else { String::new() }))).unwrap_or_default())
    };
    let look = dynamic(move || {
        if w.dev.deleting.with(|x| x.as_deref() == Some(n.as_str())) {
            return ask_delete(w, n.clone());
        }
        let on = super::shown(w).as_deref() == Some(n.as_str());
        let (conn, error) = state.get();
        let tip = match conn {
            Conn::On => format!("{} · connected", d.full()),
            Conn::Connecting => format!("{} · connecting", d.full()),
            Conn::Lost => format!("{} · connection lost, retrying", d.full()),
            Conn::Off if !error.is_empty() => format!("{} · {error}", d.full()),
            Conn::Off => d.full(),
        };
        view()
            .h(px(size::ROW_H))
            .flex_row()
            .items_center()
            .gap(px(sp::SM))
            .pl(px(sp::LG))
            .pr(px(sp::LG))
            .bg(rgb(if on { pal::ACCENT_ROW.get() } else { pal::DOCK.get() }))
            .border_l(px(sp::XXS))
            .border_color(rgb(if on { pal::ACCENT.get() } else { pal::DOCK.get() }))
            .hover_bg()
            .label(format!("{tip}\nClick: Settings · Double-click: connect"))
            .child(
                view()
                    .relative()
                    .flex_none()
                    .w(px(size::ICON_LG))
                    .h(px(size::ICON_LG))
                    .child(icon(kind_icon(d.kind), size::ICON).text_color(rgb(if on { pal::ACCENT.get() } else { pal::MUTED.get() })))
                    .child(view().absolute().right(px(-sp::XXS)).bottom(px(-sp::HAIR)).w(px(size::DOT)).h(px(size::DOT)).rounded(px(radius::FULL)).border_1().border_color(rgb(pal::DOCK.get())).bg(rgb(dot_color(conn))).test_id(&format!("dev-dot-{}", d.name))),
            )
            .child(ui(d.name.clone()).flex_1().min_w(px(0.0)).truncate().text_color(rgb(if on { pal::ACCENT.get() } else { pal::FG.get() })))
            .child(text(d.short()).max_w(percentage(0.5)).truncate().font_family(SANS).text_size(px(font::CAP)).whitespace_nowrap().text_color(rgb(pal::FAINT.get())))
    });
    let (m, asking) = (name.clone(), name.clone());
    view()
        .cursor_pointer()
        .test_id(&format!("dev-{name}"))
        .on_press(move |e: &PressEvent| {
            if w.dev.deleting.with_untracked(|x| x.as_deref() == Some(asking.as_str())) {
                return;
            }
            if e.clicks >= 2 { open(w, &name) } else { open_settings(w, &name) }
        })
        .on_context_menu(move |e: &ContextMenuEvent| super::row_menu(w, &m, e.page_position))
        .child(look)
}

/// Delete Device… asks on the row: the same question as Device Settings'
/// Remove, with Delete and Cancel. Esc or a press anywhere else is Cancel.
/// The name is cut in its middle when the dock is narrow; the buttons always show.
fn ask_delete(w: Ws, name: String) -> View {
    let cancel = move || w.dev.deleting.set(None);
    let always = KeyOptions { when: When::Always, ..KeyOptions::default() };
    on_key_with("escape", always, move |_| cancel());
    let me = element_ref();
    let n = name.clone();
    view()
        .px(px(sp::LG))
        .py(px(sp::SM))
        .gap(px(sp::SM))
        .bg(rgb(pal::BG.get()))
        .border_l(px(sp::XXS))
        .border_color(rgb(pal::ERROR.get()))
        .element_ref(&me)
        .test_id(&format!("dev-ask-delete-{name}"))
        .child(
            view()
                .flex_row()
                .items_center()
                .child(ui("Delete ").flex_none().text_color(rgb(pal::ERROR.get())))
                .child(ui(name.clone()).flex_shrink(1.0).min_w(px(0.0)).number_of_lines(1u32).text_overflow(nsh_core::EllipsizeMode::Middle).text_color(rgb(pal::ERROR.get())).font_weight(font::weight::medium()))
                .child(ui("?").flex_none().text_color(rgb(pal::ERROR.get()))),
        )
        .child(ui("This cannot be undone.").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())))
        .child(
            view()
                .flex_row()
                .gap(px(sp::SM))
                .justify_end()
                .child(super::tab::button("Cancel", "dev-delete-cancel", false, cancel))
                .child(super::tab::button("Delete", "dev-delete-go", true, move || super::remove(w, &n))),
        )
        .child(overlay().anchor(&me).on_press_outside(move |_: &Point<Points>| cancel()))
}
