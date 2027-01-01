#!/usr/bin/env python3
import os
from decimal import Decimal

import pyarrow as pa
import pyarrow.orc as orc

OUT = os.path.abspath(
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "core", "tests", "fixtures", "orc-decimals")
)

os.makedirs(OUT, exist_ok=True)
path = os.path.join(OUT, "prices.orc")
prices = pa.array([Decimal("19.99"), Decimal("5.00"), Decimal("1234.50")], pa.decimal128(10, 2))
orc.write_table(pa.table({"item": ["a", "b", "c"], "price": prices}), path)
print(orc.read_table(path).to_pydict())
