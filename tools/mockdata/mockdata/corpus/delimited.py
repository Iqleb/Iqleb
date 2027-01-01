from __future__ import annotations

import json
from typing import Iterator

from . import FAMILIES, Member, derive

LATE_ROWS = (9_999, 10_000, 10_001)
LATE_WIDTHS = (1, 2, 5, 20, 60)
HUGE_ROW = 1_000_000
HUGE_WIDTHS = (1, 2, 3)
TAIL_ROWS = 3
MARKERS = ("NA", "N/A", "null", "abc", "-", "?")
WRAPPER_CLASSES = (
    "valid", "colon", "strkey", "value", "badkey",
    "dupkey", "missingcomma", "trailingcomma", "unclosed", "unterminated",
)
WRAPPER_PLACES = ("start", "middle", "end")
WRAPPER_MEMBERS = 9
KINDS = (("csv", ","), ("tsv", "\t"), ("psv", "|"), ("txt", ";"), ("jsonl", None))
NEWLINES = {"lf": "\n", "crlf": "\r\n", "cr": "\r"}
TEXT = ("alpha", "beta gamma", "a,b", 'say "hi"', "line\nbreak", "tab\there", "naïve", "漢字", "😀", " padded ", "")
WIDTHS = (1, 2, 3, 8, 40, 120)


def late_type_name(row: int, width: int) -> str:
    return f"late_type_r{row}_c{width}.csv"


def wrapper_name(kind: str, place: str) -> str:
    return f"wrapper_{kind}_{place}.json"


def late_type(seed: int, row: int, width: int) -> Member:
    rng = derive(seed, "late", row, width)
    bases = [rng.randint(-1000, 1000) for _ in range(width)]
    bad = {c: rng.choice(MARKERS) for c in range(width) if rng.random() < 0.5}
    bad = bad or {rng.randrange(width): rng.choice(MARKERS)}
    lines = [",".join(f"c{c}" for c in range(width))]
    for r in range(1, row + TAIL_ROWS + 1):
        lines.append(",".join(bad.get(c, str(bases[c] + r)) if r == row else str(bases[c] + r) for c in range(width)))
    return late_type_name(row, width), ("\n".join(lines) + "\n").encode()


def wrapper(seed: int, kind: str, place: str) -> Member:
    rng = derive(seed, "wrapper", kind, place)
    at = {"start": 0, "middle": WRAPPER_MEMBERS // 2, "end": WRAPPER_MEMBERS - 1}[place]
    keys = [f"k{j}" for j in range(WRAPPER_MEMBERS)]
    values = [
        json.dumps(rng.choice((rng.randint(-9999, 9999), "".join(rng.choices("abcdefg ", k=rng.randint(1, 40))), [rng.randint(0, 9) for _ in range(3)])))
        for _ in keys
    ]
    parts = [f'"{k}": {v}' for k, v in zip(keys, values)]
    if kind == "colon":
        parts[at] = f'"{keys[at]}" {values[at]}'
    elif kind == "strkey":
        parts[at] = f"{rng.randint(0, 99)}: {values[at]}"
    elif kind == "value":
        parts[at] = f'"{keys[at]}": '
    elif kind == "badkey":
        parts[at] = f'"{keys[at]}\\q": {values[at]}'
    elif kind == "dupkey":
        parts[at] = f"{parts[at]},\n{parts[at]}"
    elif kind == "trailingcomma":
        parts[at] += ","
    elif kind == "unterminated":
        parts[at] = f'"{keys[at]}": "unterminated'
    seps = [",\n"] * (len(parts) - 1)
    if kind == "missingcomma":
        if place == "end":
            parts.append('"tail": 0')
            seps.append("\n")
        else:
            seps[at] = "\n"
    if kind in ("unclosed", "unterminated"):
        parts = parts[: at + 1]
    text = "{\n" + parts[0] + "".join(sep + part for sep, part in zip(seps, parts[1:]))
    if kind not in ("unclosed", "unterminated"):
        text += "\n}\n"
    return wrapper_name(kind, place), text.encode()


def cell(rng, column: int, tricky: bool) -> str:
    shape = column % 4
    if shape == 0:
        return str(rng.randint(-10**6, 10**6))
    if shape == 1:
        return f"{rng.uniform(-1000, 1000):.3f}"
    if shape == 2:
        return f"2024-{rng.randint(1, 12):02d}-{rng.randint(1, 28):02d}"
    return rng.choice(TEXT if tricky else TEXT[:2])


def quoted(text: str, delimiter: str, always: bool) -> str:
    needs = always or any(mark in text for mark in (delimiter, '"', "\n", "\r"))
    return '"' + text.replace('"', '""') + '"' if needs else text


def variant(seed: int, index: int) -> Member:
    rng = derive(seed, "variant", index)
    ext, delimiter = rng.choice(KINDS)
    newline_name = rng.choice(sorted(NEWLINES))
    newline = NEWLINES[newline_name]
    bom = rng.random() < 0.3
    width = rng.choice(WIDTHS)
    rows = rng.randint(1, 200)
    tricky = rng.random() < 0.5
    always = rng.random() < 0.25
    late = rng.randint(1, rows) if rng.random() < 0.3 else 0
    ragged = rng.randint(1, rows) if rng.random() < 0.3 else 0
    header = [f"c{c}" for c in range(width)]
    table = [[cell(rng, c, tricky) for c in range(width)] for _ in range(rows)]
    if late:
        table[late - 1][rng.randrange(width)] = rng.choice(MARKERS)
    tags = [newline_name] + (["bom"] if bom else []) + (["late"] if late else []) + (["ragged"] if ragged else [])
    if ext == "jsonl":
        lines = [json.dumps(dict(zip(header, row)), ensure_ascii=False) for row in table]
        if ragged:
            lines[ragged - 1] = lines[ragged - 1][: len(lines[ragged - 1]) // 2]
        text = newline.join(lines) + newline
    else:
        if ragged:
            table[ragged - 1] = table[ragged - 1][:-1] if width > 1 and rng.random() < 0.5 else table[ragged - 1] + ["extra"]
        text = newline.join(delimiter.join(quoted(c, delimiter, always) for c in row) for row in [header, *table]) + newline
    data = text.encode()
    if bom:
        data = b"\xef\xbb\xbf" + data
    return f"variant_{index:04d}_{'_'.join(tags)}.{ext}", data


def named(seed: int) -> Iterator[Member]:
    for row in LATE_ROWS:
        for width in LATE_WIDTHS:
            yield late_type(seed, row, width)
    for kind in WRAPPER_CLASSES:
        for place in WRAPPER_PLACES:
            yield wrapper(seed, kind, place)
    for width in HUGE_WIDTHS:
        yield late_type(seed, HUGE_ROW, width)


@FAMILIES.register("delimited")
def generate(seed: int, count: int) -> Iterator[Member]:
    produced = 0
    for member in named(seed):
        if produced == count:
            return
        produced += 1
        yield member
    for index in range(count - produced):
        yield variant(seed, index)
