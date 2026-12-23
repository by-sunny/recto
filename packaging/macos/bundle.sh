#!/bin/bash
set -euo pipefail

if [ $# -ne 2 ]; then
    echo "usage: bundle.sh PROGRAM FOLDER" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
contents=$2/Recto.app/Contents
version=$("$here/../version.sh")
oldest=$(cat "$here/oldest-system.txt")

mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$1" "$contents/MacOS/recto"
chmod 755 "$contents/MacOS/recto"
sed "s/@VERSION@/$version/; s/@OLDEST@/$oldest/" "$here/Info.plist" > "$contents/Info.plist"
printf 'APPL????' > "$contents/PkgInfo"
cp "$here/../icons/macos/icon.icns" "$here/../icons/macos/document.icns" "$contents/Resources/"
python3 "$here/../licences.py" "$contents/Resources/licences"
