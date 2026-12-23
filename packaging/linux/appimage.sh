#!/bin/bash
set -euo pipefail

if [ $# -ne 3 ]; then
    echo "usage: appimage.sh PROGRAM LIBRARY_FOLDER OUTPUT_FOLDER" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
output=$(mkdir -p "$3" && cd "$3" && pwd)
package=$output/Recto-$("$here/../version.sh")-x86_64.AppImage
runtime=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
digest=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
moment=${SOURCE_DATE_EPOCH:-$(git -C "$here" log -1 --format=%ct)}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

"$here/appdir.sh" "$1" "$2" "$work/AppDir"
curl --fail --silent --show-error --location --retry 3 --output "$work/runtime" "$runtime"
echo "$digest  $work/runtime" | sha256sum --check --quiet
SOURCE_DATE_EPOCH=$moment mksquashfs "$work/AppDir" "$work/content" \
    -all-root -noappend -no-progress -quiet -comp zstd -Xcompression-level 19 -b 256K
cat "$work/runtime" "$work/content" > "$package"
chmod 755 "$package"
echo "$package"
