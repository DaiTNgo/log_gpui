# 03: The Log Spaces dock remakes every row's ⋯ slot on every Live batch

**Status:** resolved (merged 5d90edd)

**Blocked by:** None

## What happens

`left_dock.rs` ~410: `body = dynamic(move || match left.get() { … _ => spaces_tree(w) })`. `spaces_tree` reads `spaces.get()`, `w.view_key_tracked()` (`w.file`), `w.tabs` and `w.live.info` tracked. A Live batch sets `w.spaces` (`put_loaded`), `w.file` and `w.live.info`, so the whole tree runs again on each batch, for every Log Space, not only the Live one.

The rows are plain views, so they are patched in place and **their tooltips stay**. But each row has nested regions, and those are made again:

- `more()` (~139): the ⋯ button / connected dot slot of each row and each file row. A press on ⋯ that spans a batch is lost; its hover look resets.
- `when(target …)`: the drop line shown while a row is dragged.

## What to build

Keep what the tree reads to what it shows: a memo of the rows (id, name, kind, file names and paths, missing / mismatch, connected, the Live state text, the tooltip text) with `PartialEq`, so a batch that only adds lines does not notify. Or make the rows an `each` keyed by Log Space id, each row reading its own memo.

## Done when

- [ ] A test: two Log Spaces, one Live; a batch of lines arrives; the ⋯ slot of the other row keeps its node (or the tree's region does not run).
- [ ] Hovering a row shows ⋯ as before; a drag still shows the drop line.
- [ ] Only the related tests run.

## Comments

2026-12-14 (devices review): merged in 5d90edd with `tests/spaces_sidebar_live_batch.rs`. Status was still ready-for-agent here.
