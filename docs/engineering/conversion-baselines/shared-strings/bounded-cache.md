# Bounded shared-string caching

This record measures whether caching repeated `xl/sharedStrings.xml` lookups is worth its memory. It compares a build without a cache to the build with the 1 MiB cache that stops admitting entries when it is full. The design is in [`shared-string-caching.md`](../../shared-string-caching.md).

## Fixtures

`bench/src/xlsx.rs` writes three workbooks with the plain worksheet of `rust_xlsxwriter`, so every string cell refers into a real shared-string table. A fourth workbook, `inline_control`, has inline strings and no shared-string table, so any movement it shows is host drift.

All four hold 20,000 rows (`SHARED_STRING_ROWS`) and three string columns, which makes 60,000 string cells:

| Fixture | Label | Distinct strings | Distinct string bytes | Input bytes |
|---|---|---:|---:|---:|
| `shared-table-repetitive.xlsx` | table_repetitive | 20 | 112 | 392,400 |
| `shared-table-moderate.xlsx` | table_moderate | 1,500 | 15,900 | 491,636 |
| `shared-table-unique.xlsx` | table_unique | 56,942 | 628,875 | 602,356 |
| `shared-repetitive.xlsx` | inline_control | 20 | 112 | 414,578 |

```sh
cargo bench -p iqleb-bench --locked --bench shared_strings
```

Before any timing every fixture is decoded back to CSV and all 60,000 string cells are compared with the text of the generator.

## Results

The host is the one in the [validation record](../4-validation-record.md#validation-record), with two runs per build. Each cell with an arrow goes from the uncached build to the cached build. Times are averages in ms:

| Fixture | Discovery | Speedup | Convert | Speedup | Convert allocated bytes |
|---|---:|---:|---:|---:|---:|
| table_repetitive | 314.96 → 94.21 | 3.34x | 354.89 → 106.69 | 3.33x | 1,050,125,110 → 61,171,420 |
| table_moderate | 330.54 → 98.63 | 3.35x | 375.79 → 113.14 | 3.32x | 1,054,827,047 → 76,609,257 |
| table_unique | 340.41 → 316.96 | 1.07x | 393.70 → 356.07 | 1.11x | 1,065,674,615 → 977,198,172 |
| inline_control | 96.04 → 94.92 | control | 115.45 → 109.32 | control | 61,189,859 → 61,189,931 |

What the columns measure:

- Discovery is one call of `inspect`, and Convert is one call of `convert` to Parquet, which includes its own schema discovery.
- Allocation counts, allocated bytes and peak Rust bytes come from a counting Rust allocator. The peak is the most bytes alive at once during the call, including those alive before it. Native allocations are not counted.

[Measurement method](../2-measurement-method.md) describes the counters.

The convert control moved 5.3% between the builds and once 12% within one build, so read the 1.11x of `table_unique` as "no worse". Its 1.07x in discovery, against a control that moved 1.2%, is the trustworthy figure.

The bytes that the cache removes are one 8 KiB `BufReader` per lookup it serves. [Reusing the read buffer](read-buffer-reuse.md#reusing-the-shared-string-read-buffer) removes the rest.

### Memory cost

`MAX_SHARED_STRING_CACHE_BYTES` allows 1,048,576 accounted bytes per conversion. The real discovery peak is higher with the cache by:

- 1,268 B on `table_repetitive`;
- 83,591 B on `table_moderate`;
- 642,018 B on `table_unique`, which fills the cache by construction.

`CACHE_ENTRY_OVERHEAD_BYTES` (96) therefore over-charges, as a budget must. With a value of 48, `table_unique` grew 1.35x past the budget. Conversion peaks did not move at all.

### The rejected design

Evicting the oldest entry (FIFO) to stay inside the budget was measured and rejected. It made `table_unique` slower than no cache at all: discovery +7.2%, convert +4.5%. Each miss still paid for a hash, an insert, a `String` clone, a queue push and an eviction.

Freezing the cache when it fills reduces a miss to one failed hash lookup ([reasoning](../../shared-string-caching.md#freeze-on-full-rather-than-evict)).

### Scope of the claim

These are warm-filesystem-cache measurements of four synthetic workbooks on one host:

- A workbook whose vocabulary fits in 1 MiB converts roughly 3.3x faster.
- A workbook whose vocabulary does not fit gets a few percent.
- A workbook with no shared-string table is unaffected.

No aggregate or product-level speedup figure is claimed.
