//! A fake browser for the tests: a TCP port that answers `GET /json/version`
//! like Chrome and takes WebSocket connections, which it hands to the test.
//! The test plays the browser: it reads the commands and writes the answers
//! and events by hand.

use super::Endpoint;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;

/// A test must hear from the other side in this time.
const WAIT: Duration = Duration::from_secs(5);

pub(crate) struct FakeBrowser {
    pub(crate) endpoint: Endpoint,
    conns: mpsc::UnboundedReceiver<FakeConn>,
}

impl FakeBrowser {
    /// A Chrome.
    pub(crate) async fn start() -> Self {
        Self::start_as("Chrome/120.0.0.0").await
    }

    /// A browser whose `Browser` field is `browser`.
    pub(crate) async fn start_as(browser: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().unwrap().port();
        let (tx, conns) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let tx = tx.clone();
                tokio::spawn(serve(stream, port, browser, tx));
            }
        });
        FakeBrowser {
            endpoint: Endpoint::new("127.0.0.1", port),
            conns,
        }
    }

    /// The next WebSocket connection made to the browser endpoint.
    pub(crate) async fn accept(&mut self) -> FakeConn {
        tokio::time::timeout(WAIT, self.conns.recv())
            .await
            .expect("no connection in time")
            .expect("fake closed")
    }
}

async fn serve(stream: TcpStream, port: u16, browser: &'static str, conns: mpsc::UnboundedSender<FakeConn>) {
    // Look at the request line without taking it: a WebSocket upgrade is read
    // by the handshake, `/json/version` here.
    let mut peeked = [0u8; 24];
    let seen = loop {
        match stream.peek(&mut peeked).await {
            // Longer than `GET /json/version`, so that it is told from
            // `GET /devtools/browser/...`.
            Ok(n) if n >= 18 => break n,
            Ok(_) => tokio::time::sleep(Duration::from_millis(1)).await,
            Err(_) => return,
        }
    };
    if peeked[..seen].starts_with(b"GET /json/version") {
        let mut stream = stream;
        // Read the request head.
        let mut head = Vec::new();
        let mut chunk = [0u8; 512];
        while memchr::memmem::find(&head, b"\r\n\r\n").is_none() {
            match tokio::io::AsyncReadExt::read(&mut stream, &mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => head.extend_from_slice(&chunk[..n]),
            }
        }
        let body = json!({
            "Browser": browser,
            "Protocol-Version": "1.3",
            "User-Agent": format!("Mozilla/5.0 {browser}"),
            "webSocketDebuggerUrl": format!("ws://localhost:{port}/devtools/browser/fake"),
        })
        .to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
    } else if let Ok(ws) = tokio_tungstenite::accept_async(stream).await {
        let _ = conns.send(FakeConn { ws, sent: Vec::new() });
    }
}

/// A command the app sent.
#[derive(Debug)]
pub(crate) struct Cmd {
    pub(crate) id: u64,
    pub(crate) method: String,
    pub(crate) params: Value,
    pub(crate) session_id: Option<String>,
}

/// The browser side of one WebSocket.
pub(crate) struct FakeConn {
    ws: WebSocketStream<TcpStream>,
    sent: Vec<String>,
}

impl FakeConn {
    /// The next command.
    pub(crate) async fn recv(&mut self) -> Cmd {
        loop {
            let message = tokio::time::timeout(WAIT, self.ws.next())
                .await
                .expect("no command in time")
                .expect("the app hung up")
                .expect("websocket error");
            if let Message::Text(text) = message {
                let json: Value = serde_json::from_str(text.as_str()).expect("JSON");
                let command = Cmd {
                    id: json["id"].as_u64().expect("id"),
                    method: json["method"].as_str().expect("method").to_string(),
                    params: json["params"].clone(),
                    session_id: json["sessionId"].as_str().map(str::to_string),
                };
                self.sent.push(command.method.clone());
                return command;
            }
        }
    }

    /// The methods of the commands received so far.
    pub(crate) fn sent(&self) -> &[String] {
        &self.sent
    }

    /// The next command, which must be `method`.
    pub(crate) async fn expect(&mut self, method: &str) -> Cmd {
        let command = self.recv().await;
        assert_eq!(command.method, method, "{command:?}");
        command
    }

    async fn send(&mut self, json: Value) {
        self.ws.send(Message::text(json.to_string())).await.expect("send");
    }

    pub(crate) async fn reply(&mut self, command: &Cmd, result: Value) {
        self.send(json!({ "id": command.id, "result": result })).await;
    }

    pub(crate) async fn reply_error(&mut self, command: &Cmd, code: i64, message: &str) {
        self.send(json!({ "id": command.id, "error": { "code": code, "message": message } }))
            .await;
    }

    pub(crate) async fn event(&mut self, session_id: Option<&str>, method: &str, params: Value) {
        let mut json = json!({ "method": method, "params": params });
        if let Some(session_id) = session_id {
            json["sessionId"] = Value::String(session_id.to_string());
        }
        self.send(json).await;
    }

    /// What the app does first on a connection: `setDiscoverTargets` (the
    /// browser reports each of `targets`) and `getTargets`.
    pub(crate) async fn handshake(&mut self, targets: &[Value]) {
        let command = self.expect("Target.setDiscoverTargets").await;
        assert_eq!(command.params["discover"], true);
        for target in targets {
            self.event(None, "Target.targetCreated", json!({ "targetInfo": target }))
                .await;
        }
        self.reply(&command, json!({})).await;
        let command = self.expect("Target.getTargets").await;
        self.reply(&command, json!({ "targetInfos": targets })).await;
    }

    /// What the app does to read a tab: attach, then turn on the console in
    /// its session.
    pub(crate) async fn serve_attach(&mut self, target_id: &str, session_id: &str) {
        let command = self.expect("Target.attachToTarget").await;
        assert_eq!(command.params["targetId"], target_id);
        assert_eq!(command.params["flatten"], true);
        self.reply(&command, json!({ "sessionId": session_id })).await;
        let command = self.expect("Target.setAutoAttach").await;
        assert_eq!(command.session_id.as_deref(), Some(session_id));
        assert_eq!(command.params["autoAttach"], true);
        assert_eq!(command.params["flatten"], true);
        assert_eq!(command.params["waitForDebuggerOnStart"], false);
        self.reply(&command, json!({})).await;
        for method in ["Runtime.enable", "Log.enable"] {
            let command = self.expect(method).await;
            assert_eq!(command.session_id.as_deref(), Some(session_id));
            self.reply(&command, json!({})).await;
        }
    }

    /// Hang up.
    pub(crate) async fn close(mut self) {
        let _ = self.ws.close(None).await;
    }
}

/// A `targetInfo`.
pub(crate) fn target(id: &str, kind: &str, url: &str, title: &str) -> Value {
    json!({ "targetId": id, "type": kind, "url": url, "title": title, "attached": false })
}
