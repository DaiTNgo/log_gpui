# 02: With the Terminal on a side, the whole Bottom View is made again on every Live batch

**Status:** resolved (merged f9c387d)

**Blocked by:** 01 (same memo)

## What happens

`bottom/view.rs` ~544: the Bottom View's row is `dynamic(move || { let (left, right, center) = sides(w); untracked(|| …) })`.

`bottom::sides` (`bottom/mod.rs` ~356) calls `present(w, k)` for every part on a side. When the Terminal sits on the left or right, that reads `w.file` and `w.live.info` (see 01), so the region runs again on every Live batch. Everything in it is under `untracked`, but it is all nested regions, so all of it is released and made again:

- The Focus Pane's Find field (`focus_pane::find_bar`) and its **history popover** (`history::list`, a `when` on `hist.open`): an open history list closes and reopens on each batch, and the Find field is a new node (focus and caret likely lost while typing).
- The Bottom View's tab row, tab menus, Bookmarks and Inspector bodies, and the Terminal (01).

`center` short-circuits on the Focus part, so this only happens when the Terminal is on a side.

## What to build

`sides` reads the memo from 01, not `w.file` / `w.live.info`. `active` and `in_sight` read it too.

## Done when

- [ ] A test: Terminal moved to the right side, a Live batch arrives, and the Find field keeps its node (and its focus).
- [ ] The same with the Find history list open: it stays open, same node.
- [ ] Only the related tests run.

## Comments

2026-12-14 (devices review): merged in f9c387d with `tests/terminal_live_batch.rs`, which passes on ca77a73. Status was still ready-for-agent here.
