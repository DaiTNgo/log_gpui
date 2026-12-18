//! Running a command on a device: shell protocol v2 (`shell,v2,raw:`), whose
//! packets keep stdout, stderr and the exit status apart, or the old
//! `shell:` where the device lacks `shell_v2` (everything is stdout and there
//! is no exit status).

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;

use super::wire::{AdbError, AdbServer};
use crate::remote::ExecEvent;

/// Shell protocol v2 packet ids.
const STDIN: u8 = 0;
const STDOUT: u8 = 1;
const STDERR: u8 = 2;
const EXIT: u8 = 3;
const CLOSE_STDIN: u8 = 4;
const WINDOW_SIZE: u8 = 5;

/// One shell v2 packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Packet {
    pub(crate) id: u8,
    pub(crate) data: Vec<u8>,
}

pub(crate) fn encode(id: u8, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + data.len());
    out.push(id);
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
    out
}

/// Gathers bytes and gives whole packets.
#[derive(Default)]
pub(crate) struct PacketReader {
    buf: Vec<u8>,
}

impl PacketReader {
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub(crate) fn next(&mut self) -> Option<Packet> {
        if self.buf.len() < 5 {
            return None;
        }
        let len = u32::from_le_bytes([self.buf[1], self.buf[2], self.buf[3], self.buf[4]]) as usize;
        if self.buf.len() < 5 + len {
            return None;
        }
        let id = self.buf[0];
        let data = self.buf[5..5 + len].to_vec();
        self.buf.drain(..5 + len);
        Some(Packet { id, data })
    }
}

/// A command running on a device. Dropping it closes its socket, which ends
/// the command on the device (adbd hangs it up).
pub struct AdbExec {
    stream: TcpStream,
    v2: bool,
    reader: PacketReader,
    ended: bool,
}

impl AdbExec {
    /// Runs `command` on the device `serial`: through `shell,v2,raw:` when
    /// `v2`, else `shell:`.
    pub async fn start(server: &AdbServer, serial: &str, command: &str, v2: bool) -> Result<AdbExec, AdbError> {
        let service = if v2 { format!("shell,v2,raw:{command}") } else { format!("shell:{command}") };
        Self::open(server, serial, &service, v2).await
    }

    /// An interactive shell in a terminal on the device (v2 only), 80 x 24.
    pub async fn start_pty(server: &AdbServer, serial: &str) -> Result<AdbExec, AdbError> {
        Self::start_login(server, serial, true, 80, 24).await
    }

    /// An interactive shell: with `v2`, `shell,v2,pty,TERM=xterm-256color:`
    /// and, right after its OKAY, a window size packet of `cols` x `rows`;
    /// without v2 the plain `shell:` of a fixed size (the size is ignored and
    /// `resize` does nothing).
    pub async fn start_login(server: &AdbServer, serial: &str, v2: bool, cols: u32, rows: u32) -> Result<AdbExec, AdbError> {
        let service = if v2 { "shell,v2,pty,TERM=xterm-256color:" } else { "shell:" };
        let mut exec = Self::open(server, serial, service, v2).await?;
        exec.resize(cols, rows).await?;
        Ok(exec)
    }

    async fn open(server: &AdbServer, serial: &str, service: &str, v2: bool) -> Result<AdbExec, AdbError> {
        let mut conn = server.transport(serial).await?;
        conn.send(service).await?;
        Ok(AdbExec { stream: conn.into_stream(), v2, reader: PacketReader::default(), ended: false })
    }

    /// Splits into a reading half and a writing half, so a task can read the
    /// output while another writes input and window sizes. The command ends
    /// when both are dropped.
    pub fn split(self) -> (ExecReader, ExecWriter) {
        let (read, write) = self.stream.into_split();
        (ExecReader { read, v2: self.v2, reader: self.reader, ended: self.ended }, ExecWriter { write, v2: self.v2 })
    }

    /// The next piece of output, then `Exited`, then `None`. A v1 command,
    /// or a v2 one whose socket closed without an exit packet, ends with
    /// `Exited(None)`.
    pub async fn next(&mut self) -> Option<ExecEvent> {
        next_event(&mut self.stream, self.v2, &mut self.reader, &mut self.ended).await
    }

    pub async fn write_stdin(&mut self, bytes: &[u8]) -> Result<(), AdbError> {
        write_stdin(&mut self.stream, self.v2, bytes).await
    }

    /// End of input (v2); a v1 shell has no way to say it.
    pub async fn close_stdin(&mut self) -> Result<(), AdbError> {
        close_stdin(&mut self.stream, self.v2).await
    }

    /// The terminal's size changed (v2 PTY): `rows x cols, 0 x 0` as adb sends it.
    pub async fn resize(&mut self, cols: u32, rows: u32) -> Result<(), AdbError> {
        resize(&mut self.stream, self.v2, cols, rows).await
    }
}

/// The reading half of an [`AdbExec`] (see [`AdbExec::split`]).
pub struct ExecReader {
    read: OwnedReadHalf,
    v2: bool,
    reader: PacketReader,
    ended: bool,
}

