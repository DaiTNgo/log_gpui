# nsh pure Rust spike results

Status: DRAFT measurements and DRAFT go/no-go. The final ADR is the user's decision and is not written here.

Spike: `spikes/nsh_grid_rust` (own `[workspace]`, root build untouched, `src/` untouched; repo files are included by `#[path]`). Created with `nsh init --template rust`. nsh CLI 0.8.1 (98b97b1); crates `nsh-core`, `nsh-base`, `nsh-platform-macos` 0.8.1 (`nsh-testing`, `nsh-engine` 0.8.1 as dev-dependencies); rustc/cargo 1.99.1 (stock cargo). Apple M4 Pro class machine, macOS, `--release`. Data: the generated 3,000,001-line `big3m.log` (symlinked at `data/big3m.log`, git-ignored).

The app (`src/lib.rs`, about 400 lines): `virtual_list` of 3M rows (gutter + nested colored `text` spans from Syntax Color, one Highlight, one Search, through the first spike's `GridCore` over the repo's Line Index), a 2000-bin histogram `canvas` with hover and drag-select, a search `input`, app-wide shortcuts, async indexing with progress signal, a russh probe. `src/bench.rs` is an in-app frame driver for a real window; `bench/` has the stats scripts and raw outputs (`bench/results/`).

Reproduce:

```sh
cd spikes/nsh_grid_rust
./bench/make-qjs-patch.sh                      # FIRST: see item 5
ln -s <path>/big3m.log data/big3m.log          # data/ is git-ignored
export NSH_GRID_FILE=$PWD/data/big3m.log
nsh test bench.test.tsx --release --trace 2>&1 | grep -aE '^(perf|MARK|WALL|✓|✗|error|    )' > run.txt; python3 bench/stats.py < run.txt   # headless
cargo build --release
NSH_GRID_WINDOW=1200x800 NSH_GRID_BENCH=1 NSH_GRID_BENCH_QUIT=1 NSH_FPS=hidden RUST_LOG=nsh::fps=info,warn ./target/release/nsh-app-nsh-grid-rust   # REAL window, prints BENCH lines
python3 bench/fps.py < output                  # the per-second nsh::fps lines as a table
rtk proxy cargo test --release --test headless --no-fail-fast -- --test-threads=1   # item 3, 4, 5 checks (rtk: see memory note)
nsh test real.test.tsx --release --target macos --fps -v    # the first spike's real-window method
nsh test real_keys.test.tsx --release --target macos -v     # keys in a real window
```

## 0. Gate, baseline and what "frame time" means here

Gate (design D1): p99 frame time <= 16.7 ms AND <= GPUI baseline + 10%; keyboard and IME work; builds on CI.

GPUI baseline (`spike-results/baseline-gpui.md` on branch `worktree-agent-afad5f5deed4632f2`): headless `TestAppContext`, 3M lines, viewport ~14 rows of 24 px, simulated drag p50 7.5 to 7.9 ms, p99 25 to 62 ms; Page Down p50 ~2.5 ms, p99 13 to 45 ms. No GPU, no vsync, simulated input. A real-window GPUI baseline does NOT exist, so a same-method comparison for real-window numbers is NOT AVAILABLE.

Instruments (all three used):

1. Headless `nsh test --trace` (`perf turn:` lines): the engine thread's work per step (row building by the app, Taffy layout, element-tree commit). No native paint, no GPU. Closest in scope to the GPUI headless number (which includes scene building but no GPU), but not identical.
2. In-app frame driver in a REAL AppKit window (`NSH_GRID_BENCH=1`): once per display frame it scrolls (Page Down held at its worst, one step per frame; or a jump to a pseudo-random offset per frame, which is what a scrollbar drag does) and records the gap between display frames (`request_animation_frame` timestamps). The gap is the frame time the user sees: it equals the refresh period while the app keeps up and grows when it does not. It includes everything (engine, main thread, Core Animation). Quantised: 8.33 ms at 120 Hz, 16.67 ms at 60 Hz.
3. nsh's own performance monitor, `nsh::fps` log lines (`NSH_FPS=...`). The docs site does not describe it, but its doc comment in `nsh-platform-macos/src/fps.rs` does (this resolves the open question of the first spike): `fps shown/display-rate`, `frame` = main-thread time per shown frame (applying batches, Core Animation commit, animation, input), `gap` = gap between shown frames, `js` = the app's own code per commit (for a Rust app: my row-building closures), `core` = the core's work per commit (apply, render, text, layout, diff), `canvas` = canvas drawing on the main thread; every group is `mean/p50/p95/max` in ms over the last window. So the earlier "frame a/b/c/d" is mean/p50/p95/max, as guessed.

