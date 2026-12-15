//! `BrowserHub`: the one CDP connection of a Device Browser.
//!
//! - The tab list is live. `Target.setDiscoverTargets` reports tabs opening,
//!   closing and changing URL or title; `HubState` has the list and the state
//!   of the connection, and is watched with `subscribe`.
//! - A tab is read through a `TabStream`: `open_tab` attaches to it (a flat
//!   session on the same connection), turns on `Runtime` and `Log` in it, and
//!   asks for its iframes and dedicated workers (`Target.setAutoAttach`),
//!   whose events join the stream of the tab. Dropping the stream detaches.
//!   Nothing is turned on in tabs that are not read.
//! - The hub reconnects on its own when the connection drops, with the
//!   backoff of `live::supervisor` (1 s doubling to 30 s, give up after 5
//!   minutes and wait for `reconnect`). Streams stay open across it: they get
//!   `ConnectionLost`, then `Attached { reconnected: true }` when the tab is
//!   still there, or `Destroyed` when it is not (a browser that restarted has
//!   other tab ids: the reader finds its tab again by URL and opens a new
//!   stream).
//!
//! The hub runs on the tokio runtime it is spawned on (gpui cannot poll
//! tokio's I/O); `HubState` is a `tokio::sync::watch` and `TabStream` an
//! `async_channel`, which any executor can wait on.

use super::connection::{CdpConnection, CdpEvents};
use super::version::Endpoint;
use super::{CONSOLE_EVENTS, CdpError};
use async_channel::{Receiver, Sender};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::{mpsc, watch};

/// What kind of target a tab of the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKind {
    Page,
    ServiceWorker,
    SharedWorker,
}

impl TabKind {
    /// A service worker or a shared worker (listed apart from the pages).
    pub fn is_worker(self) -> bool {
        !matches!(self, TabKind::Page)
    }

    fn from_target_type(target_type: &str) -> Option<TabKind> {
        match target_type {
            "page" => Some(TabKind::Page),
            "service_worker" => Some(TabKind::ServiceWorker),
            "shared_worker" => Some(TabKind::SharedWorker),
            // Iframes and dedicated workers belong to a tab; the browser,
            // extension background pages, ... are not for reading.
            _ => None,
        }
    }
}

/// A tab (or a service or shared worker) of the browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabInfo {
    /// The `targetId`: lives as long as the tab does, and no longer than the
    /// browser process.
    pub target_id: String,
    pub kind: TabKind,
    /// The current URL.
    pub url: String,
    pub title: String,
}

/// The state of the connection of a hub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HubStatus {
    /// Connecting for the first time (or again after `reconnect`).
    Connecting,
    /// Connected; `browser` is `Chrome/120.0.6099.109`, ...
    Connected { browser: String },
    /// The browser is not reachable, or the connection dropped: trying again.
    Retrying { error: String },
    /// Stopped: the user must act (not a Chromium browser, ...) or the hub
    /// gave up. `reconnect` tries again.
    Failed { error: String },
}

/// What a hub knows: the connection and the tabs. Empty while not connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HubState {
    pub status: HubStatus,
    /// In the order the tabs were opened.
    pub tabs: Vec<TabInfo>,
}

/// Where an event of a `TabStream` was raised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventSource {
    /// The main frame of the tab.
    Tab,
    /// An iframe (out of process) or a dedicated worker of the tab.
    Child {
        target_id: String,
        /// `iframe` or `worker`.
        target_type: String,
        /// Its URL when it was attached.
        url: String,
    },
}

/// A console event of the browser, as it was sent.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsoleEvent {
    pub source: EventSource,
    /// One of `CONSOLE_EVENTS`: `Runtime.consoleAPICalled`,
    /// `Runtime.exceptionThrown`, `Log.entryAdded` or
    /// `Runtime.executionContextsCleared`.
    pub method: String,
    pub params: Value,
}

/// What a `TabStream` gives, in the order the browser said it.
#[derive(Debug, Clone, PartialEq)]
pub enum TabEvent {
    /// The tab is attached and its console is on: the first event, and again
    /// after each `ConnectionLost` (`reconnected`). `Runtime.enable` makes
    /// the browser send the messages it still holds: they follow.
    Attached {
        tab: TabInfo,
        reconnected: bool,
    },
    Console(ConsoleEvent),
    /// The URL or the title of the tab changed.
    InfoChanged(TabInfo),
    /// The tab was closed (or is not in the browser after a reconnect). The
    /// last event.
    Destroyed,
    /// The connection dropped; the hub is reconnecting.
    ConnectionLost,
    /// The tab could not be attached. The last event.
    Failed(String),
}

/// How a hub tries again.
#[derive(Debug, Clone)]
pub struct HubConfig {
    /// The wait after the first failure; doubled after each.
    pub backoff_first: Duration,
    pub backoff_max: Duration,
    /// Failing for this long stops the hub (`HubStatus::Failed`) until
    /// `reconnect`.
    pub give_up_after: Duration,
}

