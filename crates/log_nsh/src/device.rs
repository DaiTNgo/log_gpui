//! Devices: the machines logs are read from, saved once for the whole app.
//!
//! An SSH Device is a `log_core` Server (`servers.json`, the same store and
//! `~/.ssh/config` import the rest of the app uses). ADB, Serial and Telnet
//! Devices, and what a Server does not hold (Default Logs), are kept next to
//! it in `devices.json`.
//!
//! Everything that goes over the network sits behind [`Remote`]: the app
//! uses [`SshRemote`] (log_core's `RemoteHub`); tests use [`FakeRemote`].

use crate::picker::config_dir;
use log_core::glob::{self, Glob};
use log_core::remote::browse;
use log_core::remote::server::{AuthMethod, Origin, Server, ServerStore};
use log_core::remote::ssh_config::{self, Env, RealFs};
use log_core::remote::{ConnectError, Keychain, KnownHosts, RemoteHub, RemoteSession};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};
use log_core::live::{LineSource, RemoteCommandSource, RemoteFileSource, SourceCommand, SourceEvent, SourceHandle, SourceStatus, BreakKind};

/// How the app reaches a Device.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Kind {
    #[default]
    Ssh,
    Adb,
    Serial,
    Telnet,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Ssh, Kind::Adb, Kind::Serial, Kind::Telnet];
    pub fn label(self) -> &'static str {
        match self {
            Kind::Ssh => "SSH",
            Kind::Adb => "ADB",
            Kind::Serial => "Serial",
            Kind::Telnet => "Telnet",
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            Kind::Ssh => "ssh",
            Kind::Adb => "adb",
            Kind::Serial => "serial",
            Kind::Telnet => "telnet",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Kind::Ssh => "Reads files and runs commands on the machine.",
            Kind::Adb => "Reads logcat, and files on the device through adb.",
            Kind::Serial => "Reads whatever the device prints on the port.",
            Kind::Telnet => "Runs a command after signing in; its output is the log.",
        }
    }
}

/// How an SSH Device signs in, as the Settings form shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SignIn {
    Agent,
    Key,
    Password,
}

impl SignIn {
    pub fn label(self) -> &'static str {
        match self {
            SignIn::Agent => "ssh-agent",
            SignIn::Key => "Key file",
            SignIn::Password => "Password",
        }
    }
}

/// One saved Device, as the dock and the Device tab show it.
#[derive(Clone, PartialEq, Debug)]
pub struct Device {
    pub name: String,
    pub kind: Kind,
    pub host: String,
    pub user: String,
    pub port: u16,
    /// SSH: the Server's id in `servers.json`.
    pub server_id: Option<String>,
    pub sign_in: SignIn,
    /// The key file, when `sign_in` is `Key`.
    pub key_path: String,
    /// The Device asks questions after signing in (a one-time code).
    pub asks: bool,
    /// The Jump Server's name.
    pub jump: Option<String>,
    pub tags: Vec<String>,
    /// Paths or globs of this Device's logs (`/var/log/api/*.log`).
    pub default_logs: String,
    /// The `Host` alias of `~/.ssh/config` it was imported from.
    pub imported: Option<String>,
    /// How many Devices go through this one.
    pub jump_for: usize,
    /// ADB: the device's serial; Serial: the port; Telnet: the Log command.
    pub adb_serial: String,
    pub serial_port: String,
    pub baud: u32,
    pub log_command: String,
}

impl Device {
    pub fn new(name: &str, kind: Kind) -> Self {
        Device {
            name: name.to_string(),
            kind,
            host: String::new(),
            user: String::new(),
            port: match kind {
                Kind::Telnet => 23,
                Kind::Adb => 5555,
                _ => 22,
            },
            server_id: None,
            sign_in: SignIn::Agent,
            key_path: String::new(),
            asks: false,
            jump: None,
            tags: Vec::new(),
            default_logs: String::new(),
            imported: None,
            jump_for: 0,
            adb_serial: String::new(),
            serial_port: String::new(),
            baud: 115200,
            log_command: String::new(),
        }
    }

    /// Where it is reached, as the status bar writes it.
    pub fn address(&self) -> String {
        match self.kind {
            Kind::Ssh => {
                let at = if self.user.is_empty() { self.host.clone() } else { format!("{}@{}", self.user, self.host) };
                let port = if self.port == 22 { String::new() } else { format!(":{}", self.port) };
                match &self.jump {
                    Some(j) => format!("{at}{port} via {j}"),
                    None => format!("{at}{port}"),
                }
            }
            Kind::Adb if self.host.is_empty() => format!("adb · USB · {}", self.adb_serial),
            Kind::Adb => format!("adb · Wi-Fi · {}:{}", self.host, self.port),
            Kind::Serial => format!("{} · {} 8N1", self.serial_port, self.baud),
            Kind::Telnet => format!("telnet {}:{}", self.host, self.port),
        }
    }

    /// The tooltip of its row in the dock.
    pub fn full(&self) -> String {
        match self.kind {
            Kind::Ssh if self.jump_for > 0 => format!("Jump Server · {} · used by {}", self.address(), self.jump_for),
            Kind::Ssh => format!("{} · {}", self.address(), self.sign_in.label().to_lowercase()),
            k => format!("{} · {}", k.label(), self.address()),
        }
    }

    /// What "Copy address" of its row's menu copies: the whole address,
    /// with the port even when it is the usual one (`deploy@10.20.4.12:22`);
    /// the ADB serial (or `host:port` over Wi-Fi); the serial port and its
    /// speed.
    pub fn copy_address(&self) -> String {
        match self.kind {
            Kind::Ssh if self.user.is_empty() => format!("{}:{}", self.host, self.port),
            Kind::Ssh => format!("{}@{}:{}", self.user, self.host, self.port),
            Kind::Adb if self.host.is_empty() => self.adb_serial.clone(),
            Kind::Serial => format!("{} {}", self.serial_port, self.baud),
            Kind::Adb | Kind::Telnet => format!("{}:{}", self.host, self.port),
        }
    }

    /// Its short address, on its row in the dock: the host (and port when
    /// not the usual one), the ADB serial, the serial port's name.
    pub fn short(&self) -> String {
        let port = |usual: u16| if self.port == usual { String::new() } else { format!(":{}", self.port) };
        match self.kind {
            Kind::Ssh => format!("{}{}", self.host, port(22)),
            Kind::Adb if self.host.is_empty() => format!("USB · {}", self.adb_serial),
            Kind::Adb => format!("{}:{}", self.host, self.port),
            Kind::Serial => self.serial_port.rsplit('/').next().unwrap_or(&self.serial_port).to_string(),
            Kind::Telnet => format!("{}{}", self.host, port(23)),
        }
    }

