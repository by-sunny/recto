#!/bin/bash
set -euo pipefail

if [ $# -ne 2 ]; then
    echo "usage: deb.sh PROGRAM OUTPUT_FOLDER" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
output=$(mkdir -p "$2" && cd "$2" && pwd)
version=$("$here/../version.sh")
maintainer="Sunny <160120834+by-sunny@users.noreply.github.com>"
package=$output/recto_${version}_amd64.deb
moment=${SOURCE_DATE_EPOCH:-$(git -C "$here" log -1 --format=%ct)}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

glibc=$(objdump -T "$1" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n 1 | cut -d_ -f2)
"$here/stage.sh" "$1" "$work/data/usr" share/doc/recto
documents=$work/data/usr/share/doc/recto
{
    echo "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"
    echo "Upstream-Name: Recto"
    echo "Comment:"
    echo " The licences of all components are in /usr/share/doc/recto/THIRD-PARTY.txt."
    echo " The models for text recognition are described in"
    echo " /usr/share/doc/recto/TEXT-RECOGNITION-ORIGIN.txt."
    echo
    echo "Files: *"
    echo "Copyright: 2026 Sunny"
    echo "License: GPL-3+"
    echo " Recto is free software: you can redistribute it and/or modify it under the"
    echo " terms of the GNU General Public License as published by the Free Software"
    echo " Foundation, either version 3 of the License, or (at your option) any later"
    echo " version. It comes without any warranty."
    echo " ."
    echo " The full text is in /usr/share/common-licenses/GPL-3."
} > "$documents/copyright"
{
    echo "recto ($version) unstable; urgency=medium"
    echo
    echo "  * Package of Recto $version."
    echo
    echo " -- $maintainer  $(LC_ALL=C date --utc --date="@$moment" -R)"
} | gzip -9 --no-name > "$documents/changelog.gz"
rm "$documents/LICENSE.txt"
find "$documents" -type f -exec chmod 644 {} +

size=$(du --summarize --apparent-size --block-size=1024 "$work/data" | cut -f1)
mkdir "$work/control"
cat > "$work/control/control" <<CONTROL
Package: recto
Version: $version
Architecture: amd64
Maintainer: $maintainer
Installed-Size: $size
Depends: libc6 (>= $glibc), libgcc-s1, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libegl1
Recommends: libvulkan1, mesa-vulkan-drivers | vulkan-icd, libwayland-client0, libwayland-egl1, xdg-desktop-portal, xdg-utils
Suggests: cups
Section: text
Priority: optional
Description: viewer for PDF documents with annotations and forms
 Recto opens PDF documents in tabs. It searches, highlights, draws, adds
 notes, text and pictures, fills in forms and saves the result in the file.
 .
 Printed and handwritten text in scanned pages is recognized on the computer
 itself. Signatures are added as pictures, digital signatures are not
 supported.
CONTROL
(cd "$work/data" && find usr -type f -print0 | sort -z | xargs -0 md5sum) > "$work/control/md5sums"

pack() {
    tar --create --directory "$work/$1" --sort=name --owner=0 --group=0 --numeric-owner \
        --mtime="@$moment" --format=gnu . | xz -6 --threads=2 > "$work/$1.tar.xz"
}
pack control
pack data
echo 2.0 > "$work/debian-binary"
rm -f "$package"
(cd "$work" && ar qcD "$package" debian-binary control.tar.xz data.tar.xz)
echo "$package"
