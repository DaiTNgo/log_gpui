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

## sccache

`brew install sccache` (done on this machine). `cargo-env.sh` turns it on (`RUSTC_WRAPPER`,
cache in `~/.cache/sccache`, 30 GB) and sets `CARGO_INCREMENTAL=0`, because sccache cannot cache
incremental builds. With the shared target dir most of the win is already there; sccache adds
reuse after a `cargo clean` or a feature change, and workspace crates hit only when the path of
the source is the same. Check it with `sccache --show-stats`. For a quick edit-compile loop in
one worktree, `unset RUSTC_WRAPPER CARGO_INCREMENTAL` to get incremental builds back.
