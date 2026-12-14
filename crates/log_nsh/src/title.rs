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

/// The widest a breadcrumb part (the Project's or the Log Space's name) gets
/// before it is cut with an ellipsis, so a long name never runs under ⌘K
/// (ticket 16, row 7). One of a kind: no other part names a Project.
const CRUMB_MAX_W: f32 = 240.0;

pub fn title(w: Ws) -> View {
    let space_name = move || w.space_name();
    let project = computed(move || {
        // The build, not the file: the first file is the same while a Live batch adds rows
        // (`project_name` asks the disk).
        w.build.get();
        let first = w.file.with_untracked(|f| f.as_ref().and_then(|f| f.space.files.first().map(|x| x.path.clone())));
        project_name(first.as_deref())
    });
    view()
        .h(px(size::TITLE_BAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .pl(move || px(title_bar().left.0.max(0.0) + sp::XL))
        .pr(px(sp::MD))
        .bg(rgb(pal::CHROME.get()))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("titlebar")
        .window_drag(true)
        .child(view().px(px(sp::MD)).py(px(sp::TINY)).rounded(px(radius::MD)).hover_bg().label("Project").test_id("project").child(ui(move || SharedString::from(project.get())).max_w(px(CRUMB_MAX_W)).truncate().text_size(px(font::LG)).font_weight(font::weight::semibold())))
        // The shown Log Space, once there is one: the start page has none to name.
        .child(when(move || w.file.with(|f| f.is_some()), move || view().flex_row().items_center().gap(px(sp::XS)).child(ui("/").text_color(rgb(pal::GHOST.get()))).child(
            view()
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                .px(px(sp::MD))
                .py(px(sp::TINY))
                .rounded(px(radius::MD))
                .hover_bg()
                .child(ui(move || SharedString::from(space_name())).max_w(px(CRUMB_MAX_W)).truncate().text_size(px(font::LG)).text_color(rgb(pal::FG2.get())).test_id("space"))
                .child(ui(move || SharedString::from(if crate::live::shown(w).is_some() { "live" } else { "static" })).text_size(px(font::CAP)).text_color(rgb(pal::MUTED.get()))),
        )))
        .child(spacer())
        .child(
            pressable()
                .px(px(sp::MD))
                .py(px(sp::TINY))
                .rounded(px(radius::MD))
                .label("Command Palette")
                .test_id("palette-button")
                .on_press(move || crate::palette_ui::open(w))
                .child(mono("⌘K").text_color(rgb(pal::MUTED.get()))),
        )
        .child(icon_btn(ic::GEAR, "Settings", "settings", move || w.page.with(|p| p == &Some(Page::Settings)), move || w.show_page(Page::Settings)))
}
