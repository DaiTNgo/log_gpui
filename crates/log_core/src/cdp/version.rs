//! `GET /json/version`: the one HTTP request the app makes to a browser. It is
//! written by hand on a `TcpStream` (one HTTP/1.1 request, the body read by
//! its `Content-Length`): an HTTP client crate is too heavy for one request on
//! the loopback.

use super::CdpError;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Connecting, asking and reading the answer must take less than this.
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);
/// A response head longer than this is not a DevTools endpoint.
const MAX_HEAD: usize = 16 * 1024;
/// Nor is a body longer than this.
const MAX_BODY: usize = 1024 * 1024;

/// Where a browser listens for DevTools: the `host:port` of its remote
/// debugging port.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
}

impl Endpoint {
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Endpoint {
            host: host.into(),
            port,
        }
    }

    /// `host:port` as it is written in a URL or a `Host` header (an IPv6
    /// address in brackets).
    pub fn authority(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

impl std::fmt::Display for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.authority())
    }
}

/// The answer of `/json/version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserVersion {
    /// `Chrome/120.0.6099.109`, `Edg/120.0.2210.61`, ...
    pub browser: String,
    pub protocol_version: String,
    pub user_agent: String,
    /// The browser endpoint, as the browser wrote it.
    pub web_socket_debugger_url: String,
}

/// Whether the `Browser` field of `/json/version` (and the `User-Agent`) is
/// that of a Chromium browser: Chrome, Edge, Brave (Brave says `Chrome/`).
pub fn is_chromium(browser: &str, _user_agent: &str) -> bool {
    ["Chrome/", "HeadlessChrome/", "Edg/", "Brave/"]
        .iter()
        .any(|p| browser.starts_with(p))
}

/// `GET /json/version` of the browser at `endpoint`, without checking what
/// browser it is (see `probe`).
pub async fn fetch_version(endpoint: &Endpoint) -> Result<BrowserVersion, CdpError> {
    match tokio::time::timeout(HTTP_TIMEOUT, get_version(endpoint)).await {
        Ok(result) => result,
        Err(_) => Err(CdpError::Timeout),
    }
}

/// `fetch_version`, and an error unless the browser is Chromium.
pub async fn probe(endpoint: &Endpoint) -> Result<BrowserVersion, CdpError> {
    let version = fetch_version(endpoint).await?;
    if !is_chromium(&version.browser, &version.user_agent) {
        return Err(CdpError::NotChromium);
    }
    Ok(version)
}

async fn get_version(endpoint: &Endpoint) -> Result<BrowserVersion, CdpError> {
    let mut stream = TcpStream::connect((endpoint.host.as_str(), endpoint.port))
        .await
        .map_err(|e| CdpError::Network(format!("Cannot connect to {endpoint}: {e}")))?;
    let request = format!(
        "GET /json/version HTTP/1.1\r\nHost: {}\r\nUser-Agent: log-viewer\r\nAccept: application/json\r\nConnection: close\r\n\r\n",
        endpoint.authority()
    );
    stream.write_all(request.as_bytes()).await.map_err(network)?;
    let (status, body) = read_response(&mut stream).await?;
    if status != 200 {
        return Err(CdpError::BadResponse(format!("HTTP {status} for /json/version")));
    }
    parse_version(&body)
}

fn network(e: std::io::Error) -> CdpError {
    CdpError::Network(e.to_string())
}

fn bad(what: &str) -> CdpError {
    CdpError::BadResponse(what.to_string())
}

/// The status and body of one HTTP/1.1 response: the body is `Content-Length`
/// bytes, or up to the end of the stream when there is none.
async fn read_response<R: AsyncRead + Unpin>(reader: &mut R) -> Result<(u16, Vec<u8>), CdpError> {
    let mut buf: Vec<u8> = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        if let Some(i) = memchr::memmem::find(&buf, b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > MAX_HEAD {
            return Err(bad("response head too long"));
        }
        let n = reader.read(&mut chunk).await.map_err(network)?;
        if n == 0 {
            return Err(CdpError::Network("Connection closed before the response".into()));
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = parse_head(&buf[..head_end])?;
    let mut body = buf.split_off(head_end);
    match head.content_length {
        Some(len) => {
            if len > MAX_BODY {
                return Err(bad("response body too long"));
            }
            while body.len() < len {
                let n = reader.read(&mut chunk).await.map_err(network)?;
                if n == 0 {
                    return Err(CdpError::Network("Connection closed in the response body".into()));
                }
                body.extend_from_slice(&chunk[..n]);
            }
            body.truncate(len);
        }
        None => loop {
            let n = reader.read(&mut chunk).await.map_err(network)?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..n]);
            if body.len() > MAX_BODY {
                return Err(bad("response body too long"));
            }
        },
    }
    Ok((head.status, body))
}

#[derive(Debug, PartialEq, Eq)]
struct Head {
    status: u16,
    content_length: Option<usize>,
}

/// The status line and the headers that matter, of a response head
/// (everything up to and including the empty line).
fn parse_head(head: &[u8]) -> Result<Head, CdpError> {
    let text = String::from_utf8_lossy(head);
    let mut lines = text.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    if !status_line.starts_with("HTTP/1.") {
        return Err(bad("not an HTTP response"));
    }
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| bad("no HTTP status"))?;
    let mut content_length = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim();
        if name == "content-length" {
            content_length = Some(value.parse::<usize>().map_err(|_| bad("bad Content-Length"))?);
        } else if name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked") {
            return Err(bad("chunked response"));
        }
    }
    Ok(Head { status, content_length })
}