Caveats common to all real-window numbers: the harness cannot drive the real scrollbar thumb or OS key repeat (simulated per-frame steps); the display refresh rate changed between runs on its own (macOS variable refresh: some runs ran at 120 Hz, runs 2 and 3 of config A at 60 Hz), so the quantum differs per run; the machine was not idle-controlled. Hence the tail (p99) varies and is reported per run, not averaged.

## 1. Docs findings: API facts and gaps

The nsh.dev site has no pages for `virtual_list`, the Rust canvas, text input/IME, keyboard/focus/shortcuts, or Rust async. `/docs/rust` (components, signals, `spawn`/`blocking`/`background`, testing, packaging) and `/docs/testing-and-trace` are thin for these; `/llms.txt` lists the pages and every page is also served as `.md`. I read the crate sources in `~/.cargo/registry` (doc comments there are detailed) for exact signatures. Facts, each used in the spike unless marked:

| Area | Fact |
|---|---|
| Elements | `view()`, `text()`, `input()`, `canvas()`, `virtual_list()`, `scroll()`, `dynamic()`; builder methods (`.flex_row()`, `.h(px())`, `.on_press()`, `.test_id()`, `.element_ref()`); event closures take `&Event` (not `Event`). Signals need `PartialEq` (an `Arc<GridCore>` needs a newtype with `ptr_eq`). |
| virtual_list | `virtual_list(count, \|at\| row)`; `count` may be a closure/signal; rows recycled, built in Rust inside the commit (no JS). `.estimated_item_size()`, `.header()/.footer()/.empty()`, `.keys()`, `.horizontal()` (rows side by side, NOT horizontal scroll of the content), `scroll_to_offset/scroll_to_index/scroll_to_end` on an `ElementRef`, `on_scroll(&ScrollEvent{offset, content_size, size})`. Scroll offsets are `f32` (see the precision note in section 2). |
| Rich-text rows | Nested `text("").child(text("x").text_color(..))` works (one element per span). Cost grows with spans; see section 2. |
| Canvas | `canvas(move \|\| Painter::new().fill_color(..).fill_rect(x,y,w,h)...)`: HTML-canvas style recording, redraws when signals it read change; `on_layout` gives its size; `on_mouse_move/_leave`, `on_responder_*` + `claim_touches(TouchClaim::on_start())` for drag (the claim is required, or the responder events never fire); `Painter::node` adds accessible/testable nodes. |
| Input / IME | `input()` with `on_change(&str)`, `on_submit`, `on_composition_change(&Composition{composing,text})`, `on_focus/on_blur`, `on_selection_change`, `on_paste`, `auto_focus`, `.element_ref().focus()`, `set_selection`, `insert_text`. The macOS input is a native `NSTextView`/`NSTextField` that forwards `setMarkedText`/`NSTextInputClient` (source: `nsh-platform-macos/src/text_input.rs`). |
| Keyboard | `on_key(keystroke, handler)` / `on_key_with(keystroke, KeyOptions{scope, when, repeat, pass_through, over_focused})`: keystrokes are `mod+f`, `cmd+f`, joined with `+` (NOT `-`; a wrong string panics the component). `mod` = Command on macOS. `When::Auto` (default) does not fire while a text input has the focus if the key is one the input uses (`mod+down` is a caret key): use `When::Always`. `focusable(true)` + `on_key_down(&KeyEvent{key, code, modifiers, repeat})` for raw keys on a view. |
| Global (OS-wide) shortcuts | `global_shortcut.rs` exists in `nsh-platform-macos`; NOT exercised. |
| Async | `spawn(async)` runs on the engine thread (can write signals); `blocking(f)` / `background(fut)` run on nsh's tokio (they return `JoinHandle`); signals are engine-thread only, so a worker thread sends progress through an mpsc channel read by a `spawn`ed task. `set_timeout`, `set_interval`, `request_animation_frame`, `timer`, `run_on_main_thread`. |
| Windows/menus/dialogs | `desktop::window().id().content()`, `.menu(items)` and `MenuItem` (NSMenu in `chrome.rs`), `on_context_menu`, `Menu.popup` (nsh_base), `pick_paths(OpenDialog::files())` (NSOpenPanel), `on_file_drop` (registered with `registerForDraggedTypes` in `file_drop.rs`), `title_bar`, tray. None exercised in this spike. |
| Testing | `nsh-testing` `Headless::start(EngineConfig::new(Root::of::<App>()))` with `press`, `press_key`, `type_text`, `compose`, `hover`, `drag`, `wheel`, `right_click`, `drop_files`, `on_pick_paths`, `wait`; `screen().texts()`. `EngineConfig.environment` must be set to a desktop (`Os::MacOs`, `Idiom::Desktop`) for hover and keys. `nsh test` runs `cargo test` of the crate plus TSX tests that `open(".")` the Rust root. |
| Packaging | `nsh package --target macos` -> `.app`; `cargo run`/`cargo build` run the same root with the platform crate directly (`src/main.rs`). |

