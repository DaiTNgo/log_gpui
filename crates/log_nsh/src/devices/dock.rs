//! The Devices panel of the left dock: one flat list sorted by name (no
//! groups, nothing nested), a filter on top (name, address, kind or tag:
//! `lab adb`), and the ▾ menu: Quick Connect, Import from ~/.ssh/config,
//! Add Device.
//!
//! A row says only what a Device is: its kind's icon with the connection's
//! dot, its name, its short address. A click opens its tab on Device
//! Settings; a double click opens it connecting. Closing the tab disconnects.
//! A right click opens its menu: Duplicate, Copy address, Delete Device…
//! (which asks on the row itself).

use super::{Conn, open, open_settings};
use crate::device::{Device, Kind};
use crate::kit::*;
use crate::state::*;
use nsh_core::element::{ElementRef, input, overlay};
use nsh_core::overlay::{Align, Placement};
use nsh_core::keymap::When;
use nsh_core::prelude::*;

/// Connection colors: the dot, and the Device status bar's text.
pub(crate) mod col {
    use crate::kit::pal;
    pub const ON: u32 = pal::OK_DOT;
    pub const ON_TEXT: u32 = pal::OK_TEXT;
    pub const LOST: u32 = pal::WARN_DOT;
    pub const LOST_TEXT: u32 = pal::WARN_TEXT;
    pub const CONNECTING: u32 = pal::ACCENT_RING;
    pub const OFF: u32 = pal::CONTROL_EDGE;
    pub const OFF_TEXT: u32 = pal::HINT;
}

/// Icons of the connection kinds (16×16, stroked); SSH is the dock's own.
pub(crate) mod kic {
    pub const ADB: &str = "M4.5 1.5h7v13h-7z M7 12.5h2";
    pub const SERIAL: &str = "M3 5h10v6H3z M5 5V3 M8 5V3 M11 5V3 M5 11v2 M8 11v2 M11 11v2";
    pub const TELNET: &str = "M2 3h12v10H2z M4.5 6l2 2-2 2 M8 10.5h3.5";
}

pub fn kind_icon(k: Kind) -> &'static str {
    match k {
        Kind::Ssh => ic::DEVICES,
        Kind::Adb => kic::ADB,
        Kind::Serial => kic::SERIAL,
        Kind::Telnet => kic::TELNET,
    }
}

pub fn dot_color(c: Conn) -> u32 {
    match c {
        Conn::On => col::ON,
        Conn::Lost => col::LOST,
        Conn::Connecting => col::CONNECTING,
        Conn::Off => col::OFF,
    }
}

