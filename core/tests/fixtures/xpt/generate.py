import datetime
import sys
from pathlib import Path

import numpy as np
import pandas as pd
import pyreadstat

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent


def numbers():
    return pd.DataFrame(
        {
            "n": [1.5, -2.25, np.nan, 0.1, 123456789.125, 1e-30, 0.0, 7e70],
            "s": ["a", "", "hello world", "x y", "abc", "z", "last", "Mixed Case"],
        }
    )


def dates():
    return pd.DataFrame(
        {
            "day": pd.Series(
                [datetime.date(1960, 1, 1), datetime.date(1970, 1, 1), datetime.date(2024, 2, 29), None, datetime.date(1900, 1, 1)],
                dtype=object,
            ),
            "moment": pd.to_datetime(
                ["1960-01-01 00:00:00", "1970-01-01 00:00:01", "2024-02-29 13:45:30", "2000-12-31 23:59:59", None]
            ),
        }
    )


def text(value):
    if value is None or value is pd.NaT or (isinstance(value, float) and np.isnan(value)):
        return ""
    if isinstance(value, pd.Timestamp):
        return value.strftime("%Y-%m-%dT%H:%M:%S")
    if isinstance(value, datetime.date):
        return value.isoformat()
    if isinstance(value, float):
        return repr(value).replace("e+", "e")
    return value if not any(c in value for c in ',"\n') else '"' + value.replace('"', '""') + '"'


def expected(frame, name):
    columns = []
    for column in frame.columns:
        cells = [text(value) for value in frame[column].tolist()]
        columns.append(cells)
    lines = [",".join(frame.columns)] + [",".join(row) for row in zip(*columns)]
    (OUT / f"{name}.expected.csv").write_text("\n".join(lines) + "\n", encoding="utf-8")


def write(frame, name, version=5, **options):
    path = OUT / f"{name}_v{version}.xpt"
    pyreadstat.write_xport(frame, str(path), file_format_version=version, table_name=name.upper(), **options)
    return path


expected(numbers(), "numbers")
expected(dates(), "dates")
expected(numbers().iloc[:0], "empty")

numbers_options = {"column_labels": ["A number", "Some text"], "variable_format": {"n": "BEST12"}}
dates_options = {"column_labels": ["A day", "A moment"], "variable_format": {"day": "DATE9", "moment": "DATETIME20"}}
write(numbers(), "numbers", **numbers_options)
write(numbers(), "numbers", 8, **numbers_options)
write(dates(), "dates", **dates_options)
write(numbers().iloc[:0], "empty", **numbers_options)

pandas_read = pd.read_sas(OUT / "numbers_v5.xpt", format="xport", encoding="ascii").iloc[:6]
assert np.array_equal(pandas_read["n"].to_numpy(), numbers()["n"].to_numpy()[:6], equal_nan=True)
assert pandas_read["s"].tolist() == numbers()["s"].tolist()[:6]


CORPUS = OUT.parents[2] / "fuzz" / "corpus" / "xpt_read"


def record(kind, tail):
    return f"HEADER RECORD*******{kind:<8}HEADER RECORD!!!!!!!{tail:<32}".encode()


def padded(raw, width=80):
    return raw.ljust(width, b" ")


def pad_records(raw):
    return padded(raw, -(-len(raw) // 80) * 80)


def namestr(name, numeric, width, position):
    fields = (
        (1 if numeric else 2).to_bytes(2, "big")
        + bytes(2)
        + width.to_bytes(2, "big")
        + bytes(2)
        + padded(name.encode(), 8)
        + padded(b"", 40)
        + padded(b"", 8)
        + bytes(6)
        + bytes(2)
        + padded(b"", 8)
        + bytes(4)
        + position.to_bytes(4, "big")
    )
    return fields.ljust(140, b"\0")


def member(name, variables, rows):
    out = record("MEMBER", "000000000000000001600000000140  ") + record("DSCRPTR", "0" * 30 + "  ")
    out += padded(f"SAS     {name:<8}SASDATA 9.4     X64_10PR".encode()) + padded(b"26OCT26:10:00:00")
    out += record("NAMESTR", f"000000{len(variables):04}" + "0" * 20 + "  ")
    position, described = 0, b""
    for variable, numeric, width in variables:
        described += namestr(variable, numeric, width, position)
        position += width
    out += pad_records(described) + record("OBS", "0" * 30 + "  ")
    return out + pad_records(b"".join(rows))


def library(*members):
    head = record("LIBRARY", "0" * 30 + "  ") + padded(b"SAS     SAS     SASLIB  9.4     X64_10PR") + padded(b"26OCT26:10:00:00")
    return head + b"".join(members)


def seeds():
    CORPUS.mkdir(parents=True, exist_ok=True)
    numbers_bytes = (OUT / "numbers_v5.xpt").read_bytes()
    start = numbers_bytes.index(b"HEADER RECORD*******OBS") + 80
    flipped = bytearray(numbers_bytes)
    flipped[640 + 1] ^= 0xFF
    vax = bytearray(numbers_bytes)
    vax[240 + 75 : 240 + 78] = b"136"
    edges = [bytes.fromhex(word) for word in ("4110000000000000", "c276a00000000000", "0010000000000000", "7fffffffffffffff", "8000000000000000")]
    tags = [bytes([tag]) + bytes(7) for tag in b"._ABZ"]
    texts = [bytes(text.ljust(6), "ascii") for text in ("a", "bcd", "e f")]
    files = {
        "numbers_v5.xpt": numbers_bytes,
        "dates_v5.xpt": (OUT / "dates_v5.xpt").read_bytes(),
        "empty_v5.xpt": (OUT / "empty_v5.xpt").read_bytes(),
        "numbers_v8.xpt": (OUT / "numbers_v8.xpt").read_bytes(),
        "numbers_v5_cut_in_data.xpt": numbers_bytes[: start + 20],
        "numbers_v5_cut_in_headers.xpt": numbers_bytes[:300],
        "numbers_v5_flipped_type.xpt": bytes(flipped),
        "numbers_v5_vax_namestr.xpt": bytes(vax),
        "ibm_edges.xpt": library(member("EDGES", [("x", True, 8)], edges)),
        "missing_kinds.xpt": library(member("TAGS", [("x", True, 8)], tags)),
        "two_members.xpt": library(
            member("FIRST", [("x", True, 8)], edges[:2]),
            member("SECOND", [("y", False, 6)], texts),
        ),
    }
    for name, raw in files.items():
        (CORPUS / name).write_bytes(raw)


seeds()
