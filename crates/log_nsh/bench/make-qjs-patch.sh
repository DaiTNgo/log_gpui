#!/bin/sh
# Makes `.patch/quickjs-jit-stdlib`, which `.cargo/config.toml` `[patch.crates-io]` points at.
# Run it BEFORE the first cargo / nsh command in this directory (cargo refuses a patch path
# that does not exist), on a dev machine and on CI. Why: crates/log_nsh/README.md.
#
# quickjs-jit-stdlib 0.14.2 (pulled in by nsh-engine, which nsh-testing and the workspace the
# nsh CLI generates always include) asks for `rsa ^0.10.0-rc.19` with the feature `rsa/sha2`.
# log_core pins russh =0.66.1, which asks for `rsa ^0.10` (final, no `sha2` feature), so Cargo cannot unify them.
# The patch asks QuickJS's crate for the `rsa` russh has (RSA_REQ), without the feature. Its RSA
# code (WebCrypto, unused by a pure Rust app) has to compile against that `rsa`.
set -eu
cd "$(dirname "$0")/.."
VERSION=0.14.2
RSA_REQ="${RSA_REQ:-^0.10.0}"
SRC=$(ls -d "$HOME"/.cargo/registry/src/*/quickjs-jit-stdlib-$VERSION 2>/dev/null | head -1 || true)
if [ -z "$SRC" ]; then
  # fetch it into the registry cache first, in a scratch crate
  T=$(mktemp -d)
  printf '[package]\nname="x"\nversion="0.0.0"\nedition="2021"\n[workspace]\n[dependencies]\nquickjs-jit-stdlib="=%s"\n' "$VERSION" > "$T/Cargo.toml"
  mkdir "$T/src" && : > "$T/src/lib.rs"
  (cd "$T" && cargo fetch)
  SRC=$(ls -d "$HOME"/.cargo/registry/src/*/quickjs-jit-stdlib-$VERSION | head -1)
fi
rm -rf .patch/quickjs-jit-stdlib
mkdir -p .patch
cp -R "$SRC" .patch/quickjs-jit-stdlib
# portable (BSD/GNU awk, Git Bash): no sed -i, no python
awk -v req="$RSA_REQ" '
  /^    "rsa\/sha2",$/ { next }
  /^\[dependencies\.rsa\]$/ { in_rsa = 1 }
  in_rsa && /^version = / { sub(/"[^"]*"/, "\"" req "\""); in_rsa = 0 }
  { print }
' "$SRC/Cargo.toml" > .patch/quickjs-jit-stdlib/Cargo.toml
echo "patched $SRC -> .patch/quickjs-jit-stdlib (rsa $RSA_REQ)"
# With `rsa =0.10.0-rc.18` (pkcs1 0.8.0-rc.4) `RsaPublicKey` / `RsaPrivateKey` have no type
# parameter any more (7 call sites in the WebCrypto provider); drop it.
F=.patch/quickjs-jit-stdlib/src/llrt/llrt_crypto/provider/rust/mod.rs
if [ "$RSA_REQ" = "=0.10.0-rc.18" ]; then
  sed -e 's/RsaPublicKey::<der::asn1::UintRef>::/RsaPublicKey::/g' \
      -e 's/RsaPrivateKey::<der::asn1::UintRef>::/RsaPrivateKey::/g' "$F" > "$F.new"
  mv "$F.new" "$F"
  echo "patched $F for pkcs1 0.8.0-rc.4"
fi
