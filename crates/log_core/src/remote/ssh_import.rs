//! Importing `~/.ssh/config` into the app's Servers: saving the ticked
//! candidates (and their Jump Servers), and refreshing Servers imported
//! earlier against what the config says now. The parsing is `ssh_config`.

use super::server::{AgentSocket, AuthMethod, Origin, Server, ServerStore};
use super::ssh_config::{Candidate, Hop, spec_name};
use std::collections::{HashMap, HashSet};

/// A name for a new Server that no other Server has.
fn free_name(store: &ServerStore, wanted: &str) -> String {
    if store.by_name(wanted).is_none() {
        return wanted.to_string();
    }
    (2..).map(|n| format!("{wanted} ({n})")).find(|n| store.by_name(n).is_none()).expect("a free name exists")
}

/// What an import did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Names of the Servers made, Jump Servers first.
    pub created: Vec<String>,
}

/// Save the ticked candidates (and the Jump Servers they need) into the
/// store. Rows with an `error` or a name another Server already has are left
/// out; no Server of the store is overwritten.
pub fn apply_import(
    store: &mut ServerStore,
    all: &[Candidate],
    selected: &[String],
    group: Option<&str>,
) -> ImportReport {
    let group = group.map(str::trim).filter(|g| !g.is_empty()).map(str::to_string);
    let by_alias: HashMap<&str, &Candidate> = all.iter().map(|c| (c.alias.as_str(), c)).collect();
    let mut report = ImportReport::default();
    // Config alias -> id of the Server made or found for it.
    let mut made: HashMap<String, String> = HashMap::new();
    let mut specs: HashMap<(String, String, u16), String> = HashMap::new();

    for alias in selected {
        let Some(candidate) = by_alias.get(alias.as_str()) else { continue };
        if candidate.error.is_some() || made.contains_key(alias) {
            continue;
        }
        let mut previous: Option<String> = None;
        for hop in &candidate.hops {
            let id = match hop {
                Hop::Existing { id, .. } => id.clone(),
                Hop::Config { alias } => match made.get(alias) {
                    Some(id) => id.clone(),
                    None => {
                        let Some(hop_candidate) = by_alias.get(alias.as_str()) else { continue };
                        let mut server = hop_candidate.server.clone();
                        server.name = free_name(store, &hop_candidate.name);
                        server.group = group.clone();
                        server.jump_server_id = previous.clone();
                        let Ok(id) = store.save(server.clone()) else { continue };
                        report.created.push(server.name);
                        made.insert(alias.clone(), id.clone());
                        id
                    }
                },
                Hop::Spec { user, host, port } => {
                    let key = (user.clone(), host.clone(), *port);
                    match specs.get(&key) {
                        Some(id) => id.clone(),
                        None => {
                            let mut server = Server::new(
                                &free_name(store, &spec_name(user, host, *port)),
                                host,
                                user,
                                AuthMethod::Agent { socket: AgentSocket::System, preferred_key: None },
                            );
                            server.port = *port;
                            server.group = group.clone();
                            server.jump_server_id = previous.clone();
                            let Ok(id) = store.save(server.clone()) else { continue };
                            report.created.push(server.name);
                            specs.insert(key, id.clone());
                            id
                        }
                    }
                }
            };
            previous = Some(id);
        }
        if candidate.name_taken && candidate.name == candidate.alias {
            continue;
        }
        if store.by_name(&candidate.name).is_some() {
            continue;
        }
        let mut server = candidate.server.clone();
        server.name = candidate.name.clone();
        server.group = group.clone();
        server.jump_server_id = previous;
        if let Ok(id) = store.save(server.clone()) {
            report.created.push(server.name);
            made.insert(alias.clone(), id);
        }
    }
    report
}

/// A field that differs between an imported Server and its `Host` now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldChange {
    pub field: &'static str,
    pub from: String,
    pub to: String,
}

impl FieldChange {
    pub fn describe(&self) -> String {
        format!("{} {} \u{2192} {}", self.field, self.from, self.to)
    }
}

