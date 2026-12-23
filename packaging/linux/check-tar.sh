#!/bin/bash
set -euo pipefail

if [ $# -ne 2 ]; then
    echo "usage: check-tar.sh ARCHIVE REPORT_FOLDER" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
archive=$(realpath "$1")
report=$(realpath --canonicalize-missing "$2")
name=io.github.by_sunny.recto
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
    echo "FAILED: $1" >&2
    exit 1
}

data_of_the_system=${XDG_DATA_DIRS:-/usr/local/share:/usr/share}
unset XDG_CONFIG_HOME XDG_STATE_HOME XDG_CACHE_HOME XDG_DATA_HOME XDG_CURRENT_DESKTOP DESKTOP_SESSION
unset KDE_FULL_SESSION GNOME_DESKTOP_SESSION_ID
export HOME=$work/home XDG_DATA_DIRS=$work/system XDG_CONFIG_DIRS=$work/etc
mkdir -p "$HOME/.local/share/recto/signatures" "$work/system/applications" "$work/etc"
echo kept > "$HOME/.local/share/recto/signatures/kept"
cat > "$work/system/applications/other-viewer.desktop" <<'ENTRY'
[Desktop Entry]
Type=Application
Name=Other viewer
Exec=/usr/bin/env %f
MimeType=application/pdf;
ENTRY
update-desktop-database "$work/system/applications"
default_program() { xdg-mime query default application/pdf; }
[ "$(default_program)" = other-viewer.desktop ] || fail "the test has no default program: $(default_program)"

tar --extract --file "$archive" --directory "$work"
folder=$(echo "$work"/recto-*-linux-x86_64)
"$folder/install.sh"
"$folder/install.sh" > /dev/null
rm -rf "$folder"

entry=$HOME/.local/share/applications/$name.desktop
desktop-file-validate "$entry" || fail "the menu entry is not valid"
program=$(sed -n 's/^Exec=\([^ ]*\) %F$/\1/p' "$entry")
[ -x "$program" ] || fail "the menu entry starts $program, which does not exist"
grep -q "^$name.desktop;\|=$name.desktop;" "$HOME/.local/share/applications/mimeinfo.cache" \
    || fail "Recto is not offered for PDF documents"
[ "$(default_program)" = other-viewer.desktop ] || fail "PDF documents now open with $(default_program)"
echo "ok: installed twice, offered for PDF documents, the default program is still the other one"

XDG_DATA_DIRS=$data_of_the_system XDG_CONFIG_DIRS=/etc/xdg \
    python3 "$here/../check/start.py" "$program" "$report"

"$HOME/.local/share/doc/recto/uninstall.sh"
[ "$(default_program)" = other-viewer.desktop ] || fail "PDF documents now open with $(default_program)"
left=$(find "$HOME" -type f ! -path "$HOME/.config/mimeapps.list" ! -path "$HOME/.cache/*" \
    ! -path "$HOME/.local/share/applications/*.cache" | sort)
[ "$left" = "$HOME/.local/share/recto/signatures/kept" ] || fail "left after removal: $left"
echo "ok: removed without a trace, the signatures of the user are untouched"
