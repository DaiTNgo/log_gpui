# 06: A Live Glob cannot be stopped or resumed

**Status:** resolved (merged into main, 8acb925e)

**Blocked by:** None

## What happens

CONTEXT.md, **Stopped Live Glob**: the user stops watching a glob (its files keep reading, no new matches are added) and can resume it.

`saved::SourceSpec::LiveGlob` has `stopped`, and `live/picker.rs` `reopen_glob` honours it, but nothing sets it: every glob is kept with `stopped: false` (`live/picker.rs` ~316); `stopped: true` appears only in a `saved.rs` test. There is no Stop / Resume watching in any menu.

## What to build

Stop watching / Resume watching on the glob's row (sidebar) and in the Log Space menu; the state is kept and survives a restart. Test: stop, a new matching file appears → not added; resume → added.

## Comments

2026-12-15: Built with 05. Stop watching / Resume watching on the Log Space row (also closed) and on the glob's file rows, kept in `SourceSpec::LiveGlob.stopped`; each watch has a turn number so stop/resume never leaves two watches; resume scans at once. Known gap: reopening a stopped glob still reads every file matching then (see ticket 14). Tests in `tests/live_edit.rs`. Nothing compiled or run.

2026-12-15: merged into main through `devices-review-integrate` (8acb925e); its tests pass on the merged code.
