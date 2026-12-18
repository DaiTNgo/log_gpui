//! The adb client against a fake adb server that answers from scripts and
//! from bytes recorded on an Android 16 emulator
//! (`src/adb/testdata/index.txt`).

use log_core::adb::devices::{self, DeviceState, Tracker};
use log_core::adb::shell::{self, AdbExec};
use log_core::adb::{packages, transport, AdbError, AdbServer};
use log_core::remote::ExecEvent;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

macro_rules! rec {
    ($name:literal) => {
        include_bytes!(concat!("../src/adb/testdata/", $name)).to_vec()
    };
}

/// What the fake expects next on a connection.
enum Expect {
    /// A service request with this name.
    Service(&'static str),
    /// These raw bytes (stdin packets).
    Raw(Vec<u8>),
    /// Nothing: wait this many milliseconds, then answer.
    Wait(u64),
}

/// One connection's script: each expected request and the bytes answered.
/// After the last step the connection closes, unless the script ends with
/// a long `Wait`.
type Script = Vec<(Expect, Vec<u8>)>;

async fn read_service(s: &mut tokio::net::TcpStream) -> Option<String> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len).await.ok()?;
    let n = usize::from_str_radix(std::str::from_utf8(&len).ok()?, 16).ok()?;
    let mut buf = vec![0u8; n];
    s.read_exact(&mut buf).await.ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// A fake server. Each connection takes the first unused script whose first
/// service is the one asked, so connections may come in any order.
async fn fake(scripts: Vec<Script>) -> AdbServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let scripts = std::sync::Arc::new(std::sync::Mutex::new(scripts.into_iter().map(Some).collect::<Vec<_>>()));
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else { return };
            let scripts = scripts.clone();
            tokio::spawn(async move {
                let Some(first) = read_service(&mut s).await else { return };
                let script = {
                    let mut all = scripts.lock().unwrap();
                    all.iter_mut()
                        .find(|sc| matches!(sc.as_ref().and_then(|v| v.first()), Some((Expect::Service(n), _)) if *n == first))
                        .and_then(Option::take)
                };
                let Some(script) = script else {
                    let msg = format!("unexpected service {first}");
                    let _ = s.write_all(format!("FAIL{:04x}{msg}", msg.len()).as_bytes()).await;
                    return;
                };
                for (i, (expect, reply)) in script.into_iter().enumerate() {
                    match expect {
                        Expect::Service(name) if i == 0 => assert_eq!(first, name),
                        Expect::Service(name) => assert_eq!(read_service(&mut s).await.as_deref(), Some(name)),
                        Expect::Raw(want) => {
                            let mut buf = vec![0u8; want.len()];
                            s.read_exact(&mut buf).await.unwrap();
                            assert_eq!(buf, want);
                        }
                        Expect::Wait(ms) => tokio::time::sleep(std::time::Duration::from_millis(ms)).await,
                    }
                    if s.write_all(&reply).await.is_err() {
                        return;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            });
        }
    });
    AdbServer::new(addr)
}

fn device(service: &'static str, reply: Vec<u8>) -> Script {
    vec![(Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()), (Expect::Service(service), reply)]
}

async fn events(mut exec: AdbExec) -> Vec<ExecEvent> {
    let mut out = Vec::new();
    while let Some(e) = exec.next().await {
        out.push(e);
    }
    out
}

#[tokio::test]
async fn version_is_hex() {
    let server = fake(vec![vec![(Expect::Service("host:version"), rec!("host_version.bin"))]]).await;
    assert_eq!(server.version().await.unwrap(), 41);
}

#[tokio::test]
async fn fail_carries_the_servers_words() {
    let server = fake(vec![vec![(Expect::Service("host:transport:NOPE123"), rec!("host_transport_unknown.bin"))]]).await;
    let err = server.transport("NOPE123").await.err().unwrap();
    assert_eq!(err, AdbError::Fail("device 'NOPE123' not found".into()));
}

#[tokio::test]
async fn no_server_is_said_so() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    drop(listener);
    let err = AdbServer::new(addr).version().await.err().unwrap();
    assert!(matches!(err, AdbError::NoServer(_)), "{err:?}");
}

#[tokio::test]
async fn devices_and_features() {
    let server = fake(vec![
        vec![(Expect::Service("host:devices-l"), rec!("host_devices_l.bin"))],
        vec![(Expect::Service("host-serial:emulator-5554:features"), rec!("host_features.bin"))],
    ])
    .await;
    let list = devices::list(&server).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].serial, "emulator-5554");
    assert_eq!(list[0].state, DeviceState::Device);
    let features = transport::features(&server, "emulator-5554").await.unwrap();
    assert!(features.iter().any(|f| f == "shell_v2"));
    assert!(features.iter().any(|f| f == "ls_v2"));
}

#[tokio::test]
async fn tracking_through_a_reboot() {
    let server = fake(vec![vec![(Expect::Service("host:track-devices-l"), rec!("track_devices_l_reboot.bin"))]]).await;
    let mut t = Tracker::start(&server).await.unwrap();
    let mut states = Vec::new();
    while let Ok(list) = t.next().await {
        states.push(list.iter().map(|f| f.state.clone()).collect::<Vec<_>>());
    }
    use DeviceState::*;
    assert_eq!(
        states,
        vec![vec![Device], vec![Offline], vec![], vec![Offline], vec![Authorizing], vec![Offline], vec![Device]]
    );
}