    /// Whether the dock's filter finds it: every word typed is in its name,
    /// address, kind or tags (`lab adb`).
    pub fn matches(&self, q: &str) -> bool {
        let hay = format!("{} {} {} {} {}", self.name, self.full(), self.kind.word(), if self.jump_for > 0 { "jump" } else { "" }, self.tags.join(" ")).to_lowercase();
        q.to_lowercase().split_whitespace().all(|w| hay.contains(w))
    }

    /// The folder Files starts in.
    pub fn home(&self) -> String {
        let first = self.default_logs.split([',', ' ']).find(|s| !s.is_empty()).unwrap_or("");
        if !first.is_empty() {
            return dir_of(first);
        }
        match self.kind {
            Kind::Adb => "/sdcard/".to_string(),
            _ => "/var/log/".to_string(),
        }
    }

    /// Only SSH Devices connect for now: ADB, Serial and Telnet are saved and set up, not read.
    pub fn supported(&self) -> bool {
        self.kind == Kind::Ssh
    }
}

/// The folder part of a path: itself when it ends in `/`.
pub fn dir_of(path: &str) -> String {
    if path.ends_with('/') {
        return path.to_string();
    }
    match path.rfind('/') {
        Some(i) => path[..=i].to_string(),
        None => "/".to_string(),
    }
}

/// What `devices.json` keeps of a Device that a Server does not.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Extra {
    pub name: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub default_logs: String,
    #[serde(default)]
    pub adb_serial: String,
    #[serde(default)]
    pub serial_port: String,
    #[serde(default)]
    pub baud: u32,
    #[serde(default)]
    pub log_command: String,
}

/// Every saved Device: the Servers of `servers.json` and the rest of `devices.json`.
pub struct Store {
    pub servers: ServerStore,
    pub extras: Vec<Extra>,
}

fn servers_file() -> PathBuf {
    config_dir().join("servers.json")
}

fn extras_file() -> PathBuf {
    config_dir().join("devices.json")
}

impl Store {
    pub fn load() -> Self {
        let extras = std::fs::read_to_string(extras_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Store { servers: ServerStore::load(&servers_file()), extras }
    }

    pub fn save(&self) -> Result<(), String> {
        let _ = std::fs::create_dir_all(config_dir());
        self.servers.save_to(&servers_file()).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(&self.extras).map_err(|e| e.to_string())?;
        std::fs::write(extras_file(), text).map_err(|e| e.to_string())
    }

    /// Every Device, sorted by name.
    pub fn devices(&self) -> Vec<Device> {
        let mut out = Vec::new();
        for s in &self.servers.servers {
            let mut d = Device::new(&s.name, Kind::Ssh);
            d.host = s.host.clone();
            d.user = s.user.clone();
            d.port = s.port;
            d.server_id = Some(s.id.clone());
            (d.sign_in, d.key_path, d.asks) = match &s.auth {
                AuthMethod::Key { path } => (SignIn::Key, path.clone(), s.needs_sign_in_prompt),
                AuthMethod::Password => (SignIn::Password, String::new(), s.needs_sign_in_prompt),
                AuthMethod::Agent { .. } => (SignIn::Agent, String::new(), s.needs_sign_in_prompt),
                AuthMethod::KeyboardInteractive => (SignIn::Password, String::new(), true),
            };
            d.jump = s.jump_server_id.as_ref().and_then(|id| self.servers.get(id)).map(|j| j.name.clone());
            d.tags = s.tags.clone();
            d.imported = match &s.origin {
                Some(Origin::SshConfig { alias }) => Some(alias.clone()),
                _ => None,
            };
            d.jump_for = self.servers.servers.iter().filter(|o| o.jump_server_id.as_deref() == Some(s.id.as_str())).count();
            if let Some(e) = self.extras.iter().find(|e| e.name == s.name && e.kind == Kind::Ssh) {
                d.default_logs = e.default_logs.clone();
            }
            out.push(d);
        }
        for e in self.extras.iter().filter(|e| e.kind != Kind::Ssh) {
            let mut d = Device::new(&e.name, e.kind);
            d.host = e.host.clone();
            d.user = e.user.clone();
            if e.port != 0 {
                d.port = e.port;
            }
            d.tags = e.tags.clone();
            d.default_logs = e.default_logs.clone();
            d.adb_serial = e.adb_serial.clone();
            d.serial_port = e.serial_port.clone();
            if e.baud != 0 {
                d.baud = e.baud;
            }
            d.log_command = e.log_command.clone();
            out.push(d);
        }
        out.sort_by_key(|d| d.name.to_lowercase());
        out
    }

    fn taken(&self, name: &str) -> bool {
        self.servers.by_name(name).is_some() || self.extras.iter().any(|e| e.name == name && e.kind != Kind::Ssh)
    }

    /// `base`, or `base 2`, `base 3`… when a Device has that name.
    pub fn free_name(&self, base: &str) -> String {
        if !self.taken(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !self.taken(n)).unwrap()
    }

    /// Writes `d` (found by `old_name`), as Device Settings saves it.
    pub fn put(&mut self, old_name: &str, d: &Device) -> Result<(), String> {
        if d.name.trim().is_empty() {
            return Err("A Device needs a name".to_string());
        }
        if d.name != old_name && self.taken(&d.name) {
            return Err(format!("A Device is already called {}", d.name));
        }
        // A Device whose kind changed moves between the two files.
        let old_server = self.servers.by_name(old_name).cloned();
        self.extras.retain(|e| e.name != old_name);
        if d.kind == Kind::Ssh {
            let auth = match d.sign_in {
                SignIn::Agent => AuthMethod::Agent { socket: Default::default(), preferred_key: None },
                SignIn::Key => AuthMethod::Key { path: d.key_path.clone() },
                SignIn::Password if d.asks => AuthMethod::KeyboardInteractive,
                SignIn::Password => AuthMethod::Password,
            };
            let mut s = old_server.clone().unwrap_or_else(|| Server::new(&d.name, &d.host, &d.user, auth.clone()));
            s.name = d.name.clone();
            s.host = d.host.clone();
            s.user = d.user.clone();
            s.port = if d.port == 0 { 22 } else { d.port };
            s.auth = auth;
            s.needs_sign_in_prompt = d.asks;
            s.tags = d.tags.clone();
            s.jump_server_id = d.jump.as_ref().and_then(|j| self.servers.by_name(j)).map(|j| j.id.clone());
            self.servers.save(s).map_err(|e| e.message())?;
            self.extras.push(Extra { name: d.name.clone(), kind: Kind::Ssh, default_logs: d.default_logs.clone(), ..Extra::default() });
        } else {
            if let Some(s) = old_server {
                self.servers.delete(&s.id, Vec::new()).map_err(|e| e.message())?;
            }
            self.extras.push(Extra {
                name: d.name.clone(),
                kind: d.kind,
                host: d.host.clone(),
                user: d.user.clone(),
                port: d.port,
                tags: d.tags.clone(),
                default_logs: d.default_logs.clone(),
                adb_serial: d.adb_serial.clone(),
                serial_port: d.serial_port.clone(),
                baud: d.baud,
                log_command: d.log_command.clone(),
            });
        }
        self.save()
    }

    /// Duplicate: a new Device with everything `name` has (Connection Type,
    /// address, user, sign-in, Jump Server, Default Logs, tags…) under the
    /// name `<name> copy` (`<name> copy 2`… when taken); the name made. Not
    /// copied: where it was imported from (the copy is the user's own), and
    /// a password or passphrase kept in the Keychain (kept by the Server's
    /// id, which the copy does not share).
    pub fn duplicate(&mut self, name: &str) -> Result<String, String> {
        let new = self.free_name(&format!("{name} copy"));
        if let Some(s) = self.servers.by_name(name).cloned() {
            let mut c = s;
            c.id = String::new();
            c.name = new.clone();
            c.origin = None;
            c.remember_secret = false;
            self.servers.save(c).map_err(|e| e.message())?;
            let logs = self.extras.iter().find(|e| e.name == name && e.kind == Kind::Ssh).map(|e| e.default_logs.clone()).unwrap_or_default();
            self.extras.push(Extra { name: new.clone(), kind: Kind::Ssh, default_logs: logs, ..Extra::default() });
        } else {
            let mut e = self.extras.iter().find(|e| e.name == name && e.kind != Kind::Ssh).cloned().ok_or_else(|| format!("No Device called {name}"))?;
            e.name = new.clone();
            self.extras.push(e);
        }
        self.save()?;
        Ok(new)
    }

    /// Deletes a Device (a Jump Server other Devices go through stays).
    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        if let Some(s) = self.servers.by_name(name).cloned() {
            self.servers.delete(&s.id, Vec::new()).map_err(|e| e.message())?;
        }
        self.extras.retain(|e| e.name != name);
        self.save()
    }

