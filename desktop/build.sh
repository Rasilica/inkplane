#!/bin/sh
# Local macOS app for this computer, or for all of `ARCHS`. No installation, signing identity or publication.
# It looks for new versions at the address `FEED`, and nowhere without one.
set -eu
cd "$(dirname "$0")/.."
test "$(uname -s)" = Darwin || { echo "This app needs macOS." >&2; exit 1; }
case "${1:-}" in
    '') sh window.sh ;;
    --built) test -s engine/target/Inkplane.html ;;
    *) echo 'usage: sh desktop/build.sh [--built]' >&2; exit 2 ;;
esac
dir="$PWD/target/desktop"
dest="$dir/Inkplane.app/Contents"
# Never ship old files or write through a link in a previously built app.
check_app() {
    [ -e "$dir/Inkplane.app" ] || [ -L "$dir/Inkplane.app" ] || return 0
    extra=$(cd "$dir" && find Inkplane.app ! \( \
        -type d \( -path Inkplane.app -o -path Inkplane.app/Contents \
        -o -path Inkplane.app/Contents/MacOS -o -path Inkplane.app/Contents/Resources \
        -o -path Inkplane.app/Contents/Frameworks -o -path Inkplane.app/Contents/_CodeSignature \) \
        -o -type d -path 'Inkplane.app/Contents/Frameworks/Sparkle.framework' -prune \
        -o -type f -links 1 \( -path Inkplane.app/Contents/Info.plist \
        -o -path Inkplane.app/Contents/MacOS/Inkplane -o -path Inkplane.app/Contents/Resources/Inkplane.html \
        -o -path Inkplane.app/Contents/Resources/Inkplane.icns -o -path Inkplane.app/Contents/Resources/Sparkle.txt \
        -o -path Inkplane.app/Contents/_CodeSignature/CodeResources \) \) -print)
    if [ -n "$extra" ]; then
        echo 'Unexpected contents in target/desktop/Inkplane.app. Move the app aside and build again.' >&2
        exit 1
    fi
}
check_app
sparkle=$(sh desktop/sparkle.sh)
mkdir -p "$dir/modules" "$dest/MacOS" "$dest/Resources" "$dest/Frameworks"
export MACOSX_DEPLOYMENT_TARGET=14.0
ARCHS=${ARCHS:-$(uname -m)}
set --
for arch in $ARCHS; do
    rustc --edition=2024 -D warnings -C opt-level=s -C panic=abort --crate-name inkfiles --crate-type staticlib \
        --target "$(echo "$arch" | sed s/arm64/aarch64/)-apple-darwin" \
        --remap-path-prefix "$PWD=." desktop/src/lib.rs -o "$dir/libinkfiles-$arch.a"
    swiftc -target "$arch-apple-macosx14.0" -parse-as-library -warnings-as-errors -Osize \
        -file-prefix-map "$PWD=." -debug-prefix-map "$PWD=." -module-cache-path "$dir/modules" \
        -import-objc-header desktop/src/Bridge.h desktop/src/*.swift "$dir/libinkfiles-$arch.a" \
        -F "$sparkle" -framework Sparkle -Xlinker -rpath -Xlinker @executable_path/../Frameworks \
        -Xlinker -dead_strip -Xlinker -S -Xlinker -x -o "$dir/Inkplane-$arch"
    set -- "$@" "$dir/Inkplane-$arch"
done
lipo -create "$@" -output "$dir/Inkplane"
sh engine/tests/no-paths.sh "$dir/Inkplane" "$PWD" "${CARGO_HOME:-$HOME/.cargo}"
node --check desktop/attach.mjs
node --check desktop/bridge.mjs
node desktop/bundle.mjs engine/target/Inkplane.html "$dir/Inkplane.html"
swift -module-cache-path "$dir/modules" desktop/icon.swift "$dir/Inkplane.iconset"
iconutil -c icns "$dir/Inkplane.iconset" -o "$dest/Resources/Inkplane.icns"
plutil -lint desktop/Info.plist
cp desktop/Info.plist "$dest/"
[ -z "${FEED:-}" ] || plutil -insert SUFeedURL -string "$FEED" "$dest/Info.plist"
mv "$dir/Inkplane.html" "$dest/Resources/"
mv "$dir/Inkplane" "$dest/MacOS/"
cp "$sparkle/LICENSE" "$dest/Resources/Sparkle.txt"
# Parts of Sparkle for apps in a sandbox and for compilers stay out.
part="$dest/Frameworks/Sparkle.framework"
rm -rf "$part"
ditto "$sparkle/Sparkle.framework" "$part"
for name in XPCServices Headers PrivateHeaders Modules; do rm -rf "$part/$name" "$part/Versions/B/$name"; done
codesign --force --options runtime --sign - "$part"
# A seal without an identity: macOS runs the app only while nothing in it is changed.
codesign --force --options runtime --entitlements desktop/Inkplane.entitlements --sign - "$dir/Inkplane.app"
codesign --verify --deep --strict --all-architectures "$dir/Inkplane.app"
check_app
echo 'target/desktop/Inkplane.app'
