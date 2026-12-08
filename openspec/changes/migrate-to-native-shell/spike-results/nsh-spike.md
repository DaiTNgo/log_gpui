# nsh spike results (tasks 1.1, 1.3 to 1.11)

Status: DRAFT measurements and DRAFT recommendation. The final ADR (task 1.12) is the user's decision and is not written here.

Spike: `spikes/nsh_grid` (own `[workspace]`, root build untouched, `src/` untouched). nsh 0.8.1, macOS (Apple silicon dev machine), `--release`. Data: generated 3,000,000-line log (`big3m.log`, in the scratchpad, git-ignored via `data/` symlink).

Reproduce: `cd spikes/nsh_grid && nsh test bench_b.test.tsx --release --trace 2>&1 | grep -aE '^(perf|MARK|WALL|✓|✗|error|    )' > run.txt; python3 bench/stats.py < run.txt`. Raw traces: `spikes/nsh_grid/bench/results/`.

## 0. Gate and baseline

Gate (design D1): p99 frame time <= 16.7 ms AND <= GPUI baseline + 10%, for scrollbar drag and held Page Down on 3M lines.
GPUI baseline: PENDING. Measured by a separate agent on another branch (`spike-results/baseline-gpui.md`). Not available to this spike, so the "+10%" half of the gate is NOT EVALUATED here.

## 1. Instrument caveat (read first)

- The only headless instrument is `nsh test --trace`, which prints per-turn `perf turn/commit/event js` lines. It measures engine-thread work (JS turn, Taffy layout, element-tree commit). It does NOT include native paint, GPU submit or vsync.
- So the headless numbers are a lower bound on frame time, not a frame time. Treat "p99 turn" as "p99 CPU cost of building the frame".
- The one real-window run (section 3.4) logs `nsh::fps` lines whose field format is undocumented (my guess for `frame a/b/c/d` is mean/p50/p95/max, UNCONFIRMED). Its numbers are indicative only.
- Test platform must be `macos` (default is a 390x844 phone). Viewport set to 1400x1000.
- "Scrollbar drag" is simulated as `scrollToOffset` jumps to random offsets across the 3M rows (150 steps, step = "jump"). "Held Page Down" is 150 steps of `scrollToOffset(offset + viewport height)`. The harness cannot drive the real scrollbar thumb or OS key repeat. NOT VERIFIED with real input devices.

## 2. Task 1.3: call cost TSX to Rust (headless, release)

| Call | Cost |
|---|---|
| empty JS function (control) | 0.02 us |
| `Bench.noop()` | 0.04 us |
| `Bench.echo(n)` | 0.05 us |
| `grid.len` getter | 0.14 us |
| `grid.text(i)` (string back) | 4.16 us |
| `grid.row(i)` (text + spans, `JsObject`) | 16.98 us |
| `grid.rows(i, 60)` (60 rows, 499 spans, 8118 chars) | 876 us |
| 60 x `grid.row(i)` | 1175 us |
| `grid.rows(i,60)` + read every span in JS | 852 us |

Native Rust only (no QuickJS, `cargo test --ignored native_rows_cost`): index of 3,000,001 lines in 57 ms (5.76 MB of index); `rows(60)` 45 us without terms, 66 us with highlight+search; `row(1)` 1.8 to 2.2 us.

Reading: a bare call is nearly free. The cost is object marshalling: 60 rows with spans is ~0.85 ms, of which ~0.8 ms is QuickJS object creation, versus ~0.05 ms of Rust work. One screen of rows via TSX costs ~1 ms of the 16.7 ms budget before any layout. Batching helps by ~25% only; `JsObject` (direct conversion, no JSON) is already the cheap path.

## 3. Tasks 1.4 and 1.5: grid on 3M lines

Both approaches render the same rows (verified: `verify.test.tsx`, same first/after-PgDn lines and same sample row text for (a) and (b)) with syntax tokens, Highlight and Search colors merged (`core.rs::render`).

(a) = TSX `<List>` with `each` = materialised array of 3M numbers, each cell calls `grid.row(i)` and builds nested colored `<Text>`.
(b) = Rust `#[component] LogGrid` using `virtual_list(count, |at| ...)`; rows built in Rust, no JS in the scroll path.

