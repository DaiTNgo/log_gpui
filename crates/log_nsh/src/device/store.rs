//! Every saved Device: `servers.json` and `devices.json`.

use super::*;
use crate::picker::config_dir;
use log_core::remote::server::{AuthMethod, Origin, Server, ServerStore};
use log_core::remote::ssh_config::{self, Env, RealFs};
use std::path::PathBuf;


/// What the form says when a Device cannot be saved: the line, and the id of the form field it is
/// about (outlined in the error color), when there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid {
    pub field: Option<&'static str>,
    pub message: String,
}

impl Invalid {
    fn at(field: &'static str, message: impl Into<String>) -> Self {
        Invalid { field: Some(field), message: message.into() }
    }
}

/// Said for a Port that is not digits only, or not from 1 to 65535.
pub const PORT_MESSAGE: &str = "Port is a number from 1 to 65535";

/// Said for an SSH Device with no host.
pub const HOST_MESSAGE: &str = "Enter an address";

/// Every saved Device: the Servers of `servers.json` and the rest of `devices.json`.
pub struct Store {
    pub servers: ServerStore,
    pub extras: Vec<Extra>,
}

/// `base`, or `base 2`, `base 3`… the first that is not `taken`.
pub fn free_name_by(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n.as_str())).unwrap()
}

fn servers_file() -> PathBuf {
    config_dir().join("servers.json")
}

fn extras_file() -> PathBuf {
    config_dir().join("devices.json")
}

impl Store {
    pub fn load() -> Self {
        let extras = log_core::fail::read_json(&extras_file(), "devices");
        Store { servers: ServerStore::load(&servers_file()), extras }
    }

    pub fn save(&self) -> Result<(), String> {
        if let Err(e) = std::fs::create_dir_all(config_dir()) {
            log::warn!("save devices failed: config folder could not be made ({}): {}", config_dir().display(), log_core::fail::describe(&e));
        }
        self.servers.save_to(&servers_file()).map_err(|e| {
            log::warn!("save devices failed: servers.json ({}): {}", servers_file().display(), log_core::fail::describe(&e));
            e.to_string()
        })?;
        let text = serde_json::to_string_pretty(&self.extras).map_err(|e| e.to_string())?;
        log_core::fs_util::write_atomic(&extras_file(), text.as_bytes()).map_err(|e| {
            log::warn!("save devices failed: devices.json ({}): {}", extras_file().display(), log_core::fail::describe(&e));
            e.to_string()
        })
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
                d.agents = e.agents;
                d.variables = e.variables.clone();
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
            d.browser_path = e.browser_path.clone();
            d.agents = e.agents;
            d.variables = e.variables.clone();
            d.logcat_buffers = e.logcat_buffers.clone();
            d.logcat_advanced = e.logcat_advanced.clone();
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
        free_name_by(base, |n| self.taken(n))
    }

    /// The name an Add takes for `d` when its Name is empty: what [`Device::default_name`] says,
    /// made free (`10.0.0.5 2`…); empty when `d` has nothing to name it by yet.
    pub fn default_name(&self, d: &Device) -> String {
        let base = d.default_name();
        if base.is_empty() { base } else { self.free_name(&base) }
    }

    /// Whether `d` (found by `old_name`) can be saved: a name not taken and not blank, and what
    /// [`Store::validate_reach`] asks. The form asks this before it saves, to outline the field;
    /// `put_from` asks it again, so no other way in saves what the form would not.
    pub fn validate(&self, old_name: &str, d: &Device) -> Result<(), Invalid> {
        if d.name != old_name && self.taken(&d.name) {
            return Err(Invalid::at("set-name", format!("A Device is already called {}", d.name)));
        }
        Self::validate_reach(d)?;
        if d.name.trim().is_empty() {
            return Err(Invalid::at("set-name", "A Device needs a name"));
        }
        Ok(())
    }

