//! ADB through the adb server on this computer (`log_core::adb`, ADR-0033).
//!
//! Until Device Files (openspec `adb-files`) an ADB Device reads its Logcat
//! and Remote Commands, and runs Terminal Commands (`exec`); Files, Transfers
//! and the Shell say they come with Device Files.

use super::*;
use log_core::adb::{self, AdbExec, AdbPlace, AdbServer, AdbSession, Found, Target};
use log_core::live::{LineSource, SourceHandle};
use log_core::remote::{ExecEvent, PresetFields};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// What Files, Transfers and the Shell of an ADB Device answer for now.
pub const FILES_LATER: &str = "Files, Transfers and the Shell of an ADB Device come with Device Files (not built yet)";

/// How often a running [`Remote::exec`] looks at its `stop` while the
/// command prints nothing.
const STOP_LOOK: Duration = Duration::from_millis(200);

/// How many times, and how far apart, a paired device is looked up by mDNS for its connect port.
const MDNS_LOOKS: u32 = 5;
const MDNS_WAIT: Duration = Duration::from_millis(800);

/// What was read of a device once, when it connected.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AdbInfo {
    /// `16`, from `ro.build.version.release`.
    pub android: String,
    /// The device's clock minus this computer's, in ms, when read.
    pub clock_ahead_ms: Option<i64>,
    /// "USB", "Wi-Fi" or "Emulator".
    pub reach: String,
    /// The device speaks shell protocol v2 (stdout and stderr apart, an exit status).
    pub v2: bool,
}

/// The ADB side of [`Remote`]: one ready device per Device, by name.
pub struct AdbRemote {
    rt: tokio::runtime::Runtime,
    server: AdbServer,
    sessions: Arc<Mutex<HashMap<String, Arc<AdbSession>>>>,
    info: Arc<Mutex<HashMap<String, AdbInfo>>>,
}

impl Default for AdbRemote {
    fn default() -> Self {
        Self::new()
    }
}

impl AdbRemote {
    pub fn new() -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("adb")
            .enable_all()
            .build()
            .expect("the adb runtime starts");
        AdbRemote { rt, server: AdbServer::from_env(), sessions: Arc::default(), info: Arc::default() }
    }

    pub fn handle(&self) -> tokio::runtime::Handle {
        self.rt.handle().clone()
    }

    pub fn server(&self) -> &AdbServer {
        &self.server
    }

    fn place(&self, d: &Device) -> AdbPlace {
        AdbPlace { name: d.name.clone(), target: target_of(d), program: program_setting() }
    }

    /// The ready device of `d`, when it is connected and not lost since.
    fn session(&self, d: &Device) -> Result<Arc<AdbSession>, String> {
        let s = self.sessions.lock().unwrap().get(&d.name).cloned();
        match s {
            Some(s) if !s.is_closed() => Ok(s),
            _ => Err(format!("{} is not connected", d.name)),
        }
    }

    /// What was read of `d` when it connected.
    pub fn info(&self, d: &Device) -> Option<AdbInfo> {
        self.info.lock().unwrap().get(&d.name).cloned()
    }

}

/// Where an ADB Device is: its serial, and over Wi-Fi its address.
pub fn target_of(d: &Device) -> Target {
    Target { serial: d.adb_serial.trim().to_string(), host: d.host.trim().to_string(), port: d.port }
}

/// The Logcat a Live Log Space follows on an ADB Device.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LogcatSpec {
    /// `main`, `system`, `crash`…; empty: those three.
    pub buffers: Vec<String>,
    /// The apps (`com.example.shop`, …); empty: every app.
    pub packages: Vec<String>,
}

/// The buffers a Logcat reads when none are chosen.
pub const DEFAULT_BUFFERS: [&str; 3] = ["main", "system", "crash"];

impl LogcatSpec {
    /// The buffers as logcat takes them: `main,system,crash`.
    pub fn buffers_arg(&self) -> String {
        let b: Vec<&str> = self.buffers.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
        if b.is_empty() { DEFAULT_BUFFERS.join(",") } else { b.join(",") }
    }

