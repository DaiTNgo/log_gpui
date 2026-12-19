//! A Remote Command (and a Logcat, its preset) read live on an ADB device,
//! through the same Runs, Restart, Pause and Resume By Time as over SSH
//! (`live::command`). "Connected" is the device's transport being `device`;
//! losing it comes from `track-devices-l` or from a Run that ends with no
//! exit packet. Ending a Run closes its socket: adbd hangs the command up.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::advanced::{LogcatAdvanced, LogcatShape};
use super::appset::{AppSet, LogcatFilter};
use super::devices::{DeviceState, Found, Tracker};
use super::program::{self, Places};
use super::shell::{self, AdbExec};
use super::transport::{self, PickError, Target};
use super::wire::{AdbError, AdbServer};
use crate::live::SourceHandle;
use crate::live::command::{CommandRun, CommandSession, CommandSpec, run_command};
use crate::live::source::{BreakKind, Inbox, LineSource, Outbox, SourceCommand, SourceEvent, SourceStatus, remote_channels};
use crate::live::splitter::LineSplitter;
use crate::live::supervisor::{Connector, Served, Supervised, supervise, wait_for_command};
use crate::model::Stream;
use crate::remote::{ConnectError, ExecEvent, PresetFields, shell_quote};

/// How long one try waits for the device to be ready before it counts as
/// failed (and is tried again).
const READY_WITHIN: Duration = Duration::from_secs(60);

/// Lists the processes with their uid: `ps -A -o PID,UID,NAME` (Android 7 and
/// later), the plain `ps` before.
const PS: &str = "ps -A -o PID,UID,NAME 2>/dev/null || ps";
/// How often Android 6 and older, which have no `-v uid`, are asked for their
/// processes.
const LEGACY_POLL: Duration = Duration::from_secs(2);
/// The last Android API level without `-v uid` (Android 6).
const LEGACY_SDK: u32 = 23;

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
    /// What the Runs of a Logcat need: told before each Run (`use_apps`),
    /// looked up on the device once per session.
    logcat: Mutex<LogcatState>,
}

/// What a session knows of the Logcat it runs.
#[derive(Debug, Default)]
struct LogcatState {
    /// The next Run is a Logcat's.
    logcat: bool,
    /// The apps it keeps (empty: every app).
    wanted: Vec<String>,
    /// The uids found for these packages, all users.
    resolved: Option<(Vec<String>, Vec<u32>)>,
    /// The device has no `-v uid` (Android 6 and older), read once.
    legacy: Option<bool>,
    /// The Advanced options of the Logcat: their layout says how the filter
    /// reads a line, and whether the lines have a pid to keep apps by.
    advanced: LogcatAdvanced,
}

/// Why a Run could not be prepared.
enum PlanError {
    Adb(AdbError),
    /// An app is not on the device.
    Missing(String),
}

impl From<AdbError> for PlanError {
    fn from(e: AdbError) -> Self {
        PlanError::Adb(e)
    }
}

/// How a Run is started.
struct Planned {
    command: String,
    filter: Option<LogcatFilter>,
    /// Android 6 and older: the processes are asked for again every 2 s.
    ticker: Option<tokio::time::Interval>,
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

