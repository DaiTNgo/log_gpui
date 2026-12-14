//! The MCP Server: lets an AI agent read and drive the window (openspec
//! `add-mcp-server`).
//!
//! [`install`] follows the settings `mcpServer` and `mcpPort`: on, the
//! server listens on `127.0.0.1:<port>/mcp` (Streamable HTTP, `rmcp` served
//! by `axum`, on a small tokio runtime of its own); off, it stops; a new
//! port moves it. A port in use leaves it off with [`status::Status::Failed`]
//! and a note in the status bar. Every request needs
//! `Authorization: Bearer <token>` (401 otherwise) and has no `Origin`
//! (403: a web page cannot call it). The token is made once and kept in
//! `config_dir()/mcp-token` (0600 on Unix; on Windows the per-user config
//! folder's own permissions keep it), never logged nor shown.

pub mod bridge;
pub mod cmds;
pub mod gate;
pub mod groups;
pub mod logbuf;
pub mod rows;
pub mod space;
pub mod state;
pub mod status;
pub mod target;
pub mod term;
pub mod tools;

pub use gate::{Level, gate};

use crate::state::Ws;
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::IntoResponse;
use nsh_core::prelude::*;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager};
use status::Status;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// The token file's name in the config folder.
pub const TOKEN_FILE: &str = "mcp-token";

/// How long turning the server off waits for its listener to close, so the
/// port can be taken again at once.
const STOP_WAIT: Duration = Duration::from_millis(500);

/// How long after the window is made a failure to start is said.
const SAY_AT_START: Duration = Duration::from_millis(1500);

/// The server's own tokio runtime, made the first time it starts.
fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("mcp")
            .enable_all()
            .build()
            .expect("the MCP Server's tokio runtime")
    })
}

/// A running server: dropping it stops it (and its bridge).
struct Running {
    port: u16,
    _bridge: bridge::WsBridge,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    done: std::sync::mpsc::Receiver<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
        // The listener closes as soon as the signal is seen; connections end after.
        let _ = self.done.recv_timeout(STOP_WAIT);
        log::info!("MCP Server off (port {})", self.port);
    }
}

/// Follows the settings: starts, stops or moves the server. Called once by
/// the root component, after the settings were read.
pub(crate) fn install(w: Ws) {
    status::init(w);
    let running: Rc<RefCell<Option<Running>>> = Rc::new(RefCell::new(None));
    let r = running.clone();
    // Only the switch and the port matter: another setting changing does
    // not try a port in use again (nor say so again).
    let last: std::cell::Cell<Option<(bool, u16)>> = std::cell::Cell::new(None);
    effect(move || {
        let now = w.set.prefs.with(|p| (p.switch(crate::prefs::MCP_SERVER), p.mcp_port()));
        let before = last.replace(Some(now));
        if before == Some(now) {
            return;
        }
        // Tests of the Settings page set a pretend server: no port is bound.
        #[cfg(any(test, feature = "testing"))]
        if let Some(f) = status::testing::fake() {
            r.borrow_mut().take();
            let s = match (now.0, f) {
                (false, _) => Status::Off,
                (true, status::testing::Fake::Run) => Status::Running { port: now.1 },
                (true, status::testing::Fake::Fail(why)) => Status::Failed(why),
            };
            let token = matches!(s, Status::Running { .. }).then(|| "test-token".to_string());
            untracked(|| status::set(w, s, token));
            return;
        }
        untracked(|| apply(w, &r, now.0, now.1, before.is_none()));
    });
    // The window goes: so does its server.
    cleanup(move || {
        running.borrow_mut().take();
        status::forget(w);
    });
}

/// `at_start`: the window is being made; a note now would be covered by
/// the notes of the Log Spaces opening, so it is said a little later.
fn apply(w: Ws, running: &RefCell<Option<Running>>, on: bool, port: u16, at_start: bool) {
    if on && running.borrow().as_ref().is_some_and(|r| r.port == port) {
        return;
    }
    // Off, or another port: the one running stops first.
    running.borrow_mut().take();
    if !on {
        status::set(w, Status::Off, None);
        return;
    }
    match start(w, port) {
        Ok((r, token)) => {
            log::info!("MCP Server on: http://127.0.0.1:{port}/mcp");
            *running.borrow_mut() = Some(r);
            status::set(w, Status::Running { port }, Some(token));
        }
        Err(reason) => {
            log::warn!("start MCP Server failed: port {port}: {reason}");
            let note = format!("MCP Server: {reason}");
            if at_start {
                w.root.run(|| set_timeout(SAY_AT_START, move || w.say(note)));
            } else {
                w.say(note);
            }
            status::set(w, Status::Failed(reason), None);
        }
    }
}

