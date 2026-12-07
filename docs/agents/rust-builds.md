# Rust builds across worktrees

Each worktree used to get its own `target/` (30–50 GB each, rebuilt from scratch), which
loaded the machine and the disk. Use one shared target dir instead.

```bash
source scripts/cargo-env.sh        # in every worktree, once per shell
cargo build -p log_core
```

- `CARGO_TARGET_DIR` is `~/.cache/log_gpui/target`, seeded from the main checkout with an APFS
  clone (`cp -Rc`), so third-party crates are not rebuilt.
- Cargo locks the target dir while it builds, so concurrent worktrees queue. That is intended:
  it limits CPU load. If a build says "Blocking waiting for file lock", wait.
- `CARGO_BUILD_JOBS` defaults to 4 (override by exporting it first).
- `crates/log_nsh` is a separate workspace: run its commands with
  `CARGO_TARGET_DIR="$LOG_NSH_TARGET_DIR"`.
- Never run `cargo clean` while other worktrees build; to reclaim space, delete a worktree's
  stale `target/` (gitignored) or the shared dir (a full rebuild follows).
- Run only the tests of what you changed (no full suite).
