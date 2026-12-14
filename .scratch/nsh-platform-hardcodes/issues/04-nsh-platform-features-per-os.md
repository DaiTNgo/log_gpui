# 04: nsh-platform features differ per OS

Status: resolved (merged into main; not built or tested yet)

**Problem:** `crates/log_nsh/Cargo.toml` enables different features of the platform crate per OS:

| feature | linux | macos | windows |
|---|---|---|---|
| `net`   | yes | **no** | yes |
| `sound` | yes | **no** | **no** |

Either this is on purpose (then say why in a comment) or the lists drifted. A feature on only one OS
means code that works on the dev Mac may not on the Cloud PC, or the other way round.

**What to do:** Find what in log_nsh uses `net` and `sound` (grep the nsh APIs they gate). If unused,
drop them everywhere; if used, enable on all three. Keep the three lists identical, or comment each
difference.

- [ ] The three feature lists match, or every difference has a comment saying why

## Comments

2026-12-14 — done by a parallel agent, commit 3e70635, merged into main. `net` = nsh's own HTTP (remote images, JS fetch), `sound` = audio playback. log_nsh uses neither: dropped from Linux and Windows; nsh-platform-macos has neither feature. Lists now match, with a comment. Cargo.lock will change at the next build.
Not compiled, tests not run (parallel agents: code only): checkboxes left open until a test run.
