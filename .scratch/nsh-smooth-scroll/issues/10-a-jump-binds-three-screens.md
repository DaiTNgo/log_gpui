# 10: A jump of the scroll bar binds three screens of rows in one frame

**What to build:** Dragging the Main View's vertical bar over a large Log Space holds 120 fps. Measured by ticket 09 (`cargo bench --bench frame_probe`, macOS, Apple M4 Pro, 1M rows): every move of the bar lands on rows never read, and the frame binds ~115 rows (the ~38 on screen and one screen of overscan on each side, nsh's `OVERSCAN = 1.0` in `nsh-core` `core/list.rs`), ~1400 mount items: **7.8 ms median on the engine thread alone, 25% of those frames over 8.3 ms**, before the main thread makes and draws the views. Split: rows (the app) 2.3 ms, text shaping 1.5 ms, nsh render/layout/diff 4.1 ms. The wheel is fine (a 3-row step: 0.4 ms median, 1 ms p99).

- Bind fewer rows in the frame of a jump: only what shows now, the overscan in later frames (nsh paces overscan binds for JS lists, `take_paced_list_binds`; find out whether a Rust `virtual_list` can be paced, or ask nsh for it / a smaller overscan while the bar is dragged).
- Cheaper rows: ~12 mount items a row (cells, gutter, Syntax Color spans, a `format!` test id per cell); a jump reads ~3 cold blocks of 64 rows (~0.95 ms each), most of the rows' 2.3 ms.
- Measure again with the probe; and with `NSH_FPS=1` in the real window for the main thread (ticket 09's command).

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** needs-triage

- [ ] `frame_probe`'s "drag, frames with new rows": p99 under 8.3 ms on macOS.
- [ ] The wheel phases no slower than ticket 09's numbers.

## Comments

- 2026-12-13: Written from ticket 09's numbers (macOS only; the Cloud PC's may change the order of the costs).
