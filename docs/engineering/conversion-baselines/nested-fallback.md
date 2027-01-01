# Nested fallback path baselines

This page records what it costs to render nested columns as JSON text, with and without an intermediate JSON tree. It is part of [Conversion performance and resource baselines](../conversion-baselines.md), which links the method, the hardware and the corpus baselines.

## Nested fallback paths

A flat destination renders a struct, list or map as JSON text. One of two paths does that:

- The writer-side flatten (`flatten_batch` in `core/src/nested/flatten.rs`) renders a column that stays nested, because `nested_leaf_target` can normalize all its leaves.
- The compatibility fallback of the reader (`Normalize::NestedToJson`) renders the whole column when any leaf is of another type, in practice a decimal, time, duration or interval. [Which path a column takes](../nested-fallback-rendering.md#which-path-a-column-takes) lists the other cases.

The measurement compares two builds:

| Build | Fallback | Flatten |
|---|---|---|
| Tree | Renders the column with arrow-json, parses every line into a `Map<String, Value>` and serializes it again | Builds a `serde_json::Value` tree per cell |
| Direct | Renders each row once with arrow-json, 64 rows per call, and takes byte slices of the output | Writes bytes |

In the current product the fallback also uses the byte renderer of the flatten, not arrow-json. The fallback figures here therefore describe the arrow-json path. The current design is in [`nested-fallback-rendering.md`](../nested-fallback-rendering.md).

### Fixtures

`bench/src/columnar.rs` writes five files with the schema `id: Int64, note: Utf8, line_items: List<Struct<sku: Utf8, qty: Int64, unit_price: Decimal128(18,4) | Float64>>`:

| Fixture | Label | Path taken | Rows | What it exercises |
|---|---|---|---:|---|
| `nested-decimal.parquet` | skewed_decimal | reader fallback | 20,000 | the ordinary case: ~8% of rows carry 50–299 items, ~4.6% are null, the rest 0–3 |
| `nested-float.parquet` | skewed_float | writer flatten | 20,000 | the same rows with a leaf the reader can normalize |
| `nested-decimal.arrow` | arrow_decimal | reader fallback | 20,000 | the same fallback in the Arrow IPC reader, whose whole-file read makes discovery cost visible |
| `nested-wide-cell.parquet` | wide_cell_decimal | reader fallback | 64 | 4,000 items in every cell: intermediate material grows, not per-row overhead |
| `nested-wide-cell-float.parquet` | wide_cell_float | writer flatten | 64 | the same cells through the flatten |

```sh
cargo bench -p iqleb-bench --locked --bench nested_fallback
```

The bench checks each fixture before it is timed:

- `inspect` must report the column as `string` (fallback) or `nested` (flatten), so a fixture that changes path fails.
- Each converted CSV is read back to check that every rendered cell still carries its three members and fractional digits.

### Results

The host is the one in the [validation record](4-validation-record.md#validation-record), with two runs per build. Each cell with an arrow goes from the tree build to the direct build. Times are averages in ms, and allocator peaks are in bytes:

| Fixture | Discovery | Speedup | Convert | Speedup | Convert allocations | Convert peak Rust bytes |
|---|---:|---:|---:|---:|---:|---:|
| skewed_decimal | 139.55 → 77.91 | 1.79x | 366.38 → 197.63 | 1.85x | 4,912,935 → 2,890,501 | 30,204,396 → 23,163,229 |
| skewed_float | 12.98 → 13.27 | control | 293.16 → 86.41 | 3.39x | 4,236,076 → 96,508 | 22,346,896 → 29,161,464 |
| arrow_decimal | 316.45 → 158.43 | 2.00x | 361.61 → 196.89 | 1.84x | 4,912,011 → 2,889,611 | 52,073,766 → 33,698,096 |
| wide_cell_decimal | 283.16 → 144.89 | 1.95x | 295.79 → 175.22 | 1.69x | 3,843,011 → 2,305,100 | 52,444,618 → 50,324,159 |
| wide_cell_float | 45.71 → 46.36 | control | 248.56 → 84.86 | 2.93x | 3,330,754 → 1,042 | 50,862,762 → 49,001,664 |

- Two builds doing identical work differed by 16% on this suite, so read every figure against that noise floor. The two controls moved 1–2%, and their discovery counters were byte-identical.
- The conversion peak of `skewed_float` is 30.5% higher in the direct build, and its process working set 25.1% higher. The cause is one rendered batch waiting in the pipeline queue. The increase disappears when the pipeline is serialized.
- The peak working set of the command-line process is 16.0% and 24.3% lower on the 20,000-row fallback fixtures and 3.9% lower on the wide-cell one.
- Temporary disk is the same and equal to the output. Neither renderer spools to disk.

#### Semantic parity and the one intended difference

The writer-side flatten is byte-identical in both builds. `direct_rendering_matches_the_json_value_renderer_arm_for_arm` compares it with the `serde_json::Value` renderer.

The fallback of the direct build keeps decimal digits, on purpose. The reparse of the tree build pushes every number through an `f64`:

- `844.0090` comes back as `844.009`.
- Past 2^53 the digits change.
- A `Decimal128` and a `Float64` column of the same numbers are indistinguishable.

`the_compatibility_fallback_keeps_decimal_digits_a_float_round_trip_would_lose` pins that the digits are kept.

Diagnostics and limits are the same in both builds but for `Ours::NestedCellTooLarge` (`nested-cell-too-large`), the refusal of a cell over `MAX_NESTED_CELL_BYTES` (16 MiB). The tree build has no cap on the rendered column.

#### Rejected alternatives

- A per-row arrow-json fallback with no chunking. The JSON writer of Arrow allocates a working buffer per `write` call, so it added 16.0% and 21.6% to allocated bytes on the 20,000-row fixtures. The direct build renders chunks of 64 rows per call, which removes that. The current renderer needs no chunks.
- `array_value_to_json` in the fallback. It has no arm for a decimal, time, duration or interval, so it would write `null` for exactly the leaves that select this path.
- Removing the `serde_json::Value` renderer. The JSON writer and the column statistics (`core/src/stats/cell.rs`) still call it.
- A smaller cell budget, or one derived from the memory budget of the process. 16 MiB matches `MAX_JSON_RECORD_BYTES`, and nothing measured argued for another number.

#### Scope of the claim

These are warm-filesystem-cache measurements of five synthetic fixtures on one host, each with one nested column of one shape. Nothing here predicts a figure for a real file, and no aggregate or product-level speedup figure is claimed.
