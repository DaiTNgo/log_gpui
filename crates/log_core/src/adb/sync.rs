//! The adb sync protocol (AOSP `packages/modules/adb/SYNC.TXT`): list a
//! folder (LIST, or LIS2 where the device has `ls_v2`), STAT, SEND (push)
//! and RECV (pull). A connection is `host:transport:<serial>` then the
//! service `sync:`; a request is a 4-byte id and a little-endian u32 (a
//! length, or the mtime of DONE), and the device answers in the same frames.

use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::wire::{AdbError, AdbServer};

const S_IFMT: u32 = 0o170000;
const S_IFDIR: u32 = 0o040000;
const S_IFLNK: u32 = 0o120000;

/// The size of a DATA chunk sent by a push.
const CHUNK: usize = 64 * 1024;
/// A length above this in an answer is a broken stream, not a name or chunk.
const MAX_BLOCK: usize = 1 << 20;
/// How long to wait for the device's FAIL after the connection broke.
const REPLY_WAIT: Duration = Duration::from_secs(1);
/// What follows the id of a DNT2 entry, before its name: error, dev, ino,
/// mode, nlink, uid, gid, size, atime, mtime, ctime, namelen (`sync_dent_v2`).
const DNT2_BODY: usize = 72;

/// One entry of a folder on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncEntry {
    pub name: String,
    /// `st_mode`: the file type bits and the permissions. A symlink to a
    /// folder has the folder's mode.
    pub mode: u32,
    pub size: u64,
    /// Seconds since the epoch.
    pub mtime: u32,
    /// Is a symlink.
    pub link: bool,
}

impl SyncEntry {
    /// A folder, or a symlink to one.
    pub fn is_dir(&self) -> bool {
        self.mode & S_IFMT == S_IFDIR
    }
}

/// What STAT says of a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncStat {
    pub mode: u32,
    pub size: u64,
    pub mtime: u32,
}

impl SyncStat {
    pub fn is_dir(&self) -> bool {
        self.mode & S_IFMT == S_IFDIR
    }
}

/// Why a folder could not be listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListError {
    /// The folder is there but adb may not read it.
    NotReadable,
    NotFound,
    NotADirectory,
    Adb(AdbError),
}

impl fmt::Display for ListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ListError::NotReadable => f.write_str("adb may not read this folder"),
            ListError::NotFound => f.write_str("No such folder"),
            ListError::NotADirectory => f.write_str("Not a folder"),
            ListError::Adb(e) => fmt::Display::fmt(e, f),
        }
    }
}

impl std::error::Error for ListError {}

impl From<AdbError> for ListError {
    fn from(e: AdbError) -> Self {
        ListError::Adb(e)
    }
}

fn io(e: std::io::Error) -> AdbError {
    AdbError::Io(e.to_string())
}

