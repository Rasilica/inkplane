#!/bin/sh
# Print where Sparkle is, which looks for new versions of the app. It is fetched once and has to be the very file named here.
set -eu
cd "$(dirname "$0")/.."
version=2.11.2
sum=5bf1bedbee125ed4de7fa2499969976ba5bd8e2a5bd0c2e3a6ad8757178ac528
dir="$PWD/target/desktop/sparkle-$version"
if [ ! -d "$dir" ]; then
    mkdir -p target/desktop
    fresh=$(mktemp -d "$PWD/target/desktop/sparkle.XXXXXX")
    trap 'rm -rf "$fresh"' EXIT
    curl -sSfL --proto '=https' -o "$fresh/sparkle.tar.xz" "https://github.com/sparkle-project/Sparkle/releases/download/$version/Sparkle-$version.tar.xz"
    echo "$sum  $fresh/sparkle.tar.xz" | shasum -a 256 -c - >&2
    mkdir "$fresh/all"
    tar -xf "$fresh/sparkle.tar.xz" -C "$fresh/all"
    mv "$fresh/all" "$dir"
fi
echo "$dir"
