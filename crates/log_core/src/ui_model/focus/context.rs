//! The right context sidebar: the size of the sidebar and of the Inspector
//! under the splitter, which sections are folded, and what the Inspector
//! copies.

use super::State;
use crate::ui_model::viewport::Rect;
use crate::workspace::state::{CONTEXT_SIDEBAR_WIDTH, ContextSection, ContextSidebarLayout, InspectorMode};

/// A column of the line the Inspector shows.
#[derive(Debug, Clone, PartialEq)]
pub struct InspectorField {
    pub key: String,
    pub label: String,
    pub value: String,
}

/// The splitter above the Inspector was dragged to window height `y`; `body`
/// is where the sidebar's body is on screen.
pub fn drag_inspector_split(layout: &mut ContextSidebarLayout, body: Rect, y: f32) {
    let total = body.h;
    let bottom = body.y + total;
    layout.set_inspector_height(bottom - y, total);
}

/// The sidebar's left edge was dragged to window position `x`. False when the
/// body was not measured yet (nothing changed).
pub fn drag_context_width(layout: &mut ContextSidebarLayout, body: Rect, x: f32) -> bool {
    let right = body.right();
    if right <= 0.0 {
        return false;
    }
    layout.set_width(right - x);
    true
}

pub fn reset_context_width(layout: &mut ContextSidebarLayout) {
    layout.set_width(CONTEXT_SIDEBAR_WIDTH);
}

/// What copying the Inspector puts on the clipboard: the fields as
/// `name: value` lines, or the stored text of the line. `None` when there is
/// nothing to copy.
pub fn inspector_copy_text(mode: InspectorMode, fields: &[InspectorField], stored: Option<&str>) -> Option<String> {
    if mode == InspectorMode::Fields && !fields.is_empty() {
        Some(fields.iter().map(|f| format!("{}: {}", f.label, f.value)).collect::<Vec<_>>().join("\n"))
    } else {
        stored.map(str::to_string)
    }
}

/// The summary on the Filter section's header: `None` with no active
/// condition.
pub fn filter_summary(active: usize, paused: bool) -> Option<String> {
    match (active, paused) {
        (0, _) => None,
        (n, false) => Some(format!("{n} active")),
        (n, true) => Some(format!("{n} active · paused")),
    }
}

/// The summary on the Highlights section's header: how many rules, how many
/// of them on.
pub fn highlights_summary(rules: usize, on: usize) -> Option<String> {
    match (rules, on) {
        (0, _) => None,
        (n, on) if on == n => Some(if n == 1 { "1 rule".to_string() } else { format!("{n} rules") }),
        (n, on) => Some(format!("{on} of {n} on")),
    }
}

/// The summary on the Columns section's header; `total` counts the columns
/// listed, `more` the detected ones not listed.
pub fn columns_summary(shown: usize, total: usize, more: usize) -> Option<String> {
    (total > 0).then(|| format!("{shown} of {} shown", total + more))
}

impl State {
    pub fn toggle_context_section(&mut self, section: ContextSection) {
        self.context_sidebar.toggle_section(section);
    }

    /// Shortcut behaviour: collapse `section` when it is showing, otherwise
    /// open the sidebar with it expanded.
    pub fn toggle_or_reveal_context_section(&mut self, section: ContextSection, has_log_file_tab: bool) {
        let showing = self.context_sidebar.is_shown(has_log_file_tab) && !self.context_sidebar.is_collapsed(section);
        if showing {
            self.context_sidebar.toggle_section(section);
        } else {
            self.context_sidebar.reveal(section);
        }
    }

    /// Toolbar shortcut: open the sidebar with `section` expanded.
    pub fn reveal_context_section(&mut self, section: ContextSection) {
        self.context_sidebar.reveal(section);
    }
}
