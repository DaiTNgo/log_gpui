//! What the app knows about the connection to each Server: state, latency,
//! reconnects and the last error. Counted from the start of the app and never
//! saved (L7: shown in the status bar's Connection Details only).

use std::time::{Duration, Instant, SystemTime};

/// How many latency measurements the average runs over.
const LATENCY_SAMPLES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ServerState {
    /// Never connected in this run, nothing wanted it yet.
    #[default]
    Idle,
    Connecting,
    Connected,
    /// Connecting again after a session was lost.
    Reconnecting,
    Disconnected,
    /// Waiting for the user (password, host key).
    Waiting,
    /// The agent is signing: waiting for a touch or an approval.
    WaitingForAgent,
}

#[derive(Debug, Clone, Default)]
pub struct ServerHealth {
    pub(crate) state: ServerState,
    pub(crate) connected_since: Option<Instant>,
    /// The latest measurement.
    pub latency: Option<Duration>,
    /// Average of the last `LATENCY_SAMPLES` measurements.
    latency_avg: Option<Duration>,
    /// New sessions after an earlier one was lost, in this run of the app.
    pub(crate) reconnects: u32,
    last_error: Option<(SystemTime, String)>,
    /// (interval, missed allowed) of the session now or last used.
    pub(crate) keepalive: (Duration, u32),
    /// Names of the Jump Servers, outermost first.
    pub(crate) hops: Vec<String>,
    /// A session was made at least once in this run.
    pub(crate) ever_connected: bool,
    samples: Vec<Duration>,
}

impl ServerHealth {
    pub(crate) fn record_latency(&mut self, round_trip: Duration) {
        self.latency = Some(round_trip);
        self.samples.push(round_trip);
        if self.samples.len() > LATENCY_SAMPLES {
            self.samples.remove(0);
        }
        let total: Duration = self.samples.iter().sum();
        self.latency_avg = Some(total / self.samples.len() as u32);
    }

    /// A session ended; its measurements no longer describe the connection.
    pub(crate) fn clear_session(&mut self) {
        self.connected_since = None;
        self.clear_samples();
    }

    pub(crate) fn clear_samples(&mut self) {
        self.latency = None;
        self.latency_avg = None;
        self.samples.clear();
    }

    pub(crate) fn record_error(&mut self, message: impl Into<String>) {
        self.last_error = Some((SystemTime::now(), message.into()));
    }
}

/// The health of every Server, written from the connection tasks and read by
/// the app.
#[derive(Clone)]
pub struct HealthBoard {
    map: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, ServerHealth>>>,
}

impl HealthBoard {
    pub(crate) fn new() -> Self {
        Self { map: Default::default() }
    }

    pub fn get(&self, server_id: &str) -> ServerHealth {
        self.map.lock().unwrap().get(server_id).cloned().unwrap_or_default()
    }

    pub(crate) fn update(&self, server_id: &str, change: impl FnOnce(&mut ServerHealth)) {
        change(self.map.lock().unwrap().entry(server_id.to_string()).or_default());
    }
}

impl Default for HealthBoard {
    fn default() -> Self {
        Self::new()
    }
}
