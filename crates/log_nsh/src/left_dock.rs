//! The left dock: Log Spaces, Devices or Contents, with Open Files on top.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

pub fn left_dock(w: Ws) -> View {
    let Ws { spaces, file, stats, status, open_menu, left, .. } = w;
    let activate = move |sp: Option<SharedSpace>| w.activate(sp);
    let open_picker = move || w.open_picker();
    let devices = move || left.get() == Some(LeftPanel::Devices);
    let head = view().flex_none().px(px(8.0)).pt(px(8.0)).pb(px(6.0)).border_b(px(1.0)).border_color(rgb(pal::LINE_SOFT)).child(
        view()
            .h(px(28.0))
            .flex_row()
            .rounded(px(6.0))
            .border_1()
            .border_color(rgb(pal::ACCENT_BORDER))
            .bg(rgb(pal::BG))
            .overflow_hidden()
            .child(
                view()
                    .flex_1()
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .px(px(10.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .test_id("open-files")
                    .on_press(move || {
                        if !devices() {
                            open_picker();
                        }
                    })
                    .child(ui("+").text_size(px(15.0)).text_color(rgb(pal::ACCENT)))
                    .child(ui(move || SharedString::from(if devices() { "Add Device" } else { "Open Files…" })).text_color(rgb(pal::ACCENT)).font_weight(FontWeight(500)))
                    .child(spacer())
                    .child(mono(move || SharedString::from(if devices() { "" } else { "⌘O" })).text_size(px(11.0)).text_color(rgb(pal::FAINT))),
            )
            .child(
                view()
                    .w(px(26.0))
                    .items_center()
                    .justify_center()
                    .border_l(px(1.0))
                    .border_color(rgb(pal::LINE))
                    .cursor_pointer()
                    .bg(move || if open_menu.get() { rgb(pal::ACCENT_SOFT) } else { rgba(0) })
                    .hover(|s| s.bg(rgb(pal::HOVER)))
                    .label("More ways to open logs")
                    .test_id("open-more")
                    .on_press(move || open_menu.set(!open_menu.get()))
                    .child(icon(ic::CHEV_DOWN, 10.0).text_color(rgb(pal::ACCENT))),
            ),
    );
    // The ▾ menu: Open Files… and Quick Connect (which comes with the Devices dock).
    let menu = when(move || open_menu.get() && !devices(), move || {
        let item = |label: &'static str, hint: &'static str, key: &'static str, enabled: bool, id: &'static str| {
            view()
                .h(px(40.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .opacity(if enabled { 1.0 } else { 0.5 })
                .hover(|s| s.bg(rgb(pal::HOVER)))
                .test_id(id)
                .child(
                    view()
                        .flex_1()
                        .child(ui(label).text_color(rgb(pal::FG)))
                        .child(ui(hint).text_size(px(11.0)).text_color(rgb(pal::FAINT))),
                )
                .child(mono(key).text_size(px(11.0)).text_color(rgb(pal::FAINT)))
        };
        view()
            .mx(px(8.0))
            .mb(px(6.0))
            .py(px(4.0))
            .rounded(px(7.0))
            .border_1()
            .border_color(rgb(pal::LINE))
            .bg(rgb(pal::BG))
            .test_id("open-menu")
            .child(item("Open Files…", "one or more files on this Mac", "⌘O", true, "menu-open-files").cursor_pointer().on_press(move || open_picker()))
            .child(item("Quick Connect…", "a server: comes with the Devices dock", "", false, "menu-quick-connect"))
    });
    let body = dynamic(move || match left.get() {
        Some(LeftPanel::Devices) => view().p(px(12.0)).child(
            text("No devices saved yet. Add a server over SSH, a phone over ADB, a board on a serial port or a box over Telnet.")
                .font_family(SANS)
                .text_size(px(12.0))
                .text_color(rgb(pal::MUTED)),
        ),
        Some(LeftPanel::Contents) => {
            let labels = stats.with(|s| s.as_ref().map(|s| s.labels.clone()).unwrap_or_default());
            let mut v = view().py(px(4.0));
            for l in labels.into_iter().filter(|l| !l.is_empty()) {
                v = v.child(view().h(px(24.0)).flex_row().items_center().px(px(10.0)).hover(|s| s.bg(rgb(pal::HOVER))).child(mono(l).flex_1().text_color(rgb(pal::FG2))));
            }
            v
        }
        _ => {
            let mut v = view().py(px(4.0)).test_id("sidebar");
            let all = spaces.get();
            let shown = file.with(|f| f.as_ref().map(|f| f.id));
            if all.is_empty() {
                let msg = status.get();
                let msg = if msg.is_empty() || msg == "No Log Space" { "Open files to start a Log Space: they read as one timeline, merged by timestamp.".to_string() } else { msg };
                v = v.child(text(msg).font_family(SANS).text_size(px(12.0)).text_color(rgb(pal::MUTED)).p(px(12.0)));
            }
            // Each Log Space, then its files; a click on a space shows it.
            for sp in all {
                let on = shown == Some(sp.id);
                let pick = sp.clone();
                let n = sp.space.files.len();
                v = v.child(
                    tree_row(8.0, Some(ic::CHEV_DOWN), ic::STATIC, sp.space.name.clone(), if n > 1 { format!("{n} files") } else { String::new() }, on)
                        .cursor_pointer()
                        .test_id(&format!("space-{}", sp.id))
                        .on_press(move || activate(Some(pick.clone()))),
                );
                for f in &sp.space.files {
                    let pick = sp.clone();
                    v = v.child(tree_row(26.0, None, ic::FILE, f.name.clone(), String::new(), false).cursor_pointer().on_press(move || activate(Some(pick.clone()))));
                }
            }
            v
        }
    });
    view()
        .w(px(250.0))
        .flex_none()
        .bg(rgb(pal::DOCK))
        .border_r(px(1.0))
        .border_color(rgb(pal::LINE))
        .test_id("left-dock")
        .child(head)
        .child(menu)
        .child(view().flex_1().child(body))
}
