# 01: The Inspector's block is keyed on `SharedSpace`, so each Live batch resets it

**Status:** ready-for-agent

**Blocked by:** None

## What happens

`inspector.rs:122` `block = computed(|| { let sp = w.file.get()?; … Some((sp, rows)) })`. The value holds a `SharedSpace`, and `SharedSpace::eq` is `Arc::ptr_eq` (`state.rs:154`). A Live batch sets `w.file` with a new `Arc`, so the memo is "different" every batch even when the block's lines are the same. Then:

- the effect at ~132 sees `seen != b`, sets `new = true` and calls `scroller.scroll_to(0, 0)`: a long block **jumps to the top** every batch;
- the body `dynamic` (~151) runs again: the selectable text and the user's text selection in the Inspector are lost;
- `time_band` (~276, `*s == sp` at ~284) drops its cached look, shows "Looking" for 120 ms and spawns a blocking `look(..)` per batch (low).

Only matters while the Inspector is on screen on a Live tab.

## What to build

Make the memo's value what the block *is*, not the whole file: `(w.build, rows)` (or the block's row numbers and their text), read `w.file` with `get_untracked()` inside it, and track `w.build` and `w.selected`. Compare `(build, rows)`, so a batch that only appends lines leaves the block equal. Same key for `time_band`.

## Done when

- [ ] A test: a Live tab with a multi-line block selected, a batch of lines is appended; the memo does not notify (or the scroller is not told to scroll, and the body does not run again).
- [ ] A block that changes (the selected line moves to another block) still scrolls to the top and repaints.
- [ ] Only the related tests run (`cargo test --test inspector`, `live_row_redraws`).
