//! Devices: the machines logs are read from, saved once for the whole app.
//!
//! An SSH Device is a `log_core` Server (`servers.json`, the same store and
//! `~/.ssh/config` import the rest of the app uses). ADB, Serial and Telnet
//! Devices, and what a Server does not hold (Default Logs, Device
//! Variables), are kept next to it in `devices.json`.
//!
//! Everything that goes over the network sits behind [`Remote`]: the app
//! uses [`SshRemote`] (log_core's `RemoteHub`); tests use [`FakeRemote`].
//!
//! The model is here; [`store`] keeps it, [`remote`] is what goes over the
//! network, [`ssh`] and `fake` are its two sides.

pub mod adb;
pub mod browser_launch;
pub mod browser_url;
mod remote;
mod ssh;
mod store;
#[cfg(any(test, feature = "testing"))]
mod fake;
#[cfg(any(test, feature = "testing"))]
mod fake_shell;

pub use adb::{AdbInfo, AdbRemote, LogcatSpec};
pub use remote::{
    CANCELLED, ConnEvent, ExecOut, FileEntry, FileStat, Follow, PairError, Paired, Pipe, Remote, ResumeFrom, Router, Shell, ShellIn, Wrote, beside, download_until, glob_newest, glob_picks, is_glob, local_meta, mode_to_set, remote, set_local_mtime, set_remote, write_tag,
};
pub use ssh::SshRemote;
pub use store::{HOST_MESSAGE, Invalid, PORT_MESSAGE, Store, free_name_by};
#[cfg(any(test, feature = "testing"))]
pub use fake::FakeRemote;

use serde::{Deserialize, Serialize};

/// How the app reaches a Device.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Kind {
    #[default]
    Ssh,
    Adb,
    Serial,
    Telnet,
    /// A Chromium browser reached over its remote debugging port (CDP).
    Browser,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Ssh, Kind::Adb, Kind::Serial, Kind::Telnet, Kind::Browser];
    pub fn label(self) -> &'static str {
        match self {
            Kind::Ssh => "SSH",
            Kind::Adb => "ADB",
            Kind::Serial => "Serial",
            Kind::Telnet => "Telnet",
            Kind::Browser => "Browser",
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            Kind::Ssh => "ssh",
            Kind::Adb => "adb",
            Kind::Serial => "serial",
            Kind::Telnet => "telnet",
            Kind::Browser => "browser",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Kind::Ssh => "Reads files and runs commands on the machine.",
            Kind::Adb => "Reads logcat, and files on the device through adb.",
            Kind::Serial => "Reads whatever the device prints on the port.",
            Kind::Telnet => "Runs a command after signing in; its output is the log.",
            Kind::Browser => "Reads the Console of the tabs of Chrome or Edge.",
        }
    }
    /// Whether a Device of this type has a Device Shell (`ssh`, `adb shell`):
    /// SSH and ADB. The others' tab is the part that chooses what to read.
    /// The one place that says so.
    pub fn has_shell(self) -> bool {
        matches!(self, Kind::Ssh | Kind::Adb)
    }
    /// Whether a Device of this type has Device Files (and Transfers): SSH
    /// and ADB.
    pub fn has_files(self) -> bool {
        matches!(self, Kind::Ssh | Kind::Adb)
    }
    /// Whether a Device of this type runs Terminal Commands: only SSH and
    /// ADB. The Commands tab's "Connection Types" row, "Run on" and the run
    /// errors ask here.
    pub fn runs_commands(self) -> bool {
        matches!(self, Kind::Ssh | Kind::Adb)
    }
    /// Whether this Connection Type is built: SSH, ADB and Browser for now.
    /// The one place that says so (devices-review 04): Add Device shows the
    /// others greyed, "not built yet", and `devices.add` refuses them; a
    /// Device already saved with one keeps it.
    pub fn built(self) -> bool {
        matches!(self, Kind::Ssh | Kind::Adb | Kind::Browser)
    }
    /// The types that run commands, in the order of [`Kind::ALL`].
    pub fn command_kinds() -> Vec<Kind> {
        Kind::ALL.into_iter().filter(|k| k.runs_commands()).collect()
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
    /// Its Device Variables, in the order written: `log_dir` →
    /// `/srv/api/logs`. A Terminal Command run on it gets `{log_dir}` filled
    /// with the value instead of asking for it (see [`Device::fills`]).
    pub variables: Vec<(String, String)>,
    /// The `Host` alias of `~/.ssh/config` it was imported from.
    pub imported: Option<String>,
    /// How many Devices go through this one.
    pub jump_for: usize,
    /// ADB: the device's serial; Serial: the port; Telnet: the Log command.
    pub adb_serial: String,
    pub serial_port: String,
    pub baud: u32,
    pub log_command: String,
    /// Browser: the browser program "Open a browser" starts (empty: the
    /// Chrome or Edge found on this computer). Only the user sets it: no
    /// Command or MCP argument reaches it, as it names a program the app runs.
    pub browser_path: String,
    /// "Agents may use this Device": an agent over MCP may connect it, run
    /// Transfer and Terminal Commands on it (with Allow devices on). Off by
    /// default and for Devices imported from `~/.ssh/config`; never changed
    /// over MCP (`mcp::gate::BLOCKED_DEVICE_FIELDS`).
    pub agents: bool,
    /// ADB: the buffers a Logcat of it reads unless chosen there (empty:
    /// main, system, crash). Its default app is the Device Variable
    /// `package` ([`Device::app`]).
    pub logcat_buffers: Vec<String>,
    /// ADB: the Advanced options a new Logcat of it starts with (Device
    /// Settings › Logcat › Advanced…); all defaults: a plain Logcat.
    pub logcat_advanced: log_core::adb::advanced::LogcatAdvanced,
}

