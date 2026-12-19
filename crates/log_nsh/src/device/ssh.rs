//! SSH through log_core's `RemoteHub`.

use super::*;
use crate::picker::config_dir;
use log_core::live::{LineSource, RemoteCommandSource, RemoteFileSource, SourceHandle};
use log_core::remote::browse;
use russh_sftp::client::SftpSession;
use log_core::remote::server::Server;
use log_core::remote::{ConnectError, Keychain, KnownHosts, RemoteHub, RemoteSession, TestStep, TestStepKind};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// How often a running [`Remote::exec`] looks at its `stop` while the
/// command prints nothing.
const STOP_LOOK: Duration = Duration::from_millis(200);

/// How long asking the sizes of a Device's files ([`Remote::stat_many`])
/// may take before the batch counts as failed.
const STAT_MANY_TIMEOUT: Duration = Duration::from_secs(5);

/// The first line the shell prints is its process id, then it becomes the login shell.
const PID_MARK: &str = "__LOG_NSH_PID=";
/// The size of the Terminal's own shell's pseudo-terminal: wide, so a
/// command's lines are not cut at 80 columns (the console wraps them).
const PIPE_COLS: u32 = 200;
const PIPE_ROWS: u32 = 50;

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

/// How long one Files request (a listing, a rename, a stat) may take on
/// the shared SFTP session before the session counts as stuck.
const BROWSE_TIMEOUT: Duration = Duration::from_secs(15);

/// The SFTP session Files keeps for one Device, and the connection it runs on.
struct Browse {
    on: std::sync::Weak<RemoteSession>,
    sftp: Arc<SftpSession>,
    /// uid and gid to names, read once from `/etc/passwd` and `/etc/group`.
    users: Arc<HashMap<u32, String>>,
    groups: Arc<HashMap<u32, String>>,
}

/// SSH through log_core's `RemoteHub`: one session per Device, shared by Files and the Shell.
pub struct SshRemote {
    hub: Arc<RemoteHub>,
    /// Where each connecting Device's questions go (by Server name).
    asks: Arc<Mutex<HashMap<String, mpsc::UnboundedSender<ConnEvent>>>>,
    /// The SFTP session of Files, by Server id: one per Device, not one per request.
    browse: Mutex<HashMap<String, Browse>>,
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
                    let file = config_dir().join("known_hosts.json");
                    if let Err(e) = known.lock().unwrap().save_to(&file) {
                        log::warn!("save known hosts failed: known_hosts.json ({}): {}", file.display(), log_core::fail::describe(&e));
                    }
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
        SshRemote { hub, asks, browse: Mutex::default() }
    }

    fn session(&self, d: &Device) -> Result<Arc<RemoteSession>, String> {
        let store = Store::load().servers;
        let id = d.server_id.clone().ok_or("Not an SSH Device")?;
        self.hub.handle().block_on(self.hub.session_with(&store, &id, false)).map_err(|e| e.message())
    }

    /// The Files SFTP session of `d`, opened when there is none or the
    /// connection it ran on is gone. `fresh`: whether it was just opened.
    async fn browse_sftp(&self, id: &str, s: &Arc<RemoteSession>) -> Result<(Arc<SftpSession>, bool), String> {
        if let Some(b) = self.browse.lock().unwrap().get(id) {
            if std::ptr::eq(b.on.as_ptr(), Arc::as_ptr(s)) {
                return Ok((b.sftp.clone(), false));
            }
        }
        let sftp = Arc::new(tokio::time::timeout(BROWSE_TIMEOUT, s.open_sftp()).await.map_err(|_| "Timed out opening SFTP".to_string())??);
        let read = |path: &'static str| {
            let sftp = sftp.clone();
            async move { tokio::time::timeout(Duration::from_secs(3), sftp.read(path)).await.ok().and_then(Result::ok).map(|b| ids_to_names(&String::from_utf8_lossy(&b))).unwrap_or_default() }
        };
        let (users, groups) = (Arc::new(read("/etc/passwd").await), Arc::new(read("/etc/group").await));
        self.browse.lock().unwrap().insert(id.to_string(), Browse { on: Arc::downgrade(s), sftp: sftp.clone(), users, groups });
        Ok((sftp, true))
    }

    /// Runs `f` on the Files SFTP session of `d`. A request that fails on a
    /// session kept from before, which no longer answers, is run once more
    /// on a new one; a request that takes too long drops the session.
    fn with_sftp<T, F, Fut>(&self, d: &Device, f: F) -> Result<T, String>
    where
        F: Fn(Arc<SftpSession>) -> Fut,
        Fut: std::future::Future<Output = Result<T, String>>,
    {
        let s = self.session(d)?;
        let id = d.server_id.clone().ok_or("Not an SSH Device")?;
        self.hub.handle().block_on(async {
            for _ in 0..2 {
                let (sftp, fresh) = self.browse_sftp(&id, &s).await?;
                match tokio::time::timeout(BROWSE_TIMEOUT, f(sftp.clone())).await {
                    Ok(Ok(v)) => return Ok(v),
                    Ok(Err(e)) => {
                        // A refusal (no such file, permission) on a session that still answers is the answer.
                        if fresh || tokio::time::timeout(Duration::from_secs(5), sftp.canonicalize(".")).await.is_ok_and(|r| r.is_ok()) {
                            return Err(e);
                        }
                        self.browse.lock().unwrap().remove(&id);
                    }
                    Err(_) => {
                        self.browse.lock().unwrap().remove(&id);
                        return Err(format!("{} did not answer in {} s", d.name, BROWSE_TIMEOUT.as_secs()));
                    }
                }
            }
            Err(format!("Lost the SFTP session to {}", d.name))
        })
    }

    /// The owner and group names `d`'s Server uses, by uid and gid.
    fn names(&self, d: &Device) -> (Arc<HashMap<u32, String>>, Arc<HashMap<u32, String>>) {
        let id = d.server_id.clone().unwrap_or_default();
        self.browse.lock().unwrap().get(&id).map(|b| (b.users.clone(), b.groups.clone())).unwrap_or_default()
    }
}

