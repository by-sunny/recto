#!/bin/bash
set -euo pipefail

if [ $# -ne 3 ]; then
    echo "usage: stage.sh PROGRAM FOLDER LICENCE_FOLDER" >&2
    echo "example: stage.sh target/release/recto build/usr share/licenses/recto" >&2
    exit 1
fi

program=$1
target=$2
licences=$target/$3
packaging=$(cd "$(dirname "$0")/.." && pwd)
name=io.github.by_sunny.recto
icons=$packaging/icons
theme=$target/share/icons/hicolor
moment=${SOURCE_DATE_EPOCH:-$(git -C "$packaging" log -1 --format=%ct)}
day=$(date --utc --date="@$moment" +%F)
version=$("$packaging/version.sh")

if [ ! -x "$program" ]; then
    echo "$program is not a program" >&2
    exit 1
fi

install -Dm755 "$program" "$target/bin/recto"
install -Dm644 "$packaging/linux/$name.desktop" "$target/share/applications/$name.desktop"
install -d "$target/share/metainfo"
sed "s/@VERSION@/$version/; s/@DATE@/$day/" "$packaging/linux/$name.metainfo.xml" \
    > "$target/share/metainfo/$name.metainfo.xml"
chmod 644 "$target/share/metainfo/$name.metainfo.xml"

for size in 16 24 32 48 64 128 256 512; do
    folder=$theme/${size}x$size
    install -Dm644 "$icons/png/icon-$size.png" "$folder/apps/$name.png"
    install -Dm644 "$icons/document/png/document-$size.png" "$folder/mimetypes/application-pdf.png"
done
install -Dm644 "$icons/icon-plain.svg" "$theme/scalable/apps/$name.svg"
install -Dm644 "$icons/document/document-plain.svg" "$theme/scalable/mimetypes/application-pdf.svg"
install -Dm644 "$icons/icon-symbolic.svg" "$theme/symbolic/apps/$name-symbolic.svg"

python3 "$packaging/licences.py" "$licences"
chmod 644 "$licences"/*.txt
