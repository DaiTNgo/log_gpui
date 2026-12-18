//! Following a file on an ADB device (`AdbFileSource`, openspec adb-files,
//! decision 1) against a fake adb server: the first read gets the size and the
//! last lines, `tail -c +<offset+1> -F` follows, and after a lost connection it
//! goes on from the byte it reached, or from the file's start in a new
//! Generation when the file got shorter.

use log_core::adb::{AdbFileSource, AdbPlace, AdbServer, Target};
use log_core::live::{BreakKind, LineSource, SourceEvent, SourceHandle, SourceStatus};

mod adb_support;
use adb_support::*;

const EMU: &str = "emulator-5554          device product:sdk_gphone64_arm64 model:sdk_gphone64_arm64 device:emu64a transport_id:2\n";
const PATH: &str = "/sdcard/app.log";
/// The first read: the size, then the last lines up to that size.
const SNAPSHOT: &str = "shell,v2,raw:s=$(wc -c < '/sdcard/app.log') || exit 1; echo $s; head -c $s '/sdcard/app.log' | tail -n 1000";
const SIZE: &str = "shell,v2,raw:wc -c < '/sdcard/app.log'";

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

/// OKAY and then the packets of what the command printed.
fn reply(packets: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"OKAY".to_vec();
    for p in packets {
        out.extend(p);
    }
    out
}

fn exit(code: u8) -> Vec<u8> {
    packet(3, &[code])
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn version() -> Script {
    vec![(Expect::Service("host:version"), okay_block("0029"))]
}

fn tracking() -> Script {
    vec![(Expect::Service("host:track-devices-l"), okay_block(EMU)), (Expect::Wait(10_000), Vec::new())]
}

fn features() -> Script {
    vec![(Expect::Service("host-serial:emulator-5554:features"), rec!("host_features.bin"))]
}

/// Reaching the device: what the supervisor asks the adb server before a Run.
fn reach() -> Vec<Script> {
    vec![version(), tracking(), features()]
}

/// A command that prints `packets` and ends (the socket closes with no exit
/// packet unless `packets` has one).
fn command(service: &'static str, packets: &[Vec<u8>]) -> Script {
    device(service, reply(packets))
}

/// A command that prints `packets` and stays running.
fn staying(service: &'static str, packets: &[Vec<u8>]) -> Script {
    vec![
        (Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()),
        (Expect::Service(service), reply(packets)),
        (Expect::Wait(10_000), Vec::new()),
    ]
}

/// The first read of a file of `size` bytes whose last lines are `body`.
fn snapshot(size: u64, body: &str) -> Script {
    command(SNAPSHOT, &[packet(1, format!("{size}\n{body}").as_bytes()), exit(0)])
}

fn follow(from: u64, flag: &str) -> &'static str {
    leak(format!("shell,v2,raw:tail -c +{from} {flag} '{PATH}'"))
}

