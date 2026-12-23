#!/usr/bin/env python3
import hashlib
import sys
from pathlib import Path

LIST = "SHA256SUMS"


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: checksums.py FOLDER")
    folder = Path(sys.argv[1])
    files = sorted(path for path in folder.iterdir() if path.is_file() and path.name != LIST)
    if not files:
        sys.exit(f"FAILED: {folder} contains no packages")
    lines = [f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n" for path in files]
    (folder / LIST).write_bytes("".join(lines).encode())
    for path in files:
        print(f"{path.stat().st_size / 1e6:8.1f} MB  {path.name}")


main()
