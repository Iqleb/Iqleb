from __future__ import annotations

import io
import zipfile
from datetime import datetime
from typing import Iterator

from . import FAMILIES, Member, derive

PINNED = datetime(2000, 1, 1)
ZIP_TIME = (2000, 1, 1, 0, 0, 0)
LETTERS = "abcxyz é漢😀 &<>"
KINDS = ("plain", "headings", "table", "runs", "empty", "long")


def text(rng, longest: int = 12) -> str:
    return "".join(rng.choices(LETTERS, k=rng.randint(1, longest))).strip() or "x"


def build(rng, kind: str):
    from docx import Document

    document = Document()
    properties = document.core_properties
    properties.created = properties.modified = properties.last_printed = PINNED
    properties.author = properties.last_modified_by = "mockdata"
    if kind == "headings":
        for level in range(rng.randint(1, 6)):
            document.add_heading(text(rng), level=min(level, 4))
            document.add_paragraph(text(rng, 60))
    elif kind == "table":
        columns = rng.randint(1, 8)
        table = document.add_table(rows=0, cols=columns)
        for _ in range(rng.randint(1, 30)):
            for cell in table.add_row().cells:
                cell.text = text(rng)
    elif kind == "runs":
        paragraph = document.add_paragraph()
        for _ in range(rng.randint(2, 20)):
            run = paragraph.add_run(text(rng))
            run.bold = rng.random() < 0.5
            run.italic = rng.random() < 0.5
    elif kind == "long":
        for _ in range(rng.randint(200, 800)):
            document.add_paragraph(text(rng, 200))
    elif kind == "plain":
        for _ in range(rng.randint(1, 20)):
            document.add_paragraph(text(rng, 80))
    return document


def pinned_bytes(document) -> bytes:
    buffer = io.BytesIO()
    document.save(buffer)
    out = io.BytesIO()
    with zipfile.ZipFile(buffer) as source, zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as target:
        for info in source.infolist():
            entry = zipfile.ZipInfo(info.filename, ZIP_TIME)
            entry.compress_type = zipfile.ZIP_DEFLATED
            entry.external_attr = 0o600 << 16
            target.writestr(entry, source.read(info.filename))
    return out.getvalue()


@FAMILIES.register("docx")
def docx(seed: int, count: int) -> Iterator[Member]:
    for index in range(count):
        rng = derive(seed, "docx", index)
        kind = rng.choice(KINDS)
        yield f"docx_{index:04d}_{kind}.docx", pinned_bytes(build(rng, kind))
