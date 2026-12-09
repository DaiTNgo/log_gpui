//! The title bar (the system's is hidden; its traffic lights sit on the left).

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;
use nsh_core::element::desktop::title_bar;

pub fn title(w: Ws) -> View {
    let space_name = move || w.space_name();
    view()
        .h(px(34.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .pl(move || px(title_bar().left.0.max(0.0) + 12.0))
        .pr(px(8.0))
        .bg(rgb(pal::CHROME))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE))
        .test_id("titlebar")
        .window_drag(true)
        .child(view().px(px(8.0)).py(px(3.0)).rounded(px(5.0)).hover(|s| s.bg(rgb(pal::HOVER))).child(ui("log_nsh").text_size(px(13.0)).font_weight(FontWeight(600))))
        .child(ui("/").text_color(rgb(pal::GHOST)))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(5.0))
                .hover(|s| s.bg(rgb(pal::HOVER)))
                .child(ui(move || SharedString::from(space_name())).text_size(px(13.0)).text_color(rgb(pal::FG2)).test_id("space"))
                .child(ui(move || SharedString::from(if crate::live::shown(w).is_some() { "live" } else { "static" })).text_size(px(11.0)).text_color(rgb(pal::MUTED))),
        )
        .child(spacer())
        .child(
            view()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER)))
                .label("Command Palette")
                .test_id("palette-button")
                .on_press(move || crate::palette_ui::open(w))
                .child(mono("⌘K").text_color(rgb(pal::MUTED))),
        )
        .child(icon_btn(ic::GEAR, "Settings", "settings", move || w.page.with(|p| p == &Some(Page::Settings)), move || w.show_page(Page::Settings)))
}
