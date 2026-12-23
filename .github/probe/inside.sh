#!/bin/bash
set -u
export DEBIAN_FRONTEND=noninteractive
report=$1
wanted=
[ "$2" != bare ] || wanted=--no-install-recommends
mkdir -p "$report"
apt-get update --quiet=2
apt-get install --yes --quiet=2 $wanted ./dist/*.deb > "$report/install.txt" 2>&1
apt-get install --yes --quiet=2 --no-install-recommends python3 xvfb > /dev/null 2>&1
python3 -B .github/probe/$2.py "$report"
chmod -R a+rwX "$report"
