#!/bin/sh
# Build the native CLI for distribution.
set -eu
. "$(dirname "$0")/release.sh"
build_release target/release/inkplane -p inkplane-cli
