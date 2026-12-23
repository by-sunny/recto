#!/usr/bin/env python3
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODELS = ROOT / "crates/recto-ocr/models"
LINE = "=" * 78
NAMED = ["gpui", "hayro", "Inter", "Caveat", "Liberation Fonts"]


def third_party():
    stored = json.loads((ROOT / "crates/recto/assets/licences.json").read_text("utf-8"))
    components, texts = stored["components"], stored["texts"]
    reads_scans = "recto-ocr" in (ROOT / "crates/recto/Cargo.toml").read_text("utf-8")
    named = [*NAMED, "rten"] if reads_scans else NAMED
    missing = [name for name in named if all(part[0] != name for part in components)]
    if missing:
        sys.exit(f"the list of licences lacks {', '.join(missing)}")
    components.append(["Rust standard library", "", "MIT OR Apache-2.0", len(texts)])
    texts.append((ROOT / "LICENSE-APACHE").read_text("utf-8"))
    users = {}
    for name, version, licence, text in components:
        label = " ".join(part for part in [name, version] if part)
        users.setdefault(text, []).append(f"{label} ({licence})" if licence else label)
    parts = [
        "Recto contains the following components. Each list is followed by the\n"
        "licence that applies to it. The list covers the programs for Linux, Windows\n"
        "and macOS, so some components are not part of every program.\n"
    ]
    for text, names in sorted(users.items(), key=lambda entry: entry[1][0].lower()):
        names = "\n".join(sorted(names, key=str.lower))
        parts.append(f"{LINE}\n{names}\n{LINE}\n\n{texts[text].strip()}\n")
    return "\n".join(parts)


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: licences.py FOLDER")
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    texts = {
        "LICENSE-MIT.txt": (ROOT / "LICENSE-MIT").read_text("utf-8"),
        "LICENSE-APACHE.txt": (ROOT / "LICENSE-APACHE").read_text("utf-8"),
        "THIRD-PARTY.txt": third_party(),
        "TEXT-RECOGNITION-LICENSE.txt": (MODELS / "LICENSE.txt").read_text("utf-8"),
        "TEXT-RECOGNITION-ORIGIN.txt": (MODELS / "ORIGIN.txt").read_text("utf-8"),
    }
    for name, text in texts.items():
        (folder / name).write_bytes(text.encode("utf-8"))


main()
