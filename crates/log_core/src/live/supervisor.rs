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
pub(crate) enum Served {
    Closed,
    /// The connection dropped.
    Lost,
    /// The command was edited and runs on another Server: connect at once.
    Replaced,
    /// Cannot go on; the user must act.
    Stopped(SourceStatus),
}

/// How a place (a Server, an ADB device) is connected to: SSH through the
/// `RemoteHub`, ADB through the adb server.
pub(crate) trait Connector {
    type Session;
    /// A session to the place `id`. `interactive`: the user pressed Connect,
    /// so the place may ask questions.
    async fn session(&self, id: &str, interactive: bool) -> Result<Arc<Self::Session>, ConnectError>;
    /// The session was lost: forget it, unless another already replaced it.
    async fn drop_if_current(&self, id: &str, lost: &Arc<Self::Session>);
    /// How long failing goes on before waiting for the user; `None`: for as
    /// long as the source is open.
    fn give_up_after(&self) -> Option<Duration> {
        Some(GIVE_UP_AFTER)
    }
    /// The longest wait between two tries.
    fn backoff_max(&self) -> Duration {
        BACKOFF_MAX
    }
}

/// SSH: the app's `RemoteHub` and its Servers.
pub(crate) struct SshConnector<'a> {
    pub(crate) hub: &'a RemoteHub,
    pub(crate) servers: &'a Mutex<ServerStore>,
}

impl Connector for SshConnector<'_> {
    type Session = RemoteSession;

    async fn session(&self, id: &str, interactive: bool) -> Result<Arc<RemoteSession>, ConnectError> {
        let store = self.servers.lock().unwrap().clone();
        self.hub.session_with(&store, id, interactive).await
    }

    async fn drop_if_current(&self, id: &str, lost: &Arc<RemoteSession>) {
        // Only this Server's session: another Server's files read on, and a
        // session a sibling file on this Server already replaced stays.
        self.hub.drop_session_if_current(id, lost).await;
    }
}

/// A live source the supervisor keeps connected.
pub(crate) trait Supervised<S> {
    /// The place to connect to (an edited command may move to another).
    fn server_id(&self) -> &str;
    /// Lines were shown: a lost connection leaves a Break in them, and a
    /// failing connection says Reconnecting.
    fn shown(&self) -> bool;
    /// Serve a connected session until it ends. `was_down`: the connection
    /// was lost before this one.
    async fn serve(&mut self, session: &Arc<S>, was_down: bool) -> Served;
    /// Connecting failed in a way that is tried again.
    fn retrying(&mut self, _error: &ConnectError) {}
    /// Wait until the app says Reconnect. `false` when it closed the source.
    async fn wait_for_reconnect(&mut self) -> bool;
    /// Sleep while there is no connection; a Reconnect ends it early.
    /// `false` when the source was closed.
    async fn sleep(&mut self, duration: Duration) -> bool;
}

/// Keep `live` connected until it is closed.
pub(crate) async fn supervise<C: Connector>(conn: &C, events: &Outbox, live: &mut impl Supervised<C::Session>) {
    let mut backoff = BACKOFF_FIRST;
    let mut failing_since: Option<Instant> = None;
    // Only a press of Connect lets a Server ask Sign-in Prompts.
    let mut interactive = false;
    events.send(SourceEvent::Status(SourceStatus::Connecting)).await;
    loop {
        match conn.session(live.server_id(), interactive).await {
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
                        conn.drop_if_current(live.server_id(), &session).await;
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
                if conn.give_up_after().is_some_and(|limit| since.elapsed() > limit) {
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
        backoff = (backoff * 2).min(conn.backoff_max());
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
async fn wait_for_user<S>(live: &mut impl Supervised<S>, events: &Outbox, status: SourceStatus) -> bool {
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
pub(crate) async fn wait_for_command<T>(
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
