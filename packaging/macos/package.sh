#!/bin/bash
set -euo pipefail

if [ $# -ne 3 ]; then
    echo "usage: package.sh PROGRAM PROCESSOR OUTPUT_FOLDER" >&2
    echo "PROCESSOR is arm64 or x86_64" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
output=$(mkdir -p "$3" && cd "$3" && pwd)
version=$("$here/../version.sh")
oldest=$(cat "$here/oldest-system.txt")
case $2 in
    arm64) label=apple-silicon ;;
    x86_64) label=intel ;;
    *) echo "unknown processor $2" >&2; exit 1 ;;
esac
image=$output/Recto-$version-macos-$label.dmg
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

processor=$(lipo -archs "$1")
if [ "$processor" != "$2" ]; then
    echo "FAILED: the program is for $processor, not for $2" >&2
    exit 1
fi
built_for=$(vtool -show-build "$1" | awk '$1 == "minos" { print $2 }')
if [ "$built_for" != "$oldest" ]; then
    echo "FAILED: the program is built for macOS $built_for, Info.plist promises $oldest" >&2
    exit 1
fi

"$here/bundle.sh" "$1" "$work"
plutil -lint "$work/Recto.app/Contents/Info.plist"
codesign --force --sign - --timestamp=none "$work/Recto.app"
codesign --verify --strict --verbose=2 "$work/Recto.app"

ln -s /Applications "$work/Applications"
for attempt in 1 2 3 4 5; do
    if hdiutil create -quiet -ov -fs HFS+ -format ULMO -volname Recto -srcfolder "$work" "$image"; then
        echo "$image"
        exit 0
    fi
    echo "creating the disk image failed, attempt $attempt" >&2
    sleep 3
done
exit 1
