# Signals read at too high a level

Review of 2026-12-14: in `log_nsh`, is each signal read at the right level? A signal read high up makes a big region run again, and that can shake other layouts (siblings shift, an input loses its caret, a scroll jumps, a tooltip or press is lost).

Scope: every `dynamic`, `when`, `each`, `computed` and `effect` of `crates/log_nsh/src` (118 `dynamic`, 50 `when`, 56 `computed`, 32 `effect`), read by three passes over the files and checked again by hand for the tickets below. Not run in the app: each ticket asks for a test or a GUI check first. `log_gpui` is ignored (see memory: log_nsh + log_core only).

Follows `.scratch/reactive-overlay-close/` (same day). That review looked only at signals set on every Live batch; this one looks at every UI.

## How nsh 0.9.0 decides what runs again

- A component runs once. What runs again is a closure: `dynamic`, `when`, `each`, `computed`, `effect`, or a leaf binding (`ui(move || ..)`, `.value(..)`, a style closure). A leaf binding is cheap; a `dynamic` runs its whole body again.
- Plain elements in a `dynamic` body are patched in place (tooltips and hover stay). A `dynamic` / `when` / `each` / `overlay` **nested** in that body is a new region on every run: its nodes, its `input` (caret, focus), a press under way and its tooltips are lost.
- **Equality (correction of `reactive-overlay-close/README.md`):** `signal(v)` with `T: PartialEq` skips a `set` of an equal value (`element/reactive.rs`, `signal`, `compare`). `Signal::update` and `signal_with(.., Never)` always notify. The problem is the value type: `SharedSpace::eq` is `Arc::ptr_eq` (`state.rs:154`), so every Live batch (a new `Arc`) is a change for `w.file`, and any `computed` that returns a `SharedSpace` is "different" each batch.
- `w.build` is a memo that stays equal while a Log Space only grows (id + lineage). It is the stable thing to track instead of `w.file`.
- `with_untracked` only skips subscribing to *that* signal. A tracked read inside its closure (`w.range_of(b)` reads `w.file`) still subscribes the closure around it.
- Every signal write flushes at once (`reactive.rs` `write` runs `run_updates`). `batch` is used nowhere in the crate.

## Tickets

| # | What | Severity | Status |
|---|---|---|---|
| 01 | Inspector: the block memo is keyed on `SharedSpace`, so each Live batch scrolls it to the top and drops the selected text | high | ready-for-agent |
| 02 | Bookmarks tab: each Live batch remakes the card rows, and the Note field loses its caret | high | ready-for-agent |
| 03 | Filter and Columns panels: each Live batch remakes the column list, and "Find or add value" loses its caret | high | ready-for-agent |
| 04 | Center `dynamic` (`lib.rs:284`) reads `w.page` and `w.tabs` and builds the pages tracked | medium | ready-for-agent |
| 05 | Device sign-in prompt: any `w.dev.rt` write wipes what was typed | medium | ready-for-agent |
| 06 | `w.dev.rt` is written without need (every 1.5 s, every 256 KB chunk) and read as a whole-`Rt` clone | medium | ready-for-agent |
| 07 | A Live batch is eight separate writes: no `batch`, and the view key is read from `w.file` in many `dynamic`s | medium | ready-for-agent |
| 08 | Commands: a keystroke in Script / About saves, reloads and wakes every reader; the result view makes every line again per output line | medium | ready-for-agent |
| 09 | `kept_bookmarks::sync` writes `w.spaces` on every Bookmark change and Note keystroke | medium | done (78c5257) |
| 10 | Device settings form is made again on every keystroke | medium | needs-info (GUI check of the caret) |
| 11 | Smaller ones (Settings search, Keymap list, Theme list, drop hint, Log Format preview, Search effect, and more) | low | ready-for-agent |

Do 01–03 first: they are the ones a user types or reads into while Live batches arrive.

## Looked at, no problem found

- `bottom/` (tabs, groups, splitters, `arrangement`, layout effect): tracked reads are narrow, hover and lit state are leaf bindings.
- `grid.rs` row `dynamic`, `ruler`, gutter, `lib.rs` `look` memo, widths and `cols` effects, status bar outer `dynamic`: all read through memos with `PartialEq`.
- `left_dock.rs` `tree` memo (ticket 03 of the other folder is already in it), `focus_pane.rs` per-row memos, `history.rs`, `marks.rs` memos, `settings.rs` `row` / `nav`, `terminal.rs` virtual list and pins, `commands/dock.rs` list, `live/ui.rs` `sign_in_overlay`, `live/picker.rs` effects and `folder_files`.
- `log_format_ui.rs` editor: the inputs sit outside the `dynamic`s with leaf `.value(..)`, so typing keeps the caret.
- `reactive-overlay-close` ticket 05 (Devices file list per chunk): `devices/files.rs` now reads the `files_of` memo (`PartialEq`), so the list is not rebuilt per chunk. Only the cost of cloning the whole `Rt` is left (ticket 06 here). Worth re-checking that ticket's status.
- `saved.rs:633` effect reads nine signals, but only calls the debounced save: no cascade.
- Theme colors (`pal::X.get()`) read an atomic, not a signal: harmless inside a `dynamic`.

## Not checked

- Whether an `input` that is patched in place (not inside a nested region) keeps its caret when the same `.value(..)` is applied again: decides how bad ticket 10 and parts of 03 are. A GUI check settles it.
- `mcp/tools.rs` `on_ui_until` closures (an effect re-runs on everything its `done` closure reads).
- Whether `bottom/view.rs` builds the Inspector body only while its tab is shown (tickets 01 matters only then).