    /// Imports every host of `~/.ssh/config` that has no Device yet; the names made.
    pub fn import_ssh_config(&mut self) -> Result<Vec<String>, String> {
        let env = Env::current();
        let Some(parsed) = ssh_config::read_config(&RealFs, &env) else { return Err("No ~/.ssh/config".to_string()) };
        let all = ssh_config::candidates(&parsed, &RealFs, &env, &self.servers);
        let picked: Vec<String> = all.iter().filter(|c| c.error.is_none() && !c.name_taken && self.servers.by_name(&c.name).is_none()).map(|c| c.alias.clone()).collect();
        let report = ssh_config::apply_import(&mut self.servers, &all, &picked, None);
        self.save()?;
        Ok(report.created)
    }

    /// Refresh from config: the imported Device `name` takes what its `Host`
    /// in ~/.ssh/config says now (address, port, user, sign-in, Jump Server).
    /// The changes, as "address a → b"; empty when it is the same.
    pub fn refresh_from_config(&mut self, name: &str) -> Result<Vec<String>, String> {
        let env = Env::current();
        let Some(parsed) = ssh_config::read_config(&RealFs, &env) else { return Err("No ~/.ssh/config".to_string()) };
        let all = ssh_config::candidates(&parsed, &RealFs, &env, &self.servers);
        let Some(i) = self.servers.servers.iter().position(|s| s.name == name) else { return Err(format!("No Device called {name}")) };
        let Some(Origin::SshConfig { alias }) = self.servers.servers[i].origin.clone() else { return Err(format!("{name} was not imported from ~/.ssh/config")) };
        let Some(c) = all.iter().find(|c| c.alias == alias) else { return Err(format!("Host {alias} is no longer in ~/.ssh/config; {name} is kept")) };
        let changes = ssh_config::changes_for(&self.servers.servers[i], c, &self.servers);
        if changes.is_empty() {
            return Ok(Vec::new());
        }
        let fields: Vec<&str> = changes.iter().map(|f| f.field).collect();
        let mut server = self.servers.servers[i].clone();
        ssh_config::apply_changes(&mut server, c, &fields, &self.servers);
        self.servers.servers[i] = server;
        self.save()?;
        Ok(changes.iter().map(|f| f.describe()).collect())
    }

    /// A Device from a Quick Connect string (`ops@10.0.9.14[:port][:/path]`): its name.
    pub fn quick_connect(&mut self, typed: &str) -> Result<(String, Option<String>), String> {
        let typed = typed.trim();
        if let Some(d) = self.devices().into_iter().find(|d| d.name == typed) {
            return Ok((d.name, None));
        }
        let (target, path) = match log_core::remote::quick::parse(typed) {
            Ok(t) => {
                let path = Some(t.path.clone());
                (t, path)
            }
            // No path: `user@host[:port]` alone.
            Err(_) => match log_core::remote::quick::parse(&format!("{typed}:/")) {
                Ok(t) => (t, None),
                Err(e) => return Err(e),
            },
        };
        if let Some(d) = self.devices().into_iter().find(|d| d.host == target.host && (target.user.is_none() || target.user.as_deref() == Some(d.user.as_str()))) {
            return Ok((d.name, path));
        }
        let user = target.user.clone().or_else(log_core::workspace::session::user_name).unwrap_or_default();
        let name = self.free_name(&target.host);
        let mut s = Server::new(&name, &target.host, &user, AuthMethod::Agent { socket: Default::default(), preferred_key: None });
        s.port = target.port.unwrap_or(22);
        s.origin = Some(Origin::QuickConnect);
        self.servers.save(s).map_err(|e| e.message())?;
        self.save()?;
        Ok((name, path))
    }
}

// ----- what goes over the network ---------------------------------------------

/// A file or folder on a Device.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Seconds since the epoch.
    pub modified: Option<u64>,
}

/// What happens while a Device connects.
pub enum ConnEvent {
    /// A step done or under way (`Reached 10.20.4.12:22`).
    Step(String),
    /// The Device asks questions (a one-time code, a password); `None` cancels.
    Ask { title: String, prompts: Vec<(String, bool)>, reply: oneshot::Sender<Option<Vec<String>>> },
    /// A host key never seen before: trust it?
    HostKey { fingerprint: String, reply: oneshot::Sender<bool> },
    /// Connected, with the round trip in ms when measured.
    Ready(Option<u64>),
    Failed(String),
}

/// What is sent to a Shell.
pub enum ShellIn {
    Data(Vec<u8>),
    Resize(u32, u32),
    Close,
}

/// An interactive shell on a Device: what it prints, what it is sent, and
/// the process id of the shell (0 until known), to find its folder.
pub struct Shell {
    pub output: mpsc::UnboundedReceiver<Vec<u8>>,
    pub input: mpsc::UnboundedSender<ShellIn>,
    pub pid: Arc<AtomicU32>,
}

