#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
dir="$PWD/target/desktop"
mkdir -p "$dir/tmp"
export TMPDIR="$dir/tmp"
rustc --edition=2024 -D warnings --test desktop/src/lib.rs -o "$dir/storage-tests"
"$dir/storage-tests"
node --test desktop/test/*.test.mjs
if [ "$(uname -s)" = Darwin ]; then
    sh desktop/build.sh "$@"
    sparkle=$(sh desktop/sparkle.sh)
    swiftc -parse-as-library -warnings-as-errors -module-cache-path "$dir/modules" \
        -D INKPLANE_TEST -import-objc-header desktop/src/Bridge.h desktop/src/*.swift desktop/test/Storage.swift \
        -F "$sparkle" -framework Sparkle -Xlinker -rpath -Xlinker "$sparkle" \
        "$dir/libinkfiles-$(uname -m).a" -o "$dir/native-tests"
    "$dir/native-tests"
    node desktop/test/relay.mjs "$dir/Inkplane.app/Contents/MacOS/Inkplane"
fi
