//! Logic: the Remote Cache of each Remote File and Remote Command. It moved
//! to `log_core::ui_model::app::remote_cache` (on `AppModel`); what is left
//! are the names the GPUI layer calls.

use super::AppView;
use std::path::PathBuf;

impl AppView {
    pub(crate) fn remote_cache_root(&self) -> PathBuf {
        self.model.remote_cache_root()
    }

    #[doc(hidden)]
    pub fn remote_cache_root_for_test(&self) -> PathBuf {
        self.model.remote_cache_root()
    }

    pub(crate) fn open_cached(&mut self, file_id: &str, name: &str, is_command: bool) -> std::io::Result<crate::space_view::ParsedFile> {
        self.model.open_cached(file_id, name, is_command)
    }

    pub(crate) fn refresh_cached_parsed(&mut self, file_id: &str) {
        self.model.refresh_cached_parsed(file_id)
    }

    pub(crate) fn close_cached(&mut self, file_id: &str) {
        self.model.close_cached(file_id)
    }

    pub(crate) fn close_all_cached(&mut self) {
        self.model.close_all_cached()
    }

    pub(crate) fn remote_cache_dirs_in_use(&self) -> std::collections::HashSet<PathBuf> {
        self.model.remote_cache_dirs_in_use()
    }

    pub(crate) fn drop_unused_remote_caches(&mut self) {
        self.model.drop_unused_remote_caches()
    }

    pub fn servers_in_open_tabs(&self) -> std::collections::HashSet<String> {
        self.model.servers_in_open_tabs()
    }

    pub(crate) fn release_servers_without_open_tabs(&mut self) {
        self.sync_shell_dialogs();
        self.model.release_servers_without_open_tabs()
    }

    pub(crate) fn remove_all_remote_caches(&mut self) {
        self.model.remove_all_remote_caches()
    }
}
