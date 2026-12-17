//! A Remote Command (and a Logcat, its preset) read live on an ADB device,
//! through the same Runs, Restart, Pause and Resume By Time as over SSH
//! (`live::command`). "Connected" is the device's transport being `device`;
//! losing it comes from `track-devices-l` or from a Run that ends with no
//! exit packet. Ending a Run closes its socket: adbd hangs the command up.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::devices::{DeviceState, Found, Tracker};
use super::program::{self, Places};
use super::shell::{self, AdbExec};
use super::transport::{self, PickError, Target};
use super::wire::{AdbError, AdbServer};
use crate::live::SourceHandle;
use crate::live::command::{CommandRun, CommandSession, CommandSpec, run_command};
use crate::live::source::{LineSource, remote_channels};
use crate::live::supervisor::Connector;
use crate::model::Stream;
use crate::remote::{ConnectError, ExecEvent, PresetFields};

/// How long one try waits for the device to be ready before it counts as
/// failed (and is tried again).
const READY_WITHIN: Duration = Duration::from_secs(60);

/// What the app knows of an ADB Device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdbPlace {
    /// The Device's name (`pixel-7`), for messages.
    pub name: String,
    pub target: Target,
    /// The ADB program setting (empty: find it).
    pub program: Option<PathBuf>,
}

/// A device that was found ready.
pub struct AdbSession {
    pub server: AdbServer,
    /// The transport's serial (what adb calls it now).
    pub serial: String,
    pub found: Found,
    /// The device speaks shell protocol v2.
    pub v2: bool,
    pub name: String,
    closed: Arc<AtomicBool>,
    watcher: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for AdbSession {
    fn drop(&mut self) {
        if let Some(w) = self.watcher.take() {
            w.abort();
        }
    }
}

impl AdbSession {
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    pub async fn run(&self, command: &str) -> Result<shell::Output, AdbError> {
        shell::run(&self.server, &self.serial, command, self.v2).await
    }
}

/// One Run on an ADB device.
pub struct AdbRun {
    exec: AdbExec,
    v2: bool,
    closed: Arc<AtomicBool>,
}

impl CommandRun for AdbRun {
    async fn next(&mut self) -> Option<ExecEvent> {
        let e = self.exec.next().await;
        // Over v2 a command always ends with its exit packet: the socket
        // closing without one is the device or the server going away.
        if self.v2 && e == Some(ExecEvent::Exited(None)) {
            self.closed.store(true, Ordering::SeqCst);
        }
        e
    }

    async fn terminate(self) -> bool {
        drop(self.exec);
        true
    }
}

impl CommandSession for AdbSession {
    type Run = AdbRun;

    async fn exec_stream(&self, command: &str) -> Result<AdbRun, String> {
        match AdbExec::start(&self.server, &self.serial, command, self.v2).await {
            Ok(exec) => Ok(AdbRun { exec, v2: self.v2, closed: self.closed.clone() }),
            Err(e) => {
                if matches!(e, AdbError::NoServer(_) | AdbError::Io(_)) || matches!(&e, AdbError::Fail(m) if m.contains("not found")) {
                    self.closed.store(true, Ordering::SeqCst);
                }
                Err(e.to_string())
            }
        }
    }

    fn is_closed(&self) -> bool {
        AdbSession::is_closed(self)
    }

    fn place_name(&self) -> String {
        self.name.clone()
    }
}

/// Reaches an ADB device for the supervisor.
pub struct AdbConnector {
    pub server: AdbServer,
    pub place: AdbPlace,
}

impl Connector for AdbConnector {
    type Session = AdbSession;

    async fn session(&self, _id: &str, _interactive: bool) -> Result<Arc<AdbSession>, ConnectError> {
        reach(&self.server, &self.place, &mut |_| {}).await.map(Arc::new)
    }

    async fn drop_if_current(&self, _id: &str, _lost: &Arc<AdbSession>) {}

    /// Over USB the device is waited for as long as it is in use; over
    /// Wi-Fi as long as an SSH Server is.
    fn give_up_after(&self) -> Option<Duration> {
        self.place.target.address().map(|_| Duration::from_secs(300))
    }

