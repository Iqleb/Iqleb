from __future__ import annotations

import datetime
from decimal import Decimal

import pyarrow as pa
import pyarrow.parquet as pq

from . import Member, derive, per_index

LETTERS = "abcxyz é漢😀 ,\""
KINDS = {
    "int32": (pa.int32(), lambda r: r.randint(-(2**31), 2**31 - 1)),
    "int64": (pa.int64(), lambda r: r.randint(-(2**63), 2**63 - 1)),
    "float64": (pa.float64(), lambda r: r.uniform(-1e6, 1e6)),
    "bool": (pa.bool_(), lambda r: r.random() < 0.5),
    "string": (pa.string(), lambda r: "".join(r.choices(LETTERS, k=r.randint(0, 12)))),
    "binary": (pa.binary(), lambda r: r.randbytes(r.randint(0, 8))),
    "date32": (pa.date32(), lambda r: datetime.date(1970, 1, 1) + datetime.timedelta(days=r.randint(0, 30000))),
    "timestamp": (
        pa.timestamp("us"),
        lambda r: datetime.datetime(2000, 1, 1) + datetime.timedelta(seconds=r.randint(0, 10**9), microseconds=r.randint(0, 999999)),
    ),
    "decimal": (pa.decimal128(18, 4), lambda r: Decimal(r.randint(-(10**17), 10**17)).scaleb(-4)),
    "list": (pa.list_(pa.int32()), lambda r: [r.randint(0, 99) for _ in range(r.randint(0, 4))]),
    "struct": (
        pa.struct([("a", pa.int32()), ("b", pa.string())]),
        lambda r: {"a": r.randint(0, 99), "b": "".join(r.choices(LETTERS, k=r.randint(0, 4)))},
    ),
}
NULL_RATES = (0.0, 0.1, 0.5, 1.0)
COMPRESSIONS = ("none", "snappy", "gzip", "zstd")
PAGE_VERSIONS = ("1.0", "2.0")
ROW_GROUPS = (None, 7, 64)


@per_index("parquet")
def parquet_file(seed: int, index: int) -> Member:
    rng = derive(seed, "parquet", index)
    kinds = sorted(KINDS)
    rows = rng.choice((0, 1, rng.randint(2, 300)))
    null_rate = rng.choice(NULL_RATES)
    columns = {}
    for position in range(rng.randint(1, 8)):
        kind = rng.choice(kinds)
        arrow_type, draw = KINDS[kind]
        columns[f"c{position}_{kind}"] = pa.array(
            [None if rng.random() < null_rate else draw(rng) for _ in range(rows)], arrow_type
        )
    sink = pa.BufferOutputStream()
    pq.write_table(
        pa.table(columns),
        sink,
        compression=rng.choice(COMPRESSIONS),
        use_dictionary=rng.random() < 0.5,
        data_page_version=rng.choice(PAGE_VERSIONS),
        row_group_size=rng.choice(ROW_GROUPS),
        write_statistics=rng.random() < 0.5,
    )
    return f"parquet_{index:04d}.parquet", sink.getvalue().to_pybytes()
