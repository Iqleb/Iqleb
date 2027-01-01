from __future__ import annotations

import pyarrow as pa
import pyarrow.parquet as pq

from . import Member, derive, per_index
from ..parquet_footer import with_truncated_bounds, without_exact_flags

ROW_COUNTS = (8191, 8192, 8193, 16385)
WRITERS = ("plain", "nostats", "inexact", "truncated")
CODECS = ("NONE", "SNAPPY", "ZSTD")
PAGE_VERSIONS = ("1.0", "2.0")
TRUNCATED_WIDTH = 16
SHORTEST, LONGEST = 40, 200
LETTERS = bytes(b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 _-"[byte % 64] for byte in range(256))
STRUCT = pa.struct([("a", pa.int32()), ("b", pa.string())])


def long_string(rng) -> str:
    return rng.randbytes(rng.randint(SHORTEST, LONGEST)).translate(LETTERS).decode()


def table(rng, rows: int) -> pa.Table:
    texts = [None if rng.random() < 0.1 else long_string(rng) for _ in range(rows)]
    floats = [float("nan") if rng.random() < 0.05 else rng.uniform(-1e6, 1e6) for _ in range(rows)]
    floats[rng.randrange(rows)] = 0.5
    lists = [[rng.randint(-9, 9) for _ in range(rng.randint(0, 3))] for _ in range(rows)]
    structs = [{"a": rng.randint(-9, 9), "b": long_string(rng)} for _ in range(rows)]
    return pa.table(
        {
            "id": pa.array(range(rows), pa.int64()),
            "s": pa.array(texts, pa.string()),
            "f": pa.array(floats, pa.float64()),
            "l": pa.array(lists, pa.list_(pa.int32())),
            "st": pa.array(structs, STRUCT),
        }
    )


def footer(writer: str, data: bytes) -> bytes:
    if writer == "inexact":
        return without_exact_flags(data)
    if writer == "truncated":
        return with_truncated_bounds(data, TRUNCATED_WIDTH)
    return data


@per_index("parquet_large")
def parquet_large_file(seed: int, index: int) -> Member:
    rng = derive(seed, "parquet_large", index)
    rows = ROW_COUNTS[index % len(ROW_COUNTS)]
    writer = WRITERS[index // len(ROW_COUNTS) % len(WRITERS)]
    sink = pa.BufferOutputStream()
    pq.write_table(
        table(rng, rows),
        sink,
        compression=rng.choice(CODECS),
        use_dictionary=rng.random() < 0.5,
        data_page_version=rng.choice(PAGE_VERSIONS),
        row_group_size=rng.choice((2048, 8192, rows)),
        write_statistics=writer != "nostats",
    )
    return f"large_{index:04d}_{rows}_{writer}.parquet", footer(writer, sink.getvalue().to_pybytes())
