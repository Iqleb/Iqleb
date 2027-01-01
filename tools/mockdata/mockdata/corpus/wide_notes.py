from __future__ import annotations

import io
import zipfile
from typing import Iterator

from . import FAMILIES, Member, derive

KINDS = ("late", "markers", "rounding", "nonfinite", "formulas")
WIDTHS = (1, 2, 3, 5, 11, 12, 13, 14, 25, 100, 1_000, 3_000, 5_000)
LATE_WIDTHS = (1, 2, 5, 11, 12, 13, 14, 20, 60, 200)
SAMPLE_ROWS = 10_001
MARKERS = ("NA", "N/A", "n/a", "NULL", "null", "#N/A", "#NA", "1.#QNAN")
BIG = "9007199254740993"
WIDE_DECIMAL = "99999999999999.99"
FAR_STAMP = "9999-12-31T23:59:59.999999"
NON_FINITE = ("nan", "inf", "-inf", "NaN")
LONG_NAME = 60
SHEET_NS = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
REL_NS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


def header(rng, width: int) -> list[str]:
    long = rng.random() < 0.3
    return [f"c{c}" + ("n" * LONG_NAME if long and c % 3 == 0 else "") for c in range(width)]


def subset(rng, width: int) -> set[int]:
    chosen = {c for c in range(width) if rng.random() < 0.6}
    return chosen or {rng.randrange(width)}


def csv(names: list[str], rows: list[list[str]]) -> bytes:
    lines = [",".join(names)] + [",".join(row) for row in rows]
    return ("\n".join(lines) + "\n").encode()


def late(rng, width: int) -> bytes:
    names = header(rng, width)
    late_cells = {c: rng.choice(MARKERS + ("x", "abc")) for c in subset(rng, width)}
    ones = ["1"] * width
    last = [late_cells.get(c, "1") for c in range(width)]
    return csv(names, [ones] * SAMPLE_ROWS + [last, ones])


def markers(rng, width: int) -> bytes:
    names = header(rng, width)
    marked = subset(rng, width)
    kinds = [rng.choice(("1", "2.5", "true", "2024-01-02")) for _ in range(width)]
    second = [rng.choice(MARKERS) if c in marked else kinds[c] for c in range(width)]
    return csv(names, [kinds, second, kinds])


def rounding(rng, width: int) -> bytes:
    names = header(rng, width)
    cells = [rng.choice((BIG, WIDE_DECIMAL, FAR_STAMP, "7")) for _ in range(width)]
    return csv(names, [cells, cells])


def nonfinite(rng, width: int) -> bytes:
    names = header(rng, width)
    row = [rng.choice(NON_FINITE + ("1.5",)) for _ in range(width)]
    return csv(names, [["1.5"] * width, row])


def column_letters(index: int) -> str:
    letters = ""
    index += 1
    while index:
        index, rest = divmod(index - 1, 26)
        letters = chr(65 + rest) + letters
    return letters


def formulas(rng, width: int) -> bytes:
    names = header(rng, width)
    formula_columns = subset(rng, width)
    head = "".join(
        f'<c r="{column_letters(c)}1" t="inlineStr"><is><t>{name}</t></is></c>'
        for c, name in enumerate(names)
    )
    body = "".join(
        f'<c r="{column_letters(c)}2"><f>1+1</f><v></v></c>'
        if c in formula_columns
        else f'<c r="{column_letters(c)}2"><v>{c}</v></c>'
        for c in range(width)
    )
    parts = {
        "[Content_Types].xml": '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>',
        "_rels/.rels": '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>',
        "xl/workbook.xml": f'<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="{SHEET_NS}" xmlns:r="{REL_NS}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets><calcPr fullCalcOnLoad="1"/></workbook>',
        "xl/_rels/workbook.xml.rels": '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>',
        "xl/worksheets/sheet1.xml": f'<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="{SHEET_NS}"><sheetData><row r="1">{head}</row><row r="2">{body}</row></sheetData></worksheet>',
    }
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, text in parts.items():
            info = zipfile.ZipInfo(name, date_time=(2020, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(info, text)
    return buffer.getvalue()


BUILDERS = {
    "late": late,
    "markers": markers,
    "rounding": rounding,
    "nonfinite": nonfinite,
    "formulas": formulas,
}


@FAMILIES.register("wide_notes")
def wide_notes(seed: int, count: int) -> Iterator[Member]:
    for index in range(count):
        kind = KINDS[index % len(KINDS)]
        rng = derive(seed, "wide_notes", index)
        widths = LATE_WIDTHS if kind == "late" else WIDTHS
        width = widths[rng.randrange(len(widths))]
        extension = "xlsx" if kind == "formulas" else "csv"
        yield f"wide_{index:04d}_{kind}_c{width}.{extension}", BUILDERS[kind](rng, width)
