#!/bin/sh
# Keep trial preferences and the update feed separate from installed copies.
set -eu
cd "$(dirname "$0")/.."
dir=target/desktop
beta="$dir/Inkplane Beta.app"
test ! -e "$beta" || { echo 'Move the existing beta before rebuilding.' >&2; exit 1; }
stage=$(mktemp -d "$dir/beta.XXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/Inkplane Beta.app"
ditto "$dir/Inkplane.app" "$app"
plist="$app/Contents/Info.plist"
plutil -replace CFBundleIdentifier -string dev.inkplane.desktop.beta "$plist"
for field in CFBundleDisplayName CFBundleName; do
    plutil -replace "$field" -string 'Inkplane Beta' "$plist"
done
if plutil -extract SUFeedURL raw "$plist" >/dev/null 2>&1; then
    plutil -remove SUFeedURL "$plist"
fi
plutil -remove CFBundleDocumentTypes "$plist"
codesign --force --options runtime --entitlements desktop/Inkplane.entitlements --sign - "$app"
codesign --verify --deep --strict --all-architectures "$app"
test "$(plutil -extract CFBundleIdentifier raw "$plist")" = dev.inkplane.desktop.beta
if plutil -extract SUFeedURL raw "$plist" >/dev/null 2>&1; then exit 1; fi
mv "$app" "$beta"