/// Everything the Device tab does over the network. The calls other than
/// `connect` block: call them from `blocking`.
pub trait Remote: Send + Sync {
    /// Starts connecting; what happens comes on `events`, ending with `Ready` or `Failed`.
    fn connect(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>);
    fn disconnect(&self, d: &Device);
    fn list(&self, d: &Device, dir: &str) -> Result<Vec<FileEntry>, String>;
    fn mkdir(&self, d: &Device, path: &str) -> Result<(), String>;
    fn delete(&self, d: &Device, path: &str, is_dir: bool) -> Result<(), String>;
    fn upload(&self, d: &Device, local: &Path, remote: &str, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String>;
    fn download(&self, d: &Device, remote: &str, local: &Path, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String>;
    fn shell(&self, d: &Device, cols: u32, rows: u32) -> Result<Shell, String>;
    /// The folder the shell `pid` is in.
    fn shell_cwd(&self, d: &Device, pid: u32) -> Option<String>;
    /// Runs `command` on the Device (no terminal, its input closed), handing
    /// what it prints to `out` as it comes; then its exit status (`None`
    /// when it was killed or the connection dropped). The Terminal's `!`.
    fn exec(&self, d: &Device, command: &str, out: &mut dyn FnMut(ExecOut)) -> Result<Option<u32>, String> {
        let _ = (command, out);
        Err(format!("{} cannot run commands", d.name))
    }

    /// Follows a file, or runs a command, on the Device as a Live source:
    /// what it reads comes on the handle. `window` is the Live Window.
    fn follow(&self, _d: &Device, _what: &Follow, _window: usize) -> Result<SourceHandle, String> {
        Err("This Device cannot follow files".into())
    }

    /// Like [`Remote::follow`], a Remote File read from its Starting Time
    /// `start` (a span such as `1h`, or a time on the file's clock; None:
    /// its newest lines). A command has none.
    fn follow_from(&self, d: &Device, what: &Follow, window: usize, start: Option<&str>) -> Result<SourceHandle, String> {
        let _ = start;
        self.follow(d, what, window)
    }
}

/// A piece of what a command run with [`Remote::exec`] prints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecOut {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
}

/// What a Live Log Space follows on a Device.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Follow {
    /// A file, by its path on the Device.
    File(String),
    /// A Remote Command (`kubectl logs -f worker`): its output is the log.
    Command(String),
}

static REMOTE: Mutex<Option<Arc<dyn Remote>>> = Mutex::new(None);

/// Sets what the Device tab connects with (tests give a [`FakeRemote`]).
pub fn set_remote(r: Arc<dyn Remote>) {
    *REMOTE.lock().unwrap() = Some(r);
}

pub fn remote() -> Arc<dyn Remote> {
    REMOTE.lock().unwrap().get_or_insert_with(|| Arc::new(SshRemote::new()) as Arc<dyn Remote>).clone()
}

/// The files of `dir` that a glob (the last part of `path`) picks.
pub fn glob_picks(path: &str, entries: &[FileEntry]) -> Vec<String> {
    let pat = Glob::new(&path[dir_of(path).len()..]);
    entries.iter().filter(|e| !e.is_dir && pat.is_match(&e.name)).map(|e| e.name.clone()).collect()
}

/// A Live Glob's files when at most `cap` are read at once: the newest-changed
/// win (then by name); also how many more match and wait.
pub fn glob_newest(path: &str, entries: &[FileEntry], cap: usize) -> (Vec<String>, usize) {
    let pat = Glob::new(&path[dir_of(path).len()..]);
    let mut v: Vec<&FileEntry> = entries.iter().filter(|e| !e.is_dir && pat.is_match(&e.name)).collect();
    v.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
    let waiting = v.len().saturating_sub(cap);
    (v.into_iter().take(cap).map(|e| e.name.clone()).collect(), waiting)
}

pub fn is_glob(path: &str) -> bool {
    glob::is_glob(path)
}

/// `48.2 MB`, as the Files list writes sizes.
pub fn fmt_size(n: u64) -> String {
    const U: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if n < 1000 {
        return format!("{n} B");
    }
    let mut v = n as f64 / 1000.0;
    let mut i = 0;
    while v >= 1000.0 && i < U.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if v < 10.0 { format!("{v:.1} {}", U[i]) } else { format!("{v:.0} {}", U[i]) }
}

/// The first line the shell prints is its process id, then it becomes the login shell.
const PID_MARK: &str = "__LOG_NSH_PID=";
const SHELL_COMMAND: &str = "echo __LOG_NSH_PID=$$; exec \"${SHELL:-/bin/sh}\" -l";

/// Drops the pid line from the start of a shell's output and keeps the pid.
fn strip_pid(buf: &mut Vec<u8>, pid: &AtomicU32) -> Option<Vec<u8>> {
    let text = String::from_utf8_lossy(buf).to_string();
    let Some(at) = text.find(PID_MARK) else {
        // Not there yet: wait for more (up to a line), else give up on it.
        return if buf.len() > 256 { Some(std::mem::take(buf)) } else { None };
    };
    let rest = &text[at + PID_MARK.len()..];
    let Some(end) = rest.find('\n') else { return None };
    pid.store(rest[..end].trim().parse().unwrap_or(0), Ordering::SeqCst);
    let after = rest[end + 1..].as_bytes().to_vec();
    buf.clear();
    Some(after)
}

/// SSH through log_core's `RemoteHub`: one session per Device, shared by Files and the Shell.
pub struct SshRemote {
    hub: Arc<RemoteHub>,
    /// Where each connecting Device's questions go (by Server name).
    asks: Arc<Mutex<HashMap<String, mpsc::UnboundedSender<ConnEvent>>>>,
}

impl SshRemote {
    pub fn new() -> Self {
        let known = Arc::new(Mutex::new(KnownHosts::load(&config_dir().join("known_hosts.json"))));
        let (hub, host_keys) = RemoteHub::new(Arc::new(Keychain), known.clone());
        let asks: Arc<Mutex<HashMap<String, mpsc::UnboundedSender<ConnEvent>>>> = Arc::default();
        // Host keys never seen: the connecting Device's tab asks.
        let a = asks.clone();
        std::thread::spawn(move || {
            while let Ok(req) = host_keys.recv_blocking() {
                let tx = a.lock().unwrap().get(&req.server_name).cloned();
                let Some(tx) = tx else {
                    let _ = req.reply.send(false);
                    continue;
                };
                let (reply, answer) = oneshot::channel();
                let _ = tx.send(ConnEvent::HostKey { fingerprint: req.fingerprint.clone(), reply });
                let ok = answer.blocking_recv().unwrap_or(false);
                if ok {
                    let _ = known.lock().unwrap().save_to(&config_dir().join("known_hosts.json"));
                }
                let _ = req.reply.send(ok);
            }
        });
        // Sign-in Prompts (keyboard-interactive): the same.
        let a = asks.clone();
        let sign_ins = hub.sign_in_requests();
        std::thread::spawn(move || {
            while let Ok(req) = sign_ins.recv_blocking() {
                let tx = a.lock().unwrap().get(&req.server_name).cloned();
                let Some(tx) = tx else {
                    let _ = req.reply.send(None);
                    continue;
                };
                let title = if req.instructions.is_empty() { req.name.clone() } else { req.instructions.clone() };
                let (reply, answer) = oneshot::channel();
                let _ = tx.send(ConnEvent::Ask { title, prompts: req.prompts.clone(), reply });
                let _ = req.reply.send(answer.blocking_recv().unwrap_or(None));
            }
        });
        SshRemote { hub, asks }
    }

