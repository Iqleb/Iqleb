from __future__ import annotations

import datetime
import io
import os
import time
from decimal import Decimal, getcontext

import pyarrow as pa
import pyarrow.orc as po
import pyorc

from . import Member, derive, per_index

os.environ["TZ"] = "UTC"
if hasattr(time, "tzset"):
    time.tzset()
getcontext().prec = 100

NS = 1_000_000_000
COMPRESSIONS = ("uncompressed", "snappy", "zlib", "lz4", "zstd")
PYORC_COMPRESSIONS = {
    "uncompressed": pyorc.CompressionKind.NONE,
    "snappy": pyorc.CompressionKind.SNAPPY,
    "zlib": pyorc.CompressionKind.ZLIB,
    "lz4": pyorc.CompressionKind.LZ4,
    "zstd": pyorc.CompressionKind.ZSTD,
}
SCALARS = ("tinyint", "smallint", "int", "bigint", "boolean", "float", "double", "string", "binary", "date", "timestamp")
STRIPES = (4096, 65536, 64 * 1024 * 1024)
UTC = datetime.timezone.utc


class NanosecondConverter(pyorc.converters.ORCConverter):
    @staticmethod
    def to_orc(value, timezone):
        return value // NS, value % NS

    @staticmethod
    def from_orc(seconds, nanoseconds, timezone):
        return seconds * NS + nanoseconds


def timestamps(rng, rows: int, unit: str) -> list[int | None]:
    fractional = rng.choice((0.0, 0.3, 0.5, 0.5, 0.7, 1.0))
    null_rate = rng.choice((0.0, 0.0, 0.1))
    low, high = -2_208_988_800, 9_000_000_000
    out = []
    for _ in range(rows):
        if rng.random() < null_rate:
            out.append(None)
            continue
        nanos = 0
        if rng.random() < fractional:
            nanos = rng.randrange(1, 1_000_000) * 1000 if unit == "us" else rng.randrange(1, NS)
        out.append(rng.randrange(low, high) * NS + nanos)
    return out


def decimals(rng, rows: int, precision: int, scale: int) -> list[Decimal | None]:
    limit = 10**precision - 1
    return [
        None if rng.random() < 0.1 else Decimal(rng.randrange(-limit, limit + 1)).scaleb(-scale)
        for _ in range(rows)
    ]


def pyorc_bytes(schema: str, rows, rng, compression: str, converters=None) -> bytes:
    sink = io.BytesIO()
    writer = pyorc.Writer(
        sink,
        schema,
        compression=PYORC_COMPRESSIONS[compression],
        stripe_size=rng.choice(STRIPES),
        batch_size=rng.choice((64, 1024)),
        converters=converters,
    )
    for row in rows:
        writer.write(row)
    writer.close()
    return sink.getvalue()


def arrow_bytes(table: pa.Table, rng, compression: str) -> bytes:
    sink = io.BytesIO()
    po.write_table(
        table,
        sink,
        compression=compression,
        stripe_size=rng.choice(STRIPES),
        batch_size=rng.choice((64, 1024)),
    )
    return sink.getvalue()