/// How the Server (imported from `candidate.alias`) differs from what the
/// config says now.
pub fn changes_for(server: &Server, candidate: &Candidate, store: &ServerStore) -> Vec<FieldChange> {
    let mut changes = Vec::new();
    let mut note = |field: &'static str, from: String, to: String| {
        if from != to {
            changes.push(FieldChange { field, from, to });
        }
    };
    note("address", server.host.clone(), candidate.server.host.clone());
    note("port", server.port.to_string(), candidate.server.port.to_string());
    note("user", server.user.clone(), candidate.server.user.clone());
    note("sign-in", auth_text(&server.auth), auth_text(&candidate.server.auth));
    let jump_now = server.jump_server_id.as_deref().and_then(|id| store.get(id)).map(|s| s.name.clone());
    let jump_new = candidate.hops.last().map(Hop::describe);
    note("jump server", jump_now.unwrap_or_else(|| "none".into()), jump_new.unwrap_or_else(|| "none".into()));
    changes
}

fn auth_text(auth: &AuthMethod) -> String {
    match auth {
        AuthMethod::Key { path } => format!("key {path}"),
        AuthMethod::Password => "password".into(),
        AuthMethod::Agent { socket, preferred_key } => {
            let mut text = format!("agent {}", socket.describe());
            if let Some(key) = preferred_key {
                text.push_str(&format!(" ({key})"));
            }
            text
        }
        AuthMethod::KeyboardInteractive => "keyboard-interactive".into(),
    }
}

/// Apply the chosen changes of a refresh to the Server (address, port,
/// user, sign-in; the Jump Server only when it can be found by name).
pub fn apply_changes(server: &mut Server, candidate: &Candidate, fields: &[&str], store: &ServerStore) {
    for field in fields {
        match *field {
            "address" => server.host = candidate.server.host.clone(),
            "port" => server.port = candidate.server.port,
            "user" => server.user = candidate.server.user.clone(),
            "sign-in" => server.auth = candidate.server.auth.clone(),
            "jump server" => {
                server.jump_server_id = match candidate.hops.last() {
                    Some(Hop::Existing { id, .. }) => Some(id.clone()),
                    Some(hop) => store.by_name(&hop.describe()).map(|s| s.id.clone()),
                    None => None,
                };
            }
            _ => {}
        }
    }
}

/// One Server of the app imported earlier, for the refresh view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshRow {
    /// Fields differing from the config now.
    Changed { server_id: String, name: String, changes: Vec<FieldChange> },
    /// Same as the config.
    Same { server_id: String, name: String },
    /// The alias is no longer in the config; the Server is kept.
    Gone { server_id: String, name: String },
}

/// Compare every imported Server with the config; aliases not yet imported
/// are the `new` candidates.
pub fn refresh(
    store: &ServerStore,
    all: &[Candidate],
) -> (Vec<RefreshRow>, Vec<Candidate>) {
    let by_alias: HashMap<&str, &Candidate> = all.iter().map(|c| (c.alias.as_str(), c)).collect();
    let mut rows = Vec::new();
    let mut imported: HashSet<&str> = HashSet::new();
    for server in &store.servers {
        let Some(Origin::SshConfig { alias }) = &server.origin else { continue };
        imported.insert(alias.as_str());
        let row = match by_alias.get(alias.as_str()) {
            None => RefreshRow::Gone { server_id: server.id.clone(), name: server.name.clone() },
            Some(candidate) => {
                let changes = changes_for(server, candidate, store);
                if changes.is_empty() {
                    RefreshRow::Same { server_id: server.id.clone(), name: server.name.clone() }
                } else {
                    RefreshRow::Changed { server_id: server.id.clone(), name: server.name.clone(), changes }
                }
            }
        };
        rows.push(row);
    }
    let new = all.iter().filter(|c| !imported.contains(c.alias.as_str())).cloned().collect();
    (rows, new)
}
