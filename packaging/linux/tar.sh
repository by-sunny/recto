#!/bin/bash
set -euo pipefail

if [ $# -ne 2 ]; then
    echo "usage: tar.sh PROGRAM OUTPUT_FOLDER" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
output=$(mkdir -p "$2" && cd "$2" && pwd)
folder=recto-$("$here/../version.sh")-linux-x86_64
moment=${SOURCE_DATE_EPOCH:-$(git -C "$here" log -1 --format=%ct)}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

"$here/stage.sh" "$1" "$work/$folder" share/doc/recto
install -m755 "$here/install.sh" "$here/uninstall.sh" "$work/$folder/"
install -m644 "$here/INSTALL.txt" "$work/$folder/"
tar --create --directory "$work" --sort=name --owner=0 --group=0 --numeric-owner \
    --mtime="@$moment" --format=gnu "$folder" | gzip -9 --no-name > "$output/$folder.tar.gz"
echo "$output/$folder.tar.gz"