    /// Each try already waits for adb to say the device is back.
    fn backoff_max(&self) -> Duration {
        if self.place.target.address().is_some() { Duration::from_secs(30) } else { Duration::from_secs(1) }
    }
}

/// Make sure a server answers, starting one only when none does. The step
/// it took, when it started one.
pub async fn ensure_server(server: &AdbServer, program_setting: Option<PathBuf>) -> Result<Option<String>, ConnectError> {
    match server.version().await {
        Ok(_) => return Ok(None),
        Err(AdbError::NoServer(_)) => {}
        Err(e) => return Err(ConnectError::Network(e.to_string())),
    }
    let port = server.addr.strip_prefix("127.0.0.1:").and_then(|p| p.parse::<u16>().ok());
    let found = tokio::task::spawn_blocking(move || {
        let prog = program::find(&Places::from_env(program_setting))?;
        Some(program::start_server(&prog, port).map(|_| prog))
    })
    .await
    .map_err(|e| ConnectError::Other(e.to_string()))?;
    match found {
        None => Err(ConnectError::Stopped(program::NOT_FOUND.to_string())),
        Some(Err(e)) => Err(ConnectError::Stopped(format!("adb start-server failed: {e}"))),
        Some(Ok(prog)) => {
            server.version().await.map_err(|e| ConnectError::Network(e.to_string()))?;
            Ok(Some(format!("Started adb {} ({})", prog.version.text, prog.path.display())))
        }
    }
}

/// Find the device of `place` and wait until it is ready, telling each step
/// to `step` (the words Connect shows). The waits of `unauthorized` and
/// `offline` last up to `READY_WITHIN` per try.
pub async fn reach(
    server: &AdbServer,
    place: &AdbPlace,
    step: &mut (dyn FnMut(String) + Send),
) -> Result<AdbSession, ConnectError> {
    step(format!("Reaching the adb server ({})", server.addr));
    if let Some(started) = ensure_server(server, place.program.clone()).await? {
        step(started);
    }
    let target = &place.target;
    let mut tracker = Tracker::start(server).await.map_err(|e| ConnectError::Network(e.to_string()))?;
    let deadline = tokio::time::Instant::now() + READY_WITHIN;
    let mut tried_connect = false;
    let mut last_words: Option<String> = None;
    let mut said: Option<String> = None;
    let found = loop {
        let list = match tokio::time::timeout_at(deadline, tracker.next()).await {
            Ok(Ok(list)) => list,
            Ok(Err(e)) => return Err(ConnectError::Network(e.to_string())),
            Err(_) => {
                return Err(ConnectError::Network(
                    last_words.unwrap_or_else(|| transport::not_seen_words(cfg!(windows))),
                ));
            }
        };
        let words = match transport::pick(target, &list) {
            Ok(f) if f.state == DeviceState::Device => break f,
            Ok(f) => {
                if let Some(stop) = transport::stopping_words(&f.state) {
                    return Err(ConnectError::Stopped(stop));
                }
                transport::waiting_words(&f.state).unwrap_or("Waiting for the device to answer").to_string()
            }
            Err(PickError::Several(many)) => {
                let names: Vec<String> = many.iter().map(|f| format!("{} ({})", f.display_model(), f.serial)).collect();
                return Err(ConnectError::Stopped(format!(
                    "adb sees several devices: {}. Set the serial of {} in its Settings.",
                    names.join(", "),
                    place.name
                )));
            }
            Err(PickError::NotSeen) => match target.address() {
                Some(addr) if !tried_connect => {
                    tried_connect = true;
                    step(format!("Connecting to {addr}"));
                    match transport::connect_wifi(server, &addr).await {
                        Ok(_) => continue,
                        Err(msg) if transport::needs_pairing(&msg) => {
                            return Err(ConnectError::Stopped(format!("{msg}. Pair it first: Settings › Pair with code…")));
                        }
                        Err(msg) => msg,
                    }
                }
                Some(addr) => format!("{addr} does not answer"),
                None => transport::not_seen_words(cfg!(windows)),
            },
        };
        if said.as_deref() != Some(words.as_str()) {
            step(words.clone());
            said = Some(words.clone());
        }
        last_words = Some(words);
    };
    step(format!("Found {} ({}) over {}", found.display_model(), found.serial, found.reach.label()));
    let features = transport::features(server, &found.serial).await.map_err(|e| ConnectError::Network(e.to_string()))?;
    let v2 = features.iter().any(|f| f == "shell_v2");
    // A device reached by address must be the one saved.
    if target.address().as_deref() == Some(found.serial.as_str()) && !target.serial.trim().is_empty() {
        let out = shell::run(server, &found.serial, "getprop ro.serialno", v2)
            .await
            .map_err(|e| ConnectError::Network(e.to_string()))?;
        transport::check_serial(&place.name, target, &found, &out.stdout_text()).map_err(ConnectError::Stopped)?;
    }
    let closed = Arc::new(AtomicBool::new(false));
    let watcher = {
        let closed = closed.clone();
        let serial = found.serial.clone();
        tokio::spawn(async move {
            while let Ok(list) = tracker.next().await {
                if !list.iter().any(|f| f.serial == serial && f.state == DeviceState::Device) {
                    break;
                }
            }
            closed.store(true, Ordering::SeqCst);
        })
    };
    Ok(AdbSession {
        server: server.clone(),
        serial: found.serial.clone(),
        found,
        v2,
        name: place.name.clone(),
        closed,
        watcher: Some(watcher),
    })
}

/// A Remote Command, or a Logcat, read live on an ADB device.
pub struct AdbCommandSource {
    pub rt: tokio::runtime::Handle,
    pub server: AdbServer,
    pub place: AdbPlace,
    /// Kept for Replace (an edit naming the same Device).
    pub device_id: String,
    pub command: String,
    pub preset: Option<PresetFields>,
    pub restart_on_exit: bool,
    pub name: String,
    pub window: usize,
    pub previous: Vec<(Stream, String)>,
    /// A Logcat of one app: its package, whose uid is looked up on the
    /// device before the first Run (the uid of `preset` is then set).
    pub package: Option<String>,
}

/// How long a Logcat of one app tries to reach its device to look up the
/// app's uid before it says it could not.
const UID_WITHIN: Duration = Duration::from_secs(300);

/// The uid of `package` on the device of `place`, reaching it first
/// (tried again while it cannot be reached, up to [`UID_WITHIN`]).
async fn uid_of(server: &AdbServer, place: &AdbPlace, package: &str, events: &crate::live::source::Outbox) -> Result<u32, String> {
    let started = std::time::Instant::now();
    loop {
        match reach(server, place, &mut |_| {}).await {
            Ok(s) => {
                return match super::packages::uid(&s.server, &s.serial, package, s.v2).await {
                    Ok(Some(uid)) => Ok(uid),
                    Ok(None) => Err(format!("{package} is not installed on {}", place.name)),
                    Err(e) => Err(e.to_string()),
                };
            }
            Err(ConnectError::Stopped(why)) => return Err(why),
            Err(e) if started.elapsed() > UID_WITHIN => return Err(e.message()),
            Err(_) => {
                events.push(crate::live::SourceEvent::Status(crate::live::SourceStatus::Reconnecting));
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
}

impl LineSource for AdbCommandSource {
    fn spawn(self) -> SourceHandle {
        let (events, commands, handle) = remote_channels();
        let rt = self.rt.clone();
        rt.spawn(async move {
            let (mut command, mut preset) = (self.command, self.preset);
            if let (Some(package), Some(PresetFields::Logcat { uid, .. })) = (self.package.as_deref().filter(|p| !p.trim().is_empty()), preset.as_mut()) {
                events.push(crate::live::SourceEvent::Status(crate::live::SourceStatus::Connecting));
                match uid_of(&self.server, &self.place, package.trim(), &events).await {
                    Ok(u) => *uid = Some(u),
                    Err(e) => {
                        events.send(crate::live::SourceEvent::Status(crate::live::SourceStatus::Error(e))).await;
                        return;
                    }
                }
                command = preset.as_ref().and_then(PresetFields::first_command).unwrap_or(command);
            }
            let conn = AdbConnector { server: self.server, place: self.place };
            let spec = CommandSpec {
                server_id: self.device_id,
                command,
                preset,
                restart_on_exit: self.restart_on_exit,
                name: self.name,
                window: self.window,
                previous: self.previous,
            };
            run_command(&conn, spec, events, commands).await;
        });
        handle
    }
}
