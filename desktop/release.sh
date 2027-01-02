#!/bin/sh
# What a new version of the macOS app needs: the disk image, and the list that tells apps about it. Both are signed
# with the key in the keychain of whoever releases. Nothing is published.
set -eu
cd "$(dirname "$0")/.."
node desktop/privacy.mjs
version=$(plutil -extract CFBundleShortVersionString raw desktop/Info.plist)
test "$version" = "$(plutil -extract CFBundleVersion raw desktop/Info.plist)" || { echo 'The two versions in desktop/Info.plist differ.' >&2; exit 1; }
sparkle=$(sh desktop/sparkle.sh)
# Apps take only what is signed with the key they were made with.
test "$("$sparkle/bin/generate_keys" --account inkplane -p)" = "$(plutil -extract SUPublicEDKey raw desktop/Info.plist)" ||
    { echo 'The key in the keychain is not the one in desktop/Info.plist.' >&2; exit 1; }
sh desktop/dmg.sh "$@"
out="$PWD/target/desktop/release-$version"
secret=$(mktemp -d)
staging=$(mktemp -d "$PWD/target/desktop/.release.XXXXXXXX")
trap 'rm -rf "$secret" "$staging/new"; rmdir "$staging"' EXIT
stage="$staging/new"
mkdir "$stage"
cp "target/desktop/Inkplane-$version.dmg" "$stage/"
"$sparkle/bin/generate_keys" --account inkplane -x "$secret/key" >/dev/null
"$sparkle/bin/generate_appcast" --ed-key-file "$secret/key" --maximum-deltas 0 \
    --download-url-prefix "https://github.com/Rasilica/inkplane/releases/download/v$version/" "$stage"
test -s "$stage/appcast.xml"
if test -e "$out"; then
    mv "$out" "$staging/previous"
fi
if ! mv "$stage" "$out"; then
    if test -d "$staging/previous"; then mv "$staging/previous" "$out"; fi
    exit 1
fi
rm -rf "$staging/previous"
echo "To publish: gh release create v$version --latest $out/Inkplane-$version.dmg $out/appcast.xml"
