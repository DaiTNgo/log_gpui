# 05: Local Recent glob name split on `/`

Status: resolved (merged into main; not built or tested yet)

**Problem:** `crates/log_nsh/src/picker_ui.rs:1004` names a Recent entry with a glob by
`g.rsplit('/')`. For a local glob on Windows (`C:\logs\*.log`) there is no `/`, so the row shows the
whole path instead of `*.log`. (The remote case, `picker.rs:166` with a device, is right: remote paths
use `/`.)

**What to build:** When the Recent has no device, take the name with `Path::new(g).file_name()`
(or log_core's `local_path` helper); keep `/` for remote.

- [ ] A local Windows glob shows only its last part
- [ ] Remote globs unchanged
- [ ] Unit test for both

## Comments

2026-12-14 — done by a parallel agent, commit 449fbc8, merged into main. `Recent::glob_name()` in picker.rs: local glob splits on `/` and, on Windows, `\`; a Device's glob on `/` only. log_core `local_path` not used (pub(crate)).
Not compiled, tests not run (parallel agents: code only): checkboxes left open until a test run.
