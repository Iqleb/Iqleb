from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Mapping, Sequence

import pyarrow as pa

from .columns import (
    BooleanColumn,
    CategoricalColumn,
    ColumnSpec,
    DateColumn,
    DecimalColumn,
    FloatColumn,
    IntegerColumn,
    ListColumn,
    SequentialColumn,
    StringColumn,
    StructColumn,
    TimestampColumn,
    UuidColumn,
    column_from_dict,
)
from .paths import require_component
from .registry import Registry

SCHEMAS: Registry = Registry("schema")


@dataclass(frozen=True)
class DatasetSpec:
    name: str
    columns: Sequence[ColumnSpec]
    description: str = ""
    formats: frozenset[str] | None = None

    def __post_init__(self) -> None:
        require_component("schema name", self.name)
        if not self.columns:
            raise ValueError(f"schema {self.name!r} has no columns")
        seen = [c.name for c in self.columns]
        duplicates = {n for n in seen if seen.count(n) > 1}
        if duplicates:
            raise ValueError(f"schema {self.name!r} repeats column name(s) {sorted(duplicates)}")

    @property
    def arrow_schema(self) -> pa.Schema:
        return pa.schema([(c.name, c.arrow_type()) for c in self.columns])

    @property
    def has_nested(self) -> bool:
        return any(
            pa.types.is_nested(c.arrow_type()) for c in self.columns
        )

    def supports(self, format_name: str) -> bool:
        return self.formats is None or format_name in self.formats

    def to_dict(self) -> dict[str, Any]:
        return {
            "name": self.name,
            "description": self.description,
            "formats": sorted(self.formats) if self.formats else None,
            "columns": [c.to_dict() for c in self.columns],
        }

    @classmethod
    def from_dict(cls, payload: Mapping[str, Any]) -> "DatasetSpec":
        formats = payload.get("formats")
        return cls(
            name=payload["name"],
            description=payload.get("description", ""),
            formats=frozenset(formats) if formats else None,
            columns=tuple(column_from_dict(c) for c in payload["columns"]),
        )


def get_schema(name: str) -> DatasetSpec:
    return SCHEMAS[name]()


@SCHEMAS.register("customers")
def customers() -> DatasetSpec:
    return DatasetSpec(
        name="customers",
        description=(
            "One row per customer account. Mixed types with a skewed country "
            "distribution and two nullable columns — the default fixture for "
            "exercising type inference across every format."
        ),
        columns=(
            SequentialColumn("customer_id", description="Dense row counter, 1-based.", start=1),
            UuidColumn("account_uuid"),
            StringColumn("full_name", mode="name"),
            StringColumn("email", mode="email"),
            CategoricalColumn(
                "country",
                categories=("NL", "DE", "FR", "GB", "US", "JP", "BR", "ZA"),
                weights=(30, 22, 14, 12, 10, 6, 4, 2),
                description="ISO country code, deliberately skewed toward NL/DE.",
            ),
            CategoricalColumn(
                "tier", categories=("free", "pro", "enterprise"), weights=(70, 25, 5)
            ),
            IntegerColumn(
                "age", low=18, high=90, distribution="normal", dist_params={"mean": 41, "std": 13}
            ),
            FloatColumn(
                "balance",
                distribution="lognormal",
                dist_params={"mean": 5.5, "sigma": 1.1},
                decimals=2,
                description="Account balance; lognormal, so the tail is long.",
            ),
            IntegerColumn("visits", low=1, high=5_000, distribution="zipf", dist_params={"a": 1.8}),
            BooleanColumn("active", true_pct=0.82),
            DateColumn("signup_date", start="2019-01-01", end="2026-07-31"),
            TimestampColumn("last_seen_at", null_pct=0.12),
            StringColumn("notes", mode="sentence", min_words=3, max_words=10, null_pct=0.30),
        ),
    )


