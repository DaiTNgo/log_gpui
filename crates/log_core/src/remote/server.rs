//! Servers: where Remote Files live. Saved once for the whole app and shared
//! by every Project. A Server may go through another Server (a Jump Server),
//! up to four levels deep.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// How many Jump Servers a chain may hold.
pub const MAX_JUMPS: usize = 4;

/// How a Server is logged in to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthMethod {
    /// A private key file (OpenSSH format); the passphrase, if any, is in
    /// the Keychain.
    Key { path: String },
    /// A password kept in the Keychain when the user asked to remember it.
    Password,
    /// Keys held by an ssh-agent; the app only asks the agent to sign.
    Agent {
        #[serde(default)]
        socket: AgentSocket,
        /// A `.pub` path or `SHA256:` fingerprint; when set, only that key
        /// is tried.
        #[serde(default)]
        preferred_key: Option<String>,
    },
    /// Only the questions the server asks (Sign-in Prompts).
    KeyboardInteractive,
}

/// Which ssh-agent socket an `Agent` sign-in talks to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgentSocket {
    /// `SSH_AUTH_SOCK` of the app's process.
    #[default]
    System,
    OnePassword,
    /// macOS only.
    Secretive,
    /// Windows only: PuTTY's Pageant, reached through its window message.
    Pageant,
    Path(String),
}

/// The platform an agent socket is resolved for (a parameter so both
/// platforms' rules can be tested from either).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Unix,
    Windows,
}

impl Os {
    pub const fn current() -> Os {
        if cfg!(windows) { Os::Windows } else { Os::Unix }
    }
}

/// Where an ssh-agent is reached. A distinct case for Pageant, so a user's
/// socket path can never be mistaken for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentTarget {
    Pageant,
    /// A Unix socket path or a Windows named pipe.
    Socket(String),
}

/// What `resolve` returns for Pageant: a name, not a path.
pub const PAGEANT: &str = "pageant";

impl AgentSocket {
    const ONE_PASSWORD: &'static str = "~/Library/Group Containers/2BUA8C4S2C.com.1password/t/agent.sock";
    const SECRETIVE: &'static str = "~/Library/Containers/com.maxgoedjen.Secretive.SecretAgent/Data/socket.ssh";
    /// The Windows OpenSSH agent's pipe, which 1Password also serves.
    const WINDOWS_PIPE: &'static str = r"\\.\pipe\openssh-ssh-agent";

    /// The socket path, `~` expanded; `None` when `System` and
    /// `SSH_AUTH_SOCK` is not set (on Windows `System` falls back to the
    /// OpenSSH pipe). Pageant gives `PAGEANT`.
    pub fn resolve(&self) -> Option<String> {
        self.resolve_on(Os::current(), std::env::var("SSH_AUTH_SOCK").ok())
    }

    pub fn resolve_on(&self, os: Os, ssh_auth_sock: Option<String>) -> Option<String> {
        match self {
            AgentSocket::System => ssh_auth_sock
                .filter(|s| !s.is_empty())
                .or_else(|| (os == Os::Windows).then(|| Self::WINDOWS_PIPE.to_string())),
            AgentSocket::OnePassword => Some(match os {
                Os::Windows => Self::WINDOWS_PIPE.to_string(),
                Os::Unix => expand_home(Self::ONE_PASSWORD),
            }),
            AgentSocket::Secretive => Some(expand_home(Self::SECRETIVE)),
            AgentSocket::Pageant => Some(PAGEANT.to_string()),
            AgentSocket::Path(p) => Some(expand_home(p)),
        }
    }

    /// What to connect to: Pageant, or a socket path / pipe name.
    pub fn target(&self) -> Option<AgentTarget> {
        self.target_on(Os::current(), std::env::var("SSH_AUTH_SOCK").ok())
    }

    pub fn target_on(&self, os: Os, ssh_auth_sock: Option<String>) -> Option<AgentTarget> {
        match self {
            AgentSocket::Pageant => Some(AgentTarget::Pageant),
            other => other.resolve_on(os, ssh_auth_sock).map(AgentTarget::Socket),
        }
    }

    /// Text for messages: the path, or `SSH_AUTH_SOCK` when it is unset.
    pub fn describe(&self) -> String {
        match self {
            AgentSocket::Pageant => "Pageant".into(),
            _ => self.resolve().unwrap_or_else(|| "$SSH_AUTH_SOCK".into()),
        }
    }