#[tokio::test]
async fn shell_v2_keeps_streams_and_exit_apart() {
    let cmd = "echo out; echo err 1>&2; exit 3";
    let server = fake(vec![device("shell,v2,raw:echo out; echo err 1>&2; exit 3", rec!("shell_v2_echo.bin"))]).await;
    let exec = AdbExec::start(&server, "emulator-5554", cmd, true).await.unwrap();
    assert_eq!(
        events(exec).await,
        vec![ExecEvent::Stdout(b"out\n".to_vec()), ExecEvent::Stderr(b"err\n".to_vec()), ExecEvent::Exited(Some(3))]
    );
}

#[tokio::test]
async fn shell_v1_mixes_and_has_no_exit_status() {
    let server = fake(vec![device("shell:echo out; echo err 1>&2; exit 3", rec!("shell_v1_echo.bin"))]).await;
    let out = shell::run(&server, "emulator-5554", "echo out; echo err 1>&2; exit 3", false).await.unwrap();
    assert_eq!(out.stdout, b"out\nerr\n".to_vec());
    assert!(out.stderr.is_empty());
    assert_eq!(out.status, None);
}

#[tokio::test]
async fn stdin_then_close() {
    let mut stdin = vec![0u8, 6, 0, 0, 0];
    stdin.extend_from_slice(b"hello\n");
    stdin.extend_from_slice(&[4, 0, 0, 0, 0]);
    let mut rec = rec!("shell_v2_stdin_close.bin");
    let packets = rec.split_off(4);
    let server = fake(vec![vec![
        (Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()),
        (Expect::Service("shell,v2,raw:cat"), rec),
        (Expect::Raw(stdin), packets),
    ]])
    .await;
    let mut exec = AdbExec::start(&server, "emulator-5554", "cat", true).await.unwrap();
    exec.write_stdin(b"hello\n").await.unwrap();
    exec.close_stdin().await.unwrap();
    assert_eq!(events(exec).await, vec![ExecEvent::Stdout(b"hello\n".to_vec()), ExecEvent::Exited(Some(0))]);
}

#[tokio::test]
async fn uid_of_a_package() {
    let svc = "shell,v2,raw:cmd package list packages -U 'com.android.settings' || pm list packages -U 'com.android.settings'";
    let server = fake(vec![device(svc, rec!("packages_U_settings.bin"))]).await;
    let uid = packages::uid(&server, "emulator-5554", "com.android.settings", true).await.unwrap();
    assert_eq!(uid, Some(1000));
}

#[tokio::test]
async fn logcat_error_on_stderr_with_status() {
    let server = fake(vec![device("shell,v2,raw:logcat -b nope -d", rec!("logcat_bad_buffer.bin"))]).await;
    let out = shell::run(&server, "emulator-5554", "logcat -b nope -d", true).await.unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stderr), "logcat: Unknown -b buffer 'nope'.\n");
    assert_eq!(out.status, Some(1));
}

#[tokio::test]
async fn wifi_connect_that_needs_pairing() {
    let msg = "failed to authenticate to 192.168.1.40:37199";
    let mut reply = format!("OKAY{:04x}", msg.len()).into_bytes();
    reply.extend_from_slice(msg.as_bytes());
    let server = fake(vec![vec![(Expect::Service("host:connect:192.168.1.40:37199"), reply)]]).await;
    let err = transport::connect_wifi(&server, "192.168.1.40:37199").await.unwrap_err();
    assert!(transport::needs_pairing(&err));
}

// ---------------------------------------------------------------------------
// A Remote Command over ADB (AdbCommandSource)
// ---------------------------------------------------------------------------

use log_core::adb::{AdbCommandSource, AdbPlace, Target};
use log_core::live::{BreakKind, LineSource, RestartKind, SourceEvent, SourceHandle, SourceStatus};

const EMU: &str = "emulator-5554          device product:sdk_gphone64_arm64 model:sdk_gphone64_arm64 device:emu64a transport_id:2\n";

fn block(text: &str) -> Vec<u8> {
    format!("{:04x}{text}", text.len()).into_bytes()
}

fn okay_block(text: &str) -> Vec<u8> {
    let mut out = b"OKAY".to_vec();
    out.extend(block(text));
    out
}

fn packet(id: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![id];
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out
}

fn version() -> Script {
    vec![(Expect::Service("host:version"), okay_block("0029"))]
}

fn features() -> Script {
    vec![(Expect::Service("host-serial:emulator-5554:features"), rec!("host_features.bin"))]
}

fn source(server: AdbServer, command: &str) -> SourceHandle {
    AdbCommandSource {
        rt: tokio::runtime::Handle::current(),
        server,
        place: AdbPlace {
            name: "emu".into(),
            target: Target { serial: "emulator-5554".into(), host: String::new(), port: 5555 },
            program: None,
        },
        device_id: "d1".into(),
        command: command.into(),
        preset: None,
        restart_on_exit: false,
        name: format!("emu$ {command}"),
        window: 1000,
        previous: Vec::new(),
        packages: Vec::new(),
    }
    .spawn()
}

/// Events until the Run exits (or 10 s pass).
async fn until_exited(handle: &SourceHandle) -> Vec<SourceEvent> {
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    while let Ok(Ok(e)) = tokio::time::timeout_at(deadline, handle.events.recv()).await {
        let done = matches!(e, SourceEvent::Status(SourceStatus::Exited(_)));
        out.push(e);
        if done {
            break;
        }
    }
    out
}

