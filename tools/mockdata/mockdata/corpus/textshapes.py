from __future__ import annotations

import csv
import io
import json
from typing import Iterator
from xml.sax.saxutils import escape, quoteattr

from . import FAMILIES, Member, derive

FORMATS = ("csv", "jsonl", "xml")
KINDS = ("plain", "quoting", "bom", "crlf", "sparse", "unicode", "header_only", "many")
FIELDS = ("id", "name", "amount", "note", "tag")
PLAIN = ("alpha", "bravo", "charlie", "delta")
QUOTING = ("a,b", 'say "hi"', "two\nlines", " padded ", "a<b&c>d", "'single'", "")
UNICODE = ("مرحبا", "日本語", "中文", "Ελληνικά", "é", "🚀")

Record = dict[str, object]


def text(rng, kind: str) -> str:
    pool = {"quoting": QUOTING, "unicode": UNICODE}.get(kind, PLAIN)
    return rng.choice(pool)


def records(rng, kind: str) -> list[Record]:
    if kind == "header_only":
        return []
    count = rng.randint(1_000, 3_000) if kind == "many" else rng.randint(3, 30)
    out = []
    for number in range(count):
        record = {
            "id": number,
            "name": text(rng, kind),
            "amount": round(rng.uniform(-1000, 1000), 2),
            "note": text(rng, kind),
            "tag": text(rng, kind),
        }
        if kind == "sparse" and number:
            record = {key: value for key, value in record.items() if key == "id" or rng.random() < 0.4}
        out.append(record)
    return out


def csv_text(found: list[Record], newline: str) -> str:
    sink = io.StringIO()
    writer = csv.DictWriter(sink, FIELDS, lineterminator=newline, restval="")
    writer.writeheader()
    writer.writerows(found)
    return sink.getvalue()


def jsonl_text(found: list[Record], newline: str) -> str:
    return "".join(json.dumps(record, ensure_ascii=False) + newline for record in found)


def xml_text(found: list[Record], newline: str) -> str:
    rows = ['<?xml version="1.0" encoding="UTF-8"?>', "<records>"]
    for record in found:
        fields = "".join(f"<{key}>{escape(str(value))}</{key}>" for key, value in record.items() if key != "id")
        rows.append(f"<record id={quoteattr(str(record['id']))}>{fields}</record>")
    return newline.join([*rows, "</records>", ""])


RENDER = {"csv": csv_text, "jsonl": jsonl_text, "xml": xml_text}


@FAMILIES.register("textshapes")
def textshapes(seed: int, count: int) -> Iterator[Member]:
    for index in range(count):
        rng = derive(seed, "textshapes", index)
        extension = FORMATS[index % len(FORMATS)]
        kind = KINDS[index // len(FORMATS) % len(KINDS)]
        body = RENDER[extension](records(rng, kind), "\r\n" if kind == "crlf" else "\n")
        if kind == "bom":
            body = "\ufeff" + body
        yield f"textshapes_{index:04d}_{kind}.{extension}", body.encode()
