//! Logic: the sidebar and its drawer, and which projects are expanded.

use super::AppView;
use gpui::{
    Context,
};

impl AppView {
    /// Left sidebar (Projects): `⌘B` / header toggle.
    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.model.workspace.sidebar_state.toggle();
        cx.notify();
    }

    /// Right context sidebar (View / Filter / Marker / Inspector).
    pub fn toggle_context_sidebar(&mut self, cx: &mut Context<Self>) {
        self.model.focus.context_sidebar.toggle();
        cx.notify();
    }

    pub fn toggle_project_expand(&mut self, project_id: &str, cx: &mut Context<Self>) {
        if self.model.workspace.expanded_projects.contains(project_id) {
            self.model.workspace.expanded_projects.remove(project_id);
        } else {
            self.model.workspace.expanded_projects.insert(project_id.to_string());
        }
        cx.notify();
    }

    /// Header action: collapse every project, or expand all when none is expanded.
    pub fn toggle_all_projects(&mut self, cx: &mut Context<Self>) {
        if self.model.workspace.expanded_projects.is_empty() {
            self.expand_all_projects(cx);
        } else {
            self.collapse_all_projects(cx);
        }
    }

    pub fn collapse_all_projects(&mut self, cx: &mut Context<Self>) {
        self.model.workspace.expanded_projects.clear();
        cx.notify();
    }

    pub fn expand_all_projects(&mut self, cx: &mut Context<Self>) {
        for project in &self.model.workspace.workspace_state.projects {
            self.model.workspace.expanded_projects.insert(project.id.clone());
        }
        cx.notify();
    }

    pub fn start_resizing_drawer(&mut self, cx: &mut Context<Self>) {
        self.model.workspace.sidebar_state.is_resizing = true;
        cx.notify();
    }

    pub fn update_drawer_resize(&mut self, current_x: gpui::Pixels, cx: &mut Context<Self>) {
        self.model.workspace.sidebar_state.set_width(f32::from(current_x));
        cx.notify();
    }

    pub fn finish_resizing_drawer(&mut self, cx: &mut Context<Self>) {
        self.model.workspace.sidebar_state.is_resizing = false;
        cx.notify();
    }

    pub fn reset_drawer_width(&mut self, cx: &mut Context<Self>) {
        self.model.workspace.sidebar_state.reset_width();
        cx.notify();
    }
}
