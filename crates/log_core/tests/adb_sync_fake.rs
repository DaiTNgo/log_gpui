//! The adb sync client (`adb::sync`) against a fake adb server: the exact
//! bytes it sends and how it reads what the device answers. The entry
//! layouts are the ones recorded on an Android 16 emulator
//! (`src/adb/testdata/sync_*.bin`).

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use log_core::adb::sync::{self, ListError, SyncEntry, SyncStat};

mod adb_support;
use adb_support::*;

const DIR: u32 = 0o040755;
const FILE: u32 = 0o100644;
const LINK: u32 = 0o120777;

fn frame(id: &[u8; 4], arg: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend_from_slice(&arg.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// A request or a DATA chunk: the id, the payload length, the payload.
fn req(id: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    frame(id, payload.len() as u32, payload)
}

fn data(bytes: &[u8]) -> Vec<u8> {
    req(b"DATA", bytes)
}

fn quit() -> Vec<u8> {
    req(b"QUIT", b"")
}

fn okay() -> Vec<u8> {
    frame(b"OKAY", 0, &[])
}

fn fail(msg: &str) -> Vec<u8> {
    req(b"FAIL", msg.as_bytes())
}

fn stat_reply(mode: u32, size: u32, mtime: u32) -> Vec<u8> {
    let mut out = b"STAT".to_vec();
    for w in [mode, size, mtime] {
        out.extend_from_slice(&w.to_le_bytes());
    }
    out
}

/// A LIST entry: DENT, mode, size, mtime, name length, name.
fn dent(name: &str, mode: u32, size: u32, mtime: u32) -> Vec<u8> {
    let mut out = b"DENT".to_vec();
    for w in [mode, size, mtime, name.len() as u32] {
        out.extend_from_slice(&w.to_le_bytes());
    }
    out.extend_from_slice(name.as_bytes());
    out
}

/// A LIS2 entry (`sync_dent_v2`): DNT2, error, dev, ino, mode, nlink, uid,
/// gid, size, atime, mtime, ctime, name length, name.
fn dnt2(name: &str, error: u32, mode: u32, size: u64, mtime: i64) -> Vec<u8> {
    let mut out = b"DNT2".to_vec();
    out.extend_from_slice(&error.to_le_bytes());
    out.extend_from_slice(&[0u8; 16]); // dev, ino
    out.extend_from_slice(&mode.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes()); // nlink
    out.extend_from_slice(&[0u8; 8]); // uid, gid
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&mtime.to_le_bytes()); // atime
    out.extend_from_slice(&mtime.to_le_bytes());
    out.extend_from_slice(&mtime.to_le_bytes()); // ctime
    out.extend_from_slice(&(name.len() as u32).to_le_bytes());
    out.extend_from_slice(name.as_bytes());
    out
}

/// What ends a listing: DONE, then a zero entry as long as the others.
fn done(v2: bool) -> Vec<u8> {
    let mut out = b"DONE".to_vec();
    out.extend(std::iter::repeat(0u8).take(if v2 { 72 } else { 16 }));
    out
}

/// One connection: the transport, `sync:`, then these requests and answers.
fn sync_script(steps: Vec<(Vec<u8>, Vec<u8>)>) -> Script {
    let mut script: Script = vec![
        (Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()),
        (Expect::Service("sync:"), b"OKAY".to_vec()),
    ];
    script.extend(steps.into_iter().map(|(want, reply)| (Expect::Raw(want), reply)));
    script
}

/// A shell v2 command's answer: OKAY, its stdout if any, its exit status.
fn shell_answer(stdout: &str, exit: u8) -> Vec<u8> {
    let mut out = b"OKAY".to_vec();
    if !stdout.is_empty() {
        out.extend_from_slice(&frame_v2(1, stdout.as_bytes()));
    }
    out.extend_from_slice(&frame_v2(3, &[exit]));
    out
}

fn frame_v2(id: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![id];
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

const SERIAL: &str = "emulator-5554";

fn features(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

fn entry(name: &str, mode: u32, size: u64, mtime: u32, link: bool) -> SyncEntry {
    SyncEntry { name: name.to_string(), mode, size, mtime, link }
}

#[tokio::test]
async fn list_with_list_skips_dot_entries() {
    let reply = [dent(".", DIR, 4096, 1), dent("..", DIR, 4096, 1), dent("Download", DIR, 4096, 10), dent("notes.txt", FILE, 123, 20), done(false)].concat();
    let server = fake(vec![sync_script(vec![
        (req(b"STAT", b"/sdcard/"), stat_reply(DIR, 4096, 1)),
        (req(b"LIST", b"/sdcard"), reply),
        (quit(), vec![]),
    ])])
    .await;
    let entries = sync::list(&server, SERIAL, &features(&["shell_v2"]), "/sdcard").await.unwrap();
    assert_eq!(entries, vec![entry("Download", DIR, 4096, 10, false), entry("notes.txt", FILE, 123, 20, false)]);
    assert!(entries[0].is_dir());
    assert!(!entries[1].is_dir());
}

#[tokio::test]
async fn list_with_lis2_has_sizes_over_4_gb() {
    let reply = [
        dnt2("movie.mkv", 0, FILE, 5_000_000_000, 1_700_000_000),
        dnt2("secret", 13, FILE, 7, 1),
        dnt2("Pictures", 0, DIR, 4096, 1_700_000_100),
        done(true),
    ]
    .concat();
    let server = fake(vec![sync_script(vec![
        (req(b"STAT", b"/sdcard/"), stat_reply(DIR, 4096, 1)),
        (req(b"LIS2", b"/sdcard/"), reply),
        (quit(), vec![]),
    ])])
    .await;
    let entries = sync::list(&server, SERIAL, &features(&["shell_v2", "ls_v2"]), "/sdcard/").await.unwrap();
    // The entry the device marked with an error code is skipped.
    assert_eq!(
        entries,
        vec![entry("movie.mkv", FILE, 5_000_000_000, 1_700_000_000, false), entry("Pictures", DIR, 4096, 1_700_000_100, false)]
    );
}

#[tokio::test]
async fn an_empty_readable_folder_is_an_empty_list() {
    // adbd answers an empty folder and an unreadable one alike (DONE alone):
    // the device's `test -r` says which.
    let probe = "shell,v2,raw:test -r '/sdcard/empty' && test -x '/sdcard/empty' && echo adb-readable";
    let server = fake(vec![
        sync_script(vec![
            (req(b"STAT", b"/sdcard/empty/"), stat_reply(DIR, 4096, 1)),
            (req(b"LIST", b"/sdcard/empty"), done(false)),
            (quit(), vec![]),
        ]),
        device(probe, shell_answer("adb-readable\n", 0)),
    ])
    .await;
    let entries = sync::list(&server, SERIAL, &features(&["shell_v2"]), "/sdcard/empty").await.unwrap();
    assert!(entries.is_empty());
}

#[tokio::test]
async fn an_unreadable_folder_is_told_apart_from_an_empty_one() {
    let probe = "shell,v2,raw:test -r '/data' && test -x '/data' && echo adb-readable";
    let server = fake(vec![
        sync_script(vec![
            (req(b"STAT", b"/data/"), stat_reply(0o040771, 4096, 1)),
            (req(b"LIS2", b"/data"), done(true)),
            (quit(), vec![]),
        ]),
        device(probe, shell_answer("", 1)),
    ])
    .await;
    let err = sync::list(&server, SERIAL, &features(&["shell_v2", "ls_v2"]), "/data").await.unwrap_err();
    assert_eq!(err, ListError::NotReadable);
}

#[tokio::test]
async fn a_missing_path_and_a_file_are_not_folders() {
    let server = fake(vec![
        sync_script(vec![(req(b"STAT", b"/sdcard/nope/"), stat_reply(0, 0, 0)), (quit(), vec![])]),
        sync_script(vec![(req(b"STAT", b"/sdcard/a.txt/"), stat_reply(FILE, 9, 1)), (quit(), vec![])]),
    ])
    .await;
    assert_eq!(sync::list(&server, SERIAL, &[], "/sdcard/nope").await.unwrap_err(), ListError::NotFound);
    assert_eq!(sync::list(&server, SERIAL, &[], "/sdcard/a.txt").await.unwrap_err(), ListError::NotADirectory);
}

#[tokio::test]
async fn a_symlink_to_a_folder_is_a_folder() {
    let reply = [dent("pictures", LINK, 24, 5), dent("dangling", LINK, 10, 6), dent("a.txt", FILE, 1, 7), done(false)].concat();
    let server = fake(vec![
        sync_script(vec![
            (req(b"STAT", b"/sdcard/"), stat_reply(DIR, 4096, 1)),
            (req(b"LIST", b"/sdcard"), reply),
            (quit(), vec![]),
        ]),
        // The targets are asked on another connection, with a trailing slash
        // (STAT is an lstat: the slash makes it follow the link).
        sync_script(vec![
            (req(b"STAT", b"/sdcard/pictures/"), stat_reply(DIR, 4096, 9)),
            (req(b"STAT", b"/sdcard/dangling/"), stat_reply(0, 0, 0)),
            (quit(), vec![]),
        ]),
    ])
    .await;
    let entries = sync::list(&server, SERIAL, &[], "/sdcard").await.unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].name, "pictures");
    assert!(entries[0].link && entries[0].is_dir());
    assert_eq!(entries[1].name, "dangling");
    assert!(entries[1].link && !entries[1].is_dir());
    assert!(!entries[2].link && !entries[2].is_dir());
}

#[tokio::test]
async fn stat_says_none_for_a_path_that_is_not_there() {
    let server = fake(vec![
        sync_script(vec![(req(b"STAT", b"/sdcard/nope"), stat_reply(0, 0, 0)), (quit(), vec![])]),
        sync_script(vec![(req(b"STAT", b"/sdcard/a.txt"), stat_reply(FILE, 42, 1_700_000_000)), (quit(), vec![])]),
    ])
    .await;
    assert_eq!(sync::stat(&server, SERIAL, "/sdcard/nope").await.unwrap(), None);
    let s = sync::stat(&server, SERIAL, "/sdcard/a.txt").await.unwrap().unwrap();
    assert_eq!(s, SyncStat { mode: FILE, size: 42, mtime: 1_700_000_000 });
    assert!(!s.is_dir());
}

/// A file in the temp folder of `len` bytes (a pattern, so a wrong chunk is
/// seen) with its mtime set; removed when dropped.
struct Temp(PathBuf);

impl Temp {
    fn new(tag: &str, len: usize, mtime: u64) -> (Temp, Vec<u8>) {
        let path = std::env::temp_dir().join(format!("adb_sync_fake_{}_{tag}.bin", std::process::id()));
        let bytes: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &bytes).unwrap();
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(mtime)).unwrap();
        (Temp(path), bytes)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

const MTIME: u64 = 1_700_000_000;

#[tokio::test]
async fn push_sends_chunks_and_the_file_time_with_progress() {
    let (file, bytes) = Temp::new("push_ok", 150_000, MTIME);
    let server = fake(vec![sync_script(vec![
        (req(b"SEND", b"/sdcard/big.bin,0644"), vec![]),
        (data(&bytes[..65536]), vec![]),
        (data(&bytes[65536..131072]), vec![]),
        (data(&bytes[131072..]), vec![]),
        (frame(b"DONE", MTIME as u32, &[]), okay()),
        (quit(), vec![]),
    ])])
    .await;
    let seen = Mutex::new(Vec::new());
    let progress = |sent: u64, total: u64| seen.lock().unwrap().push((sent, total));
    let stop = AtomicBool::new(false);
    sync::push(&server, SERIAL, &file.0, "/sdcard/big.bin", &progress, &stop).await.unwrap();
    assert_eq!(*seen.lock().unwrap(), vec![(65536, 150_000), (131_072, 150_000), (150_000, 150_000)]);
}

#[tokio::test]
async fn push_cancelled_closes_the_socket() {
    let (file, bytes) = Temp::new("push_stop", 150_000, MTIME);
    let server = fake(vec![sync_script(vec![
        (req(b"SEND", b"/sdcard/big.bin,0644"), vec![]),
        (data(&bytes[..65536]), vec![]),
    ])])
    .await;
    let stop = AtomicBool::new(false);
    let seen = Mutex::new(Vec::new());
    let progress = |sent: u64, total: u64| {
        seen.lock().unwrap().push((sent, total));
        stop.store(true, Ordering::Relaxed);
    };
    let err = sync::push(&server, SERIAL, &file.0, "/sdcard/big.bin", &progress, &stop).await.unwrap_err();
    assert_eq!(err, "Cancelled");
    assert_eq!(*seen.lock().unwrap(), vec![(65536, 150_000)]);
}

#[tokio::test]
async fn push_refused_at_the_end_is_the_devices_words() {
    let (file, bytes) = Temp::new("push_fail_end", 1000, MTIME);
    let server = fake(vec![sync_script(vec![
        (req(b"SEND", b"/system/x,0644"), vec![]),
        (data(&bytes), vec![]),
        (frame(b"DONE", MTIME as u32, &[]), fail("couldn't create file: Read-only file system")),
    ])])
    .await;
    let err = sync::push(&server, SERIAL, &file.0, "/system/x", &|_, _| {}, &AtomicBool::new(false)).await.unwrap_err();
    assert_eq!(err, "couldn't create file: Read-only file system");
}

#[tokio::test]
async fn push_refused_while_sending_is_the_devices_words() {
    let (file, bytes) = Temp::new("push_fail_mid", 1000, MTIME);
    // The device answers FAIL right after the first chunk; the client may
    // see it before DONE and stop, or find it as the answer to DONE.
    let server = fake(vec![sync_script(vec![
        (req(b"SEND", b"/sdcard/x,0644"), vec![]),
        (data(&bytes), fail("No space left on device")),
        (frame(b"DONE", MTIME as u32, &[]), vec![]),
    ])])
    .await;
    let err = sync::push(&server, SERIAL, &file.0, "/sdcard/x", &|_, _| {}, &AtomicBool::new(false)).await.unwrap_err();
    assert_eq!(err, "No space left on device");
}

#[tokio::test]
async fn pull_counts_bytes_against_the_size_from_stat() {
    let content: Vec<u8> = (0..100_000usize).map(|i| (i % 249) as u8).collect();
    let reply = [data(&content[..65536]), data(&content[65536..]), frame(b"DONE", 0, &[])].concat();
    let server = fake(vec![sync_script(vec![
        (req(b"STAT", b"/sdcard/log.txt"), stat_reply(FILE, 100_000, 5)),
        (req(b"RECV", b"/sdcard/log.txt"), reply),
        (quit(), vec![]),
    ])])
    .await;
    let seen = Mutex::new(Vec::new());
    let progress = |got: u64, total: u64| seen.lock().unwrap().push((got, total));
    let mut out = Vec::new();
    sync::pull(&server, SERIAL, "/sdcard/log.txt", &mut out, &progress).await.unwrap();
    assert_eq!(out, content);
    assert_eq!(*seen.lock().unwrap(), vec![(65536, 100_000), (100_000, 100_000)]);
}

#[tokio::test]
async fn pull_fail_mid_transfer_is_the_devices_words() {
    let reply = [data(&[7u8; 10]), fail("remote read failed: I/O error")].concat();
    let server = fake(vec![sync_script(vec![
        (req(b"STAT", b"/sdcard/x"), stat_reply(0, 0, 0)),
        (req(b"RECV", b"/sdcard/x"), reply),
    ])])
    .await;
    let seen = Mutex::new(Vec::new());
    let progress = |got: u64, total: u64| seen.lock().unwrap().push((got, total));
    let mut out = Vec::new();
    let err = sync::pull(&server, SERIAL, "/sdcard/x", &mut out, &progress).await.unwrap_err();
    assert_eq!(err, "remote read failed: I/O error");
    // What came before is in `out`; the total is 0 when STAT does not know.
    assert_eq!(out, vec![7u8; 10]);
    assert_eq!(*seen.lock().unwrap(), vec![(10, 0)]);
}

#[tokio::test]
async fn pull_lost_connection_says_so() {
    // A chunk announced as 100 bytes of which 10 arrive, then the socket closes.
    let reply = frame(b"DATA", 100, &[1u8; 10]);
    let server = fake(vec![sync_script(vec![
        (req(b"STAT", b"/sdcard/x"), stat_reply(FILE, 100, 1)),
        (req(b"RECV", b"/sdcard/x"), reply),
    ])])
    .await;
    let mut out = Vec::new();
    let err = sync::pull(&server, SERIAL, "/sdcard/x", &mut out, &|_, _| {}).await.unwrap_err();
    assert!(err.starts_with("adb connection:"), "{err}");
    assert!(out.is_empty());
}

/// A recorded answer without its leading OKAY (the status of `sync:`).
fn after_okay(mut recorded: Vec<u8>) -> Vec<u8> {
    recorded.drain(..4);
    recorded
}

#[tokio::test]
async fn recorded_sdcard_listings_read_the_same_with_list_and_lis2() {
    let v1 = fake(vec![sync_script(vec![
        (rec!("sync_stat_sdcard_slash.req.bin"), after_okay(rec!("sync_stat_sdcard_slash.bin"))),
        (rec!("sync_list_sdcard.req.bin"), after_okay(rec!("sync_list_sdcard.bin"))),
        (quit(), vec![]),
    ])])
    .await;
    let v2 = fake(vec![sync_script(vec![
        (rec!("sync_stat_sdcard_slash.req.bin"), after_okay(rec!("sync_stat_sdcard_slash.bin"))),
        (rec!("sync_lis2_sdcard.req.bin"), after_okay(rec!("sync_lis2_sdcard.bin"))),
        (quit(), vec![]),
    ])])
    .await;
    let a = sync::list(&v1, SERIAL, &features(&["shell_v2"]), "/sdcard/").await.unwrap();
    let b = sync::list(&v2, SERIAL, &features(&["shell_v2", "ls_v2"]), "/sdcard/").await.unwrap();
    assert_eq!(a.len(), 15);
    assert_eq!(a.iter().map(|e| &e.name).collect::<Vec<_>>(), b.iter().map(|e| &e.name).collect::<Vec<_>>());
    assert_eq!((a[0].mode, a[0].size, a[0].mtime), (b[0].mode, b[0].size, b[0].mtime));
    assert_eq!(a[0].name, "Android");
    assert!(a.iter().all(|e| e.is_dir()));
}