fn appended(events: &[SourceEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            SourceEvent::Append { lines, .. } => Some(lines.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

#[tokio::test]
async fn a_command_runs_and_exits() {
    let mut shell = b"OKAY".to_vec();
    shell.extend(packet(1, b"hi\n"));
    shell.extend(packet(3, &[0]));
    let server = fake(vec![
        version(),
        vec![(Expect::Service("host:track-devices-l"), okay_block(EMU)), (Expect::Wait(10_000), Vec::new())],
        features(),
        device("shell,v2,raw:echo hi", shell),
    ])
    .await;
    let handle = source(server, "echo hi");
    let events = until_exited(&handle).await;
    assert_eq!(appended(&events), vec!["hi".to_string()]);
    assert!(events.iter().any(|e| matches!(e, SourceEvent::Status(SourceStatus::Exited(Some(0))))), "{events:?}");
}

#[tokio::test]
async fn a_lost_device_draws_a_break_and_goes_on() {
    // First Run: one line, then the socket closes with no exit packet (the
    // cable came out) while track-devices shows the device gone.
    let mut first = b"OKAY".to_vec();
    first.extend(packet(1, b"one\n"));
    let mut second = b"OKAY".to_vec();
    second.extend(packet(1, b"two\n"));
    second.extend(packet(3, &[0]));
    let server = fake(vec![
        version(),
        vec![
            (Expect::Service("host:track-devices-l"), okay_block(EMU)),
            (Expect::Wait(300), block("")),
            (Expect::Wait(10_000), Vec::new()),
        ],
        features(),
        vec![
            (Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()),
            (Expect::Service("shell,v2,raw:tail"), first),
            (Expect::Wait(300), Vec::new()),
        ],
        version(),
        vec![(Expect::Service("host:track-devices-l"), okay_block(EMU)), (Expect::Wait(10_000), Vec::new())],
        features(),
        device("shell,v2,raw:tail", second),
    ])
    .await;
    let handle = source(server, "tail");
    let events = until_exited(&handle).await;
    assert_eq!(appended(&events), vec!["one".to_string(), "two".to_string()], "{events:?}");
    let disconnected = events.iter().position(|e| matches!(e, SourceEvent::Break { kind: BreakKind::Disconnected }));
    let restarted = events
        .iter()
        .position(|e| matches!(e, SourceEvent::Break { kind: BreakKind::Restarted(RestartKind::AfterDisconnect) }));
    assert!(disconnected.is_some() && restarted > disconnected, "{events:?}");
    assert!(events.iter().any(|e| matches!(e, SourceEvent::Status(SourceStatus::Reconnecting))));
}

#[tokio::test]
async fn connect_waits_while_unauthorized() {
    let server = fake(vec![
        version(),
        vec![
            (Expect::Service("host:track-devices-l"), okay_block("emulator-5554          unauthorized transport_id:2\n")),
            (Expect::Wait(200), block(EMU)),
            (Expect::Wait(10_000), Vec::new()),
        ],
        features(),
    ])
    .await;
    let place = AdbPlace {
        name: "emu".into(),
        target: Target { serial: "emulator-5554".into(), host: String::new(), port: 5555 },
        program: None,
    };
    let mut steps = Vec::new();
    let session = log_core::adb::live::reach(&server, &place, &mut |s| steps.push(s)).await.unwrap();
    assert!(session.v2);
    assert_eq!(
        steps,
        vec![
            format!("Reaching the adb server ({})", server.addr),
            "Allow USB debugging on the device: unlock it and tap Allow".to_string(),
            "Found sdk gphone64 arm64 (emulator-5554) over Emulator".to_string(),
        ]
    );
}

#[tokio::test]
async fn recovery_stops_with_its_words() {
    let server = fake(vec![
        version(),
        vec![
            (Expect::Service("host:track-devices-l"), okay_block("emulator-5554          recovery transport_id:2\n")),
            (Expect::Wait(10_000), Vec::new()),
        ],
    ])
    .await;
    let place = AdbPlace { name: "emu".into(), target: Target { serial: "emulator-5554".into(), ..Target::default() }, program: None };
    let err = log_core::adb::live::reach(&server, &place, &mut |_| {}).await.err().unwrap();
    assert_eq!(err.message(), "The device is in recovery mode");
}

// ---------------------------------------------------------------------------
// A Logcat of one or more apps (openspec adb-logcat, decision 15): the device's
// whole logcat with `-v uid`, filtered by the app to the processes of the apps
// ---------------------------------------------------------------------------

use log_core::remote::PresetFields;

/// What a fake phone answers to one shell command (shell protocol v2).
struct Shell {
    /// The stdout packets, one packet each.
    out: Vec<Vec<u8>>,
    /// The command goes on running with no exit packet (logcat) instead of
    /// exiting with status 0.
    stays: bool,
}

impl Shell {
    fn once(text: &str) -> Shell {
        Shell { out: vec![text.as_bytes().to_vec()], stays: false }
    }

    /// Lines written one by one, the command staying alive after them.
    fn stream(lines: &[String]) -> Shell {
        Shell { out: lines.iter().map(|l| format!("{l}\n").into_bytes()).collect(), stays: true }
    }
}

/// A fake adb server with one device, `emulator-5554`, that answers every
/// shell command from `answer` (the command as the shell gets it). The
/// commands asked are kept in the returned list, in order.
async fn fake_phone(
    answer: impl Fn(&str) -> Shell + Send + Sync + 'static,
) -> (AdbServer, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let answer = std::sync::Arc::new(answer);
    let log = asked.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else { return };
            let (answer, asked) = (answer.clone(), log.clone());
            tokio::spawn(async move {
                let Some(first) = read_service(&mut s).await else { return };
                let hold = || tokio::time::sleep(std::time::Duration::from_secs(60));
                match first.as_str() {
                    "host:version" => {
                        let _ = s.write_all(&okay_block("0029")).await;
                    }
                    "host:track-devices-l" => {
                        let _ = s.write_all(&okay_block(EMU)).await;
                        hold().await;
                    }
                    "host-serial:emulator-5554:features" => {
                        let _ = s.write_all(&rec!("host_features.bin")).await;
                    }
                    "host:transport:emulator-5554" => {
                        let _ = s.write_all(b"OKAY").await;
                        let Some(service) = read_service(&mut s).await else { return };
                        asked.lock().unwrap().push(service.clone());
                        let Some(command) = service.strip_prefix("shell,v2,raw:") else {
                            let msg = format!("unexpected service {service}");
                            let _ = s.write_all(format!("FAIL{:04x}{msg}", msg.len()).as_bytes()).await;
                            return;
                        };
                        let reply = answer(command);
                        let mut bytes = b"OKAY".to_vec();
                        for chunk in &reply.out {
                            bytes.extend(packet(1, chunk));
                        }
                        if reply.stays {
                            let _ = s.write_all(&bytes).await;
                            hold().await;
                        } else {
                            bytes.extend(packet(3, &[0]));
                            let _ = s.write_all(&bytes).await;
                            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        }
                    }
                    other => {
                        let msg = format!("unexpected service {other}");
                        let _ = s.write_all(format!("FAIL{:04x}{msg}", msg.len()).as_bytes()).await;
                    }
                }
            });
        }
    });
    (AdbServer::new(addr), asked)
}

