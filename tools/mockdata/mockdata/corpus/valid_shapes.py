from __future__ import annotations

import io
import struct
import zipfile
from typing import Callable, Iterator

from . import FAMILIES, SCALED, Member, derive
from .xls import BIFF8, bof, bound_sheet, compound, label, record

SCALED.add("valid_shapes")

MAIN = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
RELS = "http://schemas.openxmlformats.org/package/2006/relationships"
OFFICE_RELS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
BOOK_TYPE = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"
SHEET_TYPE = "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"
ODS_TYPE = "application/vnd.oasis.opendocument.spreadsheet"
ODF = "urn:oasis:names:tc:opendocument:xmlns"
MAX_COLUMN = "XFD"
MAX_ROW = 1048576
MAX_SHEETS = 500
XML = '<?xml version="1.0" encoding="UTF-8"?>'


def zipped(parts: list[tuple[str, str]], stored_first: bool = False) -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, body in parts:
            info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
            info.external_attr = 0o644 << 16
            kind = zipfile.ZIP_STORED if stored_first and name == parts[0][0] else zipfile.ZIP_DEFLATED
            archive.writestr(info, body, kind)
    return buffer.getvalue()


def cell(ref: str, value: str, prefix: str = "") -> str:
    return f'<{prefix}c r="{ref}" t="inlineStr"><{prefix}is><{prefix}t>{value}</{prefix}t></{prefix}is></{prefix}c>'


def workbook_parts(sheets: list[str], prefix: str = "") -> list[tuple[str, str]]:
    names = range(1, len(sheets) + 1)
    overrides = "".join(
        f'<Override PartName="/xl/worksheets/sheet{n}.xml" ContentType="{SHEET_TYPE}"/>' for n in names
    )
    listing = "".join(f'<{prefix}sheet name="S{n}" sheetId="{n}" r:id="rId{n}"/>' for n in names)
    links = "".join(
        f'<Relationship Id="rId{n}" Type="{OFFICE_RELS}/worksheet" Target="worksheets/sheet{n}.xml"/>' for n in names
    )
    parts = [
        (
            "[Content_Types].xml",
            f'{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
            '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
            f'<Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{BOOK_TYPE}"/>{overrides}</Types>',
        ),
        (
            "_rels/.rels",
            f'{XML}<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{OFFICE_RELS}/officeDocument" Target="xl/workbook.xml"/></Relationships>',
        ),
        (
            "xl/workbook.xml",
            f'{XML}<{prefix}workbook xmlns{":" + prefix[:-1] if prefix else ""}="{MAIN}" xmlns:r="{OFFICE_RELS}">'
            f"<{prefix}sheets>{listing}</{prefix}sheets></{prefix}workbook>",
        ),
        ("xl/_rels/workbook.xml.rels", f'{XML}<Relationships xmlns="{RELS}">{links}</Relationships>'),
    ]
    for number, body in enumerate(sheets, 1):
        parts.append((f"xl/worksheets/sheet{number}.xml", body))
    return parts


def sheet(rows: list[tuple[int, list[str]]], dimension: str, prefix: str = "") -> str:
    ns = f'xmlns{":" + prefix[:-1] if prefix else ""}="{MAIN}"'
    body = "".join(f'<{prefix}row r="{number}">{"".join(cells)}</{prefix}row>' for number, cells in rows)
    return (
        f'{XML}<{prefix}worksheet {ns}><{prefix}dimension ref="{dimension}"/>'
        f"<{prefix}sheetData>{body}</{prefix}sheetData></{prefix}worksheet>"
    )


def word(rng) -> str:
    return "".join(rng.choices("abcdefghij", k=rng.randint(1, 8)))


def xlsx_max_columns(rng) -> bytes:
    cells = [cell("A1", word(rng)), cell(f"{MAX_COLUMN}1", word(rng))]
    return zipped(workbook_parts([sheet([(1, cells), (2, [cell("A2", word(rng))])], f"A1:{MAX_COLUMN}2")]))


def xlsx_max_rows(rng) -> bytes:
    rows = [(1, [cell("A1", word(rng))]), (MAX_ROW, [cell(f"A{MAX_ROW}", word(rng))])]
    return zipped(workbook_parts([sheet(rows, f"A1:A{MAX_ROW}")]))


def xlsx_many_sheets(rng) -> bytes:
    sheets = [sheet([(1, [cell("A1", word(rng))])], "A1") for _ in range(MAX_SHEETS)]
    return zipped(workbook_parts(sheets))


def xlsx_prefixed_names(rng) -> bytes:
    cells = [cell("A1", word(rng), "x:"), cell("B1", word(rng), "x:")]
    return zipped(workbook_parts([sheet([(1, cells)], "A1:B1", "x:")], "x:"))