    /// The presets that make sense on a platform (whether they exist on this
    /// machine is a separate question).
    pub fn candidate_presets(os: Os) -> Vec<AgentSocket> {
        match os {
            Os::Unix => vec![AgentSocket::System, AgentSocket::OnePassword, AgentSocket::Secretive],
            Os::Windows => vec![AgentSocket::System, AgentSocket::OnePassword, AgentSocket::Pageant],
        }
    }

    /// The presets usable on this machine.
    pub fn available_presets() -> Vec<AgentSocket> {
        Self::available_presets_on(Os::current(), std::env::var("SSH_AUTH_SOCK").ok(), |p| Path::new(p).exists())
    }

    /// On Unix a preset is usable when its socket exists. On Windows the
    /// agents are named pipes (which `exists()` can report absent while the
    /// pipe is busy) or Pageant (a window, not probeable cheaply), so every
    /// candidate is offered and a failed connection says so.
    pub fn available_presets_on(os: Os, ssh_auth_sock: Option<String>, exists: impl Fn(&str) -> bool) -> Vec<AgentSocket> {
        Self::candidate_presets(os)
            .into_iter()
            .filter(|preset| {
                os == Os::Windows || preset.resolve_on(os, ssh_auth_sock.clone()).is_some_and(|p| exists(&p))
            })
            .collect()
    }
}

/// `~` or `~/…` as the home directory.
pub fn expand_home(path: &str) -> String {
    let home = crate::workspace::session::home_dir().map(|h| h.display().to_string()).unwrap_or_default();
    if path == "~" {
        home
    } else if let Some(rest) = path.strip_prefix("~/") {
        crate::local_path::join_like(&home, rest)
    } else {
        path.to_string()
    }
}

/// Where a Server came from, when not typed in by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    /// Imported from this `Host` alias of `~/.ssh/config`.
    SshConfig { alias: String },
    /// Made by typing a Quick Connect string.
    QuickConnect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    /// Name shown everywhere (`prod-web1`).
    pub name: String,
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    pub user: String,
    pub auth: AuthMethod,
    /// The Server this one is reached through.
    #[serde(default)]
    pub jump_server_id: Option<String>,
    /// Whether the password or passphrase is kept in the Keychain.
    #[serde(default)]
    pub remember_secret: bool,
    /// Seconds between keepalives (`KEEPALIVE_SECS_RANGE`).
    #[serde(default = "default_keepalive_secs")]
    pub keepalive_interval_secs: u32,
    /// Unanswered keepalives before the connection counts as lost
    /// (`KEEPALIVE_MISSED_RANGE`).
    #[serde(default = "default_keepalive_missed")]
    pub keepalive_max_missed: u32,
    /// The Server Group it is listed under.
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub origin: Option<Origin>,
    /// Set when the last connection needed Sign-in Prompts: such a Server is
    /// never reconnected by itself.
    #[serde(default)]
    pub needs_sign_in_prompt: bool,
}

/// Allowed keepalive intervals, in seconds.
pub const KEEPALIVE_SECS_RANGE: std::ops::RangeInclusive<u32> = 5..=300;
/// Allowed numbers of missed keepalives.
pub const KEEPALIVE_MISSED_RANGE: std::ops::RangeInclusive<u32> = 1..=10;

fn default_port() -> u16 {
    22
}

fn default_keepalive_secs() -> u32 {
    30
}

fn default_keepalive_missed() -> u32 {
    3
}

impl Server {
    pub fn new(name: &str, host: &str, user: &str, auth: AuthMethod) -> Self {
        Self {
            id: String::new(),
            name: name.to_string(),
            host: host.to_string(),
            port: 22,
            user: user.to_string(),
            auth,
            jump_server_id: None,
            remember_secret: false,
            keepalive_interval_secs: default_keepalive_secs(),
            keepalive_max_missed: default_keepalive_missed(),
            group: None,
            tags: Vec::new(),
            origin: None,
            needs_sign_in_prompt: false,
        }
    }

    /// Whether this sign-in uses a password or passphrase from the Keychain.
    pub fn has_secret(&self) -> bool {
        matches!(self.auth, AuthMethod::Password | AuthMethod::Key { .. })
    }

