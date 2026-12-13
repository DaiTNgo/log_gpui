# MCP Server: findings of tasks 1.1 and 1.2 (openspec add-mcp-server)

For the agents writing the server, tools, prefs and settings page.

## 1.2 Protocol crate: `rmcp` (no fallback needed)

- `rmcp = "=3.13.0"` (latest on crates.io, 2026-12-09), `default-features = false`,
  features `["server", "macros", "transport-streamable-http-server"]`.
  `transport-streamable-http-server` pulls `transport-streamable-http-server-session`
  + `server-side-http` + `tower` (a `tower_service::Service`); it has no HTTP
  server of its own, so:
- `axum = "0.8"` (0.8.9), `default-features = false`, features `["http1", "tokio"]`
  (gives `axum::serve`, `Router::route_service`, `middleware::from_fn`).
- `getrandom = "0.4"` (0.4.4, already in the lock via russh/crypto-bigint) for the token.
  0.4 API: `getrandom::fill(&mut [u8; 32])`.
- tokio stays `=1.54.1` (feature `time` added for `tokio::time::timeout`).
- `cargo tree -d`: no new duplicate versions; every crate rmcp/axum added
  (hyper 1.13, hyper-util, tower 0.5, schemars 1.2, darling 0.24, matchit,
  sse-stream, tokio-stream, ...) is there once. All dups listed are pre-existing.
- Proven end to end with a throwaway example (not committed): 401 without
  token, 403 with `Origin`, then `initialize`, `tools/list` (schema generated
  from the args struct and its doc comments) and `tools/call` all 200 with
  `application/json` bodies.

### Mounting, with the auth / Origin check in front

```rust
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager};
let config = StreamableHttpServerConfig::default()
    .with_legacy_session_mode(false)   // stateless: no Mcp-Session-Id to keep
    .with_json_response(true)          // plain JSON replies, no SSE for simple tools
    .with_sse_keep_alive(None)
    .with_cancellation_token(ct.child_token());
let mcp = StreamableHttpService::new(move || Ok(Tools::new(ui.clone())),
                                     Arc::new(LocalSessionManager::default()), config);
let app = axum::Router::new().route_service("/mcp", mcp)
    .layer(axum::middleware::from_fn(move |req: Request, next: Next| {
        let token = token.clone();
        async move {
            if req.headers().contains_key(header::ORIGIN) { return StatusCode::FORBIDDEN.into_response() }
            let ok = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer ")).is_some_and(|t| ct_eq(t.as_bytes(), token.as_bytes()));
            if !ok { return StatusCode::UNAUTHORIZED.into_response() }
            next.run(req).await
        }}));
let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?; // Err = port taken
tokio::spawn(axum::serve(listener, app).with_graceful_shutdown(ct.cancelled_owned()).into_future());
```

- The default `allowed_hosts` is `localhost`, `127.0.0.1`, `::1` (DNS-rebinding
  check, keep it). rmcp's own Origin check (`enforce_origin_validation()`)
  exists, but our middleware answers 403 first as the spec wants.
- Tools: `#[tool_router] impl Tools { #[tool(description = "...")] async fn read_rows(&self, Parameters(a): Parameters<ReadRows>) -> Result<CallToolResult, rmcp::ErrorData> }`
  and `#[tool_handler(router = self.tool_router)] impl ServerHandler for Tools {}`
  with a field `tool_router: ToolRouter<Self>` set to `Self::tool_router()`.
  Args derive `serde::Deserialize, rmcp::schemars::JsonSchema`. A tool may
  return `String`, `Json<T>` or `Result<CallToolResult, _>`. Override
  `get_info` for the server name/instructions (the default name is "rmcp").
  `run_command` can be left out of `tools/list` with a second router or by
  filtering in a hand-written `list_tools`.

## 1.1 Bridge onto the UI thread: `spawn` + `recv().await`

nsh's executor is woken from any thread (`nsh_core::element::task`: a task's
waker calls the engine's notify), in the app and in nsh-testing's headless
engine (which runs on its own thread with a real clock). So the UI side is a
task awaiting the channel, not a `set_interval` poll.

Measured in `tests/mcp_bridge.rs` (headless, 40 sequential round trips from a
tokio thread, sends not in step with the tick):

| UI side | p50 | p95 | max |
|---|---|---|---|
| (a) `set_interval(150 ms)` + `try_recv` (Live's pump) | ~120 ms | ~140 ms | ~149 ms |
| (b) `spawn(async { rx.recv().await })` | 0.03-0.11 ms | 0.05-2.5 ms | 0.07-5.5 ms |
| `bridge::on_ui` (= (b)) | 0.03 ms | 2 ms | 6 ms |

(three runs; (b)'s spread is machine load: other builds were running.) Both
run every job on the engine thread (checked by thread id). (b) also avoids
waking the UI every tick while the server is idle.

`src/mcp/bridge.rs`:

- `bridge::start(w: Ws) -> WsBridge` (crate-only; runs under `w.root`),
  `bridge::start_with<C: Copy + 'static>(cx: C) -> Bridge<C>` (tests).
- `Bridge::handle(&self) -> UiHandle<C>` (`Clone + Send + Sync`); dropping the
  `Bridge` or `Bridge::stop(self)` cancels the task and closes the channel:
  waiting and later calls get `BridgeError::Stopped`. Keep the `Bridge` on the
  UI side only while the server is on.
- `UiHandle::on_ui(&self, job: impl FnOnce(C) -> T + Send + 'static) -> Result<T, BridgeError>`
  (5 s, `UI_TIMEOUT`), `on_ui_within(timeout, job)`, `is_stopped()`.
- `BridgeError::{Stopped, Timeout, Panicked}` (Display gives a tool error text).
  A panicking job is caught; the bridge goes on. A job whose caller already
  timed out is skipped.
- Jobs must be short (read signals, take `Arc<Space>`, run a Command); do the
  row reading / scanning in `tokio::task::spawn_blocking` on the tokio side.
