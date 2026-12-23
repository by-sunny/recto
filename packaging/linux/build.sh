#!/bin/bash
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: build.sh OUTPUT_FOLDER" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
output=$(mkdir -p "$1" && cd "$1" && pwd)
cargo=${CARGO_HOME:-$HOME/.cargo}
rustup=${RUSTUP_HOME:-$HOME/.rustup}
image=recto-linux-build

docker build --tag "$image" "$here/container"
inside() {
    docker run --rm --user "$(id -u):$(id -g)" --workdir "$root" \
        --volume "$root:$root" --volume "$output:$output" \
        --volume "$cargo:$cargo" --volume "$rustup:$rustup" \
        --env HOME="$HOME" --env CARGO_HOME="$cargo" --env RUSTUP_HOME="$rustup" \
        --env CARGO_TARGET_DIR="$root/target" --env CARGO_TERM_COLOR --env CARGO_INCREMENTAL \
        --env PATH="$cargo/bin:/usr/bin:/usr/sbin" "$image" "$@"
}

inside cargo build --release --locked --package recto
install -Dm755 "$root/target/release/recto" "$output/recto"
inside bash -c 'mkdir -p "$1/libraries" && cp --dereference "${@:2}" "$1/libraries/"' libraries "$output" \
    /usr/lib64/libxkbcommon.so.0 /usr/lib64/libxkbcommon-x11.so.0 /usr/lib64/libxcb-xkb.so.1
"$here/check-program.sh" "$output/recto"