    /// Its name in Sources and tabs: `pixel-7:logcat`, with the app
    /// (`pixel-7:logcat · com.example.shop`), with the first of several and
    /// how many more (`pixel-7:logcat · com.example.shop +2`).
    pub fn name(&self, device: &str) -> String {
        let all = self.apps();
        match all.as_slice() {
            [] => format!("{device}:logcat"),
            [one] => format!("{device}:logcat · {one}"),
            [first, rest @ ..] => format!("{device}:logcat · {first} +{}", rest.len()),
        }
    }

    /// The apps without blanks and repeats.
    pub fn apps(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in self.packages.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
            if !out.iter().any(|o| o == p) {
                out.push(p.to_string());
            }
        }
        out
    }

    /// Its tooltip: every app, one per line (empty: every app of the device).
    pub fn tooltip(&self, device: &str) -> String {
        let all = self.apps();
        if all.is_empty() { format!("{device}: every app") } else { format!("{device}: {}", all.join("\n")) }
    }
}

/// The apps in a text typed or stored as one: separated by commas, spaces or
/// line breaks (`com.a, com.b`); no blanks, no repeats.
pub fn parse_packages(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).map(str::trim).filter(|p| !p.is_empty()) {
        if !out.iter().any(|o| o == p) {
            out.push(p.to_string());
        }
    }
    out
}

