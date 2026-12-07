//! Saving the session (debounced) so Log Spaces, tabs, Filters and Markers
//! survive a restart.

use crate::ui_model::Cx;
use crate::workspace::{SessionPersistence, WorkspaceState};
use std::time::Duration;

/// How long to wait after the last change before writing to disk.
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

/// Where the session goes and which request to save is the latest.
#[derive(Debug, Default)]
pub struct SessionSaver {
    /// `None` keeps the app from touching disk.
    persistence: Option<SessionPersistence>,
    generation: u64,
}

impl SessionSaver {
    pub fn new(persistence: Option<SessionPersistence>) -> Self {
        Self { persistence, generation: 0 }
    }

    pub fn persistence(&self) -> Option<&SessionPersistence> {
        self.persistence.as_ref()
    }

    /// A change was made. `Some(generation)` when the session is to be
    /// saved once `SAVE_DEBOUNCE` passes without another request, then `due`
    /// says whether this one is still the latest.
    pub fn request(&mut self) -> Option<u64> {
        self.persistence.as_ref()?;
        self.generation += 1;
        Some(self.generation)
    }

    /// Whether `generation` (from `request`) is the latest request.
    pub fn due(&self, generation: u64) -> bool {
        self.generation == generation
    }

    /// Write `state` to disk now.
    pub fn save(&self, state: &WorkspaceState) {
        if let Some(persistence) = &self.persistence {
            if let Err(e) = persistence.save(state) {
                eprintln!("Failed to save session: {e}");
            }
        }
    }
}

/// A model that saves its session: `schedule_session_save` needs to reach the
/// saver and to write the session out.
pub trait SessionHost: Sized + 'static {
    fn session_saver(&mut self) -> &mut SessionSaver;
    /// Put the live state in the active tab's session, then write it.
    fn save_session_now(&mut self);
}

/// Save the session after `SAVE_DEBOUNCE` without further requests.
pub fn schedule_session_save<M: SessionHost>(model: &mut M, cx: &mut Cx<M>) {
    let Some(generation) = model.session_saver().request() else { return };
    cx.after(SAVE_DEBOUNCE, move |m: &mut M, _| {
        if m.session_saver().due(generation) {
            m.save_session_now();
        }
    })
    .detach();
}
