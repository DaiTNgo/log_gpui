//! Installing an APK through a fake adb server: streamed to `abb_exec:` or
//! `exec:cmd`, and the push + `pm install` + `rm` fallback of devices with
//! neither.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use log_core::adb::install::install;
use log_core::adb::AdbServer;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

mod adb_support;
use adb_support::*;

/// Three 64 KiB chunks, the last one short.
const LEN: usize = 150_000;

const ABB: &str = "abb_exec:package\0install\0-r\0-S\0150000";
const CMD: &str = "exec:cmd package install -r -S 150000";

fn feats(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// An APK of arbitrary bytes in a temp folder (kept while the folder lives).
fn apk(len: usize) -> (tempfile::TempDir, PathBuf, Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shop.apk");
    let bytes: Vec<u8> = (0..len).map(|i| (i * 7 + 3) as u8).collect();
    std::fs::write(&path, &bytes).unwrap();
    (dir, path, bytes)
}

/// The device side of a streamed install: the service, the APK bytes, then
/// this answer (the connection closes after it).
fn streamed(service: &'static str, bytes: Vec<u8>, answer: &[u8]) -> Script {
    vec![
        (Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()),
        (Expect::Service(service), b"OKAY".to_vec()),
        (Expect::Raw(bytes), answer.to_vec()),
    ]
}

#[tokio::test]
async fn success_through_abb_exec() {
    let (_dir, path, bytes) = apk(LEN);
    let server = fake(vec![streamed(ABB, bytes, b"Success\n")]).await;
    let stop = AtomicBool::new(false);
    let out = install(&server, "emulator-5554", &feats(&["shell_v2", "cmd", "abb_exec"]), &path, &|_, _| {}, &stop).await;
    assert_eq!(out, Ok("Installed".to_string()));
}

#[tokio::test]
async fn success_through_exec_cmd() {
    let (_dir, path, bytes) = apk(LEN);
    let server = fake(vec![streamed(CMD, bytes, b"Success\n")]).await;
    let stop = AtomicBool::new(false);
    let out = install(&server, "emulator-5554", &feats(&["shell_v2", "cmd"]), &path, &|_, _| {}, &stop).await;
    assert_eq!(out, Ok("Installed".to_string()));
}

#[tokio::test]
async fn the_device_refuses_with_its_reason() {
    let (_dir, path, bytes) = apk(LEN);
    let answer = b"Failure [INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade detected: Update version code 1 is older than current 2]\n";
    let server = fake(vec![streamed(ABB, bytes, answer)]).await;
    let stop = AtomicBool::new(false);
    let err = install(&server, "emulator-5554", &feats(&["abb_exec"]), &path, &|_, _| {}, &stop).await.unwrap_err();
    assert_eq!(err, "INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade detected: Update version code 1 is older than current 2");
    assert_eq!(log_core::adb::install::hint(&err), Some("A newer version is installed: uninstall it first"));
}

#[tokio::test]
async fn progress_reaches_the_file_size() {
    let (_dir, path, bytes) = apk(LEN);
    let server = fake(vec![streamed(CMD, bytes, b"Success\n")]).await;
    let stop = AtomicBool::new(false);
    let seen = Mutex::new(Vec::new());
    let record = |sent: u64, total: u64| seen.lock().unwrap().push((sent, total));
    install(&server, "emulator-5554", &feats(&["cmd"]), &path, &record, &stop).await.unwrap();
    let seen = seen.into_inner().unwrap();
    let total = LEN as u64;
    assert_eq!(seen.first(), Some(&(0, total)));
    assert_eq!(seen.last(), Some(&(total, total)));
    assert!(seen.windows(2).all(|w| w[0].0 < w[1].0), "{seen:?}");
    assert!(seen.iter().all(|&(_, t)| t == total));
    assert_eq!(seen.len(), 4, "{seen:?}");
}

#[tokio::test]
async fn cancel_while_sending_closes_the_socket() {
    let (_dir, path, _bytes) = apk(LEN);
    // The device accepts the service and then reads nothing.
    let script: Script = vec![
        (Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()),
        (Expect::Service(ABB), b"OKAY".to_vec()),
        (Expect::Wait(500), Vec::new()),
    ];
    let server = fake(vec![script]).await;
    let stop = AtomicBool::new(false);
    let cancel_after_the_first_chunk = |sent: u64, _total: u64| {
        if sent > 0 {
            stop.store(true, Ordering::Relaxed);
        }
    };
    let err = install(&server, "emulator-5554", &feats(&["abb_exec"]), &path, &cancel_after_the_first_chunk, &stop).await.unwrap_err();
    assert_eq!(err, "Cancelled");
}

#[tokio::test]
async fn cancel_while_waiting_for_the_answer() {
    let (_dir, path, bytes) = apk(1000);
    // The device takes the APK and then thinks for a long time.
    let script: Script = vec![
        (Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()),
        (Expect::Service("abb_exec:package\0install\0-r\0-S\01000"), b"OKAY".to_vec()),
        (Expect::Raw(bytes), Vec::new()),
        (Expect::Wait(5000), Vec::new()),
    ];
    let server = fake(vec![script]).await;
    let stop = Arc::new(AtomicBool::new(false));
    let later = stop.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        later.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let err = install(&server, "emulator-5554", &feats(&["abb_exec"]), &path, &|_, _| {}, &stop).await.unwrap_err();
    assert_eq!(err, "Cancelled");
    assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
}

#[tokio::test]
async fn a_connection_that_ends_without_an_answer_is_an_error() {
    let (_dir, path, bytes) = apk(1000);
    let script: Script = vec![
        (Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()),
        (Expect::Service("abb_exec:package\0install\0-r\0-S\01000"), b"OKAY".to_vec()),
        (Expect::Raw(bytes), Vec::new()),
    ];
    let server = fake(vec![script]).await;
    let stop = AtomicBool::new(false);
    let err = install(&server, "emulator-5554", &feats(&["abb_exec"]), &path, &|_, _| {}, &stop).await.unwrap_err();
    assert!(err.starts_with("adb connection: "), "{err}");
}

#[tokio::test]
async fn a_missing_file_is_told_before_anything_is_sent() {
    let server = fake(vec![]).await;
    let stop = AtomicBool::new(false);
    let path = std::env::temp_dir().join("log-nsh-no-such-file.apk");
    let err = install(&server, "emulator-5554", &feats(&["abb_exec"]), &path, &|_, _| {}, &stop).await.unwrap_err();
    assert!(err.starts_with("Cannot read "), "{err}");
}

// ---------------------------------------------------------------------------
// The fallback of Android 6 and older: push, `pm install -r`, `rm -f`.
// ---------------------------------------------------------------------------

/// What the old device saw, in order.
#[derive(Default)]
struct Seen {
    /// `sync`, `pm install -r '<path>'`, `rm -f '<path>'`.
    events: Vec<String>,
    /// The path of the SEND.
    sync_path: String,
    /// The bytes of the DATA packets.
    pushed: Vec<u8>,
}

fn packet(id: u8, data: &[u8]) -> Vec<u8> {
    let mut out = vec![id];
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out
}

/// Takes SEND / DATA / DONE of a push and answers OKAY, as the device does.
async fn serve_sync(s: &mut TcpStream, seen: &Mutex<Seen>) {
    loop {
        let mut head = [0u8; 8];
        if s.read_exact(&mut head).await.is_err() {
            return;
        }
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        match &head[..4] {
            b"SEND" => {
                let mut buf = vec![0u8; len];
                s.read_exact(&mut buf).await.unwrap();
                let text = String::from_utf8_lossy(&buf).into_owned();
                // `<path>,<mode>`.
                let path = text.rsplit_once(',').map(|(p, _)| p.to_string()).unwrap_or(text);
                seen.lock().unwrap().sync_path = path;
            }
            b"DATA" => {
                let mut buf = vec![0u8; len];
                s.read_exact(&mut buf).await.unwrap();
                seen.lock().unwrap().pushed.extend_from_slice(&buf);
            }
            b"DONE" => {
                // The length field is the file's time: nothing follows.
                seen.lock().unwrap().events.push("sync".to_string());
                s.write_all(b"OKAY\0\0\0\0").await.unwrap();
            }
            // QUIT, or something else: the push is over.
            _ => return,
        }
    }
}

/// A fake device with neither `abb_exec` nor `cmd`: it takes a push over
/// `sync:` and runs `pm install` (answering `pm_answer`) and `rm` in
/// `shell,v2,raw:`. The pushed path is whatever the client picked.
async fn old_device(pm_answer: &'static str) -> (AdbServer, Arc<Mutex<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let seen = Arc::new(Mutex::new(Seen::default()));
    let shared = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else { return };
            let seen = shared.clone();
            tokio::spawn(async move {
                let Some(first) = read_service(&mut s).await else { return };
                assert_eq!(first, "host:transport:emulator-5554");
                s.write_all(b"OKAY").await.unwrap();
                let Some(service) = read_service(&mut s).await else { return };
                s.write_all(b"OKAY").await.unwrap();
                if service == "sync:" {
                    serve_sync(&mut s, &seen).await;
                } else if let Some(command) = service.strip_prefix("shell,v2,raw:") {
                    seen.lock().unwrap().events.push(command.to_string());
                    let mut out = Vec::new();
                    if command.starts_with("pm install") {
                        out.extend(packet(1, pm_answer.as_bytes()));
                    }
                    out.extend(packet(3, &[0]));
                    s.write_all(&out).await.unwrap();
                } else {
                    panic!("unexpected service {service}");
                }
            });
        }
    });
    (AdbServer::new(addr), seen)
}