@SCHEMAS.register("events")
def events() -> DatasetSpec:
    return DatasetSpec(
        name="events",
        description=(
            "Append-only event log, one row per event, timestamps strictly "
            "increasing across the whole file. Narrow by design: the large-scale "
            "fixture."
        ),
        columns=(
            SequentialColumn("event_seq", start=1),
            UuidColumn("event_id"),
            TimestampColumn(
                "occurred_at",
                start="2026-01-01T00:00:00",
                monotonic=True,
                step_seconds=0.25,
                description="Monotonic: start + row_index * 0.25s + jitter.",
            ),
            CategoricalColumn(
                "event_type",
                categories=("view", "click", "convert", "error", "logout"),
                weights=(58, 28, 7, 4, 3),
                dictionary=True,
                description="Dictionary-encoded, to exercise Parquet dictionary pages.",
            ),
            CategoricalColumn("platform", categories=("web", "ios", "android", "cli")),
            FloatColumn(
                "duration_ms", distribution="exponential", dist_params={"scale": 250.0}, decimals=3
            ),
            IntegerColumn("status_code", low=200, high=599, bits=32),
            BooleanColumn("is_error", true_pct=0.04),
        ),
    )


@SCHEMAS.register("financials")
def financials() -> DatasetSpec:
    return DatasetSpec(
        name="financials",
        description=(
            "One row per ledger entry. Four decimal128 columns at three "
            "precisions and three scales, which is also three different "
            "Parquet physical encodings: precision 5 stores as INT32, 18 as "
            "INT64 and 38 as a fixed-length byte array. The fixture for "
            "values that survive a format only if it stores them exactly."
        ),
        columns=(
            SequentialColumn("entry_id", description="Dense row counter, 1-based.", start=1),
            DateColumn("booked_on", start="2024-01-01", end="2026-07-31"),
            CategoricalColumn(
                "currency",
                categories=("EUR", "USD", "GBP", "JPY", "BRL"),
                weights=(40, 30, 15, 10, 5),
            ),
            DecimalColumn(
                "amount",
                precision=18,
                scale=2,
                low="0.01",
                high="250000.00",
                distribution="lognormal",
                dist_params={"mean": 6.2, "sigma": 1.4},
                description=(
                    "Invoice amount in major units, two decimal places. "
                    "Lognormal, so the tail is long. Parquet stores this as "
                    "INT64."
                ),
            ),
            DecimalColumn(
                "unit_price",
                precision=38,
                scale=6,
                low="0.000001",
                high="99999.999999",
                description=(
                    "Six decimal places at a precision no int64 can hold, so "
                    "Parquet stores it as a 16-byte fixed-length byte array. "
                    "A float64 holds these magnitudes but not their declared "
                    "scale: 0.250000 comes back 0.25."
                ),
            ),
            DecimalColumn(
                "tax_rate",
                precision=5,
                scale=4,
                low="0.0000",
                high="0.2500",
                description="Rate in 0..0.25 at four decimal places; Parquet stores it as INT32.",
            ),
            DecimalColumn(
                "adjustment",
                precision=18,
                scale=2,
                low="-5000.00",
                high="5000.00",
                null_pct=0.20,
                description="Signed and nullable: negatives and nulls in one exact column.",
            ),
            StringColumn("reference", mode="pattern", pattern="INV-{index:08d}"),
        ),
    )


@SCHEMAS.register("sensors")
def sensors() -> DatasetSpec:
    readings = tuple(
        FloatColumn(
            f"reading_{i:02d}",
            distribution="normal",
            dist_params={"mean": 20.0 + i, "std": 3.5},
            null_pct=0.02 if i % 4 == 0 else 0.0,
        )
        for i in range(10)
    )
    return DatasetSpec(
        name="sensors",
        description=(
            "Ten float channels plus a monotonic clock and a device id. "
            "Numeric-heavy on purpose: codec and float-precision fixture."
        ),
        columns=(
            TimestampColumn("sampled_at", start="2026-06-01T00:00:00", monotonic=True, step_seconds=0.1),
            CategoricalColumn(
                "device_id", categories=tuple(f"dev-{i:03d}" for i in range(64))
            ),
            IntegerColumn("firmware", low=1, high=9, bits=8),
            *readings,
        ),
    )


