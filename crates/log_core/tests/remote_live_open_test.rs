//! How a Remote File opens in Live: at its end, and through a symlink
//! (`current.log -> app.2026-12-13.1.log`, as pino-roll writes it). Needs a
//! local sshd (`scripts/ssh-test-env.sh`): `SSH_TEST_DIR`, `SSH_TEST_PORT`;
//! skipped without them.
#![cfg(unix)]

use log_core::live::{BreakKind, LineSource, RemoteFileSource, SourceCommand, SourceEvent, SourceHandle};
use log_core::remote::server::{AuthMethod, Server, ServerStore};
use log_core::remote::{KnownHosts, MemorySecrets, RemoteHub};
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Env {
    hub: Arc<RemoteHub>,
    store: ServerStore,
    server_id: String,
    dir: tempfile::TempDir,
}

fn env() -> Option<Env> {
    let key_dir = std::env::var("SSH_TEST_DIR").ok()?;
    let port: u16 = std::env::var("SSH_TEST_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(2222);
    let user = std::env::var("USER").ok()?;
    let mut server = Server::new("web1", "127.0.0.1", &user, AuthMethod::Key { path: format!("{key_dir}/userkey") });
    server.port = port;
    let mut store = ServerStore::default();
    let server_id = store.save(server).unwrap();
    let (hub, requests) = RemoteHub::new(Arc::new(MemorySecrets::default()), Arc::new(Mutex::new(KnownHosts::default())));
    std::thread::spawn(move || {
        while let Ok(req) = requests.recv_blocking() {
            let _ = req.reply.send(true);
        }
    });
    Some(Env { hub, store, server_id, dir: tempfile::tempdir().unwrap() })
}

impl Env {
    fn source(&self, name: &str, window: usize) -> SourceHandle {
        let path = self.dir.path().join(name).to_string_lossy().to_string();
        RemoteFileSource {
            glob_inodes: None,
            resume: None,
            hub: self.hub.clone(),
            servers: Arc::new(Mutex::new(self.store.clone())),
            server_id: self.server_id.clone(),
            path: path.clone(),
            name: format!("web1:{path}"),
            window,
            start_time: None,
        }
        .spawn()
    }
}

fn next(h: &SourceHandle, mut want: impl FnMut(&SourceEvent) -> bool) -> SourceEvent {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        match h.events.try_recv() {
            Ok(e) if want(&e) => return e,
            Ok(_) => {}
            Err(_) => {
                assert!(Instant::now() < deadline, "timed out");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn numbered(range: std::ops::RangeInclusive<usize>) -> String {
    range.map(|i| format!("line {i}\n")).collect()
}

#[test]
fn a_symlinked_file_is_followed_without_false_truncations_and_its_switch_is_a_rotation() {
    let Some(env) = env() else { return };
    let d = env.dir.path();
    std::fs::write(d.join("app.2026-12-13.1.log"), numbered(1..=300)).unwrap();
    std::os::unix::fs::symlink("app.2026-12-13.1.log", d.join("current.log")).unwrap();
    let h = env.source("current.log", 100_000);
    let SourceEvent::Tail { lines, .. } = next(&h, |e| matches!(e, SourceEvent::Tail { .. })) else { unreachable!() };
    assert!(lines.is_empty(), "{lines:?}");
    // Past two inode checks: the link's own few bytes would read as a truncation.
    std::thread::sleep(Duration::from_secs(7));
    let mut f = std::fs::OpenOptions::new().append(true).open(d.join("app.2026-12-13.1.log")).unwrap();
    f.write_all(b"line 301\n").unwrap();
    // (Older lines on the Device are told at the start, not a truncation.)
    let e = next(&h, |e| matches!(e, SourceEvent::Append { .. }) || matches!(e, SourceEvent::Break { kind } if *kind != BreakKind::LeftWindow));
    assert_eq!(e, SourceEvent::Append { lines: vec!["line 301".into()], bytes: vec![9], streams: None, arrival_ms: None });
    // The link points at the next day's file: a rotation, read from its first line.
    std::fs::write(d.join("app.2026-12-14.1.log"), numbered(1_000..=1_002)).unwrap();
    std::fs::remove_file(d.join("current.log")).unwrap();
    std::os::unix::fs::symlink("app.2026-12-14.1.log", d.join("current.log")).unwrap();
    let e = next(&h, |e| matches!(e, SourceEvent::Append { .. } | SourceEvent::Break { .. }));
    assert_eq!(e, SourceEvent::Break { kind: BreakKind::Rotated });
    let SourceEvent::Append { lines, .. } = next(&h, |e| matches!(e, SourceEvent::Append { .. })) else { unreachable!() };
    assert_eq!(lines, vec!["line 1000", "line 1001", "line 1002"]);
    h.send(SourceCommand::Close);
}

#[test]
fn a_remote_file_opens_at_its_end_and_reads_no_older_line() {
    let Some(env) = env() else { return };
    let d = env.dir.path();
    // The last line is still being written.
    std::fs::write(d.join("app.log"), format!("{}half", numbered(1..=20_000))).unwrap();
    let h = env.source("app.log", 100_000);
    let SourceEvent::Tail { lines, .. } = next(&h, |e| matches!(e, SourceEvent::Tail { .. })) else { unreachable!() };
    assert!(lines.is_empty(), "{lines:?}");
    // The app is told older lines are on the Device.
    let e = next(&h, |e| matches!(e, SourceEvent::Break { .. } | SourceEvent::Append { .. }));
    assert_eq!(e, SourceEvent::Break { kind: BreakKind::LeftWindow });
    let mut f = std::fs::OpenOptions::new().append(true).open(d.join("app.log")).unwrap();
    f.write_all(b" done\nline 20002\n").unwrap();
    let mut got = Vec::new();
    while got.len() < 2 {
        match next(&h, |e| matches!(e, SourceEvent::Append { .. } | SourceEvent::Backfill { .. } | SourceEvent::Earlier { .. })) {
            SourceEvent::Append { lines, .. } => got.extend(lines),
            e => panic!("an older line was read: {e:?}"),
        }
    }
    assert_eq!(got, vec!["half done", "line 20002"]);
    // A while later, still nothing older.
    std::thread::sleep(Duration::from_secs(2));
    while let Ok(e) = h.events.try_recv() {
        assert!(!matches!(e, SourceEvent::Backfill { .. } | SourceEvent::Earlier { .. }), "{e:?}");
    }
    // Load more: five older lines, just above the first line that came live.
    h.send(SourceCommand::SetWindow(2 + 5));
    let SourceEvent::Backfill { lines, .. } = next(&h, |e| matches!(e, SourceEvent::Backfill { .. })) else { unreachable!() };
    assert_eq!(lines, vec!["line 19996", "line 19997", "line 19998", "line 19999", "line 20000"]);
    h.send(SourceCommand::Close);
}

#[test]
fn with_a_starting_time_the_lines_since_then_come_first() {
    let Some(env) = env() else { return };
    let d = env.dir.path();
    let text: String = (0..60).map(|m| format!("2026-12-13T09:{m:02}:00.000Z line {m}\n")).collect();
    std::fs::write(d.join("app.log"), text).unwrap();
    let path = d.join("app.log").to_string_lossy().to_string();
    let h = RemoteFileSource {
        glob_inodes: None,
        resume: None,
        hub: env.hub.clone(),
        servers: Arc::new(Mutex::new(env.store.clone())),
        server_id: env.server_id.clone(),
        path: path.clone(),
        name: format!("web1:{path}"),
        window: 100_000,
        start_time: Some("10m".into()),
    }
    .spawn();
    let SourceEvent::Tail { lines, .. } = next(&h, |e| matches!(e, SourceEvent::Tail { .. })) else { unreachable!() };
    assert!(lines.len() >= 10 && lines.len() <= 12, "{} lines", lines.len());
    assert_eq!(lines.last().map(String::as_str), Some("2026-12-13T09:59:00.000Z line 59"));
    h.send(SourceCommand::Close);
}
