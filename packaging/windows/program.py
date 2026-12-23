import struct
from pathlib import Path

IMPORTS = 1
DELAYED_IMPORTS = 13
WINDOWED = 2
NOT_PART_OF_WINDOWS = ("vcruntime", "msvcp", "vcomp", "concrt")


class Program:
    def __init__(self, path):
        self.content = Path(path).read_bytes()
        header = self.number(0x3C, 4)
        if self.content[:2] != b"MZ" or self.content[header : header + 4] != b"PE\0\0":
            raise ValueError(f"{path} is not a program for Windows")
        sections, size = self.number(header + 6, 2), self.number(header + 20, 2)
        self.optional = header + 24
        if self.number(self.optional, 2) != 0x20B:
            raise ValueError(f"{path} is not a 64 bit program")
        first = self.optional + size
        self.sections = [
            struct.unpack_from("<4I", self.content, first + index * 40 + 8)
            for index in range(sections)
        ]

    def number(self, at, size):
        return int.from_bytes(self.content[at : at + size], "little")

    def place(self, address):
        for size, start, stored, offset in self.sections:
            if start <= address < start + max(size, stored):
                return address - start + offset
        raise ValueError(f"address {address:#x} is outside of the program")

    def is_windowed(self):
        return self.number(self.optional + 68, 2) == WINDOWED

    def libraries(self):
        names = set()
        for directory, entry, name in [(IMPORTS, 20, 12), (DELAYED_IMPORTS, 32, 4)]:
            address = self.number(self.optional + 112 + directory * 8, 4)
            if not address:
                continue
            at = self.place(address)
            while text := self.number(at + name, 4):
                start = self.place(text)
                end = self.content.index(b"\0", start)
                names.add(self.content[start:end].decode().lower())
                at += entry
        return sorted(names)

    def missing_libraries(self):
        return [name for name in self.libraries() if name.startswith(NOT_PART_OF_WINDOWS)]
