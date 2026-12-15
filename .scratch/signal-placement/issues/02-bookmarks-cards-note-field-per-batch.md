# 02: Bookmarks tab: a Live batch remakes the card rows and the Note field loses its caret

**Status:** ready-for-agent

**Blocked by:** None

## What happens

`bookmarks.rs:469` is the row `dynamic` of the list. The design keeps typing from rebuilding it (the `note` memo, `Shown`). But the body reads `w.file` tracked, through helpers called inside `marks.kept.with_untracked(..)` (that only skips `kept`, not what the closure reads):

- `card_head` (~252): `w.range_of(b)` → `w.file.get()` (`marks.rs:898`), `card_time(w, b)`, `w.bookmark_span`;
- `card_line` (~179): `w.file.get()`.

A Live batch sets `w.file`, so every visible card runs again. `card_head` builds a **nested `dynamic` (~278) that holds the Note `input()`**: it is a new region on each run, so the user typing a note on a Live tab loses focus and caret every batch. Each card line's nested `when(can_x)` is made again too.

Also `rows` memo (~460) reads `w.file.get()` per batch and allocates `N + 4` `Item`s, then compares the whole `Vec`: with "Bookmark All Lines" on 100k+ lines that is UI-thread work per batch for an almost always equal result.

## What to build

Track `w.build` in the row `dynamic` and the `rows` memo (they only need to run again when the Log Space is replaced, not when it grows) and read the file, range and time with `get_untracked()` inside. Or build the card bodies with `untracked(..)` and let a memo keyed on `build` decide. The Note input must stay outside anything that a batch wakes.

## Done when

- [ ] A test: Live tab, Bookmarks tab open, a Note field focused with text; a batch arrives; the field is the same node with the same text and focus.
- [ ] A range that the batch changes (a Bookmark on the last lines of a growing file, if that can change) still updates.
- [ ] Only the related tests run (`cargo test --test bookmarks`, `live_bookmarks`).
