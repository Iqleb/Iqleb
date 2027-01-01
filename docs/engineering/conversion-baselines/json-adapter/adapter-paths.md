# JSON adapter paths

This record compares two builds of the `.json` reader. It measures what a bulk scan of array elements and a per-batcher column index save over a byte-at-a-time scan and a name lookup per column per row. The design is in [`json-adapter-paths.md`](../../json-adapter-paths.md).

| Build | Element scan | Column lookup | Nested columns |
|---|---|---|---|
| Byte scan | One byte at a time | A name lookup per column per row | A deep clone per record |
| Bulk scan | Whole buffered slices | A `HashMap` built once per batcher | A borrowed single-member view of the record |

Both builds parse each record into a `serde_json::Map`. The [direct array decode](direct-array-decode.md) removes that step, except for tables with a column that writes nested values as JSON text.

## Fixtures

`bench/src/jsonl.rs` writes every fixture twice: the `.json` array, and a `.jsonl` twin whose record bytes are identical. In the measured builds the twin decodes through `arrow::json::Decoder` and runs none of the code that differs between them. It is therefore both the control and the measure of what direct Arrow builders cost.

| Fixture | Label | Rows | Columns | Array bytes | What it exercises |
|---|---|---:|---:|---:|---|
| `records.json` | narrow | 30,000 | 6 | 3,184,214 | the ordinary case: few columns, every row complete |
| `flat-wide.json` | wide | 4,000 | 129 | 6,748,232 | per-column name lookup |
| `sparse.json` | sparse | 40,000 | 13 | 6,647,451 | rows that mention a minority of columns |
| `long-strings.json` | long_strings | 20,000 | 2 | 5,646,116 | nearly every byte is inside a string |
| `nested.json` | nested | 5,000 | 2 | 3,384,123 | the nested column path |
| `skewed.json` | skewed | 20,000 | 3 | 3,420,363 | a right-skewed array column |

```sh
cargo bench -p iqleb-bench --locked --bench json_adapters
```

Before any timing the bench asserts that:

- every fixture is smaller than the 8 MiB split threshold of `text_parallel`, so in the measured builds neither framing runs in parallel;
- both framings convert to the same row count, schema and values. The four flat fixtures are also compared as CSV, byte for byte.

## Results

The host is the one in the [validation record](../4-validation-record.md#validation-record), with two runs per build. Each cell with an arrow goes from the byte-scan build to the bulk-scan build. Times are averages in ms, for the array framing only:

| Fixture | Discovery | Speedup | Convert | Speedup | Convert allocations | Convert peak Rust bytes |
|---|---:|---:|---:|---:|---:|---:|
| narrow | 23.68 → 15.34 | 1.54x | 100.85 → 64.24 | 1.57x | −0.03% | +0.2% |
| wide | 237.68 → 142.84 | 1.66x | 350.62 → 221.32 | 1.58x | −0.01% | +0.8% |
| sparse | 44.47 → 27.97 | 1.59x | 238.70 → 149.43 | 1.60x | −0.06% | +22.3% |
| long_strings | 26.41 → 8.39 | 3.15x | 101.53 → 34.38 | 2.95x | −0.02% | +3.7% |
| nested | 191.92 → 114.24 | 1.68x | 231.98 → 137.44 | 1.69x | −29.7% | −41.7% |
| skewed | 51.37 → 29.54 | 1.74x | 139.37 → 81.59 | 1.71x | −42.1% | −30.9% |

What the columns measure:

- Discovery is one call of `inspect`, and Convert is one call of `convert` to Parquet, which includes its own schema discovery.
- Allocation counts, allocated bytes and peak Rust bytes come from a counting Rust allocator. The peak is the most bytes alive at once during the call, including those alive before it. Native allocations are not counted.

[Measurement method](../2-measurement-method.md) describes the counters.

The twelve `.jsonl` controls moved by 1.00x–1.03x and their counters by at most 12 bytes.

- On flat shapes the gain is CPU per byte in the scan, not allocation. Both builds make one `serde_json::Map` per record, so the allocation count does not move.
- On nested shapes the allocation count falls because a borrowed single-member view takes the place of a deep clone per record.
- `sparse` and `long_strings` allocate more bytes in the bulk-scan build (+3.1% and +1.9%), because its builders are sized for a full batch up front.
- The peak working set of the whole benchmark process is 21.1% lower in the bulk-scan build.
- Temporary disk is zero beyond the output file.

In the bulk-scan build, conversion still costs 1.67x to 3.00x the time of the newline reader on the same records.

### Rejected alternatives

- A perfect hash for column names. Replacing the lookup did not move the allocation count of the flat shapes, which bounds what a cheaper lookup is worth. The reader uses an ordinary `HashMap` built once per batcher.
- A different JSON parser. The output depends on the `preserve_order` and `float_roundtrip` features of `serde_json`, and the scan, not the parse, was the cost.
- Routing the array path through `arrow::json::Decoder`. The decoder reports a malformed record differently, so record positions and error text would move.

### Scope of the claim

These are warm-filesystem-cache measurements of six synthetic corpora on one host, all read single-threaded by construction. A real file may cross the 8 MiB threshold into the parallel reader, which this benchmark stays below.

The figures are for the measured builds. The current reader decodes [flat tables](../../json-adapter-paths.md#flat-tables) on another path, which neither build has. No aggregate or product-level speedup figure is claimed.
