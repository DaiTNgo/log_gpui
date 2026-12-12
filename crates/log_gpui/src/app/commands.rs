//! Logic: running a Command, from the Command Palette or a Shortcut. The
//! same table, over the ports, is `SettingsPort::execute_command` on `AppModel`
//! (`app/model/settings.rs`); this one stays the live path until the join step.

use super::AppView;
use crate::density::Density;
use crate::keymap::Command;
use gpui::{Context, Window};

impl AppView {
    pub fn execute_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let palette_was_open = self.model.settings.is_palette_open;
        self.model.settings.is_palette_open = false;
        match command {
            Command::NextMatch => self.jump_next_match(cx),
            Command::PrevMatch => self.jump_prev_match(cx),
            Command::ToggleSidebar => self.toggle_sidebar(cx),
            Command::ToggleContextSidebar => self.toggle_context_sidebar(cx),
            Command::CloseTab => self.close_active_tab(cx),
            Command::CloseOtherTabs => {
                if let Some(idx) = self.active_project().and_then(|p| p.working_set.active_tab_index()) {
                    self.close_scope_at(crate::workspace::CloseScope::Others, idx, cx);
                }
            }
            Command::CommandPalette => {
                self.model.settings.is_palette_open = log_core::ui_model::settings::palette::is_open_after(command, palette_was_open);
                cx.notify();
            }
            Command::OpenSettings => crate::ui::settings::open_settings_dialog(cx.entity(), window, cx),
            Command::OpenKeymap => {
                self.model.settings.settings_section = crate::ui::settings::SettingsSection::Keymap;
                crate::ui::settings::open_settings_dialog(cx.entity(), window, cx);
            }
            Command::ToggleSearch => self.activate_search(window, cx),
            Command::ShowHighlights => self.toggle_or_reveal_context_section(crate::workspace::state::ContextSection::Highlights, cx),
            Command::ToggleFocusPane => self.toggle_focus_pane(cx),
            Command::MoveFocusToWindow => self.move_focus_to_window(window, cx),
            Command::ToggleFindFilter => self.toggle_find_filter(cx),
            Command::ToggleSearchHighlight => self.toggle_search_highlight(cx),
            Command::ColorSelection => self.open_bar_for_selection(window, cx),
            Command::ToggleValueColors => self.toggle_value_colors(cx),
            Command::ToggleSyntaxColor => self.toggle_syntax_color(cx),
            Command::ToggleHistogram => self.set_show_histogram(!self.model.workspace.workspace_state.show_histogram, cx),
            Command::ToggleMinimap => self.set_show_minimap(!self.model.settings.show_minimap, cx),
            Command::ToggleFilter => self.toggle_filter_builder(cx),
            Command::GoNextError => self.jump_to_next_error(cx),
            Command::GoPrevError => self.jump_to_prev_error(cx),
            Command::CopyFocusLines => self.copy_focus_pane_lines(cx),
            Command::SaveFocusLines => self.save_focus_pane_lines(cx),
            Command::ZoomIn => self.zoom_text(1, cx),
            Command::ZoomOut => self.zoom_text(-1, cx),
            Command::ResetZoom => self.set_text_zoom(0, cx),
            Command::GoNextMarker => self.jump_to_next_marker(cx),
            Command::GoPrevMarker => self.jump_to_prev_marker(cx),
            Command::GoToLine => self.open_go_to_line(window, cx),
            // Bookmark and Break navigation are log_nsh's (main-view-navigation); this app has none.
            Command::GoNextBookmark | Command::GoPrevBookmark | Command::GoNextBreak | Command::GoPrevBreak => {}
            Command::SetComfortable => {
                self.model.settings.density = Density::Comfortable;
                self.model.settings.column_layout.update_density(self.text_scale());
                cx.notify();
            }
            Command::SetCompact => {
                self.model.settings.density = Density::Compact;
                self.model.settings.column_layout.update_density(self.text_scale());
                cx.notify();
            }
            Command::SetUltraCompact => {
                self.model.settings.density = Density::UltraCompact;
                self.model.settings.column_layout.update_density(self.text_scale());
                cx.notify();
            }
            Command::ManageServers => self.open_servers_dialog(cx),
            Command::ToggleFollow => self.toggle_follow(cx),
            Command::TogglePause => self.toggle_pause(cx),
            Command::ClearFile => self.request_clear_current_file(cx),
            Command::OpenInFull => self.open_in_full_current(cx),
            Command::ToggleInspector => {
                self.toggle_or_reveal_context_section(crate::workspace::state::ContextSection::Inspector, cx);
            }
            // Pretty is the Inspector of log_nsh's: nothing here has it.
            Command::ToggleInspectorPretty => {}
            // Focus Find is log_nsh's Bottom View: nothing here has it.
            Command::FocusFind => {}
            // log_nsh's Search History; the gpui shell has none.
            Command::ShowSearchHistory | Command::ShowFindHistory => {}
            Command::LoadDemo => {
                self.load_demo(cx);
            }
            Command::NewLogSpace => {
                self.open_new_space_dialog(cx);
            }
            Command::ToggleRawParsed => {
                self.toggle_view_mode(cx);
            }
            Command::SaveScratch => {
                self.save_now(cx);
            }
            Command::UnpinAllColumns => {
                self.unpin_all_columns(cx);
            }
            Command::ToggleProjectSwitcher => {
                self.toggle_project_switcher(cx);
            }
        }
    }
}
