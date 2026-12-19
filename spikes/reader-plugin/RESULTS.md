# Reader Plugin spike: results (2026-12-19)

Machine: Apple Silicon, 12 cores, macOS; release build; file in the page cache (warm).
wasmtime 51 with Cranelift, epoch interruption on (ticker every 10 ms, deadline 1 s per batch).
Plugin: `plugin/` (logcat `threadtime`, span JSON cut into Chunks of ≤ 200 bytes), built for
`wasm32-unknown-unknown`, made a component with `wit-component` at load.

## File

1 000 000 lines, 158.7 MB: 60 % noise lines of other tags, 25 % log lines of the OTel tag,
107 509 spans written as 389 648 Chunk lines (3–4 Chunks each). 245 batches (≤ 4 096 lines or 1 MB).

## Reading the whole file

| way | time | ns/line | MB/s |
|---|---|---|---|
| read only (one positioned read per batch) | 8.6 ms | 9 | 18 400 |
| regex over every line (stand-in for the old path re-parsing every line's columns) | 1.43 s | 1 430 | 111 |
| plugin logic, native (no WASM) | 138 ms | 138 | 1 150 |
| **WASM plugin, one block of bytes per batch** | **255 ms** | **255** | **620** |
| WASM plugin, `list<line>` (one string per line) | 355 ms | 355 | 447 |

Every way read the same 107 509 spans and 179 529 log records (asserted).

- WASM runs the same code about **1.8×** slower than native.
- One block of bytes is **28 % faster** than one string per line: design decision 2 holds.
- The WASM plugin is about **5.6×** faster than a regex over every line. The regex is only a
  stand-in for the old Telemetry Mapping path (`parse_uncached` + mapping), not that path itself.

## Loading the plugin

| step | value |
|---|---|
| plugin core module | 209 KB |
| plugin component | 212 KB (componentize 2.9 ms) |
| Cranelift compile, first time | 20.8 ms |
| compiled module, serialized (the cache) | 529 KB |
| load from the cache (deserialize) | 0.14 ms |
| instantiate | 0.09 ms |
| read one span again whole (choose it) | 7.5 µs |
| plugin linear memory, peak | 2.1 MB |

## Size

Two test binaries, same small program, stripped (`strip -x`):

| | size |
|---|---|
| without wasmtime | 2.2 MB |
| with wasmtime (engine, Cranelift, component runtime, `wat` parser) | 14.3 MB |
| **added** | **≈ 12 MB** (about 1 MB of it the `wat` parser, which the app does not need) |

## Windows

`cargo check --release --tests --target x86_64-pc-windows-msvc` passes: wasmtime with Cranelift
and the spike host compile for Windows. **Not linked or run on Windows**: that is still to do on
the Cloud PC.

## Not measured here

- The old path itself (`parse_uncached` + Telemetry Mapping) on the same file; it cannot read Chunks.
- Peak memory of the whole process; the Assembler's span record size (task 5.2).
- Several files in parallel (task group 7).
