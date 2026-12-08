//! Logic: inline rename of a project, a Log Space or a scratch file in the sidebar.
//!
//! Only one row is renamed at a time. Enter (or losing focus) commits, Escape cancels.
//! What is renamed, and when the user is done, is `log_core::ui_model::workspace::rename`;
//! this holds the GPUI input that shows it.

use super::AppView;
use gpui::{AppContext as _, Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
pub use log_core::ui_model::workspace::rename::RenameTarget;
use log_core::ui_model::workspace::rename::{RenameOutcome, RenameState as RenameModel};
use log_core::ui_model::FieldEvent;

/// What the sidebar draws of the rename in progress: the row (`target`) and
/// the input that shows the text. The rename itself is
/// `model.workspace.renaming`; the input is `AppView::rename_gui`.
pub struct RenameState {
    pub target: RenameTarget,
    pub input: Entity<InputState>,
}

/// The GPUI input of the rename in progress.
pub struct RenameGui {
    pub input: Entity<InputState>,
    _subscription: Subscription,
}

impl AppView {
    /// Start renaming `target`, replacing its title with a focused, pre-selected input.
    pub fn begin_rename(
        &mut self,
        target: RenameTarget,
        current_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(current_name.clone()));
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        let subscription = cx.subscribe(&input, |this: &mut Self, _, event: &InputEvent, cx| {
            let event = match event {
                InputEvent::PressEnter { .. } => FieldEvent::PressEnter { shift: false },
                InputEvent::Focus => {
                    if let Some(state) = this.model.workspace.renaming.as_mut() {
                        state.focused();
                    }
                    return;
                }
                InputEvent::Blur => FieldEvent::Blur,
                _ => return,
            };
            let Some(mut model) = this.model.workspace.renaming.take() else { return };
            let Some(gui) = this.rename_gui.as_ref() else { return };
            let text = gui.input.read(cx).value().to_string();
            let len = text.len();
            model.field.edited(&text, len..len);
            let (kept, outcome) = model.field_event(event);
            // The input and its subscription stay while the rename goes on.
            match kept {
                Some(model) => this.model.workspace.renaming = Some(model),
                None => this.rename_gui = None,
            }
            this.apply_rename(outcome, cx);
        });
        self.model.workspace.renaming = Some(RenameModel::begin(target, current_name));
        self.rename_gui = Some(RenameGui { input, _subscription: subscription });
        cx.notify();
    }

    fn apply_rename(&mut self, outcome: RenameOutcome, cx: &mut Context<Self>) {
        let RenameOutcome::Commit { target, name } = outcome else { return };
        match &target {
            RenameTarget::Project { id } => self.rename_project(id, &name, cx),
            RenameTarget::LogSpace { project_id, space_id } => {
                self.rename_log_space(project_id, space_id, &name, cx)
            }
            RenameTarget::File { project_id, space_id, file_id } => {
                self.rename_scratch_file(project_id, space_id, file_id, &name, cx)
            }
        }
        cx.notify();
    }

    pub fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(mut model) = self.model.workspace.renaming.take() else {
            return;
        };
        let Some(gui) = self.rename_gui.take() else { return };
        let text = gui.input.read(cx).value().to_string();
        let len = text.len();
        model.field.edited(&text, len..len);
        self.apply_rename(model.commit(), cx);
    }

    pub fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        self.rename_gui = None;
        if self.model.workspace.renaming.take().is_some() {
            cx.notify();
        }
    }
}
