# Reader Plugins

WebAssembly components that read a Log Format's lines as OpenTelemetry spans and Log
Records (ADR-0037). The app ships none; build them here and install them in
Settings › Plugins.

| folder | what |
|---|---|
| `sdk/` | Rust SDK: bindings of `wit/logapp-telemetry-0.1.0.wit`, lines, string table, Chunks, ids, times |
| `json-trace/` | sample "JSON Lines (trace id)", Datadog decimal ids included |
| `logcat-otel/` | sample "logcat (OTel tag)", spans cut into Chunks joined |
| `template/` | start here for your own plugin (README inside) |
| `build.sh`, `build.ps1` | build into `dist/<name>/` and `dist/<name>.zip` |

Each crate is a workspace of its own, out of the app's. `cargo test` in a plugin folder
runs its reader natively.
