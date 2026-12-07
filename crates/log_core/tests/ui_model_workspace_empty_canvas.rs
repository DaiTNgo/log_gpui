//! What the canvas shows instead of rows (from the old GPUI
//! `empty_canvas_test.rs`): the same assertions on `TestApp<AppModel>`.

use log_core::space_view::EmptyCanvas;
use log_core::ui_model::AppModel;
use log_core::ui_model::ports::OpenViewPort as _;
use log_core::ui_model::testing::{TestApp, sample_lines};
use log_core::workspace::log_space::{ImportSource, LogSpaceKind};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;

fn empty_canvas(app: &TestApp<AppModel>) -> Option<EmptyCanvas> {
    app.model.empty_canvas()
}

fn create_space(app: &mut TestApp<AppModel>, sources: &[ImportSource]) {
    app.run(|m, cx| {
        m.create_log_space("Test", LogSpaceKind::Static, sources, cx);
    });
}

#[test]
fn every_state_explains_itself() {
    for state in [
        EmptyCanvas::NoLogSpace,
        EmptyCanvas::NoFiles { can_add: true },
        EmptyCanvas::NoFiles { can_add: false },
        EmptyCanvas::LoadFailed { errors: vec!["app.log was not found".into()] },
    ] {
        assert!(!state.title().is_empty(), "{state:?}");
        assert!(!state.detail().is_empty(), "{state:?}");
    }
    assert!(EmptyCanvas::NoLogSpace.detail().contains("Log Space"));
    let failed = EmptyCanvas::LoadFailed { errors: vec!["a.log was not found".into(), "b.log was not found".into()] };
    assert!(failed.detail().contains("a.log") && failed.detail().contains("b.log"));
}

#[test]
fn nothing_open_shows_no_log_space() {
    let app = TestApp::<AppModel>::open();
    assert_eq!(empty_canvas(&app), Some(EmptyCanvas::NoLogSpace));
}

#[test]
fn log_space_without_files_offers_add_files() {
    let mut app = TestApp::<AppModel>::open();
    create_space(&mut app, &[]);
    assert_eq!(empty_canvas(&app), Some(EmptyCanvas::NoFiles { can_add: true }));
}

#[test]
fn log_space_with_lines_shows_rows() {
    let app = TestApp::<AppModel>::open_with_lines(&sample_lines(3));
    assert_eq!(empty_canvas(&app), None);
    assert_eq!(app.model.workspace.view.len(), 3);
}

#[cfg(unix)]
#[test]
fn unreadable_source_file_shows_its_error_on_the_canvas() {
    let mut app = TestApp::<AppModel>::open();
    let path = app.dir.path().join("locked.log");
    std::fs::write(&path, "2026-10-19 10:00:01 INFO hello\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&path).is_ok() {
        // Running as root: permissions don't stop reads, nothing to check.
        return;
    }
    create_space(&mut app, &[ImportSource::Disk(path.to_string_lossy().into_owned())]);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

    match empty_canvas(&app) {
        Some(EmptyCanvas::LoadFailed { errors }) => {
            assert_eq!(errors.len(), 1);
            assert!(errors[0].contains("locked.log"), "{errors:?}");
        }
        other => panic!("expected LoadFailed, got {other:?}"),
    }
    // The Notice bar still shows it too.
    assert!(app.model.workspace.notice.clone().is_some_and(|n| n.contains("locked.log")));
}
