#!/bin/sh
# Makes `.patch/quickjs-jit-stdlib`, which `.cargo/config.toml` `[patch.crates-io]` points at.
# Run it BEFORE any cargo / nsh command in this directory (cargo refuses a patch path that
# does not exist). Why: see spike-results/nsh-rust-spike.md, item 5.
#
# quickjs-jit-stdlib 0.14.2 (pulled in by nsh-engine, which the CLI-generated workspace and
# nsh-testing always include) requires `rsa ^0.10.0-rc.19` with the feature `rsa/sha2`; russh
# >= 0.63 requires the final `rsa ^0.10`, which has no such feature, so Cargo cannot unify
# them. The patch asks QuickJS's crate for `rsa 0.10` without the feature. Its RSA code
# (WebCrypto, unused by a pure Rust app) compiles against rsa 0.10.0 as is.
set -eu
cd "$(dirname "$0")/.."
SRC=$(ls -d "$HOME"/.cargo/registry/src/*/quickjs-jit-stdlib-0.14.2 2>/dev/null | head -1 || true)
if [ -z "$SRC" ]; then
  # fetch it into the registry cache first, in a scratch crate
  T=$(mktemp -d)
  printf '[package]\nname="x"\nversion="0.0.0"\nedition="2021"\n[workspace]\n[dependencies]\nquickjs-jit-stdlib="=0.14.2"\n' > "$T/Cargo.toml"
  mkdir "$T/src" && : > "$T/src/lib.rs"
  (cd "$T" && cargo fetch)
  SRC=$(ls -d "$HOME"/.cargo/registry/src/*/quickjs-jit-stdlib-0.14.2 | head -1)
fi
rm -rf .patch/quickjs-jit-stdlib
mkdir -p .patch
cp -R "$SRC" .patch/quickjs-jit-stdlib
python3 - <<'PY'
p = ".patch/quickjs-jit-stdlib/Cargo.toml"
s = open(p).read()
s = s.replace('    "rsa/sha2",\n', '')
i = s.index('[dependencies.rsa]')
s = s[:i] + s[i:].replace('0.10.0-rc.19', '0.10', 1)
open(p, 'w').write(s)
PY
echo "patched $SRC -> .patch/quickjs-jit-stdlib"