    /// `host:port`, the identity of a host key.
    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    /// Account name of the secret in the Keychain.
    pub fn secret_account(&self) -> String {
        match self.auth {
            AuthMethod::Password => format!("{}:password", self.id),
            AuthMethod::Key { .. } | AuthMethod::Agent { .. } | AuthMethod::KeyboardInteractive => {
                format!("{}:passphrase", self.id)
            }
        }
    }
}

/// Why a Server cannot be saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerError {
    BlankName,
    DuplicateName,
    BlankHost,
    BlankUser,
    KeepaliveInterval,
    KeepaliveMissed,
    UnknownJumpServer,
    JumpLoop,
    TooManyJumps,
    /// The typed port is not a number from 1 to 65535.
    InvalidPort,
    /// The Server is used by something and cannot be deleted; lists what.
    InUse(Vec<String>),
    NotFound,
}

impl ServerError {
    pub fn message(&self) -> String {
        match self {
            ServerError::BlankName => "Enter a name".into(),
            ServerError::DuplicateName => "A Server with this name already exists".into(),
            ServerError::BlankHost => "Enter an address".into(),
            ServerError::BlankUser => "Enter a user".into(),
            ServerError::KeepaliveInterval => {
                format!("Keepalive interval must be {} to {} seconds", KEEPALIVE_SECS_RANGE.start(), KEEPALIVE_SECS_RANGE.end())
            }
            ServerError::KeepaliveMissed => {
                format!("Missed keepalives must be {} to {}", KEEPALIVE_MISSED_RANGE.start(), KEEPALIVE_MISSED_RANGE.end())
            }
            ServerError::UnknownJumpServer => "The Jump Server does not exist".into(),
            ServerError::JumpLoop => "The Jump Server chain loops back on itself".into(),
            ServerError::TooManyJumps => format!("A chain may have at most {MAX_JUMPS} Jump Servers"),
            ServerError::InUse(users) => format!("Used by: {}", users.join(", ")),
            ServerError::NotFound => "Server not found".into(),
            ServerError::InvalidPort => "Port must be 1\u{2013}65535".into(),
        }
    }

    /// The field of the Server form the error is about; `None` for errors
    /// about the Server as a whole (in use, not found).
    pub fn field(&self) -> Option<ServerField> {
        match self {
            ServerError::BlankName | ServerError::DuplicateName => Some(ServerField::Name),
            ServerError::BlankHost => Some(ServerField::Host),
            ServerError::InvalidPort => Some(ServerField::Port),
            ServerError::BlankUser => Some(ServerField::User),
            ServerError::KeepaliveInterval => Some(ServerField::KeepaliveInterval),
            ServerError::KeepaliveMissed => Some(ServerField::KeepaliveMissed),
            ServerError::UnknownJumpServer | ServerError::JumpLoop | ServerError::TooManyJumps => {
                Some(ServerField::JumpServer)
            }
            ServerError::InUse(_) | ServerError::NotFound => None,
        }
    }
}

/// A field of the Server form, for showing an error next to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ServerField {
    Name,
    Host,
    Port,
    User,
    KeepaliveInterval,
    KeepaliveMissed,
    JumpServer,
}