/// One line of the whole-device logcat as `logcat -v threadtime -v year -v zone
/// -v uid` writes it on Android 16: the uid is a number, a column before the
/// pid and the tid (`src/adb/testdata/logcat_uid_app_lines.txt`).
struct Row {
    time: String,
    uid: u32,
    pid: u32,
    tid: u32,
    level: char,
    tag: &'static str,
    msg: String,
}

fn row(second: u32, uid: u32, pid: u32, tid: u32, level: char, tag: &'static str, msg: &str) -> Row {
    Row { time: format!("2026-12-18 10:07:{second:02}.123 +0700"), uid, pid, tid, level, tag, msg: msg.to_string() }
}

impl Row {
    /// As the device sends it.
    fn wire(&self) -> String {
        format!("{} {:>5} {:>5} {:>5} {} {:<8}: {}", self.time, self.uid, self.pid, self.tid, self.level, self.tag, self.msg)
    }

    /// As the app stores it once kept: the line `-v threadtime` gives, no uid.
    fn stored(&self) -> String {
        format!("{} {:>5} {:>5} {} {:<8}: {}", self.time, self.pid, self.tid, self.level, self.tag, self.msg)
    }
}

const APP_UID: u32 = 10123;
const CHAT_UID: u32 = 10150;
const NEWS_UID: u32 = 10160;
const ISOLATED_UID: u32 = 99001;
const SYSTEM_UID: u32 = 1000;
const MAPS: &str = "com.example.maps";
const CHAT: &str = "com.example.chat";

/// The phone's answers to everything but logcat: the packages installed with
/// their uids, the processes running, what the Android version is.
fn phone(packages: &'static str, processes: &'static str, logcat: Vec<String>) -> impl Fn(&str) -> Shell + Send + Sync + 'static {
    move |command: &str| {
        if command.starts_with("logcat") {
            Shell::stream(&logcat)
        } else if command.contains("list packages") {
            Shell::once(packages)
        } else if command.starts_with("ps ") || command.contains(" ps ") {
            Shell::once(processes)
        } else if command.contains("ro.build.version.sdk") {
            Shell::once("36\n")
        } else if command.contains("date") {
            Shell::once("1797471367.198000000\n")
        } else {
            Shell::once("")
        }
    }
}

const PACKAGES: &str = "package:com.example.maps uid:10123\n\
                        package:com.example.maps.beta uid:10199\n\
                        package:com.example.chat uid:10150\n\
                        package:com.example.news uid:10160\n\
                        package:android uid:1000\n";

fn logcat_source(server: AdbServer, packages: &[&str]) -> SourceHandle {
    let preset = PresetFields::Logcat { buffers: "main,system,crash".into(), lines: 1000, advanced: Default::default() };
    AdbCommandSource {
        rt: tokio::runtime::Handle::current(),
        server,
        place: AdbPlace {
            name: "emu".into(),
            target: Target { serial: "emulator-5554".into(), host: String::new(), port: 5555 },
            program: None,
        },
        device_id: "d1".into(),
        command: preset.first_command().unwrap(),
        preset: Some(preset),
        restart_on_exit: true,
        name: "emu:logcat".into(),
        window: 1000,
        previous: Vec::new(),
        packages: packages.iter().map(|p| p.to_string()).collect(),
    }
    .spawn()
}

/// Events of a Logcat until `lines` lines have been appended (or it failed),
/// then half a second more: what comes after the last wanted line, and any
/// line that should have been dropped.
async fn logcat_events(handle: &SourceHandle, lines: usize) -> Vec<SourceEvent> {
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    while appended(&out).len() < lines {
        let Ok(Ok(e)) = tokio::time::timeout_at(deadline, handle.events.recv()).await else { break };
        let failed = matches!(e, SourceEvent::Status(SourceStatus::Error(_)));
        out.push(e);
        if failed {
            return out;
        }
    }
    let more = tokio::time::Instant::now() + std::time::Duration::from_millis(500);
    while let Ok(Ok(e)) = tokio::time::timeout_at(more, handle.events.recv()).await {
        out.push(e);
    }
    out
}

