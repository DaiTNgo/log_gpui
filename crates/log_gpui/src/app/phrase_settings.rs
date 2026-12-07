//! Logic: the color of a Phrase of a Search (hue, color, preview). The
//! overrides and the preview are `log_core::ui_model::query::phrase`; what
//! follows a change is here.

use super::AppView;
use gpui::Context;
use log_core::ui_model::query::phrase;

impl AppView {
    /// Whether Search Matches are painted per Phrase (the Settings toggle).
    /// The Canvas, minimap, Focus Pane and Raw View read it here.
    pub fn phrase_colors(&self) -> bool {
        phrase::phrase_colors(&self.model.workspace.workspace_state)
    }

    /// Choose the hue of a Phrase (`None`: back to the generated color).
    pub fn set_phrase_hue(&mut self, key: &str, hue: Option<f32>, cx: &mut Context<Self>) {
        phrase::set_phrase_hue(&mut self.model.workspace.workspace_state, key, hue);
        self.phrase_colors_changed(cx);
    }

    /// Paint a Phrase in exactly this color (`0xRRGGBB`).
    pub fn set_phrase_rgb(&mut self, key: &str, rgb: u32, cx: &mut Context<Self>) {
        phrase::set_phrase_rgb(&mut self.model.workspace.workspace_state, key, rgb);
        self.phrase_colors_changed(cx);
    }

    fn phrase_colors_changed(&mut self, cx: &mut Context<Self>) {
        self.update_raw_highlights(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Show a color on a Phrase while the pointer is over it in the menu;
    /// `None` stops the preview.
    pub fn preview_phrase(&mut self, key: &str, preview: Option<crate::search_color::Preview>, cx: &mut Context<Self>) {
        phrase::preview_phrase(key, preview);
        self.update_raw_highlights(cx);
        cx.notify();
    }

    /// Close the color menu and drop any preview it was showing.
    pub fn close_phrase_menu(&mut self, cx: &mut Context<Self>) {
        self.phrase_menu = None;
        phrase::stop_phrase_preview();
        self.update_raw_highlights(cx);
        cx.notify();
    }

    pub fn set_phrase_colors(&mut self, on: bool, cx: &mut Context<Self>) {
        self.model.workspace.workspace_state.phrase_colors = on;
        self.update_raw_highlights(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }
}
