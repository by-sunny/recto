#!/bin/bash
set -euo pipefail

if [ $# -ne 2 ]; then
    echo "usage: rpm.sh PROGRAM OUTPUT_FOLDER" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
output=$(mkdir -p "$2" && cd "$2" && pwd)
version=$("$here/../version.sh")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

"$here/stage.sh" "$1" "$work/files/usr" share/licenses/recto
builder=(rpmbuild)
if [ -n "${RPM_IMAGE:-}" ]; then
    builder=(docker run --rm --user "$(id -u):$(id -g)" --env HOME="$work"
        --volume "$work:$work" --volume "$here:$here:ro" "$RPM_IMAGE" rpmbuild)
fi
"${builder[@]}" -bb --quiet \
    --define "_topdir $work/build" \
    --define "recto_version $version" \
    --define "recto_files $work/files" \
    "$here/recto.spec"
cp "$work/build/RPMS/x86_64/recto-$version-1.x86_64.rpm" "$output/"
echo "$output/recto-$version-1.x86_64.rpm"