/// The Servers a Test goes through for the Device `d` as the form holds it
/// (saved or not): its Jump Servers, saved ones, outermost first, then the
/// draft itself under an id of its own, so nothing it types or learns is
/// filed under a saved Server. No Server is kept remembering a secret.
fn probe_chain(d: &Device, store: &log_core::remote::server::ServerStore) -> Result<Vec<Server>, String> {
    static PROBES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    Store::validate_reach(d).map_err(|e| e.message)?;
    let name = if d.name.trim().is_empty() { d.host.trim().to_string() } else { d.name.clone() };
    let mut target = Server::new(&name, d.host.trim(), d.user.trim(), d.auth());
    target.id = format!("probe-{}", PROBES.fetch_add(1, Ordering::SeqCst) + 1);
    target.port = d.port;
    target.needs_sign_in_prompt = d.asks;
    let mut chain = vec![target];
    let mut next = match &d.jump {
        Some(j) => Some(store.by_name(j).ok_or_else(|| format!("Jump Server {j} is gone"))?.id.clone()),
        None => None,
    };
    while let Some(id) = next {
        let jump = store.get(&id).ok_or("A Jump Server is gone")?;
        if chain.iter().any(|s| s.id == jump.id) {
            return Err("The Jump Servers go in a loop".into());
        }
        let mut jump = jump.clone();
        jump.remember_secret = false;
        next = jump.jump_server_id.clone();
        chain.insert(0, jump);
    }
    Ok(chain)
}

/// Asks the Device `name`'s tab (or the Settings form's Test) for its password, or for the
/// passphrase of its key: what was typed, or None when it is cancelled. Blocks until answered.
fn ask_secret(events: &mpsc::UnboundedSender<ConnEvent>, name: &str, sign_in: SignIn) -> Option<String> {
    let (reply, answer) = oneshot::channel();
    let what = if sign_in == SignIn::Key { "Passphrase of the key" } else { "Password" };
    let _ = events.send(ConnEvent::Ask { title: format!("{name} asks for a {}", what.to_lowercase()), prompts: vec![(what.to_string(), false)], reply });
    answer.blocking_recv().ok().flatten().map(|v| v.into_iter().next().unwrap_or_default())
}

