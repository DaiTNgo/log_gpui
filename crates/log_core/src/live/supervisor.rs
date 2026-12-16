//! The reconnect supervisor of the Remote File and Remote Command live
//! sources: connect, serve the session, and when the connection is lost or
//! cannot be made, try again after a backoff of 1 s doubling up to 30 s. After
//! `GIVE_UP_AFTER` of failing it stops and waits for the user's Reconnect; so
//! does a failure the user must act on (a secret, a sign-in, an error).

use super::source::{BreakKind, Inbox, Outbox, SourceCommand, SourceEvent, SourceStatus};
use crate::remote::{ConnectError, RemoteHub, RemoteSession, ServerStore};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Reconnecting stops after this long and waits for the user.
const GIVE_UP_AFTER: Duration = Duration::from_secs(300);
/// First and longest wait before connecting again.
const BACKOFF_FIRST: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(30);

/// Why serving a session ended.
pub(super) enum Served {
    Closed,
    /// The connection dropped.
    Lost,
    /// The command was edited and runs on another Server: connect at once.
    Replaced,
    /// Cannot go on; the user must act.
    Stopped(SourceStatus),
}

/// A live source the supervisor keeps connected.
pub(super) trait Supervised {
    /// The Server to connect to (an edited command may move to another).
    fn server_id(&self) -> &str;
    /// Lines were shown: a lost connection leaves a Break in them, and a
    /// failing connection says Reconnecting.
    fn shown(&self) -> bool;
    /// Serve a connected session until it ends. `was_down`: the connection
    /// was lost before this one.
    async fn serve(&mut self, session: &Arc<RemoteSession>, was_down: bool) -> Served;
    /// Connecting failed in a way that is tried again.
    fn retrying(&mut self, _error: &ConnectError) {}
    /// Wait until the app says Reconnect. `false` when it closed the source.
    async fn wait_for_reconnect(&mut self) -> bool;
    /// Sleep while there is no connection; a Reconnect ends it early.
    /// `false` when the source was closed.
    async fn sleep(&mut self, duration: Duration) -> bool;
}

/// Keep `live` connected until it is closed.
pub(super) async fn supervise(
    hub: &RemoteHub,
    servers: &Mutex<ServerStore>,
    events: &Outbox,
    live: &mut impl Supervised,
) {
    let mut backoff = BACKOFF_FIRST;
    let mut failing_since: Option<Instant> = None;
    // Only a press of Connect lets a Server ask Sign-in Prompts.
    let mut interactive = false;
    events.send(SourceEvent::Status(SourceStatus::Connecting)).await;
    loop {
        let store = servers.lock().unwrap().clone();
        match hub.session_with(&store, live.server_id(), interactive).await {
            Ok(session) => {
                interactive = false;
                backoff = BACKOFF_FIRST;
                let was_down = failing_since.take().is_some();
                match live.serve(&session, was_down).await {
                    Served::Closed => return,
                    Served::Replaced => continue,
                    Served::Lost => {
                        if live.shown() {
                            events.send(SourceEvent::Break { kind: BreakKind::Disconnected }).await;
                        }
                        events.send(SourceEvent::Status(SourceStatus::Reconnecting)).await;
                        failing_since = Some(Instant::now());
                        // Only this Server's session: another Server's files read on, and a
                        // session a sibling file on this Server already replaced stays.
                        hub.drop_session_if_current(live.server_id(), &session).await;
                    }
                    Served::Stopped(status) => {
                        if !wait_for_user(live, events, status).await {
                            return;
                        }
                        interactive = true;
                    }
                }
            }
            Err(e) => {
                if let Some(status) = needs_user(&e) {
                    if !wait_for_user(live, events, status).await {
                        return;
                    }
                    interactive = true;
                    continue;
                }
                let since = *failing_since.get_or_insert_with(Instant::now);
                live.retrying(&e);
                if live.shown() {
                    events.send(SourceEvent::Status(SourceStatus::Reconnecting)).await;
                }
                if since.elapsed() > GIVE_UP_AFTER {
                    failing_since = None;
                    backoff = BACKOFF_FIRST;
                    if !wait_for_user(live, events, SourceStatus::Disconnected).await {
                        return;
                    }
                    interactive = true;
                    continue;
                }
            }
        }
        // Wait before the next try, still hearing the app.
        if !live.sleep(backoff).await {
            return;
        }
        backoff = (backoff * 2).min(BACKOFF_MAX);
    }
}

/// The status of a connect failure the user must act on; `None` for one
/// that is tried again.
fn needs_user(e: &ConnectError) -> Option<SourceStatus> {
    match e {
        ConnectError::NeedsSecret { .. } => Some(SourceStatus::NeedsSecret),
        ConnectError::AuthFailed { .. } => Some(SourceStatus::AuthFailed),
        ConnectError::SignInRequired { server_name, .. } => Some(SourceStatus::SignInRequired(server_name.clone())),
        ConnectError::Network(_) | ConnectError::Other(_) => None,
        other => Some(SourceStatus::Error(other.message())),
    }
}

/// Show `status`, wait for Reconnect, then say Connecting. `false` when the
/// source was closed.
async fn wait_for_user(live: &mut impl Supervised, events: &Outbox, status: SourceStatus) -> bool {
    events.send(SourceEvent::Status(status)).await;
    if !live.wait_for_reconnect().await {
        return false;
    }
    events.send(SourceEvent::Status(SourceStatus::Connecting)).await;
    true
}

/// Wait until `deadline` (for ever when `None`), giving each command to
/// `handle`; the first `Some` it returns ends the wait. `None` when the time
/// is up. A closed channel is a `Close`.
pub(super) async fn wait_for_command<T>(
    deadline: Option<tokio::time::Instant>,
    commands: &Inbox,
    mut handle: impl FnMut(SourceCommand) -> Option<T>,
) -> Option<T> {
    loop {
        let timer = async {
            match deadline {
                Some(d) => tokio::time::sleep_until(d).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = timer => return None,
            command = commands.recv() => {
                if let Some(out) = handle(command.unwrap_or(SourceCommand::Close)) {
                    return Some(out);
                }
            }
        }
    }
}