/// The lists of running processes the source told, one after the other.
fn process_lists(events: &[SourceEvent]) -> Vec<Vec<(u32, String)>> {
    let mut out: Vec<Vec<(u32, String)>> = Vec::new();
    for e in events {
        if let SourceEvent::Processes(list) = e {
            if out.last() != Some(list) {
                out.push(list.clone());
            }
        }
    }
    out
}

fn proc(pid: u32, name: &str) -> (u32, String) {
    (pid, name.to_string())
}

#[tokio::test]
async fn a_logcat_of_one_app_keeps_its_processes_and_the_systems_lines_about_it() {
    // Processes found at start, from `ps`: the app, its `:remote` process (same
    // uid) and an isolated `:render` service under a uid of its own.
    let processes = "  PID   UID NAME\n\
                        1     0 init\n\
                      629  1000 system_server\n\
                     4127 10123 com.example.maps\n\
                     4190 10123 com.example.maps:remote\n\
                     4310 99001 com.example.maps:render\n\
                     4500 10150 com.example.chat\n\
                     4510 10199 com.example.maps.beta\n\
                     4601   123 [kworker/u8:3]\n";
    // (row, kept)
    let rows: Vec<(Row, bool)> = vec![
        (row(1, APP_UID, 4127, 4127, 'I', "MapsApp", "Camera moved to 48.85,2.35"), true),
        (row(1, CHAT_UID, 4500, 4500, 'D', "ChatApp", "typing indicator on"), false),
        (row(2, SYSTEM_UID, 629, 658, 'W', "ActivityManager", "Slow operation: 73ms so far"), false),
        (row(2, APP_UID, 4190, 4215, 'I', "MapsRemote", "Tile cache warmed"), true),
        (row(3, ISOLATED_UID, 4310, 4310, 'I', "Render", "Isolated renderer up"), true),
        // The system starts the `:sync` process (same uid), then it logs at once.
        (
            row(4, SYSTEM_UID, 629, 658, 'I', "ActivityManager", "Start proc 4201:com.example.maps:sync/u0a123 for service {com.example.maps/com.example.maps.SyncService}"),
            true,
        ),
        (row(4, APP_UID, 4201, 4201, 'I', "MapsSync", "Sync started"), true),
        // Another app's process starting is not the app's.
        (
            row(5, SYSTEM_UID, 629, 658, 'I', "ActivityManager", "Start proc 4600:com.example.chat:push/u0a150 for service {com.example.chat/com.example.chat.Push}"),
            false,
        ),
        // A new isolated process: its uid is new, only its pid is known.
        (
            row(6, SYSTEM_UID, 629, 658, 'I', "ActivityManager", "Start proc 4330:com.example.maps:render2/u0i2 for service {com.example.maps/com.example.maps.RenderService}"),
            true,
        ),
        (row(6, 99002, 4330, 4330, 'I', "Render", "Second renderer: first line"), true),
        // An ANR: the system's lines naming the app or its pid.
        (row(7, SYSTEM_UID, 629, 650, 'E', "ActivityManager", "ANR in com.example.maps (com.example.maps/.MainActivity)"), true),
        (row(7, SYSTEM_UID, 629, 650, 'E', "ActivityManager", "PID: 4127"), true),
        (row(7, SYSTEM_UID, 629, 650, 'W', "WindowManager", "Input dispatching timed out for another window"), false),
        (row(8, SYSTEM_UID, 629, 1746, 'I', "ActivityManager", "Process com.example.maps:remote (pid 4190) has died: prcp BFGS"), true),
        (row(8, SYSTEM_UID, 629, 1746, 'I', "ActivityManager", "Process com.example.chat:push (pid 4600) has died: prcp BFGS"), false),
        (row(9, APP_UID, 4127, 4127, 'E', "AndroidRuntime", "FATAL EXCEPTION: main"), true),
        (row(9, NEWS_UID, 4800, 4800, 'I', "NewsApp", "last line of another app"), false),
    ];
    let mut stream = vec!["--------- beginning of main".to_string()];
    stream.extend(rows.iter().map(|(r, _)| r.wire()));
    let mut want = vec!["--------- beginning of main".to_string()];
    want.extend(rows.iter().filter(|(_, kept)| *kept).map(|(r, _)| r.stored()));

    let (server, asked) = fake_phone(phone(PACKAGES, processes, stream)).await;
    let handle = logcat_source(server, &[MAPS]);
    let events = logcat_events(&handle, want.len()).await;

    // Exactly the app's lines, in order, with no uid column.
    assert_eq!(appended(&events), want, "{events:?}");

    // The processes: three found at start, then `:sync` and `:render2` start,
    // then `:remote` dies.
    let main = proc(4127, MAPS);
    let remote = proc(4190, "com.example.maps:remote");
    let render = proc(4310, "com.example.maps:render");
    let sync = proc(4201, "com.example.maps:sync");
    let render2 = proc(4330, "com.example.maps:render2");
    assert_eq!(
        process_lists(&events),
        vec![
            vec![main.clone(), remote.clone(), render.clone()],
            vec![main.clone(), remote.clone(), sync.clone(), render.clone()],
            vec![main.clone(), remote.clone(), sync.clone(), render.clone(), render2.clone()],
            vec![main, sync, render, render2],
        ]
    );

    // Read with the uid and no `--uid`.
    let asked = asked.lock().unwrap().clone();
    let logcat = asked.iter().find(|c| c.starts_with("shell,v2,raw:logcat")).unwrap_or_else(|| panic!("{asked:?}"));
    assert!(logcat.contains(" -v uid") && !logcat.contains("--uid"), "{logcat}");
}