fn frame(id: &[u8; 4], arg: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(id);
    out.extend_from_slice(&arg.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// A request whose second word is the payload's length.
fn request(id: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    frame(id, payload.len() as u32, payload)
}

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn le64(b: &[u8]) -> u64 {
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

fn tag(b: &[u8]) -> [u8; 4] {
    [b[0], b[1], b[2], b[3]]
}

fn protocol(what: &[u8]) -> AdbError {
    AdbError::Protocol(format!("sync answer {:?}", String::from_utf8_lossy(what)))
}

/// `dir` ending in `/`. STAT is an `lstat`, so `/sdcard` (a symlink) says it
/// is a link while `/sdcard/` says it is the folder it points to.
fn with_slash(dir: &str) -> String {
    if dir.ends_with('/') { dir.to_string() } else { format!("{dir}/") }
}

/// Whether a folder that STAT says is a directory and LIST answered nothing
/// for is readable (so empty) or not. adbd answers both with DONE alone (no
/// `.` or `..`, recorded on an Android 16 emulator), so the listing cannot
/// tell them apart; the device's own `test -r` can, run as the same user
/// that lists. If the emulator spike finds a better sign, this is the one
/// function to change.
async fn empty_folder_is_readable(server: &AdbServer, serial: &str, features: &[String], dir: &str) -> Result<bool, AdbError> {
    let v2 = features.iter().any(|f| f == "shell_v2");
    let q = quote(dir);
    let out = super::shell::run(server, serial, &format!("test -r {q} && test -x {q} && echo adb-readable"), v2).await?;
    Ok(out.stdout_text().contains("adb-readable"))
}

/// `s` as one word for the device's shell.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// One entry as the device sent it.
struct Dent {
    error: u32,
    mode: u32,
    size: u64,
    mtime: u32,
    name: String,
}

/// A connection in the `sync:` service.
struct SyncConn {
    stream: TcpStream,
}

impl SyncConn {
    async fn open(server: &AdbServer, serial: &str) -> Result<SyncConn, AdbError> {
        let mut conn = server.transport(serial).await?;
        conn.send("sync:").await?;
        Ok(SyncConn { stream: conn.into_stream() })
    }

    async fn write(&mut self, bytes: &[u8]) -> Result<(), AdbError> {
        self.stream.write_all(bytes).await.map_err(io)
    }

    async fn read_exact(&mut self, n: usize) -> Result<Vec<u8>, AdbError> {
        let mut buf = vec![0u8; n];
        self.stream.read_exact(&mut buf).await.map_err(io)?;
        Ok(buf)
    }

    /// The message of a FAIL whose length word is `n`.
    async fn fail_message(&mut self, n: usize) -> Result<AdbError, AdbError> {
        if n > MAX_BLOCK {
            return Err(AdbError::Protocol(format!("sync FAIL of {n} bytes")));
        }
        let msg = self.read_exact(n).await?;
        Ok(AdbError::Fail(String::from_utf8_lossy(&msg).into_owned()))
    }

    /// Says goodbye; nothing to do when that fails.
    async fn quit(mut self) {
        let _ = self.stream.write_all(&request(b"QUIT", b"")).await;
    }

    /// STAT: `None` when the path is not there (everything zero).
    async fn stat(&mut self, path: &str) -> Result<Option<SyncStat>, AdbError> {
        self.write(&request(b"STAT", path.as_bytes())).await?;
        let b = self.read_exact(16).await?;
        if &b[..4] != b"STAT" {
            return Err(protocol(&b[..4]));
        }
        let (mode, size, mtime) = (le32(&b[4..]), le32(&b[8..]), le32(&b[12..]));
        if mode == 0 && size == 0 && mtime == 0 {
            return Ok(None);
        }
        Ok(Some(SyncStat { mode, size: size as u64, mtime }))
    }

    /// LIST or LIS2 of `dir`: every entry up to DONE, `.` and `..` included.
    /// What follows DONE (a zero entry the length of the others) is left
    /// unread, so this connection is only fit to be closed.
    async fn list_raw(&mut self, dir: &str, v2: bool) -> Result<Vec<Dent>, AdbError> {
        let id = if v2 { b"LIS2" } else { b"LIST" };
        self.write(&request(id, dir.as_bytes())).await?;
        let mut out = Vec::new();
        loop {
            let head = self.read_exact(4).await?;
            match &tag(&head) {
                b"DONE" => return Ok(out),
                b"DENT" if !v2 => {
                    let b = self.read_exact(16).await?;
                    let name = self.read_name(le32(&b[12..]) as usize).await?;
                    out.push(Dent { error: 0, mode: le32(&b[0..]), size: le32(&b[4..]) as u64, mtime: le32(&b[8..]), name });
                }
                b"DNT2" if v2 => {
                    let b = self.read_exact(DNT2_BODY).await?;
                    let name = self.read_name(le32(&b[68..]) as usize).await?;
                    // The device's own times are signed 64-bit; ours are u32.
                    let mtime = i64::from_le_bytes([b[52], b[53], b[54], b[55], b[56], b[57], b[58], b[59]]);
                    out.push(Dent {
                        error: le32(&b[0..]),
                        mode: le32(&b[20..]),
                        size: le64(&b[36..]),
                        mtime: mtime.clamp(0, u32::MAX as i64) as u32,
                        name,
                    });
                }
                b"FAIL" => {
                    let n = le32(&self.read_exact(4).await?) as usize;
                    return Err(self.fail_message(n).await?);
                }
                other => return Err(protocol(other)),
            }
        }
    }

    async fn read_name(&mut self, n: usize) -> Result<String, AdbError> {
        if n > MAX_BLOCK {
            return Err(AdbError::Protocol(format!("sync name of {n} bytes")));
        }
        Ok(String::from_utf8_lossy(&self.read_exact(n).await?).into_owned())
    }
}

/// STAT the folder, then list it: `NotFound` or `NotADirectory` from the
/// STAT, else what LIST answered (maybe nothing).
async fn list_folder(conn: &mut SyncConn, dir: &str, v2: bool) -> Result<Vec<Dent>, ListError> {
    match conn.stat(&with_slash(dir)).await? {
        None => return Err(ListError::NotFound),
        Some(s) if !s.is_dir() => return Err(ListError::NotADirectory),
        Some(_) => {}
    }
    Ok(conn.list_raw(dir, v2).await?)
}

/// The entries of the folder `dir` on the device `serial`, without `.` and
/// `..`. `features` is what `transport::features` gave: LIS2 when it has
/// `ls_v2` (sizes over 4 GB), else LIST. A symlink to a folder comes back
/// with the folder's mode and `link: true`. A folder adb may not read is
/// `NotReadable`, not an empty list.
pub async fn list(server: &AdbServer, serial: &str, features: &[String], dir: &str) -> Result<Vec<SyncEntry>, ListError> {
    let v2 = features.iter().any(|f| f == "ls_v2");
    let mut conn = SyncConn::open(server, serial).await?;
    let raw = list_folder(&mut conn, dir, v2).await;
    conn.quit().await;
    let raw = raw?;
    if raw.is_empty() && !empty_folder_is_readable(server, serial, features, dir).await? {
        return Err(ListError::NotReadable);
    }
    let mut entries: Vec<SyncEntry> = raw
        .into_iter()
        .filter(|d| d.error == 0 && d.name != "." && d.name != "..")
        .map(|d| SyncEntry { link: d.mode & S_IFMT == S_IFLNK, name: d.name, mode: d.mode, size: d.size, mtime: d.mtime })
        .collect();
    if entries.iter().any(|e| e.link) {
        // The listing's DONE is followed by bytes not read, so the targets
        // are asked on a new connection.
        let mut conn = SyncConn::open(server, serial).await?;
        let base = dir.trim_end_matches('/');
        let mut result = Ok(());
        for e in entries.iter_mut().filter(|e| e.link) {
            match conn.stat(&format!("{base}/{}/", e.name)).await {
                Ok(Some(s)) if s.is_dir() => e.mode = s.mode,
                Ok(_) => {}
                Err(err) => {
                    result = Err(err);
                    break;
                }
            }
        }
        conn.quit().await;
        result?;
    }
    Ok(entries)
}

/// What STAT says of `path`: `None` when it is not there.
pub async fn stat(server: &AdbServer, serial: &str, path: &str) -> Result<Option<SyncStat>, AdbError> {
    let mut conn = SyncConn::open(server, serial).await?;
    let result = conn.stat(path).await;
    conn.quit().await;
    result
}

/// The device's answer to a finished SEND.
enum Reply {
    Okay,
    Fail(String),
}

/// Reads until `buf` holds `n` bytes.
async fn fill(stream: &mut TcpStream, buf: &mut Vec<u8>, n: usize) -> Result<(), AdbError> {
    let mut tmp = [0u8; 1024];
    while buf.len() < n {
        let k = stream.read(&mut tmp).await.map_err(io)?;
        if k == 0 {
            return Err(AdbError::Io("connection closed".to_string()));
        }
        buf.extend_from_slice(&tmp[..k]);
    }
    Ok(())
}

/// OKAY or FAIL with its message; `buf` is what was already read of it.
async fn read_reply(stream: &mut TcpStream, mut buf: Vec<u8>) -> Result<Reply, AdbError> {
    fill(stream, &mut buf, 8).await?;
    let n = le32(&buf[4..8]) as usize;
    match &tag(&buf) {
        b"OKAY" => Ok(Reply::Okay),
        b"FAIL" => {
            if n > MAX_BLOCK {
                return Err(AdbError::Protocol(format!("sync FAIL of {n} bytes")));
            }
            fill(stream, &mut buf, 8 + n).await?;
            Ok(Reply::Fail(String::from_utf8_lossy(&buf[8..8 + n]).into_owned()))
        }
        other => Err(protocol(other)),
    }
}

/// Words for a connection that broke while sending: the device's own FAIL
/// when it got one out before closing, else the break.
async fn device_words(conn: &mut SyncConn, broke: AdbError) -> String {
    match tokio::time::timeout(REPLY_WAIT, read_reply(&mut conn.stream, Vec::new())).await {
        Ok(Ok(Reply::Fail(m))) => m,
        _ => broke.to_string(),
    }
}

async fn put(conn: &mut SyncConn, bytes: &[u8]) -> Result<(), String> {
    match conn.stream.write_all(bytes).await {
        Ok(()) => Ok(()),
        Err(e) => Err(device_words(conn, io(e)).await),
    }
}

/// Reads up to `buf.len()` bytes, fewer only at the end of the file.
async fn read_full(file: &mut tokio::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        let k = file.read(&mut buf[n..]).await?;
        if k == 0 {
            break;
        }
        n += k;
    }
    Ok(n)
}

/// `adb push`: SEND `<remote>,0644`, DATA chunks of 64 KiB, DONE with the
/// local file's mtime. `progress(bytes_sent, total)` after each chunk. With
/// `stop` turned on the socket is closed and the answer is `Err("Cancelled")`;
/// a FAIL from the device is `Err` with its message.
pub async fn push(
    server: &AdbServer,
    serial: &str,
    local: &Path,
    remote: &str,
    progress: &(dyn Fn(u64, u64) + Sync),
    stop: &AtomicBool,
) -> Result<(), String> {
    let mut file = tokio::fs::File::open(local).await.map_err(|e| format!("{}: {e}", local.display()))?;
    let meta = file.metadata().await.map_err(|e| format!("{}: {e}", local.display()))?;
    let total = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs().min(u32::MAX as u64) as u32);
    let mut conn = SyncConn::open(server, serial).await.map_err(|e| e.to_string())?;
    put(&mut conn, &request(b"SEND", format!("{remote},0644").as_bytes())).await?;
    let mut buf = vec![0u8; 8 + CHUNK];
    let mut sent = 0u64;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("Cancelled".to_string());
        }
        early_fail(&mut conn).await?;
        let n = read_full(&mut file, &mut buf[8..]).await.map_err(|e| format!("{}: {e}", local.display()))?;
        if n == 0 {
            break;
        }
        buf[..4].copy_from_slice(b"DATA");
        buf[4..8].copy_from_slice(&(n as u32).to_le_bytes());
        put(&mut conn, &buf[..8 + n]).await?;
        sent += n as u64;
        progress(sent, total);
    }
    put(&mut conn, &frame(b"DONE", mtime, &[])).await?;
    match read_reply(&mut conn.stream, Vec::new()).await {
        Ok(Reply::Okay) => {
            conn.quit().await;
            Ok(())
        }
        Ok(Reply::Fail(m)) => Err(m),
        Err(e) => Err(e.to_string()),
    }
}