def ods_document(table: str) -> bytes:
    return zipped(
        [
            ("mimetype", ODS_TYPE),
            (
                "META-INF/manifest.xml",
                f'{XML}<manifest:manifest xmlns:manifest="{ODF}:manifest:1.0" manifest:version="1.2">'
                f'<manifest:file-entry manifest:full-path="/" manifest:media-type="{ODS_TYPE}"/>'
                '<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>',
            ),
            ("content.xml", table),
        ],
        stored_first=True,
    )


def ods_repeated(rng) -> bytes:
    value = word(rng)
    table = (
        f'{XML}<office:document-content xmlns:office="{ODF}:office:1.0" xmlns:table="{ODF}:table:1.0" '
        f'xmlns:text="{ODF}:text:1.0"><office:body><office:spreadsheet><table:table table:name="S1">'
        f'<table:table-row><table:table-cell office:value-type="string"><text:p>{value}</text:p></table:table-cell>'
        '<table:table-cell table:number-columns-repeated="16383"/></table:table-row>'
        f'<table:table-row table:number-rows-repeated="{MAX_ROW - 1}"><table:table-cell table:number-columns-repeated="16384"/></table:table-row>'
        "</table:table></office:spreadsheet></office:body></office:document-content>"
    )
    return ods_document(table)


def ods_default_namespace(rng) -> bytes:
    table = (
        f'{XML}<office:document-content xmlns:office="{ODF}:office:1.0" xmlns="{ODF}:table:1.0" '
        f'xmlns:table="{ODF}:table:1.0" xmlns:text="{ODF}:text:1.0"><office:body><office:spreadsheet>'
        f'<table table:name="S1"><table-row><table-cell office:value-type="string"><text:p>{word(rng)}</text:p></table-cell>'
        f'<table-cell office:value-type="string"><text:p>{word(rng)}</text:p></table-cell></table-row></table>'
        "</office:spreadsheet></office:body></office:document-content>"
    )
    return ods_document(table)


def xls_book(sheet: bytes, closing: bytes = record(0x000A)) -> bytes:
    globals_ = record(0x0042, struct.pack("<H", 1252))
    opening = len(bof(BIFF8, 5)) + len(globals_) + len(bound_sheet(BIFF8, 0)) + len(closing)
    stream = bof(BIFF8, 5) + globals_ + bound_sheet(BIFF8, opening) + closing
    return compound(stream + bof(BIFF8, 0x10) + sheet + record(0x000A), "Workbook")


def xls_padded(rng) -> bytes:
    cells = label(BIFF8, 0, 0, word(rng)) + label(BIFF8, 0, 1, word(rng))
    return xls_book(cells, record(0x000A) + bytes(rng.choice((4, 512, 4096))))


def xls_no_eof_globals(rng) -> bytes:
    return xls_book(label(BIFF8, 0, 0, word(rng)) + label(BIFF8, 0, 1, word(rng)), b"")


def chart(rng, depth: int) -> bytes:
    short = record(rng.choice((0x0006, 0x0203, 0x0204)), bytes(rng.randint(0, 5)))
    inner = chart(rng, depth - 1) if depth > 1 else b""
    return bof(BIFF8, 0x20) + short + inner + record(0x000A)


def xls_nested_substream(rng) -> bytes:
    nested = chart(rng, rng.randint(1, 3))
    return xls_book(label(BIFF8, 0, 0, word(rng)) + nested + label(BIFF8, 0, 1, word(rng)))


CASES: tuple[tuple[str, str, Callable], ...] = (
    ("xlsx_max_columns", "xlsx", xlsx_max_columns),
    ("xlsx_max_rows", "xlsx", xlsx_max_rows),
    ("xlsx_many_sheets", "xlsx", xlsx_many_sheets),
    ("xlsx_prefixed_names", "xlsx", xlsx_prefixed_names),
    ("ods_repeated", "ods", ods_repeated),
    ("ods_default_namespace", "ods", ods_default_namespace),
    ("xls_padded", "xls", xls_padded),
    ("xls_no_eof_globals", "xls", xls_no_eof_globals),
    ("xls_nested_substream", "xls", xls_nested_substream),
)


@FAMILIES.register("valid_shapes")
def valid_shapes(seed: int, count: int, scale: str = "ci") -> Iterator[Member]:
    if scale != "ci":
        raise ValueError(f"scale {scale!r} of valid_shapes is not generated yet")
    for index in range(count):
        name, extension, build = CASES[index % len(CASES)]
        yield f"{name}_{index:04d}.{extension}", build(derive(seed, "valid_shapes", index))