Gaps against what the log viewer needs (status in this spike):

| Need | Status |
|---|---|
| Rich-text rows with colored spans | Works (section 2); cost per row is element count; a canvas/shader row renderer would be the escape hatch (not tried). |
| Column resize | No ready widget in the grid; `nsh_base::resizable` exists for panels. A header drag handle with responder events was shown to work in the first spike's TSX build. NOT built or verified in Rust. |
| Horizontal scroll by widest line | `virtual_list` has no horizontal content scroll; the first spike wrapped it in a horizontal `scroll()` with width from the Line Index's longest line (worked in TSX, 22k pt wide). NOT re-tested in Rust. |
| Text selection across rows | `selectable(true)` on a view and `on_selection_change` exist; rows are recycled cells, so a selection spanning rows that scroll away is doubtful. NOT VERIFIED (a probable gap). |
| Context menus / native menus / file dialog / file drop | APIs exist (table above); NOT exercised. |
| Timers | `set_timeout`, `set_interval`, `request_animation_frame` work (the bench uses them). |
| Documentation | Missing for most of the above; expect to read crate source. |

## 2. Task: log grid on 3,000,000 lines (items 2)

Correctness: `nsh test App.test.tsx` (2 tests) and `tests/headless.rs`: the file indexes (`lines=3000001`), Page Down and jump show the right rows (row 12307.. after the first jump, same offset as the first spike), "End" (`scroll_to_end`) shows rows 2999885..3000001 contiguous, last row 3000001. Highlight + Search colors come from the repo's Text Highlight code (visual check of colors: NOT VERIFIED; headless only proves the text). Regex Search: NOT VERIFIED (plain terms only, as in the first spike).

f32 scroll precision: content height is 3M x 18 = 54M points; `f32` integers are exact only to 16.7M, spacing at 54M is 4 points. Rows were contiguous and the last row reachable, but whether rows near the end of a 3M file are pixel-aligned (no 1 to 3 px jitter/overlap) is NOT VERIFIED visually. Worth a screenshot check before relying on 3M rows in one list.

### 2.1 Headless engine CPU per step (instrument 1)

`nsh test bench.test.tsx --release --trace`, macos platform, viewport 1400x1000, 150 steps per phase, grid 700 pt tall (about 39 visible rows), 18 pt rows. "Sum turns/step" = engine time one press needed.

| Phase | p50 | p95 | p99 | max (ms) |
|---|---|---|---|---|
| Page Down | 1.137 | 1.260 | 1.352 | 1.399 |
| jump (scrollbar-drag proxy) | 3.385 | 3.507 | 3.543 | 3.565 |
| Page Down + Highlight + Search | 1.399 | 1.544 | 1.636 | 1.639 |
| jump + Highlight + Search | 4.140 | 4.306 | 4.374 | 4.612 |
| Noop press (wall) | 0.243 | 0.260 | 0.273 | 0.290 |

