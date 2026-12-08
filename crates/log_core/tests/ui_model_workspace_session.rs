//! The debounced save of the session (`ui_model::workspace::session`):
//! what `AppModel::schedule_session_save` and `AppView::schedule_session_save`
//! do, on a small model with a fake clock.
#![cfg(feature = "testing")]

use log_core::ui_model::testing::{TestApp, TestModel};
use log_core::ui_model::workspace::session::{SAVE_DEBOUNCE, SessionHost, SessionSaver, schedule_session_save};
use log_core::ui_model::Cx;
use log_core::workspace::log_space::{ImportSource, LogSpaceKind};
use log_core::workspace::project::ProjectColorAccent;
use log_core::workspace::{SessionPersistence, WorkspaceState};
use std::path::Path;
use std::time::Duration;

struct Saves {
    saver: SessionSaver,
    state: WorkspaceState,
    saved: usize,
}

impl Saves {
    fn with(persistence: Option<SessionPersistence>) -> Self {
        let mut state = WorkspaceState::new();
        state.create_project("Work", ProjectColorAccent::ALL[0]);
        Self { saver: SessionSaver::new(persistence), state, saved: 0 }
    }
}

impl SessionHost for Saves {
    fn session_saver(&mut self) -> &mut SessionSaver {
        &mut self.saver
    }

    fn save_session_now(&mut self) {
        self.saved += 1;
        self.saver.save(&self.state);
    }
}

impl TestModel for Saves {
    fn open(dir: &Path, _: &mut Cx<Self>) -> Self {
        Saves::with(Some(SessionPersistence::new(dir.join("saved-session.json"))))
    }
    fn create_log_space(&mut self, _: &str, _: LogSpaceKind, _: &[ImportSource], _: &mut Cx<Self>) {}
    fn set_warm_tab_budget_mb(&mut self, _: usize) {}
}

#[test]
fn the_session_is_written_once_the_debounce_passes() {
    let mut app = TestApp::<Saves>::open();
    let file = app.dir.path().join("saved-session.json");
    app.run(|m, cx| schedule_session_save(m, cx));
    assert!(!file.exists(), "nothing is written at once");
    app.advance(SAVE_DEBOUNCE - Duration::from_millis(1));
    assert_eq!(app.model.saved, 0);
    app.advance(Duration::from_millis(1));
    assert_eq!(app.model.saved, 1);
    let json = std::fs::read_to_string(&file).unwrap();
    assert!(json.contains("Work"), "{json}");
}

#[test]
fn changes_in_a_burst_are_one_write() {
    let mut app = TestApp::<Saves>::open();
    for _ in 0..3 {
        app.run(|m, cx| schedule_session_save(m, cx));
        app.advance(Duration::from_millis(200));
    }
    assert_eq!(app.model.saved, 0, "each change pushes the write back");
    app.advance(SAVE_DEBOUNCE);
    assert_eq!(app.model.saved, 1, "the stale timers write nothing");
}

#[test]
fn without_persistence_nothing_is_scheduled() {
    let mut app = TestApp::<Saves>::open();
    app.model = Saves::with(None);
    app.run(|m, cx| schedule_session_save(m, cx));
    assert_eq!(app.pending_timers(), 0);
    assert!(app.model.saver.request().is_none());
}

#[test]
fn only_the_latest_request_is_due() {
    let mut saver = SessionSaver::new(Some(SessionPersistence::new("unused.json".into())));
    let (first, second) = (saver.request().unwrap(), saver.request().unwrap());
    assert!(!saver.due(first));
    assert!(saver.due(second));
}
