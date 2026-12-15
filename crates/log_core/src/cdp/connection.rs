//! One WebSocket to the browser endpoint of a browser. Commands carry an `id`
//! and are awaited; events carry the `sessionId` of the tab (or frame, or
//! worker) they come from, and arrive in one stream in the order the browser
//! sent them.
//!
//! A task owns the socket. `CdpConnection` is a cheap handle to it: the task
//! ends, and the socket closes, when the last handle is dropped or the browser
//! hangs up. Then every command still waiting fails with `Closed`, and the
//! event stream ends.

use super::version::{self, BrowserVersion, Endpoint};
use super::{CdpError, is_allowed};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

/// Making the WebSocket must take less than this.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// A command must be answered in this time.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);

/// An event of the browser.
#[derive(Debug, Clone, PartialEq)]
pub struct CdpEvent {
    /// The session it comes from; `None` for the browser endpoint itself
    /// (`Target.targetCreated`, ...).
    pub session_id: Option<String>,
    /// `Runtime.consoleAPICalled`, ...
    pub method: String,
    pub params: Value,
}

/// The events of a connection, in order. `recv` gives `None` when the
/// connection is closed, after every event that came before.
#[derive(Debug)]
pub struct CdpEvents {
    rx: mpsc::UnboundedReceiver<CdpEvent>,
}

impl CdpEvents {
    pub async fn recv(&mut self) -> Option<CdpEvent> {
        self.rx.recv().await
    }

    /// The next event if one is already here.
    pub fn try_recv(&mut self) -> Option<CdpEvent> {
        self.rx.try_recv().ok()
    }
}

/// A new connection.
#[derive(Debug)]
pub struct Opened {
    pub connection: CdpConnection,
    pub events: CdpEvents,
    pub version: BrowserVersion,
}

struct Call {
    id: u64,
    text: String,
    reply: oneshot::Sender<Result<Value, CdpError>>,
}

/// A handle to the connection. Clone it freely.
#[derive(Clone, Debug)]
pub struct CdpConnection {
    calls: mpsc::UnboundedSender<Call>,
    next_id: Arc<AtomicU64>,
}

impl CdpConnection {
    /// Ask `/json/version`, check that the browser is Chromium, and connect
    /// to its browser endpoint. Must run on a tokio runtime.
    pub async fn connect(endpoint: &Endpoint) -> Result<Opened, CdpError> {
        let version = version::probe(endpoint).await?;
        let url = version::endpoint_url(endpoint, &version.web_socket_debugger_url)?;
        let socket = match tokio::time::timeout(CONNECT_TIMEOUT, tokio_tungstenite::connect_async(url.as_str())).await {
            Ok(Ok((socket, _response))) => socket,
            Ok(Err(e)) => {
                return Err(CdpError::Network(format!("Cannot open the DevTools WebSocket: {e}")));
            }
            Err(_) => return Err(CdpError::Timeout),
        };
        let (calls, calls_rx) = mpsc::unbounded_channel();
        let (events_tx, events_rx) = mpsc::unbounded_channel();
        tokio::spawn(io_loop(socket, calls_rx, events_tx));
        Ok(Opened {
            connection: CdpConnection {
                calls,
                next_id: Arc::new(AtomicU64::new(1)),
            },
            events: CdpEvents { rx: events_rx },
            version,
        })
    }

    /// Send `method` (in `session_id`, or on the browser endpoint when
    /// `None`) and wait for its result. A method outside `ALLOWED_METHODS`
    /// is refused with `NotAllowed` and nothing is sent.
    pub async fn call(&self, session_id: Option<&str>, method: &str, params: Value) -> Result<Value, CdpError> {
        if !is_allowed(method) {
            return Err(CdpError::NotAllowed(method.to_string()));
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session_id) = session_id {
            message["sessionId"] = Value::String(session_id.to_string());
        }
        let (reply, answer) = oneshot::channel();
        self.calls
            .send(Call {
                id,
                text: message.to_string(),
                reply,
            })
            .map_err(|_| CdpError::Closed)?;
        match tokio::time::timeout(COMMAND_TIMEOUT, answer).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(CdpError::Closed),
            Err(_) => Err(CdpError::Timeout),
        }
    }

    /// The connection is closed: `call` gives `Closed`.
    pub fn is_closed(&self) -> bool {
        self.calls.is_closed()
    }
}

/// What the browser sent, told apart.
enum Incoming {
    Result { id: u64, result: Result<Value, CdpError> },
    Event(CdpEvent),
}

