#!/bin/bash
set -euo pipefail

if [ $# -ne 2 ]; then
    echo "usage: check.sh DISK_IMAGE REPORT_FOLDER" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
report=$(mkdir -p "$2" && cd "$2" && pwd)
place=$HOME/Applications
work=$(mktemp -d)
mounted=no
clean_up() {
    [ "$mounted" = no ] || hdiutil detach -quiet -force "$work/image" || true
    rm -rf "$work"
}
trap clean_up EXIT

fail() {
    echo "FAILED: $1" >&2
    exit 1
}

before=$(swift "$here/handlers.swift" | sed -n 's/^default //p')
mkdir "$work/image"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/image" "$1"
mounted=yes
[ "$(readlink "$work/image/Applications")" = /Applications ] || fail "the link to the applications folder is missing"
mkdir -p "$place"
rm -rf "$place/Recto.app"
ditto "$work/image/Recto.app" "$place/Recto.app"
hdiutil detach -quiet "$work/image"
mounted=no

codesign --verify --strict "$place/Recto.app" || fail "the signature is broken after copying"
codesign --display --verbose=2 "$place/Recto.app" 2>&1 | grep -E '^(Identifier|Format|Signature)'
spctl --assess --type execute --verbose "$place/Recto.app" 2>&1 | sed 's/^/Gatekeeper: /' || true
echo "ok: copied from the disk image, the signature is valid"

python3 "$here/../check/start.py" "$place/Recto.app" "$report"

swift "$here/handlers.swift" > "$report/handlers.txt"
after=$(sed -n 's/^default //p' "$report/handlers.txt")
[ "$after" = "$before" ] || fail "PDF documents opened with $before, now with $after"
grep -q "^offered .*/Recto.app$" "$report/handlers.txt" || fail "Recto is not offered for PDF documents"
echo "ok: offered for PDF documents, they still open with $after"