    /// Whether `d` says where to reach it, by its Connection Type: SSH, a host and a user; ADB, a
    /// serial or an address; and a Port from 1 to 65535 for every type that has one (ADB: only over
    /// Wi-Fi, with an address). A Test asks this alone: a Device with no name can be tested. An ADB
    /// Device with neither is reported at the serial field; the form shows the Address instead when
    /// it is entered over Wi-Fi.
    pub fn validate_reach(d: &Device) -> Result<(), Invalid> {
        if d.kind == Kind::Ssh {
            if d.host.trim().is_empty() {
                return Err(Invalid::at("set-host", HOST_MESSAGE));
            }
            if d.user.trim().is_empty() {
                return Err(Invalid::at("set-user", "Enter a user"));
            }
        }
        if d.kind == Kind::Adb && d.adb_serial.trim().is_empty() && d.host.trim().is_empty() {
            return Err(Invalid::at("set-adb-serial", "Enter a serial (USB) or an address (Wi-Fi)"));
        }
        // An ADB Device over USB (a serial, no address) has no port to ask for.
        let has_port = match d.kind {
            Kind::Ssh | Kind::Telnet | Kind::Browser => true,
            Kind::Adb => !d.host.trim().is_empty(),
            Kind::Serial => false,
        };
        if has_port && d.port == 0 {
            return Err(Invalid::at("set-port", PORT_MESSAGE));
        }
        Ok(())
    }

    /// Writes `d` (found by `old_name`), as Device Settings saves it.
    pub fn put(&mut self, old_name: &str, d: &Device) -> Result<(), String> {
        self.put_from(old_name, d, None)
    }

