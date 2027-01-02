#!/bin/sh
# Build the editor as one file that works without a network: engine/target/Inkplane.html
set -eu
cd "$(dirname "$0")"
sh engine/wasm.sh
node engine/notices.mjs --check
node web/bundle.mjs engine/target/inkplane-engine.wasm engine/target/Inkplane.html