fn parse_incoming(text: &str) -> Option<Incoming> {
    let mut json: Value = serde_json::from_str(text).ok()?;
    if let Some(id) = json.get("id").and_then(Value::as_u64) {
        let result = match json.get_mut("error") {
            Some(error) => Err(CdpError::Remote {
                code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
                message: error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("error")
                    .to_string(),
            }),
            None => Ok(json.get_mut("result").map(Value::take).unwrap_or(Value::Null)),
        };
        return Some(Incoming::Result { id, result });
    }
    let method = json.get("method")?.as_str()?.to_string();
    let session_id = json.get("sessionId").and_then(Value::as_str).map(str::to_string);
    let params = json.get_mut("params").map(Value::take).unwrap_or(Value::Null);
    Some(Incoming::Event(CdpEvent {
        session_id,
        method,
        params,
    }))
}

async fn io_loop(
    mut socket: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    mut calls: mpsc::UnboundedReceiver<Call>,
    events: mpsc::UnboundedSender<CdpEvent>,
) {
    let mut waiting: HashMap<u64, oneshot::Sender<Result<Value, CdpError>>> = HashMap::new();
    loop {
        tokio::select! {
            incoming = socket.next() => match incoming {
                Some(Ok(Message::Text(text))) => match parse_incoming(text.as_str()) {
                    Some(Incoming::Result { id, result }) => {
                        if let Some(reply) = waiting.remove(&id) {
                            let _ = reply.send(result);
                        }
                    }
                    Some(Incoming::Event(event)) => {
                        // Nobody listening any more: the connection is of no use.
                        if events.send(event).is_err() {
                            break;
                        }
                    }
                    None => log::debug!("cdp: unreadable message"),
                },
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                // Ping, pong, binary: nothing for us (tungstenite answers pings).
                Some(Ok(_)) => {}
            },
            call = calls.recv() => match call {
                Some(call) => {
                    waiting.insert(call.id, call.reply);
                    if socket.send(Message::text(call.text)).await.is_err() {
                        break;
                    }
                }
                // Every handle dropped.
                None => break,
            },
        }
    }
    // Commands still waiting will never be answered.
    for (_, reply) in waiting.drain() {
        let _ = reply.send(Err(CdpError::Closed));
    }
    // Commands sent while the socket was closing.
    calls.close();
    while let Ok(call) = calls.try_recv() {
        let _ = call.reply.send(Err(CdpError::Closed));
    }
    let _ = socket.close(None).await;
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeBrowser;
    use super::*;

    async fn open(fake: &FakeBrowser) -> Opened {
        CdpConnection::connect(&fake.endpoint).await.expect("connect")
    }

    #[tokio::test]
    async fn command_gets_its_result() {
        let mut fake = FakeBrowser::start().await;
        let opened = open(&fake).await;
        assert_eq!(opened.version.browser, "Chrome/120.0.0.0");
        let mut server = fake.accept().await;

        let connection = opened.connection.clone();
        let call = tokio::spawn(async move {
            connection
                .call(None, "Target.setDiscoverTargets", json!({ "discover": true }))
                .await
        });
        let command = server.expect("Target.setDiscoverTargets").await;
        assert_eq!(command.params, json!({ "discover": true }));
        assert_eq!(command.session_id, None);
        server.reply(&command, json!({ "ok": 1 })).await;
        assert_eq!(call.await.unwrap(), Ok(json!({ "ok": 1 })));
    }

    #[tokio::test]
    async fn command_in_a_session_carries_the_session_id_and_its_own_id() {
        let mut fake = FakeBrowser::start().await;
        let opened = open(&fake).await;
        let mut server = fake.accept().await;

        let (a, b) = (opened.connection.clone(), opened.connection.clone());
        let first = tokio::spawn(async move { a.call(Some("S1"), "Runtime.enable", json!({})).await });
        let second = tokio::spawn(async move { b.call(Some("S2"), "Log.enable", json!({})).await });
        let c1 = server.recv().await;
        let c2 = server.recv().await;
        assert_ne!(c1.id, c2.id);
        // Answer in the opposite order: each caller gets its own result.
        server.reply(&c2, json!({ "for": c2.session_id })).await;
        server.reply(&c1, json!({ "for": c1.session_id })).await;
        let r1 = first.await.unwrap().unwrap();
        let r2 = second.await.unwrap().unwrap();
        assert_eq!(r1, json!({ "for": "S1" }));
        assert_eq!(r2, json!({ "for": "S2" }));
    }

    #[tokio::test]
    async fn browser_error_is_a_remote_error() {
        let mut fake = FakeBrowser::start().await;
        let opened = open(&fake).await;
        let mut server = fake.accept().await;

        let connection = opened.connection.clone();
        let call = tokio::spawn(async move {
            connection
                .call(None, "Target.attachToTarget", json!({ "targetId": "x" }))
                .await
        });
        let command = server.expect("Target.attachToTarget").await;
        server
            .reply_error(&command, -32602, "No target with given id found")
            .await;
        assert_eq!(
            call.await.unwrap(),
            Err(CdpError::Remote {
                code: -32602,
                message: "No target with given id found".into()
            })
        );
    }

    #[tokio::test]
    async fn events_come_in_order_with_their_session() {
        let mut fake = FakeBrowser::start().await;
        let mut opened = open(&fake).await;
        let mut server = fake.accept().await;

        server
            .event(Some("S1"), "Runtime.consoleAPICalled", json!({ "type": "log", "n": 1 }))
            .await;
        server
            .event(
                Some("S2"),
                "Runtime.consoleAPICalled",
                json!({ "type": "warning", "n": 2 }),
            )
            .await;
        server
            .event(
                None,
                "Target.targetCreated",
                json!({ "targetInfo": { "targetId": "T" } }),
            )
            .await;
        server.event(Some("S1"), "Log.entryAdded", json!({ "n": 3 })).await;

        let events = [
            opened.events.recv().await.unwrap(),
            opened.events.recv().await.unwrap(),
            opened.events.recv().await.unwrap(),
            opened.events.recv().await.unwrap(),
        ];
        let seen: Vec<(Option<&str>, &str)> = events
            .iter()
            .map(|e| (e.session_id.as_deref(), e.method.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (Some("S1"), "Runtime.consoleAPICalled"),
                (Some("S2"), "Runtime.consoleAPICalled"),
                (None, "Target.targetCreated"),
                (Some("S1"), "Log.entryAdded"),
            ]
        );
        assert_eq!(events[1].params["type"], "warning");
        assert_eq!(events[2].params["targetInfo"]["targetId"], "T");
    }

    #[tokio::test]
    async fn closed_socket_fails_waiting_commands_and_ends_events() {
        let mut fake = FakeBrowser::start().await;
        let mut opened = open(&fake).await;
        let mut server = fake.accept().await;

        let connection = opened.connection.clone();
        let call = tokio::spawn(async move { connection.call(None, "Runtime.enable", json!({})).await });
        let _ = server.expect("Runtime.enable").await;
        server.event(Some("S1"), "Runtime.consoleAPICalled", json!({})).await;
        server.close().await;

        assert_eq!(call.await.unwrap(), Err(CdpError::Closed));
        // The event that came before the hang-up is still delivered.
        assert_eq!(opened.events.recv().await.unwrap().method, "Runtime.consoleAPICalled");
        assert_eq!(opened.events.recv().await, None);
        assert!(matches!(
            opened.connection.call(None, "Runtime.enable", json!({})).await,
            Err(CdpError::Closed)
        ));
    }

    #[tokio::test]
    async fn method_outside_the_list_is_not_sent() {
        let mut fake = FakeBrowser::start().await;
        let opened = open(&fake).await;
        let mut server = fake.accept().await;

        for method in [
            "Runtime.evaluate",
            "Runtime.callFunctionOn",
            "Page.navigate",
            "Input.dispatchMouseEvent",
        ] {
            let err = opened
                .connection
                .call(Some("S1"), method, json!({ "expression": "1" }))
                .await
                .unwrap_err();
            assert_eq!(err, CdpError::NotAllowed(method.to_string()));
        }
        // The first thing the browser hears is the allowed command.
        let connection = opened.connection.clone();
        let call = tokio::spawn(async move { connection.call(Some("S1"), "Runtime.enable", json!({})).await });
        let command = server.recv().await;
        assert_eq!(command.method, "Runtime.enable");
        server.reply(&command, json!({})).await;
        call.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn only_chromium_is_connected() {
        let fake = FakeBrowser::start_as("Firefox/121.0").await;
        let err = CdpConnection::connect(&fake.endpoint).await.unwrap_err();
        assert_eq!(err, CdpError::NotChromium);
        assert_eq!(
            err.to_string(),
            "Only Chromium browsers (Chrome, Edge, Brave) are supported"
        );

        let fake = FakeBrowser::start_as("Edg/120.0.2210.61").await;
        assert!(CdpConnection::connect(&fake.endpoint).await.is_ok());
    }
}
