# Baseline GPUI (task 1.2)

## Machine
Apple M4 Pro, 24 GB, macOS 27.2.1, rustc 1.99.1, release profile (`cargo build --release`).

## Commands
```
cargo build --release --example perf_probe
./target/release/examples/perf_probe --frames --lines 3000000 --file <scratch>/big3m.log   # run 3 times
cargo build --release --example view_memory_probe && ./target/release/examples/view_memory_probe   # 3,000,000 lines
```
`--frames` is a new scenario added to `examples/perf_probe.rs` (examples only; `src/` untouched). Options: `--lines N`, `--file PATH` (generated if missing), `--frames-n K` (default 600).

## Setup
3,000,000-line file, 223 MB (`live_line` format), one Static Log Space of one file. Syntax Color on, one Highlight Rule (`level = warn`), one Search (`user=42`, 33,781 matches). Window 1400x900 (list viewport 341 px = ~14 rows of 24 px). Open Log Space 1.54 s, Search 281 ms.

## Frame time (ms), 600 frames per scenario
| Run | Scenario | p50 | p95 | p99 | max |
|---|---|---|---|---|---|
| 1 | scrollbar drag (top-bottom-top) | 7.85 | 42.78 | 61.67 | 141.01 |
| 1 | Page Down held | 2.49 | 31.80 | 45.29 | 66.74 |
| 2 | scrollbar drag | 7.83 | 31.39 | 50.00 | 58.27 |
| 2 | Page Down held | 2.45 | 9.13 | 16.62 | 34.09 |
| 3 | scrollbar drag | 7.52 | 20.96 | 25.62 | 33.08 |
| 3 | Page Down held | 2.48 | 9.25 | 13.17 | 18.17 |

Run 1 was right after the release build (cold file cache, machine busy); runs 2-3 are the steadier numbers. p50 is stable; the tail varies a lot between runs. Use roughly: drag p99 25-60 ms, Page Down p99 13-45 ms.

## Memory
- perf_probe --frames: RSS +151..269 MB after open + search + scrolling (RSS is noisy on macOS; one run read +18 MB once pages were compressed).
- view_memory_probe (malloc in use, system allocator): File View +82.0 MB (27.3 B/line); Space of 1 file +80.7 MB (26.9 B/line); Space of 3 files +112.3 MB (37.4 B/line). Limits 50/60 B/line.

## Caveats
- Headless: GPUI `TestAppContext` window with the test platform. Real layout, prepaint and paint (scene building) run, but there is no GPU rasterization or vsync, so real-window frames cost more on the GPU side. Comparable to a native-shell probe only if that one also excludes the GPU.
- A "frame" = `simulate_resize` (forces relayout+paint) plus `run_until_parked`, which also drains parked work (reading rows now in sight from disk). That is conservative (includes read cost a real frame defers to a worker).
- Scrollbar drag is simulated by setting the scroll offset on the list handle in 600 steps sweeping the full range (top to bottom to top), not by mouse events on the scrollbar thumb. Each frame lands on rows not read before (cold rows).
- Page Down is real: `simulate_keystrokes("pagedown")` through the app key handler, one per frame (14 rows each, 600 presses = 8,400 rows from the top), timed with the frame it causes. Not sequenced at a real key-repeat rate.
- Tail latency is noisy between runs; repeat for a go/no-go comparison.