    /// Prepare a Run of `command`: for a Logcat of apps, find their uids
    /// (once), see which processes they have now and make the filter that
    /// keeps their lines of the whole device's; a Logcat of every app reads
    /// the stream without the uid column. Anything else is run as written.
    async fn plan(&self, command: &str) -> Result<Planned, PlanError> {
        let (logcat, wanted, resolved, legacy, advanced) = {
            let st = self.logcat.lock().unwrap();
            (st.logcat && command.starts_with("logcat "), st.wanted.clone(), st.resolved.clone(), st.legacy, st.advanced.clone())
        };
        let as_written = |command: &str| Planned { command: command.to_string(), filter: None, ticker: None };
        if !logcat {
            return Ok(as_written(command));
        }
        let without_uid = |command: &str| command.replacen(" -v uid", "", 1);
        let packages = AppSet::new(wanted).packages().to_vec();
        // Lines with no pid (layouts tag and raw) cannot be told by app: the
        // Logcat reads them all (the app field is refused for these layouts).
        if packages.is_empty() || !LogcatShape::of(&advanced).pid {
            return Ok(as_written(&without_uid(command)));
        }
        let legacy = match legacy {
            Some(l) => l,
            None => {
                let out = self.run("getprop ro.build.version.sdk").await?;
                let l = out.stdout_text().trim().parse::<u32>().is_ok_and(|sdk| sdk <= LEGACY_SDK);
                self.logcat.lock().unwrap().legacy = Some(l);
                l
            }
        };
        let uids = match resolved {
            Some((have, uids)) if have == packages => uids,
            _ => {
                let mut uids = Vec::new();
                for (package, found) in super::packages::uids_all_users(&self.server, &self.serial, self.v2, &packages).await? {
                    if found.is_empty() {
                        return Err(PlanError::Missing(format!("{package} is not installed on {}", self.name)));
                    }
                    uids.extend(found);
                }
                self.logcat.lock().unwrap().resolved = Some((packages.clone(), uids.clone()));
                uids
            }
        };
        let mut apps = AppSet::new(packages);
        apps.seed_uids(uids);
        apps.seed_processes(&self.run(PS).await?.stdout_text());
        let ticker = legacy.then(|| {
            let mut t = tokio::time::interval_at(tokio::time::Instant::now() + LEGACY_POLL, LEGACY_POLL);
            t.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            t
        });
        let command = if legacy { without_uid(command) } else { command.to_string() };
        Ok(Planned { command, filter: Some(LogcatFilter::with_layout(apps, !legacy, advanced.layout)), ticker })
    }

    /// The Run failed to start: when the device or the server is gone, say
    /// so, and the message.
    fn failed(&self, e: AdbError) -> String {
        if matches!(e, AdbError::NoServer(_) | AdbError::Io(_)) || matches!(&e, AdbError::Fail(m) if m.contains("not found")) {
            self.closed.store(true, Ordering::SeqCst);
        }
        e.to_string()
    }
}

/// One Run on an ADB device.
pub struct AdbRun {
    exec: AdbExec,
    v2: bool,
    closed: Arc<AtomicBool>,
    /// A Logcat of apps: keeps their lines of the whole device's.
    filter: Option<LogcatFilter>,
    /// Where to ask for the processes again (Android 6 and older).
    poll: Option<Poll>,
    ticker: Option<tokio::time::Interval>,
    /// The exit that waits for the last line the filter gave.
    pending_exit: Option<Option<u32>>,
}

/// The device to ask for its processes again.
struct Poll {
    server: AdbServer,
    serial: String,
    v2: bool,
}

impl AdbRun {
    /// The next event of the command, with a Logcat's lines filtered.
    async fn next_filtered(&mut self) -> Option<ExecEvent> {
        loop {
            let event = match self.ticker.as_mut() {
                Some(ticker) => {
                    tokio::select! {
                        e = self.exec.next() => e,
                        _ = ticker.tick() => {
                            self.repoll().await;
                            continue;
                        }
                    }
                }
                None => self.exec.next().await,
            };
            match (event, self.filter.as_mut()) {
                (Some(ExecEvent::Stdout(bytes)), Some(filter)) => {
                    let kept = filter.feed(&bytes);
                    if kept.is_empty() {
                        continue;
                    }
                    return Some(ExecEvent::Stdout(kept));
                }
                (Some(ExecEvent::Exited(code)), Some(filter)) => {
                    let tail = filter.finish();
                    if tail.is_empty() {
                        return Some(ExecEvent::Exited(code));
                    }
                    self.pending_exit = Some(code);
                    return Some(ExecEvent::Stdout(tail));
                }
                (event, _) => return event,
            }
        }
    }

    /// Ask the device for its processes again.
    async fn repoll(&mut self) {
        if let (Some(filter), Some(poll)) = (self.filter.as_mut(), self.poll.as_ref()) {
            if let Ok(out) = shell::run(&poll.server, &poll.serial, PS, poll.v2).await {
                filter.seed_processes(&out.stdout_text());
            }
        }
    }
}

