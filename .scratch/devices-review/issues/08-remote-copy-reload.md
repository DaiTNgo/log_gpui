# 08: A Remote Copy has no Reload

**Status:** resolved (merged into main, 8acb925e)

**Blocked by:** None

## What happens

CONTEXT.md, **Remote Copy**: static and read-only, "it does not follow the file on the Device until the user chooses Reload."

Open a copy works (`devices::open_files(.., follow: false)`, copies in `copies_dir`), but nothing in log_nsh reloads one: no "Reload" anywhere in `src/`. To get the newer content the user has to Open a copy again from Device Files.

## What to build

Reload on a Remote Copy's file row and in its Log Space menu: download again (whole or nothing, as Download does), then reopen the file in place keeping its place in the Log Space. Needs the Device connected (connect quietly, as Terminal Commands do). Test with FakeRemote: grow the file, Reload, the new lines show.

## Comments

2026-12-15: Reload on a Remote Copy's file row and its Log Space row (all copies in the space), also on a missing copy. Whole-or-nothing download through `transfer`; the old copy stays on failure; the space is read again keeping each file's place. Connects quietly when needed and lets go after (`release_quiet` waits for Reloads in flight; `commands::run::holds`). Open risks: another Log Space reading the same copy is not read again (wrong after a rotation); replacing an open file by rename not checked on Windows. `tests/remote_copy_reload.rs`. Nothing compiled or run.

2026-12-15: merged into main through `devices-review-integrate` (8acb925e); its tests pass on the merged code.