/// What a failed Test says, naming the step that failed: the hop (a Jump
/// Server's name comes first), then host key, address or sign-in.
fn probe_words(chain: &[Server], failed: Option<&TestStep>, e: &ConnectError) -> String {
    let hop = failed.map_or(chain.len() - 1, |s| s.hop.min(chain.len() - 1));
    let at = &chain[hop];
    let via = if hop + 1 < chain.len() { format!("Jump Server {}: ", at.name) } else { String::new() };
    let words = match e {
        ConnectError::HostKeyRejected { .. } => "Host key refused".to_string(),
        ConnectError::HostKeyChanged { .. } => "Host key changed".to_string(),
        ConnectError::Network(_) if failed.is_some_and(|s| s.kind == TestStepKind::Tcp) => {
            let why = failed.and_then(|s| s.result.as_ref().err()).map_or("", String::as_str);
            if why.contains("refused") { format!("{} refused the connection", at.address()) } else { format!("No answer from {}", at.address()) }
        }
        ConnectError::AuthFailed { .. } => format!("Sign-in refused for {}", at.user),
        ConnectError::Network(m) | ConnectError::Other(m) | ConnectError::Stopped(m) => m.clone(),
        other => format!("Sign-in failed: {}", other.message()),
    };
    format!("{via}{words}")
}

