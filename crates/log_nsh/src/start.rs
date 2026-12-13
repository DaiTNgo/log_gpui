//! The start page: what the center shows while no Log Space is open. One
//! quiet page: open files (the main way), or reach a server. No Recent, no
//! tips, no tour. The whole window takes dropped files (see `lib.rs`); the
//! drop zone here only says so.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

const DROP_ICON: &str = "M4 1.8h5.2L12 4.6v9.6H4z M9 1.8v3h3 M8 7.5v4.5 M6 10l2 2 2-2";
const TERMINAL: &str = "M3 4.5l3 3.5-3 3.5 M8 11.5h5";

/// A key hint (`⌘O`) in a small box.
fn kbd(k: &'static str, on_accent: bool) -> View {
    view()
        .px(px(4.0))
        .rounded(px(3.0))
        .border_1()
        .border_color(rgb(if on_accent { pal::ACCENT_LIFT_EDGE.get() } else { pal::LINE.get() }))
        .bg(rgb(if on_accent { pal::ACCENT_LIFT.get() } else { pal::BG.get() }))
        .child(mono(k).text_size(px(10.5)).text_color(rgb(if on_accent { pal::BG.get() } else { pal::FAINT.get() })))
}

/// A row of "On a server": icon, name, what it does, a key; a press does it.
fn server_row(glyph: &'static str, name: &'static str, hint: &'static str, key: Option<&'static str>, id: &'static str, press: impl Fn() + 'static) -> View {
    let mut row = view()
        .w_full()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .px(px(12.0))
        .py(px(9.0))
        .rounded(px(7.0))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(pal::HOVER.get())))
        .label(name)
        .test_id(id)
        .on_press(press)
        .child(icon(glyph, 16.0).text_color(rgb(pal::FG2.get())))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(ui(name).text_size(px(13.0)).text_color(rgb(pal::FG.get())))
                .child(ui(hint).truncate().text_size(px(11.5)).text_color(rgb(pal::FAINT.get()))),
        );
    if let Some(k) = key {
        row = row.child(kbd(k, false));
    }
    row
}

/// A dark tooltip of one line.
pub(crate) fn tip(t: impl Into<SharedString>) -> View {
    view().px(px(8.0)).py(px(4.0)).rounded(px(5.0)).bg(rgb(pal::FG.get())).child(ui(t.into()).text_size(px(11.5)).text_color(rgb(pal::BG.get())))
}

pub fn start_page(w: Ws) -> View {
    let open_files = move || w.open_picker();
    let open_folder = move || w.open_folder();
    let button = |label: &'static str, primary: bool, id: &'static str| {
        view()
            .h(px(28.0))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .rounded(px(6.0))
            .cursor_pointer()
            .border_1()
            .border_color(rgb(if primary { pal::ACCENT.get() } else { pal::LINE.get() }))
            .bg(rgb(if primary { pal::ACCENT.get() } else { pal::BG.get() }))
            .label(label)
            .test_id(id)
            .child(ui(label).text_color(rgb(if primary { pal::BG.get() } else { pal::FG.get() })).font_weight(FontWeight(if primary { 500 } else { 400 })))
    };
    let drop_zone = view()
        .items_center()
        .gap(px(10.0))
        .px(px(20.0))
        .py(px(26.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(rgb(pal::ACCENT_BORDER.get()))
        .bg(rgb(pal::DOCK.get()))
        .test_id("drop-zone")
        .child(icon(DROP_ICON, 28.0).text_color(rgb(pal::ACCENT.get())))
        .child(ui("Drop log files or a folder anywhere in this window").text_size(px(13.0)).text_color(rgb(pal::FG.get())))
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(button("Open Files…", true, "start-open-files").child(kbd("⌘O", true)).on_press(open_files))
                .child(button("Open Folder…", false, "start-open-folder").hover(|s| s.bg(rgb(pal::HOVER.get()))).on_press(open_folder)),
        )
        .child(ui(".log, .txt, .gz and .zip · files are read where they are, never changed").text_size(px(11.5)).text_color(rgb(pal::FAINT.get())));
    let servers = view()
        .child(ui("ON A SERVER").text_size(px(11.0)).font_weight(FontWeight(600)).text_color(rgb(pal::FAINT.get())).px(px(12.0)).pb(px(4.0)))
        .child(server_row(TERMINAL, "Quick Connect…", "user@host:/var/log/app.log — in the Open picker", Some("⌘⇧O"), "start-quick-connect", move || crate::more_cmds::quick_connect(w)))
        .child(server_row(ic::DEVICES, "Import hosts from ~/.ssh/config", "every Host that is not a Device yet", None, "start-import-ssh", move || {
            w.left.set(Some(LeftPanel::Devices));
            crate::devices::import_ssh_config(w)
        }))
        .child(server_row(ic::PLUS, "Add Device…", "SSH, ADB, Serial or Telnet", None, "start-add-device", move || crate::devices::add_device(w)));
    let link = |label: &'static str, key: &'static str, id: &'static str| {
        view().flex_row().items_center().gap(px(6.0)).label(label).test_id(id).child(ui(label).text_size(px(12.0)).text_color(rgb(pal::MUTED.get()))).child(kbd(key, false))
    };
    let foot = view()
        .flex_row()
        .gap(px(16.0))
        .px(px(12.0))
        .child(link("Command Palette", "⌘K", "start-palette").cursor_pointer().on_press(move || crate::palette_ui::open(w)))
        .child(link("Settings", "⌘,", "start-settings").cursor_pointer().on_press(move || w.show_page(Page::Settings)));
    view()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .bg(rgb(pal::BG.get()))
        .test_id("start-page")
        .child(
            view()
                .w(px(520.0))
                .gap(px(22.0))
                .py(px(32.0))
                .child(
                    view()
                        .child(text("Open a log to begin").font_family(SANS).text_size(px(20.0)).font_weight(FontWeight(600)).text_color(rgb(pal::FG.get())))
                        .child(ui("Files on this computer or on a server. Each open becomes a Log Space on the left.").mt(px(4.0)).text_size(px(13.0)).text_color(rgb(pal::MUTED.get()))),
                )
                .child(drop_zone)
                .child(servers)
                .child(foot),
        )
}
