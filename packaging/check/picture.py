import struct
import zlib

PAGE = (200, 30, 120)
NEAR = 45


class Picture:
    def __init__(self, width, height, rows):
        self.width = width
        self.height = height
        self.rows = rows

    def share_of(self, colour=PAGE):
        step = max(1, self.width // 480)
        seen = near = 0
        for row in self.rows[::step]:
            for x in range(0, self.width * 3, step * 3):
                seen += 1
                near += all(abs(row[x + part] - colour[part]) <= NEAR for part in range(3))
        return near / max(seen, 1)

    def write(self, path):
        def chunk(kind, data):
            check = zlib.crc32(kind + data)
            return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", check)

        header = struct.pack(">IIBBBBB", self.width, self.height, 8, 2, 0, 0, 0)
        content = zlib.compress(b"".join(b"\0" + bytes(row) for row in self.rows), 6)
        parts = [chunk(b"IHDR", header), chunk(b"IDAT", content), chunk(b"IEND", b"")]
        path.write_bytes(b"\x89PNG\r\n\x1a\n" + b"".join(parts))


def from_xwd(data):
    fields = struct.unpack_from(">25I", data)
    start, width, height = fields[0] + fields[19] * 12, fields[4], fields[5]
    is_little, bits, stride = fields[7] == 0, fields[11], fields[12]
    if bits != 32 or not is_little:
        raise ValueError(f"unexpected screen format: {bits} bits")
    rows = []
    for y in range(height):
        line = data[start + y * stride : start + y * stride + width * 4]
        row = bytearray(width * 3)
        row[0::3], row[1::3], row[2::3] = line[2::4], line[1::4], line[0::4]
        rows.append(row)
    return Picture(width, height, rows)


def unfiltered(kind, line, above, size):
    for at in range(len(line)):
        left = line[at - size] if at >= size else 0
        corner = above[at - size] if at >= size else 0
        up = above[at]
        if kind == 1:
            guess = left
        elif kind == 2:
            guess = up
        elif kind == 3:
            guess = (left + up) // 2
        elif kind == 4:
            whole = left + up - corner
            guess = min((left, up, corner), key=lambda near: abs(whole - near))
        else:
            guess = 0
        line[at] = (line[at] + guess) & 255
    return line


def from_png(data):
    at, packed, header = 8, b"", None
    while at < len(data):
        length, kind = struct.unpack_from(">I4s", data, at)
        body = data[at + 8 : at + 8 + length]
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            packed += body
        at += 12 + length
    width, height, depth, colours, _, _, interlaced = header
    channels = {2: 3, 6: 4}.get(colours)
    if channels is None or depth not in (8, 16) or interlaced:
        raise ValueError(f"unexpected picture format: {header}")
    size = channels * depth // 8
    raw, above, rows = zlib.decompress(packed), bytearray(width * size), []
    for y in range(height):
        start = y * (width * size + 1)
        line = bytearray(raw[start + 1 : start + 1 + width * size])
        above = unfiltered(raw[start], line, above, size)
        row = bytearray(width * 3)
        for part in range(3):
            row[part::3] = above[part * depth // 8 :: size]
        rows.append(row)
    return Picture(width, height, rows)
