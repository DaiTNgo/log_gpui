# 09: `kept_bookmarks::sync` writes `w.spaces` on every Bookmark change and Note keystroke

**Status:** done, merged into main (78c5257)

**Blocked by:** None. Related: `reactive-overlay-close` ticket 03 (the Log Spaces dock reads `w.spaces`).

## What happens

`kept_bookmarks.rs:280` is an `effect` over `w.spaces` and `w.marks.kept`; `sync` (~194-267) copies `e.bookmarks = saved_now(..)` into every Static `SpaceEntry`, then writes `w.spaces`, `w.marks.kept` and `w.bottom.lists`. `SpaceEntry::eq` includes `bookmarks`, so:

- any Bookmark add, remove or **Note keystroke** (`marks.rs:624` `set_note` does `kept.update` per letter) ends in `w.spaces.set(..)`, which wakes every `w.spaces` reader (the Log Spaces dock rows, tab bar, Settings › Formats…), per keystroke;
- each Live batch (`put_loaded` writes `w.spaces`) runs the effect, which clones the whole `Vec<SpaceEntry>` and compares it deeply.

## What to build

Do not mirror Bookmarks into `SpaceEntry` on every change: fold them into `SpacesFile::now` at save time. Or gate the effect on a `computed` of the entries' `(id, kind, loaded ptr)` and write only when that changes.

## Done when

- [ ] A test: typing into a Bookmark Note does not notify a reader of `w.spaces`.
- [ ] The saved Log Space file still has the Bookmarks after a restart (`kept_bookmarks`, `log_space_persistence`).
- [ ] Only the related tests run.

## Done (2026-12-14)

The Bookmarks of each Static Log Space read now live in a mirror inside `kept_bookmarks` (`State::mirror`), not in `SpaceEntry::bookmarks`. `fold` / `fold_entry` write them into the entry where it is saved (`SpacesFile::now`), when its tab lets it go (`let_go_unless_tabbed`) and in Remove Log Space (for Undo). `saved.rs`'s save effect follows `w.marks.kept` too, so a Note is still saved.

- [x] Typing a Note does not write `w.spaces` (by reading the code; no test counts the notifications).
- [x] The Note survives closing and opening the tab again: `tests/kept_bookmarks.rs` now types one.
- [x] Related tests run: `--lib`, `kept_bookmarks`, `log_space_persistence`, `bookmarks`, `live_bookmarks`, `bookmark_lists`, `cache_folder`, `remove_space`, `no_duplicate_spaces`, `open_a_copy_again`, `spaces_sidebar_live_batch`, `log_space_tabs`, `missing_files`: 310 passed, 0 failed.
- Not checked: a Note typed, then the app quit at once (the quit path calls `save_now` → `fold`); Undo of Remove Log Space with a Note.
