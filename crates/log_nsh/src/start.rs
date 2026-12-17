//! The start page: what the center shows while no Log Space is open. One
//! quiet page in the style of an editor's welcome: a title, then short
//! sections of plain rows (icon, name, key), each under a heading and a thin
//! line. No boxes, no Recent, no tips, no tour. The whole window takes dropped
//! files (see `lib.rs`); the page only says so.

use crate::kit::*;
use crate::palette_ui::key_label;
use crate::state::*;
use nsh_core::prelude::*;

const DROP_ICON: &str = "M4 1.8h5.2L12 4.6v9.6H4z M9 1.8v3h3 M8 7.5v4.5 M6 10l2 2 2-2";
/// The title's icon: larger than any `size::ICON*`, it leads the page.
const HERO_ICON_SIZE: f32 = 36.0;
/// The start page's column: a reading width, not a shared box.
const PAGE_W: f32 = 560.0;
/// The column's room above and below, and between its blocks: the page's own
/// rhythm, wider than any `sp` step between controls.
const PAGE_PY: f32 = 32.0;
const PAGE_GAP: f32 = 26.0;
/// A row's room above and below its one line of text.
const ROW_PY: f32 = 7.0;
const TERMINAL: &str = "M3 4.5l3 3.5-3 3.5 M8 11.5h5";

/// A key hint (`⌘O`): plain faint text, no box.
fn kbd(k: String) -> View {
    view().child(mono(k).text_size(px(font::MONO)).text_color(rgb(pal::FAINT.get())))
}

/// A section: its heading in capitals, a thin line to the edge, then its rows.
fn section(title: &'static str, rows: Vec<View>) -> View {
    let heading = view()
        .flex_row()
        .items_center()
        .gap(px(sp::XL))
        .px(px(sp::XL))
        .pb(px(sp::SM))
        .child(ui(title).text_size(px(font::CAP)).font_weight(weight::semibold()).text_color(rgb(pal::FAINT.get())))
        .child(view().flex_1().h(px(1.0)).bg(rgb(pal::LINE.get())));
    rows.into_iter().fold(view().child(heading), |v, r| v.child(r))
}

/// A row: icon, name, what it does (faint), a key; a press does it.
fn entry(glyph: &'static str, name: &'static str, hint: Option<&'static str>, key: Option<String>, id: &'static str, press: impl Fn() + 'static) -> View {
    let mut row = row_btn()
        .w_full()
        .gap(px(sp::XL))
        .px(px(sp::XL))
        .py(px(ROW_PY))
        .rounded(px(radius::LG))
        .label(name)
        .test_id(id)
        .on_press(press)
        .child(icon(glyph, size::ICON_LG).text_color(rgb(pal::FG2.get())))
        .child(ui(name).text_size(px(font::LG)).text_color(rgb(pal::FG.get())));
    row = match hint {
        Some(h) => row.child(view().flex_1().min_w(px(0.0)).child(ui(h).truncate().text_size(px(font::SM)).text_color(rgb(pal::FAINT.get())))),
        None => row.child(view().flex_1()),
    };
    if let Some(k) = key {
        row = row.child(kbd(k));
    }
    row
}

/// A dark tooltip of one line.
pub(crate) fn tip(t: impl Into<SharedString>) -> View {
    view().px(px(sp::MD)).py(px(sp::XS)).rounded(px(radius::MD)).bg(rgb(pal::FG.get())).child(ui(t.into()).text_size(px(font::SM)).text_color(rgb(pal::BG.get())))
}

pub fn start_page(w: Ws) -> View {
    let title = view()
        .flex_row()
        .items_center()
        .gap(px(sp::XXL))
        .px(px(sp::XL))
        .child(icon(DROP_ICON, HERO_ICON_SIZE).text_color(rgb(pal::ACCENT.get())))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(text("Open a log to begin").font_family(SANS).text_size(px(font::HERO)).font_weight(weight::semibold()).text_color(rgb(pal::FG.get())))
                .child(ui("Files on this computer or on a server. Each open becomes a Log Space on the left.").mt(px(sp::XS)).text_size(px(font::LG)).text_color(rgb(pal::MUTED.get()))),
        );
    let open = section(
        "OPEN",
        vec![
            entry(ic::FILE, "Open Files…", None, Some(key_label("mod+o")), "start-open-files", move || w.open_picker()),
            entry(ic::FOLDER, "Open Folder…", None, None, "start-open-folder", move || w.open_folder()),
            view()
                .px(px(sp::XL))
                .pt(px(sp::SM))
                .child(ui("Drop log files or a folder anywhere in this window").text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get())))
                .child(ui(".log, .txt, .gz and .zip · files are read where they are, never changed").text_size(px(font::SM)).text_color(rgb(pal::FAINT.get()))),
        ],
    );
    let servers = section(
        "ON A SERVER",
        vec![
            entry(TERMINAL, "Quick Connect…", Some("user@host:/var/log/app.log — in the Open picker"), Some(key_label("mod+shift+o")), "start-quick-connect", move || crate::more_cmds::quick_connect(w)),
            entry(ic::DEVICES, "Import hosts from ~/.ssh/config", Some("every Host that is not a Device yet"), None, "start-import-ssh", move || {
                w.left.set(Some(LeftPanel::Devices));
                crate::devices::import_ssh_config(w)
            }),
            entry(ic::PLUS, "Add Device…", Some("SSH, ADB or Browser"), None, "start-add-device", move || crate::devices::add_device(w)),
        ],
    );
    let more = section(
        "MORE",
        vec![
            entry(ic::COMMANDS, "Command Palette", None, Some(key_label("mod+k")), "start-palette", move || crate::palette_ui::open(w)),
            entry(ic::GEAR, "Settings", None, Some(key_label("mod+,")), "start-settings", move || w.show_page(Page::Settings)),
        ],
    );
    view()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .bg(rgb(pal::BG.get()))
        .test_id("start-page")
        .child(view().w(px(PAGE_W)).gap(px(PAGE_GAP)).py(px(PAGE_PY)).child(title).child(open).child(servers).child(more))
}