Matched to the GPUI baseline's geometry (`NSH_GRID_H=341 NSH_ROW_H=24`, about 14 rows):

| Phase | p50 | p95 | p99 | max (ms) |
|---|---|---|---|---|
| Page Down | 0.448 | 0.615 | 0.699 | 0.701 |
| jump | 1.296 | 1.399 | 1.572 | 2.251 |
| Page Down + terms | 0.528 | 0.586 | 0.666 | 0.674 |
| jump + terms | 1.572 | 1.658 | 1.784 | 1.800 |

Against the GPUI headless baseline: Page Down p50 0.45 ms vs 2.5 ms, p99 0.70 ms vs 13 to 45 ms; jump p50 1.3 ms vs 7.5 to 7.9 ms, p99 1.6 ms vs 25 to 62 ms. nsh is lower by 3 to 6x at p50 and by an order of magnitude at p99, but the scopes differ (GPUI headless includes scene building and its "frame" also drains disk reads; nsh headless excludes native paint, GPU and the file read happens inside the row closure here). Treat it as "no sign of being slower", not as a precise ratio. Versus the first spike's TSX + Rust `LogGrid` (same rows, same machine, earlier): p99 1.74/5.20/2.04/5.91 ms then, 1.35/3.54/1.64/4.37 ms now (the TSX layer removed, same row code).

### 2.2 REAL window, frame gaps (instrument 2), sustained per-frame stepping

299 frames per phase, one scroll step per display frame, Highlight "took" + Search "error" in the `_terms` phases. Columns: gap p50 / p95 / p99 / max in ms.

Config A: grid 700 pt, 18 pt rows (about 39 visible rows).

| Run (display) | Page Down | jump | Page Down + terms | jump + terms |
|---|---|---|---|---|
| 1 (480x640 window, 120 Hz) | 8.33 / 8.41 / **9.81** / 23.03 | 9.37 / 14.96 / **15.50** / 27.61 | 8.33 / 8.41 / **8.43** / 8.60 | 8.89 / 14.75 / **14.96** / 15.03 |
| 2 (1200x800, 60 Hz) | 16.67 / 16.72 / **16.75** / 16.78 | 16.67 / 16.70 / **16.74** / 17.21 | 16.66 / 16.79 / **24.97** / 25.14 | 16.67 / 16.75 / **24.71** / 24.81 |
| 3 (1200x800, mostly 60 Hz) | 16.67 / 16.72 / **16.75** / 16.78 | 16.67 / 16.75 / **19.87** / 26.22 | 16.67 / 16.74 / **16.82** / 19.39 | 16.59 / 16.75 / **19.44** / 43.76 |
| 4 (1200x800, 120 Hz, +histogram phase) | 8.33 / 8.36 / **8.41** / 16.66 | 9.55 / 14.95 / **15.14** / 16.25 | 8.33 / 8.37 / **8.43** / 8.54 | 8.83 / 14.61 / **14.86** / 14.94 |
| 5 packaged `.app` (1200x800, 120 Hz) | 8.33 / 8.39 / **8.45** / 16.79 | 9.33 / 14.89 / **15.22** / 15.40 | 8.33 / 8.37 / **8.41** / 8.43 | 9.61 / 14.88 / **15.31** / 16.65 |

Config B: matched to the GPUI baseline (grid 341 pt, 24 pt rows, window 1400x900, 120 Hz).

| Run | Page Down | jump | Page Down + terms | jump + terms |
|---|---|---|---|---|
| 1 | 8.33 / 8.42 / **10.37** / 25.04 | 8.33 / 8.43 / **20.59** / 37.77 | 8.33 / 8.96 / **11.20** / 21.36 | 8.33 / 8.37 / **8.39** / 21.33 |
| 2 | 8.33 / 8.42 / **10.69** / 12.47 | 8.33 / 8.38 / **8.66** / 11.33 | 8.33 / 8.36 / **8.37** / 8.40 | 8.33 / 8.36 / **8.38** / 8.55 |
| 3 | 8.33 / 8.36 / **8.40** / 16.66 | 8.33 / 8.36 / **8.38** / 8.40 | 8.33 / 8.36 / **8.37** / 8.43 | 8.33 / 8.36 / **8.39** / 8.58 |

