//! Signing in to a Server: the host-key check, the auth methods (password,
//! key, ssh-agent, keyboard-interactive) and the agent connection.

use super::health::ServerState;
use super::hub::{ConnectError, RemoteHub};
use super::known_hosts::{HostKeyStatus, KnownHosts};
use super::server::{AgentTarget, AuthMethod, Server};
use russh::client::{self, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate, load_public_key, load_secret_key};
use russh::MethodKind;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A host key never seen before; the app asks the user and answers.
pub struct HostKeyRequest {
    pub server_name: String,
    pub address: String,
    /// `SHA256:...`
    pub fingerprint: String,
    pub reply: tokio::sync::oneshot::Sender<bool>,
}

/// A question the Server asks while signing in (keyboard-interactive); the
/// app shows it and answers. `reply` gets `None` when the user cancels.
pub struct SignInRequest {
    pub server_id: String,
    pub server_name: String,
    /// The name and instructions the server sent (either may be empty).
    pub name: String,
    pub instructions: String,
    /// Each question and whether the answer is shown while typing.
    pub prompts: Vec<(String, bool)>,
    pub reply: tokio::sync::oneshot::Sender<Option<Vec<String>>>,
}

/// Most keys of an agent tried for one sign-in (a server cuts the connection
/// after `MaxAuthTries`, 6 by default).
const MAX_AGENT_KEYS: usize = 5;
/// How long the agent gets to sign (a touch, a 1Password or Touch ID approval).
const AGENT_SIGN_TIMEOUT: Duration = Duration::from_secs(60);

/// Overwrite a secret in place before it is dropped (and leave it empty).
fn wipe(secret: &mut String) {
    zeroize::Zeroize::zeroize(secret);
}

pub(super) struct ClientHandler {
    /// Set once the Server's host key was presented (the TCP connection works).
    pub(super) key_checked: Arc<std::sync::atomic::AtomicBool>,
    pub(super) address: String,
    pub(super) server_name: String,
    pub(super) known: Arc<Mutex<KnownHosts>>,
    pub(super) prompts: async_channel::Sender<HostKeyRequest>,
    /// Why the key was refused, read after a failed connect.
    pub(super) refused: Arc<Mutex<Option<ConnectError>>>,
}

impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        self.key_checked.store(true, Ordering::SeqCst);
        let PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            return Ok(false);
        };
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        let status = self.known.lock().unwrap().check(&self.address, &fingerprint);
        match status {
            HostKeyStatus::Trusted => Ok(true),
            HostKeyStatus::Changed { .. } => {
                *self.refused.lock().unwrap() =
                    Some(ConnectError::HostKeyChanged { address: self.address.clone() });
                Ok(false)
            }
            HostKeyStatus::Unknown => {
                let (reply, answer) = tokio::sync::oneshot::channel();
                let request = HostKeyRequest {
                    server_name: self.server_name.clone(),
                    address: self.address.clone(),
                    fingerprint: fingerprint.clone(),
                    reply,
                };
                if self.prompts.send(request).await.is_err() {
                    return Ok(false);
                }
                if answer.await.unwrap_or(false) {
                    self.known.lock().unwrap().trust(&self.address, &fingerprint);
                    Ok(true)
                } else {
                    *self.refused.lock().unwrap() =
                        Some(ConnectError::HostKeyRejected { address: self.address.clone() });
                    Ok(false)
                }
            }
        }
    }
}

impl RemoteHub {
    /// Try the Server's own sign-in, then whatever the Server still asks for
    /// (keyboard-interactive after a key or the agent).
    pub(super) async fn authenticate(
        &self,
        handle: &mut Handle<ClientHandler>,
        server: &Server,
        target_id: &str,
        interactive: bool,
    ) -> Result<(), ConnectError> {
        let auth_failed = || ConnectError::AuthFailed { server_name: server.name.clone() };
        let result = match &server.auth {
            AuthMethod::Password => self.auth_password(handle, server).await?,
            AuthMethod::Key { path } => self.auth_key(handle, server, path).await?,
            AuthMethod::Agent { socket, preferred_key } => {
                self.auth_agent(handle, server, target_id, &socket.target(), &socket.describe(), preferred_key.as_deref())
                    .await?
            }
            AuthMethod::KeyboardInteractive => {
                self.auth_keyboard_interactive(handle, server, interactive).await?;
                self.prompted.lock().unwrap().insert(server.id.clone(), true);
                return Ok(());
            }
        };
        match result {
            russh::client::AuthResult::Success => {
                self.prompted.lock().unwrap().insert(server.id.clone(), false);
                Ok(())
            }
            russh::client::AuthResult::Failure { remaining_methods, partial_success: true }
                if remaining_methods.contains(&MethodKind::KeyboardInteractive) =>
            {
                self.auth_keyboard_interactive(handle, server, interactive).await?;
                self.prompted.lock().unwrap().insert(server.id.clone(), true);
                Ok(())
            }
            russh::client::AuthResult::Failure { .. } => {
                if server.has_secret() {
                    self.forget_secret(server);
                }
                Err(auth_failed())
            }
        }
    }