def arrow_timestamp_file(rng, compression: str) -> bytes:
    unit = rng.choice(("us", "ns"))
    values = timestamps(rng, rng.choice((20, 200, 3000, 6000)), unit)
    divisor = 1000 if unit == "us" else 1
    column = pa.array([None if v is None else v // divisor for v in values], pa.int64()).cast(pa.timestamp(unit))
    return arrow_bytes(pa.table({"t": column}), rng, compression)


def pyorc_timestamp_file(rng, compression: str) -> bytes:
    unit = rng.choice(("us", "ns"))
    values = timestamps(rng, rng.choice((20, 200, 3000)), unit)
    return pyorc_bytes(
        "struct<t:timestamp>", ((v,) for v in values), rng, compression,
        {pyorc.TypeKind.TIMESTAMP: NanosecondConverter},
    )


def decimal_file(rng, compression: str, index: int) -> bytes:
    precision = index % 38 + 1
    scale = rng.randrange(0, precision + 1)
    values = decimals(rng, rng.choice((1, 40, 1000)), precision, scale)
    return pyorc_bytes(f"struct<d:decimal({precision},{scale})>", ((v,) for v in values), rng, compression)


def node(rng, depth: int = 0) -> tuple:
    roll = rng.random()
    if depth < 2 and roll < 0.15:
        return ("list", node(rng, depth + 1))
    if depth < 2 and roll < 0.25:
        return ("map", node(rng, depth + 1))
    if depth < 2 and roll < 0.35:
        return ("struct", [(f"f{i}", node(rng, depth + 1)) for i in range(rng.randrange(1, 4))])
    if roll < 0.55:
        precision = rng.randrange(1, 39)
        return ("decimal", precision, rng.randrange(0, precision + 1))
    return (rng.choice(SCALARS),)


def text(shape: tuple) -> str:
    kind = shape[0]
    if kind == "list":
        return f"array<{text(shape[1])}>"
    if kind == "map":
        return f"map<string,{text(shape[1])}>"
    if kind == "struct":
        return "struct<" + ",".join(f"{name}:{text(child)}" for name, child in shape[1]) + ">"
    if kind == "decimal":
        return f"decimal({shape[1]},{shape[2]})"
    return kind


def value(rng, shape: tuple):
    if rng.random() < 0.1:
        return None
    kind = shape[0]
    if kind == "list":
        return [value(rng, shape[1]) for _ in range(rng.randrange(0, 4))]
    if kind == "map":
        return {key: value(rng, shape[1]) for key in rng.sample("abcd", rng.randrange(0, 4))}
    if kind == "struct":
        return tuple(value(rng, child) for _, child in shape[1])
    if kind == "decimal":
        limit = 10 ** shape[1] - 1
        return Decimal(rng.randrange(-limit, limit + 1)).scaleb(-shape[2])
    ints = {"tinyint": 8, "smallint": 16, "int": 32, "bigint": 64}
    if kind in ints:
        return rng.randrange(-(2 ** (ints[kind] - 1)), 2 ** (ints[kind] - 1))
    if kind == "boolean":
        return rng.random() < 0.5
    if kind in ("float", "double"):
        return rng.randrange(-10000, 10000) / 8
    if kind == "string":
        return "".join(rng.choice("abcxyz é,\"") for _ in range(rng.randrange(0, 12)))
    if kind == "binary":
        return bytes(rng.randrange(256) for _ in range(rng.randrange(0, 8)))
    if kind == "date":
        return datetime.date(1970, 1, 1) + datetime.timedelta(days=rng.randrange(-30000, 40000))
    return datetime.datetime(1970, 1, 1, tzinfo=UTC) + datetime.timedelta(
        seconds=rng.randrange(-2_000_000_000, 4_000_000_000), microseconds=rng.randrange(1_000_000)
    )


def mixed_file(rng, compression: str) -> bytes:
    columns = [(f"c{slot}", node(rng)) for slot in range(rng.randrange(1, 6))]
    schema = "struct<" + ",".join(f"{name}:{text(shape)}" for name, shape in columns) + ">"
    rows = rng.choice((0, 1, 100, 2000))
    return pyorc_bytes(schema, (tuple(value(rng, shape) for _, shape in columns) for _ in range(rows)), rng, compression)


def arrow_mixed_file(rng, compression: str) -> bytes:
    rows = rng.choice((0, 1, 50, 2000))
    precision = rng.choice((3, 9, 18, 19, 38))
    limit = 10**precision - 1
    return arrow_bytes(
        pa.table(
            {
                "ts": pa.array([rng.randrange(-(2**31), 2**31) * 1000 for _ in range(rows)], pa.int64()).cast(
                    pa.timestamp("us", rng.choice((None, "UTC")))
                ),
                "dec": pa.array(
                    [Decimal(rng.randrange(-limit, limit + 1)).scaleb(-2) for _ in range(rows)],
                    pa.decimal128(precision, 2),
                ),
                "lst": pa.array([[i, i + 1] for i in range(rows)], pa.list_(pa.int32())),
                "obj": pa.array(
                    [{"a": i, "b": [str(i)]} for i in range(rows)],
                    pa.struct([("a", pa.int64()), ("b", pa.list_(pa.string()))]),
                ),
            }
        ),
        rng,
        compression,
    )


def empty_file(rng, compression: str) -> bytes:
    schema = rng.choice(("struct<a:int>", "struct<t:timestamp,d:decimal(10,2)>", "struct<l:array<timestamp>,m:map<string,decimal(30,4)>>"))
    return pyorc_bytes(schema, (), rng, compression)


@per_index("orc")
def orc_file(seed: int, index: int) -> Member:
    rng = derive(seed, "orc", index)
    compression = rng.choice(COMPRESSIONS)
    kind = index % 8
    if kind in (0, 1):
        data = arrow_timestamp_file(rng, compression)
    elif kind == 2:
        data = pyorc_timestamp_file(rng, compression)
    elif kind == 3:
        data = decimal_file(rng, compression, index // 8)
    elif kind in (4, 5):
        data = mixed_file(rng, compression)
    elif kind == 6:
        data = arrow_mixed_file(rng, compression)
    else:
        data = empty_file(rng, compression)
    return f"orc_{index:04d}_{compression}.orc", data
