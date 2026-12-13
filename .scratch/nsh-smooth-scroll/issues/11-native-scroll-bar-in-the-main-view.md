# 11: Dragging the Main View's bar holds the frame rate

**What to build:** Dragging the Main View's vertical bar over a large Log Space shows every display frame, with no hitch, as the wheel does. Both scrolls (down and sideways) stay as they are.

**Not the platform's bar** (first idea, dropped): the Main View's rows are a vertical list inside the sideways scroll view, as wide as the widest MESSAGE (up to ~28,000 pt). The list's own vertical bar would sit at the right edge of that width, off screen unless scrolled sideways to the end. nsh 0.8.1 has no list that scrolls both ways in one native scroll view. Also `kit::bars::install()` sets a theme for every view, and with a theme `ScrollbarSetting::Shown` is nsh's own bar anyway. The app's bar (`grid::bar`, the Zed look) is not what costs: the cost is the rows a drag lands on (below).

**Measured** (2026-12-13, real window, macOS, 60 Hz display, release build, `NSH_FPS=1 RUST_LOG=nsh::fps=info`, `big-1000000.log` 107 MB, 1,010,310 rows, the user dragging by hand ~15 s, then the wheel ~10 s; ms as mean/p50/p95/max per second):

| | fps | main thread per frame | gap between frames, max | engine commits/s | js / core per commit | mount items per commit | engine busy |
|---|---|---|---|---|---|---|---|
| drag the bar | 50-60 / 60 | 4.4-6.2 / p95 8.5-9.4 / max ~10-12 | 33-133 ms, most seconds | 77-99 | ~2 / ~6 | 550-640 | 50-80 % |
| wheel | 59 / 60 | 1.3-1.8 / p95 2.5-4.9 | 16.7 ms (none) | 60-108 | small / 1-3 | 50-240 | 10-18 % |

Reading:
- The main thread is not the problem: ~5 ms of a 16.7 ms frame, no frame over budget (`over 0%`).
- The engine is: each drag move binds a fresh screen and the overscan around it (~115 rows, ~600 mount items), ~8 ms of engine per commit, at ~90 commits a second (more than the display's 60 frames). The engine is 50-80 % busy, falls behind now and then, and the display misses frames: 1 to 10 a second, and gaps of 50-133 ms (a visible hitch) most seconds.
- On 1M rows a point of the bar's track is ~1,250 rows: every frame of a drag shows other rows. A drag of a large file is a flip of pages in any app; what can be smooth is that every frame comes on time.

**What would fix it, all in nsh (not the app):**
1. Bind fewer rows on a jump: only the viewport (~38 rows, a third of today), the overscan in later turns. nsh paces this for the runtime's (JS) lists (`take_paced_list_binds`), not for a Rust `virtual_list` (`nsh-core` `core/mod.rs` `let paced = !self.components.is_virtual_list(id);`). Ask: `ListLayout::paced(true)`, or `overscan(..)` (ticket 10's question).
2. At most one scroll per display frame while the thumb is dragged: `nsh_base::Scrollbar` calls `scroll_to` on every pointer move (`on_responder_move` → `drag_by`), so the engine binds rows for frames that never show (~90 commits/s on a 60 Hz display). Ask: coalesce the drag's `ScrollTo` to the display's rate (the latest position wins).

3. The thumb on the main thread while it is dragged: the thumb's place is a reactive `translate_y` (`nsh-base` `scrollbar.rs`, `holder` … `.translate_y(move || … ctl.position())`), so it reaches the screen in the same commit as the rows the drag binds, after the engine's ~8 ms. The thumb then trails the pointer by one to three frames, and further when moves queue up behind a slow commit. The bar's fade and slide are already native (`bind_opacity`, `bind_translate_x(&slide)`); its place is not. Ask: bind the thumb's place to an `AnimatedValue` (`bind_translate_y`) set on each drag move, so it follows the pointer even when the rows come a frame late.

Either one alone should bring the engine under the frame; both together leave room for the Windows Cloud PC (WARP).

Not done in the app on purpose (user's decision: no custom work to make scrolling smooth): no throttling of our own, no placeholder rows, no bar of our own other than the one already there.

Parent: `.scratch/nsh-smooth-scroll/PRD.md`

**Blocked by:** nsh (1. and/or 2. above)

**Status:** ready-for-human (send the two asks to nsh; then measure again with the command below)

- [ ] nsh has 1. or 2.; the app uses it (one line in `grid::grid` for 1.).
- [ ] Measured again as above: drag at 60/60 fps most seconds, no gap over 33 ms.
- [ ] Same on the Windows Cloud PC.
- [ ] Wheel no slower than above.

Command (macOS, from `crates/log_nsh`, after `cargo build --release`; the binary is under `target-dir` of `.cargo/config.toml`):

```sh
NSH_FPS=1 RUST_LOG=nsh::fps=info ~/.cargo-targets.noindex/log_nsh/release/log_nsh "$TMPDIR/log_nsh_frame_probe/big-1000000.log"
```

## Comments

- 2026-12-13: Written after the user found dragging the bar not smooth while the wheel is.
- 2026-12-13: The user first chose the platform's bars everywhere, then (on learning the vertical one would be off screen) kept both scrolls: the goal is performance, not native bars. Measured in the real window (table above): the main thread is fine, the engine's binds on each drag move are not. Nothing changed in the app.
- 2026-12-13: The user ran `cargo run` (dev profile) and found dragging still slow. Measured the dev build as above: the engine the same as release (js ~2, core ~6 ms a commit), but the **main thread 12-16 ms a frame (p95 ~24), 23-49 % of frames over budget, 37-46 fps**, against ~5 ms and 0 % in release. Cause: `[profile.dev.package."*"]` optimized the dependencies but kept their `debug_assertions`, and with them `objc2` checks the type encoding of every Objective-C message at run time (`msg_send_check`, `objc2` `runtime/message_receiver.rs`); a drag makes ~600 native views a frame. Fixed in `crates/log_nsh/Cargo.toml`: `debug-assertions = false` and `overflow-checks = false` for the dependencies (the app's own code keeps them). Measured again (dev, same drag by hand): main thread ~5.4 ms a frame, p95 ~8.6, 0 % over, 53-59 fps, as release. What is left is the engine (70-89 % busy, a gap of 50-216 ms now and then): nsh's, as above.
- 2026-12-13: The user, now on nsh 0.9.0, drags 10,000 rows and finds the thumb does not keep up with the pointer. Read nsh 0.9.0: nothing above has changed. A Rust `virtual_list` still binds unpaced (`nsh-core` `core/mod.rs` `let paced = !self.components.is_virtual_list(id);`), there is no `paced`/`overscan` option on the list, `OVERSCAN` is still one viewport each side (`core/list.rs`), and the bar still calls `scroll_to` on every pointer move (`drag_by`). 10,000 rows is no small file for a drag: 220,000 pt of rows (22 pt a row) on a ~670 pt travel is ~15 rows per point of the thumb, so a move of a few points goes past the ~32 rows on screen and binds a fresh screen and its overscan, as on 1M rows. New: ask 3. (the thumb's place goes through the engine with the rows, which is why it trails the pointer, not only why frames drop). Not measured again on 10,000 rows (the command above, on a 10,000-row file). Nothing changed in the app.
