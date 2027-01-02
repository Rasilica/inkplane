#!/bin/sh
# Build the engine for the browser: target/inkplane-engine.wasm
set -eu
. "$(dirname "$0")/release.sh"
# ZIP passwords are unused. Avoid pulling in wasm-bindgen for random numbers.
export CARGO_ENCODED_RUSTFLAGS="$CARGO_ENCODED_RUSTFLAGS${sep}--cfg=getrandom_backend=\"unsupported\"${sep}-Ctarget-feature=+simd128${sep}-Clink-arg=-zstack-size=4194304"
wasm=target/wasm32-unknown-unknown/release/inkplane_engine.wasm
case "${1:-engine}" in
    engine) output=target/inkplane-engine.wasm; set -- ;;
    viewer) output=target/inkplane-viewer.wasm; set -- --features viewer ;;
    *) echo "usage: sh engine/wasm.sh [engine|viewer]" >&2; exit 2 ;;
esac
build_release "$wasm" --target wasm32-unknown-unknown --lib "$@"
cp "$wasm" "$output"
