#!/bin/bash
set -euo pipefail

if [ $# -ne 3 ]; then
    echo "usage: appdir.sh PROGRAM LIBRARY_FOLDER APPDIR" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
folder=$3
name=io.github.by_sunny.recto

"$here/stage.sh" "$1" "$folder/usr" share/doc/recto
install -m644 "$here/appimage/runtime.txt" "$folder/usr/share/doc/recto/APPIMAGE-RUNTIME.txt"
install -m644 "$here/appimage/libxcb.txt" "$folder/usr/share/doc/recto/LIBXCB.txt"
install -m644 "$here/appimage/libxkbcommon.txt" "$folder/usr/share/doc/recto/LIBXKBCOMMON.txt"

for library in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
    install -Dm755 "$2/$library" "$folder/usr/lib/$library"
    patchelf --force-rpath --set-rpath '$ORIGIN' "$folder/usr/lib/$library"
done
patchelf --force-rpath --set-rpath '$ORIGIN/../lib' "$folder/usr/bin/recto"

ln -s usr/bin/recto "$folder/AppRun"
ln -s "usr/share/applications/$name.desktop" "$folder/$name.desktop"
install -m644 "$here/../icons/png/icon-256.png" "$folder/$name.png"
ln -s "$name.png" "$folder/.DirIcon"
