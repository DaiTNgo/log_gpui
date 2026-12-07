//! `AppModel` as a model `TestApp` can drive (feature `testing`): the
//! headless replacement of a GPUI context for the logic tests of the app.

use super::{AppModel, Cx};
use crate::remote::MemorySecrets;
use crate::ui_model::sources::RemoteUi;
use crate::ui_model::ports::*;
use crate::ui_model::testing::TestModel;
use crate::workspace::SessionPersistence;
use crate::workspace::log_space::{ImportSource, LogSpaceKind, scratch_dir_for};
use crate::workspace::scratch_store;
use std::path::{Path, PathBuf};
use std::sync::Arc;

impl AppModel {
    /// Create a Log Space in the active project and open it. The id of the
    /// space, or `None` when the project refused it (the notice says why).
    pub fn create_log_space(
        &mut self,
        name: &str,
        kind: LogSpaceKind,
        sources: &[ImportSource],
        cx: &mut Cx,
    ) -> Option<String> {
        self.persist_active_session();
        let mut skipped = Vec::new();
        let mut scratch_path: Option<PathBuf> = None;
        let space_id = {
            let project = self.active_project_mut()?;
            let space = match project.create_log_space(name, kind) {
                Ok(space) => space,
                Err(e) => {
                    self.workspace.notice = Some(e.message().to_string());
                    cx.notify();
                    return None;
                }
            };
            match kind {
                LogSpaceKind::Static | LogSpaceKind::Live => {
                    if let Ok(outcome) = space.add_imported_sources(sources) {
                        skipped = outcome.skipped;
                    }
                }
                LogSpaceKind::Scratch => {
                    let dir = scratch_dir_for(&space.id);
                    if let Ok(file) = space.new_scratch_file(&dir) {
                        scratch_path = file.path.as_deref().map(PathBuf::from);
                    }
                }
            }
            space.id.clone()
        };
        if let Some(path) = scratch_path {
            if let Err(e) = scratch_store::create_file(&path) {
                self.workspace.notice = Some(format!("Could not create {}: {e}", path.display()));
            }
        }
        if !skipped.is_empty() {
            self.workspace.notice = Some(format!("{} file(s) were already added", skipped.len()));
        }
        self.workspace.expanded_spaces.insert(space_id.clone());
        self.open_log_space_tab(&space_id, cx);
        Some(space_id)
    }
}

impl TestModel for AppModel {
    fn open(dir: &Path, cx: &mut Cx) -> Self {
        let remote = RemoteUi::with_paths(
            &dir.join("servers.json"),
            &dir.join("known_hosts.json"),
            Arc::new(MemorySecrets::default()),
        );
        let mut model = AppModel::new(Some(SessionPersistence::new(dir.join("session.json"))), remote);
        model.restore_active_session(cx);
        model
    }

    fn create_log_space(&mut self, name: &str, kind: LogSpaceKind, files: &[ImportSource], cx: &mut Cx) {
        AppModel::create_log_space(self, name, kind, files, cx);
    }

    fn set_warm_tab_budget_mb(&mut self, mb: usize) {
        self.workspace.workspace_state.warm_tab_budget_mb = mb as u32;
    }
}
