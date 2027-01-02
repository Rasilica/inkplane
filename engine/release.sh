# Sourced by cli.sh and wasm.sh before changing directory.
registry=${CARGO_HOME:-$HOME/.cargo}
if [ -d "$registry" ]; then
    registry=$(CDPATH='' cd -P "$registry" && pwd)
    export CARGO_HOME="$registry"
fi
CDPATH='' cd -P "$(dirname "$0")" || exit 1
# Cargo splits RUSTFLAGS at spaces, including those inside directory names.
sep=$(printf '\037')
flags=${CARGO_ENCODED_RUSTFLAGS-$(printf '%s' "${RUSTFLAGS-}" | tr ' ' '\037')}
export CARGO_ENCODED_RUSTFLAGS="${flags:+$flags$sep}--remap-path-prefix=$PWD=.$sep--remap-path-prefix=$registry=cargo"

build_release() {
    binary=$1
    shift
    cargo build --release --locked --target-dir target "$@"
    sh tests/no-paths.sh "$binary" "$PWD" "$registry"
}