    /// [`Store::put`] for a Device not saved yet that is a copy of `from` (the Add Device dialog
    /// opened by Duplicate): as a new Device, with the Server settings the form does not show
    /// (keepalive…) taken from `from`'s. Its Server is its own: a new id, not imported, and no
    /// password or passphrase remembered (the Keychain keeps those by the original's id).
    pub fn put_from(&mut self, old_name: &str, d: &Device, from: Option<&str>) -> Result<(), String> {
        self.validate(old_name, d).map_err(|e| e.message)?;
        // A Device whose kind changed moves between the two files.
        let old_server = self.servers.by_name(old_name).cloned();
        self.extras.retain(|e| e.name != old_name);
        if d.kind == Kind::Ssh {
            let auth = d.auth();
            let copied = from.and_then(|f| self.servers.by_name(f)).cloned().map(|mut c| {
                c.id = String::new();
                c.origin = None;
                c.remember_secret = false;
                c
            });
            let mut s = old_server.clone().or(copied).unwrap_or_else(|| Server::new(&d.name, &d.host, &d.user, auth.clone()));
            s.name = d.name.clone();
            s.host = d.host.clone();
            s.user = d.user.clone();
            s.port = d.port;
            s.auth = auth;
            if let Some(alias) = &d.imported {
                s.origin = Some(Origin::SshConfig { alias: alias.clone() });
            }
            s.needs_sign_in_prompt = d.asks;
            s.tags = d.tags.clone();
            s.jump_server_id = d.jump.as_ref().and_then(|j| self.servers.by_name(j)).map(|j| j.id.clone());
            self.servers.save(s).map_err(|e| e.message())?;
            self.extras.push(Extra { name: d.name.clone(), kind: Kind::Ssh, default_logs: d.default_logs.clone(), agents: d.agents, variables: d.variables.clone(), ..Extra::default() });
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
                browser_path: d.browser_path.clone(),
                agents: d.agents,
                variables: d.variables.clone(),
                logcat_buffers: d.logcat_buffers.clone(),
                logcat_advanced: d.logcat_advanced.clone(),
            });
        }
        self.save()
    }

    /// Duplicate: a new Device with everything `name` has (Connection Type,
    /// address, user, sign-in, Jump Server, Default Logs, Device Variables,
    /// tags…) under the name `<name> copy` (`<name> copy 2`… when taken); the
    /// name made. Not
    /// copied: where it was imported from (the copy is the user's own), and
    /// a password or passphrase kept in the Keychain (kept by the Server's
    /// id, which the copy does not share), and "Agents may use this Device"
    /// (the user marks each Device for agents on its own).
    pub fn duplicate(&mut self, name: &str) -> Result<String, String> {
        let new = self.free_name(&format!("{name} copy"));
        if let Some(s) = self.servers.by_name(name).cloned() {
            let mut c = s;
            c.id = String::new();
            c.name = new.clone();
            c.origin = None;
            c.remember_secret = false;
            self.servers.save(c).map_err(|e| e.message())?;
            let old = self.extras.iter().find(|e| e.name == name && e.kind == Kind::Ssh).cloned().unwrap_or_default();
            self.extras.push(Extra { name: new.clone(), kind: Kind::Ssh, default_logs: old.default_logs, variables: old.variables, ..Extra::default() });
        } else {
            let mut e = self.extras.iter().find(|e| e.name == name && e.kind != Kind::Ssh).cloned().ok_or_else(|| format!("No Device called {name}"))?;
            e.name = new.clone();
            e.agents = false;
            self.extras.push(e);
        }
        self.save()?;
        Ok(new)
    }

    /// The Device Duplicate offers in the Add Device dialog: everything `name` has under the name
    /// `<name> copy` (`<name> copy 2`… when taken), saved nowhere. It is not an imported one, is
    /// not marked for agents, is not another Device's Jump Server and has no Server of its own yet
    /// (so a password or passphrase kept in the Keychain by the original's id is not shared).
    pub fn copy_of(&self, name: &str) -> Result<Device, String> {
        let mut d = self.devices().into_iter().find(|d| d.name == name).ok_or_else(|| format!("No Device called {name}"))?;
        d.name = self.free_name(&format!("{name} copy"));
        d.server_id = None;
        d.imported = None;
        d.jump_for = 0;
        d.agents = false;
        Ok(d)
    }

    /// Deletes a Device (a Jump Server other Devices go through stays).
    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        if let Some(s) = self.servers.by_name(name).cloned() {
            self.servers.delete(&s.id, Vec::new()).map_err(|e| e.message())?;
        }
        self.extras.retain(|e| e.name != name);
        self.save()
    }

    /// Imports every host of `~/.ssh/config` that has no Device yet; the names
    /// made. They have no `devices.json` entry, so "Agents may use this
    /// Device" is off on each.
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
        let user = target.user.clone().or_else(log_core::fs_util::user_name).unwrap_or_default();
        let name = self.free_name(&target.host);
        let mut s = Server::new(&name, &target.host, &user, AuthMethod::Agent { socket: Default::default(), preferred_key: None });
        s.port = target.port.unwrap_or(22);
        s.origin = Some(Origin::QuickConnect);
        self.servers.save(s).map_err(|e| e.message())?;
        self.save()?;
        Ok((name, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store { servers: ServerStore::default(), extras: Vec::new() }
    }

    fn ssh(host: &str, user: &str, port: u16) -> Device {
        let mut d = Device::new("prod", Kind::Ssh);
        d.host = host.into();
        d.user = user.into();
        d.port = port;
        d
    }

    #[test]
    fn ssh_needs_host_user_and_a_port() {
        let s = store();
        assert_eq!(s.validate("", &ssh("", "ops", 22)), Err(Invalid::at("set-host", "Enter an address")));
        assert_eq!(s.validate("", &ssh("10.0.0.9", " ", 22)), Err(Invalid::at("set-user", "Enter a user")));
        assert_eq!(s.validate("", &ssh("10.0.0.9", "ops", 0)), Err(Invalid::at("set-port", PORT_MESSAGE)));
        assert_eq!(s.validate("", &ssh("10.0.0.9", "ops", 22)), Ok(()));
    }

    #[test]
    fn where_to_reach_it_is_asked_without_a_name() {
        let mut d = ssh("10.0.0.9", "ops", 22);
        d.name.clear();
        assert_eq!(Store::validate_reach(&d), Ok(()), "a Test needs no name");
        assert_eq!(store().validate("", &d), Err(Invalid::at("set-name", "A Device needs a name")));
        assert_eq!(Store::validate_reach(&ssh("", "ops", 22)), Err(Invalid::at("set-host", HOST_MESSAGE)));
        assert_eq!(Store::validate_reach(&ssh("10.0.0.9", "ops", 0)), Err(Invalid::at("set-port", PORT_MESSAGE)));
    }

    #[test]
    fn adb_needs_a_serial_or_an_address() {
        let s = store();
        let mut d = Device::new("pixel", Kind::Adb);
        assert_eq!(s.validate("", &d), Err(Invalid::at("set-adb-serial", "Enter a serial (USB) or an address (Wi-Fi)")));
        d.adb_serial = "R58N".into();
        assert_eq!(s.validate("", &d), Ok(()));
        d.port = 0;
        assert_eq!(s.validate("", &d), Ok(()), "over USB there is no port to ask for");
        d.port = 5555;
        d.adb_serial.clear();
        d.host = "192.168.1.20".into();
        assert_eq!(s.validate("", &d), Ok(()));
        d.port = 0;
        assert_eq!(s.validate("", &d), Err(Invalid::at("set-port", PORT_MESSAGE)));
    }

    #[test]
    fn browser_needs_a_port_serial_does_not() {
        let s = store();
        let mut d = Device::new("chrome", Kind::Browser);
        assert_eq!(s.validate("", &d), Ok(()));
        d.port = 0;
        assert_eq!(s.validate("", &d), Err(Invalid::at("set-port", PORT_MESSAGE)));
        let mut board = Device::new("board", Kind::Serial);
        board.port = 0;
        assert_eq!(s.validate("", &board), Ok(()));
    }
}
