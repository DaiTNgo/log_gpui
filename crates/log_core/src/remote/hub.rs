//! `RemoteHub`: the SSH connections. It owns its own tokio runtime (russh
//! needs one; gpui has its own executor). A Server has one session shared by
//! all its Remote Files; a Server behind Jump Servers is reached through
//! `direct-tcpip` channels, each hop checked and logged in on its own.

use super::auth::ClientHandler;
pub use super::auth::{HostKeyRequest, SignInRequest};
use super::health::{HealthBoard, ServerState};
use super::known_hosts::KnownHosts;
use super::secrets::SecretStore;
use super::server::{Server, ServerStore};
pub use super::session::{ExecEvent, ExecOutput, ExecStream, RemoteSession, ShellInput, ShellOutput, TERMINATE_GRACE};
use russh::client::{self, Handle};
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

/// Why a connection could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectError {
    /// A password or passphrase is needed and not in the Keychain.
    NeedsSecret { server_id: String, server_name: String },
    AuthFailed { server_name: String },
    /// The host key is not the trusted one.
    HostKeyChanged { address: String },
    /// The user did not trust a new host key.
    HostKeyRejected { address: String },
    /// The Server asks questions (Sign-in Prompts) and the user is not
    /// there to answer, or cancelled the dialog: waits for Connect.
    SignInRequired { server_id: String, server_name: String },
    /// The ssh-agent socket is missing or does not answer.
    AgentUnavailable { server_name: String, path: String },
    /// No key of the agent was accepted (or the agent did not sign).
    AgentRejected { server_name: String, detail: String },
    Network(String),
    Other(String),
}

impl ConnectError {
    pub fn message(&self) -> String {
        match self {
            ConnectError::NeedsSecret { server_name, .. } => format!("Password needed for {server_name}"),
            ConnectError::AuthFailed { .. } => "Authentication failed".into(),
            ConnectError::HostKeyChanged { .. } => "Host key changed".into(),
            ConnectError::HostKeyRejected { .. } => "Host key not trusted".into(),
            ConnectError::SignInRequired { server_name, .. } => format!("Sign-in required: {server_name}"),
            ConnectError::AgentUnavailable { path, .. } => format!("ssh-agent not available at {path}"),
            ConnectError::AgentRejected { detail, .. } => format!("Authentication failed: {detail}"),
            ConnectError::Network(e) | ConnectError::Other(e) => e.clone(),
        }
    }
}

/// One step of Test connection, for one Server of the chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestStepKind {
    Tcp,
    HostKey,
    Auth,
    Sftp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestStep {
    /// Index in the chain, outermost Jump Server first.
    pub hop: usize,
    pub server_name: String,
    pub kind: TestStepKind,
    pub result: Result<String, String>,
    pub elapsed: Duration,
}

type Reporter<'a> = Option<&'a (dyn Fn(TestStep) + Send + Sync)>;

