from __future__ import annotations

import pyarrow as pa
import pyarrow.parquet as pq

from . import Member, derive, per_index

COMPRESSIONS = ("none", "snappy", "gzip", "zstd", "lz4", "brotli")
PAGE_VERSIONS = ("1.0", "2.0")
ENCODINGS = ("dictionary", "plain", "delta")
PREFIXES = ("user_", "name_", "/var/log/app/", "")
DELTA_COLUMNS = {
    "i32": "DELTA_BINARY_PACKED",
    "i64": "DELTA_BINARY_PACKED",
    "text": "DELTA_BYTE_ARRAY",
    "blob": "DELTA_LENGTH_BYTE_ARRAY",
}


def table_for(rng, rows: int, null_rate: float) -> pa.Table:
    prefix = rng.choice(PREFIXES)
    nullable = lambda draw: [None if rng.random() < null_rate else draw() for _ in range(rows)]
    return pa.table(
        {
            "i32": pa.array(nullable(lambda: rng.randint(-(2**20), 2**20)), pa.int32()),
            "i64": pa.array(nullable(lambda: rng.randint(-(2**40), 2**40)), pa.int64()),
            "f64": pa.array(nullable(lambda: rng.uniform(-1e6, 1e6)), pa.float64()),
            "text": pa.array(nullable(lambda: f"{prefix}{rng.randint(0, 10**rng.randint(1, 6))}"), pa.string()),
            "blob": pa.array(nullable(lambda: rng.randbytes(rng.randint(0, 12))), pa.binary()),
        }
    )


@per_index("parquet-pages")
def parquet_pages_file(seed: int, index: int) -> Member:
    rng = derive(seed, "parquet-pages", index)
    rows = rng.choice((0, 1, rng.randint(2, 400), rng.randint(1000, 6000)))
    table = table_for(rng, rows, rng.choice((0.0, 0.1, 0.6)))
    encoding = rng.choice(ENCODINGS)
    options = {}
    if encoding == "delta":
        options = {"use_dictionary": False, "column_encoding": DELTA_COLUMNS}
    elif encoding == "plain":
        options = {"use_dictionary": False}
    sink = pa.BufferOutputStream()
    pq.write_table(
        table,
        sink,
        compression=rng.choice(COMPRESSIONS),
        data_page_version=rng.choice(PAGE_VERSIONS),
        data_page_size=rng.choice((512, 4096, 1 << 20)),
        row_group_size=rng.choice((None, 500)),
        write_page_checksum=rng.random() < 0.6,
        write_statistics=rng.random() < 0.5,
        **options,
    )
    return f"parquet_pages_{index:04d}.parquet", sink.getvalue().to_pybytes()
