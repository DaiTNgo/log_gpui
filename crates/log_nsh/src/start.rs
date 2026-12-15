//! The start page: what the center shows while no Log Space is open. One
//! quiet page: open files (the main way), or reach a server. No Recent, no
//! tips, no tour. The whole window takes dropped files (see `lib.rs`); the
//! drop zone here only says so.

use crate::kit::*;
use crate::palette_ui::key_label;
use crate::state::*;
use nsh_core::prelude::*;

const DROP_ICON: &str = "M4 1.8h5.2L12 4.6v9.6H4z M9 1.8v3h3 M8 7.5v4.5 M6 10l2 2 2-2";
/// The drop zone's icon: larger than any `size::ICON*`, it leads the page.
const DROP_ICON_SIZE: f32 = 28.0;
/// The start page's column: a narrow reading width, not a shared box.
const PAGE_W: f32 = 520.0;
/// The column's room above and below, and between its four blocks: the
/// page's own rhythm, wider than any `sp` step between controls.
const PAGE_PY: f32 = 32.0;
const PAGE_GAP: f32 = 22.0;
/// The drop zone's room above and below its content, and its corners: it is
/// the one big target of the page, rounder and taller than a card.
const DROP_PY: f32 = 26.0;
const DROP_RADIUS: f32 = 10.0;
/// A server row's room above and below its two lines of text.
const SERVER_ROW_PY: f32 = 9.0;
/// The drop zone's buttons: as tall as a small bar, a size up from `size::BTN`.
const BUTTON_H: f32 = size::SMALL_BAR_H;
const TERMINAL: &str = "M3 4.5l3 3.5-3 3.5 M8 11.5h5";

/// A key hint (`⌘O`) in a small box.
fn kbd(k: String, on_accent: bool) -> View {
    view()
        .px(px(sp::XS))
        .rounded(px(radius::SM))
        .border_1()
        .border_color(rgb(if on_accent { pal::ACCENT_LIFT_EDGE.get() } else { pal::LINE.get() }))
        .bg(rgb(if on_accent { pal::ACCENT_LIFT.get() } else { pal::BG.get() }))
        .child(mono(k).text_size(px(font::XS)).text_color(rgb(if on_accent { pal::BG.get() } else { pal::FAINT.get() })))
}

/// A row of "On a server": icon, name, what it does, a key; a press does it.
fn server_row(glyph: &'static str, name: &'static str, hint: &'static str, key: Option<String>, id: &'static str, press: impl Fn() + 'static) -> View {
    let mut row = row_btn()
        .w_full()
        .gap(px(sp::XL))
        .px(px(sp::XL))
        .py(px(SERVER_ROW_PY))
        .rounded(px(radius::LG))
        .label(name)
        .test_id(id)
        .on_press(press)
        .child(icon(glyph, size::ICON_LG).text_color(rgb(pal::FG2.get())))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(ui(name).text_size(px(font::LG)).text_color(rgb(pal::FG.get())))
                .child(ui(hint).truncate().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
        );
    if let Some(k) = key {
        row = row.child(kbd(k, false));
    }
    row
}

/// A dark tooltip of one line.
pub(crate) fn tip(t: impl Into<SharedString>) -> View {
    view().px(px(sp::MD)).py(px(sp::XS)).rounded(px(radius::MD)).bg(rgb(pal::FG.get())).child(ui(t.into()).text_size(px(font::SM)).text_color(rgb(pal::BG.get())))
}

pub fn start_page(w: Ws) -> View {
    let open_files = move || w.open_picker();
    let open_folder = move || w.open_folder();
    let button = |label: &'static str, primary: bool, id: &'static str| {
        view()
            .h(px(BUTTON_H))
            .flex_row()
            .items_center()
            .gap(px(sp::MD))
            .px(px(sp::XL))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .border_1()
            .border_color(rgb(if primary { pal::ACCENT.get() } else { pal::LINE.get() }))
            .bg(rgb(if primary { pal::ACCENT.get() } else { pal::BG.get() }))
            .label(label)
            .test_id(id)
            .child(ui(label).text_color(rgb(if primary { pal::BG.get() } else { pal::FG.get() })).font_weight(if primary { weight::medium() } else { weight::normal() }))
    };
    let drop_zone = view()
        .items_center()
        .gap(px(sp::LG))
        .px(px(sp::XXXL))
        .py(px(DROP_PY))
        .rounded(px(DROP_RADIUS))
        .border_1()
        .border_color(rgb(pal::ACCENT_BORDER.get()))
        .bg(rgb(pal::DOCK.get()))
        .test_id("drop-zone")
        .child(icon(DROP_ICON, DROP_ICON_SIZE).text_color(rgb(pal::ACCENT.get())))
        .child(ui("Drop log files or a folder anywhere in this window").text_size(px(font::LG)).text_color(rgb(pal::FG.get())))
        .child(
            view()
                .flex_row()
                .gap(px(sp::MD))
                .child(button("Open Files…", true, "start-open-files").child(kbd(key_label("mod+o"), true)).on_press(open_files))
                .child(button("Open Folder…", false, "start-open-folder").hover_bg().on_press(open_folder)),
        )
        .child(ui(".log, .txt, .gz and .zip · files are read where they are, never changed").text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())));
    let servers = view()
        .child(ui("ON A SERVER").text_size(px(font::CAP)).font_weight(weight::semibold()).text_color(rgb(pal::FAINT.get())).px(px(sp::XL)).pb(px(sp::XS)))
        .child(server_row(TERMINAL, "Quick Connect…", "user@host:/var/log/app.log — in the Open picker", Some(key_label("mod+shift+o")), "start-quick-connect", move || crate::more_cmds::quick_connect(w)))
        .child(server_row(ic::DEVICES, "Import hosts from ~/.ssh/config", "every Host that is not a Device yet", None, "start-import-ssh", move || {
            w.left.set(Some(LeftPanel::Devices));
            crate::devices::import_ssh_config(w)
        }))
        .child(server_row(ic::PLUS, "Add Device…", "SSH, ADB, Serial, Telnet or Browser", None, "start-add-device", move || crate::devices::add_device(w)));
    let link = |label: &'static str, key: String, id: &'static str| {
        view().flex_row().items_center().gap(px(sp::SM)).label(label).test_id(id).child(ui(label).text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get()))).child(kbd(key, false))
    };
    let foot = view()
        .flex_row()
        .gap(px(sp::XXL))
        .px(px(sp::XL))
        .child(link("Command Palette", key_label("mod+k"), "start-palette").cursor_pointer().on_press(move || crate::palette_ui::open(w)))
        .child(link("Settings", key_label("mod+,"), "start-settings").cursor_pointer().on_press(move || w.show_page(Page::Settings)));
    view()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .bg(rgb(pal::BG.get()))
        .test_id("start-page")
        .child(
            view()
                .w(px(PAGE_W))
                .gap(px(PAGE_GAP))
                .py(px(PAGE_PY))
                .child(
                    view()
                        .child(text("Open a log to begin").font_family(SANS).text_size(px(font::HERO)).font_weight(weight::semibold()).text_color(rgb(pal::FG.get())))
                        .child(ui("Files on this computer or on a server. Each open becomes a Log Space on the left.").mt(px(sp::XS)).text_size(px(font::LG)).text_color(rgb(pal::MUTED.get()))),
                )
                .child(drop_zone)
                .child(servers)
                .child(foot),
        )
}