impl ExecReader {
    /// As [`AdbExec::next`]: the output (a PTY's arrives as stdout packets),
    /// then `Exited`, then `None`.
    pub async fn next(&mut self) -> Option<ExecEvent> {
        next_event(&mut self.read, self.v2, &mut self.reader, &mut self.ended).await
    }
}

/// The writing half of an [`AdbExec`] (see [`AdbExec::split`]).
pub struct ExecWriter {
    write: OwnedWriteHalf,
    v2: bool,
}

impl ExecWriter {
    pub async fn write_stdin(&mut self, bytes: &[u8]) -> Result<(), AdbError> {
        write_stdin(&mut self.write, self.v2, bytes).await
    }

    /// End of input (v2); a v1 shell has no way to say it.
    pub async fn close_stdin(&mut self) -> Result<(), AdbError> {
        close_stdin(&mut self.write, self.v2).await
    }

    /// The terminal's size changed (v2 PTY); nothing is sent without v2.
    pub async fn resize(&mut self, cols: u32, rows: u32) -> Result<(), AdbError> {
        resize(&mut self.write, self.v2, cols, rows).await
    }
}

async fn next_event<R: AsyncRead + Unpin>(read: &mut R, v2: bool, reader: &mut PacketReader, ended: &mut bool) -> Option<ExecEvent> {
    if *ended {
        return None;
    }
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        if v2 {
            while let Some(p) = reader.next() {
                match p.id {
                    STDOUT => return Some(ExecEvent::Stdout(p.data)),
                    STDERR => return Some(ExecEvent::Stderr(p.data)),
                    EXIT => {
                        *ended = true;
                        return Some(ExecEvent::Exited(p.data.first().map(|&c| c as u32)));
                    }
                    _ => {}
                }
            }
        }
        match read.read(&mut buf).await {
            Ok(0) | Err(_) => {
                *ended = true;
                return Some(ExecEvent::Exited(None));
            }
            Ok(n) if v2 => reader.push(&buf[..n]),
            Ok(n) => return Some(ExecEvent::Stdout(buf[..n].to_vec())),
        }
    }
}

async fn write_stdin<W: AsyncWrite + Unpin>(write: &mut W, v2: bool, bytes: &[u8]) -> Result<(), AdbError> {
    let out = if v2 { encode(STDIN, bytes) } else { bytes.to_vec() };
    write.write_all(&out).await.map_err(|e| AdbError::Io(e.to_string()))
}

async fn close_stdin<W: AsyncWrite + Unpin>(write: &mut W, v2: bool) -> Result<(), AdbError> {
    if !v2 {
        return Ok(());
    }
    write.write_all(&encode(CLOSE_STDIN, &[])).await.map_err(|e| AdbError::Io(e.to_string()))
}

/// A window size packet: `rows x cols, 0 x 0` (pixels unknown), as adb sends it.
fn window_packet(cols: u32, rows: u32) -> Vec<u8> {
    let text = format!("{}x{},0x0\0", rows.max(1), cols.max(1));
    encode(WINDOW_SIZE, text.as_bytes())
}

async fn resize<W: AsyncWrite + Unpin>(write: &mut W, v2: bool, cols: u32, rows: u32) -> Result<(), AdbError> {
    if !v2 {
        return Ok(());
    }
    write.write_all(&window_packet(cols, rows)).await.map_err(|e| AdbError::Io(e.to_string()))
}

/// What a short command printed and its exit status.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: Option<u32>,
}

impl Output {
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
}

/// Runs a short command to its end.
pub async fn run(server: &AdbServer, serial: &str, command: &str, v2: bool) -> Result<Output, AdbError> {
    let mut exec = AdbExec::start(server, serial, command, v2).await?;
    let mut out = Output::default();
    while let Some(e) = exec.next().await {
        match e {
            ExecEvent::Stdout(b) => out.stdout.extend(b),
            ExecEvent::Stderr(b) => out.stderr.extend(b),
            ExecEvent::Exited(s) => out.status = s,
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_from_the_recorded_echo() {
        // shell,v2,raw:echo out; echo err 1>&2; exit 3 (after its OKAY)
        let rec = include_bytes!("testdata/shell_v2_echo.bin");
        let mut r = PacketReader::default();
        // Fed one byte at a time, as a slow socket could.
        let mut got = Vec::new();
        for b in &rec[4..] {
            r.push(&[*b]);
            while let Some(p) = r.next() {
                got.push(p);
            }
        }
        assert_eq!(
            got,
            vec![
                Packet { id: STDOUT, data: b"out\n".to_vec() },
                Packet { id: STDERR, data: b"err\n".to_vec() },
                Packet { id: EXIT, data: vec![3] },
            ]
        );
    }

    #[test]
    fn window_size_is_rows_x_cols() {
        let mut want = vec![WINDOW_SIZE, 10, 0, 0, 0];
        want.extend_from_slice(b"24x80,0x0\0");
        assert_eq!(window_packet(80, 24), want);
    }

    #[test]
    fn encode_stdin_and_close() {
        assert_eq!(encode(STDIN, b"hi"), vec![0, 2, 0, 0, 0, b'h', b'i']);
        assert_eq!(encode(CLOSE_STDIN, &[]), vec![4, 0, 0, 0, 0]);
    }
}
