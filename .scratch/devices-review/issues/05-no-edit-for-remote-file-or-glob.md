# 05: No Edit… on a Remote File or a Live Glob

**Status:** resolved (merged into main, 8acb925e)

**Blocked by:** None

## What happens

CONTEXT.md: a Remote File's **Edit…** changes its path, Device or Starting Time in place (keeps its place and File View; only a new Starting Time keeps its Markers). A Live Glob's **Edit…** changes pattern, folder or Device and previews `+N files · −M files · K kept`.

`log_nsh` has none of it: no "Edit" item in `live/` or the Log Space / file menus; `openspec/changes/edit-remote-sources` (25/25) was built for log_gpui. Today the only way is Remove from Log Space and Follow again, which loses the place, the File View and the Markers.

## What to build

Port Edit… to log_nsh per CONTEXT.md, reusing log_core's source replacement if edit-remote-sources put it there. Test with FakeRemote: edit path keeps the file's row and File View; edit Starting Time keeps Markers; glob edit preview counts.

## Comments

2026-12-15: Built with 06 in one commit. A small card (`live/edit.rs`), not the ⌘O picker. Remote File: Edit… on its row (Device, path, Starting Time); a Starting Time change re-reads in place and keeps Bookmarks; a new path or Device swaps the file in place (row and File View kept, its Bookmarks go). Live Glob: "Edit glob…" on the Log Space row and the glob's file rows (no glob row in the sidebar), with the +N/−M/K preview; files no longer matching are removed, not Gone. log_core's `plan_glob_edit` not reused (pub(crate), other glob model). Text Markers are row-bound and left alone. Remote Command edit not built. Tests: unit tests in held.rs and edit.rs, `tests/live_edit.rs`; `tests/live.rs` menus now include Edit…. Nothing compiled or run.

2026-12-15: merged into main through `devices-review-integrate` (8acb925e); its tests pass on the merged code.

2026-12-15: 05: the title now names the new file after Edit… (it kept the old name); live_edit fixed to run (db.log added after Follow, gutter ids from 1).