    fn session(&self, d: &Device) -> Result<Arc<RemoteSession>, String> {
        let store = Store::load().servers;
        let id = d.server_id.clone().ok_or("Not an SSH Device")?;
        self.hub.handle().block_on(self.hub.session_with(&store, &id, false)).map_err(|e| e.message())
    }
}

impl Default for SshRemote {
    fn default() -> Self {
        Self::new()
    }
}

impl Remote for SshRemote {
    fn connect(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>) {
        let hub = self.hub.clone();
        let asks = self.asks.clone();
        let d = d.clone();
        std::thread::spawn(move || {
            let store = Store::load().servers;
            let Some(id) = d.server_id.clone() else {
                let _ = events.send(ConnEvent::Failed("Not an SSH Device".into()));
                return;
            };
            asks.lock().unwrap().insert(d.name.clone(), events.clone());
            let _ = events.send(ConnEvent::Step(format!("Reaching {}:{}", d.host, d.port)));
            let started = std::time::Instant::now();
            let mut tries = 0;
            let result = loop {
                let r = hub.handle().block_on(hub.session_with(&store, &id, true));
                match r {
                    // A password not in the Keychain: ask for it, then try again.
                    Err(ConnectError::NeedsSecret { .. }) | Err(ConnectError::AuthFailed { .. }) if tries < 3 && d.sign_in != SignIn::Agent => {
                        tries += 1;
                        let (reply, answer) = oneshot::channel();
                        let what = if d.sign_in == SignIn::Key { "Passphrase of the key" } else { "Password" };
                        let _ = events.send(ConnEvent::Ask { title: format!("{} asks for a {}", d.name, what.to_lowercase()), prompts: vec![(what.to_string(), false)], reply });
                        match answer.blocking_recv().ok().flatten() {
                            Some(v) => {
                                if let Some(server) = store.get(&id) {
                                    hub.provide_secret(server, v.first().map(String::as_str).unwrap_or(""));
                                }
                            }
                            None => break Err("Cancelled".to_string()),
                        }
                    }
                    Ok(_) => break Ok(()),
                    Err(e) => break Err(e.message()),
                }
            };
            asks.lock().unwrap().remove(&d.name);
            let _ = events.send(match result {
                // The keepalive's round trip once measured, else how long connecting took.
                Ok(()) => ConnEvent::Ready(Some(hub.health().get(&id).latency.map_or(started.elapsed().as_millis() as u64, |l| l.as_millis() as u64))),
                Err(e) => ConnEvent::Failed(e),
            });
        });
    }

    fn disconnect(&self, d: &Device) {
        if let Some(id) = &d.server_id {
            self.hub.handle().block_on(self.hub.drop_session(id));
        }
    }

    fn list(&self, d: &Device, dir: &str) -> Result<Vec<FileEntry>, String> {
        let s = self.session(d)?;
        let dir = dir.to_string();
        self.hub.handle().block_on(async move {
            let sftp = s.open_sftp().await?;
            let v = browse::list_dir(&sftp, &dir).await?;
            Ok(v.into_iter().map(|e| FileEntry { name: e.name, is_dir: e.is_dir, size: e.size, modified: e.modified }).collect())
        })
    }

    fn mkdir(&self, d: &Device, path: &str) -> Result<(), String> {
        let s = self.session(d)?;
        let path = path.to_string();
        self.hub.handle().block_on(async move {
            let sftp = s.open_sftp().await?;
            sftp.create_dir(path).await.map_err(|e| e.to_string())
        })
    }

    fn delete(&self, d: &Device, path: &str, is_dir: bool) -> Result<(), String> {
        let s = self.session(d)?;
        let path = path.to_string();
        self.hub.handle().block_on(async move {
            let sftp = s.open_sftp().await?;
            if is_dir { sftp.remove_dir(path).await } else { sftp.remove_file(path).await }.map_err(|e| e.to_string())
        })
    }

    fn upload(&self, d: &Device, local: &Path, remote: &str, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String> {
        use std::io::Read;
        use tokio::io::AsyncWriteExt;
        let s = self.session(d)?;
        let mut file = std::fs::File::open(local).map_err(|e| e.to_string())?;
        let total = file.metadata().map(|m| m.len()).unwrap_or(0);
        self.hub.handle().block_on(async {
            let sftp = s.open_sftp().await?;
            let mut out = sftp.create(remote.to_string()).await.map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; 256 * 1024];
            let mut done = 0u64;
            loop {
                let n = file.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n]).await.map_err(|e| e.to_string())?;
                done += n as u64;
                progress(done, total);
            }
            out.shutdown().await.map_err(|e| e.to_string())
        })
    }

    fn download(&self, d: &Device, remote: &str, local: &Path, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String> {
        use std::io::Write;
        use tokio::io::AsyncReadExt;
        let s = self.session(d)?;
        if let Some(p) = local.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let mut out = std::fs::File::create(local).map_err(|e| e.to_string())?;
        self.hub.handle().block_on(async {
            let sftp = s.open_sftp().await?;
            let total = sftp.metadata(remote.to_string()).await.ok().and_then(|m| m.size).unwrap_or(0);
            let mut f = sftp.open(remote.to_string()).await.map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; 256 * 1024];
            let mut done = 0u64;
            loop {
                let n = f.read(&mut buf).await.map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                done += n as u64;
                progress(done, total);
            }
            Ok(())
        })
    }

    fn shell(&self, d: &Device, cols: u32, rows: u32) -> Result<Shell, String> {
        let s = self.session(d)?;
        let (mut out, input) = self.hub.handle().block_on(s.open_shell(cols, rows, Some(SHELL_COMMAND)))?;
        let (otx, orx) = mpsc::unbounded_channel();
        let (itx, mut irx) = mpsc::unbounded_channel::<ShellIn>();
        let pid = Arc::new(AtomicU32::new(0));
        let p = pid.clone();
        self.hub.spawn(async move {
            let mut head = Vec::new();
            let mut found = false;
            while let Some(bytes) = out.next().await {
                if !found {
                    head.extend_from_slice(&bytes);
                    match strip_pid(&mut head, &p) {
                        Some(rest) => {
                            found = true;
                            if !rest.is_empty() && otx.send(rest).is_err() {
                                break;
                            }
                        }
                        None => continue,
                    }
                } else if otx.send(bytes).is_err() {
                    break;
                }
            }
        });
        self.hub.spawn(async move {
            while let Some(m) = irx.recv().await {
                match m {
                    ShellIn::Data(b) => {
                        if input.write(&b).await.is_err() {
                            break;
                        }
                    }
                    ShellIn::Resize(c, r) => {
                        let _ = input.resize(c, r).await;
                    }
                    ShellIn::Close => {
                        input.close().await;
                        break;
                    }
                }
            }
        });
        Ok(Shell { output: orx, input: itx, pid })
    }

    fn follow(&self, d: &Device, what: &Follow, window: usize) -> Result<SourceHandle, String> {
        self.follow_from(d, what, window, None)
    }

    fn follow_from(&self, d: &Device, what: &Follow, window: usize, start: Option<&str>) -> Result<SourceHandle, String> {
        let server_id = d.server_id.clone().ok_or("Not an SSH Device")?;
        let servers = Arc::new(Mutex::new(Store::load().servers));
        let hub = self.hub.clone();
        Ok(match what {
            Follow::File(path) => RemoteFileSource {
                hub,
                servers,
                server_id,
                path: path.clone(),
                name: format!("{}:{path}", d.name),
                window,
                start_time: start.filter(|t| !t.trim().is_empty()).map(str::to_string),
                glob_inodes: None,
                resume: None,
            }
            .spawn(),
            Follow::Command(command) => RemoteCommandSource {
                hub,
                servers,
                server_id,
                command: command.clone(),
                preset: None,
                restart_on_exit: false,
                name: format!("{}$ {command}", d.name),
                window,
                previous: Vec::new(),
            }
            .spawn(),
        })
    }

    fn shell_cwd(&self, d: &Device, pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        let s = self.session(d).ok()?;
        // Linux has /proc; elsewhere (a Mac, BSD) lsof knows.
        let cmd = format!("readlink /proc/{pid}/cwd 2>/dev/null || lsof -a -p {pid} -d cwd -Fn 2>/dev/null | sed -n 's/^n//p'");
        let out = self.hub.handle().block_on(s.exec(&cmd)).ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!text.is_empty()).then(|| if text.ends_with('/') { text } else { format!("{text}/") })
    }

    fn exec(&self, d: &Device, command: &str, out: &mut dyn FnMut(ExecOut)) -> Result<Option<u32>, String> {
        use log_core::remote::ExecEvent;
        let s = self.session(d).map_err(|e| format!("{} is not connected: {e}", d.name))?;
        self.hub.handle().block_on(async {
            let mut run = s.exec_stream(command).await?;
            while let Some(ev) = run.next().await {
                match ev {
                    ExecEvent::Stdout(b) => out(ExecOut::Stdout(b)),
                    ExecEvent::Stderr(b) => out(ExecOut::Stderr(b)),
                    ExecEvent::Exited(code) => return Ok(code),
                }
            }
            Ok(None)
        })
    }
}