### 3.1 Headless per-step CPU (macos platform, 150 steps per phase)

"turn" = one engine turn; one step can involve several turns. "sum turns/step" is the total engine time a single step needed before the UI settled, the closest headless proxy for frame cost.

(a) TSX List:

| Phase | turns per step | turn p99 | sum turns/step p50 / p99 / max |
|---|---|---|---|
| Page Down | ~24 | 3.1 ms | 36.6 / 45.7 / 46.1 ms |
| jump (scrollbar drag) | ~33 | 9.4 ms | 47.5 / 89.6 / 91.2 ms |
| Page Down + terms | ~24 | 3.3 ms | 41.0 / 53.6 / 56.2 ms |
| jump + terms | ~41 | 10.4 ms | 82.9 / 98.1 / 99.3 ms |

(b) Rust LogGrid:

| Phase | turns per step | turn p99 | sum turns/step p50 / p99 / max |
|---|---|---|---|
| Page Down | 1 | 1.74 ms | 1.46 / 1.74 / 1.84 ms |
| jump (scrollbar drag) | 1 | 5.20 ms | 4.44 / 5.20 / 9.92 ms |
| Page Down + terms | 1 | 2.04 ms | 1.80 / 2.04 / 2.05 ms |
| jump + terms | 1 | 5.91 ms | 5.44 / 5.91 / 6.04 ms |

Call cost of an unrelated event (`Bench.noop` press) is ~0.3 ms wall for both: input dispatch is not the bottleneck.

