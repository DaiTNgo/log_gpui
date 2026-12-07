//! russh alongside nsh: item 5. `ssh_handshake_probe` runs a loopback SSH
//! identification exchange on the tokio runtime nsh runs its tasks on.
use std::sync::Arc;

struct Client;
impl russh::client::Handler for Client {
    type Error = russh::Error;
}

/// A one-shot TCP server on loopback sends an SSH identification line; a russh
/// client connects from the calling task; returns the identification line the
/// client sent.
pub async fn ssh_handshake_probe() -> Result<String, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let server = nsh_core::prelude::background(async move {
        let (mut sock, _) = listener.accept().await.map_err(|e| e.to_string())?;
        sock.write_all(b"SSH-2.0-spike_server\r\n").await.map_err(|e| e.to_string())?;
        let mut got = vec![0u8; 64];
        let n = tokio::time::timeout(std::time::Duration::from_secs(2), sock.read(&mut got))
            .await
            .map_err(|_| "server read timed out".to_string())?
            .map_err(|e| e.to_string())?;
        got.truncate(n);
        Ok::<String, String>(String::from_utf8_lossy(&got).lines().next().unwrap_or("").to_string())
    });
    let config = Arc::new(russh::client::Config::default());
    let _ = tokio::time::timeout(std::time::Duration::from_secs(1), russh::client::connect(config, addr, Client)).await;
    server.await.map_err(|e| e.to_string())?
}

/// True when russh's RSA support is compiled in (the `rsa` feature).
pub fn rsa_available() -> bool {
    russh::keys::Algorithm::Rsa { hash: None }.is_rsa()
}