/// The Device Variable that holds an ADB Device's default app: a Logcat
/// reads it, and the Android Command Set's `{package}` is filled with it.
pub const APP_VAR: &str = "package";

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
                Kind::Browser => 9222,
                _ => 22,
            },
            server_id: None,
            sign_in: SignIn::Agent,
            key_path: String::new(),
            asks: false,
            jump: None,
            tags: Vec::new(),
            default_logs: String::new(),
            variables: Vec::new(),
            imported: None,
            jump_for: 0,
            adb_serial: String::new(),
            serial_port: String::new(),
            baud: 115200,
            log_command: String::new(),
            browser_path: String::new(),
            agents: false,
            logcat_buffers: Vec::new(),
            logcat_advanced: Default::default(),
        }
    }

    /// The name Add gives this Device when its Name is empty, before it is made free: SSH and
    /// Telnet the host, a Browser `browser-<port>`, ADB the serial (or, over Wi-Fi, the address),
    /// Serial its port. Empty when there is nothing to name it by yet.
    pub fn default_name(&self) -> String {
        match self.kind {
            Kind::Ssh | Kind::Telnet => self.host.trim().to_string(),
            Kind::Browser if self.port == 0 => String::new(),
            Kind::Browser => format!("browser-{}", self.port),
            Kind::Adb => [self.adb_serial.trim(), self.host.trim()].into_iter().find(|s| !s.is_empty()).unwrap_or_default().to_string(),
            Kind::Serial => self.serial_port.trim().to_string(),
        }
    }

    /// Changes the Connection Type, as the form's "Connect with" does: the port goes to the new
    /// kind's usual one (22, 23, 5555, 9222) while it still holds the old kind's usual one, so a
    /// port the user typed stays. Host and the other fields keep their text.
    pub fn set_kind(&mut self, kind: Kind) {
        if self.port == Device::new("", self.kind).port {
            self.port = Device::new("", kind).port;
        }
        self.kind = kind;
    }

    /// How an SSH Device signs in, as a Server keeps it.
    pub fn auth(&self) -> log_core::remote::server::AuthMethod {
        use log_core::remote::server::AuthMethod;
        match self.sign_in {
            SignIn::Agent => AuthMethod::Agent { socket: Default::default(), preferred_key: None },
            SignIn::Key => AuthMethod::Key { path: self.key_path.clone() },
            SignIn::Password if self.asks => AuthMethod::KeyboardInteractive,
            SignIn::Password => AuthMethod::Password,
        }
    }

    /// ADB: its default app (the Device Variable `package`) as written,
    /// empty for none. It may name several apps (`com.a, com.b`): see
    /// [`Device::apps`].
    pub fn app(&self) -> &str {
        self.var(APP_VAR).map(str::trim).unwrap_or("")
    }

    /// ADB: its default apps, the Device Variable `package` read as a list
    /// (separated by commas or spaces); empty for none.
    pub fn apps(&self) -> Vec<String> {
        adb::parse_packages(self.app())
    }

    /// ADB: the app the Android commands' `{package}` stands for: the first
    /// of its default apps, or None.
    pub fn first_app(&self) -> Option<String> {
        self.apps().into_iter().next()
    }

    /// Sets its default app (empty: none), as the Device Variable `package`.
    pub fn set_app(&mut self, app: &str) {
        let app = app.trim();
        self.variables.retain(|(n, _)| n != APP_VAR);
        if !app.is_empty() {
            self.variables.push((APP_VAR.to_string(), app.to_string()));
        }
    }

    /// ADB: the Logcat it reads when nothing else is chosen: its buffers and default app.
    pub fn logcat(&self) -> LogcatSpec {
        LogcatSpec { buffers: self.logcat_buffers.clone(), packages: self.apps(), advanced: self.logcat_advanced.clone() }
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
            Kind::Browser => self.browser_addr(),
        }
    }

    /// Browser: `host:port` of the remote debugging port (the host is
    /// 127.0.0.1 when none is written).
    fn browser_addr(&self) -> String {
        let host = if self.host.is_empty() { "127.0.0.1" } else { self.host.as_str() };
        format!("{host}:{}", self.port)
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
            Kind::Browser => self.browser_addr(),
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
            Kind::Browser => self.browser_addr(),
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

    /// The value of its Device Variable `name`.
    pub fn var(&self, name: &str) -> Option<&str> {
        self.variables.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// Whether this Device fills a Terminal Command's `{name}` itself, so it
    /// is not asked when the command runs here: `{device}`, `{user}`, and
    /// each of its Device Variables.
    pub fn fills(&self, name: &str) -> bool {
        name == "device" || name == "user" || self.var(name).is_some()
    }

    /// Only Devices of a type that is built (SSH, ADB and Browser for now)
    /// connect: ADB, Serial and Telnet are saved and set up, not read
    /// ([`Kind::built`]). What a connected one has (a Shell, Files, commands)
    /// is [`Kind::has_shell`], [`Kind::has_files`] and [`Kind::runs_commands`].
    pub fn supported(&self) -> bool {
        self.kind.built()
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

/// Device Variables as the Settings form shows them: one `name = value` a line.
pub fn vars_text(vars: &[(String, String)]) -> String {
    vars.iter().map(|(n, v)| format!("{n} = {v}")).collect::<Vec<_>>().join("\n")
}

/// A line of the Variables field that is not kept, and why.
#[derive(Clone, PartialEq, Debug)]
pub struct NotKept {
    /// Its line in the field, from 1.
    pub line: usize,
    /// The line as typed (trimmed).
    pub text: String,
    pub why: String,
}

/// Device Variables from what the Settings form holds: one `name = value` a
/// line (blank lines and `#` lines are skipped; the value is trimmed and may
/// hold `=`). A name is letters, digits, `_` and `-`; not only digits nor
/// `args` (those are what is typed after a command), nor `device` or
/// `user` (the Device's own). The good lines, and every line not kept, in
/// order: a bad one, and one whose name is written again below (the last
/// value is kept).
pub fn parse_vars(text: &str) -> (Vec<(String, String)>, Vec<NotKept>) {
    // Each kept name with its line, to name the line a later one replaces.
    let mut out: Vec<(usize, String, String)> = Vec::new();
    let mut bad: Vec<NotKept> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let why = match line.split_once('=') {
            None => Some("write name = value".to_string()),
            Some((n, v)) => {
                let n = n.trim();
                if n.is_empty() || !n.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
                    Some("a name is letters, digits, - and _".to_string())
                } else if n.chars().all(|c| c.is_ascii_digit()) || n == "args" {
                    Some(format!("{n} is what is typed after the command"))
                } else if n == "device" || n == "user" {
                    Some(format!("{n} is the Device's own"))
                } else {
                    if let Some(at) = out.iter().position(|(_, o, _)| o == n) {
                        let (was, _, _) = out.remove(at);
                        let old = text.lines().nth(was).unwrap_or("").trim().to_string();
                        bad.push(NotKept { line: was + 1, text: old, why: format!("{n} is written again below") });
                    }
                    out.push((i, n.to_string(), v.trim().to_string()));
                    None
                }
            }
        };
        if let Some(why) = why {
            bad.push(NotKept { line: i + 1, text: line.to_string(), why });
        }
    }
    bad.sort_by_key(|b| b.line);
    (out.into_iter().map(|(_, n, v)| (n, v)).collect(), bad)
}

/// How many lines not kept the Settings form names before "and N more".
pub const NOT_KEPT_SHOWN: usize = 3;

/// What the Settings form says under the Variables field of the lines not
/// kept: "Not kept: `log dir = /x` (a name is letters, digits, - and _)",
/// one a line, at most [`NOT_KEPT_SHOWN`], then "and N more".
pub fn not_kept_text(bad: &[NotKept]) -> Vec<String> {
    let mut out: Vec<String> = bad.iter().take(NOT_KEPT_SHOWN).map(|b| format!("Not kept: `{}` ({})", b.text, b.why)).collect();
    if bad.len() > NOT_KEPT_SHOWN {
        out.push(format!("and {} more", bad.len() - NOT_KEPT_SHOWN));
    }
    out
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
    /// Browser: the browser program "Open a browser" starts (`Device::browser_path`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub browser_path: String,
    /// "Agents may use this Device" (`Device::agents`); missing in older files: off.
    #[serde(default)]
    pub agents: bool,
    /// Device Variables (`[["log_dir", "/srv/api/logs"]]`); files written
    /// before they existed have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<(String, String)>,
    /// ADB: the Logcat's buffers (`Device::logcat_buffers`); older files have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub logcat_buffers: Vec<String>,
    /// ADB: the Logcat's Advanced options (`Device::logcat_advanced`); older
    /// files have none, and all defaults write nothing.
    #[serde(default, skip_serializing_if = "log_core::adb::advanced::LogcatAdvanced::is_default")]
    pub logcat_advanced: log_core::adb::advanced::LogcatAdvanced,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_adb_device_reads_and_its_app_is_the_package_variable() {
        let old = r#"{"name":"pixel-7","kind":"Adb","adb_serial":"R58N","variables":[["package","com.example.shop"]]}"#;
        let e: Extra = serde_json::from_str(old).unwrap();
        assert!(e.logcat_buffers.is_empty());
        let mut d = Device::new("pixel-7", Kind::Adb);
        d.variables = e.variables;
        assert_eq!(d.app(), "com.example.shop");
        assert_eq!(d.logcat(), LogcatSpec { buffers: vec![], packages: vec!["com.example.shop".into()], advanced: Default::default() });
        assert!(e.logcat_advanced.is_default());
        d.set_app(" com.example.other ");
        assert_eq!(d.var(APP_VAR), Some("com.example.other"));
        d.set_app("");
        assert_eq!(d.var(APP_VAR), None);
    }

    #[test]
    fn the_package_variable_may_hold_several_apps() {
        let mut d = Device::new("pixel-7", Kind::Adb);
        assert!(d.apps().is_empty() && d.first_app().is_none());
        d.set_app(" com.a, com.b  com.c ");
        assert_eq!(d.apps(), vec!["com.a", "com.b", "com.c"]);
        assert_eq!(d.first_app().as_deref(), Some("com.a"));
        assert_eq!(d.logcat().packages, vec!["com.a", "com.b", "com.c"]);
        assert_eq!(d.logcat().name("pixel-7"), "pixel-7:logcat · com.a +2");
    }

    #[test]
    fn a_kind_change_puts_the_usual_port_back_unless_it_was_typed() {
        let mut d = Device::new("x", Kind::Ssh);
        d.host = "10.0.0.5".into();
        d.user = "pi".into();
        d.set_kind(Kind::Adb);
        assert_eq!((d.kind, d.port), (Kind::Adb, 5555));
        d.set_kind(Kind::Browser);
        assert_eq!(d.port, 9222);
        d.set_kind(Kind::Ssh);
        assert_eq!(d.port, 22);
        // Host and User keep their text across kinds.
        assert_eq!((d.host.as_str(), d.user.as_str()), ("10.0.0.5", "pi"));
        // A typed port stays.
        d.port = 2222;
        d.set_kind(Kind::Adb);
        assert_eq!((d.kind, d.port), (Kind::Adb, 2222));
        // Telnet's usual port is 23.
        let mut t = Device::new("t", Kind::Ssh);
        t.set_kind(Kind::Telnet);
        assert_eq!(t.port, 23);
    }

    #[test]
    fn ssh_adb_and_browser_are_built() {
        let built: Vec<Kind> = Kind::ALL.into_iter().filter(|k| k.built()).collect();
        assert_eq!(built, vec![Kind::Ssh, Kind::Adb, Kind::Browser]);
        assert!(!Kind::Serial.built() && !Kind::Telnet.built());
        // ADB reads its Logcat, runs commands, and has Files and a Shell like SSH.
        assert!(Kind::Adb.runs_commands() && Kind::Adb.has_files() && Kind::Adb.has_shell());
    }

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
    fn variables_read_one_a_line() {
        let (v, bad) = parse_vars("log_dir = /srv/api/logs\n\n# a note\nq=a=b\nlog_dir=/srv/x");
        assert_eq!(v, vec![("q".to_string(), "a=b".to_string()), ("log_dir".to_string(), "/srv/x".to_string())]);
        // The first log_dir is replaced: named as not kept.
        assert_eq!(bad, vec![NotKept { line: 1, text: "log_dir = /srv/api/logs".into(), why: "log_dir is written again below".into() }]);
        let (back, none) = parse_vars(&vars_text(&v));
        assert_eq!((back, none), (v, Vec::new()));
        let (v, bad) = parse_vars("no value\nuser = x\n1 = y\nok-1 = z");
        assert_eq!(v, vec![("ok-1".to_string(), "z".to_string())]);
        assert_eq!(bad.iter().map(|b| b.line).collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!(bad[0].why, "write name = value");
    }

    #[test]
    fn every_line_not_kept_is_named() {
        let text = "log dir = /x\nuser = root\ngood = 1\n  device = d  \nargs = a\n42 = n\n= empty\nlast = 2";
        let (v, bad) = parse_vars(text);
        assert_eq!(v, vec![("good".to_string(), "1".to_string()), ("last".to_string(), "2".to_string())]);
        let lines: Vec<(usize, &str, &str)> = bad.iter().map(|b| (b.line, b.text.as_str(), b.why.as_str())).collect();
        assert_eq!(
            lines,
            vec![
                (1, "log dir = /x", "a name is letters, digits, - and _"),
                (2, "user = root", "user is the Device's own"),
                (4, "device = d", "device is the Device's own"),
                (5, "args = a", "args is what is typed after the command"),
                (6, "42 = n", "42 is what is typed after the command"),
                (7, "= empty", "a name is letters, digits, - and _"),
            ]
        );
        // Three named, then how many more.
        assert_eq!(
            not_kept_text(&bad),
            vec![
                "Not kept: `log dir = /x` (a name is letters, digits, - and _)".to_string(),
                "Not kept: `user = root` (user is the Device's own)".to_string(),
                "Not kept: `device = d` (device is the Device's own)".to_string(),
                "and 3 more".to_string(),
            ]
        );
        // Three or fewer: no "more".
        assert_eq!(not_kept_text(&bad[..3]).len(), 3);
        assert!(not_kept_text(&[]).is_empty());
    }

    #[test]
    fn ssh_and_adb_have_a_shell_files_and_run_commands() {
        assert_eq!(Kind::ALL.len(), 5);
        assert_eq!(Kind::command_kinds(), vec![Kind::Ssh, Kind::Adb]);
        for k in Kind::ALL {
            let ssh_or_adb = matches!(k, Kind::Ssh | Kind::Adb);
            assert_eq!((k.has_shell(), k.has_files(), k.runs_commands()), (ssh_or_adb, ssh_or_adb, ssh_or_adb), "{k:?}");
            // Connecting at all is only what is built.
            assert_eq!(Device::new("x", k).supported(), k.built());
        }
        assert_eq!((Kind::Browser.label(), Kind::Browser.word()), ("Browser", "browser"));
        assert!(!Kind::Browser.help().is_empty());
    }

    #[test]
    fn a_browser_device_is_reached_at_host_and_port() {
        let mut d = Device::new("chrome-dev", Kind::Browser);
        assert_eq!(d.port, 9222);
        assert_eq!(d.short(), "127.0.0.1:9222");
        d.host = "10.0.0.5".into();
        assert_eq!(d.copy_address(), "10.0.0.5:9222");
        assert!(d.matches("browser chrome"));
    }

    #[test]
    fn a_browser_path_is_kept_and_left_out_when_empty() {
        let e: Extra = serde_json::from_str(r#"{"name":"edge","kind":"Browser","port":9222}"#).unwrap();
        assert_eq!(e.browser_path, "");
        assert!(!serde_json::to_string(&e).unwrap().contains("browser_path"));
        let e: Extra = serde_json::from_str(r#"{"name":"edge","kind":"Browser","browser_path":"/opt/chrome/chrome"}"#).unwrap();
        assert_eq!(e.browser_path, "/opt/chrome/chrome");
        assert!(serde_json::to_string(&e).unwrap().contains("/opt/chrome/chrome"));
    }

    #[test]
    fn an_old_devices_json_with_four_kinds_still_reads() {
        for k in ["Ssh", "Adb", "Serial", "Telnet"] {
            let e: Extra = serde_json::from_str(&format!(r#"{{"name":"x","kind":"{k}"}}"#)).unwrap();
            assert_eq!(format!("{:?}", e.kind), k);
        }
        let e: Extra = serde_json::from_str(r#"{"name":"edge","kind":"Browser","host":"127.0.0.1","port":9222}"#).unwrap();
        assert_eq!(e.kind, Kind::Browser);
    }

    #[test]
    fn a_device_fills_its_variables_device_and_user() {
        let mut d = Device::new("prod-2", Kind::Ssh);
        d.variables = vec![("log_dir".into(), "/srv/api/logs".into())];
        assert_eq!(d.var("log_dir"), Some("/srv/api/logs"));
        assert!(d.fills("log_dir") && d.fills("device") && d.fills("user"));
        assert!(!d.fills("service"));
    }

    #[test]
    fn old_devices_json_reads_without_variables() {
        let e: Extra = serde_json::from_str(r#"{"name":"pixel-7","kind":"Adb","adb_serial":"R58N"}"#).unwrap();
        assert!(e.variables.is_empty());
        let mut e2 = e.clone();
        e2.variables = vec![("log_dir".into(), "/sdcard/logs".into())];
        let back: Extra = serde_json::from_str(&serde_json::to_string(&e2).unwrap()).unwrap();
        assert_eq!(back.variables, e2.variables);
    }
}
