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
        package: None,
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