/// Where a fake Shell's output goes; emptied, the Shell ends.
type ShellSlot = Arc<Mutex<Option<mpsc::UnboundedSender<Vec<u8>>>>>;

/// A Device in memory, for tests and demos: folders and files are whatever
/// [`FakeRemote::put`] adds; a host with `ask` in it asks a verification
/// code, one with `pw` a password (files cannot be read before it is given), one with `down` cannot be reached; the Shell echoes what is typed
/// and [`FakeRemote::drop_shells`] loses the connection.
#[derive(Default)]
pub struct FakeRemote {
    files: Mutex<HashMap<String, Vec<u8>>>,
    dirs: Mutex<Vec<String>>,
    shells: Mutex<Vec<ShellSlot>>,
    cwd: Mutex<String>,
    pub downloads: Mutex<Vec<String>>,
    /// The network is down: nothing connects or lists.
    down: std::sync::atomic::AtomicBool,
    /// How long an upload takes, in ms.
    upload_ms: std::sync::atomic::AtomicU64,
    /// Every command [`Remote::exec`] ran, oldest first.
    pub ran: Mutex<Vec<String>>,
    /// The files and commands followed, newest last.
    follows: Mutex<Vec<FakeFollow>>,
    /// The Devices whose connection was ended ([`Remote::disconnect`]), in order.
    pub disconnected: Mutex<Vec<String>>,
    /// Each file or command followed, with the Starting Time asked, oldest first.
    pub starts: Mutex<Vec<(String, Option<String>)>>,
    /// The Devices signed in to (a host with `pw` in it asks a password the first time).
    signed: Arc<Mutex<std::collections::HashSet<String>>>,
}

/// One file or command a [`FakeRemote`] follows: what it sends and what the app told it.
struct FakeFollow {
    what: Follow,
    events: async_channel::Sender<SourceEvent>,
    told: Arc<Mutex<Vec<SourceCommand>>>,
}

impl FakeRemote {
    pub fn new() -> Arc<Self> {
        let f = FakeRemote::default();
        *f.cwd.lock().unwrap() = "/var/log/".to_string();
        f.upload_ms.store(150, Ordering::SeqCst);
        Arc::new(f)
    }

    /// Adds a file (and its folders).
    pub fn put(&self, path: &str, content: &str) {
        self.files.lock().unwrap().insert(path.to_string(), content.as_bytes().to_vec());
        let mut dirs = self.dirs.lock().unwrap();
        let mut d = dir_of(path);
        while d.len() > 1 {
            if !dirs.contains(&d) {
                dirs.push(d.clone());
            }
            d = dir_of(&d[..d.len() - 1]);
        }
    }

    /// Deletes a file (its folders stay).
    pub fn remove(&self, path: &str) {
        self.files.lock().unwrap().remove(path);
    }

    /// The folder the Shell says it is in.
    pub fn set_cwd(&self, dir: &str) {
        *self.cwd.lock().unwrap() = dir.to_string();
    }

    /// Ends every Shell, as a lost connection does.
    pub fn drop_shells(&self) {
        for slot in self.shells.lock().unwrap().drain(..) {
            slot.lock().unwrap().take();
        }
    }

    /// Takes the network down (or brings it back).
    pub fn set_down(&self, down: bool) {
        self.down.store(down, Ordering::SeqCst);
    }

    pub fn set_upload_ms(&self, ms: u64) {
        self.upload_ms.store(ms, Ordering::SeqCst);
    }

    /// Sends `event` to every source following `path` (or the command `path`).
    fn send(&self, path: &str, event: SourceEvent) {
        for f in self.follows.lock().unwrap().iter() {
            let on = match &f.what {
                Follow::File(p) | Follow::Command(p) => p == path,
            };
            if on {
                let _ = f.events.try_send(event.clone());
            }
        }
    }

    /// `text` is written at the end of the file `path` (or printed by the
    /// command): its whole lines go to the sources that follow it.
    pub fn grow(&self, path: &str, text: &str) {
        self.files.lock().unwrap().entry(path.to_string()).or_default().extend_from_slice(text.as_bytes());
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let bytes = lines.iter().map(|l| l.len() as u32 + 1).collect();
        self.send(path, SourceEvent::Append { lines, bytes, streams: None });
    }

    /// The connection of the sources that follow `path` drops: they reconnect.
    pub fn lose(&self, path: &str) {
        self.send(path, SourceEvent::Break { kind: BreakKind::Disconnected });
        self.send(path, SourceEvent::Status(SourceStatus::Reconnecting));
    }

