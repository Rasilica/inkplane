#!/bin/sh
# Local release checks only. No network or publishing.
set -eu
cd "$(dirname "$0")"
export CARGO_NET_OFFLINE=true
for manifest in Cargo.toml fig/Cargo.toml; do
  cargo fmt --manifest-path "$manifest" --check
  cargo test --locked --offline --manifest-path "$manifest"
  cargo clippy --locked --offline --manifest-path "$manifest" --all-targets -- -D warnings
done
cargo clippy --locked --offline --target wasm32-unknown-unknown -- -D warnings
node tests/sdk.cjs
sh package.sh
work=$(mktemp -d target/audit.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
version=$(node -p "require('fs').readFileSync('Cargo.toml','utf8').match(/^version = \"([^\"]+)\"/m)[1]")
unzip -q "target/Inkplane-$version.zip" -d "$work/editor"
mkdir "$work/source"
git ls-files -z > "$work/manifest"
test -s "$work/manifest"
tar -cf "$work/files.tar" --null -T "$work/manifest"
tar -xf "$work/files.tar" -C "$work/source"
rm "$work/files.tar" "$work/manifest"
test -f "$work/source/Cargo.toml"
test ! -e "$work/source/SPEC.md"
gitleaks dir --no-banner --redact "$work"
(cd "$work/source" && zip -Xqr "../source.zip" .)
mv "$work/source.zip" "target/Inkplane-$version-source.zip"
(cd target && shasum -a 256 "Inkplane-$version-source.zip" > "Inkplane-$version-source.zip.sha256")
