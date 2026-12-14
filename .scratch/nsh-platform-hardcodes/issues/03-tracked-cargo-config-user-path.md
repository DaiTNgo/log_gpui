# 03: Tracked log_nsh Cargo config hard-codes `/Users/dnt`

Status: resolved (merged into main; not built or tested yet)

**Problem:** `crates/log_nsh/.cargo/config.toml` is in git and sets
`[build] target-dir = "/Users/dnt/.cargo-targets.noindex/log_nsh"`. On any other machine:
- the macOS CI runner (user `runner`) cannot create `/Users/dnt/...` -> `nsh check` / `nsh test` fail;
- on Windows the path becomes `<drive>:\Users\dnt\...`, a stray folder in someone else's profile tree;
- a colleague's Mac writes outside their home or fails.

The root `.cargo/config.toml` has the same line but is gitignored, so it is only a local matter.
`scripts/cargo-env.sh` already exports `LOG_NSH_TARGET_DIR` for the shared target dir.

**What to build:** Keep the `[patch.crates-io]` (needed everywhere) in the tracked file, drop
`target-dir` from it. The shared build dir comes from `CARGO_TARGET_DIR` (cargo-env.sh) or an
untracked per-machine config (e.g. `~/.cargo/config.toml`, or a gitignored file + an `.example`, as
the root does).

Also in `.github/workflows/nsh.yml`:
- the comment says nsh CLI 0.8.1, the crates are pinned to `=0.9.0`; the install step should install
  the pinned version, not "latest";
- the Windows job has never run (`continue-on-error`) — after this ticket, run it once and record the
  result (it is the Cloud PC target).

- [ ] No user-specific absolute path in any tracked Cargo config
- [ ] Local builds still share one target dir (via env or untracked config)
- [ ] nsh.yml installs the pinned nsh version; comment matches

## Comments

2026-12-14 — done by a parallel agent, commit 3e70635, merged into main. `target-dir` removed from the tracked config; `[patch]` kept. Shared dir via `CARGO_TARGET_DIR="$LOG_NSH_TARGET_DIR"` (README). Note: the gitignored root `.cargo/config.toml` on this Mac sets a target-dir too, so without the env var log_nsh now builds into the root's dir. nsh.yml installs `NSH_VERSION: v0.9.0` and checks `nsh --version`; Windows job adds `%LOCALAPPDATA%\nsh\bin` to PATH. Unverified: the tag exists, the version string format. Windows job still never run.
Not compiled, tests not run (parallel agents: code only): checkboxes left open until a test run.
