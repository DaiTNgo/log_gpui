//! The fake adb server shared by the adb fake-server tests: each connection
//! answers from a script; see `adb_fake_server.rs`.
#![allow(dead_code)]

use log_core::adb::AdbServer;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[macro_export]
macro_rules! rec {
    ($name:literal) => {
        include_bytes!(concat!("../src/adb/testdata/", $name)).to_vec()
    };
}

/// What the fake expects next on a connection.
pub enum Expect {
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
pub type Script = Vec<(Expect, Vec<u8>)>;

pub async fn read_service(s: &mut tokio::net::TcpStream) -> Option<String> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len).await.ok()?;
    let n = usize::from_str_radix(std::str::from_utf8(&len).ok()?, 16).ok()?;
    let mut buf = vec![0u8; n];
    s.read_exact(&mut buf).await.ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// A fake server. Each connection takes the first unused script whose first
/// service is the one asked, so connections may come in any order.
pub async fn fake(scripts: Vec<Script>) -> AdbServer {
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

pub fn device(service: &'static str, reply: Vec<u8>) -> Script {
    vec![(Expect::Service("host:transport:emulator-5554"), b"OKAY".to_vec()), (Expect::Service(service), reply)]
}