fn parse_version(body: &[u8]) -> Result<BrowserVersion, CdpError> {
    let json: serde_json::Value = serde_json::from_slice(body).map_err(|_| bad("/json/version is not JSON"))?;
    let field = |name: &str| json.get(name).and_then(|v| v.as_str()).map(str::to_string);
    let browser = field("Browser").ok_or_else(|| bad("/json/version has no Browser"))?;
    Ok(BrowserVersion {
        browser,
        protocol_version: field("Protocol-Version").unwrap_or_default(),
        user_agent: field("User-Agent").unwrap_or_default(),
        web_socket_debugger_url: field("webSocketDebuggerUrl").unwrap_or_default(),
    })
}

/// The URL of the browser endpoint to connect to: the path the browser
/// advertised (`/devtools/browser/<id>`) on the `host:port` we were given, not
/// the one the browser wrote (it may know itself as `localhost`, or sit behind
/// a forwarded port).
pub(super) fn endpoint_url(endpoint: &Endpoint, advertised: &str) -> Result<String, CdpError> {
    let rest = advertised
        .strip_prefix("ws://")
        .ok_or_else(|| bad("no ws:// webSocketDebuggerUrl"))?;
    let path = rest
        .find('/')
        .map(|i| &rest[i..])
        .ok_or_else(|| bad("webSocketDebuggerUrl has no path"))?;
    Ok(format!("ws://{}{}", endpoint.authority(), path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_browsers_are_told_by_the_browser_field() {
        assert!(is_chromium("Chrome/120.0.6099.109", ""));
        assert!(is_chromium("HeadlessChrome/120.0.0.0", ""));
        assert!(is_chromium("Edg/120.0.2210.61", ""));
        assert!(is_chromium("Brave/1.61", ""));
        assert!(!is_chromium("Firefox/121.0", "Mozilla/5.0 Firefox/121.0"));
        assert!(!is_chromium("", ""));
    }

    #[test]
    fn head_has_status_and_length() {
        let head = b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n";
        assert_eq!(
            parse_head(head),
            Ok(Head {
                status: 200,
                content_length: Some(12)
            })
        );
        let head = b"HTTP/1.0 404 Not Found\r\ncontent-length:0\r\n\r\n";
        assert_eq!(
            parse_head(head),
            Ok(Head {
                status: 404,
                content_length: Some(0)
            })
        );
        let head = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n";
        assert_eq!(
            parse_head(head),
            Ok(Head {
                status: 200,
                content_length: None
            })
        );
        assert!(parse_head(b"SSH-2.0-OpenSSH\r\n\r\n").is_err());
        assert!(parse_head(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n").is_err());
    }

    #[test]
    fn version_is_read_from_json() {
        let body = br#"{"Browser":"Chrome/120.0.6099.109","Protocol-Version":"1.3","User-Agent":"Mozilla/5.0","webSocketDebuggerUrl":"ws://localhost:9222/devtools/browser/abc"}"#;
        let v = parse_version(body).unwrap();
        assert_eq!(v.browser, "Chrome/120.0.6099.109");
        assert_eq!(v.protocol_version, "1.3");
        assert_eq!(v.web_socket_debugger_url, "ws://localhost:9222/devtools/browser/abc");
        assert!(parse_version(b"<html>").is_err());
        assert!(parse_version(b"{}").is_err());
    }

    #[test]
    fn endpoint_url_keeps_the_path_on_our_address() {
        let e = Endpoint::new("127.0.0.1", 9333);
        assert_eq!(
            endpoint_url(&e, "ws://localhost:9222/devtools/browser/abc").unwrap(),
            "ws://127.0.0.1:9333/devtools/browser/abc"
        );
        assert!(endpoint_url(&e, "").is_err());
        assert!(endpoint_url(&e, "ws://localhost:9222").is_err());
        assert!(endpoint_url(&e, "wss://localhost:9222/x").is_err());
        assert_eq!(Endpoint::new("::1", 9222).authority(), "[::1]:9222");
    }

    #[tokio::test]
    async fn response_body_is_read_by_content_length() {
        let (mut client, mut server) = tokio::io::duplex(64);
        tokio::spawn(async move {
            // The head and the body come in pieces, and more bytes follow.
            server.write_all(b"HTTP/1.1 200 OK\r\nContent-Le").await.unwrap();
            server.write_all(b"ngth: 5\r\n\r\nhel").await.unwrap();
            server.write_all(b"lo and more").await.unwrap();
        });
        let (status, body) = read_response(&mut client).await.unwrap();
        assert_eq!(status, 200);
        assert_eq!(body, b"hello");
    }

    #[tokio::test]
    async fn response_without_length_ends_with_the_stream() {
        let (mut client, mut server) = tokio::io::duplex(64);
        tokio::spawn(async move {
            server.write_all(b"HTTP/1.1 200 OK\r\n\r\nabc").await.unwrap();
            drop(server);
        });
        let (_, body) = read_response(&mut client).await.unwrap();
        assert_eq!(body, b"abc");
    }

    #[tokio::test]
    async fn closed_before_the_body_is_a_network_error() {
        let (mut client, mut server) = tokio::io::duplex(64);
        tokio::spawn(async move {
            server
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\nabc")
                .await
                .unwrap();
            drop(server);
        });
        assert!(matches!(read_response(&mut client).await, Err(CdpError::Network(_))));
    }

    #[tokio::test]
    async fn refused_port_is_a_network_error() {
        // Bind to get a free port, then free it.
        let port = {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            l.local_addr().unwrap().port()
        };
        let err = fetch_version(&Endpoint::new("127.0.0.1", port)).await.unwrap_err();
        assert!(err.is_connection_loss(), "{err:?}");
    }
}
