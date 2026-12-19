#!/usr/bin/env bash
# Builds Reader Plugins into folders the app installs (Settings › Plugins › Install
# Plugin…): plugins/dist/<name>/ with plugin.toml and the component, and
# plugins/dist/<name>.zip.
#
#   plugins/build.sh                      # the samples and the template
#   plugins/build.sh path/to/my-plugin    # any plugin folder (Cargo.toml + plugin.toml)
#
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-tools --locked
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
dist="$here/dist"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$here/target}"

if [ $# -eq 0 ]; then
    set -- "$here/json-trace" "$here/logcat-otel" "$here/template"
fi

command -v wasm-tools >/dev/null || { echo "wasm-tools not found: cargo install wasm-tools --locked" >&2; exit 1; }
if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx wasm32-unknown-unknown; then
    echo "missing target: rustup target add wasm32-unknown-unknown" >&2
    exit 1
fi

# The string value of `key = "…"` in a TOML file (first one).
toml_value() {
    sed -n "s/^$2[[:space:]]*=[[:space:]]*\"\\([^\"]*\\)\".*/\\1/p" "$1" | head -n 1
}

for dir in "$@"; do
    dir="$(cd "$dir" && pwd)"
    crate="$(toml_value "$dir/Cargo.toml" name)"
    name="$(toml_value "$dir/plugin.toml" name)"
    wasm="$(toml_value "$dir/plugin.toml" wasm)"
    [ -n "$crate" ] && [ -n "$name" ] && [ -n "$wasm" ] || { echo "$dir: no crate name, plugin name or wasm" >&2; exit 1; }
    echo "== $name ($crate)"

    cargo build --release --target wasm32-unknown-unknown --manifest-path "$dir/Cargo.toml"
    core="$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/${crate//-/_}.wasm"

    out="$dist/$name"
    rm -rf "$out" "$dist/$name.zip"
    mkdir -p "$out"
    wasm-tools component new "$core" -o "$out/$wasm"
    wasm-tools validate "$out/$wasm"
    # The app gives a plugin nothing to import but the contract's own types (no
    # functions): refuse one that imports anything else (WASI, say).
    other="$(wasm-tools component wit "$out/$wasm" | grep '^[[:space:]]*import ' | grep -v 'import logapp:telemetry/types@' || true)"
    if [ -n "$other" ]; then
        echo "$name imports something (WASI?): the app will not load it" >&2
        echo "$other" >&2
        exit 1
    fi
    cp "$dir/plugin.toml" "$out/"
    if command -v zip >/dev/null; then
        (cd "$dist" && zip -qr "$name.zip" "$name")
    fi
    echo "   $out"
done
