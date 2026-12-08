//! The Index Cache of the app (`persist-line-index` section 5): what a read
//! takes from it, which caches go, and its setting. `TestApp` on the real
//! `AppModel`, its folder in the test's temp dir.

use log_core::index::BytesSource;
use log_core::index::indexing::{IndexOptions, Indexed, index_into};
use log_core::ui_model::AppModel;
use log_core::ui_model::testing::TestApp;
use log_core::workspace::log_space::{ImportSource, LogSpaceKind};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

type App = TestApp<AppModel>;

fn text(name: &str, lines: usize) -> String {
    (0..lines).map(|i| format!("2026-09-05 10:00:{:02} [INFO] [{name}] line {i}\n", i % 60)).collect()
}

fn log_file(app: &App, name: &str, lines: usize) -> String {
    let path = app.dir.path().join(name);
    std::fs::write(&path, text(name, lines)).unwrap();
    path.to_string_lossy().into_owned()
}

fn open_space(app: &mut App, paths: &[&str]) -> String {
    let sources: Vec<ImportSource> = paths.iter().map(|p| ImportSource::Disk(p.to_string())).collect();
    app.run(|m, cx| m.create_log_space("Space", LogSpaceKind::Static, &sources, cx));
    app.settle();
    let project = app.model.workspace.workspace_state.active_project().unwrap();
    project.log_spaces.last().unwrap().files[0].file_id.clone()
}

/// Write a cache of `path` holding the first `lines` lines of `name`'s text.
fn write_cache(app: &App, path: &str, name: &str, lines: usize) {
    let cache = app.model.index_cache().unwrap();
    let source = BytesSource::new(text(name, lines).into_bytes());
    let options = IndexOptions::default();
    let indexed = Indexed::default();
    index_into(&source, &options, &indexed, &AtomicBool::new(false));
    cache.write_indexed(path, &log_core::index::cache::content_key(&options), &source, &indexed, &[]).unwrap();
}

#[test]
fn the_cache_is_kept_beside_the_apps_state_and_reads_use_it() {
    let mut app = App::open();
    let path = log_file(&app, "a.log", 50);
    let id = open_space(&mut app, &[&path]);
    assert!(app.model.index_cache_root().starts_with(app.dir.path()));
    let (read, _) = app.model.workspace.cached_reads.get(&id).expect("read through the Index Cache");
    assert_eq!(read, &path);
}

#[test]
fn caches_of_files_no_log_space_holds_go() {
    let mut app = App::open();
    let (a, b) = (log_file(&app, "a.log", 50), log_file(&app, "b.log", 50));
    open_space(&mut app, &[&a]);
    write_cache(&app, &a, "a.log", 50);
    write_cache(&app, &b, "b.log", 50);
    app.model.drop_unused_index_caches();
    let cache = app.model.index_cache().unwrap();
    assert!(cache.lines_of(&a).is_some(), "a Log Space holds a.log");
    assert!(cache.lines_of(&b).is_none(), "none holds b.log");

    for project in &mut app.model.workspace.workspace_state.projects {
        project.log_spaces.clear();
    }
    app.model.drop_unused_index_caches();
    assert!(cache.lines_of(&a).is_none(), "its Log Space was deleted");
}

#[test]
fn turned_off_the_cache_is_removed_and_not_used() {
    let mut app = App::open();
    let a = log_file(&app, "a.log", 50);
    open_space(&mut app, &[&a]);
    write_cache(&app, &a, "a.log", 50);
    let root = app.model.index_cache_root();
    assert!(root.exists());
    app.model.set_index_cache(false, 1024);
    assert!(!root.exists());
    assert!(app.model.index_cache().is_none());
    assert!(app.model.workspace.cached_reads.is_empty());
    let b = log_file(&app, "b.log", 50);
    let id = open_space(&mut app, &[&b]);
    assert!(!app.model.workspace.cached_reads.contains_key(&id), "a read does not use it");
    app.model.set_index_cache(true, 256);
    assert_eq!(app.model.workspace.workspace_state.index_cache_limit_mb, 256);
    assert!(app.model.index_cache().is_some());
}

#[test]
fn a_file_let_go_after_it_grew_has_its_cache_written_again() {
    let mut app = App::open();
    let a = log_file(&app, "a.log", 200);
    let id = open_space(&mut app, &[&a]);
    // Its cache holds fewer lines than the file has now.
    write_cache(&app, &a, "a.log", 100);
    app.model.release_index_cache(&id);
    let cache = app.model.index_cache().unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    while cache.lines_of(&a) != Some(200) {
        assert!(Instant::now() < until, "the cache was not written again");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Let go once more without growing: nothing to write.
    assert!(!app.model.workspace.cached_reads.contains_key(&id));
}
