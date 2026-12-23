#!/bin/bash
set -euo pipefail

expected="ld-linux-x86-64.so.2 libc.so.6 libgcc_s.so.1 libm.so.6 libxcb.so.1 libxkbcommon-x11.so.0 libxkbcommon.so.0"
oldest=2.34

if [ $# -ne 1 ]; then
    echo "usage: check-program.sh PROGRAM" >&2
    exit 1
fi

needed=$(readelf --dynamic "$1" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort | paste -sd' ')
if [ "$needed" != "$(tr ' ' '\n' <<< "$expected" | sort | paste -sd' ')" ]; then
    echo "FAILED: the program needs other libraries than the packages name" >&2
    echo "needed:   $needed" >&2
    echo "expected: $expected" >&2
    exit 1
fi

glibc=$(objdump -T "$1" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n 1 | cut -d_ -f2)
if [ "$(printf '%s\n' "$glibc" "$oldest" | sort -V | tail -n 1)" != "$oldest" ]; then
    echo "FAILED: the program needs glibc $glibc, the packages promise $oldest" >&2
    objdump -T "$1" | grep "GLIBC_$glibc" >&2
    exit 1
fi
echo "ok: the program needs glibc $glibc and $needed"
