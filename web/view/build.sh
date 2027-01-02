#!/bin/sh
# One self-contained page. No package manager or remote assets.
set -eu
cd "$(dirname "$0")/../.."
sh engine/wasm.sh viewer
node engine/notices.mjs --check
node --check web/view/view.js
node --check web/view/worker.js
node web/view/bundle.mjs
