import decimal
import pathlib
import sys
import uuid

import pyarrow as pa
import pyarrow.parquet as pq

out = pathlib.Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
codes = pa.array([0, 1, None, 0], pa.int8())
categories = {
    "active": pa.array([True, False]),
    "device": pa.array([uuid.UUID(int=1).bytes, uuid.UUID(int=2).bytes], pa.binary(16)),
    "price": pa.array([decimal.Decimal("1.10"), decimal.Decimal("2.20")], pa.decimal128(5, 2)),
}
for name, values in categories.items():
    table = pa.table({"id": [1, 2, 3, 4], name: pa.DictionaryArray.from_arrays(codes, values)})
    pq.write_table(table, out / f"{name}.parquet")
    pq.write_table(table, out / f"{name}_no_arrow_schema.parquet", store_schema=False)

pair = pa.array([0, 1], pa.int8())
flags = pa.DictionaryArray.from_arrays(pair, pa.array([True, False]))
variants = {
    "struct_flag": pa.StructArray.from_arrays([flags], ["flag"]),
    "list_flag": pa.ListArray.from_arrays(pa.array([0, 1, 2], pa.int32()), flags),
    "dec256": pa.DictionaryArray.from_arrays(pair, pa.array([decimal.Decimal("1.10"), decimal.Decimal("2.20")], pa.decimal256(40, 2))),
    "fsb4": pa.DictionaryArray.from_arrays(pair, pa.array([b"abcd", b"efgh"], pa.binary(4))),
}
for name, column in variants.items():
    pq.write_table(pa.table({name: column}), out / f"{name}.parquet")