impl CommandRun for AdbRun {
    async fn next(&mut self) -> Option<ExecEvent> {
        let e = match self.pending_exit.take() {
            Some(code) => Some(ExecEvent::Exited(code)),
            None => self.next_filtered().await,
        };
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

    fn processes(&mut self) -> Option<Vec<(u32, String)>> {
        self.filter.as_mut()?.take_processes()
    }
}

impl CommandSession for AdbSession {
    type Run = AdbRun;

    async fn exec_stream(&self, command: &str) -> Result<AdbRun, String> {
        let planned = match self.plan(command).await {
            Ok(p) => p,
            Err(PlanError::Adb(e)) => return Err(self.failed(e)),
            Err(PlanError::Missing(message)) => return Err(message),
        };
        match AdbExec::start(&self.server, &self.serial, &planned.command, self.v2).await {
            Ok(exec) => {
                let poll = planned.ticker.is_some().then(|| Poll { server: self.server.clone(), serial: self.serial.clone(), v2: self.v2 });
                Ok(AdbRun {
                    exec,
                    v2: self.v2,
                    closed: self.closed.clone(),
                    filter: planned.filter,
                    poll,
                    ticker: planned.ticker,
                    pending_exit: None,
                })
            }
            Err(e) => Err(self.failed(e)),
        }
    }