fn source(server: AdbServer) -> SourceHandle {
    AdbFileSource {
        rt: tokio::runtime::Handle::current(),
        server,
        place: AdbPlace {
            name: "emu".into(),
            target: Target { serial: "emulator-5554".into(), host: String::new(), port: 5555 },
            program: None,
        },
        device_id: "d1".into(),
        path: PATH.into(),
        name: format!("emu:{PATH}"),
        window: 1000,
    }
    .spawn()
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

/// Events until `lines` lines have been appended, or the source failed (or
/// 10 s pass).
async fn until_lines(handle: &SourceHandle, lines: usize) -> Vec<SourceEvent> {
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    while appended(&out).len() < lines {
        let Ok(Ok(e)) = tokio::time::timeout_at(deadline, handle.events.recv()).await else { break };
        let failed = matches!(e, SourceEvent::Status(SourceStatus::Error(_) | SourceStatus::Exited(_)));
        out.push(e);
        if failed {
            break;
        }
    }
    out
}

fn has_break(events: &[SourceEvent], kind: BreakKind) -> bool {
    events.iter().any(|e| matches!(e, SourceEvent::Break { kind: k } if *k == kind))
}

fn position_of_break(events: &[SourceEvent], kind: BreakKind) -> Option<usize> {
    events.iter().position(|e| matches!(e, SourceEvent::Break { kind: k } if *k == kind))
}

#[tokio::test]
async fn it_goes_on_from_the_byte_it_reached_after_a_lost_connection() {
    // 5 bytes held at first ("old1\n"), then "one\ntwo\n" (8 bytes) and the socket
    // closes with no exit packet: the next follow starts at byte 13, so `+14`.
    let mut scripts = reach();
    scripts.push(snapshot(5, "old1\n"));
    scripts.push(command(follow(6, "-F"), &[packet(1, b"one\ntwo\n")]));
    scripts.extend(reach());
    scripts.push(command(SIZE, &[packet(1, b"13\n"), exit(0)]));
    scripts.push(staying(follow(14, "-F"), &[packet(1, b"three\n")]));
    let handle = source(fake(scripts).await);
    let events = until_lines(&handle, 4).await;
    assert_eq!(appended(&events), vec!["old1", "one", "two", "three"], "{events:?}");
    // The lines come with their lengths in the file, line end included.
    let first = events.iter().find_map(|e| match e {
        SourceEvent::Append { bytes, .. } => Some(bytes.clone()),
        _ => None,
    });
    assert_eq!(first, Some(vec![5]));
    assert!(has_break(&events, BreakKind::Disconnected), "{events:?}");
    assert!(has_break(&events, BreakKind::Reconnected), "{events:?}");
    assert!(!has_break(&events, BreakKind::Truncated), "{events:?}");
    assert!(events.iter().any(|e| matches!(e, SourceEvent::Status(SourceStatus::Reconnecting))), "{events:?}");
}

#[tokio::test]
async fn a_shorter_file_is_read_from_its_start_in_a_new_generation() {
    // The same, but the device now says the file is 7 bytes: shorter than the
    // 13 reached, so a Truncated Break and `tail -c +1`.
    let mut scripts = reach();
    scripts.push(snapshot(5, "old1\n"));
    scripts.push(command(follow(6, "-F"), &[packet(1, b"one\ntwo\n")]));
    scripts.extend(reach());
    scripts.push(command(SIZE, &[packet(1, b"7\n"), exit(0)]));
    scripts.push(staying(follow(1, "-F"), &[packet(1, b"fresh\n")]));
    let handle = source(fake(scripts).await);
    let events = until_lines(&handle, 4).await;
    assert_eq!(appended(&events), vec!["old1", "one", "two", "fresh"], "{events:?}");
    let truncated = position_of_break(&events, BreakKind::Truncated).unwrap_or_else(|| panic!("{events:?}"));
    let fresh = events
        .iter()
        .position(|e| matches!(e, SourceEvent::Append { lines, .. } if lines.iter().any(|l| l == "fresh")))
        .unwrap();
    assert!(truncated < fresh, "{events:?}");
}

#[tokio::test]
async fn a_missing_file_after_a_lost_connection_counts_as_shorter() {
    let mut scripts = reach();
    scripts.push(snapshot(5, "old1\n"));
    scripts.push(command(follow(6, "-F"), &[packet(1, b"one\n")]));
    scripts.extend(reach());
    scripts.push(command(SIZE, &[packet(2, b"wc: /sdcard/app.log: No such file or directory\n"), exit(1)]));
    scripts.push(staying(follow(1, "-F"), &[packet(1, b"back\n")]));
    let handle = source(fake(scripts).await);
    let events = until_lines(&handle, 3).await;
    assert_eq!(appended(&events), vec!["old1", "one", "back"], "{events:?}");
    assert!(has_break(&events, BreakKind::Truncated), "{events:?}");
}

#[tokio::test]
async fn a_last_line_without_its_newline_is_read_again_whole() {
    // "a\nhal" is 5 bytes but only "a\n" is a line: the follow starts at byte 2.
    let mut scripts = reach();
    scripts.push(snapshot(5, "a\nhal"));
    scripts.push(staying(follow(3, "-F"), &[packet(1, b"half\nz\n")]));
    let handle = source(fake(scripts).await);
    let events = until_lines(&handle, 3).await;
    assert_eq!(appended(&events), vec!["a", "half", "z"], "{events:?}");
}

#[tokio::test]
async fn a_tail_without_dash_f_is_followed_with_dash_f() {
    let mut scripts = reach();
    scripts.push(snapshot(5, "old1\n"));
    scripts.push(command(follow(6, "-F"), &[packet(2, b"tail: Unknown option F\n"), exit(1)]));
    scripts.push(staying(follow(6, "-f"), &[packet(1, b"x\n")]));
    let handle = source(fake(scripts).await);
    let events = until_lines(&handle, 2).await;
    assert_eq!(appended(&events), vec!["old1", "x"], "{events:?}");
    assert!(!events.iter().any(|e| matches!(e, SourceEvent::Status(SourceStatus::Exited(_)))), "{events:?}");
}

#[tokio::test]
async fn a_file_adb_cannot_read_is_an_error_in_the_devices_words() {
    let mut scripts = reach();
    scripts.push(command(SNAPSHOT, &[packet(2, b"wc: /sdcard/app.log: No such file or directory\n"), exit(1)]));
    let handle = source(fake(scripts).await);
    let events = until_lines(&handle, 1).await;
    let error = events.iter().find_map(|e| match e {
        SourceEvent::Status(SourceStatus::Error(m)) => Some(m.clone()),
        _ => None,
    });
    assert_eq!(error.as_deref(), Some("emu:/sdcard/app.log: wc: /sdcard/app.log: No such file or directory"), "{events:?}");
    assert!(appended(&events).is_empty());
}

#[tokio::test]
async fn tail_saying_the_file_was_truncated_starts_a_new_generation() {
    // Connected all the time: `tail -F` prints its notice on stderr and goes on
    // from the file's start. The offset starts over with it.
    let mut scripts = reach();
    scripts.push(snapshot(5, "old1\n"));
    scripts.push(staying(
        follow(6, "-F"),
        &[packet(1, b"one\n"), packet(2, b"tail: /sdcard/app.log: file truncated\n"), packet(1, b"new\n")],
    ));
    let handle = source(fake(scripts).await);
    let events = until_lines(&handle, 3).await;
    assert_eq!(appended(&events), vec!["old1", "one", "new"], "{events:?}");
    let truncated = position_of_break(&events, BreakKind::Truncated).unwrap_or_else(|| panic!("{events:?}"));
    let new = events
        .iter()
        .position(|e| matches!(e, SourceEvent::Append { lines, .. } if lines.iter().any(|l| l == "new")))
        .unwrap();
    assert!(truncated < new, "{events:?}");
}