    async fn auth_password(
        &self,
        handle: &mut Handle<ClientHandler>,
        server: &Server,
    ) -> Result<russh::client::AuthResult, ConnectError> {
        let password = self.secret_for(server).ok_or_else(|| needs_secret(server))?;
        handle
            .authenticate_password(server.user.clone(), password)
            .await
            .map_err(|e| ConnectError::Network(e.to_string()))
    }

    async fn auth_key(
        &self,
        handle: &mut Handle<ClientHandler>,
        server: &Server,
        path: &str,
    ) -> Result<russh::client::AuthResult, ConnectError> {
        let passphrase = self.secret_for(server);
        let key = match load_secret_key(path, passphrase.as_deref()) {
            Ok(key) => key,
            Err(e) => {
                // An encrypted key without its passphrase asks for it.
                let text = e.to_string().to_lowercase();
                if passphrase.is_none() && (text.contains("encrypted") || text.contains("passphrase")) {
                    return Err(needs_secret(server));
                }
                let unreadable = text.contains("no such file") || text.contains("permission") || text.contains("not found");
                if passphrase.is_some() && !unreadable {
                    self.forget_secret(server);
                    return Err(ConnectError::AuthFailed { server_name: server.name.clone() });
                }
                return Err(ConnectError::Other(format!("Could not read the key {path}: {e}")));
            }
        };
        let hash = handle
            .best_supported_rsa_hash()
            .await
            .map_err(|e| ConnectError::Network(e.to_string()))?
            .flatten();
        handle
            .authenticate_publickey(server.user.clone(), PrivateKeyWithHashAlg::new(Arc::new(key), hash))
            .await
            .map_err(|e| ConnectError::Network(e.to_string()))
    }

    /// Ask the agent to sign with its keys, one after another (at most
    /// `MAX_AGENT_KEYS`; the one named by `preferred` alone when set). The
    /// private keys never leave the agent.
    async fn auth_agent(
        &self,
        handle: &mut Handle<ClientHandler>,
        server: &Server,
        target_id: &str,
        socket: &Option<AgentTarget>,
        shown_path: &str,
        preferred: Option<&str>,
    ) -> Result<russh::client::AuthResult, ConnectError> {
        let unavailable = || agent_unavailable(server, shown_path);
        let rejected = |detail: &str| ConnectError::AgentRejected { server_name: server.name.clone(), detail: detail.to_string() };
        let target = socket.as_ref().ok_or_else(unavailable)?;
        let mut agent = connect_agent(target).await.map_err(|_| unavailable())?;
        let identities = agent.request_identities().await.map_err(|_| unavailable())?;
        let mut keys: Vec<PublicKey> = identities
            .into_iter()
            .filter_map(|i| match i {
                AgentIdentity::PublicKey { key, .. } => Some(key),
                AgentIdentity::Certificate { .. } => None,
            })
            .collect();
        if let Some(wanted) = preferred.map(str::trim).filter(|w| !w.is_empty()) {
            let wanted_fingerprint = preferred_fingerprint(wanted);
            keys.retain(|k| Some(k.fingerprint(HashAlg::Sha256).to_string()) == wanted_fingerprint);
            if keys.is_empty() {
                return Err(rejected("the preferred key is not in the agent"));
            }
        }
        if keys.is_empty() {
            return Err(rejected("the agent has no keys"));
        }
        let more_than_tried = keys.len() > MAX_AGENT_KEYS;
        let hash = handle.best_supported_rsa_hash().await.map_err(|e| ConnectError::Network(e.to_string()))?.flatten();
        for key in keys.into_iter().take(MAX_AGENT_KEYS) {
            self.health.update(target_id, |h| h.state = ServerState::WaitingForAgent);
            let signing = tokio::time::timeout(
                AGENT_SIGN_TIMEOUT,
                handle.authenticate_publickey_with(server.user.clone(), key, hash, &mut agent),
            )
            .await;
            self.health.update(target_id, |h| {
                if h.state == ServerState::WaitingForAgent {
                    h.state = ServerState::Connecting;
                }
            });
            match signing {
                Err(_) => return Err(rejected("the agent did not answer within 60 seconds")),
                Ok(Err(e)) => return Err(ConnectError::Network(e.to_string())),
                Ok(Ok(russh::client::AuthResult::Failure { partial_success: false, .. })) => continue,
                Ok(Ok(result)) => return Ok(result),
            }
        }
        Err(rejected(if more_than_tried {
            "no agent key accepted (only the first 5 were tried; set a Preferred key)"
        } else {
            "no agent key accepted"
        }))
    }