    fn use_apps(&self, preset: Option<&PresetFields>, packages: &[String]) {
        let mut st = self.logcat.lock().unwrap();
        st.logcat = matches!(preset, Some(PresetFields::Logcat { .. }));
        st.advanced = match preset {
            Some(PresetFields::Logcat { advanced, .. }) => advanced.clone(),
            _ => LogcatAdvanced::default(),
        };
        st.wanted = packages.to_vec();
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

/// Test: what adb says of the device of `place`, once, waiting for nothing
/// (the state is read from adb's list, as `adb -s <serial> get-state`
/// would say it). A Wi-Fi address adb does not see yet is connected to
/// first. Ok: `Pixel 7 · device`; Err: why not.
pub async fn probe(server: &AdbServer, place: &AdbPlace) -> Result<String, String> {
    transport::probe_words(&seen(server, place).await?)
}

/// The device of `place` among what adb lists now, as `probe` finds it: a
/// Wi-Fi address adb does not see yet is connected to first.
async fn seen(server: &AdbServer, place: &AdbPlace) -> Result<Found, String> {
    ensure_server(server, place.program.clone()).await.map_err(|e| e.message())?;
    let target = &place.target;
    let mut list = super::devices::list(server).await.map_err(|e| e.to_string())?;
    if let (Err(PickError::NotSeen), Some(addr)) = (transport::pick(target, &list), target.address()) {
        transport::connect_wifi(server, &addr).await.map_err(|msg| if transport::needs_pairing(&msg) { format!("{msg}. Pair it first: Settings › Pair with code…") } else { msg })?;
        list = super::devices::list(server).await.map_err(|e| e.to_string())?;
    }
    match transport::pick(target, &list) {
        Ok(found) => Ok(found),
        Err(PickError::Several(many)) => {
            let names: Vec<String> = many.iter().map(|f| format!("{} ({})", f.display_model(), f.serial)).collect();
            Err(format!("adb sees several devices: {}. Set the serial", names.join(", ")))
        }
        Err(PickError::NotSeen) => Err(match target.address() {
            Some(addr) => format!("{addr} does not answer"),
            None => transport::not_seen_words(cfg!(windows)),
        }),
    }
}

/// The apps installed on the device of `place`, third-party first, for the
/// App field of a form whose Device is not saved or connected: found as
/// `probe` finds it, waiting for nothing (a device that is not ready says why).
pub async fn installed_apps(server: &AdbServer, place: &AdbPlace) -> Result<Vec<String>, String> {
    let found = seen(server, place).await?;
    transport::probe_words(&found)?;
    let features = transport::features(server, &found.serial).await.map_err(|e| e.to_string())?;
    let v2 = features.iter().any(|f| f == "shell_v2");
    super::packages::installed(server, &found.serial, v2).await.map_err(|e| e.to_string())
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
        logcat: Mutex::new(LogcatState::default()),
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
    /// A Logcat of apps: their packages (empty: every app). The source finds
    /// their processes itself (decision 15): it reads the whole device's
    /// logcat with `-v uid` and keeps the apps' lines.
    pub packages: Vec<String>,
}

/// How long a Logcat of apps tries to reach its device to see that they are
/// installed before it says it could not.
const UID_WITHIN: Duration = Duration::from_secs(300);

/// Reach the device of `place` (tried again while it cannot be reached, up to
/// [`UID_WITHIN`]) and see that each of `packages` is installed on it.
async fn check_installed(server: &AdbServer, place: &AdbPlace, packages: &[String], events: &crate::live::source::Outbox) -> Result<(), String> {
    let started = std::time::Instant::now();
    loop {
        match reach(server, place, &mut |_| {}).await {
            Ok(s) => {
                let found = super::packages::uids_all_users(&s.server, &s.serial, s.v2, packages).await.map_err(|e| e.to_string())?;
                return match found.into_iter().find(|(_, uids)| uids.is_empty()) {
                    Some((package, _)) => Err(format!("{package} is not installed on {}", place.name)),
                    None => Ok(()),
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
            let packages = AppSet::new(self.packages).packages().to_vec();
            let logcat = matches!(self.preset, Some(PresetFields::Logcat { .. }));
            // Apps need a pid on each line: with a layout that has none the
            // Logcat reads every app and no package is looked for.
            let pid = match &self.preset {
                Some(PresetFields::Logcat { advanced, .. }) => LogcatShape::of(advanced).pid,
                _ => true,
            };
            if logcat && pid && !packages.is_empty() {
                events.push(crate::live::SourceEvent::Status(crate::live::SourceStatus::Connecting));
                if let Err(e) = check_installed(&self.server, &self.place, &packages, &events).await {
                    events.send(crate::live::SourceEvent::Status(crate::live::SourceStatus::Error(e))).await;
                    return;
                }
            }
            let conn = AdbConnector { server: self.server, place: self.place };
            let spec = CommandSpec {
                server_id: self.device_id,
                command: self.command,
                preset: self.preset,
                restart_on_exit: self.restart_on_exit,
                name: self.name,
                window: self.window,
                previous: self.previous,
                packages,
            };
            run_command(&conn, spec, events, commands).await;
        });
        handle
    }
}

// ---------------------------------------------------------------------------
// A file on the device, followed
// ---------------------------------------------------------------------------

/// A file on an ADB device read live: its last lines up to the Live Window,
/// then what is written to it, through `tail -F` on the device.
///
/// The offset of the last whole line read is kept (bytes of the file). The
/// first read gets the size and the last lines of the file up to that size in
/// one command, then `tail -c +<size+1> -F` follows from there; after a lost
/// connection the follow starts again at `tail -c +<offset+1> -F` when the file
/// is at least `offset` long, else at the file's start in a new Generation
/// below a `Truncated` Break. Nothing lost, nothing read twice.
///
/// A device whose `tail` lacks `-F` (it exits at once with a usage error
/// naming it) is followed with `-f`: a file replaced under its name then needs
/// a Restart. Without shell v2 stderr is mixed into stdout, so there `-f` is
/// used from the start.
pub struct AdbFileSource {
    pub rt: tokio::runtime::Handle,
    pub server: AdbServer,
    pub place: AdbPlace,
    /// Kept for Replace (an edit naming the same Device).
    pub device_id: String,
    /// The file's absolute path on the device.
    pub path: String,
    /// `<device>:<path>`.
    pub name: String,
    pub window: usize,
}

impl LineSource for AdbFileSource {
    fn spawn(self) -> SourceHandle {
        let (events, commands, handle) = remote_channels();
        let rt = self.rt.clone();
        rt.spawn(async move { self.run(events, commands).await });
        handle
    }
}

impl AdbFileSource {
    async fn run(self, events: Outbox, commands: Inbox) {
        let conn = AdbConnector { server: self.server.clone(), place: self.place.clone() };
        let mut live = FileLive {
            src: &self,
            mem: FileMemory::default(),
            ctl: FileCtl { window: self.window, paused: false },
            events: &events,
            commands: &commands,
        };
        supervise(&conn, &events, &mut live).await;
    }
}

/// What survives a lost connection.
#[derive(Default)]
struct FileMemory {
    /// Bytes of the file up to the end of the last whole line read; `None`
    /// until the file was first read.
    offset: Option<u64>,
    /// `-F`, or `-f` once the device showed it has no `-F`.
    follow: Option<&'static str>,
    /// The last notice of `tail` told as a Problem (not told twice in a row).
    last_notice: Option<String>,
}

/// What the app asked for.
struct FileCtl {
    window: usize,
    paused: bool,
}

enum FileFlow {
    Close,
    Reconnect,
    Go,
}

impl FileCtl {
    fn apply(&mut self, command: SourceCommand) -> FileFlow {
        match command {
            SourceCommand::Close => return FileFlow::Close,
            SourceCommand::Reconnect => return FileFlow::Reconnect,
            SourceCommand::Pause => self.paused = true,
            SourceCommand::Resume => self.paused = false,
            // No older lines to load over ADB: the window only sizes the first read.
            SourceCommand::SetWindow(n) => self.window = n,
            // For a Remote Command only, or nothing to drop.
            SourceCommand::Clear | SourceCommand::Restart | SourceCommand::SetRestartOnExit(_) | SourceCommand::Replace { .. } => {}
        }
        FileFlow::Go
    }
}

/// How a Run of `tail` ended.
enum FileRunEnd {
    Closed,
    /// The connection or the device is gone.
    Lost,
    /// `tail` exited by itself.
    Exited { code: u32, stderr: String, got_output: bool },
}

/// A file followed on a device, kept connected by the supervisor.
struct FileLive<'a> {
    src: &'a AdbFileSource,
    mem: FileMemory,
    ctl: FileCtl,
    events: &'a Outbox,
    commands: &'a Inbox,
}

impl Supervised<AdbSession> for FileLive<'_> {
    fn server_id(&self) -> &str {
        &self.src.device_id
    }

    fn shown(&self) -> bool {
        self.mem.offset.is_some()
    }

    async fn serve(&mut self, session: &Arc<AdbSession>, was_down: bool) -> Served {
        let mut follow = *self.mem.follow.get_or_insert(if session.v2 { "-F" } else { "-f" });
        let quoted = shell_quote(&self.src.path);
        let resumed = self.mem.offset.is_some();
        // The Run is started again with `-f`: no new look at the file.
        let mut rerun = false;
        loop {
            if let Some(served) = self.intake() {
                return served;
            }
            let from = match self.mem.offset {
                None => self.first_read(session).await,
                Some(offset) if rerun => Ok(offset),
                Some(offset) => self.check_size(session, offset).await,
            };
            let from = match from {
                Ok(from) => from,
                Err(served) => return served,
            };
            let command = format!("tail -c +{} {follow} {quoted}", from + 1);
            let exec = match AdbExec::start(&session.server, &session.serial, &command, session.v2).await {
                Ok(exec) => exec,
                Err(e) => return self.failed(session, e),
            };
            if resumed && was_down && !rerun {
                self.events.push(SourceEvent::Break { kind: BreakKind::Reconnected });
            }
            self.events.push(SourceEvent::Status(SourceStatus::Live));
            match self.pump(session, exec, from).await {
                FileRunEnd::Closed => return Served::Closed,
                FileRunEnd::Lost => return Served::Lost,
                FileRunEnd::Exited { code, stderr, got_output } => {
                    if follow == "-F" && code != 0 && !got_output && names_dash_f(&stderr) {
                        // No `-F` on this device: `-f`, from where it stood.
                        self.mem.follow = Some("-f");
                        follow = "-f";
                        rerun = true;
                        continue;
                    }
                    let last = stderr.lines().last().unwrap_or("").trim();
                    if !last.is_empty() {
                        self.events.push(SourceEvent::Problem(format!("{}: {last}", self.src.name)));
                    }
                    return Served::Stopped(SourceStatus::Exited(Some(code)));
                }
            }
        }
    }

    async fn wait_for_reconnect(&mut self) -> bool {
        let flow = wait_for_command(None, self.commands, |command| self.ctl.apply(command).ends()).await;
        matches!(flow, Some(FileFlow::Reconnect))
    }

    async fn sleep(&mut self, duration: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + duration;
        let flow = wait_for_command(Some(deadline), self.commands, |command| self.ctl.apply(command).ends()).await;
        !matches!(flow, Some(FileFlow::Close))
    }
}

impl FileFlow {
    /// `Some` when the command ends a wait.
    fn ends(self) -> Option<FileFlow> {
        match self {
            FileFlow::Go => None,
            flow => Some(flow),
        }
    }
}

/// Whether a usage error is about the `-F` flag (toybox: `Unknown option F`,
/// busybox: `invalid option -- 'F'`).
fn names_dash_f(stderr: &str) -> bool {
    ["-F", "option F", "'F'", "option -- F"].iter().any(|p| stderr.contains(p))
}

/// What a line `tail -F` printed to stderr says about the file: it was
/// written over from its start, or another file took its place.
fn notice_break(line: &str) -> Option<BreakKind> {
    if line.contains("file truncated") {
        Some(BreakKind::Truncated)
    } else if line.contains("following new file") {
        Some(BreakKind::Replaced)
    } else {
        None
    }
}

impl FileLive<'_> {
    /// Commands that came while no Run was going.
    fn intake(&mut self) -> Option<Served> {
        loop {
            match self.commands.try_recv() {
                Ok(command) => {
                    if let FileFlow::Close = self.ctl.apply(command) {
                        return Some(Served::Closed);
                    }
                }
                Err(async_channel::TryRecvError::Empty) => break,
                Err(async_channel::TryRecvError::Closed) => return Some(Served::Closed),
            }
        }
        self.events.is_closed().then_some(Served::Closed)
    }

