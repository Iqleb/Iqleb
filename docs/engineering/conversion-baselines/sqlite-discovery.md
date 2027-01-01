# SQLite type discovery baselines

This page records what SQLite type discovery costs on tables of 32 to 2,000 columns, for the two ways of reading a wide table. It is part of [Conversion performance and resource baselines](../conversion-baselines.md), which holds the method, the hardware and the general baselines.

## SQLite type discovery redesign

The record compares two builds:

- The chunked build always uses `column_masks`, one SQL aggregate query per `PROBE_CHUNK` columns.
- The single-pass build uses `column_masks` up to `PROBE_CHUNK` columns and the single-pass `stream_masks` above that threshold. It also holds one `BEGIN DEFERRED` read transaction across discovery and row pumping.

Iqleb uses the single-pass design, described in [SQLite type discovery and snapshot consistency](../sqlite-type-discovery.md). `PROBE_CHUNK` was 500 in both measured builds and is 400 in the current code. Each probe in both builds held four `max()` aggregates, so a query over 500 columns stayed within SQLite's [limit on aggregate terms](../sqlite-type-discovery.md#why-the-threshold-is-400-columns).

### Fixtures and command

`sqlite_sweep(cols)` in `bench/src/sqlite.rs` generates `sweep-0032.sqlite` through `sweep-2000.sqlite` (`SQLITE_SWEEP_COLUMN_COUNTS`). Every column is `INTEGER`, and each table has 2,000 rows (`SQLITE_WIDE_ROWS`). The widths 500 and 501 straddle the threshold of the measured builds.

To reproduce the sweep, run:

```sh
cargo bench -p iqleb-bench --locked --bench sqlite_discovery
```

### Discovery time

Host, toolchain and Criterion configuration are those of the [validation record](4-validation-record.md#validation-record). Each build ran twice, and an arrow separates run 1 from run 2. The figures are `discover_ms`, which times `inspect()` alone and never reaches the Parquet writer.

| Fixture | Chunked build (ms) | Single-pass build (ms) | Speedup |
|---|---:|---:|---:|
| cols_0032 | 12.980 → 13.251 | 13.404 → 13.281 | both use `column_masks` |
| cols_0320 | 141.560 → 142.092 | 148.922 → 146.904 | both use `column_masks` |
| cols_0500 | 259.730 → 257.717 | 267.350 → 268.964 | both use `column_masks` |
| cols_0501 | 268.197 → 259.228 | 62.847 → 63.742 | 4.17x |
| cols_1000 | 533.672 → 534.438 | 119.567 → 124.353 | 4.38x |
| cols_2000 | 1169.795 → 1163.916 | 527.052 → 414.118 | 2.48x |

At and below the threshold both builds run the same code, so the 2–4% difference there is noise.

The smaller gain at 2,000 columns is consistent with the per-value `ValueRef` match becoming the cost once round trips stop dominating.

### Full conversion

Only `cols_0032` could be timed through a full conversion in the measured builds. Every wider fixture met an admission ceiling unrelated to discovery. The current code has no such ceiling for these widths; see [Wide Parquet admission](wide-parquet.md).

`cols_0032` took 14.885 and 15.024 ms in the chunked build, and 15.425 and 15.500 ms in the single-pass build. Both builds run the same path at that width, and their allocation counters are equal.
