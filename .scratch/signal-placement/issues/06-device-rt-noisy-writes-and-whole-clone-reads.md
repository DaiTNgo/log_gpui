# 06: `w.dev.rt` is written without need and read as a whole-`Rt` clone

**Status:** ready-for-agent

**Blocked by:** None

## What happens

`w.dev.rt` is one signal holding a map of every Device's runtime state, and `devs.rt_of(&n)` clones that Device's whole `Rt` (entries, transfers, ticks, steps). So every write wakes every reader, and each reader clones a listing.

Writers that need not write:

- `devices/mod.rs:1186` `sync_cwd` (driven by `devices/tab.rs:86`): `w.dev.update(.., rt.shell_cwd = Some(cwd))` every 1.5 s while a connected SSH Device tab shows Files with Follow on, **even when the cwd did not change** (`update` always notifies).
- `devices/mod.rs:724-731`, `device/ssh.rs:196` and `:218`: one `update` per 256 KB chunk, not throttled.

Readers that run for nothing (plain trees, so cost and flicker, not lost state, except as noted):

- `devices/tab.rs:376-445` status bar and right buttons (`rt_of`);
- `devices/dock.rs:209-246`: one `look` `dynamic` per Device row, `rt.with(.. .cloned())`. When "Delete …?" shows, the branch holds an `overlay()` and `on_key_with` (`:264-296`) that are made again on every run (new `element_ref`);
- `devices/files.rs:162-166` `files_of` includes `path`, and `on_change` writes `rt.path` per keystroke, so each keystroke in the Files path field rebuilds the listing; `path` only matters for a glob;
- about 14 `rt_of` readers per open Device tab (`tab.rs:48`, `files.rs:49,55,93,101,162,256,264`, `tab.rs:244,292`, `files.rs:499`…) plus one per dock row.

## What to build

1. `sync_cwd`: read `rt.with_untracked(|m| m.get(n).and_then(|r| r.shell_cwd.clone()))` first and write only when different.
2. A projecting read, `rt.with(|m| m.get(n).map(|r| r.conn))`, for conditions and memos; keep whole-`Rt` clones for the few places that need the listing. Per-Device `computed` of `(conn, error, latency, …)` for the status bar and dock rows (keep the `deleting` branch as its own region).
3. Coalesce progress writes to about 10 Hz in the receive loop.
4. `files_of`: keep `path` only when `is_glob`.

## Done when

- [ ] A test: a connected Device tab with Follow on; the cwd does not change for several ticks; `w.dev.rt` does not notify.
- [ ] A Delete? confirmation on a dock row stays open (same overlay node) while a transfer progresses.
- [ ] A measurement or a count of runs before and after, for one transfer.
- [ ] Only the related tests run (`devices`, `device_downloads`, `device_read_whole`).