    /// A command to the device could not be started or answered: lost when
    /// the device or the server is gone, else the file's error.
    fn failed(&self, session: &AdbSession, e: AdbError) -> Served {
        let message = session.failed(e);
        if session.is_closed() {
            Served::Lost
        } else {
            Served::Stopped(SourceStatus::Error(format!("{}: {message}", self.src.name)))
        }
    }

    /// The first sight of the file: its size and its last lines up to that
    /// size, in one command (so the lines end exactly at the size). Gives the
    /// lines to the app and returns where the follow starts.
    async fn first_read(&mut self, session: &AdbSession) -> Result<u64, Served> {
        let q = shell_quote(&self.src.path);
        let n = self.ctl.window.max(1);
        let command = format!("s=$(wc -c < {q}) || exit 1; echo $s; head -c $s {q} | tail -n {n}");
        let out = match session.run(&command).await {
            Ok(out) => out,
            Err(e) => return Err(self.failed(session, e)),
        };
        let split = out.stdout.iter().position(|&b| b == b'\n');
        let size = split.and_then(|i| std::str::from_utf8(&out.stdout[..i]).ok()).and_then(|t| t.trim().parse::<u64>().ok());
        let (Some(size), Some(split)) = (size, split) else {
            let why = if out.stderr.is_empty() { out.stdout_text() } else { String::from_utf8_lossy(&out.stderr).into_owned() };
            let why = why.trim();
            let why = if why.is_empty() { "cannot read it" } else { why };
            return Err(Served::Stopped(SourceStatus::Error(format!("{}: {why}", self.src.name))));
        };
        let mut splitter = LineSplitter::new();
        let (lines, bytes) = splitter.push_with_lens(&out.stdout[split + 1..]);
        // A last line without its newline is read again, whole, by the follow.
        self.mem.offset = Some(size.saturating_sub(splitter.pending_len() as u64));
        if !lines.is_empty() {
            self.events.send(SourceEvent::Append { lines, bytes, streams: None, arrival_ms: None }).await;
        }
        Ok(self.mem.offset.unwrap_or(0))
    }