impl Default for HubConfig {
    fn default() -> Self {
        HubConfig {
            backoff_first: Duration::from_secs(1),
            backoff_max: Duration::from_secs(30),
            give_up_after: Duration::from_secs(300),
        }
    }
}

enum Request {
    Open {
        target_id: String,
        id: u64,
        events: Sender<TabEvent>,
    },
    Close {
        target_id: String,
        id: u64,
    },
    Reconnect,
    Shutdown,
}

struct Shared {
    endpoint: Endpoint,
    requests: mpsc::UnboundedSender<Request>,
    state: watch::Receiver<HubState>,
    next_stream: AtomicU64,
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = self.requests.send(Request::Shutdown);
    }
}

/// The connection of one Device Browser. Clone it freely: the connection
/// closes when the last clone is dropped.
#[derive(Clone)]
pub struct BrowserHub {
    shared: Arc<Shared>,
}

impl BrowserHub {
    /// Start connecting to the browser at `endpoint`, on the runtime of
    /// `handle`.
    pub fn spawn(handle: &tokio::runtime::Handle, endpoint: Endpoint) -> BrowserHub {
        Self::spawn_with(handle, endpoint, HubConfig::default())
    }

    pub fn spawn_with(handle: &tokio::runtime::Handle, endpoint: Endpoint, config: HubConfig) -> BrowserHub {
        let (requests, requests_rx) = mpsc::unbounded_channel();
        let (state_tx, state_rx) = watch::channel(HubState {
            status: HubStatus::Connecting,
            tabs: Vec::new(),
        });
        let actor = Actor {
            endpoint: endpoint.clone(),
            config,
            state: state_tx,
            requests: requests_rx,
            tabs: Vec::new(),
            streams: HashMap::new(),
            sessions: HashMap::new(),
        };
        handle.spawn(actor.run());
        BrowserHub {
            shared: Arc::new(Shared {
                endpoint,
                requests,
                state: state_rx,
                next_stream: AtomicU64::new(1),
            }),
        }
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.shared.endpoint
    }

    /// The connection and the tabs now.
    pub fn state(&self) -> HubState {
        self.shared.state.borrow().clone()
    }

    /// Wait for changes of the state (`changed().await`, then `borrow()`).
    pub fn subscribe(&self) -> watch::Receiver<HubState> {
        self.shared.state.clone()
    }

    /// Read the tab `target_id`: its console events, from now on, as
    /// `TabEvent`s. Works while the hub is not connected yet (the tab is
    /// attached when it is), and a tab that is not in the browser ends the
    /// stream with `Destroyed`. A second stream of the same tab replaces the
    /// first, which ends.
    pub fn open_tab(&self, target_id: &str) -> TabStream {
        let id = self.shared.next_stream.fetch_add(1, Ordering::Relaxed);
        let (events_tx, events) = async_channel::unbounded();
        let _ = self.shared.requests.send(Request::Open {
            target_id: target_id.to_string(),
            id,
            events: events_tx,
        });
        TabStream {
            target_id: target_id.to_string(),
            id,
            events,
            requests: self.shared.requests.clone(),
        }
    }

    /// Connect again at once, also after the hub gave up or stopped.
    pub fn reconnect(&self) {
        let _ = self.shared.requests.send(Request::Reconnect);
    }
}

/// The console events of one tab. Dropping it detaches the hub from the tab.
pub struct TabStream {
    target_id: String,
    id: u64,
    events: Receiver<TabEvent>,
    requests: mpsc::UnboundedSender<Request>,
}

impl TabStream {
    pub fn target_id(&self) -> &str {
        &self.target_id
    }

    /// The next event; `None` after the last one (`Destroyed` or `Failed`),
    /// or when the hub is gone.
    pub async fn recv(&self) -> Option<TabEvent> {
        self.events.recv().await.ok()
    }

    /// The next event if one is already here.
    pub fn try_recv(&self) -> Option<TabEvent> {
        self.events.try_recv().ok()
    }

    /// The channel itself, to wait on together with others.
    pub fn receiver(&self) -> &Receiver<TabEvent> {
        &self.events
    }
}

impl Drop for TabStream {
    fn drop(&mut self) {
        let _ = self.requests.send(Request::Close {
            target_id: self.target_id.clone(),
            id: self.id,
        });
    }
}

/// A tab being read.
struct Stream {
    id: u64,
    events: Sender<TabEvent>,
    /// The session of the tab, while attached.
    session: Option<String>,
    /// The connection was lost while it was attached.
    lost: bool,
}

/// Who a session belongs to: the tab it is of, and whether it is a frame or
/// a worker of that tab.
#[derive(Clone)]
struct Owner {
    tab: String,
    child: Option<EventSource>,
}

/// The connection is lost.
#[derive(Debug)]
struct Lost;

enum Served {
    Lost,
    Shutdown,
}

/// A connection made, with the tabs it found.
struct Found {
    connection: CdpConnection,
    events: CdpEvents,
    browser: String,
    tabs: Vec<TabInfo>,
}