/// The port typed in the Server form: empty means 22.
pub fn parse_port(text: &str) -> Result<u16, ServerError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(22);
    }
    match text.parse::<u16>() {
        Ok(port) if port > 0 => Ok(port),
        _ => Err(ServerError::InvalidPort),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerStore {
    pub servers: Vec<Server>,
    #[serde(default)]
    next_id: u64,
}

impl ServerStore {
    pub fn get(&self, id: &str) -> Option<&Server> {
        self.servers.iter().find(|s| s.id == id)
    }

    pub fn by_name(&self, name: &str) -> Option<&Server> {
        self.servers.iter().find(|s| s.name == name)
    }

    /// The Jump Servers of `id`, outermost first, then `id` itself last.
    /// `Err(JumpLoop)` when the chain loops.
    pub fn chain(&self, id: &str) -> Result<Vec<&Server>, ServerError> {
        let mut chain = Vec::new();
        let mut current = self.get(id).ok_or(ServerError::NotFound)?;
        loop {
            if chain.iter().any(|s: &&Server| s.id == current.id) {
                return Err(ServerError::JumpLoop);
            }
            chain.push(current);
            match &current.jump_server_id {
                Some(next) => current = self.get(next).ok_or(ServerError::UnknownJumpServer)?,
                None => break,
            }
        }
        chain.reverse();
        Ok(chain)
    }

    /// Check `server` as it would be saved, replacing `server.id` if it exists.
    pub fn validate(&self, server: &Server) -> Result<(), ServerError> {
        match self.validate_all(server).into_iter().next() {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Every reason `server` cannot be saved, at most one per field, in
    /// form order.
    pub fn validate_all(&self, server: &Server) -> Vec<ServerError> {
        let mut errors = Vec::new();
        if server.name.trim().is_empty() {
            errors.push(ServerError::BlankName);
        } else if self.servers.iter().any(|s| s.name == server.name && s.id != server.id) {
            errors.push(ServerError::DuplicateName);
        }
        if server.host.trim().is_empty() {
            errors.push(ServerError::BlankHost);
        }
        if server.user.trim().is_empty() {
            errors.push(ServerError::BlankUser);
        }
        if !KEEPALIVE_SECS_RANGE.contains(&server.keepalive_interval_secs) {
            errors.push(ServerError::KeepaliveInterval);
        }
        if !KEEPALIVE_MISSED_RANGE.contains(&server.keepalive_max_missed) {
            errors.push(ServerError::KeepaliveMissed);
        }
        if let Err(e) = self.validate_chain(server) {
            errors.push(e);
        }
        errors
    }

    /// The Jump Server chain of `server` as it would be after saving, and
    /// of the Servers that go through it.
    fn validate_chain(&self, server: &Server) -> Result<(), ServerError> {
        // Walk the chain as it would be after saving.
        let mut seen = vec![server.id.as_str()];
        let mut depth = 0;
        let mut next = server.jump_server_id.as_deref();
        while let Some(id) = next {
            if seen.contains(&id) {
                return Err(ServerError::JumpLoop);
            }
            seen.push(id);
            depth += 1;
            if depth > MAX_JUMPS {
                return Err(ServerError::TooManyJumps);
            }
            let jump = self.get(id).ok_or(ServerError::UnknownJumpServer)?;
            next = jump.jump_server_id.as_deref();
        }
        // Servers that go through this one also grow longer by its chain.
        let own_depth = depth;
        for other in &self.servers {
            if other.id == server.id {
                continue;
            }
            // Depth of `other` through the modified `server`.
            let mut hops = 0;
            let mut cur = other.jump_server_id.as_deref();
            let mut guard = 0;
            while let Some(id) = cur {
                hops += 1;
                if id == server.id {
                    hops += own_depth;
                    if hops > MAX_JUMPS {
                        return Err(ServerError::TooManyJumps);
                    }
                    break;
                }
                cur = self.get(id).and_then(|s| s.jump_server_id.as_deref());
                guard += 1;
                if guard > 64 {
                    break;
                }
            }
        }
        Ok(())
    }

    /// Add or replace (same `id`) a Server. A new one gets an id.
    pub fn save(&mut self, mut server: Server) -> Result<String, ServerError> {
        if server.id.is_empty() {
            self.next_id += 1;
            server.id = format!("srv-{}", self.next_id);
        } else if self.get(&server.id).is_none() {
            return Err(ServerError::NotFound);
        }
        self.validate(&server)?;
        let id = server.id.clone();
        match self.servers.iter_mut().find(|s| s.id == id) {
            Some(slot) => *slot = server,
            None => self.servers.push(server),
        }
        Ok(id)
    }

    /// Delete a Server unless another Server goes through it or `used_by`
    /// (what else uses it, supplied by the caller) is not empty.
    pub fn delete(&mut self, id: &str, used_by: Vec<String>) -> Result<Server, ServerError> {
        let mut users = used_by;
        for s in &self.servers {
            if s.jump_server_id.as_deref() == Some(id) {
                users.push(format!("Jump Server of {}", s.name));
            }
        }
        if !users.is_empty() {
            return Err(ServerError::InUse(users));
        }
        let pos = self.servers.iter().position(|s| s.id == id).ok_or(ServerError::NotFound)?;
        Ok(self.servers.remove(pos))
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        self.back_up_before_new_sign_in(path);
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        crate::fs_util::write_atomic(path, json.as_bytes())
    }

    /// The first time a Server using Agent or keyboard-interactive is about
    /// to be written, keep the file as the previous version could read it
    /// (`servers.v1.json`, next to it) so removing this feature can restore
    /// it. Never overwrites an existing backup.
    fn back_up_before_new_sign_in(&self, path: &Path) {
        let uses_new = self
            .servers
            .iter()
            .any(|s| matches!(s.auth, AuthMethod::Agent { .. } | AuthMethod::KeyboardInteractive));
        if !uses_new {
            return;
        }
        let backup = path.with_file_name("servers.v1.json");
        if backup.exists() {
            return;
        }
        let Ok(old) = std::fs::read_to_string(path) else { return };
        if old.contains("\"Agent\"") || old.contains("KeyboardInteractive") {
            return;
        }
        let _ = std::fs::write(backup, old);
    }
}

#[cfg(test)]
mod agent_socket_tests {
    use super::*;

    const PIPE: &str = r"\\.\pipe\openssh-ssh-agent";

    #[test]
    fn windows_system_agent_is_the_openssh_pipe_without_ssh_auth_sock() {
        assert_eq!(AgentSocket::System.resolve_on(Os::Windows, None).as_deref(), Some(PIPE));
        assert_eq!(AgentSocket::System.resolve_on(Os::Windows, Some(String::new())).as_deref(), Some(PIPE));
    }

    #[test]
    fn ssh_auth_sock_still_wins_on_windows() {
        assert_eq!(AgentSocket::System.resolve_on(Os::Windows, Some(r"\\.\pipe\other".into())).as_deref(), Some(r"\\.\pipe\other"));
    }

    #[test]
    fn unix_system_agent_without_ssh_auth_sock_is_unresolved() {
        assert_eq!(AgentSocket::System.resolve_on(Os::Unix, None), None);
    }

    #[test]
    fn windows_one_password_is_the_openssh_pipe() {
        assert_eq!(AgentSocket::OnePassword.resolve_on(Os::Windows, None).as_deref(), Some(PIPE));
    }

    #[test]
    fn pageant_resolves_to_a_name_not_a_path() {
        assert_eq!(AgentSocket::Pageant.resolve_on(Os::Windows, None).as_deref(), Some("pageant"));
        assert_eq!(AgentSocket::Pageant.describe(), "Pageant");
    }

    #[test]
    fn windows_offers_pageant_and_not_secretive() {
        let presets = AgentSocket::candidate_presets(Os::Windows);
        assert!(presets.contains(&AgentSocket::Pageant));
        assert!(!presets.contains(&AgentSocket::Secretive));
    }

    #[test]
    fn unix_offers_secretive_and_not_pageant() {
        let presets = AgentSocket::candidate_presets(Os::Unix);
        assert!(presets.contains(&AgentSocket::Secretive));
        assert!(!presets.contains(&AgentSocket::Pageant));
    }

    #[test]
    fn windows_offers_every_preset_without_probing_the_filesystem() {
        let presets = AgentSocket::available_presets_on(Os::Windows, None, |_| false);
        assert_eq!(presets, AgentSocket::candidate_presets(Os::Windows));
        assert!(presets.contains(&AgentSocket::OnePassword));
    }

    #[test]
    fn unix_keeps_only_presets_whose_socket_exists() {
        let presets = AgentSocket::available_presets_on(Os::Unix, Some("/run/agent".into()), |p| p == "/run/agent");
        assert_eq!(presets, vec![AgentSocket::System]);
    }

    #[test]
    fn pageant_is_a_target_of_its_own_and_a_path_named_pageant_is_not_it() {
        assert_eq!(AgentSocket::Pageant.target_on(Os::Windows, None), Some(AgentTarget::Pageant));
        assert_eq!(
            AgentSocket::Path("pageant".into()).target_on(Os::Windows, None),
            Some(AgentTarget::Socket("pageant".into()))
        );
    }

    #[test]
    fn home_joins_with_one_separator_style() {
        use crate::local_path::join_like;
        assert_eq!(join_like(r"C:\Users\me", ".ssh/id"), r"C:\Users\me\.ssh\id");
        assert_eq!(join_like("/home/me", ".ssh/id"), "/home/me/.ssh/id");
    }

    #[test]
    fn an_explicit_pipe_path_is_kept() {
        let socket = AgentSocket::Path(r"\\.\pipe\my-agent".into());
        assert_eq!(socket.resolve_on(Os::Windows, None).as_deref(), Some(r"\\.\pipe\my-agent"));
    }
}
