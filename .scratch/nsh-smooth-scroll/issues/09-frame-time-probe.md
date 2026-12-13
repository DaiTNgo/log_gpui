# 09: Frame times in the real window

**What to build:** We know whether scrolling holds 120 fps, with numbers. Nothing in this review measured a frame: only open time and row reads.

- A probe (an env switch or a bench in `crates/log_nsh/bench/`) that scrolls a large Log Space by wheel steps and by dragging the bar, and reports frame times (median, p99, frames over 8.3 ms): build of the rows, layout, text shaping.
- Run it on macOS, and on the Windows 11 Cloud PC without a GPU (WARP), which is where the app is used.
- From the numbers: is the cost in the app's rows (many text spans per MESSAGE with Syntax Color, a `format!` test id per cell) or in nsh.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** 01

**Status:** needs-triage

- [x] A command prints frame times for a scripted scroll of a 1M-row file.
- [ ] Numbers for macOS and for the Cloud PC are in this ticket. (macOS in; Cloud PC: the user runs the command below.)
- [x] Follow-up tickets for what the numbers show.

## Comments

- 2026-12-13: Not started. Type: research.
- 2026-12-13: Probe built and run on macOS. Left open: the Cloud PC numbers are missing (only the user can run there).

  **The probe:** `crates/log_nsh/bench/frame_probe.rs`, from `crates/log_nsh` after `./bench/make-qjs-patch.sh`: `cargo bench --bench frame_probe` (optimized, `bench` profile = release). Headless (`nsh-testing`), no window. It writes a 1M-row file (113 MB, `LOG_PROBE_LINES` to change; kept in the temp folder `log_nsh_frame_probe/` for the next run), opens it as the command line does (1600x1000), then: 400 wheel steps of 3 rows, 300 of 20 rows (a step every 8 ms), and the vertical bar dragged down its whole track and back (10 pt per display frame). Text goes through the platform's engine (CoreText / DirectWrite, timed by a wrapper), not the estimate tests use. A frame = one commit of the engine (nsh's own `nsh::perf` trace line), split into **rows** (the Main View's row closure: block cache read, `parsed_row`, Syntax Color spans, test ids; timed by `log_nsh::probe`, a relaxed load when off), **text** (the text engine) and **layout** (the rest of the commit: nsh rendering the views, Taffy, diff).

  **macOS (Apple M4 Pro, `bench` profile), ms of the engine thread per frame:**

  | phase | frames | median | p99 | max | > 8.3 ms | rows med/p99 | text med/p99 | layout med/p99 | rows built/frame | mount items |
  |---|---|---|---|---|---|---|---|---|---|---|
  | wheel 3 rows | 401 | 0.42 | 0.99 | 1.26 | 0 | 0.06/0.67 | 0.08/0.14 | 0.28/0.38 | 3 | 38 |
  | wheel 20 rows | 302 | 1.58 | 4.57 | 11.38 | 2 | 0.28/1.14 | 0.33/0.92 | 0.95/2.95 | 20 | 251 |
  | drag the bar (all) | 170 | 0.08 | 9.50 | 10.22 | 21 | 0.00/2.90 | 0.00/1.77 | 0.08/5.19 | 57 | 705 |
  | drag, frames with new rows | 84 | **7.83** | 9.54 | 10.22 | **21 (25%)** | 2.32/3.04 | 1.54/1.89 | 4.10/5.23 | 115 | 1427 |

  (A second run gave the same picture: wheel 3 rows median 0.40 / p99 1.06 / 0 over; wheel 20 rows 1.56 / 2.36 / 1 over; drag p99 9.29, 19 over.)

  **Reading:** the wheel holds 120 fps on the engine thread with a wide margin (a 3-row step binds 3 rows, < 0.5 ms). Dragging the bar does not: every move lands on rows never read, and nsh binds the viewport **and one viewport of overscan on each side** in the same commit (~115 rows for ~38 on screen, 12 mount items a row), 7.8 ms median, a quarter of the frames over 8.3 ms, before the main thread draws anything. Where that goes: ~30% the app's rows (mostly reading ~3 cold blocks of 64 rows, ~0.95 ms each per the PRD), ~20% text shaping (Syntax Color spans), ~50% nsh (render, layout, diff of ~1400 items). So the answer to "app rows or nsh": on a jump, both, nsh's part the larger, driven by the number of rows bound (overscan) and views per row. Follow-up: ticket 10.

  **Not measured / caveats:** the main thread (applying the batch, creating native views, drawing) is not in a headless run; nsh's own notes put it near 0.2 ms a new native view on macOS, so on a jump it is likely larger than the engine's part, and on WARP (CPU rasterization) more so. The app's own font (IBM Plex Sans) is not registered headless ("not available; using the system font"), so text is shaped with the system font. Frames are engine commits, not display refreshes (no vsync headless). The bench was not compiled on Windows here (it uses `nsh_platform_windows::DWriteTextEngine` there).

  **Cloud PC (open, for the user)**, in Git Bash from `crates/log_nsh`:

  ```sh
  ./bench/make-qjs-patch.sh
  cargo bench --bench frame_probe
  ```

  Then, for what the headless run cannot see (the main thread and WARP's drawing), the real window with nsh's monitor, scrolling by hand (wheel, then dragging the bar) on the file the probe wrote (`%TEMP%\log_nsh_frame_probe\big-1000000.log`), in PowerShell:

  ```powershell
  $env:NSH_FPS = "1"; $env:RUST_LOG = "nsh::fps=info"
  cargo run --release -- "$env:TEMP\log_nsh_frame_probe\big-1000000.log"
  ```

  Paste both outputs (the probe's table, and a few `nsh::fps` lines while wheeling and while dragging) here.
