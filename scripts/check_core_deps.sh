#!/usr/bin/env bash
# log_core is the UI-free core: no gpui (gpui-pre, gpui-component, gpui-kit,
# ...) and no nsh (Native Shell) anywhere in its dependency tree, dev and
# build dependencies included.
#
# Usage: scripts/check_core_deps.sh [package]   (default: log_core)
set -euo pipefail

package="${1:-log_core}"

tree="$(cargo tree -p "$package" --locked -e normal,build,dev --prefix none --format '{p}')"
bad="$(printf '%s\n' "$tree" | grep -E '^(gpui|nsh)([-_ ]|$)' | sort -u || true)"

if [ -n "$bad" ]; then
  echo "error: $package depends on UI framework crates:" >&2
  printf '%s\n' "$bad" | sed 's/^/  /' >&2
  exit 1
fi

echo "ok: $package has no gpui or nsh crate in its dependency tree ($(printf '%s\n' "$tree" | sort -u | wc -l | tr -d ' ') crates)"
