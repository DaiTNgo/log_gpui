//! The center of a tab that is not a Log Space: Settings, a Log Format's
//! editor, or a Device. Each arm is the entry point of that screen's module.

use crate::state::*;
use nsh_core::prelude::*;

pub fn page_view(w: Ws, p: Page) -> View {
    match p {
        Page::Settings => crate::settings::settings_page(w),
        Page::LogFormat(n) => crate::log_format_ui::format_page(w, n),
        Page::Device(n) => crate::devices::tab::center(w, n),
    }
}
