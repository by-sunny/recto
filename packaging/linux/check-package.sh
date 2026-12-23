#!/bin/bash
set -euo pipefail

if [ $# -ne 2 ] || [ "$(id -u)" -ne 0 ]; then
    echo "usage, as root in a throwaway container: check-package.sh PACKAGE REPORT_FOLDER" >&2
    exit 1
fi

here=$(cd "$(dirname "$0")" && pwd)
package=$(realpath "$1")
entry=/usr/share/applications/io.github.by_sunny.recto.desktop
system=$(. /etc/os-release && echo "$PRETTY_NAME")

fail() {
    echo "FAILED on $system: $1" >&2
    exit 1
}

case $package in
    *.deb)
        export DEBIAN_FRONTEND=noninteractive
        apt-get update --quiet=2
        apt-get install --yes --quiet=2 "$package" > /tmp/install.log 2>&1 || {
            tail -n 40 /tmp/install.log
            fail "the package cannot be installed"
        }
        apt-get install --yes --quiet=2 --no-install-recommends \
            desktop-file-utils python3 xvfb > /dev/null 2>&1
        installed() { dpkg --listfiles recto; }
        remove() { apt-get purge --yes --quiet=2 recto > /dev/null; }
        ;;
    *.rpm)
        dnf install --assumeyes --quiet "$package" > /tmp/install.log 2>&1 || {
            tail -n 40 /tmp/install.log
            fail "the package cannot be installed"
        }
        dnf install --assumeyes --quiet --setopt=install_weak_deps=False \
            desktop-file-utils python3 xorg-x11-server-Xvfb > /dev/null 2>&1
        rpm --verify recto || fail "the installed files differ from the package"
        installed() { rpm --query --list recto; }
        remove() { dnf remove --assumeyes --quiet recto > /dev/null; }
        ;;
    *) fail "unknown kind of package: $package" ;;
esac
echo "ok: installed on $system"

desktop-file-validate "$entry" || fail "the menu entry is not valid"
missing=$(ldd /usr/bin/recto | grep "not found" || true)
[ -z "$missing" ] || fail "libraries are missing: $missing"
python3 "$here/../check/start.py" /usr/bin/recto "$2"

files=$(installed | while IFS= read -r path; do [ -d "$path" ] || echo "$path"; done)
remove
while IFS= read -r path; do
    [ ! -e "$path" ] || fail "left after removal: $path"
done <<< "$files"
echo "ok: removed from $system without a trace"