Reading:

- Across the 32 phase-runs above, 27 have p99 <= 16.9 ms (the 16.75 to 16.82 values are 60 Hz quantisation). Five exceed 16.7 ms (19.4 to 25.0 ms): runs 2 and 3 of config A (two at 24.7/25.0, two at 19.4/19.9) and run 1 of config B (20.6). Each is the third-worst frame of 299, i.e. 1 to 3 hitches of 20 to 44 ms per phase; p95 is <= 16.8 ms in all. Cause of the hitches: NOT determined (not seen in the headless numbers; candidates are OS scheduling, the file read on a cold page, or the engine thread).
- At 120 Hz the Page Down phase holds 8.33 ms (p50) with p99 8.4 to 10.7 ms. The jump phase of config A cannot hold 120 Hz (p50 9.3 to 9.6 ms, p99 15 ms: about one frame in four skipped, effective ~95-100 fps), but its p99 stays below 16.7 ms. At 60 Hz it holds 16.67 ms.
- Main-thread time per shown frame (`nsh::fps` `frame`): mean 2.3 to 3.9 ms, p95 <= 4.8 ms (run 1) and <= 5.5 ms (60 Hz run 2), max <= 6.9 ms, during sustained jumps; `js` (row building) mean 1.2 to 2.9 ms, p95 3.1 to 3.9 ms; `core` mean 1.8 to 3.9 ms, p95 3.7 to 4.3 ms; engine thread busy 58 to 67%. So the frame budget at 120 Hz is used by roughly: 4.5 ms engine (build + layout, own thread) pipelined with 2.5 ms main thread.
- Startup: the first commit after the index lands costs `core` ~40 ms once (every run shows `core max 41` in the first seconds). It is a one-off mount of a 3M-row list, not a scroll cost; it is also what skews averages in the sparse method below.
- Process memory (`mem`, physical footprint): 252 to 398 MB while scrolling 3M rows (up to ~400 MB during the histogram phase). Not decomposed; the index is 5.8 MB and the histogram array 12 MB, so most of it is the UI/text caches. The GPUI baseline reports RSS deltas (+151 to +269 MB); not comparable.

### 2.3 Explaining the first spike's "core ~13 ms in the real window"

Reproduced. With the first spike's method (the TS harness driving `nsh test --target macos --fps`: about one step per 150 ms, 6 commits per second) the pure Rust app shows, in the jump phase, `core` mean 9 to 10.7 ms (p95 12.7 to 13.1, max 13.98) and `js` mean 5.2 to 5.9 ms (p95 7.6), i.e. one isolated jump costs ~15 ms of engine work (`bench/results/real_nshtest.txt`). With my in-app driver at the same sparse cadence (`NSH_GRID_BENCH_PERIOD_MS=150`, `bench/results/real_slow150.txt`): `core` mean up to 10.7 ms, p95 up to 15.4 ms; `js` mean up to 5.5 ms. The same jumps issued every frame (sustained) cost `core` 1.8 to 3.9 ms and `js` 1.2 to 2.9 ms per commit (section 2.2).

So the 13 ms is real for an isolated jump after idle, and the pure Rust version does not differ from the Rust `LogGrid` of the first spike (both measure the same row code); the headless engine numbers (3.4 ms for a jump) do not show it. Why an isolated jump costs ~4x a sustained one is NOT determined. Hypothesis, unproven: cold CPU frequency/caches when commits are sparse (6 per second vs 100 per second), and the first-mount 40 ms commit inflating short windows' averages. For a user dragging a scrollbar the sustained regime applies; for a single "go to line" jump, expect ~15 ms of engine time, i.e. at 60 Hz it fits in one frame only barely.

## 3. Task: histogram, 2000 bins

`canvas` with a closure `Painter` of 2000 `fill_rect` + 2000 `fill_color` (4000 ops) per redraw. Bins computed in Rust from the Line Index (`GridCore::histogram(2000)`, blocking thread; 3M lines) and delivered by signal: `bins=2000` in every test.

