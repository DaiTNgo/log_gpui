# 07: Device Files has no Rename

**Status:** resolved (branch `worktree-agent-a079ea8e7e2ed4f49`, commit 9db6600), not built or tested

**Blocked by:** None

## What happens

CONTEXT.md, **Device Files**: "Over SSH and ADB it also moves files both ways (see Transfer), makes folders, renames and deletes."

`device::Remote` has `list`, `mkdir`, `delete`, `upload`, `read_file`, but no `rename`; the ⋯ menu of a file (`devices/files.rs` `row_menu`) offers no Rename.

## What to build

`Remote::rename(d, from, to)` (SFTP rename in `SshRemote`, in-memory in `FakeRemote`), Rename… in the ⋯ menu with an inline name field like New folder, the list refreshed after. Test with FakeRemote, including a name that already exists (error shown, nothing overwritten).

## Comments

2026-12-15: `Remote::rename` (SSH via SFTP with an lstat check first, since some servers replace the target; FakeRemote in memory). Rename… in the ⋯ menu of files and folders, inline field under the path row (Enter / Esc / Cancel); an existing name is an error, never an overwrite. `tests/device_rename.rs`. Nothing compiled or run.
