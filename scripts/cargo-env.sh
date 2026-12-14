# Source this in any worktree before running cargo: `source scripts/cargo-env.sh`
#
# Every worktree shares ONE cargo target dir, so third-party crates (gpui, nsh, tokio, ...)
# are compiled once for the whole machine instead of once per worktree. Cargo takes a file
# lock on the target dir, so concurrent builds queue instead of all running at once: this
# caps the CPU load on purpose. Workspace crates have a different hash per worktree path,
# so each worktree still gets its own (small) copies of log_core / log_gpui artifacts.
#
# log_nsh is its own workspace with a different dependency set (nsh-*, QuickJS), so it gets
# a second shared dir instead of mixing with the first. Its tracked .cargo/config.toml has no
# target-dir (no machine path in git), so LOG_NSH_TARGET_DIR below is how its builds share one.
_main="$(cd "$(git rev-parse --git-common-dir)/.." && pwd)"
export CARGO_TARGET_DIR="${LOG_GPUI_TARGET:-$HOME/.cache/log_gpui/target}"
export LOG_NSH_TARGET_DIR="${LOG_NSH_TARGET:-$HOME/.cargo-targets.noindex/log_nsh}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
# sccache caches compiled crates across worktrees and across `cargo clean`. It cannot cache
# incremental builds, so incremental is off here; use plain cargo (unset RUSTC_WRAPPER and
# CARGO_INCREMENTAL) for tight edit-compile loops in one worktree.
if command -v sccache >/dev/null 2>&1; then
  export RUSTC_WRAPPER=sccache
  export SCCACHE_DIR="${SCCACHE_DIR:-$HOME/.cache/sccache}"
  export SCCACHE_CACHE_SIZE="${SCCACHE_CACHE_SIZE:-30G}"
  export CARGO_INCREMENTAL=0
fi
# .cargo/config.toml is gitignored (local certs + DEVELOPER_DIR): copy it into new worktrees.
_root="$(git rev-parse --show-toplevel)"
if [ ! -f "$_root/.cargo/config.toml" ] && [ -f "$_main/.cargo/config.toml" ]; then
  mkdir -p "$_root/.cargo" && cp "$_main/.cargo/config.toml" "$_root/.cargo/config.toml"
fi
# For crates/log_nsh only:  CARGO_TARGET_DIR="$LOG_NSH_TARGET_DIR" nsh test  (or cargo test)
unset _main _root
