from __future__ import annotations

import zlib
from dataclasses import dataclass
from typing import Iterator

import numpy as np
import pyarrow as pa

from .columns import ColumnSpec
from .schemas import DatasetSpec

DEFAULT_SEED = 20260801

TARGET_CELLS_PER_BATCH = 2_000_000
MIN_BATCH_ROWS = 1 << 10
MAX_BATCH_ROWS = 1 << 20


def batch_rows_for(column_count: int) -> int:
    if column_count <= 0:
        raise ValueError("a schema needs at least one column")
    target = max(TARGET_CELLS_PER_BATCH // column_count, 1)
    rows = 1 << max(0, target.bit_length() - 1)
    return min(max(rows, MIN_BATCH_ROWS), MAX_BATCH_ROWS)


@dataclass(frozen=True)
class DataGenerator:
    spec: DatasetSpec
    rows: int
    seed: int = DEFAULT_SEED
    batch_rows: int | None = None

    def __post_init__(self) -> None:
        if self.rows < 0:
            raise ValueError(f"rows must not be negative, got {self.rows}")
        if self.batch_rows is None:
            object.__setattr__(self, "batch_rows", batch_rows_for(len(self.spec.columns)))
        elif self.batch_rows <= 0:
            raise ValueError(f"batch_rows must be positive, got {self.batch_rows}")

    @property
    def schema(self) -> pa.Schema:
        return self.spec.arrow_schema

    def batches(self) -> Iterator[pa.RecordBatch]:
        schema = self.schema
        remaining = self.rows
        offset = 0
        batch_index = 0
        while remaining > 0:
            size = min(self.batch_rows, remaining)
            arrays = [
                column.build(self._rng(column, batch_index), size, offset)
                for column in self.spec.columns
            ]
            yield pa.RecordBatch.from_arrays(arrays, schema=schema)
            remaining -= size
            offset += size
            batch_index += 1

    def table(self) -> pa.Table:
        return pa.Table.from_batches(list(self.batches()), schema=self.schema)

    def _rng(self, column: ColumnSpec, batch_index: int) -> np.random.Generator:
        key = zlib.crc32(f"{self.spec.name}\0{column.name}".encode())
        return np.random.default_rng(
            np.random.SeedSequence(self.seed, spawn_key=(key, batch_index))
        )