- Hover: `hover()` over the canvas centre gives bin 1000 (`tests/headless.rs`, passes); live bin index comes from `on_mouse_move(&MouseEvent{position})` and `on_layout` width. Drag-select: `drag()` of 300 pt gives selection `(1000, 1428)` (passes). Required `claim_touches(TouchClaim::on_start())`. Without it the responder events do not fire. Headless only for the pointer logic.
- Cost, REAL window (config A, 120 Hz, run 4): a drag-select sweeping the bins every frame (full redraw per frame): gap p50 8.33, p95 8.37, p99 8.40, max 16.66 ms; main-thread `canvas` phase 2.1 to 2.7 ms per frame, `frame` mean 2.9 ms, GPU 3 to 6%. So 4000 ops redraw per frame is affordable but not free (about a third of a 120 Hz frame on the main thread); an incremental overlay (selection as a second canvas or a view) would remove it. Not tried.
- Real mouse drag in a real window: NOT VERIFIED (the redraw loop was driven by the in-app driver, the pointer logic by the headless harness).

## 4. Task: search input, IME, shortcuts, focus

`tests/headless.rs` (5 tests, all pass, 15 s):

- Focus switching: `mod+f` focuses the input; `type_text` fills it (`q="abc"`); `mod+1` moves the focus to the grid (`focus: grid`); `focus_log` shows each change. App-wide shortcuts fire from inside a focused input. `mod+down` is a text-editing key, so it only fires inside the input with `KeyOptions { when: When::Always }` (default `Auto` suppressed it, as designed). The scroll that shortcut issues showed one step late in the headless harness (rows lag until the next action); the same lag appears for button-driven scrolls there, so it is a harness artifact; in the real window the offsets advanced correctly (`offset 700 -> 1400`, rows moved).
- IME: `compose("tiê")` shows `composing="tiê"` through `on_composition_change`; committing `tiếng việt` gives `q="tiếng việt"` and clears the composition. This is the harness's simulated composition (the same as the first spike). Real macOS input method (Vietnamese Telex/VNI, CJK candidate window): NOT VERIFIED; it needs a person typing. The macOS input is a real `NSTextView`/`NSTextField` forwarding `setMarkedText`, which is encouraging, not proof.
- Raw Page Down on the focused grid: headless on the macOS idiom does not route raw `on_key_down` to a focused view (nsh-testing says that is Linux-idiom behavior; the first spike saw the same and could not tell harness from gap). Now settled: with `Os::Linux` the `PageDown` key reaches the grid (`pagedown_reaches_the_focused_grid_linux_idiom`); and in a REAL AppKit window (`real_keys.test.tsx`, `nsh test --target macos`) `mod+f` -> `focus: input`, `mod+1` -> `focus: grid`, `pagedown` -> `grid keydown "PageDown" repeat=false`, then `mod+down` inside the focused input fired the shortcut and the rows moved (39,40). These keys were injected by nsh's macOS test agent (the platform's own input path), not typed by a person. OS key repeat at real rates: NOT VERIFIED.

## 5. Task: async, russh over tokio, `rsa`