/// `name:x:id:…` lines (`/etc/passwd`, `/etc/group`) as id → name.
fn ids_to_names(text: &str) -> HashMap<u32, String> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split(':');
            let name = f.next()?;
            let id = f.nth(1)?.parse().ok()?;
            (!name.is_empty() && !name.starts_with('#')).then(|| (id, name.to_string()))
        })
        .collect()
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
                        match ask_secret(&events, &d.name, d.sign_in) {
                            Some(secret) => {
                                if let Some(server) = store.get(&id) {
                                    hub.provide_secret(server, &secret);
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

    /// Test: reaches the host (through its Jump Servers), asks to trust a host
    /// key never seen as Connect does, signs in the chosen way (a passphrase
    /// or password is asked and never kept), runs nothing, and disconnects.
    /// The Device does not have to be saved; nothing is saved.
    fn probe(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>) -> Result<String, String> {
        let chain = probe_chain(d, &Store::load().servers)?;
        let target = chain.len() - 1;
        let _ = events.send(ConnEvent::Step(format!("Reaching {}", chain[target].address())));
        // The hub names the Server that asks, and a saved Device's name is the draft's in Settings:
        // each registration puts back what it replaced, so an open connection keeps its own channel.
        let was: Vec<(String, Option<mpsc::UnboundedSender<ConnEvent>>)> = {
            let mut asks = self.asks.lock().unwrap();
            chain.iter().map(|s| (s.name.clone(), asks.insert(s.name.clone(), events.clone()))).collect()
        };
        let steps = Mutex::new(Vec::<TestStep>::new());
        let report = |step: TestStep| steps.lock().unwrap().push(step);
        let mut typed: Vec<String> = Vec::new();
        let mut tries = 0;
        let result = loop {
            steps.lock().unwrap().clear();
            match self.hub.handle().block_on(self.hub.probe(&chain, &report)) {
                Ok(()) => break Ok(()),
                // A password or passphrase not in the Keychain: ask for it, then try again.
                Err(ConnectError::NeedsSecret { server_id, .. }) | Err(ConnectError::AuthFailed { server_name: server_id, .. }) if tries < 3 && d.sign_in != SignIn::Agent => {
                    tries += 1;
                    let Some(secret) = ask_secret(&events, &chain[target].name, d.sign_in) else { break Err("Cancelled".to_string()) };
                    let server = chain.iter().find(|s| s.id == server_id || s.name == server_id).unwrap_or(&chain[target]);
                    self.hub.provide_secret(server, &secret);
                    typed.push(server.id.clone());
                }
                Err(e) => {
                    let failed = steps.lock().unwrap().iter().rev().find(|s| s.result.is_err()).cloned();
                    break Err(probe_words(&chain, failed.as_ref(), &e));
                }
            }
        };
        for id in &typed {
            self.hub.forget_typed_secret(id);
        }
        {
            let mut asks = self.asks.lock().unwrap();
            for (name, before) in was.into_iter().rev() {
                if asks.get(&name).is_some_and(|tx| tx.same_channel(&events)) {
                    match before {
                        Some(tx) => asks.insert(name, tx),
                        None => asks.remove(&name),
                    };
                }
            }
        }
        result.map(|()| format!("Signed in as {}", chain[target].user))
    }

    fn disconnect(&self, d: &Device) {
        if let Some(id) = &d.server_id {
            self.browse.lock().unwrap().remove(id);
            self.hub.handle().block_on(self.hub.drop_session(id));
        }
    }

    fn list(&self, d: &Device, dir: &str) -> Result<Vec<FileEntry>, String> {
        let v = self.with_sftp(d, |sftp| {
            let dir = dir.to_string();
            async move { browse::list_dir(&sftp, &dir).await }
        })?;
        let (users, groups) = self.names(d);
        let name_of = |names: &HashMap<u32, String>, id: Option<u32>| id.map(|i| names.get(&i).cloned().unwrap_or_else(|| i.to_string()));
        Ok(v.into_iter()
            .map(|e| FileEntry {
                owner: name_of(&users, e.uid),
                group: name_of(&groups, e.gid),
                name: e.name,
                is_dir: e.is_dir,
                size: e.size,
                modified: e.modified,
                perm: e.perm,
                link: e.link,
                broken: e.broken,
            })
            .collect())
    }

    fn mkdir(&self, d: &Device, path: &str) -> Result<(), String> {
        self.with_sftp(d, |sftp| {
            let path = path.to_string();
            async move { sftp.create_dir(path).await.map_err(|e| e.to_string()) }
        })
    }

    fn delete(&self, d: &Device, path: &str, is_dir: bool) -> Result<(), String> {
        self.with_sftp(d, |sftp| {
            let path = path.trim_end_matches('/').to_string();
            async move { if is_dir { sftp.remove_dir(path).await } else { sftp.remove_file(path).await }.map_err(|e| e.to_string()) }
        })
    }

    /// SFTP rename, after making sure nothing is at `to`: some servers
    /// replace what is there (posix-rename), and a rename never overwrites.
    fn rename(&self, d: &Device, from: &str, to: &str) -> Result<(), String> {
        self.with_sftp(d, |sftp| {
            let (from, to) = (from.to_string(), to.to_string());
            async move {
                // lstat: a link at `to`, even one that leads nowhere, is something there.
                if sftp.symlink_metadata(to.clone()).await.is_ok() {
                    return Err(format!("{to} already exists"));
                }
                sftp.rename(from, to).await.map_err(|e| e.to_string())
            }
        })
    }

    fn chmod(&self, d: &Device, path: &str, mode: u32) -> Result<(), String> {
        self.with_sftp(d, |sftp| {
            let path = path.trim_end_matches('/').to_string();
            async move {
                let attrs = russh_sftp::protocol::FileAttributes { permissions: Some(mode & 0o7777), ..russh_sftp::protocol::FileAttributes::empty() };
                sftp.set_metadata(path, attrs).await.map_err(|e| e.to_string())
            }
        })
    }

    fn set_mtime(&self, d: &Device, path: &str, secs: u64) -> Result<(), String> {
        self.with_sftp(d, |sftp| {
            let path = path.trim_end_matches('/').to_string();
            async move {
                let t = Some(secs.min(u32::MAX as u64) as u32);
                let attrs = russh_sftp::protocol::FileAttributes { atime: t, mtime: t, ..russh_sftp::protocol::FileAttributes::empty() };
                sftp.set_metadata(path, attrs).await.map_err(|e| e.to_string())
            }
        })
    }

    fn create_file(&self, d: &Device, path: &str) -> Result<(), String> {
        use russh_sftp::protocol::OpenFlags;
        self.with_sftp(d, |sftp| {
            let path = path.to_string();
            async move {
                if sftp.symlink_metadata(path.clone()).await.is_ok() {
                    return Err(format!("{} already exists", path.rsplit('/').next().unwrap_or(&path)));
                }
                let f = sftp.open_with_flags(path, OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE).await.map_err(|e| e.to_string())?;
                drop(f);
                Ok(())
            }
        })
    }

    fn home_dir(&self, d: &Device) -> Result<String, String> {
        self.with_sftp(d, |sftp| async move {
            let p = sftp.canonicalize(".").await.map_err(|e| e.to_string())?;
            Ok(if p.ends_with('/') { p } else { format!("{p}/") })
        })
    }

    fn exists(&self, d: &Device, path: &str) -> Result<bool, String> {
        self.with_sftp(d, |sftp| {
            let path = path.trim_end_matches('/').to_string();
            async move { Ok(sftp.symlink_metadata(path).await.is_ok()) }
        })
    }

    fn upload(&self, d: &Device, local: &Path, remote: &str, progress: &(dyn Fn(u64, u64) + Sync), stop: &AtomicBool) -> Result<Wrote, String> {
        use russh_sftp::protocol::{FileAttributes, OpenFlags};
        use std::io::Read;
        use tokio::io::AsyncWriteExt;
        let s = self.session(d)?;
        let mut file = std::fs::File::open(local).map_err(|e| e.to_string())?;
        let total = file.metadata().map(|m| m.len()).unwrap_or(0);
        let (mtime, local_mode) = super::local_meta(local);
        let shown = remote.rsplit('/').next().unwrap_or(remote).to_string();
        self.hub.handle().block_on(async {
            let sftp = s.open_sftp().await?;
            // A link is written through: the file it leads to is replaced, the link stays.
            let mut target = remote.to_string();
            if sftp.symlink_metadata(target.clone()).await.is_ok_and(|m| m.file_type().is_symlink()) {
                let to = sftp.canonicalize(target.clone()).await.ok().filter(|t| !t.is_empty());
                match to {
                    Some(t) if sftp.metadata(t.clone()).await.is_ok() => target = t,
                    _ => return Err(format!("{shown} is a link that leads nowhere")),
                }
            }
            let old = sftp.metadata(target.clone()).await.ok();
            let temp = super::beside(&target, &super::write_tag(), "part");
            let made = sftp.open_with_flags(temp.clone(), OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE).await;
            let (mut out, in_place) = match made {
                Ok(f) => {
                    // Another owner's file keeps its owner: written where it is, not replaced.
                    let mine = sftp.metadata(temp.clone()).await.ok().and_then(|m| m.uid);
                    let other = matches!((old.as_ref().and_then(|o| o.uid), mine), (Some(a), Some(b)) if a != b);
                    if other {
                        drop(f);
                        let _ = sftp.remove_file(temp.clone()).await;
                        (sftp.open_with_flags(target.clone(), OpenFlags::WRITE | OpenFlags::TRUNCATE).await.map_err(|e| e.to_string())?, true)
                    } else {
                        (f, false)
                    }
                }
                // No file can be made in the folder, but the file there may be written.
                Err(_) if old.is_some() => (sftp.open_with_flags(target.clone(), OpenFlags::WRITE | OpenFlags::TRUNCATE).await.map_err(|e| e.to_string())?, true),
                Err(e) => return Err(e.to_string()),
            };
            let written = if in_place { target.clone() } else { temp.clone() };
            let copied: Result<(), String> = async {
                let mut buf = vec![0u8; 256 * 1024];
                let mut done = 0u64;
                loop {
                    if stop.load(Ordering::SeqCst) {
                        return Err(super::CANCELLED.to_string());
                    }
                    let n = file.read(&mut buf).map_err(|e| e.to_string())?;
                    if n == 0 {
                        break;
                    }
                    out.write_all(&buf[..n]).await.map_err(|e| e.to_string())?;
                    done += n as u64;
                    progress(done, total);
                }
                out.shutdown().await.map_err(|e| e.to_string())
            }
            .await;
            if let Err(e) = copied {
                let _ = out.shutdown().await;
                drop(out);
                // Only the .part file goes; a file written in place is left as far as it got.
                if !in_place {
                    let _ = sftp.remove_file(temp.clone()).await;
                }
                return Err(e);
            }
            drop(out);
            // Its time, and its mode (that of the file it replaces, else the local file's).
            let mode = if in_place { None } else { super::mode_to_set(old.as_ref().and_then(|o| o.permissions), local_mode) };
            let t = mtime.map(|m| m.min(u32::MAX as u64) as u32);
            if mode.is_some() || t.is_some() {
                let attrs = FileAttributes { permissions: mode, atime: t, mtime: t, ..FileAttributes::empty() };
                if let Err(e) = sftp.set_metadata(written.clone(), attrs).await {
                    log::debug!("could not set the time or mode of {written}: {e}");
                }
            }
            if in_place {
                return Ok(Wrote::InPlace);
            }
            let (sf, tp) = (&sftp, &temp);
            let fail = |e: String| async move {
                let _ = sf.remove_file(tp.clone()).await;
                Err::<Wrote, String>(e)
            };
            if old.is_none() {
                if let Err(e) = sftp.rename(temp.clone(), target.clone()).await {
                    return fail(e.to_string()).await;
                }
                return Ok(Wrote::Whole);
            }
            // Replaced at once where the server can (OpenSSH can).
            match sftp.posix_rename(temp.clone(), target.clone()).await {
                Ok(true) => return Ok(Wrote::Whole),
                Ok(false) => {}
                Err(e) => return fail(e.to_string()).await,
            }
            // Else: the old file aside, the new one in its place, the old one gone.
            let aside = super::beside(&target, &super::write_tag(), "old");
            if let Err(e) = sftp.rename(target.clone(), aside.clone()).await {
                return fail(e.to_string()).await;
            }
            if let Err(e) = sftp.rename(temp.clone(), target.clone()).await {
                let _ = sftp.rename(aside.clone(), target.clone()).await;
                return fail(e.to_string()).await;
            }
            if let Err(e) = sftp.remove_file(aside.clone()).await {
                log::warn!("could not remove {aside} after replacing {target}: {e}");
            }
            Ok(Wrote::Whole)
        })
    }

    fn read_file(&self, d: &Device, remote: &str, out: &mut dyn std::io::Write, progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String> {
        use tokio::io::AsyncReadExt;
        let s = self.session(d)?;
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

    fn pipe(&self, d: &Device, command: &str) -> Result<Pipe, String> {
        let s = self.session(d).map_err(|e| format!("{} is not connected: {e}", d.name))?;
        let (mut out, input) = self.hub.handle().block_on(s.open_shell(PIPE_COLS, PIPE_ROWS, Some(command)))?;
        let (otx, orx) = mpsc::unbounded_channel();
        let (itx, mut irx) = mpsc::unbounded_channel::<ShellIn>();
        self.hub.spawn(async move {
            while let Some(b) = out.next().await {
                if otx.send(ExecOut::Stdout(b)).is_err() {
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
        Ok(Pipe { output: orx, input: itx })
    }

    fn follow(&self, d: &Device, what: &Follow, window: usize) -> Result<SourceHandle, String> {
        self.follow_from(d, what, window, None, None)
    }

    fn follow_from(&self, d: &Device, what: &Follow, window: usize, start: Option<&str>, resume: Option<ResumeFrom>) -> Result<SourceHandle, String> {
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
                resume,
            }
            .spawn(),
            Follow::Tab(_) | Follow::UrlPattern(_) => return Err(format!("{} is not a browser: a tab's console is read from a Device Browser", d.name)),
            Follow::Logcat(_) => return Err(format!("{} is not an Android device: a Logcat is read from an ADB Device", d.name)),
            Follow::Terminal => return Err("A Log Terminal runs on this computer, not on a Device".to_string()),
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

    /// One SFTP channel for the whole batch, asked file after file (a size
    /// and a time each, nothing read), within [`STAT_MANY_TIMEOUT`]. A file
    /// that cannot be asked is None; when none of them can, the connection
    /// is the likelier cause: Err.
    fn stat_many(&self, d: &Device, paths: &[String]) -> Result<Vec<Option<FileStat>>, String> {
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let s = self.session(d)?;
        let (paths, name) = (paths.to_vec(), d.name.clone());
        self.hub.handle().block_on(async move {
            let asked = tokio::time::timeout(STAT_MANY_TIMEOUT, async {
                let sftp = s.open_sftp().await?;
                let mut out = Vec::with_capacity(paths.len());
                let mut failed = 0usize;
                for p in &paths {
                    match sftp.metadata(p.clone()).await {
                        Ok(m) => out.push(Some((m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|t| t.as_secs())))),
                        Err(_) => {
                            failed += 1;
                            out.push(None);
                        }
                    }
                }
                if failed == paths.len() {
                    return Err(format!("{name}: none of {} files could be asked", paths.len()));
                }
                Ok::<Vec<Option<FileStat>>, String>(out)
            })
            .await;
            asked.unwrap_or_else(|_| Err("asking the sizes of files took too long".to_string()))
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

    fn exec(&self, d: &Device, command: &str, stop: &AtomicBool, out: &mut dyn FnMut(ExecOut)) -> Result<Option<u32>, String> {
        use log_core::remote::ExecEvent;
        let s = self.session(d).map_err(|e| format!("{} is not connected: {e}", d.name))?;
        self.hub.handle().block_on(async {
            let mut run = s.exec_stream(command).await?;
            loop {
                if stop.load(Ordering::SeqCst) {
                    // No longer wanted: the command is asked to end (TERM),
                    // then its channel is closed, as a Live Remote Command ends.
                    if !run.terminate().await {
                        log::warn!("stop shell step failed: it may still be running (Device {})", d.name);
                    }
                    return Ok(None);
                }
                // A while at most: a Stop is seen while it prints nothing.
                let Ok(ev) = tokio::time::timeout(STOP_LOOK, run.next()).await else { continue };
                match ev {
                    Some(ExecEvent::Stdout(b)) => out(ExecOut::Stdout(b)),
                    Some(ExecEvent::Stderr(b)) => out(ExecOut::Stderr(b)),
                    Some(ExecEvent::Exited(code)) => return Ok(code),
                    None => return Ok(None),
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log_core::remote::server::AuthMethod;

    #[test]
    fn pid_line_is_dropped() {
        let pid = AtomicU32::new(0);
        let mut buf = b"__LOG_NSH_PID=77\r\nlast login\r\n$ ".to_vec();
        assert_eq!(strip_pid(&mut buf, &pid), Some(b"last login\r\n$ ".to_vec()));
        assert_eq!(pid.load(Ordering::SeqCst), 77);
    }

    fn draft(host: &str) -> Device {
        let mut d = Device::new("lab-1", Kind::Ssh);
        d.host = host.into();
        d.user = "pi".into();
        d.port = 22;
        d
    }

    #[test]
    fn a_test_goes_through_the_jump_server_and_names_the_draft() {
        let mut store = log_core::remote::server::ServerStore::default();
        let jump_id = store.save(Server::new("jump", "bastion.lab", "ops", AuthMethod::Password)).unwrap();
        let mut d = draft("10.0.0.5");
        d.jump = Some("jump".into());
        let chain = probe_chain(&d, &store).unwrap();
        assert_eq!(chain.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["jump", "lab-1"]);
        assert_eq!(chain[0].id, jump_id);
        assert!(chain[1].id.starts_with("probe-") && chain[1].id != jump_id, "the draft has an id of its own");
        assert_eq!((chain[1].host.as_str(), chain[1].port), ("10.0.0.5", 22));
        d.jump = Some("gone".into());
        assert_eq!(probe_chain(&d, &store).unwrap_err(), "Jump Server gone is gone");
        assert_eq!(probe_chain(&draft(" "), &store).unwrap_err(), "Enter an address");
        let mut no_port = draft("10.0.0.5");
        no_port.port = 0;
        assert_eq!(probe_chain(&no_port, &store).unwrap_err(), PORT_MESSAGE);
    }

    #[test]
    fn a_failed_test_names_its_step() {
        let store = log_core::remote::server::ServerStore::default();
        let chain = probe_chain(&draft("10.0.0.5"), &store).unwrap();
        let tcp = TestStep { hop: 0, server_name: "lab-1".into(), kind: TestStepKind::Tcp, result: Err("Connection refused".into()), elapsed: Duration::ZERO };
        let net = ConnectError::Network("lab-1: Connection refused".into());
        assert_eq!(probe_words(&chain, Some(&tcp), &net), "10.0.0.5:22 refused the connection");
        let tcp = TestStep { result: Err("timed out".into()), ..tcp };
        assert_eq!(probe_words(&chain, Some(&tcp), &net), "No answer from 10.0.0.5:22");
        assert_eq!(probe_words(&chain, None, &ConnectError::HostKeyRejected { address: "10.0.0.5:22".into() }), "Host key refused");
        assert_eq!(probe_words(&chain, None, &ConnectError::AuthFailed { server_name: "lab-1".into() }), "Sign-in refused for pi");
    }
}