pub struct RemoteHub {
    runtime: Option<Runtime>,
    secrets: Arc<dyn SecretStore>,
    known_hosts: Arc<Mutex<KnownHosts>>,
    prompts: async_channel::Sender<HostKeyRequest>,
    pub(super) sign_ins: async_channel::Sender<SignInRequest>,
    sign_in_requests: async_channel::Receiver<SignInRequest>,
    /// Servers that needed Sign-in Prompts at their last connection (from
    /// the saved flag, updated on every successful connection).
    pub(super) prompted: Mutex<HashMap<String, bool>>,
    /// One session per Server id, shared by every file on it.
    sessions: Arc<tokio::sync::Mutex<HashMap<String, Arc<RemoteSession>>>>,
    /// Secrets typed this run and not remembered.
    typed_secrets: Arc<Mutex<HashMap<String, String>>>,
    /// Connection state, latency and errors per Server.
    pub(super) health: HealthBoard,
    /// Commands (Runs) not yet ended on a Server.
    runs: Arc<AtomicUsize>,
    /// Bytes received on the SFTP channels.
    sftp_bytes: Arc<AtomicU64>,
    /// Held while one Server is being connected, so files that ask at the
    /// same time share one session (and one host key question).
    connecting: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl RemoteHub {
    pub fn new(
        secrets: Arc<dyn SecretStore>,
        known_hosts: Arc<Mutex<KnownHosts>>,
    ) -> (Arc<Self>, async_channel::Receiver<HostKeyRequest>) {
        let (prompts, requests) = async_channel::unbounded();
        let (sign_ins, sign_in_requests) = async_channel::unbounded();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("remote-hub")
            .enable_all()
            .build()
            .expect("tokio runtime");
        let hub = Arc::new(Self {
            runtime: Some(runtime),
            secrets,
            known_hosts,
            prompts,
            sign_ins,
            sign_in_requests,
            prompted: Mutex::default(),
            sessions: Arc::default(),
            typed_secrets: Arc::default(),
            health: HealthBoard::new(),
            runs: Arc::default(),
            sftp_bytes: Arc::default(),
            connecting: Mutex::default(),
        });
        (hub, requests)
    }

    /// The Sign-in Prompts to show the user (answer each through `reply`).
    pub fn sign_in_requests(&self) -> async_channel::Receiver<SignInRequest> {
        self.sign_in_requests.clone()
    }

    /// Whether the Server needed Sign-in Prompts last time (the app saves
    /// this in the Server).
    pub fn needs_sign_in_prompt(&self, server: &Server) -> bool {
        self.prompted.lock().unwrap().get(&server.id).copied().unwrap_or(server.needs_sign_in_prompt)
    }

    /// Bytes received on the SFTP channels of this hub so far.
    pub fn sftp_bytes(&self) -> u64 {
        self.sftp_bytes.load(Ordering::Relaxed)
    }

    /// How many commands are still running through the hub's sessions: a
    /// Run counts until `terminate` has finished with it.
    pub fn running_commands(&self) -> usize {
        self.runs.load(Ordering::SeqCst)
    }

    /// The health of every Server (`changes()` says when it changed).
    pub fn health(&self) -> &HealthBoard {
        &self.health
    }

    fn rt(&self) -> &Runtime {
        self.runtime.as_ref().expect("runtime lives until drop")
    }

    /// Run a future on the hub's runtime (gpui cannot poll tokio's I/O).
    pub fn spawn<F>(&self, future: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.rt().spawn(future)
    }

    pub fn handle(&self) -> tokio::runtime::Handle {
        self.rt().handle().clone()
    }

    pub fn known_hosts(&self) -> Arc<Mutex<KnownHosts>> {
        self.known_hosts.clone()
    }

    /// A password or passphrase typed by the user for this run; kept in the
    /// Keychain too when the Server asks to remember it.
    pub fn provide_secret(&self, server: &Server, secret: &str) {
        self.typed_secrets.lock().unwrap().insert(server.id.clone(), secret.to_string());
        if server.remember_secret {
            let _ = self.secrets.set(&server.secret_account(), secret);
        }
    }

    /// Forget a secret the Server refused, typed or remembered, so the user
    /// is asked again instead of it being tried over and over.
    pub(super) fn forget_secret(&self, server: &Server) {
        self.typed_secrets.lock().unwrap().remove(&server.id);
        self.secrets.delete(&server.secret_account());
    }

    pub(super) fn secret_for(&self, server: &Server) -> Option<String> {
        self.typed_secrets
            .lock()
            .unwrap()
            .get(&server.id)
            .cloned()
            .or_else(|| self.secrets.get(&server.secret_account()))
    }

    /// Close and forget the session of a Server (it was edited or removed):
    /// the files on it lose their connection and connect again with the
    /// Server's new settings.
    pub async fn drop_session(&self, server_id: &str) {
        let session = self.sessions.lock().await.remove(server_id);
        if let Some(session) = session {
            let _ = session.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
        }
        self.health.update(server_id, |h| {
            h.clear_session();
            if h.state == ServerState::Connected {
                h.state = ServerState::Disconnected;
            }
        });
    }

    /// The shared session to a Server, connecting if needed.
    pub async fn session(&self, store: &ServerStore, server_id: &str) -> Result<Arc<RemoteSession>, ConnectError> {
        self.session_with(store, server_id, true).await
    }

    /// Like `session`; with `interactive` false a Server that needs Sign-in
    /// Prompts is not asked but reported as `SignInRequired` (a connection
    /// made by itself must not pop up questions).
    pub async fn session_with(
        &self,
        store: &ServerStore,
        server_id: &str,
        interactive: bool,
    ) -> Result<Arc<RemoteSession>, ConnectError> {
        if let Some(session) = self.live_session(server_id).await {
            return Ok(session);
        }
        // One connection at a time per Server; those who waited use its session.
        let gate = self.connecting.lock().unwrap().entry(server_id.to_string()).or_default().clone();
        let _connecting = gate.lock().await;
        if let Some(session) = self.live_session(server_id).await {
            return Ok(session);
        }
        let chain: Vec<Server> = store
            .chain(server_id)
            .map_err(|e| ConnectError::Other(e.message()))?
            .into_iter()
            .cloned()
            .collect();
        self.health.update(server_id, |h| {
            h.state = if h.ever_connected { ServerState::Reconnecting } else { ServerState::Connecting };
        });
        let session = match self.connect_chain(&chain, server_id, interactive, None).await {
            Ok(session) => Arc::new(session),
            Err(e) => {
                self.health.update(server_id, |h| {
                    h.state = match e {
                        ConnectError::NeedsSecret { .. }
                        | ConnectError::HostKeyChanged { .. }
                        | ConnectError::HostKeyRejected { .. }
                        | ConnectError::SignInRequired { .. }
                        | ConnectError::AuthFailed { .. } => ServerState::Waiting,
                        _ => ServerState::Disconnected,
                    };
                    h.record_error(e.message());
                });
                return Err(e);
            }
        };
        let since = session.connected_at;
        let server = session.server.clone();
        let hops: Vec<String> = chain[..chain.len() - 1].iter().map(|s| s.name.clone()).collect();
        self.health.update(server_id, |h| {
            if h.ever_connected {
                h.reconnects += 1;
            }
            h.ever_connected = true;
            h.state = ServerState::Connected;
            h.connected_since = Some(since);
            h.clear_samples();
            h.keepalive = (Duration::from_secs(u64::from(server.keepalive_interval_secs)), server.keepalive_max_missed);
            h.hops = hops;
        });
        self.sessions.lock().await.insert(server_id.to_string(), session.clone());
        self.spawn_latency(&session, server_id.to_string());
        Ok(session)
    }

    async fn live_session(&self, server_id: &str) -> Option<Arc<RemoteSession>> {
        let sessions = self.sessions.lock().await;
        sessions.get(server_id).filter(|s| !s.is_closed()).cloned()
    }

    /// Measure the round trip of the session every keepalive interval, by a
    /// `keepalive@openssh.com` global request that waits for its reply
    /// (`REQUEST_FAILURE` is a reply too). Ends with the session.
    fn spawn_latency(&self, session: &Arc<RemoteSession>, server_id: String) {
        let weak = Arc::downgrade(session);
        let board = self.health.clone();
        let interval = Duration::from_secs(u64::from(session.server.keepalive_interval_secs));
        let since = session.connected_at;
        self.spawn(async move {
            let lost = |board: &HealthBoard, why: &str| {
                board.update(&server_id, |h| {
                    // Only the session this task watches may be marked lost.
                    if h.connected_since == Some(since) {
                        h.clear_session();
                        h.state = ServerState::Disconnected;
                        h.record_error(why);
                    }
                });
            };
            let mut wait = Duration::from_secs(1);
            loop {
                tokio::time::sleep(wait).await;
                wait = interval;
                let Some(session) = weak.upgrade() else { return };
                if session.is_closed() {
                    lost(&board, "Connection lost");
                    return;
                }
                let started = Instant::now();
                let reply = tokio::time::timeout(
                    interval,
                    session.handle.send_global_request("keepalive@openssh.com", &[], true),
                )
                .await;
                match reply {
                    Ok(Ok(_)) | Ok(Err(russh::Error::RequestDenied)) => {
                        let round_trip = started.elapsed();
                        board.update(&server_id, |h| {
                            if h.connected_since == Some(since) {
                                h.record_latency(round_trip);
                            }
                        });
                    }
                    Ok(Err(e)) => {
                        lost(&board, &e.to_string());
                        return;
                    }
                    // No answer yet: the session's own keepalive decides.
                    Err(_) => {}
                }
            }
        });
    }

    async fn connect_chain(
        &self,
        chain: &[Server],
        target_id: &str,
        interactive: bool,
        report: Reporter<'_>,
    ) -> Result<RemoteSession, ConnectError> {
        if !interactive {
            // Before any network traffic: nobody is there to answer.
            if let Some(server) = chain.iter().find(|s| self.needs_sign_in_prompt(s)) {
                return Err(ConnectError::SignInRequired { server_id: server.id.clone(), server_name: server.name.clone() });
            }
        }
        let say = |hop: usize, server: &Server, kind: TestStepKind, started: Instant, result: Result<String, String>| {
            if let Some(report) = report {
                report(TestStep { hop, server_name: server.name.clone(), kind, result, elapsed: started.elapsed() });
            }
        };
        let mut hops: Vec<Handle<ClientHandler>> = Vec::new();
        for (i, server) in chain.iter().enumerate() {
            // Each hop keeps itself alive with its own Server's settings.
            let config = Arc::new(client::Config {
                keepalive_interval: Some(Duration::from_secs(u64::from(server.keepalive_interval_secs))),
                keepalive_max: server.keepalive_max_missed as usize,
                nodelay: true,
                ..Default::default()
            });
            let refused = Arc::new(Mutex::new(None));
            let key_checked = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let handler = ClientHandler {
                key_checked: key_checked.clone(),
                address: server.address(),
                server_name: server.name.clone(),
                known: self.known_hosts.clone(),
                prompts: self.prompts.clone(),
                refused: refused.clone(),
            };
            let started = Instant::now();
            let connecting = match hops.last() {
                None => client::connect(config.clone(), (server.host.as_str(), server.port), handler).await,
                Some(previous) => {
                    let channel = match previous
                        .channel_open_direct_tcpip(server.host.clone(), u32::from(server.port), "127.0.0.1", 0)
                        .await
                    {
                        Ok(channel) => channel,
                        Err(e) => {
                            say(i, server, TestStepKind::Tcp, started, Err(e.to_string()));
                            return Err(ConnectError::Network(format!("{}: {e}", server.name)));
                        }
                    };
                    client::connect_stream(config.clone(), channel.into_stream(), handler).await
                }
            };
            let mut handle = match connecting {
                Ok(handle) => handle,
                Err(e) => {
                    let refusal = refused.lock().unwrap().take();
                    if key_checked.load(Ordering::SeqCst) {
                        say(i, server, TestStepKind::Tcp, started, Ok("connected".into()));
                        let why = refusal.as_ref().map_or_else(|| e.to_string(), ConnectError::message);
                        say(i, server, TestStepKind::HostKey, started, Err(why));
                    } else {
                        say(i, server, TestStepKind::Tcp, started, Err(network_text(&e)));
                    }
                    if let Some(refusal) = refusal {
                        return Err(refusal);
                    }
                    return Err(ConnectError::Network(format!("{}: {}", server.name, network_text(&e))));
                }
            };
            say(i, server, TestStepKind::Tcp, started, Ok("connected".into()));
            say(i, server, TestStepKind::HostKey, started, Ok("host key trusted".into()));
            let auth_started = Instant::now();
            match self.authenticate(&mut handle, server, target_id, interactive).await {
                Ok(()) => say(i, server, TestStepKind::Auth, auth_started, Ok("signed in".into())),
                Err(e) => {
                    say(i, server, TestStepKind::Auth, auth_started, Err(e.message()));
                    return Err(e);
                }
            }
            if i + 1 == chain.len() {
                return Ok(RemoteSession { server: server.clone(), connected_at: Instant::now(), runs: self.runs.clone(), sftp_bytes: self.sftp_bytes.clone(), execs: AtomicUsize::new(0), handle, _hops: hops });
            }
            hops.push(handle);
        }
        Err(ConnectError::Other("empty chain".into()))
    }

    /// Connect through the chain with the values given (not the shared
    /// sessions) and report each step of each Server; the connection is
    /// closed at the end. `secrets` are typed secrets by Server id, kept for
    /// this test only. Host key and Sign-in Prompts are asked as for a real
    /// connection.
    pub async fn test_chain(
        &self,
        chain: Vec<Server>,
        secrets: HashMap<String, String>,
        report: &(dyn Fn(TestStep) + Send + Sync),
    ) -> Result<(), ConnectError> {
        // The typed secrets live only as long as this test, even when it is
        // dropped half way (cancelled).
        struct Typed {
            map: Arc<Mutex<HashMap<String, String>>>,
            ids: Vec<String>,
        }
        impl Drop for Typed {
            fn drop(&mut self) {
                let mut map = self.map.lock().unwrap();
                for id in &self.ids {
                    map.remove(id);
                }
            }
        }
        let _typed = Typed { map: self.typed_secrets.clone(), ids: secrets.keys().cloned().collect() };
        self.typed_secrets.lock().unwrap().extend(secrets);
        let target = chain.last().map(|s| s.id.clone()).unwrap_or_default();
        let outcome = self.connect_chain(&chain, &target, true, Some(report)).await;
        // Keep what the real connection of an existing Server knows apart.
        for server in &chain {
            self.prompted.lock().unwrap().remove(&server.id);
        }
        let session = outcome?;
        let last = chain.len().saturating_sub(1);
        let name = chain[last].name.clone();
        let started = Instant::now();
        let sftp = match session.open_sftp().await {
            Ok(sftp) => {
                let _ = sftp.close().await;
                Ok("SFTP available".to_string())
            }
            Err(_) => Err("SFTP not available".to_string()),
        };
        report(TestStep { hop: last, server_name: name, kind: TestStepKind::Sftp, result: sftp, elapsed: started.elapsed() });
        let _ = session.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
        Ok(())
    }
}

/// A connection error in words (refused, not found…), without the library's
/// own prefix.
fn network_text(e: &russh::Error) -> String {
    match e {
        russh::Error::IO(io) if io.kind() == std::io::ErrorKind::ConnectionRefused => "Connection refused".into(),
        other => other.to_string(),
    }
}

impl Drop for RemoteHub {
    fn drop(&mut self) {
        // The last reference may be dropped by a task on the runtime itself,
        // where waiting for the runtime to stop is not allowed.
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}
