//! The title bar (the system's is hidden; its traffic lights sit on the left).

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;
use nsh_core::element::desktop::title_bar;

/// The Project's name: the folder that holds `.logviewer/` at or above the
/// shown Log Space's first file on this Mac, else the folder the app was
/// started in.
pub fn project_name(first_file: Option<&std::path::Path>) -> String {
    let named = |d: &std::path::Path| d.file_name().map(|n| n.to_string_lossy().into_owned());
    if let Some(dir) = first_file.and_then(|f| f.parent()).filter(|d| d.is_absolute()) {
        if let Some(root) = dir.ancestors().find(|d| d.join(".logviewer").is_dir()) {
            if let Some(n) = named(root) {
                return n;
            }
        }
    }
    std::env::current_dir().ok().and_then(|d| named(&d)).unwrap_or_else(|| "Project".to_string())
}

pub fn title(w: Ws) -> View {
    let space_name = move || w.space_name();
    let project = computed(move || {
        let first = w.file.with(|f| f.as_ref().and_then(|f| f.space.files.first().map(|x| x.path.clone())));
        project_name(first.as_deref())
    });
    view()
        .h(px(34.0))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .pl(move || px(title_bar().left.0.max(0.0) + 12.0))
        .pr(px(8.0))
        .bg(rgb(pal::CHROME.get()))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("titlebar")
        .window_drag(true)
        .child(view().px(px(8.0)).py(px(3.0)).rounded(px(5.0)).hover(|s| s.bg(rgb(pal::HOVER.get()))).label("Project").test_id("project").child(ui(move || SharedString::from(project.get())).text_size(px(13.0)).font_weight(FontWeight(600))))
        // The shown Log Space, once there is one: the start page has none to name.
        .child(when(move || w.file.with(|f| f.is_some()), move || view().flex_row().items_center().gap(px(4.0)).child(ui("/").text_color(rgb(pal::GHOST.get()))).child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(5.0))
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .child(ui(move || SharedString::from(space_name())).text_size(px(13.0)).text_color(rgb(pal::FG2.get())).test_id("space"))
                .child(ui(move || SharedString::from(if crate::live::shown(w).is_some() { "live" } else { "static" })).text_size(px(11.0)).text_color(rgb(pal::MUTED.get()))),
        )))
        .child(spacer())
        .child(
            view()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(5.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(pal::HOVER.get())))
                .label("Command Palette")
                .test_id("palette-button")
                .on_press(move || crate::palette_ui::open(w))
                .child(mono("⌘K").text_color(rgb(pal::MUTED.get()))),
        )
        .child(icon_btn(ic::GEAR, "Settings", "settings", move || w.page.with(|p| p == &Some(Page::Settings)), move || w.show_page(Page::Settings)))
}
