# Reader Plugin template (Rust)

A Reader Plugin reads a Log Format's lines as OpenTelemetry spans and Log Records. It is
a WebAssembly component built against `wit/logapp-telemetry-0.1.0.wit`; the app runs it
sandboxed (no files, network or commands; 64 MB of memory and 1 s per batch).

This template reads lines like:

```text
2026-12-19T10:00:00Z span trace=0af7651916cd43dd8448eb211c80319c span=b7ad6b7169203331 parent=00f067aa0ba902b7 name="GET /orders" start=2026-12-19T10:00:00Z dur=12ms
```

## Write

1. Copy this folder, rename the crate (`Cargo.toml`) and the plugin (`plugin.toml`:
   `name`, `wasm` = the crate name with `_` for `-`, plus `.wasm`).
2. Change `src/lib.rs`: `Reader::line` gets each line; give records with `out.span(…)` /
   `out.log(…)`, and problems with `out.error(field, reason, line)`. Add attributes only
   when `out.full()` (the user chose the record). See `plugins/sdk` for ids, times,
   durations, `k=v` and joining Chunks, and `plugins/logcat-otel` for a plugin that holds
   lines across batches.
3. Test natively: `cargo test` (`logapp_plugin_sdk::testing` feeds text to your reader).

## Build

Needs the `wasm32-unknown-unknown` target and `wasm-tools`:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-tools --locked
```

From the repository root:

```bash
plugins/build.sh plugins/template        # or: plugins/build.sh <your plugin folder>
```

It writes `plugins/dist/my-reader/` (`plugin.toml` + `my_reader.wasm`) and
`plugins/dist/my-reader.zip`. On Windows: `plugins\build.ps1 plugins\template`.

## Install, update, reload

- **Install**: Settings › Plugins › Install Plugin…, choose `plugins/dist/my-reader` or
  the `.zip`, then choose the plugin under "Read with" in the Log Format's Telemetry part.
- **Update**: build again and install again: a plugin of the same name is replaced.
- **Reload**: Settings › Plugins › ⋯ › Reload reads the telemetry of open Log Spaces
  again with the new build.
