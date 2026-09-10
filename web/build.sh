#!/usr/bin/env bash
# Build the browser copy of Alterion Open Deck into web/dist.
#
#   web/build.sh            a development build (fast to build, large)
#   web/build.sh --release  the `wasm` profile: size optimised, LTO, then wasm-opt
#
# Needs the wasm32-unknown-unknown target and a wasm-bindgen CLI of the same
# version as the wasm-bindgen crate in Cargo.lock.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(dirname "$here")"
target_dir="${CARGO_TARGET_DIR:-$root/target}"
jobs="${JOBS:-4}"

profile=dev
out_profile=debug
if [[ "${1:-}" == "--release" ]]; then
    profile=wasm
    out_profile=wasm
fi

cd "$root"
cargo build -j "$jobs" --target wasm32-unknown-unknown -p adk-app \
    --bin alterion-open-deck --profile "$profile"

dist="$here/dist"
rm -rf "$dist"
mkdir -p "$dist"
wasm-bindgen --target web --no-typescript --out-dir "$dist" --out-name adk \
    "$target_dir/wasm32-unknown-unknown/$out_profile/alterion-open-deck.wasm"

if [[ "$profile" == wasm ]] && command -v wasm-opt > /dev/null; then
    wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int \
        --enable-sign-ext --enable-mutable-globals --enable-reference-types \
        "$dist/adk_bg.wasm" -o "$dist/adk_bg.wasm"
fi

cp "$here/index.html" "$here/adk-host.js" "$here/host-example.html" "$dist/"
ls -la "$dist"