#[tokio::test]
async fn a_logcat_of_several_apps_keeps_the_lines_of_each() {
    let processes = "  PID   UID NAME\n\
                     4127 10123 com.example.maps\n\
                     4500 10150 com.example.chat\n\
                     4800 10160 com.example.news\n";
    let rows: Vec<(Row, bool)> = vec![
        (row(1, APP_UID, 4127, 4127, 'I', "MapsApp", "maps line"), true),
        (row(1, NEWS_UID, 4800, 4800, 'I', "NewsApp", "news line"), false),
        (row(2, CHAT_UID, 4500, 4520, 'D', "ChatApp", "chat line"), true),
        (row(3, SYSTEM_UID, 629, 658, 'I', "ActivityManager", "Start proc 4600:com.example.chat:push/u0a150 for service {com.example.chat/.Push}"), true),
        (row(3, CHAT_UID, 4600, 4600, 'I', "ChatPush", "push process line"), true),
        (row(4, NEWS_UID, 4800, 4800, 'I', "NewsApp", "last line of another app"), false),
    ];
    let stream: Vec<String> = rows.iter().map(|(r, _)| r.wire()).collect();
    let want: Vec<String> = rows.iter().filter(|(_, kept)| *kept).map(|(r, _)| r.stored()).collect();

    let (server, _) = fake_phone(phone(PACKAGES, processes, stream)).await;
    let handle = logcat_source(server, &[MAPS, CHAT]);
    let events = logcat_events(&handle, want.len()).await;
    assert_eq!(appended(&events), want, "{events:?}");
    let lists = process_lists(&events);
    assert_eq!(lists.first(), Some(&vec![proc(4127, MAPS), proc(4500, CHAT)]), "{lists:?}");
    assert_eq!(
        lists.last(),
        Some(&vec![proc(4127, MAPS), proc(4500, CHAT), proc(4600, "com.example.chat:push")]),
        "{lists:?}"
    );
}

#[tokio::test]
async fn an_app_that_is_not_installed_fails_the_logcat() {
    let (server, asked) = fake_phone(phone(PACKAGES, "  PID   UID NAME\n", Vec::new())).await;
    let handle = logcat_source(server, &["com.example.shop"]);
    let events = logcat_events(&handle, 1).await;
    let error = events.iter().find_map(|e| match e {
        SourceEvent::Status(SourceStatus::Error(m)) => Some(m.clone()),
        _ => None,
    });
    assert_eq!(error.as_deref(), Some("com.example.shop is not installed on emu"), "{events:?}");
    assert!(appended(&events).is_empty(), "{events:?}");
    // Logcat itself was never run.
    let asked = asked.lock().unwrap().clone();
    assert!(!asked.iter().any(|c| c.contains("logcat")), "{asked:?}");
}

#[tokio::test]
async fn one_missing_app_among_several_fails_the_logcat() {
    let (server, _) = fake_phone(phone(PACKAGES, "  PID   UID NAME\n", Vec::new())).await;
    let handle = logcat_source(server, &[MAPS, "com.example.shop"]);
    let events = logcat_events(&handle, 1).await;
    let error = events.iter().find_map(|e| match e {
        SourceEvent::Status(SourceStatus::Error(m)) => Some(m.clone()),
        _ => None,
    });
    assert_eq!(error.as_deref(), Some("com.example.shop is not installed on emu"), "{events:?}");
}

#[tokio::test]
async fn an_app_with_a_system_uid_is_found_by_its_pids_only() {
    // `com.android.settings` runs as uid 1000: that uid must not let the
    // system's other lines in.
    let packages: &'static str = "package:com.android.settings uid:1000\npackage:android uid:1000\n";
    let processes = "  PID   UID NAME\n\
                      629  1000 system_server\n\
                     1073  1000 com.android.settings\n";
    let rows: Vec<(Row, bool)> = vec![
        (row(1, SYSTEM_UID, 629, 658, 'W', "ActivityManager", "Slow operation: 73ms so far"), false),
        (row(2, SYSTEM_UID, 1073, 1073, 'I', "Settings", "Settings opened"), true),
        (row(3, SYSTEM_UID, 629, 658, 'I', "ActivityManager", "Displayed com.android.settings/.Settings: +310ms"), true),
        (row(4, SYSTEM_UID, 629, 658, 'I', "PowerManager", "Wake lock acquired"), false),
    ];
    let stream: Vec<String> = rows.iter().map(|(r, _)| r.wire()).collect();
    let want: Vec<String> = rows.iter().filter(|(_, kept)| *kept).map(|(r, _)| r.stored()).collect();
    let (server, _) = fake_phone(phone(packages, processes, stream)).await;
    let handle = logcat_source(server, &["com.android.settings"]);
    let events = logcat_events(&handle, want.len()).await;
    assert_eq!(appended(&events), want, "{events:?}");
}

// ---------------------------------------------------------------------------
// Advanced options of a Logcat (openspec `logcat-advanced`, 7.1): the command
// the phone gets, the columns of its lines, Arrival Time and the restart of a
// Logcat whose lines have no date, and options that never reach the phone.
// ---------------------------------------------------------------------------

