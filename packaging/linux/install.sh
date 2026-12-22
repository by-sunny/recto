#!/bin/sh
set -eu

here=$(cd "$(dirname "$0")" && pwd)
name=io.github.by_sunny.recto
data=${XDG_DATA_HOME:-$HOME/.local/share}
programs=$HOME/.local/bin
documents=$data/doc/recto
list=$documents/installed-files.txt
entry=$data/applications/$name.desktop

if [ "$(id -u)" -eq 0 ]; then
    echo "This script installs Recto for one user. Please start it without administrator rights." >&2
    exit 1
fi
case $programs in
    *[!A-Za-z0-9/._-]*)
        echo "The path $programs contains characters that a desktop entry cannot hold." >&2
        echo "Recto can still be started directly: $here/bin/recto" >&2
        exit 1
        ;;
esac

default_program() {
    if command -v xdg-mime > /dev/null; then
        xdg-mime query default application/pdf 2> /dev/null || true
    fi
}

before=$(default_program)
if [ -x "$documents/uninstall.sh" ] && [ -f "$list" ]; then
    "$documents/uninstall.sh" --quiet
fi

mkdir -p "$programs" "$documents"
: > "$list"
place() {
    mkdir -p "$(dirname "$2")"
    cp "$1" "$2.new"
    chmod "$3" "$2.new"
    mv -f "$2.new" "$2"
    printf '%s\n' "$2" >> "$list"
}

place "$here/bin/recto" "$programs/recto" 755
cd "$here/share"
find . -type f | sed 's|^\./||' | sort | while IFS= read -r file; do
    place "$here/share/$file" "$data/$file" 644
done
place "$here/uninstall.sh" "$documents/uninstall.sh" 755
sed "s|^Exec=recto|Exec=$programs/recto|" "$entry" > "$entry.new"
mv -f "$entry.new" "$entry"

if command -v update-desktop-database > /dev/null; then
    update-desktop-database "$data/applications" 2> /dev/null || true
fi
if [ -f "$data/icons/hicolor/icon-theme.cache" ] && command -v gtk-update-icon-cache > /dev/null; then
    gtk-update-icon-cache --quiet --force --ignore-theme-index "$data/icons/hicolor" || true
fi

after=$(default_program)
if [ -n "$before" ] && [ "$before" != "$after" ] && [ "$after" = "$name.desktop" ]; then
    mkdir -p "${XDG_CONFIG_HOME:-$HOME/.config}"
    xdg-mime default "$before" application/pdf
    after=$(default_program)
fi

echo "Recto is installed in $programs/recto."
if [ -n "$before" ] && [ "$after" = "$before" ] && [ "$after" != "$name.desktop" ]; then
    echo "PDF documents still open with ${after%.desktop}. Recto is in the list under \"Open with\"."
fi
case ":$PATH:" in
    *":$programs:"*) ;;
    *) echo "The folder $programs is not in PATH, so \"recto\" in a terminal needs the whole path." ;;
esac
echo "To remove it: $documents/uninstall.sh"
