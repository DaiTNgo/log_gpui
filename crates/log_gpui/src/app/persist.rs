//! Logic: saving the session (debounced) so Log Spaces, tabs, Filters and
//! Markers survive a restart.

use super::AppView;
use gpui::Context;
pub use log_core::ui_model::workspace::session::SAVE_DEBOUNCE;

impl AppView {
    /// Save the session after `SAVE_DEBOUNCE` without further changes.
    pub fn schedule_session_save(&mut self, cx: &mut Context<Self>) {
        if self.model.workspace.persistence.is_none() {
            return;
        }
        self.model.workspace.session_save_gen += 1;
        let generation = self.model.workspace.session_save_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DEBOUNCE).await;
            this.update(cx, |this, _cx| {
                if this.model.workspace.session_save_gen == generation {
                    this.save_session_now();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Write the session to disk now.
    pub fn save_session_now(&mut self) {
        self.persist_active_session();
        self.model.write_session();
    }
}