- Indexing: `blocking(|| GridCore::open(.., |n| tx.send(n)))` on nsh's tokio, a `spawn`ed task receives the counts and writes the `progress` signal (the UI text shows `progress=3000001`). 3M lines indexed in 66 to 79 ms warm (`index=` in the info line), ~600 ms the first time (cold page cache). Intermediate progress values were NOT asserted this time (too fast to observe); the first spike saw them (0, 483512, ...).
- russh runs inside the app: a loopback `russh::client::connect` handshake on nsh's runtime returns `SSH-2.0-russh_0.65.4` (`ssh probe=Ok(..) rsa=true` in the info line; tests assert it). No authentication, channels, or the app's real SSH code: NOT VERIFIED.
- The `rsa` conflict: it does not disappear. Findings, each verified by `cargo generate-lockfile`/`cargo check`:
  1. In the pure Rust app's own dependency graph there is no QuickJS: `cargo tree -i quickjs-jit-stdlib` is empty, and `russh 0.65.4` with default features (RSA on, `rsa 0.10.0`) builds and runs with plain `cargo build`/`cargo run`.
  2. But the nsh CLI generates a workspace (`.nsh/rust/`) whose members (`ios-app`, `android`, `test`, `macos-app`, ...) depend on `nsh-engine`, which always pulls `nsh-js` -> `quickjs-jit-stdlib 0.14.2`. That crate needs `rsa ^0.10.0-rc.19` with the feature `rsa/sha2` (final `rsa 0.10.0` has no such feature). russh 0.63 to 0.66.1 requires the final `rsa ^0.10`; russh 0.65.1 pins `=0.10.0-rc.18`, below QuickJS's floor. So `nsh test`, `nsh run`, `nsh package` and any `nsh-testing` dev-dependency fail to resolve (`failed to select a version for rsa`) with RSA enabled. `nsh test` failed exactly so until patched.
  3. russh 0.60.0 resolves with RSA (it shares `rsa 0.10.0-rc.19` with QuickJS) but does not compile: it uses RustCrypto prereleases whose `^0.8.0-rc.N` bounds pull in the final `pkcs5 0.8.1`/`pkcs1 0.8.0`, which changed API; pinning them back conflicts with `ed25519 3` (needs final `pkcs8 0.11`). russh 0.55 and 0.54 also resolve but are old and NOT tried against the repo's SSH code (the repo uses `=0.65.1`, `russh-sftp =3.0.1`).
  4. What works: a Cargo `[patch.crates-io]` in the app's `.cargo/config.toml` (the nsh-generated workspace lives under the app directory, so cargo reads that config) pointing `quickjs-jit-stdlib` at a copy whose `rsa` requirement is `0.10` without `rsa/sha2` (`bench/make-qjs-patch.sh` builds it; 2-line change). With it: `russh 0.65.4` + RSA, `nsh test`, `nsh check`, `nsh package`, `nsh-testing` dev-deps all work. The patched crate's RSA (WebCrypto) code compiled against `rsa 0.10.0` unchanged; nothing in a pure Rust app calls it, so its behavior is NOT tested.
  5. Alternatives if the patch is unacceptable: keep russh with `default-features = false, features = ["flate2","aws-lc-rs"]` (no RSA keys or signatures; a regression for hosts that only offer RSA); or wait for nsh to move `quickjs-jit-stdlib` to the final `rsa 0.10`; or run SSH in a helper process outside the nsh workspace.
  Recommendation: keep RSA enabled via the patch, and file an upstream issue; the patch is fragile (breaks when `quickjs-jit-stdlib` or `rsa` change) and needs `make-qjs-patch.sh` before the first cargo command in CI.

## 6. Task: check, test, package, CI, versions

- `nsh check`: passes (`cargo check` of the crate and its tests, then TSX type check). It compiles the included repo files' unit tests, which need `tempfile` as a dev-dependency (added). `cargo test --release --lib`: 29 passed, 2 ignored (the included Line Index and color code's own tests).
- `nsh test`: passes (TSX `App.test.tsx`, 2 tests; Rust `tests/headless.rs`, 5 tests via `rtk proxy cargo test --release --test headless --no-fail-fast`). `bench.test.tsx`, `real.test.tsx` and `real_keys.test.tsx` are measurement/driver tests (the last two open a real window).
- `nsh package --target macos`: produces `nsh_grid_rust.app` (24 MB; the binary is the `runner` profile with fat LTO, 24.2 MB, versus 34 MB for a plain `cargo build --release`); packaging itself took 88 ms after the runner build. The packaged app ran the in-app bench with the same numbers (row 5 of section 2.2). Note: a first `nsh package` call appeared to hang for minutes while another cargo held the build-directory lock (`Blocking waiting for file lock on build directory` shows with `-v`).
- Build times (cold, stock cargo, this machine): `cargo build --release` of the app 1m21s then 58 s after the manifest change (about 440 crates in `cargo check`, 571 unique in the tree); first `nsh test` runner build 1m39s.
- Windows: NOT VERIFIED. nsh's Windows backend is Win32 + Direct2D (docs). A cross `cargo check --target x86_64-pc-windows-msvc` from macOS stops on C dependencies (`ring`, missing `assert.h`), which says nothing about a real Windows build. A draft job is in `spikes/nsh_grid_rust/ci/nsh-rust-spike.yml.example` (never run); it needs `bench/make-qjs-patch.sh` first and a log file for the integration tests.
- nsh crates: `nsh` 0.8.1 (98b97b1); `nsh-core`, `nsh-base`, `nsh-platform-macos`/`-windows`/`-linux`, `nsh-testing`, `nsh-engine` all 0.8.1 (the docs' `0.1` is stale; keep the crates at the CLI's version). No `gpui` crate in the pure Rust app's graph (the macOS backend is AppKit).
- Stock cargo suffices (huacnlee/cargo is recommended only).
- Embedding into the existing gpui-pre app: no longer relevant for a pure Rust shell (the first spike found two GPUI forks cannot share a binary). Only relevant if a gradual migration is wanted.

