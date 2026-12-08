//! Logic: the Index Cache of local files (openspec change
//! `persist-line-index`). A file read and worth it has its Line Index, Meta
//! Table and Filter Index written to disk; opening it again takes them
//! instead of Indexing and reads only what was written since. The caches of
//! files no Log Space holds any more are dropped, as is any not opened for
//! two weeks; the folder stays within its limit.

use super::AppModel;
use crate::index::cache::{self, IndexCache, REWRITE_GROWTH};
use crate::index::indexing::IndexOptions;
use crate::ui_model::ports::SourcesPort;
use crate::ui_model::workspace::loading::CacheUse;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

impl AppModel {
    /// The folder of the Index Cache, beside the app's other state.
    pub fn index_cache_root(&self) -> PathBuf {
        let base = self.sources.remote.picker_state_path.parent().map(Path::to_path_buf).unwrap_or_default();
        cache::root_in(&base)
    }

    /// The Index Cache, unless the user turned it off.
    pub fn index_cache(&self) -> Option<IndexCache> {
        let state = &self.workspace.workspace_state;
        state.index_cache.then(|| IndexCache::new(self.index_cache_root(), state.index_cache_limit_mb))
    }

    /// How a read of `path` with `options` uses the Index Cache; `keep` are
    /// the files read with it, whose caches stay whatever the limit.
    pub fn cache_use(&self, options: &IndexOptions, keep: Vec<String>) -> Option<CacheUse> {
        Some(CacheUse { cache: self.index_cache()?, key: cache::content_key(options), keep })
    }

    /// The paths an Index Cache may be kept for: the local files of every
    /// Log Space, and the unpacked Archive Entries still there.
    fn index_cache_paths_in_use(&self) -> HashSet<String> {
        let mut paths = HashSet::new();
        for project in &self.workspace.workspace_state.projects {
            for space in &project.log_spaces {
                for file in space.files.iter().filter(|f| f.entry.is_none() && f.remote.is_none()) {
                    if let Some(path) = &file.path {
                        paths.insert(path.clone());
                    }
                }
            }
        }
        paths
    }

    /// Drop the caches of files no Log Space holds, and those not opened
    /// for long. Unpacked Archive Entries keep theirs while they are there:
    /// the archive cache drops them with the Archive.
    pub fn drop_unused_index_caches(&self) {
        let Some(cache) = self.index_cache() else { return };
        let paths = self.index_cache_paths_in_use();
        let archives = self.archive_cache_root();
        cache.sweep(|path| paths.contains(path) || (Path::new(path).starts_with(&archives) && Path::new(path).exists()));
    }

    /// `file_id` is let go: when it was written on by more than a tenth of
    /// what its cache holds since, its cache is written again, in the
    /// background, so opening it next time reads little.
    pub fn release_index_cache(&mut self, file_id: &str) {
        let Some((path, key)) = self.workspace.cached_reads.remove(file_id) else { return };
        let Some(cache) = self.index_cache() else { return };
        let Some(file) = self.workspace.parsed_files.get(file_id).and_then(|p| p.indexed.clone()) else { return };
        if file.indexed.outcome() != Some(crate::index::indexing::Outcome::Done) {
            return;
        }
        let lines = file.indexed.data.read_recursive().file.len();
        let grew = match cache.lines_of(&path) {
            Some(cached) => lines as f64 > cached as f64 * (1.0 + REWRITE_GROWTH),
            None => false,
        };
        if grew {
            crate::ui_model::workspace::loading::write_cache_in_background(&path, file.source.clone(), &file.indexed, CacheUse { cache, key, keep: vec![path.clone()] });
        }
    }

    /// Turn the Index Cache on or off and set its limit; turned off, every
    /// cache is removed.
    pub fn set_index_cache(&mut self, enabled: bool, limit_mb: u32) {
        let state = &mut self.workspace.workspace_state;
        let was = state.index_cache;
        state.index_cache = enabled;
        state.index_cache_limit_mb = limit_mb.max(64);
        if was && !enabled {
            IndexCache::new(self.index_cache_root(), 0).clear();
            self.workspace.cached_reads.clear();
        } else if let Some(cache) = self.index_cache() {
            let keep: Vec<String> = self.workspace.cached_reads.values().map(|(p, _)| p.clone()).collect();
            cache.keep_within_limit(&keep);
        }
    }
}