Reading:
- (a) does not meet the 16.7 ms budget under this metric: ~37 ms CPU to settle one Page Down, ~90 ms on a jump (it rebuilds ~150 JS-built rows in several passes, plus a 3M-element `each` array that must be materialised at start; its build time and memory were shown in the app's info line but not recorded). TSX `<List>` with per-row Rust calls is NOT a viable grid for 3M lines.
- (b) has one turn per step, p99 1.7 ms scrolling and 5.2 to 5.9 ms on a long jump. These are CPU-only numbers; paint is extra (3.4).

### 3.2 Index and memory
Rust Line Index shim (the repo's `src/index/{handles,line_index,source}.rs` included by `#[path]`, no copy): 3M lines indexed in 57 ms natively (8 MB chunked memchr). Index memory 5.76 MB. In the TSX path the 3M-number `each` array is an extra cost (not recorded) that approach (b) avoids entirely.

### 3.3 Correctness
Row text and colors match between (a) and (b) in `verify.test.tsx` (2/2 pass). Search regex: NOT VERIFIED (only plain-term Search/Highlight tested).

### 3.4 Real AppKit host (`nsh test --target macos --fps -v`, window on this machine)
`real.test.tsx`: 40 Page Down + 40 jump steps. Aggregated over the per-second `nsh::fps` lines (53 lines).

| | seconds sampled | max `frame` value seen | max core avg | max js avg | note |
|---|---|---|---|---|---|
| (b) LogGrid | 14 | 12.3 ms | 13.1 ms (peak 15.3) | 7.5 ms | `fps` dropped to 5 to 6/120 while the harness was issuing jumps |
| (a) TSX List | 37 | 15.7 ms | 0.7 ms (peak 5.0) | 1.5 ms (peak 10.7) | `fps` 66 to 80/120 |

CAUTION: these are contradictory to section 3.1 and should not be used to rank the approaches. The field meaning is undocumented, the harness's step cadence differs between the two runs (a took 39 s, b 16.6 s, a's steps being slow means it receives far fewer frames per second of wall time), and `fps` of a low-rate, bursty workload is not a smooth-scroll measure. (b) showing core avg ~13 ms during jumps is plausible native paint + layout of a 3M-row list on a jump and is the number to investigate next. I did NOT get a clean real-window p99 for drag or held key. Status: INCONCLUSIVE, NOT VERIFIED.

## 4. Task 1.6: resizable column and horizontal scroll
`columns.test.tsx` passes. Gutter drag handle via responder events (View has only onPanStart/onPanEnd, no live pan, so live resize uses `onResponderMove`): dragging the handle 60 pt moved the gutter from 72 to 132 pt. Horizontal `<Scroll>` sized by the longest line (3055 bytes, content width 22068 pt at 1400 viewport): scrolled 1500 pt, grid layout x = -1500. Works. The longest-line width comes from `Grid.longest()` in Rust, so it is O(index) and not O(visible). Native column resize inside the Rust `LogGrid` (b) is NOT implemented: `gutter` and `width` are props, the header would sit in TSX.

## 5. Task 1.7: Time Histogram 2000 bins as Canvas
`histogram.test.tsx` passes. 2000 bins computed in Rust in 202 ms from 3M lines (reads through the Line Index, parses `HH:MM:SS.mmm`). Hover returns `e.position.x` (bin 1000), drag-select via responder events produced 1000..1500 selection. A drag of 43 simulated moves caused 43 Canvas draws. Per-draw cost not measured separately. Works headless.

## 6. Task 1.8: shortcuts, focus, Page Down, IME
`keys.test.tsx` passes. Application-menu shortcuts (`mod+f`, `mod+1`, `mod+down`) fire from anywhere including while the Input is focused; focus moves between Input and grid View; simulated composition (`app.compose("tiê")` then commit) produced "tiếng việt" in the Input query.
NOT VERIFIED:
- Real macOS IME (Vietnamese Telex, CJK candidate window). The harness only simulates `onCompositionChange`.
- Key to `onKeyDown` on a focusable View: `keyboard.press("pagedown")` did not reach the grid View's onKeyDown in the harness; not known whether this is a harness limit or a real gap. Page Down currently works only via a menu shortcut or a button. Real key repeat: NOT VERIFIED.

## 7. Task 1.9: Indexing, progress, async, russh
`async.test.tsx` passes. `Indexer.index(path)` runs in `blocking` with mpsc progress; `Indexer.progress()` returns a `Signal<u32>` that TSX sees as an Accessor and updated about every 480k lines (states 0, 483512, 967266, ...). Returned Promises settle. A `russh::client::connect` loopback handshake ran inside nsh's own tokio runtime and returned `SSH-2.0-russh_0.65.1`.
Findings:
- russh with default features did not resolve in the nsh-generated workspace: `rsa` conflicts with `quickjs-jit-stdlib` (`rsa ^0.10.0-rc.19`). Tried =0.65.1 to 0.65.4 and 0.66.1, removing lockfiles, no luck. Fix: `default-features=false, features=["flate2","aws-lc-rs"]`. COST: no RSA keys/signatures (ssh-rsa, rsa-sha2). Remote hosts that only offer RSA host/user keys would not work. That is a real regression versus the current app unless a compatible rsa is found. Must be decided before migration.
- Only a loopback handshake was run, not auth, channels, or the app's real SSH code.
- `pick_log()` (file dialog replacement, `pick_paths(OpenDialog::files())`) compiles; the dialog was NOT RUN (needs a GUI). NOT VERIFIED.

## 8. Task 1.10: embedding a TSX bundle in the current GPUI Kit window
`gpui_embed/` is a resolution-only probe. Outcome: the app uses gpui-pre =0.3.11 through gpui-kit 0.9.0; nsh-platform-gpui 0.8.1 pulls gpui-fast 0.1.19/0.1.20 and no gpui-pre. Two distinct GPUI forks in one binary do not unify (type mismatch, duplicate native symbols likely). gpui-kit 0.12.0 has a `gpui-fast` feature, so the embed is only plausible after moving the app to gpui-kit 0.12 with `gpui-fast`. The `AppView` embed was NOT compiled or run. NOT VERIFIED. Treat embedding as "needs a GPUI-fork migration first", not as a free gradual path.

## 9. Task 1.11: check, test, package, CI
- `nsh check`: passes (needs `"entry"` in nsh.json since the template App.tsx was removed).
- `nsh test --release`: all spike tests pass (verify, callcost, histogram, columns, keys, async, bench a/b, real).
- `nsh package --target macos -o <dir>`: produced `nsh_grid.app` locally (note: `nsh package --release` is not a valid flag).
- Windows packaging and CI: NOT VERIFIED. `ci/nsh-spike.yml.example` is a draft only, never run.
- Cargo: stock cargo works; the huacnlee/cargo fork is only recommended, not required.

## 10. Answers to the Open Questions (design.md)

| Question | Answer | Status |
|---|---|---|
| Call cost TSX to Rust | Bare call 0.04 to 0.14 us; one row with spans 17 us; 60 rows with spans ~0.85 to 1.2 ms. Cost is QuickJS object creation, not Rust work (~45 us). | Verified (headless) |
| Copy semantics | `#[derive(JsObject)]` converts to QuickJS objects directly (no JSON) but copies per call; strings are copied. Class instances are `Rc<RefCell>`, engine-thread only, live until GC or `dispose()`. Large data stays in Rust behind an id (`u32` into a registry) or a class instance; rows cross as copies. | Verified by use |
| Fork of huacnlee/cargo needed | No. Stock cargo built the spike and the nsh workspace. | Verified |
| nshm crate versions | nsh-core/nsh-base 0.8.1 (the docs' 0.1 is stale; use the version `nsh init` writes). | Verified |
| nsh-platform-gpui vs gpui-pre | MISMATCH: nsh uses gpui-fast 0.1.19/0.1.20; app uses gpui-pre =0.3.11 via gpui-kit 0.9.0. | Verified by resolution only; embed NOT compiled |
| rfd replacement | `pick_paths(OpenDialog::files())` for pickers, `onFileDrop` for drag-and-drop. | Compile-only; dialog NOT RUN |
| tokio/russh runtime | nsh's own tokio runs async fns and a russh handshake. russh needs `rsa` feature dropped (loses RSA keys). | Verified (loopback handshake only) |
| Text selection in list | The `selectable()` View and `.on_selection_change()` exist in the Rust API; not exercised. Per-row selection inside a virtual list, cross-row selection, copy: NOT VERIFIED. | NOT VERIFIED |
| Theme | Not examined. | NOT EXAMINED |

## 11. NOT VERIFIED summary

- GPUI baseline and the "+10%" half of the gate (separate agent).
- Native paint cost and clean real-window p99 for drag and held key (section 3.4 inconclusive; `nsh::fps` field format undocumented).
- Real scrollbar thumb drag and OS key repeat (harness simulates both).
- Real IME (Telex, CJK) and Key to `onKeyDown`.
- Windows build, packaging, CI.
- Embedding a TSX bundle in the GPUI Kit window (resolution only).
- `pick_paths` dialog, drag-drop of files.
- Text selection across rows in a virtual list; copy.
- Search regex, large-scale Highlight rule sets.
- Full SSH (auth, channels, RSA key loss impact), live tail.
- Theme integration.
- Memory/RSS of the whole process at 3M lines (only index memory 5.76 MB measured).

## 12. DRAFT recommendation against the D1 gate

DRAFT, not a decision.

- Approach (a) TSX `<List>` with per-row Rust calls: NO-GO. ~37 ms (Page Down) to ~90 ms (jump) of engine CPU per step before paint, 2 to 5x over the 16.7 ms gate.
- Approach (b) Rust `LogGrid` + `virtual_list`: headless CPU ~1.5 ms per Page Down step and ~5 ms per jump (p99 1.7 and 5.2 ms), well inside 16.7 ms. This is the only candidate that can pass.
- Conditional GO on (b), pending:
  1. The GPUI baseline (to evaluate "<= +10%").
  2. A clean real-window frame-time measurement including paint. The single real-host run showed core avg up to ~13 ms (peak 15.3) for (b) during jumps, close to the gate and not understood; this is the main risk and could flip the result.
  3. Decision on the russh `rsa` conflict (loss of RSA keys).
  4. The GPUI fork mismatch makes gradual embedding (task 1.10) not free; the migration must be a full cut-over or first move the app to gpui-kit 0.12 `gpui-fast`.
  5. Real IME, key-to-`onKeyDown`, text selection in the grid, and Windows CI must be verified before committing.
- Net: the migration is feasible only if the grid is written in Rust (b), which means the log grid remains Rust UI code anyway; the TSX shell then covers chrome, histogram, search and settings.
