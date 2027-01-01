# iqleb-bench

This page describes the benchmarks of Iqleb: the Criterion suite for
`iqleb-core`, the corpus it reads, and the `cargo xtask bench` commands that time
the whole program. The Criterion suite measures the conversion pipeline end to
end (reader, type inference and writer) over a small generated corpus.

## Running

```sh
cargo bench -p iqleb-bench            # full suite (a few minutes; includes the zstd_default check, see "Bare zstd against the default codec")
cargo bench -p iqleb-bench -- inspect # one group
cargo bench -p iqleb-bench -- to_parquet/long_csv   # one benchmark
cargo bench -p iqleb-bench -- --test  # sanity-run everything once, no timing
```

Criterion keeps the previous run under `target/criterion/` and prints the
delta against it, so run once before a change and once after to see the
effect. HTML reports land in `target/criterion/report/index.html`.

## The corpus

The corpus is generated deterministically (fixed-seed PRNG, no `rand` dependency)
into `target/bench-corpus/<version>/` on first use and reused afterward. Delete
that directory to regenerate it. Bump `CORPUS_VERSION` in `src/lib.rs` when
changing a generator so stale files are never reused.

| File | Shape | Exercises |
| --- | --- | --- |
| `long.csv` | 100k rows × 6 mixed columns | baseline row throughput |
| `huge.csv` | 1M rows × the same 6 mixed columns as `long.csv` | parallel text reading, over the 8 MiB `text_parallel` split threshold |
| `wide.csv` | 2k rows × 200 columns | per-column overhead |
| `numeric.csv` | 150k rows × 8 numeric columns | numeric parsing, codec behavior |
| `string.csv` | 60k rows × 8 string columns | string handling, dictionary encoding |
| `records.json` | 30k-record array, nulls mixed in | streaming JSON reader |
| `sheet.xlsx` | 20k rows × 6 mixed columns | Excel reader |
| `long.parquet` | `long.csv` converted once | Parquet reader for write-path benches |
| `sparse.json` | 40k records, 12 optional fields ~85% null | sparse/nullable column handling |
| `wide.json` | 500 records × 2,048 top-level fields | schema-field-count overhead, under `MAX_JSON_SCHEMA_FIELDS`; width-aware Parquet encoder admission (see the [wide Parquet measurements](../docs/engineering/conversion-baselines/wide-parquet.md#wide-parquet-admission)) |
| `nested.json` | 5k records, 24-level nested object chain | recursive type inference, under `MAX_INFERENCE_DEPTH` |
| `skewed.json` | 20k records, right-skewed array length (~92% tiny, ~8% 50–299 tags) | uneven per-record allocation |
| `records.json.gz` / `records.jsonl.zst` | `records.json` re-written compressed | decompression overhead in the read path |
| `shared-repetitive.xlsx` / `shared-unique.xlsx` | 20k rows, small vs. near-unique string vocabulary, written by `convert()` | XLSX inline-string cells; `convert()`'s constant-memory writer emits no `xl/sharedStrings.xml` part, so these never reach the shared-string path |
| `shared-table-repetitive.xlsx` / `shared-table-moderate.xlsx` / `shared-table-unique.xlsx` | the same 20k rows, 20 vs. 1,500 vs. near-unique distinct strings behind 60k references, written with a real shared-string table | XLSX shared-string resolution across the reuse spectrum |
| `narrow.sqlite` / `wide.sqlite` | 20 vs. 1,999 `INTEGER` columns | SQLite discovery and width-aware reader batching, under SQLite's compiled `SQLITE_MAX_COLUMN` |
| `sweep-0032.sqlite` … `sweep-2000.sqlite` | 32/320/500/501/1,000/2,000 `INTEGER` columns, 2,000 rows each | SQLite discovery cost across the `PROBE_CHUNK` (400) boundary in both directions (see the [SQLite discovery measurements](../docs/engineering/conversion-baselines/sqlite-discovery.md#sqlite-type-discovery-redesign)) |
| `nested-decimal.parquet` / `nested-float.parquet` | 20k rows, `line_items: List<Struct<sku, qty, unit_price>>`, right-skewed item count (~8% carry 50-299 items, ~5% null, the rest 0-3), `unit_price` as `Decimal128(18,4)` vs. `Float64` | the two nested-to-flat paths on identical data: the decimal leaf has no reader normalization, so that file takes the reader's compatibility fallback, while the float leaf stays nested to the writer-side flatten |
| `nested-decimal.arrow` | the decimal fixture re-written as Arrow IPC | the same fallback in the Arrow reader, whose whole-file read makes discovery cost visible |
| `nested-wide-cell.parquet` / `nested-wide-cell-float.parquet` | 64 rows, 4,000 line items in every cell (~242 KB of rendered JSON per cell) | few rows, very large cells: the shape where intermediate rendering material, not per-row overhead, is what grows |
| `flat-wide.json` | 4k records × 129 flat columns | per-column name lookup while the array reader decodes records |
| `long-strings.json` | 20k records × one ~256-byte string | element scanning where nearly every byte is inside a string |
| `records.jsonl`, `sparse.jsonl`, `nested.jsonl`, `skewed.jsonl`, `flat-wide.jsonl`, `long-strings.jsonl` | the array fixtures `records.json`, `sparse.json`, `nested.json`, `skewed.json`, `flat-wide.json` and `long-strings.json` re-framed one record per line, record text byte-identical | the same records through the JSONL reader, as the control for the array reader |

## The groups

- `to_parquet` — `long.csv`, `wide.csv`, `numeric.csv`, `string.csv`,
  `records.json` and `sheet.xlsx` through the default pipeline (Parquet,
  snappy): the CSV, JSON array and XLSX readers plus the Parquet writer.
- `parquet_codec` — numeric- and string-heavy CSV against every codec
  (snappy, zstd, gzip, lz4, none).
- `to_parquet_row_groups` — `numeric.csv` and `string.csv` to Parquet in
  8,192-row row groups, zstd and gzip each at 1 and 4 Parquet jobs: parallel
  row-group encoding.
- `text_parallel_jobs` — `huge.csv` to Arrow and to Parquet. Each is first read
  sequentially and then with `IQLEB_TEXT_PARALLEL_JOBS` set to 1, to each of
  2, 4 and 8 below the host's available parallelism, and to that parallelism.
  The group converts through its own resource arbiter with every logical CPU
  and 2048 MiB, so admission does not depend on the host's free memory or on
  `IQLEB_CPU_BUDGET` and `IQLEB_MEMORY_BUDGET_MB`.
  Only the Arrow cases exercise the parallel text reader. Delimited text
  converted to Parquet is never split: the file is read once and in order, and
  its batches are
  [decoded on other threads](../docs/engineering/large-files/1-streaming-and-parallel-reading.md#delimited-text-to-parquet),
  whose number `IQLEB_TEXT_PARALLEL_JOBS` does not set.
- `from_parquet` — the long corpus from Parquet out to the CSV, JSON,
  JSONL and XLSX writers: the Parquet reader against each of the four.
- `inspect` — schema detection and row counting, which the desktop app runs
  before any conversion.

The job counts in `to_parquet_row_groups` and `text_parallel_jobs` are
requests: the
[allocation policy](../docs/engineering/resource-pools/1-allocation-policy.md#allocation-policy)
can grant a conversion fewer jobs, or none.

Throughput is reported against input bytes: "MiB/s" is the rate at which
the pipeline reads the source file.

## Real-scale corpus

`cargo xtask bench generate` writes the end-to-end command-line benchmark corpus
of [benchmark-methodology.md](../docs/engineering/benchmark-methodology/corpus-and-workloads.md#deterministic-offline-corpus-architecture)
into `target/bench-corpus/real-scale-v1/<tier>/`. That directory is gitignored,
never committed, and separate from the Criterion corpus above.

```sh
cargo xtask bench generate [--tier smoke|standard|large] [--corpus-dir <path>] [--force]
```

| Option | Effect |
| --- | --- |
| `--tier` | the corpus size; the default is `smoke` |
| `--corpus-dir` | replaces the `real-scale-v1` root |
| `--force` | regenerates a corpus that is already complete |

The command builds the `iqleb_bench_corpus` helper (`bench/src/bin/`,
`bench/src/real_scale/`) in release. The helper writes the tabular, columnar,
spreadsheet, SQLite, compressed and cold-start fixtures from fixed seeds, without
the network and without `iqleb convert`. The command then records each fixture's
byte size, SHA-256 and ground truth (rows, columns, schema, tables) in
`manifest.json`.

A later run whose manifest still matches every fixture on disk reuses the corpus.
Every fixture and the manifest are written to a `.staging-*` sibling and renamed
into place.

`mixed.csv.gz` and `mixed.jsonl.zst` come from host `gzip -n -6` and
`zstd -3 -T1` when those are on `PATH`, and from the gzip and zstd encoders in
`iqleb-core` otherwise. The helper names the producer on standard error. The bytes
are therefore identical across runs on one host, not across hosts with different
compressors.

The corpus has no Avro or ORC fixtures, because no offline writer is available
without a new crate. It has no image, document or archive fixtures either.

Two tests cover the corpus:

- `cargo test -p iqleb-bench --test real_scale_corpus` generates the smoke tier
  twice and compares every fixture byte for byte. It opens every smoke fixture and
  compares its row and column counts, and the SQLite database's table count, with
  the metadata the helper prints. It reads Parquet, Arrow and SQLite with their own
  libraries, and JSON, JSONL and both workbooks through `convert()` to CSV. It
  decodes the gzip and zstd files to the plain files, also with the host `PATH`
  emptied so that the in-process codecs write them.
- `cargo test -p xtask --test integration -- bench_corpus::` runs `bench generate`
  twice and compares the two `manifest.json` files, SHA-256 digests included.

## Cross-tool runner

`cargo xtask bench run` times the release `iqleb` program and every installed
baseline tool on the real-scale corpus, as child processes. It writes
`target/bench-results/run-<tier>.v1.json` (`--output`) and, with `--markdown`,
the rendered tables. `cargo xtask bench render --input <json>` renders a result
file again. The workloads, tools, fairness rules and result format are those of
[benchmark-methodology.md](../docs/engineering/benchmark-methodology/corpus-and-workloads.md#group-1-tabular-columnar-and-compressed-workloads).

- It runs the 17 tabular workloads (Group 1) with one thread and with each
  tool's defaults (`--threads single|default|both`). Avro and ORC are recorded
  as `skip`, because the corpus has no such fixture.
- `--group cold-start`, `footprint` and `secondary` are refused, because those
  groups are not built.
- A tool that is not installed is recorded as `skip` with the reason. DuckDB may
  not download extensions, so its SQLite workload is skipped when the `sqlite`
  extension is not installed.
- Peak memory is `wait4` `ru_maxrss` on Linux and macOS and the peak working set
  on Windows. When a Windows tool does its work in a child process, the note of
  the entry says that the peak commit of the largest process was recorded
  instead, and that figure is left out of the memory comparison.
- `--cold-cache` works on Linux only.

After each run, outside the timing, `iqleb_bench_corpus validate` reads the
output without `iqleb` and checks it:

- Rows and columns are compared with `manifest.json`.
- The column names, the columns that may not hold an empty value and, except in
  CSV and TSV, the kind of each column are compared with the generator's own
  schema. Integer and decimal numbers count as one kind, and a date or time may be
  text, because the tools infer types by different rules.
- A tool that fails, or an output that is cut short, corrupt or in another codec,
  is recorded as `failed` or `validation_failed`, and the command exits 1.

## Bounded-memory stress runs

`cargo xtask bench stress` runs the scenarios of
[Group 4](../docs/engineering/benchmark-methodology/corpus-and-workloads.md#group-4-bounded-memory-multi-gb-streaming-stress-and-cancellation)
once each and writes `target/bench-results/stress-<tier>.v1.json`. Use
`--tier large` for a real measurement; the smaller tiers only show that the
command works.

- Seven conversions run with each memory budget (`--budgets`, default
  `256,512`). A peak above the budget, a wrong output or a temporary file left
  behind fails the run.
- A budget 1 MiB below the floor (256 MiB for Parquet output, 128 MiB for JSONL)
  must be refused with `needs-memory` and write nothing.
- One conversion is interrupted as soon as a temporary file holds data: with
  `SIGINT`, or `Ctrl+Break` on Windows. It must exit with 130 and leave no file.
  On a small tier the conversion can succeed first; that is recorded as `skip`,
  and any other end fails the run.
- On Linux with a systemd user session that enforces the limit, `iqleb` and
  pandas also convert under a 512 MiB memory cap without swap. A pandas run that
  the cap ends is recorded as `oom` and does not fail the run.
- `--docker` (Linux) repeats the conversion in a container without a network. It
  needs a local `debian:stable-slim` image and never downloads one. The image's
  C library must be at least as new as the one `iqleb` was built with.
- `--ulimit-probe` (Linux) looks for the smallest address space that converts
  with a budget of 256 MiB, in steps of 128 MiB from 256 to 8192. It sets the
  limit that `prlimit --as` sets, `RLIMIT_AS`, and records the difference to the
  peak resident memory. Its result never fails the run.

The `xtask` tests that build the helper (`bench_corpus`, `bench_runner`) set
`IQLEB_BENCH_SHARED_BUILD`, so that `cargo xtask bench` takes the helper from the
build of `cargo test --workspace` instead of making a release build of the whole
engine for it. Without the variable `cargo xtask bench` keeps the release
profile. The tests that need the `iqleb` program take it from the same build:
`cli/tests/program_starts.rs` is the small test target that makes Cargo build it.

## CI

Run the suite locally. For the current state of GitHub Actions, see
[docs/ci.md](../docs/ci.md#current-actions-status).

## Aggregate batch resources

`cargo bench -p iqleb-bench --locked --bench resource_pools` runs Criterion
over one-large, many-small and multi-large batches. The benchmark checks
aggregate admitted CPU/memory peaks and measured live Rust allocations against
the configured process budget, and verifies complete output roundtrips outside
timing. Set `IQLEB_CPU_BUDGET` and `IQLEB_MEMORY_BUDGET_MB` before launch to
compare the same budget across runs. `IQLEB_BENCH_SCENARIO` selects one shape.

On Windows, build with `cargo bench -p iqleb-bench --locked --bench
resource_pools --no-run`, then pass its reported executable to
`bench/measure-resource-pools.ps1 -Executable <path> -OutputDirectory <logs>
-ScratchDirectory target/bench-corpus/scratch/resource-pools-v1`. It records
OS working-set/thread peaks and sampled output staging alongside Criterion
logs.

See the [batch resource measurements](../docs/engineering/resource-pools.md)
for the results, and the
[reproduction protocol](../docs/engineering/resource-pools/2-reproduction-protocol.md)
for fixtures, allocation-tracking limits and cache conditions.

## Shared-string resolution

`cargo bench -p iqleb-bench --locked --bench shared_strings` runs two groups:

- `shared_string_discovery`: `inspect`, the read-only path
- `shared_string_convert`: the full default Parquet pipeline

Both run over the three `shared-table-*.xlsx` fixtures and over
`shared-repetitive.xlsx` as an `inline_control`. That workbook has no
shared-string table at all, so it shows the cost of the caching machinery on a
workload that cannot benefit from it.

Each fixture is decoded back to CSV outside Criterion's timed loop, and every one
of its 60,000 string cells is compared against the corpus generator's own expected
text. A resolution change that alters output therefore fails before any timing is
reported. Allocation counters, phase times and the fixture's distinct-string count
and bytes are printed to standard error first.

[`shared-string-caching.md`](../docs/engineering/shared-string-caching.md)
describes the cache design that these fixtures justify and the read buffer reused
behind it. Two records hold the host, cache budget and compared results:

- [bounded shared-string caching](../docs/engineering/conversion-baselines/shared-strings/bounded-cache.md#bounded-shared-string-caching)
- [the reused read buffer](../docs/engineering/conversion-baselines/shared-strings/read-buffer-reuse.md#reusing-the-shared-string-read-buffer)

## JSON adapter paths

`cargo bench -p iqleb-bench --locked --bench json_adapters` runs
`json_adapter_discovery` (`inspect`) and `json_adapter_convert` (the default
Parquet pipeline) over six record shapes. Each shape is measured in two framings:

- a JSON array
- newline-delimited JSON of byte-identical records

The record text, the schema and the writer are identical, so the difference between
the two is the adapter. What the adapters do depends on the columns:

- `nested` and `skewed` have a nested column. The array reader parses each element
  with `serde_json` into its own Arrow builders, and the JSONL reader hands the lines
  to Arrow's decoder.
- The other four shapes are flat. A conversion decodes them with the same
  [flat decoder](../docs/engineering/json-adapter-paths.md#flat-tables) in both
  framings, on the CPU slots that the Parquet encoder does not use. Set
  `IQLEB_CPU_BUDGET=1` to compare them on one worker.

Every fixture stays under the 8 MiB `text_parallel` split threshold, asserted
before measuring, so neither framing is split into byte ranges by `text_parallel`.

Before each fixture is timed, both framings are converted to Parquet and compared
outside all timing. Schema, column count and sampled values must match, and the flat
fixtures are rendered back to CSV and compared byte for byte. Phase times and
allocation counters (count, bytes and peak, reset between discovery and conversion)
are printed to standard error first.

The measurement records of the
[JSON adapter paths](../docs/engineering/conversion-baselines/json-adapter/adapter-paths.md#json-adapter-paths)
and the
[direct array decode](../docs/engineering/conversion-baselines/json-adapter/direct-array-decode.md#direct-array-decode)
give the host, toolchain, observed results and what they do and do not support.
[`json-adapter-paths.md`](../docs/engineering/json-adapter-paths.md) describes the
element scan's invariants and how the direct decode keeps its diagnostics.

## Nested fallback paths

`cargo bench -p iqleb-bench --locked --bench nested_fallback` runs
`nested_fallback_discovery` (`inspect`) and `nested_fallback_convert` (a
conversion to CSV, a destination with no cell shape for a nested column) over
the five `nested-*` fixtures above.

Two of them take the writer-side flatten and three take the reader's compatibility
fallback. Each fixture asserts which one it took (`inspect` reports the column as
`nested` or `string`), so a fixture that changes path fails the benchmark instead of
measuring the other code.

Before any timing, every fixture is converted to CSV and the rendered cells are
read back. Each one must still carry all three struct fields, and at least one
`unit_price` must still have fractional digits. A rendering change that rounds or
drops values fails there instead of appearing as a speedup.

Phase times, first-progress latency and allocation counters (count, bytes and peak,
reset between discovery and conversion) print to standard error as
`nested_fallback fixture=...` lines before Criterion's timed runs. The lines also
hold the rendered cell count and bytes, against which the counters are to be read.

See the
[nested fallback measurements](../docs/engineering/conversion-baselines/nested-fallback.md#nested-fallback-paths)
for the host, toolchain, compared results and what they do and do not support, and
[`nested-fallback-rendering.md`](../docs/engineering/nested-fallback-rendering.md)
for which column takes which path and what bounds each one's intermediate
material.

## Bare zstd against the default codec

`cargo bench -p iqleb-bench --locked --bench zstd_default` converts `huge.csv`
to Parquet three times with snappy and three times with a bare `zstd`, takes
the best time of each, prints both times and sizes, and fails when zstd takes
more than 3 times as long as snappy or does not write a smaller file.

It is a plain program, not a Criterion group, and Cargo hands the arguments
after `--` to every bench target. Given any argument of its own (`--test` or a
filter such as `inspect`), it prints one `skipped` line and exits 0, so the
`-- --test` sanity run and a filtered run are not affected by it. Run without
such an argument it measures, which includes the full suite,
`cargo bench -p iqleb-bench`.

A bare `zstd` is level 3, and the benchmark passes. Results on the
61,565,502-byte `huge.csv` (4-core Linux container, bench profile, best of three):

| Codec | Time | Factor against snappy | Output bytes |
| --- | ---: | ---: | ---: |
| snappy | 0.523 s | 1 | 21,823,203 |
| bare `zstd` (level 3) | 0.555 s | 1.06 | 15,086,221 |
| zstd level 22 | 18.390 s | 36.89 | 13,980,811 |

The level 22 factor was measured against the snappy time of its own run. Level 3
writes files 8% larger than level 22 and 31% smaller than snappy. Other hosts gave
factors of 33.97 to 43.09 at level 22 and 1.22 at level 3.

The limit of 3 leaves room for host noise above the factors measured at level 3, and
fails any default near level 22. `--codec zstd:22` gives the smallest output. The
test `bare_zstd_uses_the_fast_default_level` in
`core/src/format/tests/codec_parsing.rs` pins the same default.

## Reproducible baselines

`cargo bench -p iqleb-bench --locked --bench baselines` runs two groups:

- `baseline_fixtures` converts selected corpus fixtures, the wide ones included,
  through the default Parquet pipeline.
- `baseline_concurrent_files` converts a batch of five files in four formats (CSV,
  JSON, XLSX, SQLite) concurrently through `map_conversions`. It complements the
  same-file batches of `resource_pools`.

Each fixture is measured once outside Criterion's timed loop, and the figures are
printed to standard error before that fixture's Criterion timing runs:

- a discovery-time proxy (via `inspect`)
- full conversion time
- first-progress-callback latency
- Rust allocation counters (peak, count and bytes, reset per fixture)

Row counts are checked against the corpus generator's known count outside all
timing.

See the [conversion baselines](../docs/engineering/conversion-baselines.md)
for the method, host and toolchain details and results, and the
[wide Parquet measurements](../docs/engineering/conversion-baselines/wide-parquet.md#wide-parquet-admission)
for the admission of wide schemas.

## SQLite discovery cost sweep

`cargo bench -p iqleb-bench --locked --bench sqlite_discovery` runs the
`sqlite_discovery_sweep` group over the `sweep-*.sqlite` fixtures above. It times
`inspect()` and `convert()` per column count the same way `baselines` does.

It also prints a `chunked_scan_count`. That figure is not measured: it is computed
from `PROBE_CHUNK` alone, so it is the same reference figure whichever discovery
algorithm the binary links.

All sweep widths convert. The harness reports a resource refusal for a fixture that
exceeds its budget. See the
[SQLite discovery measurements](../docs/engineering/conversion-baselines/sqlite-discovery.md#sqlite-type-discovery-redesign)
for discovery results and the
[wide Parquet measurements](../docs/engineering/conversion-baselines/wide-parquet.md#wide-parquet-admission)
for admission outcomes.

### Wide admission

The focused admission measurement runs each wide fixture (`wide.json`,
`wide.sqlite` and the `sweep-*.sqlite` files) once and prints its conversion result
and peak live Rust allocation bytes:

```sh
cargo run --locked -p iqleb-bench --example wide_admission
```

These counters include retained Rust allocations, not native SQLite storage or total
process RSS. The [wide Parquet measurements](../docs/engineering/conversion-baselines/wide-parquet.md#wide-parquet-admission)
hold the results.

The example also reopens successful outputs to check row counts. Pass
`-- --allow-refusal` to use the same harness on a build that is expected to refuse a
fixture.

## Non-tabular families

All families share one bench target. Fixtures are synthetic, deterministic and
cached with the rest of the corpus. Run one group with
`cargo bench -p iqleb-bench --bench families -- <group>`.

| Group | Routes measured |
| --- | --- |
| `images` | every pair of PNG, WebP, JPEG, TIFF, BMP and QOI from a 512×384 picture |
| `audio` | every pair of WAV, FLAC, AIFF, AU and M4A (ALAC) from two seconds of 16-bit stereo |
| `captions` | every offered route among SRT, WebVTT, ASS and LRC from 2,000 cues |
| `archives` | every offered route among ZIP, TAR and TAR.GZ from 64 text members of 16 KiB |
| `models` | every pair of STL, OBJ and PLY from a 20,000-triangle grid |
| `fonts_truetype`, `fonts_cff` | every offered route among TTF, WOFF and WOFF2, and among OTF, WOFF and WOFF2, from 1,000-glyph fonts |
| `documents` | every offered route from Markdown, HTML, DOCX, TXT and PDF into the first four; the product has no route from those into PDF |
