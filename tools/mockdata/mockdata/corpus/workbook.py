from __future__ import annotations

import io
import zipfile
from xml.sax.saxutils import escape

from . import Member, derive, per_index

LETTERS = "abcxyz é漢😀 &<>"
METHODS = (zipfile.ZIP_DEFLATED, zipfile.ZIP_STORED)
SPREADSHEET = "application/vnd.oasis.opendocument.spreadsheet"
MAIN = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"
RELS = "http://schemas.openxmlformats.org/package/2006/relationships"
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
TEXT_KINDS = ("ods", "xlsx", "xlsm")
MACRO_TYPE = "application/vnd.ms-excel.sheet.macroEnabled.main+xml"
BOOK_TYPE = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"
SHEET_TYPE = "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"


def text(rng) -> str:
    return escape("".join(rng.choices(LETTERS, k=rng.randint(1, 12))))


def grid(rng) -> list[list[str | float]]:
    columns = rng.randint(1, 8)
    return [
        [text(rng) if rng.random() < 0.5 else round(rng.uniform(-1e6, 1e6), 3) for _ in range(columns)]
        for _ in range(rng.choice((0, 1, rng.randint(2, 400))))
    ]


def ods_content(rows: list[list[str | float]], padding: int, rng) -> bytes:
    body = []
    for row in rows:
        cells = "".join(
            f'<table:table-cell office:value-type="string"><text:p>{value}</text:p></table:table-cell>'
            if isinstance(value, str)
            else f'<table:table-cell office:value-type="float" office:value="{value}"/>'
            for value in row
        )
        repeat = f' table:number-rows-repeated="{rng.randint(2, 5)}"' if rng.random() < 0.05 else ""
        body.append(f"<table:table-row{repeat}>{cells}</table:table-row>")
    pad = " " * padding
    return (
        '<?xml version="1.0" encoding="UTF-8"?>'
        '<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
        'xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" '
        'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet>'
        f'<table:table table:name="Sheet1">{"".join(body)}</table:table>{pad}'
        "</office:spreadsheet></office:body></office:document-content>"
    ).encode()


def sheet_xml(rows: list[list[str | float]], padding: int) -> bytes:
    body = []
    for number, row in enumerate(rows, 1):
        cells = "".join(
            f'<c r="{chr(65 + column)}{number}" t="inlineStr"><is><t>{value}</t></is></c>'
            if isinstance(value, str)
            else f'<c r="{chr(65 + column)}{number}"><v>{value}</v></c>'
            for column, value in enumerate(row)
        )
        body.append(f'<row r="{number}">{cells}</row>')
    return (
        f'<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="{MAIN}"><sheetData>{"".join(body)}</sheetData>'
        f"{' ' * padding}</worksheet>"
    ).encode()


def package(entries: list[tuple[str, bytes]], method: int, rng) -> bytes:
    sink = io.BytesIO()
    with zipfile.ZipFile(sink, "w") as archive:
        for name, data in entries:
            info = zipfile.ZipInfo(name, (2020, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_STORED if name == "mimetype" else method
            if rng.random() < 0.2:
                info.extra = bytes([0x55, 0x54, 5, 0, 1, 0, 0, 0, 0])
            archive.writestr(info, data)
    return sink.getvalue()


def ods_member(rng, rows, padding, method) -> bytes:
    return package(
        [
            ("mimetype", SPREADSHEET.encode()),
            ("content.xml", ods_content(rows, padding, rng)),
            (
                "META-INF/manifest.xml",
                (
                    '<?xml version="1.0" encoding="UTF-8"?><manifest:manifest '
                    'xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2">'
                    f'<manifest:file-entry manifest:full-path="/" manifest:media-type="{SPREADSHEET}"/>'
                    '<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>'
                    "</manifest:manifest>"
                ).encode(),
            ),
        ],
        method,
        rng,
    )


def xlsx_member(rng, rows, padding, method, main_type) -> bytes:
    return package(
        [
            (
                "[Content_Types].xml",
                (
                    '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                    '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                    '<Default Extension="xml" ContentType="application/xml"/>'
                    f'<Override PartName="/xl/workbook.xml" ContentType="{main_type}"/>'
                    f'<Override PartName="/xl/worksheets/sheet1.xml" ContentType="{SHEET_TYPE}"/></Types>'
                ).encode(),
            ),
            (
                "_rels/.rels",
                (
                    f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{RELS}">'
                    f'<Relationship Id="rId1" Type="{OFFICE}/officeDocument" Target="xl/workbook.xml"/></Relationships>'
                ).encode(),
            ),
            (
                "xl/workbook.xml",
                (
                    f'<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="{MAIN}" xmlns:r="{OFFICE}">'
                    '<sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>'
                ).encode(),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                (
                    f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{RELS}">'
                    f'<Relationship Id="rId1" Type="{OFFICE}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>'
                ).encode(),
            ),
            ("xl/worksheets/sheet1.xml", sheet_xml(rows, padding)),
        ],
        method,
        rng,
    )


@per_index("workbook")
def workbook_file(seed: int, index: int) -> Member:
    rng = derive(seed, "workbook", index)
    kind = TEXT_KINDS[index % len(TEXT_KINDS)]
    rows = grid(rng)
    padding = rng.choice((0, 0, 1000, 70_000, 3_000_000))
    method = rng.choice(METHODS)
    if kind == "ods":
        data = ods_member(rng, rows, padding, method)
    else:
        data = xlsx_member(rng, rows, padding, method, BOOK_TYPE if kind == "xlsx" else MACRO_TYPE)
    return f"workbook_{index:04d}.{kind}", data
