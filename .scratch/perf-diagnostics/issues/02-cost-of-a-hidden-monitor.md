# 02: What a hidden monitor costs

**What to build:** A number that decides ticket 04: can the monitor run hidden all the time (measuring and logging, showing nothing) without slowing the app? nsh says the hidden mode measures as the shown one does; the cost is unmeasured.

- Same file and gestures as `nsh-smooth-scroll` ticket 11 (1M rows, drag the bar ~15 s, wheel ~10 s), release build: monitor off, then `NSH_FPS=hidden`. Off gives no `nsh::fps` lines, so compare with the frame probe (`cargo bench --bench frame_probe`) and CPU of the process (Activity Monitor / `top`) rather than the monitor's own numbers.
- Idle too: CPU of an app left open on a static file, with the monitor hidden vs off (a monitor that wakes the CPU every frame would cost battery).
- macOS, and the Windows Cloud PC if the user can run it.

Type: research. Answer in this ticket: keep it running hidden by default, or not.

**Blocked by:** None (can start immediately).

**Status:** ready-for-agent

- [ ] Numbers for off vs hidden, while scrolling and idle, on macOS.
- [ ] A recommendation for ticket 04, with the user's decision.

## Findings (2026-12-13, macOS, release build, agent run)

Setup: `cargo build --release` of the working tree as it stood (nsh crates 0.9.0 in `Cargo.toml`, not 0.8.1 as the PRD says), 120 Hz display (the monitor reports `/120`), an isolated config folder (`LOG_NSH_CONFIG_DIR`), `RUST_LOG=nsh::fps=info`. The machine was not quiet at the start (load average 9-23 while cargo compiled, other agents running); the idle and scroll runs below ran after the builds had ended. CPU is the process' CPU time from `top -pid -stats time` over the window; 100 % is one core.

**Idle, a static 200k-row file, window open, 60 s after 15 s of settling (two runs each):**

| | CPU time in 60 s | share of one core |
|---|---|---|
| monitor off | 0.02 s, 0.01 s | ~0.02 % |
| `NSH_FPS=hidden` | 1.86 s, 1.66 s | ~2.8-3.1 % (the monitor's own `cpu` reading says 3 %) |

A hidden monitor is not free at rest: nsh redraws it on a 500 ms timer (`nsh-platform-macos` `fps.rs`, `INTERVAL_MS`), and each tick samples the process (CPU, memory) and the GPU share and builds the snapshot, even when hidden (`update()` returns early only after `monitor.snapshot()` and the log line). Roughly 15 ms of CPU per tick. `top`'s idle-wakeup column read 0-2 in both modes, so it does not show this; the CPU time does.

**Scrolling, 1M-row file, scripted (not the bar, not the wheel):** over the app's MCP server (`run_command` `navigate.next_error`, ~44 calls a second for 20 s, ~875 jumps of ~100 rows, the selection moves and the Main View scrolls to it). Same driver, same file, MCP on in both modes:

| | CPU time in 20 s | calls |
|---|---|---|
| monitor off | 19.48 s, 19.57 s | 876, 874 |
| `NSH_FPS=hidden` | 19.64 s, 19.60 s | 880, 871 |

Within noise: +0.1 s in 20 s (~0.5 %), less than the 3 % idle cost, so the monitor's work is hidden by the app's own (the process runs at ~98 % of a core in both; the monitor's lines show engine 31 %, main thread 2.7 ms mean / p95 ~3.9 ms per frame, 55-57 frames a second, `over 0%`, no frame over budget). With the monitor off there is no frame data to compare, as the ticket expected. This is a jump-per-call load, not a drag: the bar drag of ticket 11 (~600 mount items per commit) is not reproduced by it.

**`cargo bench --bench frame_probe`** (1M rows, headless, CoreText; machine still loaded by a cargo build elsewhere, so p99 is noisy): wheel 3 rows median 1.01 ms (p99 1.82), wheel 20 rows 2.79 (7.35), drag the bar, new rows 5.33 (19.45), over 8.3 ms: 0 / 2 / 6 frames. This bench installs no performance monitor (it is headless, `NSH_FPS` is not read), so it cannot tell off from hidden; it only gives the engine thread's baseline. What the monitor adds on the engine thread is one `Option` check per wake-up and a record when on (nsh's own doc comment).

**What I could not do, and what is left for the user by hand**
- Drag the scroll bar: no way to synthesize pointer input here (no accessibility grant; the MCP tools run commands, they do not drag), so the 15 s drag and 10 s wheel of ticket 11 were not repeated for off vs hidden.
- By hand, with the command of ticket 11, once with no `NSH_FPS` and once with `NSH_FPS=hidden`: drag ~15 s, wheel ~10 s on `big-1000000.log`; read CPU time from Activity Monitor or `top -pid`, and for hidden the `nsh::fps` lines (the gaps over 33 ms and `over` are what matter). Compare drag runs on a quiet machine: the drag is engine-bound (50-80 % busy), where a monitor's cost could show.
- Windows Cloud PC (WARP, no GPU): not run. The cost of the timer and of the sampler there is unknown; the GPU sampling part is macOS-specific.

**Recommendation for ticket 04: do not run hidden by default.** Reason: ~3 % of a core at rest forever, for a 2 Hz timer nobody looks at, is a poor trade for a log viewer left open all day (battery, and on the Cloud PC every percent counts), while the scrolling cost is lost in noise but unproven for the drag. Better shape: monitor off by default; "Save diagnostics" (ticket 03) turns it on for a short window, or the user switches it on from Settings when something is slow (ticket 01). If ticket 04 still wants always-on frame times, ask nsh for a cheaper hidden mode (measure frames, but sample the process and GPU and log only on request or every 10 s), then measure idle again with the same method (60 s idle, CPU time) and keep it only if it falls under ~0.3 % of a core.