/// The panel under the dock's head (its ▾ menu and Quick Connect float: [`add_menu`]).
pub fn panel(w: Ws) -> View {
    let Ws { dev, .. } = w;
    let field = |id: &'static str, placeholder: &'static str, sig: Signal<String>| {
        input()
            .flex_1()
            .h(px(26.0))
            .px(px(8.0))
            .rounded(px(5.0))
            .border_1()
            .border_color(rgb(pal::LINE))
            .bg(rgb(pal::BG))
            .font_family(SANS)
            .text_size(px(12.0))
            .placeholder(placeholder)
            .value(sig)
            .on_change(move |s: &str| sig.set(s.to_string()))
            .test_id(id)
    };
    let q = dev.q;
    let filter = view().flex_none().flex_row().items_center().gap(px(6.0)).px(px(8.0)).pt(px(8.0)).pb(px(4.0)).child(icon(ic::SEARCH, 12.0).text_color(rgb(pal::FAINT))).child(field("dev-filter", "Filter: name, address, kind or tag", q));

    // Built again only when the Devices or the filter change: a row stays
    // the same view while its tab opens or connects, so a double click on it
    // counts as one.
    let list = dynamic(move || {
        let all = dev.list.get();
        let q = q.get();
        let mut v = view().py(px(4.0)).test_id("dev-list");
        if all.is_empty() {
            let btn = |label: &'static str, id: &'static str, go: Box<dyn Fn()>| {
                view()
                    .mx(px(8.0))
                    .h(px(28.0))
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .test_id(id)
                    .on_press(move || go())
                    .child(icon(ic::PLUS, 10.0).text_color(rgb(pal::ACCENT)))
                    .child(ui(label).text_color(rgb(pal::ACCENT)))
            };
            return v
                .child(text("No Devices yet").font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::FAINT)).px(px(14.0)).pt(px(10.0)).pb(px(6.0)))
                .child(btn("Import from ~/.ssh/config…", "dev-import", Box::new(move || super::import_ssh_config(w))))
                .child(btn("Add Device…", "dev-add", Box::new(move || super::add_device(w))));
        }
        let found: Vec<Device> = all.into_iter().filter(|d| d.matches(&q)).collect();
        if found.is_empty() {
            return v.child(text(format!("No Device matches “{}”", q.trim())).font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::MUTED)).p(px(12.0)).test_id("dev-none"));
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
            .w(px(234.0))
            .p(px(8.0))
            .gap(px(4.0))
            .rounded(px(7.0))
            .border_1()
            .border_color(rgb(pal::LINE))
            .bg(rgb(pal::BG))
            .test_id("dev-quick-card")
            .child(ui("Quick Connect").text_size(px(11.0)).font_weight(FontWeight(600)).text_color(rgb(pal::MUTED)))
            .child(
                view().flex_row().gap(px(6.0)).child(
                    input()
                        .flex_1()
                        .h(px(26.0))
                        .px(px(8.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(rgb(pal::ACCENT_BORDER))
                        .bg(rgb(pal::BG))
                        .font_family(MONO)
                        .text_size(px(11.5))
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
                    .text_size(px(11.0))
                    .text_color(rgb(pal::HINT)),
            );
        overlay()
            .anchor(&anchor)
            .placement(Placement::Bottom)
            .align(Align::End)
            .offset(Points(4.0))
            .on_press_outside(move |_: &Point<Points>| dev.quick.set(None))
            .on_cancel(move || dev.quick.set(None))
            .child(card)
    });

    view().child(quick).child(when(move || open_menu.get(), move || {
        let item = |label: &'static str, hint: &'static str, key: &'static str, id: &'static str, go: Box<dyn Fn()>| {
            view()
                .h(px(40.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER)))
                .test_id(id)
                .on_press(move || {
                    open_menu.set(false);
                    go();
                })
                .child(view().flex_1().child(ui(label).text_color(rgb(pal::FG))).child(ui(hint).text_size(px(11.0)).text_color(rgb(pal::FAINT))))
                .child(mono(key).text_size(px(11.0)).text_color(rgb(pal::FAINT)))
        };
        let card = view()
            .w(px(234.0))
            .py(px(4.0))
            .rounded(px(7.0))
            .border_1()
            .border_color(rgb(pal::LINE))
            .bg(rgb(pal::BG))
            .test_id("dev-menu")
            .child(item("Quick Connect…", "user@host, opened at once", "⌘⇧O", "dev-menu-quick", Box::new(move || dev.quick.set(Some(String::new())))))
            .child(item("Import from ~/.ssh/config…", "every Host that is not a Device yet", "", "dev-menu-import", Box::new(move || super::import_ssh_config(w))))
            .child(item("Add Device…", "SSH, ADB, Serial or Telnet", "", "dev-menu-add", Box::new(move || super::add_device(w))));
        overlay()
            .anchor(&anchor)
            .placement(Placement::Bottom)
            .align(Align::End)
            .offset(Points(4.0))
            .on_press_outside(move |_: &Point<Points>| open_menu.set(false))
            .on_cancel(move || open_menu.set(false))
            .child(card)
    }))
}

