#!/bin/sh
set -eu
manifest=$(dirname "$0")/../Cargo.toml
version=$(sed -n 's/^version = "\([0-9][0-9.]*\)"$/\1/p' "$manifest" | head -n 1)
[ -n "$version" ] || { echo "no version found in $manifest" >&2; exit 1; }
echo "$version"
