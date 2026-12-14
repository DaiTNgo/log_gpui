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
//!
//! Work that takes longer than a job (a file read, a Device connecting, a
//! Terminal Command running) goes through [`UiHandle::on_ui_until`]: the job
//! starts it and leaves an effect that answers once it is done (design,
//! decision 7). [`UI_TIMEOUT`] bounds only the job; the caller's own timeout
//! bounds the wait, and past it the work goes on.

use crate::state::Ws;
use nsh_core::element::reactive::create_root;
use nsh_core::prelude::*;
use std::cell::RefCell;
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
    /// The work [`UiHandle::on_ui_until`] started was not done within the
    /// caller's timeout. It goes on: nothing was cancelled.
    StillRunning,
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            BridgeError::Stopped => "the app's MCP bridge is stopped",
            BridgeError::Timeout => "the app's UI did not answer in time",
            BridgeError::Panicked => "the job failed in the app's UI",
            BridgeError::StillRunning => {
                "still running in the app: it was not cancelled; ask again later or wait longer"
            }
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
    waits: Waits,
}

/// The roots of the [`UiHandle::on_ui_until`] effects still waiting: they go
/// with the bridge (their callers get [`BridgeError::Stopped`]). A `Copy`
/// handle the tokio side carries but only jobs (on the UI thread) open.
type Waits = Stored<Vec<Owner>>;

/// The tokio side: sends jobs to the UI thread. `Clone + Send + Sync`.
pub struct UiHandle<C: Copy + 'static> {
    tx: async_channel::Sender<Job<C>>,
    waits: Waits,
}

impl<C: Copy + 'static> Clone for UiHandle<C> {
    fn clone(&self) -> Self {
        UiHandle { tx: self.tx.clone(), waits: self.waits }
    }
}

/// The app's bridge: jobs get the window's [`Ws`].
pub(crate) type WsBridge = Bridge<Ws>;
/// The app's sender of jobs, for the server's handlers.
pub(crate) type WsHandle = UiHandle<Ws>;

/// Starts the bridge for the window: its task runs under the window's owner.
/// Call on the UI thread. (Crate-only: `Ws` is not public.)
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
    Bridge { tx, task: Some(task), waits: stored(Vec::new()) }
}

impl<C: Copy + 'static> Bridge<C> {
    /// A sender of jobs, for the server's handlers.
    pub fn handle(&self) -> UiHandle<C> {
        UiHandle { tx: self.tx.clone(), waits: self.waits }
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
        // The effects still waiting go: their replies drop, so their callers
        // get `Stopped` rather than waiting out their timeout. Dropped as the
        // thread ends (a bridge kept in a thread local), the reactive runtime
        // is already gone, and its effects with it: nsh panics on any touch
        // then, which a thread local's drop turns into an abort.
        let waits = self.waits;
        let _ = std::panic::catch_unwind(AssertUnwindSafe(move || {
            for owner in waits.try_with(std::mem::take).unwrap_or_default() {
                owner.dispose();
            }
        }));
    }
}

/// The root of an [`UiHandle::on_ui_until`] effect, while its caller waits:
/// dropped (answered, timed out, the caller gone), it lets the effect go in a
/// job of its own, outside the effect's run. Nothing when the bridge is
/// stopped: dropping the bridge let it go already.
///
/// A job that took past [`UI_TIMEOUT`] still makes its effect, which no
/// `Waiting` holds: its next run sees its reply closed and reads nothing,
/// so it runs no more; it goes with the bridge.
struct Waiting<C: Copy + 'static> {
    tx: async_channel::Sender<Job<C>>,
    waits: Waits,
    owner: Owner,
}

impl<C: Copy + 'static> Drop for Waiting<C> {
    fn drop(&mut self) {
        let (waits, owner) = (self.waits, self.owner);
        let _ = self.tx.try_send(Box::new(move |_| {
            waits.try_with(|v| v.retain(|o| *o != owner));
            owner.dispose();
        }));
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

    /// Starts work on the UI thread and waits until it is done: runs `start`
    /// with the context ([`Ws`]) as a job (bounded by [`UI_TIMEOUT`], as
    /// [`UiHandle::on_ui`]), then leaves an effect that runs `done` with the
    /// context and what `start` gave, now and again whenever a signal `done`
    /// read changes. The first `Some` is the answer.
    ///
    /// `timeout` bounds the wait for `done`, not the job: past it the call
    /// gives [`BridgeError::StillRunning`]. The effect goes then (as it does
    /// once answered, or when the caller stops waiting); the work `start`
    /// began is not cancelled.
    ///
    /// `done` sees the outcome as signals show it: a file read finished
    /// (`loaded`), a Device connected, a command has an exit code. A failure
    /// is an answer too: `done` gives `Some(Err(..))` for it, so the caller
    /// does not wait out its timeout. `done` runs at once, so work already
    /// done (or refused by `start`) answers without waiting. A panic in
    /// `start` or `done` gives [`BridgeError::Panicked`]; the bridge stopping
    /// (the window going) while waiting gives [`BridgeError::Stopped`].
    pub async fn on_ui_until<S: 'static, T: Send + 'static>(
        &self,
        start: impl FnOnce(C) -> S + Send + 'static,
        done: impl Fn(C, &S) -> Option<T> + Send + 'static,
        timeout: Duration,
    ) -> Result<T, BridgeError> {
        let (reply, answer) = oneshot::channel::<std::thread::Result<T>>();
        let waits = self.waits;
        let owner = self
            .on_ui(move |cx| {
                // Its own root: the effect goes when the caller is done with
                // it ([`Waiting`]) or with the bridge, whichever is first.
                let (owner, ()) = create_root(move || {
                    let s = start(cx);
                    let reply = RefCell::new(Some(reply));
                    effect(move || {
                        // Answered, or the caller stopped waiting: the
                        // effect is let go by `Waiting`; read nothing more.
                        if reply.borrow().as_ref().is_none_or(|r| r.is_closed()) {
                            return;
                        }
                        let answer = match std::panic::catch_unwind(AssertUnwindSafe(|| done(cx, &s))) {
                            Ok(None) => return,
                            Ok(Some(v)) => Ok(v),
                            Err(panic) => Err(panic),
                        };
                        if let Some(r) = reply.borrow_mut().take() {
                            let _ = r.send(answer);
                        }
                    });
                });
                waits.try_with(|v| v.push(owner));
                owner
            })
            .await?;
        // From here the effect goes whatever happens to this future.
        let _waiting = Waiting { tx: self.tx.clone(), waits, owner };
        match tokio::time::timeout(timeout, answer).await {
            Err(_) => Err(BridgeError::StillRunning),
            Ok(Err(_)) => Err(BridgeError::Stopped),
            Ok(Ok(Err(_))) => Err(BridgeError::Panicked),
            Ok(Ok(Ok(v))) => Ok(v),
        }
    }

    /// Runs `job` on the UI thread when its turn comes, waiting for nothing
    /// (from a `Drop`, which cannot wait: a call's end). Nothing once the
    /// bridge is stopped; a panicking job is caught.
    pub fn post(&self, job: impl FnOnce(C) + Send + 'static) {
        let _ = self.tx.try_send(Box::new(move |cx| {
            let _ = std::panic::catch_unwind(AssertUnwindSafe(|| job(cx)));
        }));
    }

    /// Whether the bridge was stopped.
    pub fn is_stopped(&self) -> bool {
        self.tx.is_closed()
    }
}
