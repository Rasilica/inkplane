#!/bin/sh
# Disk image with the app for Apple silicon and Intel. It is signed without an identity, so macOS
# asks before it is opened for the first time. Nothing is published.
set -eu
cd "$(dirname "$0")/.."
dir="$PWD/target/desktop"
# The newest release on GitHub tells about itself in this file.
FEED=https://github.com/Rasilica/inkplane/releases/latest/download/appcast.xml ARCHS='arm64 x86_64' sh desktop/build.sh "$@"
image="$dir/Inkplane-$(plutil -extract CFBundleShortVersionString raw desktop/Info.plist).dmg"
stage=$(mktemp -d "$dir/image.XXXXXX")
trap 'rm -rf "$stage"' EXIT
chmod 755 "$stage"
ditto "$dir/Inkplane.app" "$stage/Inkplane.app"
ln -s /Applications "$stage/Applications"
cp desktop/first-open.txt "$stage/처음 여는 방법 (Read me first).txt"
hdiutil create -quiet -ov -fs HFS+ -volname Inkplane -srcfolder "$stage" -format UDZO "$image"
hdiutil verify -quiet "$image"
(cd "$dir" && shasum -a 256 "$(basename "$image")" | tee "$image.sha256")
echo "target/desktop/$(basename "$image")"