/// The device may answer a SEND before DONE only to refuse it (no space, no
/// permission): when something is already waiting, that is the end.
async fn early_fail(conn: &mut SyncConn) -> Result<(), String> {
    let mut peek = [0u8; 512];
    match conn.stream.try_read(&mut peek) {
        Ok(0) => Err(AdbError::Io("closed by the device".to_string()).to_string()),
        Ok(n) => match read_reply(&mut conn.stream, peek[..n].to_vec()).await {
            Ok(Reply::Fail(m)) => Err(m),
            Ok(Reply::Okay) => Err("adb answered before the end of the file".to_string()),
            Err(e) => Err(e.to_string()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(()),
        Err(e) => Err(io(e).to_string()),
    }
}

/// `adb pull`: RECV into `out`. `progress(bytes_received, total)` with the
/// total from a STAT first (0 when the device does not say). A FAIL from the
/// device is `Err` with its message, a lost connection `Err("adb connection:
/// …")`.
pub async fn pull(
    server: &AdbServer,
    serial: &str,
    remote: &str,
    out: &mut dyn std::io::Write,
    progress: &(dyn Fn(u64, u64) + Sync),
) -> Result<(), String> {
    let mut conn = SyncConn::open(server, serial).await.map_err(|e| e.to_string())?;
    let total = conn.stat(remote).await.map_err(|e| e.to_string())?.map_or(0, |s| s.size);
    conn.write(&request(b"RECV", remote.as_bytes())).await.map_err(|e| e.to_string())?;
    let mut received = 0u64;
    loop {
        let head = conn.read_exact(8).await.map_err(|e| e.to_string())?;
        let n = le32(&head[4..]) as usize;
        match &tag(&head) {
            b"DATA" => {
                if n > MAX_BLOCK {
                    return Err(AdbError::Protocol(format!("sync DATA of {n} bytes")).to_string());
                }
                let data = conn.read_exact(n).await.map_err(|e| e.to_string())?;
                std::io::Write::write_all(out, &data).map_err(|e| e.to_string())?;
                received += n as u64;
                progress(received, total);
            }
            b"DONE" => break,
            b"FAIL" => return Err(conn.fail_message(n).await.map_err(|e| e.to_string())?.to_string()),
            other => return Err(protocol(other).to_string()),
        }
    }
    std::io::Write::flush(out).map_err(|e| e.to_string())?;
    conn.quit().await;
    Ok(())
}
