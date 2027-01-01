from __future__ import annotations

import pyarrow as pa
import pyarrow.parquet as pq

from . import Member, derive, per_index

WIDTHS = (1, 2, 17, 300, 1_000, 5_000, 10_000, 50_000)
WIDE_WIDTHS = (10_000, 50_000)
COMPRESSIONS = ("none", "snappy", "gzip", "brotli", "lz4", "zstd")
PAGE_VERSIONS = ("1.0", "2.0")
SHAPES = ("int64", "string", "float64", "struct", "list")


def column(shape: str, rows: int, value: int) -> pa.Array:
    if shape == "int64":
        return pa.array([value + row for row in range(rows)], pa.int64())
    if shape == "string":
        return pa.array([f"v{value}_{row}" for row in range(rows)], pa.string())
    if shape == "float64":
        return pa.array([value + row / 4 for row in range(rows)], pa.float64())
    if shape == "struct":
        return pa.array([{"a": value, "b": row} for row in range(rows)], pa.struct([("a", pa.int32()), ("b", pa.int32())]))
    return pa.array([[value, row] for row in range(rows)], pa.list_(pa.int32()))


@per_index("parquet_wide")
def parquet_wide_file(seed: int, index: int) -> Member:
    rng = derive(seed, "parquet_wide", index)
    width = rng.choice(WIDTHS)
    wide = width in WIDE_WIDTHS
    rows = rng.choice((0, 1)) if wide else rng.choice((0, 1, rng.randint(2, 200)))
    shapes = ("int64",) if wide and width > 10_000 else SHAPES
    columns = {f"c{position}": column(rng.choice(shapes), rows, position) for position in range(width)}
    sink = pa.BufferOutputStream()
    pq.write_table(
        pa.table(columns),
        sink,
        compression=rng.choice(COMPRESSIONS),
        use_dictionary=rng.random() < 0.5,
        data_page_version=rng.choice(PAGE_VERSIONS),
        row_group_size=rng.choice((None, 7, 64)),
        write_statistics=rng.random() < 0.5,
    )
    return f"parquet_wide_{index:04d}_{width}.parquet", sink.getvalue().to_pybytes()