/// One Device: its kind's icon with the connection's dot, its name, its
/// short address. Click: its Settings. Double click: connect. Right click:
/// its menu ([`super::row_menu`]); while it asks "Delete …?", the question.
fn row(w: Ws, d: Device) -> View {
    let name = d.name.clone();
    let n = d.name.clone();
    let look = dynamic(move || {
        if w.dev.deleting.with(|x| x.as_deref() == Some(n.as_str())) {
            return ask_delete(w, n.clone());
        }
        let on = super::shown(w).as_deref() == Some(n.as_str());
        let rt = w.dev.rt.with(|m| m.get(&n).cloned());
        let conn = rt.as_ref().map(|r| r.conn).unwrap_or_default();
        let tip = match (&rt, conn) {
            (_, Conn::On) => format!("{} · connected", d.full()),
            (_, Conn::Connecting) => format!("{} · connecting", d.full()),
            (_, Conn::Lost) => format!("{} · connection lost, retrying", d.full()),
            (Some(r), Conn::Off) if !r.error.is_empty() => format!("{} · {}", d.full(), r.error),
            _ => d.full(),
        };
        view()
            .h(px(26.0))
            .flex_row()
            .items_center()
            .gap(px(7.0))
            .pl(px(10.0))
            .pr(px(10.0))
            .bg(rgb(if on { pal::ACCENT_ROW } else { pal::DOCK }))
            .border_l(px(2.0))
            .border_color(rgb(if on { pal::ACCENT } else { pal::DOCK }))
            .hover(|s| s.bg(rgb(pal::HOVER)))
            .label(format!("{tip}\nClick: Settings · Double-click: connect"))
            .child(
                view()
                    .relative()
                    .flex_none()
                    .w(px(16.0))
                    .h(px(16.0))
                    .child(icon(kind_icon(d.kind), 14.0).text_color(rgb(if on { pal::ACCENT } else { pal::MUTED })))
                    .child(view().absolute().right(px(-2.0)).bottom(px(-1.0)).w(px(7.0)).h(px(7.0)).rounded(px(4.0)).border_1().border_color(rgb(pal::DOCK)).bg(rgb(dot_color(conn))).test_id(&format!("dev-dot-{}", d.name))),
            )
            .child(ui(d.name.clone()).flex_1().min_w(px(0.0)).truncate().text_color(rgb(if on { pal::ACCENT } else { pal::FG })).font_weight(FontWeight(if on { 500 } else { 400 })))
            .child(text(d.short()).max_w(percentage(0.5)).truncate().font_family(SANS).text_size(px(11.0)).whitespace_nowrap().text_color(rgb(pal::FAINT)))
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
        .px(px(10.0))
        .py(px(6.0))
        .gap(px(6.0))
        .bg(rgb(pal::BG))
        .border_l(px(2.0))
        .border_color(rgb(pal::ERROR))
        .element_ref(&me)
        .test_id(&format!("dev-ask-delete-{name}"))
        .child(
            view()
                .flex_row()
                .items_center()
                .child(ui("Delete ").flex_none().text_color(rgb(pal::ERROR)))
                .child(ui(name.clone()).flex_shrink(1.0).min_w(px(0.0)).number_of_lines(1u32).text_overflow(nsh_core::EllipsizeMode::Middle).text_color(rgb(pal::ERROR)).font_weight(FontWeight(500)))
                .child(ui("?").flex_none().text_color(rgb(pal::ERROR))),
        )
        .child(ui("This cannot be undone.").text_size(px(11.5)).text_color(rgb(pal::MUTED)))
        .child(
            view()
                .flex_row()
                .gap(px(6.0))
                .justify_end()
                .child(super::tab::button("Cancel", "dev-delete-cancel", false, cancel))
                .child(super::tab::button("Delete", "dev-delete-go", true, move || super::remove(w, &n))),
        )
        .child(overlay().anchor(&me).on_press_outside(move |_: &Point<Points>| cancel()))
}