use log_core::adb::advanced::{LogcatAdvanced, LogcatLayout};
use log_core::log_format::{compile_template, logcat_template_for_id};
use log_core::remote::check_advanced;

/// A Logcat with the Advanced options `advanced` on `emulator-5554`, no app.
fn logcat_source_with(server: AdbServer, advanced: LogcatAdvanced) -> SourceHandle {
    let preset = PresetFields::Logcat { buffers: "main,system,crash".into(), lines: 500, advanced };
    AdbCommandSource {
        rt: tokio::runtime::Handle::current(),
        server,
        place: AdbPlace {
            name: "emu".into(),
            target: Target { serial: "emulator-5554".into(), host: String::new(), port: 5555 },
            program: None,
        },
        device_id: "d1".into(),
        command: preset.first_command().unwrap(),
        preset: Some(preset),
        restart_on_exit: true,
        name: "emu:logcat".into(),
        window: 1000,
        previous: Vec::new(),
        packages: Vec::new(),
    }
    .spawn()
}

/// The Arrival Time of each batch of lines (`None`: the lines carry their own time).
fn arrivals(events: &[SourceEvent]) -> Vec<Option<i64>> {
    events
        .iter()
        .filter_map(|e| match e {
            SourceEvent::Append { arrival_ms, .. } => Some(*arrival_ms),
            _ => None,
        })
        .collect()
}

/// The first `logcat` command the phone was asked to run, as the service it was asked as.
fn first_logcat(asked: &std::sync::Mutex<Vec<String>>) -> String {
    let asked = asked.lock().unwrap().clone();
    asked.iter().find(|c| c.starts_with("shell,v2,raw:logcat")).cloned().unwrap_or_else(|| panic!("no logcat asked: {asked:?}"))
}

/// What the built-in format `id` reads of `line`, field by field.
fn read_with(id: &str, line: &str) -> std::collections::HashMap<String, String> {
    let f = compile_template(logcat_template_for_id(id).unwrap()).unwrap();
    f.read(line).unwrap_or_else(|| panic!("{id} does not read {line:?}")).into_iter().map(|(k, r)| (k, line[r].to_string())).collect()
}

#[tokio::test]
async fn a_time_logcat_with_a_filter_on_the_device_sends_its_command_and_is_read_by_its_columns() {
    let advanced = LogcatAdvanced { layout: LogcatLayout::Time, device_filter: "OkHttp:D *:S".into(), ..Default::default() };
    // What the preset writes; the phone gets it without `-v uid` when no app is set.
    let preset = PresetFields::Logcat { buffers: "main,system,crash".into(), lines: 500, advanced: advanced.clone() };
    assert_eq!(
        preset.first_command().unwrap(),
        "logcat -v time -v year -v zone -v uid -b main,system,crash -T 500 OkHttp:D '*:S'"
    );
    let stream = vec![
        "2026-12-18 10:07:01.123 +0700 D/OkHttp  ( 4127): --> GET /v1/shop".to_string(),
        "2026-12-18 10:07:02.456 +0700 W/OkHttp  ( 4127): <-- 503 Service Unavailable".to_string(),
    ];
    let (server, asked) = fake_phone(phone(PACKAGES, "  PID   UID NAME\n", stream.clone())).await;
    let handle = logcat_source_with(server, advanced);
    let events = logcat_events(&handle, 2).await;

    // The exact command: layout, year and zone, buffers, newest 500, filter words (`*:S` quoted).
    assert_eq!(first_logcat(&asked), "shell,v2,raw:logcat -v time -v year -v zone -b main,system,crash -T 500 OkHttp:D '*:S'");
    // The lines come as the device wrote them, and carry their own time: no Arrival Time.
    assert_eq!(appended(&events), stream, "{events:?}");
    assert!(arrivals(&events).iter().all(Option::is_none), "{events:?}");
    // Read with the layout's format: the columns of `-v time`.
    let first = read_with("builtin-logcat-time", &stream[0]);
    assert_eq!(first["timestamp"], "2026-12-18 10:07:01.123 +0700");
    assert_eq!((first["level"].as_str(), first["module"].as_str(), first["pid"].as_str()), ("D", "OkHttp", "4127"));
    assert_eq!(first["message"], "--> GET /v1/shop");
    assert!(!first.contains_key("tid"), "a `time` line has no tid column: {first:?}");
    let second = read_with("builtin-logcat-time", &stream[1]);
    assert_eq!((second["level"].as_str(), second["message"].as_str()), ("W", "<-- 503 Service Unavailable"));
}

#[tokio::test]
async fn a_brief_logcat_gets_arrival_time_on_its_lines() {
    let advanced = LogcatAdvanced { layout: LogcatLayout::Brief, ..Default::default() };
    let stream = vec!["D/OkHttp  ( 4127): --> GET /v1/shop".to_string(), "I/Maps    ( 4127): Camera moved".to_string()];
    let (server, asked) = fake_phone(phone(PACKAGES, "  PID   UID NAME\n", stream.clone())).await;
    let handle = logcat_source_with(server, advanced);
    let before = log_core::index::arrival::local_clock_ms();
    let events = logcat_events(&handle, 2).await;
    let after = log_core::index::arrival::local_clock_ms();

    assert_eq!(first_logcat(&asked), "shell,v2,raw:logcat -v brief -b main,system,crash -T 500");
    // The text stays as logcat wrote it; every batch says when it was read.
    assert_eq!(appended(&events), stream, "{events:?}");
    let times = arrivals(&events);
    assert!(!times.is_empty() && times.iter().all(Option::is_some), "{events:?}");
    for t in times.into_iter().flatten() {
        assert!((before - 1000..=after + 1000).contains(&t), "{t} not between {before} and {after}");
    }
    // The columns of `-v brief`: no timestamp.
    let f = read_with("builtin-logcat-brief", &stream[0]);
    assert!(!f.contains_key("timestamp"), "{f:?}");
    assert_eq!((f["level"].as_str(), f["module"].as_str(), f["pid"].as_str(), f["message"].as_str()), ("D", "OkHttp", "4127", "--> GET /v1/shop"));
}

