//! The MCP Server's way onto the UI thread (design, decision 3; task 1.1).
//!
//! A tool's handler runs on tokio and cannot touch [`Ws`], which lives on the
//! UI (engine) thread. It sends a job through an `async_channel`; a task on
//! the UI thread, started by [`start`], awaits the channel and runs each job
//! with the window's `Ws`, replying through a `tokio::sync::oneshot`.
//!
//! The task awaits `recv()` instead of polling with `try_recv` on a
//! `set_interval`: nsh's executor is woken from any thread (a task's waker
//! notifies the engine loop, `nsh_core::element::task`), so a job runs as soon
//! as the UI thread is free, with no tick to wait for (~0.1 ms against ~half a
//! tick; `tests/mcp_bridge.rs` measures both, see `NOTES.md`).
//!
//! Jobs must be short: read signals, take an `Arc<Space>`, run a Command.
//! Reading rows and scanning go to `spawn_blocking` with what the job returned.

use crate::state::Ws;
use nsh_core::prelude::*;
use std::panic::AssertUnwindSafe;
use std::time::Duration;
use tokio::sync::oneshot;

/// How long [`UiHandle::on_ui`] waits for the UI thread.
pub const UI_TIMEOUT: Duration = Duration::from_secs(5);

/// A job for the UI thread, given the context there (the window's `Ws`).
type Job<C> = Box<dyn FnOnce(C) + Send>;

/// Why a job did not give its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeError {
    /// The bridge was stopped (the server turned off, the window went).
    Stopped,
    /// The UI thread did not answer within the timeout.
    Timeout,
    /// The job panicked on the UI thread (the UI goes on).
    Panicked,
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            BridgeError::Stopped => "the app's MCP bridge is stopped",
            BridgeError::Timeout => "the app's UI did not answer in time",
            BridgeError::Panicked => "the job failed in the app's UI",
        })
    }
}

impl std::error::Error for BridgeError {}

/// The UI side: the task that runs jobs. UI-thread only (not `Send`); it runs
/// while this lives. Dropping it (or [`Bridge::stop`]) ends the task and
/// closes the channel, so waiting and later [`UiHandle::on_ui`] calls get
/// [`BridgeError::Stopped`].
pub struct Bridge<C: Copy + 'static> {
    tx: async_channel::Sender<Job<C>>,
    task: Option<Spawned<()>>,
}

/// The tokio side: sends jobs to the UI thread. `Clone + Send + Sync`.
pub struct UiHandle<C: Copy + 'static> {
    tx: async_channel::Sender<Job<C>>,
}

impl<C: Copy + 'static> Clone for UiHandle<C> {
    fn clone(&self) -> Self {
        UiHandle { tx: self.tx.clone() }
    }
}

// Used by the server (task 2.3), not yet.
#[allow(dead_code)]
/// The app's bridge: jobs get the window's [`Ws`].
pub(crate) type WsBridge = Bridge<Ws>;
#[allow(dead_code)]
/// The app's sender of jobs, for the server's handlers.
pub(crate) type WsHandle = UiHandle<Ws>;

/// Starts the bridge for the window: its task runs under the window's owner.
/// Call on the UI thread. (Crate-only: `Ws` is not public.)
#[allow(dead_code)]
pub(crate) fn start(w: Ws) -> WsBridge {
    w.root.run(|| start_with(w))
}

/// Starts a bridge whose jobs get `cx`, under the current owner (the task
/// ends with it too). Call on the UI thread. [`start`] is this with the
/// window's `Ws`; tests give their own context.
pub fn start_with<C: Copy + 'static>(cx: C) -> Bridge<C> {
    let (tx, rx) = async_channel::unbounded::<Job<C>>();
    let task = spawn(async move {
        while let Ok(job) = rx.recv().await {
            job(cx);
        }
    });
    Bridge { tx, task: Some(task) }
}

impl<C: Copy + 'static> Bridge<C> {
    /// A sender of jobs, for the server's handlers.
    pub fn handle(&self) -> UiHandle<C> {
        UiHandle { tx: self.tx.clone() }
    }

    /// Ends the task now (as dropping does).
    pub fn stop(self) {}
}

impl<C: Copy + 'static> Drop for Bridge<C> {
    fn drop(&mut self) {
        self.tx.close();
        if let Some(task) = self.task.take() {
            task.cancel();
        }
    }
}

impl<C: Copy + 'static> UiHandle<C> {
    /// Runs `job` on the UI thread with the context ([`Ws`]) and gives its
    /// result, waiting [`UI_TIMEOUT`] at most. A job whose caller stopped
    /// waiting (timed out, client gone) is skipped when its turn comes.
    pub async fn on_ui<T: Send + 'static>(
        &self,
        job: impl FnOnce(C) -> T + Send + 'static,
    ) -> Result<T, BridgeError> {
        self.on_ui_within(UI_TIMEOUT, job).await
    }

    /// [`UiHandle::on_ui`] with its own timeout.
    pub async fn on_ui_within<T: Send + 'static>(
        &self,
        timeout: Duration,
        job: impl FnOnce(C) -> T + Send + 'static,
    ) -> Result<T, BridgeError> {
        let (reply, answer) = oneshot::channel::<std::thread::Result<T>>();
        let job: Job<C> = Box::new(move |cx| {
            if reply.is_closed() {
                return;
            }
            // A panicking job must not end the task: the next job still runs.
            let _ = reply.send(std::panic::catch_unwind(AssertUnwindSafe(|| job(cx))));
        });
        self.tx.send(job).await.map_err(|_| BridgeError::Stopped)?;
        match tokio::time::timeout(timeout, answer).await {
            Err(_) => Err(BridgeError::Timeout),
            Ok(Err(_)) => Err(BridgeError::Stopped),
            Ok(Ok(Err(_))) => Err(BridgeError::Panicked),
            Ok(Ok(Ok(v))) => Ok(v),
        }
    }

    /// Whether the bridge was stopped.
    pub fn is_stopped(&self) -> bool {
        self.tx.is_closed()
    }
}