    /// Show the Server's questions to the user until it accepts or refuses.
    /// Not interactive, or the dialog cancelled: `SignInRequired`.
    async fn auth_keyboard_interactive(
        &self,
        handle: &mut Handle<ClientHandler>,
        server: &Server,
        interactive: bool,
    ) -> Result<(), ConnectError> {
        let required = || ConnectError::SignInRequired { server_id: server.id.clone(), server_name: server.name.clone() };
        if !interactive {
            return Err(required());
        }
        let network = |e: russh::Error| ConnectError::Network(e.to_string());
        let mut response = handle
            .authenticate_keyboard_interactive_start(server.user.clone(), None)
            .await
            .map_err(network)?;
        loop {
            match response {
                KeyboardInteractiveAuthResponse::Success => return Ok(()),
                KeyboardInteractiveAuthResponse::Failure { .. } => {
                    return Err(ConnectError::AuthFailed { server_name: server.name.clone() });
                }
                KeyboardInteractiveAuthResponse::InfoRequest { name, instructions, prompts } => {
                    if prompts.is_empty() {
                        response = handle.authenticate_keyboard_interactive_respond(Vec::new()).await.map_err(network)?;
                        continue;
                    }
                    let (reply, answer) = tokio::sync::oneshot::channel();
                    let request = SignInRequest {
                        server_id: server.id.clone(),
                        server_name: server.name.clone(),
                        name,
                        instructions,
                        prompts: prompts.into_iter().map(|p| (p.prompt, p.echo)).collect(),
                        reply,
                    };
                    if self.sign_ins.send(request).await.is_err() {
                        return Err(required());
                    }
                    let Some(mut answers) = answer.await.ok().flatten() else { return Err(required()) };
                    response = handle
                        .authenticate_keyboard_interactive_respond(answers.clone())
                        .await
                        .map_err(network)?;
                    answers.iter_mut().for_each(wipe);
                }
            }
        }
    }
}

fn needs_secret(server: &Server) -> ConnectError {
    ConnectError::NeedsSecret { server_id: server.id.clone(), server_name: server.name.clone() }
}

/// An ssh-agent connection, whatever carries it.
type AgentConnection = AgentClient<Box<dyn AgentStream + Send + Unpin>>;

/// Connect to the agent `target` names: a Unix socket path.
#[cfg(unix)]
async fn connect_agent(target: &AgentTarget) -> Result<AgentConnection, russh::keys::Error> {
    match target {
        AgentTarget::Socket(path) => Ok(AgentClient::connect_uds(path).await?.dynamic()),
        AgentTarget::Pageant => Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "Pageant is Windows only").into()),
    }
}

/// Connect to the agent `target` names: Pageant, or a named pipe.
#[cfg(windows)]
async fn connect_agent(target: &AgentTarget) -> Result<AgentConnection, russh::keys::Error> {
    let timed_out = |what: &str| -> russh::keys::Error { std::io::Error::new(std::io::ErrorKind::TimedOut, what.to_string()).into() };
    match target {
        AgentTarget::Pageant => {
            match tokio::time::timeout(Duration::from_secs(10), AgentClient::connect_pageant()).await {
                Ok(client) => Ok(client?.dynamic()),
                Err(_) => Err(timed_out("Pageant did not answer")),
            }
        }
        // `connect_named_pipe` retries for as long as the pipe is busy.
        AgentTarget::Socket(pipe) => {
            match tokio::time::timeout(Duration::from_secs(10), AgentClient::connect_named_pipe(pipe)).await {
                Ok(client) => Ok(client?.dynamic()),
                Err(_) => Err(timed_out("the agent pipe stayed busy")),
            }
        }
    }
}

/// The error of an ssh-agent that cannot be used (no socket, no answer, or
/// not supported on this platform).
fn agent_unavailable(server: &Server, shown_path: &str) -> ConnectError {
    ConnectError::AgentUnavailable { server_name: server.name.clone(), path: shown_path.to_string() }
}

/// The SHA256 fingerprint a Preferred key names: a `SHA256:` fingerprint as
/// typed, or the fingerprint of the `.pub` file at the path.
fn preferred_fingerprint(wanted: &str) -> Option<String> {
    if wanted.starts_with("SHA256:") {
        return Some(wanted.to_string());
    }
    let path = super::server::expand_home(wanted);
    load_public_key(path).ok().map(|k| k.fingerprint(HashAlg::Sha256).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unusable_agent_says_which_socket_was_tried() {
        let server = Server::new("web1", "10.0.0.1", "deploy", AuthMethod::Agent { socket: Default::default(), preferred_key: None });
        let error = agent_unavailable(&server, r"\\.\pipe\openssh-ssh-agent");
        assert_eq!(error.message(), r"ssh-agent not available at \\.\pipe\openssh-ssh-agent");
    }
}
