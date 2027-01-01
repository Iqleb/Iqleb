from __future__ import annotations

import struct

from . import Member, derive, per_index

BIFF5 = 0x0500
BIFF8 = 0x0600
END_OF_CHAIN = 0xFFFFFFFE
FAT_SECTOR = 0xFFFFFFFD
FREE = 0xFFFFFFFF
SECTOR = 512
TEXT_RESULT = b"\x00\x00\x00\x00\x00\x00\xff\xff"
RESULTS = {
    "bool": b"\x01\x00\x01\x00\x00\x00\xff\xff",
    "error": b"\x02\x00\x07\x00\x00\x00\xff\xff",
    "empty": b"\x03\x00\x00\x00\x00\x00\xff\xff",
}


def record(kind: int, body: bytes = b"") -> bytes:
    return struct.pack("<HH", kind, len(body)) + body


def bof(version: int, substream: int) -> bytes:
    return record(0x0809, struct.pack("<HH", version, substream) + bytes(4))


def compound(stream: bytes, name: str) -> bytes:
    data = bytearray(stream)
    data += bytes(max(4096 - len(data), 0))
    data += bytes(-len(data) % SECTOR)
    sectors = len(data) // SECTOR
    fat_sectors = 1
    while fat_sectors * 128 < fat_sectors + 1 + sectors:
        fat_sectors += 1
    first = fat_sectors + 1
    fat = [FREE] * (fat_sectors * 128)
    for index in range(fat_sectors):
        fat[index] = FAT_SECTOR
    fat[fat_sectors] = END_OF_CHAIN
    for index in range(sectors):
        fat[first + index] = END_OF_CHAIN if index + 1 == sectors else first + index + 1
    header = bytearray(SECTOR)
    header[:8] = bytes([0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1])
    struct.pack_into("<HHHHH", header, 24, 0x3E, 3, 0xFFFE, 9, 6)
    struct.pack_into("<II", header, 44, fat_sectors, fat_sectors)
    struct.pack_into("<III", header, 56, 4096, END_OF_CHAIN, 0)
    struct.pack_into("<I", header, 68, END_OF_CHAIN)
    for slot in range(109):
        struct.pack_into("<I", header, 76 + slot * 4, slot if slot < fat_sectors else FREE)
    directory = bytearray(SECTOR)

    def entry(slot: int, label: str, kind: int, start: int, size: int, child: int) -> None:
        base = slot * 128
        encoded = label.encode("utf-16-le")
        directory[base : base + len(encoded)] = encoded
        struct.pack_into("<H", directory, base + 64, (len(label) + 1) * 2 if label else 0)
        directory[base + 66] = kind
        directory[base + 67] = 1
        struct.pack_into("<IIII", directory, base + 68, FREE, FREE, child, 0)
        struct.pack_into("<II", directory, base + 116, start, size)

    entry(0, "Root Entry", 5, END_OF_CHAIN, 0, 1)
    entry(1, name, 2, first, len(data), FREE)
    for slot in (2, 3):
        entry(slot, "", 0, 0, 0, FREE)
    out = bytes(header) + b"".join(struct.pack("<I", item) for item in fat)
    return out + bytes(directory) + bytes(data)


def bound_sheet(version: int, offset: int) -> bytes:
    body = struct.pack("<I", offset) + bytes([0, 0, 1]) + (b"\x00" if version == BIFF8 else b"")
    return record(0x0085, body + b"S")


def label(version: int, row: int, col: int, text: str) -> bytes:
    body = struct.pack("<HHHH", row, col, 0, len(text)) + (b"\x00" if version == BIFF8 else b"")
    return record(0x0204, body + text.encode("latin-1"))


def string(version: int, text: str) -> bytes:
    body = struct.pack("<H", len(text)) + (b"\x00" if version == BIFF8 else b"")
    return record(0x0207, body + text.encode("latin-1"))


def number(row: int, col: int, value: float) -> bytes:
    return record(0x0203, struct.pack("<HHHd", row, col, 0, value))


def formula(row: int, col: int, result: bytes, length: int, kind: int = 0x0006) -> bytes:
    body = struct.pack("<HHH", row, col, 0) + result + bytes(6) + struct.pack("<H", 3) + b"\x1e\x07\x00"
    body = body[:length] if length <= len(body) else body + bytes(length - len(body))
    return record(kind, body)


def name_record(length: int, declared: int, characters: int) -> bytes:
    body = bytearray(length)
    if length > 3:
        body[3] = characters
    if length > 5:
        struct.pack_into("<H", body, 4, declared)
    return record(0x0018, bytes(body))


def workbook(version: int, globals_: bytes, cells: list[bytes]) -> bytes:
    opening = len(bof(version, 5)) + len(globals_) + len(bound_sheet(version, 0)) + 4
    stream = bof(version, 5) + globals_ + bound_sheet(version, opening) + record(0x000A)
    stream += bof(version, 0x10) + b"".join(cells) + record(0x000A)
    return compound(stream, "Book" if version == BIFF5 else "Workbook")


@per_index("xls")
def xls_file(seed: int, index: int) -> Member:
    rng = derive(seed, "xls", index)
    version = rng.choice((BIFF5, BIFF8))
    kind = rng.choice(("plain", "plain", "short", "name", "text"))
    cells: list[bytes] = [label(version, 0, 0, "v"), label(version, 0, 1, "w")]
    globals_ = b""
    for row in range(1, rng.randint(2, 12)):
        cells.append(number(row, 0, round(rng.uniform(-1e5, 1e5), 3)))
        pick = rng.choice(("number", "text", "bool", "error", "label"))
        if pick == "number":
            cells.append(formula(row, 1, struct.pack("<d", round(rng.uniform(-1e3, 1e3), 2)), 22))
        elif pick == "text":
            cells.append(formula(row, 1, TEXT_RESULT, 22))
            cells.append(string(version, "t%d" % rng.randint(0, 999)))
        elif pick in RESULTS:
            cells.append(formula(row, 1, RESULTS[pick], 22))
        else:
            cells.append(label(version, row, 1, "l%d" % rng.randint(0, 999)))
    if kind == "short":
        length = rng.randint(16, 21)
        result = rng.choice([struct.pack("<d", 2.5), TEXT_RESULT, *RESULTS.values()])
        cells.append(formula(20, 0, result, length, rng.choice((0x0006, 0x0206, 0x0406))))
        if result == TEXT_RESULT:
            cells.append(string(version, "short"))
    elif kind == "name":
        length = rng.randint(14, 30)
        globals_ = name_record(length, rng.choice((0, 3, length, 0xFFFF)), rng.randint(0, 20))
    elif kind == "text":
        globals_ = name_record(rng.randint(15, 30), 0, 0)
    return f"xls_{index:04d}_{kind}_{'biff5' if version == BIFF5 else 'biff8'}.xls", workbook(version, globals_, cells)