    /// Another try to reconnect failed.
    pub fn retry_fails(&self, path: &str) {
        self.send(path, SourceEvent::Status(SourceStatus::Reconnecting));
    }

    /// The connection is back: the sources read on where they stopped.
    pub fn restore(&self, path: &str) {
        self.send(path, SourceEvent::Status(SourceStatus::Live));
    }

    /// The file was rotated: `text` is the start of the new file at `path`.
    pub fn rotate(&self, path: &str, text: &str) {
        self.files.lock().unwrap().insert(path.to_string(), Vec::new());
        self.send(path, SourceEvent::Break { kind: BreakKind::Rotated });
        self.grow(path, text);
    }

    /// What the app told the sources that follow `path`, oldest first.
    pub fn told(&self, path: &str) -> Vec<SourceCommand> {
        self.follows
            .lock()
            .unwrap()
            .iter()
            .filter(|f| matches!(&f.what, Follow::File(p) | Follow::Command(p) if p == path))
            .flat_map(|f| f.told.lock().unwrap().clone())
            .collect()
    }

    /// How many sources follow something now (closed ones left out).
    pub fn following(&self) -> usize {
        self.follows.lock().unwrap().iter().filter(|f| !f.events.is_closed() && !f.told.lock().unwrap().contains(&SourceCommand::Close)).count()
    }
}

impl Remote for FakeRemote {
    fn connect(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>) {
        let d = d.clone();
        let down = self.down.load(Ordering::SeqCst);
        let signed = self.signed.clone();
        std::thread::spawn(move || {
            let _ = events.send(ConnEvent::Step(format!("Reached {}:{}", d.host, d.port)));
            if down || d.host.contains("down") {
                let _ = events.send(ConnEvent::Failed("Network is unreachable".into()));
                return;
            }
            if d.host.contains("pw") {
                let (reply, answer) = oneshot::channel();
                let _ = events.send(ConnEvent::Ask { title: format!("{} asks for a password", d.name), prompts: vec![("Password".into(), false)], reply });
                match answer.blocking_recv().ok().flatten() {
                    Some(v) if v.first().is_some_and(|c| !c.is_empty()) => {
                        signed.lock().unwrap().insert(d.name.clone());
                    }
                    _ => {
                        let _ = events.send(ConnEvent::Failed("Cancelled".into()));
                        return;
                    }
                }
            }
            if d.host.contains("ask") {
                let (reply, answer) = oneshot::channel();
                let _ = events.send(ConnEvent::Ask { title: format!("{} asks a question", d.name), prompts: vec![("Verification code".into(), true)], reply });
                match answer.blocking_recv().ok().flatten() {
                    Some(v) if v.first().is_some_and(|c| !c.is_empty()) => {}
                    _ => {
                        let _ = events.send(ConnEvent::Failed("Cancelled".into()));
                        return;
                    }
                }
            }
            let _ = events.send(ConnEvent::Ready(Some(38)));
        });
    }

    fn disconnect(&self, d: &Device) {
        self.disconnected.lock().unwrap().push(d.name.clone());
        self.drop_shells();
    }

    fn list(&self, _d: &Device, dir: &str) -> Result<Vec<FileEntry>, String> {
        if self.down.load(Ordering::SeqCst) {
            return Err("Connection lost".into());
        }
        let dirs = self.dirs.lock().unwrap();
        if dir != "/" && !dirs.iter().any(|d| d == dir) {
            return Err(format!("No such folder: {dir}"));
        }
        let mut out: Vec<FileEntry> = Vec::new();
        for d in dirs.iter() {
            if d.len() > dir.len() && d.starts_with(dir) && !d[dir.len()..d.len() - 1].contains('/') {
                out.push(FileEntry { name: d[dir.len()..d.len() - 1].to_string(), is_dir: true, size: 0, modified: None });
            }
        }
        for (p, c) in self.files.lock().unwrap().iter() {
            if dir_of(p) == dir {
                out.push(FileEntry { name: p[dir.len()..].to_string(), is_dir: false, size: c.len() as u64, modified: Some(1_796_800_000) });
            }
        }
        out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
        Ok(out)
    }

    fn mkdir(&self, _d: &Device, path: &str) -> Result<(), String> {
        let p = if path.ends_with('/') { path.to_string() } else { format!("{path}/") };
        self.dirs.lock().unwrap().push(p);
        Ok(())
    }

    fn delete(&self, _d: &Device, path: &str, is_dir: bool) -> Result<(), String> {
        if is_dir {
            let p = if path.ends_with('/') { path.to_string() } else { format!("{path}/") };
            self.dirs.lock().unwrap().retain(|d| d != &p);
        } else {
            self.files.lock().unwrap().remove(path);
        }
        Ok(())
    }