/// Binds `127.0.0.1:port` (here, so a port in use is known at once) and
/// serves on the runtime. Gives the server and its token, or why not.
fn start(w: Ws, port: u16) -> Result<(Running, String), String> {
    let token = token_in(&crate::picker::config_dir()).map_err(|e| format!("Could not keep the token: {e}"))?;
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).map_err(|e| match e.kind() {
        std::io::ErrorKind::AddrInUse => format!("Port {port} is in use"),
        _ => format!("Could not open port {port}: {e}"),
    })?;
    listener.set_nonblocking(true).map_err(|e| format!("Could not open port {port}: {e}"))?;
    let rt = runtime();
    let listener = {
        let _in = rt.enter();
        tokio::net::TcpListener::from_std(listener).map_err(|e| format!("Could not open port {port}: {e}"))?
    };
    let b = bridge::start(w);
    let app = router(b.handle(), token.clone());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let (done_tx, done) = std::sync::mpsc::channel();
    rt.spawn(async move {
        let serve = axum::serve(listener, app).with_graceful_shutdown(async move {
            let _ = stopped.await;
        });
        if let Err(e) = serve.await {
            log::warn!("serve MCP Server failed: it stopped on its own: {}", log_core::fail::describe(&e));
        }
        let _ = done_tx.send(());
    });
    Ok((Running { port, _bridge: b, stop: Some(stop), done }, token))
}

/// The HTTP app: `/mcp`, behind the token and `Origin` checks.
fn router(ui: bridge::WsHandle, token: String) -> axum::Router {
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None);
    let mcp = StreamableHttpService::new(move || Ok(tools::Tools::new(ui.clone())), Arc::new(LocalSessionManager::default()), config);
    let token: Arc<str> = token.into();
    axum::Router::new().route_service("/mcp", mcp).layer(axum::middleware::from_fn(move |req: Request, next: Next| {
        let token = token.clone();
        async move {
            match check(req.headers(), &token) {
                Ok(()) => next.run(req).await,
                Err(code) => code.into_response(),
            }
        }
    }))
}

/// A request with an `Origin` (a web page): 403; without the token: 401.
fn check(headers: &axum::http::HeaderMap, token: &str) -> Result<(), StatusCode> {
    if headers.contains_key(header::ORIGIN) {
        return Err(StatusCode::FORBIDDEN);
    }
    let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    match given {
        Some(t) if ct_eq(t.trim().as_bytes(), token.as_bytes()) => Ok(()),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

/// Compares in a time that depends on the length only, not on where the
/// bytes differ.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The token kept in `dir`/[`TOKEN_FILE`]: read, or made (32 random bytes,
/// hex) and written owner-only the first time, or when the file holds no
/// token. Never logged.
pub fn token_in(dir: &Path) -> std::io::Result<String> {
    let path = dir.join(TOKEN_FILE);
    if let Ok(text) = std::fs::read_to_string(&path) {
        let t = text.trim();
        if t.len() == 64 && t.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(t.to_string());
        }
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::create_dir_all(dir)?;
    write_owner_only(&path, &token)?;
    Ok(token)
}

/// The token file: `path` (for tests and the README).
pub fn token_path() -> PathBuf {
    crate::picker::config_dir().join(TOKEN_FILE)
}

#[cfg(unix)]
fn write_owner_only(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    // A file there before keeps its mode on open: made owner-only here.
    f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    f.write_all(text.as_bytes())?;
    f.sync_all()
}

/// On Windows the file inherits the ACL of the per-user config folder
/// (`%APPDATA%\log_nsh`), readable by that user only.
#[cfg(not(unix))]
fn write_owner_only(path: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ct_eq_compares_whole_tokens() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"abcd"));
        assert!(ct_eq(b"", b""));
    }

    #[test]
    fn the_token_is_made_once_and_kept() {
        let dir = std::env::temp_dir().join(format!("log_nsh_mcp_token_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = token_in(&dir).unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(token_in(&dir).unwrap(), a, "read again, not made anew");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(TOKEN_FILE)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // A broken file is replaced.
        std::fs::write(dir.join(TOKEN_FILE), "nope").unwrap();
        let b = token_in(&dir).unwrap();
        assert_ne!(a, b);
        assert_eq!(b.len(), 64);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn origin_is_403_and_a_wrong_token_401() {
        use axum::http::{HeaderMap, HeaderValue};
        let mut h = HeaderMap::new();
        assert_eq!(check(&h, "t0k"), Err(StatusCode::UNAUTHORIZED));
        h.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer nope"));
        assert_eq!(check(&h, "t0k"), Err(StatusCode::UNAUTHORIZED));
        h.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer t0k"));
        assert_eq!(check(&h, "t0k"), Ok(()));
        h.insert(header::ORIGIN, HeaderValue::from_static("https://example.com"));
        assert_eq!(check(&h, "t0k"), Err(StatusCode::FORBIDDEN));
    }
}
