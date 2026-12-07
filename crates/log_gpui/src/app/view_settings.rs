//! Logic: density, zoom, theme, view toggles and column layout (the sidebar
//! and drawer are in `sidebar_settings`, Phrase colors in `phrase_settings`).

use crate::theme::AppThemeExt as _;
use super::AppView;
use crate::density::Density;
use gpui::{
    Context,
};

impl AppView {

    /// The size the log text is drawn at.
    pub fn text_scale(&self) -> crate::density::TextScale {
        crate::density::TextScale::new(self.model.settings.density, self.model.settings.text_zoom)
    }

    /// Make the log text larger (`steps` > 0) or smaller, within bounds.
    pub fn zoom_text(&mut self, steps: i8, cx: &mut Context<Self>) {
        self.set_text_zoom(self.model.settings.text_zoom.saturating_add(steps), cx);
    }

    pub fn set_text_zoom(&mut self, zoom: i8, cx: &mut Context<Self>) {
        let zoom = crate::density::TextScale::new(self.model.settings.density, zoom).zoom;
        if zoom == self.model.settings.text_zoom {
            return;
        }
        self.model.settings.text_zoom = zoom;
        self.model.workspace.workspace_state.text_zoom = zoom;
        self.model.settings.column_layout.update_density(self.text_scale());
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn set_density(&mut self, density: Density, cx: &mut Context<Self>) {
        self.model.settings.density = density;
        self.model.settings.column_layout.update_density(self.text_scale());
        self.model.workspace.workspace_state.density = density;
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: crate::theme::AppTheme, cx: &mut Context<Self>) {
        self.model.workspace.workspace_state.theme = theme;
        theme.apply(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn set_show_minimap(&mut self, show: bool, cx: &mut Context<Self>) {
        self.model.settings.show_minimap = show;
        self.model.workspace.workspace_state.show_minimap = show;
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Whether the Time Histogram shows above the list: for every view.
    pub fn set_show_histogram(&mut self, show: bool, cx: &mut Context<Self>) {
        self.model.workspace.workspace_state.show_histogram = show;
        self.schedule_session_save(cx);
        self.refresh_histogram(cx);
        cx.notify();
    }

    /// Search Highlight: whether the Focus Pane paints Search Matches. One
    /// setting for every Focus Tab and Focus Pane.
    pub fn set_show_search_highlight(&mut self, show: bool, cx: &mut Context<Self>) {
        self.model.workspace.workspace_state.show_search_highlight = show;
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn toggle_search_highlight(&mut self, cx: &mut Context<Self>) {
        let show = !self.model.workspace.workspace_state.show_search_highlight;
        self.set_show_search_highlight(show, cx);
    }

    /// Value Colors: whether identifier values get their color in the
    /// Parsed View and the Focus Pane. One app setting.
    pub fn set_show_value_colors(&mut self, show: bool, cx: &mut Context<Self>) {
        self.model.workspace.workspace_state.show_value_colors = show;
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn toggle_value_colors(&mut self, cx: &mut Context<Self>) {
        let show = !self.model.workspace.workspace_state.show_value_colors;
        self.set_show_value_colors(show, cx);
    }

    /// Syntax Color: whether log lines are painted per token. One setting for
    /// every tab.
    pub fn set_show_syntax_color(&mut self, show: bool, cx: &mut Context<Self>) {
        self.model.workspace.workspace_state.show_syntax_color = show;
        self.update_raw_highlights(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    pub fn toggle_syntax_color(&mut self, cx: &mut Context<Self>) {
        let show = !self.model.workspace.workspace_state.show_syntax_color;
        self.set_show_syntax_color(show, cx);
    }

    pub fn toggle_pin_column(&mut self, col: crate::column::PinnableColumn, cx: &mut Context<Self>) {
        self.model.settings.column_layout.toggle_pin(col);
        cx.notify();
    }

    pub fn unpin_all_columns(&mut self, cx: &mut Context<Self>) {
        self.model.settings.column_layout.unpin_all();
        cx.notify();
    }

    pub fn set_column_header_hovered(
        &mut self,
        col: crate::column::PinnableColumn,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        self.model.settings.column_layout.set_header_hovered(col, hovered);
        cx.notify();
    }

    pub fn set_column_toggle_hovered(
        &mut self,
        col: crate::column::PinnableColumn,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        self.model.settings.column_layout.set_toggle_hovered(col, hovered);
        cx.notify();
    }

    pub fn start_resizing_column(
        &mut self,
        col: crate::column::PinnableColumn,
        start_x: gpui::Pixels,
        cx: &mut Context<Self>,
    ) {
        self.model.settings.column_layout.start_resizing(col, f32::from(start_x));
        cx.notify();
    }

    pub fn update_column_resize(&mut self, current_x: gpui::Pixels, cx: &mut Context<Self>) {
        self.model.settings.column_layout.update_resizing(f32::from(current_x));
        cx.notify();
    }

    pub fn finish_resizing_column(&mut self, cx: &mut Context<Self>) {
        self.model.settings.column_layout.finish_resizing();
        cx.notify();
    }

    pub fn auto_fit_column(&mut self, col: crate::column::PinnableColumn, cx: &mut Context<Self>) {
        self.model.settings.column_layout.auto_fit(col, self.text_scale());
        cx.notify();
    }

}

impl AppView {
    /// Whether the focused tab is a Log Space (the Source Column applies).
    pub fn active_is_log_space(&self) -> bool {
        matches!(
            self.active_target(),
            Some(crate::workspace::working_set::TabTarget::LogSpace { .. })
        )
    }
}
