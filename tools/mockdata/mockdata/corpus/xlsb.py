from __future__ import annotations

import struct
import zipfile
from io import BytesIO

from . import Member, derive, per_index

KINDS = ("shared", "inline", "mixed")
ALPHABETS = ("abcdefgh ", "abé中z ", "日本語テキスト", "x")
LENGTHS = (3, 40, 500, 3000)
RELATIONSHIPS = (
    b'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
    b'<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" '
    b'Target="worksheets/sheet1.bin"/></Relationships>'
)


def record(kind: int, body: bytes = b"") -> bytes:
    head = bytes([kind]) if kind < 0x80 else bytes([(kind & 0x7F) | 0x80, kind >> 7])
    size = len(body)
    length = b""
    while True:
        low = size & 0x7F
        size >>= 7
        if size:
            length += bytes([low | 0x80])
        else:
            length += bytes([low])
            break
    return head + length + body


def wide(text: str) -> bytes:
    data = text.encode("utf-16-le")
    return struct.pack("<I", len(data) // 2) + data


def package(cells: list[bytes], items: list[str]) -> bytes:
    sheet = (
        record(0x81)
        + record(0x94, struct.pack("<IIII", 0, 1, 0, 9))
        + record(0x91)
        + b"".join(cells)
        + record(0x92)
    )
    workbook = (
        record(0x99, bytes(4))
        + record(0x9C, struct.pack("<II", 0, 1) + wide("rId1") + wide("Sheet1"))
        + record(0x90)
        + record(0x9D, bytes(4))
    )
    styles = record(0x269, struct.pack("<I", 3))
    for number_format in (0, 14, 46):
        styles += record(0x2F, struct.pack("<HH", 0, number_format) + bytes(8))
    strings = record(0x9F, struct.pack("<II", len(items), len(items)))
    for text in items:
        strings += record(0x13, b"\x00" + wide(text))
    out = BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, body in (
            ("xl/_rels/workbook.bin.rels", RELATIONSHIPS),
            ("xl/workbook.bin", workbook),
            ("xl/styles.bin", styles),
            ("xl/sharedStrings.bin", strings),
            ("xl/worksheets/sheet1.bin", sheet),
        ):
            info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(info, body)
    return out.getvalue()


@per_index("xlsb")
def xlsb_file(seed: int, index: int) -> Member:
    rng = derive(seed, "xlsb", index)
    kind = KINDS[index % len(KINDS)]
    rows = rng.randint(1, 600)
    columns = rng.randint(1, 6)
    longest = rng.choice(LENGTHS)
    alphabet = rng.choice(ALPHABETS)

    def text() -> str:
        size = rng.randint(0, longest)
        return "".join(rng.choice(alphabet) for _ in range(min(size, 50))) * max(1, size // 50)

    items = [text() for _ in range(rng.choice((1, 3, 40)))] if kind != "inline" else ["alpha"]
    cells = [record(0x00, struct.pack("<I", 0))]
    for column in range(columns):
        cells.append(record(0x06, struct.pack("<II", column, 0) + wide(f"h{column}")))
    for row in range(1, rows + 1):
        cells.append(record(0x00, struct.pack("<I", row)))
        for column in range(columns):
            form = kind if kind != "mixed" else rng.choice(("inline", "shared", "short", "short_shared", "rich", "formula"))
            at = struct.pack("<II", column, 0)
            if form == "inline":
                cells.append(record(0x06, at + wide(text())))
            elif form == "shared":
                cells.append(record(0x07, at + struct.pack("<I", rng.randrange(len(items)))))
            elif form == "short":
                cells.append(record(0x11, struct.pack("<I", 0) + wide(text())))
            elif form == "short_shared":
                cells.append(record(0x12, struct.pack("<II", 0, rng.randrange(len(items)))))
            elif form == "rich":
                cells.append(record(0x3E, at + b"\x00" + wide(text())))
            else:
                cells.append(record(0x08, at + wide(text()) + bytes(4)))
    return f"xlsb_{index:04d}_{kind}.xlsb", package(cells, items)
