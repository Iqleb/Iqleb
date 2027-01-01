from __future__ import annotations

import pyarrow as pa

from . import Member, derive, per_index

VALUES = {
    "int8": (pa.int8(), lambda i: i % 100),
    "int64": (pa.int64(), lambda i: i),
    "float16": (pa.float16(), lambda i: float(i % 100)),
    "float64": (pa.float64(), lambda i: i / 4),
    "bool": (pa.bool_(), lambda i: i % 2 == 0),
    "string": (pa.string(), lambda i: f"v{i}"),
    "large_string": (pa.large_string(), lambda i: f"v{i}"),
    "binary": (pa.binary(), lambda i: b"x%d" % i),
    "fixed_binary": (pa.binary(1), lambda i: bytes([i % 200])),
    "date32": (pa.date32(), lambda i: i),
    "date64": (pa.date64(), lambda i: i * 86400000),
    "timestamp": (pa.timestamp("us"), lambda i: i),
    "duration": (pa.duration("us"), lambda i: i),
    "interval": (pa.month_day_nano_interval(), lambda i: pa.MonthDayNano([i % 10, i % 10, i % 10])),
    "decimal128": (pa.decimal128(20, 0), lambda i: i),
    "decimal256": (pa.decimal256(40, 0), lambda i: i),
    "list": (pa.list_(pa.int8()), lambda i: [i % 100]),
    "list_string": (pa.list_(pa.string()), lambda i: [f"s{i}"]),
    "map": (pa.map_(pa.int8(), pa.int8()), lambda i: [(i % 100, i % 50)]),
    "struct": (
        pa.struct([("a", pa.int8()), ("b", pa.int8())]),
        lambda i: {"a": i % 100, "b": (i + 1) % 100},
    ),
    "string_view": (pa.string_view(), lambda i: f"v{i}"),
    "binary_view": (pa.binary_view(), lambda i: b"x%d" % i),
}


@per_index("arrow_ipc_dictionaries")
def dictionary_file(seed: int, index: int) -> Member:
    rng = derive(seed, "arrow_ipc_dictionaries", index)
    kind = sorted(VALUES)[index % len(VALUES)]
    value_type, draw = VALUES[kind]
    long_run = index % 8 == 7
    batches = rng.randint(1000, 1600) if long_run else rng.randint(1, 120)
    per_delta = rng.randint(1, 3) if long_run else rng.randint(1, 30)
    columns = 1 if long_run else rng.randint(1, 3)
    values = pa.array([draw(i) for i in range(batches * per_delta)], value_type)
    schema = pa.schema([(f"c{c}", pa.dictionary(pa.int32(), value_type)) for c in range(columns)])
    sink = pa.BufferOutputStream()
    options = pa.ipc.IpcWriteOptions(emit_dictionary_deltas=True)
    with pa.ipc.new_file(sink, schema, options=options) as writer:
        for batch in range(batches):
            dictionary = values.slice(0, (batch + 1) * per_delta)
            key = pa.array([rng.randint(0, len(dictionary) - 1)], pa.int32())
            columns_out = [pa.DictionaryArray.from_arrays(key, dictionary) for _ in range(columns)]
            writer.write_batch(pa.record_batch(columns_out, schema=schema))
    return f"arrow_ipc_dictionaries_{index:04d}_{kind}.arrow", sink.getvalue().to_pybytes()
