#!/bin/bash
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: arch.sh OUTPUT_FOLDER" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
output=$(mkdir -p "$1" && cd "$1" && pwd)
version=$("$here/../version.sh")
source=recto-$version.tar.gz

git -C "$root" archive --prefix="recto-$version/" --format=tar.gz --output="$output/$source" HEAD
digest=$(sha256sum "$output/$source" | cut -d' ' -f1)
sed "s/@VERSION@/$version/; s/@DIGEST@/$digest/" "$here/arch/PKGBUILD" > "$output/PKGBUILD"
echo "$output/PKGBUILD"
