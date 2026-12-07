//! The color of a Phrase of a Search (hue, color, preview). Moved from
//! `log_gpui::app::phrase_settings`. The overrides live in the Workspace
//! State (saved with the session) and are handed to `search_color`, which
//! paints the Matches; what follows a change (the editors' paint, the
//! session save) is the caller's.

use crate::search_color::{self, Preview};
use crate::workspace::state::WorkspaceState;

/// Whether Search Matches are painted per Phrase (the Settings toggle).
pub fn phrase_colors(ws: &WorkspaceState) -> bool {
    ws.phrase_colors
}

/// Choose the hue of a Phrase (`None`: back to the generated color).
pub fn set_phrase_hue(ws: &mut WorkspaceState, key: &str, hue: Option<f32>) {
    ws.phrase_rgbs.remove(key);
    match hue {
        Some(h) => ws.phrase_hues.insert(key.to_string(), h),
        None => ws.phrase_hues.remove(key),
    };
    apply_phrase_colors(ws);
}

/// Paint a Phrase in exactly this color (`0xRRGGBB`).
pub fn set_phrase_rgb(ws: &mut WorkspaceState, key: &str, rgb: u32) {
    ws.phrase_hues.remove(key);
    ws.phrase_rgbs.insert(key.to_string(), rgb);
    apply_phrase_colors(ws);
}

/// Hand the overrides to `search_color` and stop any preview.
pub fn apply_phrase_colors(ws: &WorkspaceState) {
    search_color::set_hue_overrides(ws.phrase_hues.clone());
    search_color::set_rgb_overrides(ws.phrase_rgbs.clone());
    search_color::set_preview(None);
}

/// Show a color on a Phrase while the pointer is over it in the menu;
/// `None` stops the preview.
pub fn preview_phrase(key: &str, preview: Option<Preview>) {
    search_color::set_preview(preview.map(|p| (key.to_string(), p)));
}

/// Drop any preview the color menu was showing.
pub fn stop_phrase_preview() {
    search_color::set_preview(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hue_replaces_a_color_and_the_other_way_round() {
        let mut ws = WorkspaceState::default();
        set_phrase_rgb(&mut ws, "error", 0x112233);
        assert_eq!(ws.phrase_rgbs.get("error"), Some(&0x112233));
        set_phrase_hue(&mut ws, "error", Some(120.0));
        assert!(ws.phrase_rgbs.is_empty());
        assert_eq!(ws.phrase_hues.get("error"), Some(&120.0));
        set_phrase_hue(&mut ws, "error", None);
        assert!(ws.phrase_hues.is_empty());
        stop_phrase_preview();
    }
}