/// The apps as the one text a field shows: `com.a, com.b`.
pub fn packages_text(packages: &[String]) -> String {
    packages.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

impl Remote for AdbRemote {
    fn connect(&self, d: &Device, events: mpsc::UnboundedSender<ConnEvent>) {
        let place = self.place(d);
        let server = self.server.clone();
        let handle = self.rt.handle().clone();
        let name = d.name.clone();
        let (sessions, info) = (self.sessions.clone(), self.info.clone());
        std::thread::spawn(move || {
            let tx = events.clone();
            let result = handle.block_on(async {
                let mut step = |s: String| {
                    let _ = tx.send(ConnEvent::Step(s));
                };
                let s = adb::live::reach(&server, &place, &mut step).await?;
                // The round trip of a command that does nothing.
                let started = std::time::Instant::now();
                let _ = s.run("true").await;
                let ms = started.elapsed().as_millis() as u64;
                let asked = now_ms();
                let out = s.run("getprop ro.build.version.release; date +%s%3N").await.ok();
                // The device read its clock about halfway through the round trip.
                let mid = (asked + now_ms()) / 2;
                Ok::<_, log_core::remote::ConnectError>((s, ms, out, mid))
            });
            match result {
                Ok((s, ms, out, mid)) => {
                    let mut i = AdbInfo { reach: s.found.reach.label().to_string(), v2: s.v2, ..Default::default() };
                    if let Some(out) = out {
                        let text = out.stdout_text();
                        let mut lines = text.lines();
                        i.android = lines.next().unwrap_or("").trim().to_string();
                        i.clock_ahead_ms = lines.next().and_then(|l| l.trim().parse::<i64>().ok()).map(|t| t - mid as i64);
                    }
                    if !i.android.is_empty() {
                        let _ = events.send(ConnEvent::Step(format!("Android {}", i.android)));
                    }
                    if !s.v2 {
                        let _ = events.send(ConnEvent::Step(format!("{name} (Android {}) gives no exit status", i.android)));
                    }
                    sessions.lock().unwrap().insert(name.clone(), Arc::new(s));
                    info.lock().unwrap().insert(name.clone(), i);
                    let _ = events.send(ConnEvent::Ready(Some(ms)));
                }
                Err(e) => {
                    let _ = events.send(ConnEvent::Failed(e.message()));
                }
            }
        });
    }

    /// Test: what adb says of the device (its serial, or its address after
    /// `adb connect`): `Pixel 7 · device`, `unauthorized: accept the prompt
    /// on the phone`, `offline`. Nothing is waited for, nothing kept.
    fn probe(&self, d: &Device, _events: mpsc::UnboundedSender<ConnEvent>) -> Result<String, String> {
        let place = self.place(d);
        self.rt.block_on(adb::live::probe(&self.server, &place))
    }

    fn disconnect(&self, d: &Device) {
        self.sessions.lock().unwrap().remove(&d.name);
    }

    fn list(&self, _d: &Device, _dir: &str) -> Result<Vec<FileEntry>, String> {
        Err(FILES_LATER.into())
    }
    fn mkdir(&self, _d: &Device, _path: &str) -> Result<(), String> {
        Err(FILES_LATER.into())
    }
    fn delete(&self, _d: &Device, _path: &str, _is_dir: bool) -> Result<(), String> {
        Err(FILES_LATER.into())
    }
    fn upload(&self, _d: &Device, _local: &Path, _remote: &str, _progress: &(dyn Fn(u64, u64) + Sync), _stop: &AtomicBool) -> Result<super::Wrote, String> {
        Err(FILES_LATER.into())
    }
    fn read_file(&self, _d: &Device, _remote: &str, _out: &mut dyn std::io::Write, _progress: &(dyn Fn(u64, u64) + Sync)) -> Result<(), String> {
        Err(FILES_LATER.into())
    }
    fn shell(&self, _d: &Device, _cols: u32, _rows: u32) -> Result<Shell, String> {
        Err(FILES_LATER.into())
    }
    fn shell_cwd(&self, _d: &Device, _pid: u32) -> Option<String> {
        None
    }

    /// `shell,v2,raw:` (stdout and stderr apart, the exit status); without
    /// v2, `shell:` (both mixed as stdout, no exit status).
    fn exec(&self, d: &Device, command: &str, stop: &AtomicBool, out: &mut dyn FnMut(ExecOut)) -> Result<Option<u32>, String> {
        let s = self.session(d)?;
        self.rt.block_on(async {
            let mut run = AdbExec::start(&s.server, &s.serial, command, s.v2).await.map_err(|e| e.to_string())?;
            loop {
                if stop.load(Ordering::SeqCst) {
                    // Closing the socket hangs the command up on the device.
                    drop(run);
                    return Ok(None);
                }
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

    fn follow(&self, d: &Device, what: &Follow, window: usize) -> Result<SourceHandle, String> {
        self.follow_from(d, what, window, None, None)
    }

    fn follow_from(&self, d: &Device, what: &Follow, window: usize, _start: Option<&str>, _resume: Option<ResumeFrom>) -> Result<SourceHandle, String> {
        let base = adb::AdbCommandSource {
            rt: self.rt.handle().clone(),
            server: self.server.clone(),
            place: self.place(d),
            device_id: d.name.clone(),
            command: String::new(),
            preset: None,
            restart_on_exit: false,
            name: String::new(),
            window,
            previous: Vec::new(),
            packages: Vec::new(),
        };
        Ok(match what {
            Follow::Command(command) => adb::AdbCommandSource { command: command.clone(), name: format!("{}$ {command}", d.name), ..base }.spawn(),
            // The source finds the apps' processes itself, on the device (and
            // fails a missing package), before its first Run: nothing here
            // waits for the device.
            Follow::Logcat(spec) => {
                let preset = PresetFields::Logcat { buffers: spec.buffers_arg(), lines: window.min(u32::MAX as usize) as u32 };
                let command = preset.first_command().unwrap_or_default();
                adb::AdbCommandSource { command, preset: Some(preset), restart_on_exit: true, name: spec.name(&d.name), packages: spec.apps(), ..base }.spawn()
            }
            Follow::File(_) => return Err(format!("{}: {FILES_LATER}", d.name)),
            Follow::Tab(_) | Follow::UrlPattern(_) => return Err(format!("{} is not a browser: a tab's console is read from a Device Browser", d.name)),
        })
    }

    fn discover(&self) -> Option<mpsc::UnboundedReceiver<Result<Vec<Found>, String>>> {
        let (tx, rx) = mpsc::unbounded_channel();
        let server = self.server.clone();
        let program = program_setting();
        self.rt.spawn(async move {
            if let Err(e) = adb::live::ensure_server(&server, program).await {
                let _ = tx.send(Err(e.message()));
                return;
            }
            loop {
                match adb::Tracker::start(&server).await {
                    Ok(mut t) => loop {
                        match t.next().await {
                            Ok(list) => {
                                if tx.send(Ok(list)).is_err() {
                                    return;
                                }
                            }
                            Err(_) => break,
                        }
                    },
                    Err(e) => {
                        if tx.send(Err(e.to_string())).is_err() {
                            return;
                        }
                    }
                }
                // The server went away: look again in a second.
                tokio::time::sleep(Duration::from_secs(1)).await;
                if tx.is_closed() {
                    return;
                }
            }
        });
        Some(rx)
    }

    /// The device left adb's list or stopped being ready (its session's
    /// watcher on `track-devices-l` closed it); at once when not connected.
    /// Watched on the adb runtime; the future handed back only waits for
    /// its word, so any executor can await it. It never resolves once the
    /// Device is disconnected (or connected again with a new session).
    fn lost_signal(&self, d: &Device) -> Option<std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>> {
        let s = self.sessions.lock().unwrap().get(&d.name).cloned()?;
        let (sessions, name) = (self.sessions.clone(), d.name.clone());
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        self.rt.spawn(async move {
            loop {
                let current = sessions.lock().unwrap().get(&name).is_some_and(|c| Arc::ptr_eq(c, &s));
                if !current {
                    return;
                }
                if s.is_closed() {
                    let _ = tx.send(());
                    return;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        });
        Some(Box::pin(async move {
            if rx.await.is_err() {
                std::future::pending::<()>().await;
            }
        }))
    }

    fn adb_info(&self, d: &Device) -> Option<AdbInfo> {
        self.info(d)
    }

    fn logcat_replace(&self, d: &Device, spec: &LogcatSpec, window: usize) -> Result<log_core::live::SourceCommand, String> {
        // The source works out the apps' processes itself; a missing package
        // fails there ("<pkg> is not installed on <device>").
        self.session(d)?;
        Ok(replace_with(d, spec, window))
    }

    fn pair(&self, addr: &str, code: &str, sure: bool) -> Result<Paired, PairError> {
        use log_core::adb::program::{self, PairCheck, Places};
        let prog = program::find(&Places::from_env(program_setting())).ok_or_else(|| PairError::Failed(program::NOT_FOUND.to_string()))?;
        let protocol = self.rt.block_on(async { tokio::time::timeout(Duration::from_secs(2), self.server.version()).await.ok()?.ok() });
        match program::pair_check(&prog, protocol) {
            PairCheck::TooOld(why) => return Err(PairError::Failed(why)),
            PairCheck::AskFirst { program: p, server: s } if !sure => return Err(PairError::Ask(program::pair_question(p, s))),
            _ => {}
        }
        let said = program::pair(&prog, addr, code).map_err(PairError::Failed)?;
        let host = addr.trim().rsplit_once(':').map_or(addr.trim(), |(h, _)| h);
        // The device advertises its connect port a moment after pairing.
        let mut connect = None;
        for i in 0..MDNS_LOOKS {
            if i > 0 {
                std::thread::sleep(MDNS_WAIT);
            }
            if let Ok(services) = self.rt.block_on(adb::transport::mdns_services(&self.server)) {
                connect = program::connect_endpoint(&services, host);
                if connect.is_some() {
                    break;
                }
            }
        }
        Ok(Paired { said, connect })
    }

    fn packages(&self, d: &Device) -> Result<Vec<String>, String> {
        let s = self.session(d)?;
        self.rt.block_on(adb::packages::installed(&s.server, &s.serial, s.v2)).map_err(|e| e.to_string())
    }

    fn draft_packages(&self, d: &Device) -> Result<Vec<String>, String> {
        let place = self.place(d);
        self.rt.block_on(adb::live::installed_apps(&self.server, &place))
    }
}

/// The Replace that tells a followed Logcat of `d` to read `spec` (its apps)
/// from now on.
pub fn replace_with(d: &Device, spec: &LogcatSpec, window: usize) -> log_core::live::SourceCommand {
    let preset = PresetFields::Logcat { buffers: spec.buffers_arg(), lines: window.min(u32::MAX as usize) as u32 };
    let command = preset.first_command().unwrap_or_default();
    log_core::live::SourceCommand::Replace {
        server_id: d.name.clone(),
        target: log_core::workspace::RemoteTarget::Command { command, preset: Some(preset), restart_on_exit: true, packages: spec.apps() },
        name: spec.name(&d.name),
    }
}

/// The ADB program setting (Settings › Live & remote › ADB); None: found on its own.
pub fn program_setting() -> Option<PathBuf> {
    let p = crate::prefs::Prefs::load().choice(crate::prefs::ADB_PROGRAM);
    (!p.trim().is_empty()).then(|| PathBuf::from(p.trim()))
}

/// The line under the ADB program setting: the program found (and its
/// version), and whether a server runs now. Blocking.
pub fn found_line() -> String {
    use log_core::adb::program::{self, Places};
    let prog = match program::find(&Places::from_env(program_setting())) {
        Some(p) => format!("Found adb {} · {}", p.version.text, p.path.display()),
        None => program::NOT_FOUND.to_string(),
    };
    let server = AdbServer::from_env();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build();
    let running = rt.ok().and_then(|rt| rt.block_on(async { tokio::time::timeout(Duration::from_secs(2), server.version()).await.ok()?.ok() }));
    match running {
        Some(v) => format!("{prog} · server {} running (protocol {v})", server.addr),
        None => format!("{prog} · no server running now"),
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logcat_spec_names_and_buffers() {
        let s = LogcatSpec::default();
        assert_eq!(s.buffers_arg(), "main,system,crash");
        assert_eq!(s.name("pixel-7"), "pixel-7:logcat");
        let s = LogcatSpec { buffers: vec!["main".into(), " events ".into(), String::new()], packages: vec!["com.example.shop".into()] };
        assert_eq!(s.buffers_arg(), "main,events");
        assert_eq!(s.name("pixel-7"), "pixel-7:logcat · com.example.shop");
    }

    #[test]
    fn logcat_spec_name_of_several_apps_is_the_first_and_how_many_more() {
        let s = LogcatSpec { buffers: vec![], packages: vec![" com.a ".into(), "com.b".into(), String::new(), "com.c".into(), "com.b".into()] };
        assert_eq!(s.apps(), vec!["com.a", "com.b", "com.c"]);
        assert_eq!(s.name("pixel-7"), "pixel-7:logcat · com.a +2");
        assert_eq!(s.tooltip("pixel-7"), "pixel-7: com.a\ncom.b\ncom.c");
        let none = LogcatSpec { buffers: vec![], packages: vec!["  ".into()] };
        assert_eq!(none.name("pixel-7"), "pixel-7:logcat");
        assert_eq!(none.tooltip("pixel-7"), "pixel-7: every app");
    }

    #[test]
    fn apps_are_parsed_from_commas_spaces_and_lines() {
        assert_eq!(parse_packages("com.a, com.b  com.c\ncom.a;com.d"), vec!["com.a", "com.b", "com.c", "com.d"]);
        assert!(parse_packages("  , ").is_empty());
        assert_eq!(parse_packages("com.a"), vec!["com.a"]);
        assert_eq!(packages_text(&["com.a".to_string(), " ".to_string(), "com.b".to_string()]), "com.a, com.b");
    }
}