@SCHEMAS.register("wide")
def wide() -> DatasetSpec:
    columns: list[ColumnSpec] = [SequentialColumn("row_id", start=0)]
    for i in range(199):
        if i % 4 == 0:
            columns.append(IntegerColumn(f"int_{i:03d}", low=-10_000, high=10_000, bits=32))
        elif i % 4 == 1:
            columns.append(FloatColumn(f"float_{i:03d}", distribution="normal", decimals=4))
        elif i % 4 == 2:
            columns.append(StringColumn(f"str_{i:03d}", mode="word"))
        else:
            columns.append(BooleanColumn(f"bool_{i:03d}", null_pct=0.05))
    return DatasetSpec(
        name="wide",
        description="200 columns of rotating type — per-column overhead fixture.",
        columns=tuple(columns),
    )


@SCHEMAS.register("text_edge")
def text_edge() -> DatasetSpec:
    tricky = (
        'comma, inside',
        'semicolon; inside',
        'pipe | inside',
        'tab\tinside',
        'quote " inside',
        "apostrophe ' inside",
        'newline\ninside',
        'crlf\r\ninside',
        'backslash \\ inside',
        'leading space',
        'trailing space ',
        '',
        '   ',
        'مرحبا بالعالم',
        '日本語のテキスト',
        '中文字符',
        'Ελληνικά',
        'emoji 🧪🚀',
        'zero-width​join',
        'combining é vs é',
        '=1+1',
        '+31 20 555 0100',
        '0001234',
        'NULL',
        'null',
        'NaN',
        'true',
        '1e309',
        '9223372036854775807',
        '-0',
    )
    return DatasetSpec(
        name="text_edge",
        description=(
            "Adversarial text. tricky_text draws from a 30-value pool of embedded "
            "delimiters, quotes and newlines, RTL and CJK scripts, emoji, and "
            "values that look like numbers, booleans or nulls to a type sniffer; "
            "a small row count (the 10-row sample) holds only a subset, so check "
            "the file before relying on a specific case. Sample and small profiles."
        ),
        columns=(
            SequentialColumn("case_id", start=1),
            CategoricalColumn("tricky_text", categories=tricky),
            StringColumn("padded_code", mode="pattern", pattern="{index:012d}"),
            StringColumn("mixed", mode="pattern", pattern="{word}\t{index}"),
            CategoricalColumn(
                "empty_or_null",
                categories=("", "value"),
                weights=(50, 50),
                null_pct=0.25,
                description="Empty string vs. null vs. text — three states, not two.",
            ),
            FloatColumn(
                "boundary_float",
                distribution="uniform",
                low=9.223372036854e18,
                high=9.223372036855e18,
                description=(
                    "Straddles 2^63 (9223372036854775808): some values fit an "
                    "i64, some do not, and all of them look integral to a type "
                    "sniffer."
                ),
            ),
        ),
    )


@SCHEMAS.register("nested")
def nested() -> DatasetSpec:
    return DatasetSpec(
        name="nested",
        description=(
            "Struct and list columns alongside scalars. Emitted only for JSON, "
            "JSONL and Parquet — the flat formats cannot represent it without "
            "changing its shape."
        ),
        formats=frozenset({"json", "jsonl", "parquet"}),
        columns=(
            SequentialColumn("order_id", start=1),
            UuidColumn("order_uuid"),
            StructColumn(
                "shipping",
                fields=(
                    StringColumn("city", mode="word"),
                    CategoricalColumn("country", categories=("NL", "DE", "FR", "US")),
                    IntegerColumn("postal", low=1000, high=9999, bits=32),
                ),
            ),
            ListColumn(
                "line_items",
                item=StringColumn("sku", mode="pattern", pattern="SKU-{index:06d}"),
                min_len=0,
                max_len=4,
            ),
            ListColumn(
                "quantities",
                item=IntegerColumn("qty", low=1, high=20, bits=32),
                min_len=0,
                max_len=4,
            ),
            FloatColumn("total", distribution="lognormal", dist_params={"mean": 4.0, "sigma": 0.8}, decimals=2),
        ),
    )
