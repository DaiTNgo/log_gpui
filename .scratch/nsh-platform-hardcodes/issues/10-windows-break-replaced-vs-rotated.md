# 10: Live tail on Windows never says "replaced"

Status: resolved

**Problem:** When the followed file changes identity, the Break says `replaced` (the old file has no
name left: deleted, or written over by a rename) or `rotated` (renamed away)
(`crates/log_core/src/live/local.rs:217`). On Windows `is_unlinked` always returns `false`
(`local.rs:111`), so a Windows user always sees `rotated`, also when the log was deleted and made
again. macOS and Linux tell the two apart through `nlink == 0`.

File identity itself is already right on Windows (volume serial + file index,
`windows-build/issues/06`); only this label differs.

**What to build:** On Windows, read the open handle's state with
`GetFileInformationByHandleEx(FileStandardInfo)`: unlinked when `DeletePending` is set or
`NumberOfLinks == 0` (a file deleted while the app holds it open is delete-pending, not gone, unless
POSIX delete semantics apply). `windows-sys` is already a dependency of log_core.

- [ ] Windows: delete the followed file and make a new one at its path -> Break `replaced`
- [ ] Windows: rename it away and make a new one -> Break `rotated`
- [ ] macOS/Linux unchanged
- [ ] A test for both cases, compiled on Windows only (runs in the Windows CI job)

## Comments

2026-12-18 — done. `is_unlinked` on Windows reads `GetFileInformationByHandleEx(FileStandardInfo)`: `DeletePending` or `NumberOfLinks == 0`. New test `identity_tests::unlinked_only_when_the_open_file_lost_its_name` runs on every platform (passes on macOS). Not compiled or run on Windows yet: the Windows CI job (ticket 11) will be the first.