    /// After a lost connection: `offset` when the file is at least that long,
    /// else a `Truncated` Break and the start of the file (a new Generation).
    async fn check_size(&mut self, session: &AdbSession, offset: u64) -> Result<u64, Served> {
        if offset == 0 {
            // Nothing was read: `tail -F` waits for the file if it is not there.
            return Ok(0);
        }
        let command = format!("wc -c < {}", shell_quote(&self.src.path));
        let out = match session.run(&command).await {
            Ok(out) => out,
            Err(e) => return Err(self.failed(session, e)),
        };
        let size = (out.status == Some(0) || out.status.is_none()).then(|| out.stdout_text().trim().parse::<u64>().ok()).flatten();
        if size.is_some_and(|size| size >= offset) {
            return Ok(offset);
        }
        // Gone or shorter (a missing file is waited for by `tail -F`).
        self.events.send(SourceEvent::Break { kind: BreakKind::Truncated }).await;
        self.mem.offset = Some(0);
        Ok(0)
    }

    /// Read the Run of `tail` until it ends. `from` is the offset its first
    /// byte has in the file.
    async fn pump(&mut self, session: &AdbSession, mut exec: AdbExec, from: u64) -> FileRunEnd {
        let (events, commands) = (self.events, self.commands);
        let mut out = LineSplitter::new();
        let mut err = LineSplitter::new();
        let mut read = from;
        let mut stderr = String::new();
        let mut got_output = false;
        loop {
            // What the last output gave is taken by the app before more is read.
            events.flush().await;
            if events.is_closed() {
                return FileRunEnd::Closed;
            }
            let event = tokio::select! {
                // Paused: nothing is read, the device's output waits in the socket.
                e = exec.next(), if !self.ctl.paused => e,
                command = commands.recv() => match command {
                    Ok(command) => match self.ctl.apply(command) {
                        FileFlow::Close => return FileRunEnd::Closed,
                        _ => continue,
                    },
                    Err(_) => return FileRunEnd::Closed,
                },
            };
            match event {
                Some(ExecEvent::Stdout(bytes)) => {
                    read += bytes.len() as u64;
                    let (lines, lens) = out.push_with_lens(&bytes);
                    self.mem.offset = Some(read - out.pending_len() as u64);
                    if !lines.is_empty() {
                        got_output = true;
                        events.send(SourceEvent::Append { lines, bytes: lens, streams: None, arrival_ms: None }).await;
                    }
                }
                Some(ExecEvent::Stderr(bytes)) => {
                    for line in err.push(&bytes) {
                        if let Some(kind) = notice_break(&line) {
                            // Read again from the file's start: a new Generation.
                            events.send(SourceEvent::Break { kind }).await;
                            out.clear();
                            read = 0;
                            self.mem.offset = Some(0);
                        } else if !line.trim().is_empty() {
                            self.notice(&line);
                        }
                        if stderr.len() < 4096 {
                            stderr.push_str(&line);
                            stderr.push('\n');
                        }
                    }
                }
                Some(ExecEvent::Exited(Some(code))) => {
                    if let Some(last) = err.finish() {
                        stderr.push_str(&last);
                        stderr.push('\n');
                    }
                    return FileRunEnd::Exited { code, stderr, got_output };
                }
                // The socket closed with no exit packet (or the device ended
                // the command with none): the connection or the device is gone.
                Some(ExecEvent::Exited(None)) | None => {
                    session.closed.store(true, Ordering::SeqCst);
                    return FileRunEnd::Lost;
                }
            }
        }
    }

    /// Something `tail` said that is not about the file's content.
    fn notice(&mut self, line: &str) {
        if self.mem.last_notice.as_deref() != Some(line) {
            self.mem.last_notice = Some(line.to_string());
            self.events.push(SourceEvent::Problem(format!("{}: {}", self.src.name, line.trim())));
        }
    }
}