## 7. NOT VERIFIED summary

- Real-window GPUI baseline and any same-method comparison; real scrollbar thumb drag and OS key repeat (all steps are driver-issued).
- Cause of the occasional 20 to 44 ms hitches (5 of 32 phase-runs with p99 > 16.7 ms), and why an isolated jump costs ~15 ms but a sustained jump ~5 ms.
- Real macOS IME (Telex/VNI, CJK candidate window); real hardware key presses.
- Pixel alignment of rows near the end of a 3M-row list (f32 offsets); colors visually; regex Search.
- Column resize, horizontal scroll by widest line, text selection across rows, copy, context menu, native menu bar, `pick_paths` dialog, file drop, OS-wide global shortcuts: APIs exist, not exercised in Rust here.
- Real mouse drag on the histogram; real russh authentication/channels/sftp; the patched `quickjs-jit-stdlib`'s own RSA behavior.
- Windows and Linux builds, packaging and CI (draft job never run).
- Theme integration; accessibility.

## 8. DRAFT go/no-go against the D1 gate

DRAFT, not a decision.

| Gate item | Result |
|---|---|
| p99 frame time <= 16.7 ms (scrollbar-drag proxy and held Page Down, 3M lines, real window, includes paint) | Mostly yes: 27 of 32 phase-runs <= 16.9 ms, p95 always <= 16.8 ms; at 120 Hz Page Down holds 8.4 to 10.7 ms and jumps 15 ms. Not robust: 5 phase-runs had 1 to 3 hitches of 20 to 44 ms (p99 19.4 to 25.0 ms). An isolated jump after idle costs ~15 ms of engine time. |
| <= GPUI baseline + 10% | Yes on every comparable reading, with the scope caveat: headless CPU p50 0.45/1.3 ms vs 2.5/7.7 ms and p99 0.7/1.6 ms vs 13 to 62 ms; real-window nsh numbers are below the GPUI headless (no-GPU) numbers too. A same-method real-window GPUI baseline does not exist. |
| Keyboard works | Yes in a real AppKit window (agent-injected): shortcuts incl. inside the input, focus switching, raw Page Down on the focused grid. |
| IME works | Not proven: composition events and commit work in the harness (simulated); the native text view forwards `NSTextInputClient`; real Telex/VNI untested. |
| Builds on CI | macOS locally yes (stock cargo, `nsh check/test/package`). Windows unverified. Needs the `quickjs-jit-stdlib` `[patch]` to keep RSA in the nsh CLI workspace. |

Net (draft): GO on performance for a pure Rust shell, conditional on:

1. A real IME check with Vietnamese Telex/VNI (a person at the keyboard).
2. A Windows (and Linux, if wanted) build and package on a real runner.
3. A decision on RSA: accept the `[patch]` (with the CI step), or give up RSA, or isolate SSH.
4. A look at the hitches (is the 20 to 44 ms tail the app, the OS, or the file read?) and at f32 precision at 3M rows (the bound is a single virtual list; a different scroll mapping for >1M rows would sidestep it).
5. Rebuilding what the spike did not touch before committing to the whole UI: column resize, horizontal scroll, cross-row text selection, menus, dialogs, drop.

Expected cost of the pure Rust path beyond the first spike's mixed variant: no TSX at all, so every widget not in `nsh_base` is Rust code against thinly documented APIs.