struct Actor {
    endpoint: Endpoint,
    config: HubConfig,
    state: watch::Sender<HubState>,
    requests: mpsc::UnboundedReceiver<Request>,
    tabs: Vec<TabInfo>,
    streams: HashMap<String, Stream>,
    /// By session id, of this connection.
    sessions: HashMap<String, Owner>,
}

/// Connect, and learn the tabs: `setDiscoverTargets` for the changes to
/// come, `getTargets` for the ones there are (its answer comes after every
/// event of the first, so the list is settled).
async fn connect_and_discover(endpoint: &Endpoint) -> Result<Found, CdpError> {
    let opened = CdpConnection::connect(endpoint).await?;
    let connection = opened.connection;
    connection
        .call(None, "Target.setDiscoverTargets", json!({ "discover": true }))
        .await?;
    let list = connection.call(None, "Target.getTargets", json!({})).await?;
    let tabs = list
        .get("targetInfos")
        .and_then(Value::as_array)
        .map(|infos| infos.iter().filter_map(parse_tab).collect())
        .unwrap_or_default();
    Ok(Found {
        connection,
        events: opened.events,
        browser: opened.version.browser,
        tabs,
    })
}

fn parse_tab(info: &Value) -> Option<TabInfo> {
    let kind = TabKind::from_target_type(info.get("type")?.as_str()?)?;
    let text = |name: &str| info.get(name).and_then(Value::as_str).unwrap_or("").to_string();
    Some(TabInfo {
        target_id: info.get("targetId")?.as_str()?.to_string(),
        kind,
        url: text("url"),
        title: text("title"),
    })
}

/// `call`, where only a lost connection matters: another error is logged.
async fn call_soft(conn: &CdpConnection, session: Option<&str>, method: &str, params: Value) -> Result<(), Lost> {
    match conn.call(session, method, params).await {
        Ok(_) => Ok(()),
        Err(e) if e.is_connection_loss() => Err(Lost),
        Err(e) => {
            log::debug!("cdp {method}: {e}");
            Ok(())
        }
    }
}

