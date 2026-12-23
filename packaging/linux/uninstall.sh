#!/bin/sh
set -eu

quiet=no
if [ "${1:-}" = "--quiet" ]; then
    quiet=yes
fi
data=${XDG_DATA_HOME:-$HOME/.local/share}
list=$data/doc/recto/installed-files.txt

if [ ! -f "$list" ]; then
    echo "Recto is not installed for this user: $list is missing." >&2
    exit 1
fi

remove_empty_folders() {
    folder=$(dirname "$1")
    while [ "$folder" != "$data" ] && [ "$folder" != "$HOME/.local/bin" ]; do
        rmdir "$folder" 2> /dev/null || break
        folder=$(dirname "$folder")
    done
}

while IFS= read -r file; do
    case $file in
        */../*) echo "skipped: $file" >&2 ;;
        "$HOME/.local/bin/recto" | "$data"/*)
            rm -f "$file"
            remove_empty_folders "$file"
            ;;
        *) echo "skipped: $file" >&2 ;;
    esac
done < "$list"
rm -f "$list"
remove_empty_folders "$list"

if command -v update-desktop-database > /dev/null && [ -d "$data/applications" ]; then
    update-desktop-database "$data/applications" 2> /dev/null || true
fi
if [ -f "$data/icons/hicolor/icon-theme.cache" ] && command -v gtk-update-icon-cache > /dev/null; then
    gtk-update-icon-cache --quiet --force --ignore-theme-index "$data/icons/hicolor" || true
fi

if [ "$quiet" = no ]; then
    echo "Recto is removed. These folders stay if they exist, delete them to forget everything:"
    echo "  settings: ${XDG_CONFIG_HOME:-$HOME/.config}/recto"
    echo "  recent documents and unsaved changes: ${XDG_STATE_HOME:-$HOME/.local/state}/recto"
    echo "  signatures: $data/recto"
    echo "  recognised text: ${XDG_CACHE_HOME:-$HOME/.cache}/recto"
fi
