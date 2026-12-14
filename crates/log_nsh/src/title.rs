//! The title bar (the system's is hidden; its window controls sit inside
//! it, the traffic lights on the left on macOS, the caption buttons on the
//! right on Windows).

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;
use nsh_core::element::desktop::title_bar;

/// The Project's name: the folder that holds `.logviewer/` at or above the
/// shown Log Space's first file; with no `.logviewer/` there, the first
/// file's own folder. With no file, the folder holding `.logviewer/` at or
/// above `cwd` (the app was started from a terminal inside a Project), else
/// "Project": a launcher's working folder (`C:\Windows\System32`, the
/// install folder, `$HOME`, `/`) names nothing (ticket nsh-platform-hardcodes 07).
pub fn project_name(first_file: Option<&std::path::Path>, cwd: Option<&std::path::Path>) -> String {
    use std::path::Path;
    let named = |d: &Path| d.file_name().map(|n| n.to_string_lossy().into_owned());
    let project_root = |d: &Path| d.ancestors().find(|a| a.join(".logviewer").is_dir()).and_then(named);
    if let Some(dir) = first_file.and_then(|f| f.parent()).filter(|d| d.is_absolute()) {
        if let Some(n) = project_root(dir).or_else(|| named(dir)) {
            return n;
        }
    }
    if first_file.is_none() {
        if let Some(n) = cwd.filter(|d| d.is_absolute()).and_then(project_root) {
            return n;
        }
    }
    "Project".to_string()
}

/// The widest a breadcrumb part (the Project's or the Log Space's name) gets
/// before it is cut with an ellipsis, so a long name never runs under ⌘K
/// (ticket 16, row 7). One of a kind: no other part names a Project.
const CRUMB_MAX_W: f32 = 240.0;

pub fn title(w: Ws) -> View {
    let space_name = move || w.space_name();
    let project = computed(move || {
        let first = w.file.with(|f| f.as_ref().and_then(|f| f.space.files.first().map(|x| x.path.clone())));
        let cwd = if first.is_none() { std::env::current_dir().ok() } else { None };
        project_name(first.as_deref(), cwd.as_deref())
    });
    view()
        .h(px(size::TITLE_BAR_H))
        .flex_none()
        .flex_row()
        .items_center()
        .gap(px(sp::XS))
        .pl(move || px(title_bar().left.0.max(0.0) + sp::XL))
        // The system's window controls on the right (Windows caption buttons, a
        // GNOME close button) sit inside this bar: kept clear, as `left` is.
        .pr(move || px(title_bar().right.0.max(0.0) + sp::MD))
        .bg(rgb(pal::CHROME.get()))
        .border_b(px(1.0))
        .border_color(rgb(pal::LINE.get()))
        .test_id("titlebar")
        .window_drag(true)
        .child(view().min_w(px(0.0)).px(px(sp::MD)).py(px(sp::TINY)).rounded(px(radius::MD)).hover_bg().label("Project").test_id("project").child(ui(move || SharedString::from(project.get())).min_w(px(0.0)).max_w(px(CRUMB_MAX_W)).truncate().text_size(px(font::LG)).font_weight(font::weight::semibold())))
        // The shown Log Space, once there is one: the start page has none to name.
        .child(when(move || w.file.with(|f| f.is_some()), move || view().min_w(px(0.0)).flex_row().items_center().gap(px(sp::XS)).child(ui("/").text_color(rgb(pal::GHOST.get()))).child(
            view()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(sp::SM))
                .px(px(sp::MD))
                .py(px(sp::TINY))
                .rounded(px(radius::MD))
                .hover_bg()
                .child(ui(move || SharedString::from(space_name())).min_w(px(0.0)).max_w(px(CRUMB_MAX_W)).truncate().text_size(px(font::LG)).text_color(rgb(pal::FG2.get())).test_id("space"))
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
                .child(mono(crate::palette_ui::key_label("mod+k")).text_color(rgb(pal::MUTED.get()))),
        )
        .child(icon_btn(ic::GEAR, "Settings", "settings", move || w.page.with(|p| p == &Some(Page::Settings)), move || w.show_page(Page::Settings)))
}

#[cfg(test)]
mod tests {
    use super::project_name;
    use std::path::{Path, PathBuf};

    /// A fresh folder in the temp dir: `<tag>/proj/.logviewer`, `<tag>/proj/logs`,
    /// `<tag>/loose/logs` and `<tag>/System32`.
    fn tree(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("log_nsh_title_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["proj/.logviewer", "proj/logs/deep", "loose/logs", "System32"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        root
    }

    #[test]
    fn a_file_under_logviewer_names_its_project() {
        let r = tree("under");
        assert_eq!(project_name(Some(&r.join("proj/logs/deep/app.log")), None), "proj");
        // The cwd does not matter once there is a file.
        assert_eq!(project_name(Some(&r.join("proj/logs/app.log")), Some(&r.join("System32"))), "proj");
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn a_file_with_no_logviewer_names_its_own_folder() {
        let r = tree("loose");
        assert_eq!(project_name(Some(&r.join("loose/logs/app.log")), None), "logs");
        // Not the launch folder, even when that one is a Project.
        assert_eq!(project_name(Some(&r.join("loose/logs/app.log")), Some(&r.join("proj"))), "logs");
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn no_file_and_a_cwd_in_a_project_names_that_project() {
        let r = tree("cwd_in");
        assert_eq!(project_name(None, Some(&r.join("proj"))), "proj");
        assert_eq!(project_name(None, Some(&r.join("proj/logs/deep"))), "proj");
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn no_file_and_a_launcher_cwd_is_the_placeholder() {
        let r = tree("cwd_out");
        // Started from the Start menu / Explorer / a .desktop launcher.
        assert_eq!(project_name(None, Some(&r.join("System32"))), "Project");
        assert_eq!(project_name(None, Some(&r.join("loose/logs"))), "Project");
        // Started from Finder / Dock: the cwd is the root.
        assert_eq!(project_name(None, Some(Path::new("/"))), "Project");
        assert_eq!(project_name(None, None), "Project");
        let _ = std::fs::remove_dir_all(&r);
    }
}
