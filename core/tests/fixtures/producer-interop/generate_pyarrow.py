import datetime as dt
import decimal
import sys
from pathlib import Path

import pyarrow as pa
import pyarrow.feather as feather
import pyarrow.ipc as ipc
import pyarrow.parquet as pq

out = Path(sys.argv[1])
version = pa.__version__
table = pa.table({
    "id": pa.array([1, 2, 3], pa.int64()),
    "big": pa.array([9007199254740993, -9223372036854775808, None], pa.int64()),
    "txt": pa.array(["00123", "", "علي"], pa.string()),
    "dec": pa.array([decimal.Decimal("12.50"), decimal.Decimal("0.07"), None], pa.decimal128(10, 2)),
    "ts": pa.array([dt.datetime(2024, 1, 15, 10, 30, 5, 123456), None, dt.datetime(1969, 12, 31, 23, 59, 59)], pa.timestamp("us")),
    "day": pa.array([dt.date(2024, 1, 1), dt.date(2024, 2, 29), None], pa.date32()),
    "f": pa.array([1.5, None, -0.25], pa.float64()),
    "flag": pa.array([True, None, False], pa.bool_()),
    "cat": pa.array(["a", "b", "a"]).dictionary_encode(),
})
pq.write_table(table, out / f"pyarrow-{version}.parquet", row_group_size=2)
feather.write_feather(table, out / f"pyarrow-{version}-lz4.feather")
feather.write_feather(table, out / f"pyarrow-{version}-zstd.feather", compression="zstd")
with ipc.new_file(out / f"pyarrow-{version}.arrow", table.schema) as writer:
    writer.write_table(table)
with ipc.new_stream(out / f"pyarrow-{version}.arrows", table.schema) as writer:
    writer.write_table(table)
