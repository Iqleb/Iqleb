#!/usr/bin/env python3
import os

import pyarrow as pa
import pyarrow.orc as orc

OUT = os.path.abspath(
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "core", "tests", "fixtures", "orc-timestamps")
)

FIXTURES = {
    "pre1970_fraction.orc": ("us", ["1969-07-20 20:17:40.5", "1969-12-31 23:59:59.5"]),
    "nanoseconds.orc": ("ns", ["2024-01-01 00:00:00.123456789", "1969-07-20 20:17:40.123456789"]),
}

os.makedirs(OUT, exist_ok=True)
for name, (unit, values) in FIXTURES.items():
    path = os.path.join(OUT, name)
    orc.write_table(pa.table({"t": pa.array(values).cast(pa.timestamp(unit))}), path)
    print(name, orc.read_table(path).column("t").to_string())
