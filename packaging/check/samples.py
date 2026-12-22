#!/usr/bin/env python3
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
FONT = HERE.parent.parent / "crates/recto/assets/fonts/Inter-Medium.ttf"
WIDTH, HEIGHT = 420, 595
SCAN = (1050, 1488)
LINES = [
    "This page is a picture.",
    "Its words can only be found",
    "after they were recognised.",
    "",
    "Lantern, orchard, harbour,",
    "window, pencil and river.",
]


def document(objects):
    content = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n"
    places = []
    for number, body in enumerate(objects, 1):
        places.append(len(content))
        content += b"%d 0 obj\n%s\nendobj\n" % (number, body)
    start = len(content)
    content += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    content += b"".join(b"%010d 00000 n \n" % place for place in places)
    content += b"trailer\n<</Size %d/Root 1 0 R>>\n" % (len(objects) + 1)
    return content + b"startxref\n%d\n%%%%EOF\n" % start


def stream(entries, data):
    packed = zlib.compress(data, 9)
    return b"<<%s/Filter/FlateDecode/Length %d>>\nstream\n%s\nendstream" % (
        entries,
        len(packed),
        packed,
    )


def page(resources):
    return [
        b"<</Type/Catalog/Pages 2 0 R>>",
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>",
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 %d %d]/Contents 4 0 R/Resources<<%s>>>>"
        % (WIDTH, HEIGHT, resources),
    ]


def coloured():
    drawing = (
        b"0.784 0.118 0.471 rg 0 0 %d %d re f\n"
        b"BT 1 g /F1 40 Tf 40 500 Td (Recto) Tj 0 -40 Td /F1 16 Tf "
        b"(This page is drawn by the helper process.) Tj ET"
    ) % (WIDTH, HEIGHT)
    font = b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"
    return document([*page(b"/Font<</F1 5 0 R>>"), stream(b"", drawing), font])


def scanned(folder):
    raw = Path(folder) / "scan.gray"
    arguments = ["magick", "-size", f"{SCAN[0]}x{SCAN[1]}", "xc:white", "-font", str(FONT)]
    arguments += ["-pointsize", "58", "-fill", "black", "-interline-spacing", "24"]
    arguments += ["-annotate", "+110+240", "\n".join(LINES)]
    subprocess.run([*arguments, "-depth", "8", f"gray:{raw}"], check=True)
    picture = stream(
        b"/Type/XObject/Subtype/Image/Width %d/Height %d/ColorSpace/DeviceGray/BitsPerComponent 8"
        % SCAN,
        raw.read_bytes(),
    )
    drawing = b"q %d 0 0 %d 0 0 cm /I Do Q\n0.078 0.549 0.353 rg 0 130 %d 150 re f" % (
        WIDTH,
        HEIGHT,
        WIDTH,
    )
    return document([*page(b"/XObject<</I 5 0 R>>"), stream(b"", drawing), picture])


def main():
    target = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE
    (target / "coloured page.pdf").write_bytes(coloured())
    with tempfile.TemporaryDirectory() as folder:
        (target / "scanned page.pdf").write_bytes(scanned(folder))


main()
