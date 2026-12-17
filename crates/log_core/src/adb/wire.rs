//! The adb server's local protocol: a 4-hex-digit length and a service name,
//! answered by `OKAY` or by `FAIL` with a length-prefixed message (AOSP
//! `packages/modules/adb/SERVICES.TXT`). See `testdata/index.txt` for the
//! recorded exchanges.

use std::fmt;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// How long reaching the server may take before it counts as not running.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Where the adb server listens. A value handed to every call, so a server
/// on another machine (through a tunnel) is only another address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbServer {
    /// `host:port`.
    pub addr: String,
}

impl Default for AdbServer {
    fn default() -> Self {
        AdbServer { addr: "127.0.0.1:5037".to_string() }
    }
}

impl AdbServer {
    pub fn new(addr: impl Into<String>) -> Self {
        AdbServer { addr: addr.into() }
    }

    /// As the `adb` program finds it: `ADB_SERVER_SOCKET=tcp:host:port`, then
    /// `ANDROID_ADB_SERVER_PORT`, else `127.0.0.1:5037`.
    pub fn from_env() -> Self {
        let socket = std::env::var("ADB_SERVER_SOCKET").ok();
        let port = std::env::var("ANDROID_ADB_SERVER_PORT").ok();
        Self::from_vars(socket.as_deref(), port.as_deref())
    }

    pub(crate) fn from_vars(socket: Option<&str>, port: Option<&str>) -> Self {
        if let Some(rest) = socket.and_then(|s| s.trim().strip_prefix("tcp:")) {
            let rest = rest.trim();
            if rest.contains(':') {
                return AdbServer::new(rest);
            }
            if !rest.is_empty() {
                return AdbServer::new(format!("127.0.0.1:{rest}"));
            }
        }
        if let Some(p) = port.map(str::trim).filter(|p| p.parse::<u16>().is_ok()) {
            return AdbServer::new(format!("127.0.0.1:{p}"));
        }
        AdbServer::default()
    }

    /// A new connection to the server.
    pub async fn connect(&self) -> Result<AdbConn, AdbError> {
        match tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&self.addr)).await {
            Ok(Ok(stream)) => {
                let _ = stream.set_nodelay(true);
                Ok(AdbConn { stream })
            }
            Ok(Err(e)) => Err(AdbError::NoServer(format!("{}: {e}", self.addr))),
            Err(_) => Err(AdbError::NoServer(format!("{}: no answer", self.addr))),
        }
    }

    /// A host service that answers one length-prefixed text (`host:version`,
    /// `host:devices-l`, `host-serial:<serial>:features`, `host:connect:…`).
    pub async fn query(&self, service: &str) -> Result<String, AdbError> {
        let mut c = self.connect().await?;
        c.send(service).await?;
        let block = c.read_block().await?;
        Ok(String::from_utf8_lossy(&block).into_owned())
    }

    /// The server's protocol version (`host:version`), 41 for adb 1.0.41.
    pub async fn version(&self) -> Result<u32, AdbError> {
        let text = self.query("host:version").await?;
        u32::from_str_radix(text.trim(), 16).map_err(|_| AdbError::Protocol(format!("version {text:?}")))
    }

    /// A connection switched to the device `serial`, ready for a device
    /// service (`shell,v2,raw:…`).
    pub async fn transport(&self, serial: &str) -> Result<AdbConn, AdbError> {
        let mut c = self.connect().await?;
        c.send(&format!("host:transport:{serial}")).await?;
        Ok(c)
    }
}

/// What went wrong talking to the adb server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdbError {
    /// Nothing answered at the server's address.
    NoServer(String),
    /// The server answered `FAIL` with this message (`device 'x' not found`).
    Fail(String),
    /// The connection broke.
    Io(String),
    /// The server answered something this client does not understand.
    Protocol(String),
}

impl fmt::Display for AdbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdbError::NoServer(m) => write!(f, "No adb server at {m}"),
            AdbError::Fail(m) => f.write_str(m),
            AdbError::Io(m) => write!(f, "adb connection: {m}"),
            AdbError::Protocol(m) => write!(f, "adb answered something unexpected: {m}"),
        }
    }
}

impl std::error::Error for AdbError {}

fn io(e: std::io::Error) -> AdbError {
    AdbError::Io(e.to_string())
}

/// The service request bytes: 4 hex digits of length, then the name.
pub(crate) fn request(service: &str) -> Vec<u8> {
    let mut out = format!("{:04x}", service.len()).into_bytes();
    out.extend_from_slice(service.as_bytes());
    out
}

/// One connection to the adb server.
pub struct AdbConn {
    stream: TcpStream,
}

impl AdbConn {
    /// Sends a service and reads its status: `Ok` on `OKAY`, `Fail` with the
    /// server's message on `FAIL`.
    pub async fn send(&mut self, service: &str) -> Result<(), AdbError> {
        self.stream.write_all(&request(service)).await.map_err(io)?;
        let mut status = [0u8; 4];
        self.stream.read_exact(&mut status).await.map_err(io)?;
        match &status {
            b"OKAY" => Ok(()),
            b"FAIL" => {
                let msg = self.read_block().await.unwrap_or_default();
                Err(AdbError::Fail(String::from_utf8_lossy(&msg).into_owned()))
            }
            other => Err(AdbError::Protocol(format!("status {:?}", String::from_utf8_lossy(other)))),
        }
    }

    /// A 4-hex-digit length and that many bytes; `Io` when the connection
    /// ends first.
    pub async fn read_block(&mut self) -> Result<Vec<u8>, AdbError> {
        let mut len = [0u8; 4];
        self.stream.read_exact(&mut len).await.map_err(io)?;
        let n = std::str::from_utf8(&len)
            .ok()
            .and_then(|s| usize::from_str_radix(s, 16).ok())
            .ok_or_else(|| AdbError::Protocol(format!("length {:?}", String::from_utf8_lossy(&len))))?;
        let mut buf = vec![0u8; n];
        self.stream.read_exact(&mut buf).await.map_err(io)?;
        Ok(buf)
    }

    pub fn into_stream(self) -> TcpStream {
        self.stream
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_address_from_the_environment() {
        assert_eq!(AdbServer::from_vars(None, None).addr, "127.0.0.1:5037");
        assert_eq!(AdbServer::from_vars(None, Some("5038")).addr, "127.0.0.1:5038");
        assert_eq!(AdbServer::from_vars(None, Some("nope")).addr, "127.0.0.1:5037");
        assert_eq!(AdbServer::from_vars(Some("tcp:10.0.0.5:5037"), Some("5038")).addr, "10.0.0.5:5037");
        assert_eq!(AdbServer::from_vars(Some("tcp:5039"), None).addr, "127.0.0.1:5039");
        // A Unix socket is not supported: the next rule applies.
        assert_eq!(AdbServer::from_vars(Some("localfilesystem:/tmp/adb"), Some("5040")).addr, "127.0.0.1:5040");
    }

    #[test]
    fn request_is_length_then_name() {
        assert_eq!(request("host:version"), b"000chost:version".to_vec());
    }
}
