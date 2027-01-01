from __future__ import annotations

import datetime
from decimal import Decimal

import pyarrow as pa

from . import Member, derive, per_index

LETTERS = "abcxyz é漢😀 ,\""
ITEMS = {
    "int64": (pa.int64(), lambda r: r.randint(-(2**40), 2**40)),
    "string": (pa.string(), lambda r: "".join(r.choices(LETTERS, k=r.randint(0, 8)))),
    "binary": (pa.binary(), lambda r: r.randbytes(r.randint(0, 6))),
    "float32": (pa.float32(), lambda r: float(r.randint(-1000, 1000)) / 4),
    "bool": (pa.bool_(), lambda r: r.random() < 0.5),
    "date32": (pa.date32(), lambda r: datetime.date(1970, 1, 1) + datetime.timedelta(days=r.randint(0, 30000))),
    "timestamp": (pa.timestamp("us"), lambda r: datetime.datetime(2000, 1, 1) + datetime.timedelta(seconds=r.randint(0, 10**9))),
    "decimal": (pa.decimal128(18, 4), lambda r: Decimal(r.randint(-(10**15), 10**15)).scaleb(-4)),
    "struct": (
        pa.struct([("a", pa.int32()), ("b", pa.string())]),
        lambda r: {"a": r.randint(0, 99), "b": "".join(r.choices(LETTERS, k=r.randint(0, 4)))},
    ),
}
NULL_RATES = (0.0, 0.2, 0.6, 1.0)
SHAPES = ("list", "large_list", "list_view", "large_list_view", "view_of_view", "struct_of_view", "plain")


def child_values(rng, kind: str, length: int):
    arrow_type, draw = ITEMS[kind]
    return pa.array([None if rng.random() < 0.15 else draw(rng) for _ in range(length)], arrow_type)


def slots(rng, rows: int, child_length: int, null_rate: float):
    offsets, sizes, mask = [], [], []
    for _ in range(rows):
        size = rng.randint(0, min(5, child_length))
        offsets.append(rng.randint(0, child_length - size))
        sizes.append(size)
        mask.append(rng.random() < null_rate)
    return offsets, sizes, mask


def view(rng, rows: int, child, large: bool, null_rate: float):
    offsets, sizes, mask = slots(rng, rows, len(child), null_rate)
    kind = pa.LargeListViewArray if large else pa.ListViewArray
    width = pa.int64() if large else pa.int32()
    return kind.from_arrays(pa.array(offsets, width), pa.array(sizes, width), child, mask=pa.array(mask, pa.bool_()))


def plain_list(rng, rows: int, child, large: bool, null_rate: float):
    offsets, sizes, mask = slots(rng, rows, len(child), null_rate)
    pieces = [None if mask[i] else child.slice(offsets[i], sizes[i]).to_pylist() for i in range(rows)]
    return pa.array(pieces, pa.large_list(child.type) if large else pa.list_(child.type))


def column(rng, rows: int, shape: str, null_rate: float):
    kind = rng.choice(sorted(ITEMS))
    child = child_values(rng, kind, rng.randint(0, 40))
    if shape == "plain":
        return pa.array([None if rng.random() < null_rate else rng.randint(0, 99) for _ in range(rows)], pa.int64())
    if shape in ("list", "large_list"):
        return plain_list(rng, rows, child, shape == "large_list", null_rate)
    if shape in ("list_view", "large_list_view"):
        return view(rng, rows, child, shape == "large_list_view", null_rate)
    if shape == "view_of_view":
        inner = view(rng, rng.randint(0, 20), child, False, 0.2)
        return view(rng, rows, inner, rng.random() < 0.5, null_rate)
    inner = view(rng, rows, child, False, 0.0)
    return pa.StructArray.from_arrays([inner, pa.array(range(rows), pa.int32())], names=["items", "n"])


@per_index("arrow_ipc")
def arrow_ipc_file(seed: int, index: int) -> Member:
    rng = derive(seed, "arrow_ipc", index)
    rows = rng.choice((0, 1, rng.randint(2, 120)))
    null_rate = rng.choice(NULL_RATES)
    columns = {}
    for position in range(rng.randint(1, 5)):
        shape = rng.choice(SHAPES)
        columns[f"c{position}_{shape}"] = column(rng, rows, shape, null_rate)
    table = pa.table(columns)
    sink = pa.BufferOutputStream()
    with pa.ipc.new_file(sink, table.schema) as writer:
        writer.write_table(table, max_chunksize=rng.choice((None, 7, 64)))
    return f"arrow_ipc_{index:04d}.arrow", sink.getvalue().to_pybytes()
