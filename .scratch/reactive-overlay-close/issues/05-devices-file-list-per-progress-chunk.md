# 05: The Devices file list runs again on every transfer progress chunk

**Status:** resolved (merged 6bcdb77); GUI check not done

**Blocked by:** None

## What happens

`devices/files.rs` ~446: the list is `dynamic(move || { let rt = devs.rt_of(&n); … file_row(…) })`. `rt_of` reads `w.dev.rt` tracked: one map for every Device. A transfer sends progress (`devices/mod.rs` ~722, `w.dev.update` for each `(done, total)` from an unbounded channel), and any Device's connection change updates it too. So the whole listing is built again for each chunk, while the ⋯ menu (`overlay()` anchored with a new `element_ref()` each run) is open.

By nsh's matching rules (see README) the rows and the overlay are plain elements, so they should be patched in place and the ⋯ menu and the "Modified" tooltip should stay. Not checked in the app: the new `element_ref` each run, and a row that changes its wrapper when its menu opens, could still move the overlay to a new node.

## What to find out

- GUI check: start a large download, open a file's ⋯ menu and hover "Modified" while it runs. Does the menu flicker or close? Does the tooltip close?
- If yes: the listing reads a memo of this Device's `entries`, `dir`, `path`, `menu` and picks only, not the whole `rt` (progress lives in Transfers).

Either way, a progress chunk rebuilding every row is work worth cutting.

## Comments

2026-12-14 (devices review): merged in 6bcdb77 (the listing no longer runs again on each progress chunk, `devices/files.rs` only, no new test). The GUI check above (⋯ menu and "Modified" tooltip during a large download) was not done.