    fn upload(&self, _d: &Device, local: &Path, remote: &str, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String> {
        let bytes = std::fs::read(local).map_err(|e| e.to_string())?;
        let n = bytes.len() as u64;
        progress(n / 2, n);
        std::thread::sleep(std::time::Duration::from_millis(self.upload_ms.load(Ordering::SeqCst)));
        self.files.lock().unwrap().insert(remote.to_string(), bytes);
        progress(n, n);
        Ok(())
    }

    fn download(&self, _d: &Device, remote: &str, local: &Path, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String> {
        let bytes = self.files.lock().unwrap().get(remote).cloned().ok_or_else(|| format!("No such file: {remote}"))?;
        if let Some(p) = local.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        std::fs::write(local, &bytes).map_err(|e| e.to_string())?;
        progress(bytes.len() as u64, bytes.len() as u64);
        self.downloads.lock().unwrap().push(remote.to_string());
        Ok(())
    }

    fn shell(&self, d: &Device, _cols: u32, _rows: u32) -> Result<Shell, String> {
        let (otx, orx) = mpsc::unbounded_channel();
        let (itx, mut irx) = mpsc::unbounded_channel::<ShellIn>();
        let prompt = format!("{}@{}:~$ ", d.user, d.name);
        let _ = otx.send(prompt.clone().into_bytes());
        // The output's only sender sits in a slot: emptying it ends the Shell.
        let slot: ShellSlot = Arc::new(Mutex::new(Some(otx)));
        self.shells.lock().unwrap().push(slot.clone());
        // Echo each line typed; a line ends with a new prompt.
        std::thread::spawn(move || {
            while let Some(m) = irx.blocking_recv() {
                match m {
                    ShellIn::Data(b) => {
                        let text = String::from_utf8_lossy(&b).replace('\r', "\r\n");
                        let mut out = text.clone();
                        if text.ends_with('\n') {
                            out.push_str(&prompt);
                        }
                        let sent = slot.lock().unwrap().as_ref().is_some_and(|o| o.send(out.into_bytes()).is_ok());
                        if !sent {
                            break;
                        }
                    }
                    ShellIn::Resize(..) => {}
                    ShellIn::Close => break,
                }
            }
        });
        Ok(Shell { output: orx, input: itx, pid: Arc::new(AtomicU32::new(4242)) })
    }

    /// Like the real sources: the last `window` lines of the file at once,
    /// older ones as the window grows (Load more), new ones as [`FakeRemote::grow`] writes them.
    fn follow(&self, d: &Device, what: &Follow, window: usize) -> Result<SourceHandle, String> {
        if self.down.load(Ordering::SeqCst) {
            return Err("Network is unreachable".into());
        }
        let (events, event_rx) = async_channel::unbounded();
        let (commands, command_rx) = async_channel::unbounded::<SourceCommand>();
        let all: Vec<String> = match what {
            Follow::File(p) => self.files.lock().unwrap().get(p).map(|b| String::from_utf8_lossy(b).lines().map(str::to_string).collect()).unwrap_or_default(),
            Follow::Command(_) => Vec::new(),
        };
        // A Device not signed in yet cannot be read: it says so, and reads on Reconnect.
        let (device, locked) = (d.name.clone(), d.host.contains("pw") && !self.signed.lock().unwrap().contains(&d.name));
        let signed = self.signed.clone();
        if locked {
            let _ = events.try_send(SourceEvent::Status(SourceStatus::NeedsSecret));
        } else {
            let _ = events.try_send(SourceEvent::Status(SourceStatus::Live));
        }
        // The oldest line sent so far.
        let mut first = all.len().saturating_sub(window);
        let tail: Vec<String> = all[first..].to_vec();
        let bytes: Vec<u32> = tail.iter().map(|l| l.len() as u32 + 1).collect();
        let end: u64 = bytes.iter().map(|b| *b as u64).sum();
        if !locked {
            let _ = events.try_send(SourceEvent::Tail { lines: tail.clone(), generation: 0, bytes: bytes.clone(), end_offset: end });
        }
        if first > 0 && !locked {
            let _ = events.try_send(SourceEvent::Break { kind: BreakKind::LeftWindow });
        }
        let told: Arc<Mutex<Vec<SourceCommand>>> = Arc::default();
        let (t2, tx) = (told.clone(), events.clone());
        std::thread::spawn(move || {
            let mut cleared = false;
            let mut locked = locked;
            while let Ok(c) = command_rx.recv_blocking() {
                t2.lock().unwrap().push(c.clone());
                match c {
                    SourceCommand::Close => return,
                    SourceCommand::Reconnect if locked => {
                        if signed.lock().unwrap().contains(&device) {
                            locked = false;
                            let _ = tx.try_send(SourceEvent::Status(SourceStatus::Live));
                            let _ = tx.try_send(SourceEvent::Tail { lines: tail.clone(), generation: 0, bytes: bytes.clone(), end_offset: end });
                        } else {
                            let _ = tx.try_send(SourceEvent::Status(SourceStatus::NeedsSecret));
                        }
                    }
                    SourceCommand::Clear => cleared = true,
                    // A bigger window: older lines, newest of them first sent last.
                    SourceCommand::SetWindow(n) if !cleared && first > 0 => {
                        let held = all.len() - first;
                        let want = n.saturating_sub(held).min(first);
                        if want > 0 {
                            let older: Vec<String> = all[first - want..first].to_vec();
                            first -= want;
                            let bytes = older.iter().map(|l| l.len() as u32 + 1).collect();
                            let _ = tx.try_send(SourceEvent::Backfill { lines: older, generation: 0, bytes });
                        }
                    }
                    _ => {}
                }
            }
        });
        self.follows.lock().unwrap().push(FakeFollow { what: what.clone(), events, told });
        Ok(SourceHandle { events: event_rx, commands })
    }

    /// Notes the Starting Time asked, then follows as [`Remote::follow`] does
    /// (the fake reads the last lines whatever the time).
    fn follow_from(&self, d: &Device, what: &Follow, window: usize, start: Option<&str>) -> Result<SourceHandle, String> {
        let on = match what {
            Follow::File(p) | Follow::Command(p) => p.clone(),
        };
        self.starts.lock().unwrap().push((on, start.map(str::to_string)));
        self.follow(d, what, window)
    }

    fn shell_cwd(&self, _d: &Device, _pid: u32) -> Option<String> {
        Some(self.cwd.lock().unwrap().clone())
    }

    /// `echo …` prints what follows, `false` or `exit N` fails, anything
    /// else prints `ran: <command>`; a Device that cannot be reached fails.
    fn exec(&self, d: &Device, command: &str, out: &mut dyn FnMut(ExecOut)) -> Result<Option<u32>, String> {
        if self.down.load(Ordering::SeqCst) || d.host.contains("down") {
            return Err("Network is unreachable".into());
        }
        self.ran.lock().unwrap().push(command.to_string());
        let c = command.trim();
        if let Some(rest) = c.strip_prefix("echo ") {
            out(ExecOut::Stdout(format!("{}\n", rest.trim_matches(['"', '\''])).into_bytes()));
            return Ok(Some(0));
        }
        if c == "false" {
            return Ok(Some(1));
        }
        if let Some(n) = c.strip_prefix("exit ") {
            out(ExecOut::Stderr(b"exiting\n".to_vec()));
            return Ok(n.trim().parse().ok());
        }
        out(ExecOut::Stdout(format!("ran: {c}\n").into_bytes()));
        Ok(Some(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_finds_by_every_word() {
        let mut d = Device::new("pixel-7", Kind::Adb);
        d.adb_serial = "R58N123ABC".into();
        d.tags = vec!["lab".into(), "android".into()];
        assert!(d.matches("lab adb"));
        assert!(d.matches("R58N"));
        assert!(!d.matches("lab ssh"));
    }

    #[test]
    fn pid_line_is_dropped() {
        let pid = AtomicU32::new(0);
        let mut buf = b"__LOG_NSH_PID=77\r\nlast login\r\n$ ".to_vec();
        assert_eq!(strip_pid(&mut buf, &pid), Some(b"last login\r\n$ ".to_vec()));
        assert_eq!(pid.load(Ordering::SeqCst), 77);
    }

    #[test]
    fn sizes() {
        assert_eq!(fmt_size(48_200_000), "48 MB");
        assert_eq!(fmt_size(1_100_000), "1.1 MB");
        assert_eq!(fmt_size(12), "12 B");
    }

    #[test]
    fn a_glob_reads_its_newest_files_first() {
        let e = |n: &str, m: u64| FileEntry { name: n.into(), is_dir: false, size: 1, modified: Some(m) };
        let v = vec![e("a.log", 1), e("b.log", 3), e("c.txt", 9), e("d.log", 2)];
        assert_eq!(glob_newest("/var/log/*.log", &v, 2), (vec!["b.log".to_string(), "d.log".to_string()], 1));
        assert_eq!(glob_newest("/var/log/*.log", &v, 50).1, 0);
    }
}
