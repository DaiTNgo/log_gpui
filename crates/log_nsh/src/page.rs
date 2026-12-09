//! The center of a tab that is not a Log Space: Settings, a Log Format's
//! editor, or a Device. Each arm is the entry point of that screen's module.

use crate::kit::*;
use crate::state::*;
use nsh_core::prelude::*;

pub fn page_view(_w: Ws, p: Page) -> View {
    match p {
        Page::Settings => crate::settings::settings_page(_w),
        Page::LogFormat(n) => crate::log_format_ui::format_page(_w, n),
        Page::Device(n) => placeholder(&format!("Device · {n}")),
    }
}

/// A page whose screen is not built yet.
fn placeholder(name: &str) -> View {
    view().flex_1().p(px(24.0)).bg(rgb(pal::BG)).test_id("page").child(ui(format!("{name} is not built yet.")).text_color(rgb(pal::MUTED)))
}