#[tokio::test]
async fn a_brief_logcat_that_loses_its_device_restarts_from_now_with_a_break() {
    // First Run: one line, then the socket closes with no exit packet while
    // track-devices shows the device gone. The second Run must be `-T 1`: a
    // brief line has no date to resume by, and the fake only knows that command.
    let mut first = b"OKAY".to_vec();
    first.extend(packet(1, b"D/OkHttp  ( 4127): one\n"));
    let mut second = b"OKAY".to_vec();
    second.extend(packet(1, b"I/OkHttp  ( 4127): two\n"));
    let server = fake(vec![
        version(),
        vec![
            (Expect::Service("host:track-devices-l"), okay_block(EMU)),
            (Expect::Wait(300), block("")),
            (Expect::Wait(10_000), Vec::new()),
        ],
        features(),
        vec![
            (Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()),
            (Expect::Service("shell,v2,raw:logcat -v brief -b main,system,crash -T 500"), first),
            (Expect::Wait(300), Vec::new()),
        ],
        version(),
        vec![(Expect::Service("host:track-devices-l"), okay_block(EMU)), (Expect::Wait(10_000), Vec::new())],
        features(),
        vec![
            (Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()),
            (Expect::Service("shell,v2,raw:logcat -v brief -b main,system,crash -T 1"), second),
            (Expect::Wait(10_000), Vec::new()),
        ],
    ])
    .await;
    let handle = logcat_source_with(server, LogcatAdvanced { layout: LogcatLayout::Brief, ..Default::default() });
    let events = logcat_events(&handle, 2).await;

    // Both Runs read: the second only with `-T 1`, or the fake would have refused it.
    assert_eq!(appended(&events), vec!["D/OkHttp  ( 4127): one".to_string(), "I/OkHttp  ( 4127): two".to_string()], "{events:?}");
    let disconnected = events.iter().position(|e| matches!(e, SourceEvent::Break { kind: BreakKind::Disconnected }));
    let restarted = events
        .iter()
        .position(|e| matches!(e, SourceEvent::Break { kind: BreakKind::Restarted(RestartKind::AfterDisconnect) }));
    assert!(disconnected.is_some() && restarted > disconnected, "{events:?}");
    // Never resumed by time: there is no time to resume from.
    assert!(!events.iter().any(|e| matches!(e, SourceEvent::Break { kind: BreakKind::Resumed(_) })), "{events:?}");
    // The lines of both Runs have Arrival Time.
    let times = arrivals(&events);
    assert!(times.len() >= 2 && times.iter().all(Option::is_some), "{events:?}");
}

#[tokio::test]
async fn a_refused_option_never_reaches_the_server() {
    let plain = "logcat -v threadtime -v year -v zone -b main,system,crash -T 500";
    for (what, advanced, reaches, reason) in [
        (
            "-f in Extra arguments",
            LogcatAdvanced { extra: "-f /sdcard/x".into(), device_filter: "OkHttp:D".into(), ..Default::default() },
            format!("{plain} OkHttp:D"),
            "-f writes to a file on the device: nothing would come here",
        ),
        (
            "-c in Filter on device",
            LogcatAdvanced { device_filter: "OkHttp:D -c".into(), ..Default::default() },
            format!("{plain} OkHttp:D"),
            "-c changes or reports on the buffers and ends: use /logcat-clear or /logcat-stats",
        ),
        (
            "-d in Extra arguments",
            LogcatAdvanced { extra: "-d".into(), ..Default::default() },
            plain.to_string(),
            "-d reads once and ends: use Open last boot's log, or a Logcat reads the newest lines itself",
        ),
    ] {
        // The check says it, with the words of the field.
        let refused = check_advanced(&advanced);
        assert_eq!(refused.iter().map(|r| r.to_string()).collect::<Vec<_>>(), vec![reason.to_string()], "{what}");
        // The command built from it leaves it out whatever the caller did.
        let preset = PresetFields::Logcat { buffers: "main,system,crash".into(), lines: 500, advanced: advanced.clone() };
        let command = preset.first_command().unwrap();
        for word in ["-f", "/sdcard/x", "-c", "-d"] {
            assert!(!command.split(' ').any(|w| w == word), "{what}: {word} is in {command}");
        }
        // And the phone is never asked for it.
        let (server, asked) = fake_phone(phone(PACKAGES, "  PID   UID NAME\n", vec!["I/OkHttp  ( 1): ok".to_string()])).await;
        let handle = logcat_source_with(server, advanced);
        let events = logcat_events(&handle, 1).await;
        assert_eq!(first_logcat(&asked), format!("shell,v2,raw:{reaches}"), "{what}: {events:?}");
        assert!(asked.lock().unwrap().iter().all(|c| !c.contains("/sdcard")), "{what}");
    }
}
