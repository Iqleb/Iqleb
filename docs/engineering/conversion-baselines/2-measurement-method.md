# Measurement method

This page explains what the `baselines` benchmark measures and how to read each figure. Each fixture in `baseline_fixtures` is measured once, outside Criterion's timed loop, before the Criterion `bench_function` of that fixture registers.

## Discovery time

`iqleb_core::inspect()` is timed separately, before `convert()` runs. The two discover the schema in independent passes.

The gap between the two times is printed as `decode_write_proxy_ms`. It assumes that `inspect` costs about what the discovery inside `convert` costs. It is not an instrumented phase split, because the `Progress` callback of `core` carries no phase tag (`core/src/progress.rs`).

In the current code, `inspect` reads a sample of some formats: the first 10,000 records of JSON and JSONL, and the first 8,192 rows of a SQLite table. `convert` examines every record or row. For a fixture longer than its sample, `discover_ms` therefore leaves out part of the discovery cost, and that part is counted in the proxy.

The build of the [validation record](4-validation-record.md) took the same sample of JSON and JSONL, but its `inspect` read every row of a SQLite table. Its `discover_ms` for `sqlite_narrow` therefore covers all 50,000 rows, and is not comparable with a run of the current code.

## First-progress latency

The progress closure records the elapsed time at its first invocation. Callbacks are throttled to one per 100 ms, but `DiscoveryProgress` back-dates its first report so that it fires immediately.

## Rust allocation counters

A `GlobalAlloc` wrapper (`bench/src/measured.rs`) tracks live bytes, peak bytes, allocation count and allocated bytes. The counters are reset before the measured section of each fixture, because an unreset peak only grows across the process.

Native allocations (zstd, the bundled SQLite, the XLSX zip reader) are not attributed. The [resource pool protocol](../resource-pools/2-reproduction-protocol.md) documents the same limitation.

## Bytes and passes

`input_bytes` is the size of the input file. `output_bytes` comes from `ConvertReport` (`core/src/convert/options.rs`).

JSON and JSONL inputs cost a second full pass before decoding, because `convert()` always discovers a complete schema first for them (`rescans_for_complete_schema`, `core/src/read/mod.rs`). MessagePack, BSON and CBOR inputs cost it too, but this corpus has none.

The XLSX and SQLite readers also go over the rows twice, once to find the column types and once to read the values. The CSV reader infers the types from the first 10,000 rows and then reads the file once. Only when a later value contradicts an inferred type does it read the file again; see [Passes over the input](../../reference/formats/tabular/delimited.md#passes-over-the-input). `long.csv` has no such value.

## Correctness checks

The `rows` of each `convert()` result is asserted against the row count that the corpus generator knows, before Criterion timing runs. The known counts are `pub const` values in `bench/src/lib.rs`.

## Wide-schema admission

`bench/examples/wide_admission.rs` reports the outcome per wide fixture. See [Wide Parquet admission](wide-parquet.md).

## Concurrent files

`baseline_concurrent_files` converts five files in four formats concurrently through `map_conversions`: CSV, sparse JSON, XLSX, narrow SQLite and skewed JSON. By contrast, `resource_pools.rs` repeats one file, to isolate batch concurrency from per-file variation.

Reservation peaks come from `iqleb_core::process_resources().usage()`. The row count of each output is checked again through a Parquet→CSV roundtrip, outside timing.
