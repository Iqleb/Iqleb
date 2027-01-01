# What each fixture adds and why

This page lists the fixtures of the `baselines` benchmark and the reader behavior each one exercises. A boundary-shaped fixture is sized against a specific constant in the reader, so it stands in for a real shape at that boundary rather than an arbitrary size.

## CSV

`long.csv` has 100,000 rows and six columns: an integer, a text, a float, a boolean, a date and a second text column. It measures row throughput and is not sized against a limit.

## JSON

| Fixture | Shape | What it is sized against |
|---|---|---|
| `records.json` | 30,000 flat records with the same six fields as `long.csv`; `note` is null in every seventh record | Nothing. It is the plain JSON case. |
| `sparse.json` | 12 optional fields, ~85% null | Nothing. The shape is a choice, not a limit straddle. |
| `wide.json` | 2,048 top-level fields per record, plus `id` | Under `MAX_JSON_SCHEMA_FIELDS` and `MAX_JSON_SCHEMA_BYTES` (`core/src/read/json.rs`) |
| `nested.json` | A 24-level nested-object chain per record | Under `MAX_INFERENCE_DEPTH` (32, `core/src/read/json.rs`) |
| `skewed.json` | A right-skewed array length per record: ~92% of records draw 0–2 tags, ~8% draw 50–299 | Nothing. The skew is the point. |
| `records.json.gz`, `records.jsonl.zst` | `records.json` re-encoded through the compressed-output path of `convert()` (`core/src/write/text.rs`) | Nothing. They add decompression. |

`wide.json` converts because Parquet encoder admission takes the width of the schema into account. See [Wide Parquet admission](wide-parquet.md).

## XLSX

`sheet.xlsx` has 20,000 rows and the same six columns as `long.csv`. It is the plain workbook case.

`shared-repetitive.xlsx` and `shared-unique.xlsx` have the same row count and column shape. The first draws its strings from a 20-word vocabulary. In the second, every string is suffixed by its row index.

Despite their names, both shared-string fixtures hold inline strings. The constant-memory XLSX writer behind `convert()` emits no `xl/sharedStrings.xml`, so neither of them calls `core/src/read/excel/shared_strings.rs`.

The real shared-string workloads are the `shared-table-*.xlsx` fixtures of [Bounded shared-string caching](shared-strings/bounded-cache.md#bounded-shared-string-caching), which keeps `shared-repetitive.xlsx` as its control.

## SQLite

`narrow.sqlite` has 20 `INTEGER` columns and `wide.sqlite` has 1,999. They lie on either side of `PROBE_CHUNK` (400, `core/src/read/sqlite/probe.rs`), so the wide one is read by the single-pass scan.

1,999 columns stay under SQLite's own compiled `SQLITE_MAX_COLUMN` default of 2,000.