fn auto_attach_params() -> Value {
    json!({ "autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true })
}

impl Actor {
    async fn run(mut self) {
        let mut backoff = self.config.backoff_first;
        let mut failing_since: Option<tokio::time::Instant> = None;
        loop {
            let Some(attempt) = self.connecting().await else {
                return;
            };
            match attempt {
                Ok(found) => {
                    backoff = self.config.backoff_first;
                    failing_since = None;
                    let Found {
                        connection,
                        mut events,
                        browser,
                        tabs,
                    } = found;
                    self.tabs = tabs;
                    self.publish(HubStatus::Connected { browser });
                    let served = match self.rebind_all(&connection).await {
                        Ok(()) => self.serve(&connection, &mut events).await,
                        Err(Lost) => Served::Lost,
                    };
                    match served {
                        Served::Shutdown => return,
                        Served::Lost => {
                            self.lost();
                            failing_since = Some(tokio::time::Instant::now());
                        }
                    }
                }
                Err(e) => {
                    if e.needs_user() {
                        self.set_status(HubStatus::Failed { error: e.to_string() });
                        if !self.wait_for_reconnect().await {
                            return;
                        }
                        self.set_status(HubStatus::Connecting);
                        backoff = self.config.backoff_first;
                        failing_since = None;
                        continue;
                    }
                    let since = *failing_since.get_or_insert_with(tokio::time::Instant::now);
                    if since.elapsed() > self.config.give_up_after {
                        failing_since = None;
                        backoff = self.config.backoff_first;
                        self.set_status(HubStatus::Failed { error: e.to_string() });
                        if !self.wait_for_reconnect().await {
                            return;
                        }
                        self.set_status(HubStatus::Connecting);
                        continue;
                    }
                    self.set_status(HubStatus::Retrying { error: e.to_string() });
                }
            }
            if !self.sleep(backoff).await {
                return;
            }
            backoff = (backoff * 2).min(self.config.backoff_max);
        }
    }

    /// Make a connection, hearing the app meanwhile. `None` when the hub was
    /// closed.
    async fn connecting(&mut self) -> Option<Result<Found, CdpError>> {
        let endpoint = self.endpoint.clone();
        let connect = connect_and_discover(&endpoint);
        tokio::pin!(connect);
        loop {
            tokio::select! {
                found = &mut connect => return Some(found),
                request = self.requests.recv() => match request {
                    None | Some(Request::Shutdown) => return None,
                    Some(Request::Reconnect) => {}
                    Some(other) => {
                        let _ = self.on_request(None, other).await;
                    }
                },
            }
        }
    }

    /// Serve a connection until it is lost or the hub is closed.
    async fn serve(&mut self, conn: &CdpConnection, events: &mut CdpEvents) -> Served {
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Some(event) => {
                        if self.on_event(conn, event.session_id, event.method, event.params).await.is_err() {
                            return Served::Lost;
                        }
                    }
                    None => return Served::Lost,
                },
                request = self.requests.recv() => match request {
                    None | Some(Request::Shutdown) => return Served::Shutdown,
                    Some(Request::Reconnect) => {}
                    Some(other) => {
                        if self.on_request(Some(conn), other).await.is_err() {
                            return Served::Lost;
                        }
                    }
                },
            }
        }
    }

    /// Wait without a connection; a `reconnect` ends it early. `false` when
    /// the hub was closed.
    async fn sleep(&mut self, duration: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + duration;
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(deadline) => return true,
                request = self.requests.recv() => match request {
                    None | Some(Request::Shutdown) => return false,
                    Some(Request::Reconnect) => return true,
                    Some(other) => {
                        let _ = self.on_request(None, other).await;
                    }
                },
            }
        }
    }

    /// Wait for `reconnect`. `false` when the hub was closed.
    async fn wait_for_reconnect(&mut self) -> bool {
        loop {
            match self.requests.recv().await {
                None | Some(Request::Shutdown) => return false,
                Some(Request::Reconnect) => return true,
                Some(other) => {
                    let _ = self.on_request(None, other).await;
                }
            }
        }
    }

    // ---- state the app watches ----

    /// The status and the tab list.
    fn publish(&self, status: HubStatus) {
        let tabs = self.tabs.clone();
        self.state.send_modify(|state| {
            state.status = status;
            state.tabs = tabs;
        });
    }

    fn publish_tabs(&self) {
        self.state.send_if_modified(|state| {
            if state.tabs == self.tabs {
                return false;
            }
            state.tabs = self.tabs.clone();
            true
        });
    }

    fn set_status(&self, status: HubStatus) {
        self.state.send_if_modified(|state| {
            if state.status == status {
                return false;
            }
            state.status = status;
            true
        });
    }

    /// The connection dropped: tell the streams, forget the tabs.
    fn lost(&mut self) {
        self.sessions.clear();
        for stream in self.streams.values_mut() {
            if stream.session.take().is_some() {
                stream.lost = true;
                let _ = stream.events.try_send(TabEvent::ConnectionLost);
            }
        }
        self.tabs.clear();
        self.state.send_modify(|state| {
            state.status = HubStatus::Retrying {
                error: "Connection to the browser lost".into(),
            };
            state.tabs.clear();
        });
    }

    // ---- streams ----

    fn send(&self, target_id: &str, event: TabEvent) {
        if let Some(stream) = self.streams.get(target_id) {
            let _ = stream.events.try_send(event);
        }
    }

    /// Send the last event of a stream and end it.
    fn finish(&mut self, target_id: &str, event: TabEvent) {
        self.sessions.retain(|_, owner| owner.tab != target_id);
        if let Some(stream) = self.streams.remove(target_id) {
            let _ = stream.events.try_send(event);
        }
    }

    /// Forget the sessions of a tab, and detach from it.
    async fn unbind(
        &mut self,
        conn: Option<&CdpConnection>,
        target_id: &str,
        session: Option<String>,
    ) -> Result<(), Lost> {
        self.sessions.retain(|_, owner| owner.tab != target_id);
        if let (Some(conn), Some(session)) = (conn, session) {
            call_soft(conn, None, "Target.detachFromTarget", json!({ "sessionId": session })).await?;
        }
        Ok(())
    }

    /// Attach the streams again on a new connection; those whose tab is not
    /// there end.
    async fn rebind_all(&mut self, conn: &CdpConnection) -> Result<(), Lost> {
        let ids: Vec<String> = self.streams.keys().cloned().collect();
        for id in ids {
            self.bind(conn, &id).await?;
        }
        Ok(())
    }

    /// Attach to the tab of the stream `target_id` and turn its console on.
    async fn bind(&mut self, conn: &CdpConnection, target_id: &str) -> Result<(), Lost> {
        let Some(tab) = self.tabs.iter().find(|t| t.target_id == target_id).cloned() else {
            self.finish(target_id, TabEvent::Destroyed);
            return Ok(());
        };
        let attached = conn
            .call(
                None,
                "Target.attachToTarget",
                json!({ "targetId": target_id, "flatten": true }),
            )
            .await;
        let session = match attached {
            Ok(result) => match result.get("sessionId").and_then(Value::as_str) {
                Some(session) => session.to_string(),
                None => {
                    self.finish(target_id, TabEvent::Failed("The browser gave no session".into()));
                    return Ok(());
                }
            },
            Err(e) if e.is_connection_loss() => return Err(Lost),
            Err(e) => {
                self.finish(target_id, TabEvent::Failed(e.to_string()));
                return Ok(());
            }
        };
        self.sessions.insert(
            session.clone(),
            Owner {
                tab: target_id.to_string(),
                child: None,
            },
        );
        if let Some(stream) = self.streams.get_mut(target_id) {
            stream.session = Some(session.clone());
        }
        // Frames and workers of the tab join its stream (a worker may not
        // know the call: not an error).
        call_soft(conn, Some(&session), "Target.setAutoAttach", auto_attach_params()).await?;
        match conn.call(Some(&session), "Runtime.enable", json!({})).await {
            Ok(_) => {}
            Err(e) if e.is_connection_loss() => return Err(Lost),
            Err(e) => {
                let _ = call_soft(conn, None, "Target.detachFromTarget", json!({ "sessionId": session })).await;
                self.finish(target_id, TabEvent::Failed(e.to_string()));
                return Ok(());
            }
        }
        // Workers have no Log domain on some versions.
        call_soft(conn, Some(&session), "Log.enable", json!({})).await?;
        if let Some(stream) = self.streams.get_mut(target_id) {
            let reconnected = std::mem::take(&mut stream.lost);
            let _ = stream.events.try_send(TabEvent::Attached { tab, reconnected });
        }
        Ok(())
    }

    // ---- requests of the app ----

    async fn on_request(&mut self, conn: Option<&CdpConnection>, request: Request) -> Result<(), Lost> {
        match request {
            Request::Open { target_id, id, events } => {
                let stream = Stream {
                    id,
                    events,
                    session: None,
                    lost: false,
                };
                if let Some(old) = self.streams.insert(target_id.clone(), stream) {
                    self.unbind(conn, &target_id, old.session).await?;
                }
                match conn {
                    Some(conn) => self.bind(conn, &target_id).await,
                    None => Ok(()),
                }
            }
            Request::Close { target_id, id } => {
                if !self.streams.get(&target_id).is_some_and(|s| s.id == id) {
                    // Replaced by a newer stream, or already ended.
                    return Ok(());
                }
                match self.streams.remove(&target_id) {
                    Some(stream) => self.unbind(conn, &target_id, stream.session).await,
                    None => Ok(()),
                }
            }
            // Heard where they matter.
            Request::Reconnect | Request::Shutdown => Ok(()),
        }
    }

    // ---- events of the browser ----

    async fn on_event(
        &mut self,
        conn: &CdpConnection,
        session_id: Option<String>,
        method: String,
        params: Value,
    ) -> Result<(), Lost> {
        match session_id {
            None => {
                self.on_browser_event(&method, &params);
                Ok(())
            }
            Some(session_id) => self.on_session_event(conn, &session_id, method, params).await,
        }
    }

    /// An event of the browser endpoint: tabs coming and going.
    fn on_browser_event(&mut self, method: &str, params: &Value) {
        match method {
            "Target.targetCreated" | "Target.targetInfoChanged" => {
                let Some(info) = params.get("targetInfo") else {
                    return;
                };
                match parse_tab(info) {
                    Some(tab) => {
                        let known = self.tabs.iter_mut().find(|t| t.target_id == tab.target_id);
                        let changed = match known {
                            Some(known) if *known == tab => false,
                            Some(known) => {
                                *known = tab.clone();
                                true
                            }
                            None => {
                                self.tabs.push(tab.clone());
                                true
                            }
                        };
                        if changed {
                            self.publish_tabs();
                            if method == "Target.targetInfoChanged" {
                                let id = tab.target_id.clone();
                                self.send(&id, TabEvent::InfoChanged(tab));
                            }
                        }
                    }
                    // Not a tab (any more).
                    None => {
                        if let Some(id) = info.get("targetId").and_then(Value::as_str) {
                            self.tabs.retain(|t| t.target_id != id);
                            self.publish_tabs();
                        }
                    }
                }
            }
            "Target.targetDestroyed" => {
                let Some(id) = params.get("targetId").and_then(Value::as_str) else {
                    return;
                };
                self.tabs.retain(|t| t.target_id != id);
                self.publish_tabs();
                self.finish(id, TabEvent::Destroyed);
            }
            "Target.detachedFromTarget" => {
                // The tab went away (`targetDestroyed` says so) or the
                // session was ended from the other side.
                let Some(session) = params.get("sessionId").and_then(Value::as_str) else {
                    return;
                };
                self.sessions.remove(session);
                for stream in self.streams.values_mut() {
                    if stream.session.as_deref() == Some(session) {
                        stream.session = None;
                    }
                }
            }
            _ => {}
        }
    }

    /// An event of a session of a tab, a frame or a worker.
    async fn on_session_event(
        &mut self,
        conn: &CdpConnection,
        session_id: &str,
        method: String,
        params: Value,
    ) -> Result<(), Lost> {
        let Some(owner) = self.sessions.get(session_id).cloned() else {
            // A session we let go of.
            return Ok(());
        };
        if CONSOLE_EVENTS.contains(&method.as_str()) {
            let source = owner.child.unwrap_or(EventSource::Tab);
            self.send(&owner.tab, TabEvent::Console(ConsoleEvent { source, method, params }));
            return Ok(());
        }
        match method.as_str() {
            "Target.attachedToTarget" => self.on_child_attached(conn, &owner, &params).await,
            "Target.detachedFromTarget" => {
                if let Some(child) = params.get("sessionId").and_then(Value::as_str) {
                    self.sessions.remove(child);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// An iframe or a dedicated worker of a tab was attached to us (by
    /// `setAutoAttach`): read it too.
    async fn on_child_attached(&mut self, conn: &CdpConnection, parent: &Owner, params: &Value) -> Result<(), Lost> {
        let Some(child) = params.get("sessionId").and_then(Value::as_str) else {
            return Ok(());
        };
        let null = Value::Null;
        let info = params.get("targetInfo").unwrap_or(&null);
        let text = |name: &str| info.get(name).and_then(Value::as_str).unwrap_or("").to_string();
        let target_type = text("type");
        if matches!(target_type.as_str(), "service_worker" | "shared_worker" | "browser") {
            // Listed as tabs of their own, not part of this one.
            return call_soft(conn, None, "Target.detachFromTarget", json!({ "sessionId": child })).await;
        }
        let source = EventSource::Child {
            target_id: text("targetId"),
            target_type,
            url: text("url"),
        };
        self.sessions.insert(
            child.to_string(),
            Owner {
                tab: parent.tab.clone(),
                child: Some(source),
            },
        );
        call_soft(conn, Some(child), "Runtime.enable", json!({})).await?;
        call_soft(conn, Some(child), "Log.enable", json!({})).await?;
        // Frames inside the frame, workers inside the worker.
        call_soft(conn, Some(child), "Target.setAutoAttach", auto_attach_params()).await
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::{FakeBrowser, FakeConn, target};
    use super::super::{EVENT_CONSOLE_API, EVENT_CONTEXTS_CLEARED, EVENT_EXCEPTION, EVENT_LOG_ENTRY, is_allowed};
    use super::*;

    const WAIT: Duration = Duration::from_secs(5);

    fn fast() -> HubConfig {
        HubConfig {
            backoff_first: Duration::from_millis(20),
            backoff_max: Duration::from_millis(50),
            give_up_after: Duration::from_secs(60),
        }
    }

    fn start(fake: &FakeBrowser) -> BrowserHub {
        BrowserHub::spawn_with(&tokio::runtime::Handle::current(), fake.endpoint.clone(), fast())
    }

    async fn wait_state(hub: &BrowserHub, pred: impl Fn(&HubState) -> bool) -> HubState {
        let mut rx = hub.subscribe();
        let found = tokio::time::timeout(WAIT, rx.wait_for(|state| pred(state))).await;
        let found = found.expect("state in time").expect("hub alive");
        let state = (*found).clone();
        drop(found);
        state
    }

    /// A hub connected to a fake browser that has `targets`.
    async fn connected(targets: &[Value]) -> (FakeBrowser, FakeConn, BrowserHub) {
        let mut fake = FakeBrowser::start().await;
        let hub = start(&fake);
        let mut server = fake.accept().await;
        server.handshake(targets).await;
        wait_state(&hub, |s| matches!(s.status, HubStatus::Connected { .. })).await;
        (fake, server, hub)
    }

    async fn next(stream: &TabStream) -> TabEvent {
        tokio::time::timeout(WAIT, stream.recv())
            .await
            .expect("event in time")
            .expect("stream open")
    }

    fn console(event: TabEvent) -> ConsoleEvent {
        match event {
            TabEvent::Console(console) => console,
            other => panic!("expected a console event, got {other:?}"),
        }
    }

    fn cart() -> Value {
        target("A", "page", "http://localhost:3000/cart", "Cart")
    }

    #[tokio::test]
    async fn tab_list_follows_the_browser() {
        let (_fake, mut server, hub) = connected(&[cart(), target("F", "iframe", "http://ads.example/", "")]).await;
        let state = hub.state();
        assert_eq!(
            state.status,
            HubStatus::Connected {
                browser: "Chrome/120.0.0.0".into()
            }
        );
        // Frames are not tabs.
        assert_eq!(
            state.tabs,
            [TabInfo {
                target_id: "A".into(),
                kind: TabKind::Page,
                url: "http://localhost:3000/cart".into(),
                title: "Cart".into()
            }]
        );

        // A tab opens.
        let page = target("B", "page", "http://localhost:3000/checkout", "Checkout");
        server
            .event(None, "Target.targetCreated", json!({ "targetInfo": page }))
            .await;
        let state = wait_state(&hub, |s| s.tabs.len() == 2).await;
        assert_eq!(state.tabs[1].target_id, "B");

        // A service worker is listed too, as a worker.
        let worker = target("SW", "service_worker", "http://localhost:3000/sw.js", "");
        server
            .event(None, "Target.targetCreated", json!({ "targetInfo": worker }))
            .await;
        let state = wait_state(&hub, |s| s.tabs.len() == 3).await;
        assert_eq!(state.tabs[2].kind, TabKind::ServiceWorker);
        assert!(state.tabs[2].kind.is_worker());
        assert!(!state.tabs[0].kind.is_worker());

        // A tab moves to another page.
        let moved = target("A", "page", "http://localhost:3000/orders", "Orders");
        server
            .event(None, "Target.targetInfoChanged", json!({ "targetInfo": moved }))
            .await;
        let state = wait_state(&hub, |s| s.tabs.first().is_some_and(|t| t.url.ends_with("/orders"))).await;
        assert_eq!(state.tabs[0].title, "Orders");
        assert_eq!(state.tabs.len(), 3);

        // A tab closes.
        server
            .event(None, "Target.targetDestroyed", json!({ "targetId": "B" }))
            .await;
        let state = wait_state(&hub, |s| s.tabs.len() == 2).await;
        assert!(state.tabs.iter().all(|t| t.target_id != "B"));
    }

    #[tokio::test]
    async fn events_of_a_tab_and_its_worker_are_one_stream() {
        let (_fake, mut server, hub) = connected(&[cart()]).await;
        let stream = hub.open_tab("A");
        server.serve_attach("A", "S1").await;
        match next(&stream).await {
            TabEvent::Attached { tab, reconnected } => {
                assert_eq!(tab.url, "http://localhost:3000/cart");
                assert!(!reconnected);
            }
            other => panic!("{other:?}"),
        }

        server
            .event(Some("S1"), EVENT_CONSOLE_API, json!({ "type": "log", "n": 1 }))
            .await;
        // A dedicated worker of the page is attached: it is read too.
        let worker = target("W", "worker", "http://localhost:3000/w.js", "");
        let attached = json!({ "sessionId": "S2", "targetInfo": worker, "waitingForDebugger": false });
        server.event(Some("S1"), "Target.attachedToTarget", attached).await;
        for method in ["Runtime.enable", "Log.enable", "Target.setAutoAttach"] {
            let command = server.expect(method).await;
            assert_eq!(command.session_id.as_deref(), Some("S2"));
            server.reply(&command, json!({})).await;
        }
        server.event(Some("S2"), EVENT_EXCEPTION, json!({ "n": 2 })).await;
        // Not console events, or not a session we know: not passed on.
        server
            .event(Some("S1"), "Runtime.executionContextCreated", json!({}))
            .await;
        server.event(Some("SX"), EVENT_CONSOLE_API, json!({ "n": 9 })).await;
        server.event(Some("S1"), EVENT_LOG_ENTRY, json!({ "n": 3 })).await;
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;

        let e1 = console(next(&stream).await);
        assert_eq!(
            (e1.source, e1.method.as_str(), e1.params["n"].as_i64()),
            (EventSource::Tab, EVENT_CONSOLE_API, Some(1))
        );
        let e2 = console(next(&stream).await);
        assert_eq!(
            e2.source,
            EventSource::Child {
                target_id: "W".into(),
                target_type: "worker".into(),
                url: "http://localhost:3000/w.js".into()
            }
        );
        assert_eq!(
            (e2.method.as_str(), e2.params["n"].as_i64()),
            (EVENT_EXCEPTION, Some(2))
        );
        let e3 = console(next(&stream).await);
        assert_eq!((e3.source, e3.method.as_str()), (EventSource::Tab, EVENT_LOG_ENTRY));
        let e4 = console(next(&stream).await);
        assert_eq!(
            (e4.source, e4.method.as_str()),
            (EventSource::Tab, EVENT_CONTEXTS_CLEARED)
        );
        assert!(stream.try_recv().is_none());

        // Everything that was sent is on the allow-list.
        let sent = server.sent();
        assert!(!sent.is_empty());
        assert!(sent.iter().all(|m| is_allowed(m)), "{sent:?}");
    }

    #[tokio::test]
    async fn only_the_tabs_that_are_read_get_a_console() {
        let (_fake, mut server, hub) = connected(&[cart(), target("B", "page", "http://localhost:3000/b", "B")]).await;
        let _stream = hub.open_tab("B");
        server.serve_attach("B", "S1").await;
        // Nothing else was sent: no attach, no Runtime.enable for tab A.
        let count = |method: &str| server.sent().iter().filter(|m| m.as_str() == method).count();
        assert_eq!(count("Runtime.enable"), 1);
        assert_eq!(count("Target.attachToTarget"), 1);
    }

    #[tokio::test]
    async fn closed_tab_ends_its_stream() {
        let (_fake, mut server, hub) = connected(&[cart()]).await;
        let stream = hub.open_tab("A");
        server.serve_attach("A", "S1").await;
        assert!(matches!(next(&stream).await, TabEvent::Attached { .. }));

        // A reload: the contexts are cleared, then the tab says its URL.
        server.event(Some("S1"), EVENT_CONTEXTS_CLEARED, json!({})).await;
        let moved = target("A", "page", "http://localhost:3000/next", "Next");
        server
            .event(None, "Target.targetInfoChanged", json!({ "targetInfo": moved }))
            .await;
        // `attached` flipping is not a change of the tab.
        let mut same = moved.clone();
        same["attached"] = json!(true);
        server
            .event(None, "Target.targetInfoChanged", json!({ "targetInfo": same }))
            .await;
        server
            .event(None, "Target.targetDestroyed", json!({ "targetId": "A" }))
            .await;

        assert_eq!(console(next(&stream).await).method, EVENT_CONTEXTS_CLEARED);
        match next(&stream).await {
            TabEvent::InfoChanged(tab) => assert_eq!(tab.url, "http://localhost:3000/next"),
            other => panic!("{other:?}"),
        }
        assert_eq!(next(&stream).await, TabEvent::Destroyed);
        assert!(tokio::time::timeout(WAIT, stream.recv()).await.unwrap().is_none());
        let state = wait_state(&hub, |s| s.tabs.is_empty()).await;
        assert!(matches!(state.status, HubStatus::Connected { .. }));
    }

    #[tokio::test]
    async fn dropping_the_stream_detaches() {
        let (_fake, mut server, hub) = connected(&[cart()]).await;
        let stream = hub.open_tab("A");
        server.serve_attach("A", "S1").await;
        assert!(matches!(next(&stream).await, TabEvent::Attached { .. }));
        drop(stream);
        let command = server.expect("Target.detachFromTarget").await;
        assert_eq!(command.params["sessionId"], "S1");
        assert_eq!(command.session_id, None);
        server.reply(&command, json!({})).await;
    }

    #[tokio::test]
    async fn tab_that_is_not_there_ends_at_once() {
        let (_fake, _server, hub) = connected(&[cart()]).await;
        let stream = hub.open_tab("nope");
        assert_eq!(next(&stream).await, TabEvent::Destroyed);
        assert!(stream.recv().await.is_none());
    }

    #[tokio::test]
    async fn attach_refused_ends_the_stream_with_the_reason() {
        let (_fake, mut server, hub) = connected(&[cart()]).await;
        let stream = hub.open_tab("A");
        let command = server.expect("Target.attachToTarget").await;
        server
            .reply_error(&command, -32602, "No target with given id found")
            .await;
        match next(&stream).await {
            TabEvent::Failed(why) => {
                assert!(why.contains("No target with given id found"), "{why}")
            }
            other => panic!("{other:?}"),
        }
        assert!(stream.recv().await.is_none());
    }

    #[tokio::test]
    async fn stream_survives_a_reconnect() {
        let (mut fake, mut server, hub) = connected(&[cart()]).await;
        let stream = hub.open_tab("A");
        server.serve_attach("A", "S1").await;
        assert!(matches!(
            next(&stream).await,
            TabEvent::Attached { reconnected: false, .. }
        ));

        // The connection drops.
        server.close().await;
        assert_eq!(next(&stream).await, TabEvent::ConnectionLost);
        let state = wait_state(&hub, |s| matches!(s.status, HubStatus::Retrying { .. })).await;
        assert!(state.tabs.is_empty());

        // The hub connects again by itself, and attaches to the tab again.
        let mut server = fake.accept().await;
        server.handshake(&[cart()]).await;
        server.serve_attach("A", "S9").await;
        assert!(matches!(
            next(&stream).await,
            TabEvent::Attached { reconnected: true, .. }
        ));
        wait_state(&hub, |s| {
            matches!(s.status, HubStatus::Connected { .. }) && s.tabs.len() == 1
        })
        .await;
        server.event(Some("S9"), EVENT_CONSOLE_API, json!({ "n": 5 })).await;
        let event = console(next(&stream).await);
        assert_eq!(event.params["n"], 5);
    }

    #[tokio::test]
    async fn stream_of_a_tab_that_is_gone_after_a_reconnect_ends() {
        let (mut fake, mut server, hub) = connected(&[cart()]).await;
        let stream = hub.open_tab("A");
        server.serve_attach("A", "S1").await;
        assert!(matches!(next(&stream).await, TabEvent::Attached { .. }));

        server.close().await;
        assert_eq!(next(&stream).await, TabEvent::ConnectionLost);
        // The browser came back with other tabs.
        let mut server = fake.accept().await;
        server
            .handshake(&[target("Z", "page", "http://localhost:3000/cart", "Cart")])
            .await;
        assert_eq!(next(&stream).await, TabEvent::Destroyed);
        let state = wait_state(&hub, |s| matches!(s.status, HubStatus::Connected { .. })).await;
        assert_eq!(state.tabs[0].target_id, "Z");
    }

    #[tokio::test]
    async fn not_chromium_stops_the_hub() {
        let mut fake = FakeBrowser::start_as("Firefox/121.0").await;
        let hub = start(&fake);
        let state = wait_state(&hub, |s| matches!(s.status, HubStatus::Failed { .. })).await;
        assert_eq!(
            state.status,
            HubStatus::Failed {
                error: "Only Chromium browsers (Chrome, Edge, Brave) are supported".into()
            }
        );
        // No WebSocket was made, and the hub does not try again by itself.
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(
            tokio::time::timeout(Duration::from_millis(50), fake.accept())
                .await
                .is_err()
        );
        assert!(matches!(hub.state().status, HubStatus::Failed { .. }));
    }

    #[tokio::test]
    async fn refused_port_is_tried_again() {
        let port = {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            l.local_addr().unwrap().port()
        };
        let hub = BrowserHub::spawn_with(
            &tokio::runtime::Handle::current(),
            Endpoint::new("127.0.0.1", port),
            fast(),
        );
        wait_state(&hub, |s| matches!(s.status, HubStatus::Retrying { .. })).await;
    }
}
