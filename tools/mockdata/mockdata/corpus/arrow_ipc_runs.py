from __future__ import annotations

import datetime
from decimal import Decimal

import pyarrow as pa

from . import Member, derive, per_index

LETTERS = "abcxyz é漢😀 ,\""
RUN_END_TYPES = (pa.int16(), pa.int32(), pa.int64())
VALUES = {
    "int8": (pa.int8(), lambda r: r.randint(-100, 100)),
    "int16": (pa.int16(), lambda r: r.randint(-30000, 30000)),
    "int32": (pa.int32(), lambda r: r.randint(-(2**30), 2**30)),
    "int64": (pa.int64(), lambda r: r.randint(-(2**40), 2**40)),
    "uint32": (pa.uint32(), lambda r: r.randint(0, 2**31)),
    "float64": (pa.float64(), lambda r: float(r.randint(-1000, 1000)) / 8),
    "bool": (pa.bool_(), lambda r: r.random() < 0.5),
    "string": (pa.string(), lambda r: "".join(r.choices(LETTERS, k=r.randint(0, 12)))),
    "large_string": (pa.large_string(), lambda r: "".join(r.choices(LETTERS, k=r.randint(0, 12)))),
    "binary": (pa.binary(), lambda r: r.randbytes(r.randint(0, 8))),
    "date32": (pa.date32(), lambda r: datetime.date(1970, 1, 1) + datetime.timedelta(days=r.randint(0, 30000))),
    "timestamp": (pa.timestamp("us"), lambda r: datetime.datetime(2000, 1, 1) + datetime.timedelta(seconds=r.randint(0, 10**9))),
    "decimal": (pa.decimal128(18, 4), lambda r: Decimal(r.randint(-(10**15), 10**15)).scaleb(-4)),
    "struct": (
        pa.struct([("a", pa.int32()), ("b", pa.string())]),
        lambda r: {"a": r.randint(0, 99), "b": "".join(r.choices(LETTERS, k=r.randint(0, 4)))},
    ),
}
SHAPES = ("flat", "struct_of_runs", "list_of_runs", "run_of_lists")


def run_array(rng, rows: int, kind: str):
    arrow_type, draw = VALUES[kind]
    run_end_type = rng.choice(RUN_END_TYPES)
    ends, at = [], 0
    while at < rows:
        at = min(rows, at + rng.randint(1, max(1, rows // rng.choice((1, 3, 20)))))
        ends.append(at)
    values = pa.array([None if rng.random() < 0.15 else draw(rng) for _ in ends], arrow_type)
    return pa.RunEndEncodedArray.from_arrays(pa.array(ends, run_end_type), values)


def column(rng, rows: int, shape: str):
    kind = rng.choice(sorted(VALUES))
    if shape == "flat":
        return run_array(rng, rows, kind)
    if shape == "struct_of_runs":
        return pa.StructArray.from_arrays([run_array(rng, rows, kind), pa.array(range(rows), pa.int32())], names=["r", "n"])
    if shape == "list_of_runs":
        child = rng.randint(1, 2000)
        offsets = sorted(rng.randint(0, child) for _ in range(rows - 1))
        return pa.ListArray.from_arrays(pa.array([0, *offsets, child], pa.int32()), run_array(rng, child, kind))
    values = pa.array(
        [None if rng.random() < 0.2 else [rng.randint(0, 9) for _ in range(rng.randint(0, 3))] for _ in range(rng.randint(1, 5))],
        pa.list_(pa.int32()),
    )
    ends = sorted(rng.sample(range(1, rows), len(values) - 1)) + [rows] if rows >= len(values) else None
    if ends is None:
        return run_array(rng, rows, "int32")
    return pa.RunEndEncodedArray.from_arrays(pa.array(ends, pa.int32()), values)


@per_index("arrow_ipc_runs")
def arrow_ipc_runs_file(seed: int, index: int) -> Member:
    rng = derive(seed, "arrow_ipc_runs", index)
    rows = rng.choice((1, 2, rng.randint(3, 200), rng.randint(200, 3000)))
    columns = {}
    for position in range(rng.randint(1, 4)):
        shape = rng.choice(SHAPES)
        columns[f"c{position}_{shape}"] = column(rng, rows, shape)
    table = pa.table(columns)
    sink = pa.BufferOutputStream()
    with pa.ipc.new_file(sink, table.schema) as writer:
        writer.write_table(table, max_chunksize=rng.choice((None, 7, 64, 1000)))
    return f"arrow_ipc_runs_{index:04d}.arrow", sink.getvalue().to_pybytes()
