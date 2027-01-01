# Typed output preservation decision

This record states why Parquet and Arrow IPC outputs do not carry decimal, time-of-day, duration or time-zone-aware source types, and what it would take to keep them.

- Status: Accepted
- Date: 2026-12-22, for the choice to keep decimals as text in v0.1.0

## Decision

Iqleb keeps the types of its intermediate representation (IR) and documents the projection onto them. Parquet and Arrow IPC outputs do not carry decimal, time-of-day, duration or time-zone-aware source types. The projection is listed in the [column type policy](../../reference/formats/tabular/parquet-arrow.md#column-type-policy).

Decimals stay text in v0.1.0: decimal columns are written as text in Parquet and Arrow IPC output. The mapping is provisional, so the column type mapping may change in a later 0.x release. Keeping decimals from Parquet to Parquet and from Arrow IPC to Arrow IPC is not built, and stays possible after v0.1.0. The choice for v0.1.0 covers decimals only, not time zones or `float32`.

## Which types are worth preserving

Only the destinations that Iqleb writes matter: Parquet, Arrow IPC, and the text, binary JSON and spreadsheet formats. There is no ORC or Avro writer, so those destinations are out of scope until one exists, and a note for them would be speculation.

| Source type | Value at stake | Parquet or Arrow IPC output | Verdict |
|---|---|---|---|
| decimal | Exact digits survive as text already; only the column type is lost | Would need a decimal logical type | Highest value, still not worth the cost below |
| time-of-day | Text such as `09:00:00` is lossless | Would need `Time32`/`Time64` | Low value |
| duration, interval | ISO 8601 text is lossless | Would need unit and interval variants | Low value |
| timestamp with a time zone | The zone is dropped and the UTC instant kept | Would need `Timestamp(_, Some(tz))` | Medium value, but conflicts with the naive-UTC policy |
| float32 | Widened to float64, exact in binary | Would need `Float32` | Low value |
| FixedSizeBinary or UUID in Parquet or Arrow IPC input | Bytes exact, width and logical type dropped | Would need `FixedSizeBinary` | Low value |

For most of these types, a consumer that reads the output with a typed engine loses the type, not the data: the text, `float64` or binary column holds the exact value. The exception is the time zone, which is dropped while the instant is kept. The column type policy lists the value change of every type, including the digits below a microsecond that a nanosecond timestamp loses.

## Alternative: preserve the source types

Preserving a source type is arguably fidelity, not a transformation, so the [product boundaries](../product-boundaries.md) do not exclude it. It was not chosen because of its cost:

- It multiplies the type matrix across every tabular writer and the Parquet, Arrow IPC, Avro and ORC readers.
- Every new type is a new place for lossy or ambiguous behavior, such as a decimal whose precision a destination cannot hold.

The current policy has one projection that is the same for every destination and is pinned by tests. That predictability is worth more than type round trips for a converter whose outputs are mostly consumed as text, CSV or spreadsheets.

### IR changes it would need

- New `DataType` arms in `plan_for` in `core/src/read/parquet/normalize.rs`, which the ORC reader also uses, and in its Arrow IPC counterpart in `core/src/read/arrow_ipc/normalize.rs`. They would replace the current casts to text, `Timestamp(Microsecond, None)`, `Float64` and `Binary`.
- Writer support in `core/src/write/parquet.rs` and `core/src/write/arrow_ipc.rs` for each new arm, including Parquet logical-type annotations and decimal precision and scale.
- Rendering of each preserved type in the writers that see only the narrow set of IR types, such as `core/src/write/csv.rs`, `core/src/write/json.rs`, `core/src/write/text.rs` and `core/src/write/xlsx.rs`. The `.xlsx` writer would drop its dependency on the `iqleb.decimal_scale` field metadata.
- A second path for typed leaves in nested fallback rendering, which turns decimal, time and duration leaves into JSON text.
- The extra types in every reader (Parquet, Arrow IPC, Avro, ORC), not only in the pair that could use them, because the mapping happens before the destination is known.

### Effect on existing policy and tests

- A timestamp with a time zone is written as its UTC instant without the zone in every output (the naive-UTC policy). Preserving a zone means output that is not naive UTC, which reverses that policy for Parquet and Arrow IPC and makes the same input convert differently by destination. A policy per destination also reopens the handling of `isAdjustedToUTC`, which the naive-UTC policy settles.
- `core/tests/generated_decimals.rs` pins exact decimal digits, trailing zeros included, in text outputs such as CSV and JSONL. A preserved decimal type would keep those pins valid only if text rendering is unchanged. The tests would also need a Parquet-to-Parquet case that shows that the type and the digits both survive.
- The fuzz targets and the Parquet corpus seeds would need new type coverage.

## What would change this decision

- A writer for ORC or Avro is added. Both have native decimal and time types, so the projection would then differ visibly between destinations.
- A user reports a concrete downstream failure caused by the lost type rather than the lost data.

The lowest-cost candidate is a decimal-only change limited to Parquet-to-Parquet and Arrow IPC-to-Arrow IPC. It is the first to implement if the answer changes.
