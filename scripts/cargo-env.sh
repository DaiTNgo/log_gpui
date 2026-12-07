# Source this in any worktree before running cargo: `source scripts/cargo-env.sh`
#
# Every worktree shares ONE cargo target dir, so third-party crates (gpui, nsh, tokio, ...)
# are compiled once for the whole machine instead of once per worktree. Cargo takes a file
# lock on the target dir, so concurrent builds queue instead of all running at once: this
# caps the CPU load on purpose. Workspace crates have a different hash per worktree path,
# so each worktree still gets its own (small) copies of log_core / log_gpui artifacts.
#
# log_nsh is its own workspace with a different dependency set (nsh-*, QuickJS), so it gets
# a second shared dir instead of mixing with the first.
_main="$(cd "$(git rev-parse --git-common-dir)/.." && pwd)"
export CARGO_TARGET_DIR="${LOG_GPUI_TARGET:-$HOME/.cache/log_gpui/target}"
export LOG_NSH_TARGET_DIR="${LOG_NSH_TARGET:-$HOME/.cache/log_gpui/target-nsh}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
# .cargo/config.toml is gitignored (local certs + DEVELOPER_DIR): copy it into new worktrees.
_root="$(git rev-parse --show-toplevel)"
if [ ! -f "$_root/.cargo/config.toml" ] && [ -f "$_main/.cargo/config.toml" ]; then
  mkdir -p "$_root/.cargo" && cp "$_main/.cargo/config.toml" "$_root/.cargo/config.toml"
fi
# For crates/log_nsh only:  CARGO_TARGET_DIR="$LOG_NSH_TARGET_DIR" nsh test
unset _main _root