#[tokio::test]
async fn old_devices_push_install_and_remove() {
    let (_dir, path, bytes) = apk(70_000);
    let (server, seen) = old_device("\tpkg: /data/local/tmp/x.apk\nSuccess\n").await;
    let stop = AtomicBool::new(false);
    let last = Mutex::new((0u64, 0u64));
    let record = |sent: u64, total: u64| *last.lock().unwrap() = (sent, total);
    let out = install(&server, "emulator-5554", &feats(&["shell_v2"]), &path, &record, &stop).await;
    assert_eq!(out, Ok("Installed".to_string()));
    // Pushing is the whole bar.
    assert_eq!(*last.lock().unwrap(), (70_000, 70_000));
    let seen = seen.lock().unwrap();
    assert!(seen.sync_path.starts_with("/data/local/tmp/") && seen.sync_path.ends_with(".apk"), "{}", seen.sync_path);
    assert_eq!(seen.pushed, bytes);
    let p = &seen.sync_path;
    assert_eq!(seen.events, vec!["sync".to_string(), format!("pm install -r '{p}'"), format!("rm -f '{p}'")]);
}

#[tokio::test]
async fn old_devices_remove_the_file_after_a_refusal_too() {
    let (_dir, path, _bytes) = apk(5_000);
    let (server, seen) = old_device("\tpkg: /data/local/tmp/x.apk\nFailure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: signatures do not match]\n").await;
    let stop = AtomicBool::new(false);
    let err = install(&server, "emulator-5554", &feats(&["shell_v2"]), &path, &|_, _| {}, &stop).await.unwrap_err();
    assert_eq!(err, "INSTALL_FAILED_UPDATE_INCOMPATIBLE: signatures do not match");
    let seen = seen.lock().unwrap();
    let p = &seen.sync_path;
    assert_eq!(seen.events.last(), Some(&format!("rm -f '{p}'")));
}
