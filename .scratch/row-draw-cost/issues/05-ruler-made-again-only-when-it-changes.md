# 05: The overview ruler is made again only when its marks change

**What to build:** Following a Live Log Space does not make the ruler again for each batch. Today `grid::ruler` is one `dynamic` over `stats` and `search.found`: every change makes up to 72 Error / Warn marks and 144 Match ticks again (`RULER_BUCKETS`, `MATCH_BUCKETS`), each an absolute view. A Live batch sets `stats` again (`live/mod.rs`, up to 10 a second) even when no bucket's marks changed, and a Search sets `found` for each keystroke.

- Make the marks again only when what they show changed: the Error / Warn marks from the buckets (which mark each bucket has), the Matches from `marks`, apart, so a Search does not make the Error / Warn marks again and a batch does not make the Matches again.
- Consider drawing the ruler as one canvas (nsh's canvas drawing, timed as `canvas` in diagnostics) instead of up to 216 views; measure both.

Parent: `.scratch/row-draw-cost/PRD.md`

**Blocked by:** None (can start immediately).

**Status:** resolved (branch claude/rdc-05-ruler-828be6)

- [x] A Live batch that changes no bucket's mark makes no ruler view again; a Search changes only the Match ticks.
- [x] The ruler looks the same (positions, colors, Match ticks over errors), and its marks still follow a theme change.
- [ ] Following a Live Log Space with `NSH_FPS=1`, before and after, in the Comments.

## Comments

- 2026-12-13: Done in 1c5827b on `claude/rdc-05-ruler-828be6` (not merged). `grid::ruler` is now a strip whose ground and edge follow the theme on their own, with two `dynamic` children. The Error / Warn marks come from a memo of each stretch's mark (0 none, 1 warn, 2 error), and the Match ticks from a memo of Search's `marks`, compared by value. So a Live batch that sets `stats` again with the same marks makes no ruler view, and a Search makes only the ticks. Positions, sizes and colors are the same as before (same constants, `relative` tops, ticks drawn after the marks so they lie over them). Each dynamic reads `pal::ERROR` / `WARN` / `RULER_MATCH`, so a theme change makes them again in the new colors. `probe::Counts` counts ruler builds and marks (`ruler_mark_builds`, `ruler_match_builds`, `ruler_marks`, `ruler_matches`).
- Tests: the new `tests/ruler_redraws.rs` follows a Live Log Space (FakeRemote). Its Search makes the ticks and no marks, three batches make neither, and a batch that adds an error makes the marks once (2 marks) and no ticks. With the old single `dynamic` put back, it fails (Search made the marks again 5 times). Also run and passing: `--lib` (251), `search`, `live_row_redraws`, `row_redraws`, `main_view_scroll`, `themes`.
- Views vs one canvas, measured with the new by-hand probe `tests/ruler_cost.rs` (`cargo test --features testing --test ruler_cost -- --ignored --nocapture`). It is headless, over a FakeRemote: 3000 lines with an error in every stretch (72 marks) and a Search with a Match in every stretch. It counts the engine thread's commits for 20 Live batches of 3 lines, then for 10 Searches that change the Matches. Three runs each; the machine was loaded (load average 65–140, other sessions building), so the ms numbers are noisy and the mount items are the firm number:
  - old (one dynamic): batches 59–62 ms in all, 33,745 mount items; Searches 225–476 ms, 140,179 mount items.
  - split views (kept): batches 23–42 ms, 9,210 mount items; Searches 153–220 ms, 136,321 mount items.
  - two canvases (marks, ticks): batches 22–26 ms, 9,210 mount items; Searches 149–161 ms, 132,923 mount items.
  Both fixes remove the ~1,200 mount items each batch spent making the ruler again. The canvas saves about 340 more mount items per Search, but its engine time is no different within the noise. It also has to draw again whenever the ruler's height changes: in the test, the Search bar opening made its marks again. The views place themselves by `relative` top and need no redraw. So I kept the views. Not measured: the main thread applying and drawing a canvas versus 144 small views (it matters on WARP).
- `NSH_FPS=1` before and after, following a Live Log Space in the real window: not run. This session has no Device to follow (Live needs an SSH server; sshd tests were off limits), and a window started from its shell does not reach the screen. Still to do by hand: follow a Live Log Space with Errors/Warnings spread over it and a Search open, `NSH_FPS=1`, on main and on this branch, and add the frame rates here. The last box stays open until then.

