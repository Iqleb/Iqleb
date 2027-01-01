# Measurement records

This page links the topic pages that hold measurement records, and records three comparisons of whole builds that have no page of their own. In the peak memory record and the CSV and SQLite record, the baseline build is the source tree of 2026-09-15. The later build is the source tree of 2026-12-21 in the peak memory record and of 2026-12-15 in the CSV and SQLite record.

## Topic pages

Each topic page holds its own fixtures, reproduction protocol, validation record and scope of claim:

| Area | Page |
|---|---|
| SQLite | [SQLite type discovery](sqlite-discovery.md): cost across the `PROBE_CHUNK` boundary |
| Shared strings | [Bounded caching](shared-strings/bounded-cache.md) and [read-buffer reuse](shared-strings/read-buffer-reuse.md) |
| JSON | [Adapter paths](json-adapter/adapter-paths.md) and [direct array decode](json-adapter/direct-array-decode.md) |
| Nested values | [Nested fallback paths](nested-fallback.md): the two paths, medians, allocation counters, peak memory, temporary disk and semantic parity |
| Wide schemas | [Wide Parquet admission](wide-parquet.md): width-aware encoder admission |

## Peak memory of small conversions

On one cloud Linux VM, small conversions in the later build peak 4.6 to 5.8 MiB higher than in the baseline build. The difference is mostly the resident part of the file mappings of the `iqleb` executable. The figures compare two builds on one host. No single change was isolated, and other systems were not run.

### Host and method

- Host: 4 vCPU Intel Xeon @ 2.80 GHz VM, 15 GiB RAM, kernel 6.18.44-fc-v3140.
- Build: rustc 1.100.1 for both builds, `cargo build --release --locked -p iqleb-cli` (`lto = true`, `codegen-units = 1`, `strip = true`), `CARGO_INCREMENTAL=0`.
- Inputs: the v2 corpus, warm cache.
- Command: `iqleb convert <input> -o <new file>` under `unshare -n`, with `IQLEB_MEMORY_BUDGET_MB=4096` for both builds. Under its default budget, the baseline build refused to convert on this VM (all six inputs in one rerun).
- Runs: one warm-up per binary, then 7 interleaved runs per build.
- Peak RSS: `ru_maxrss` from `wait4` in a static C launcher.

For all six inputs, `pyarrow` read equal values and schemas from the Parquet files of the two builds, with the row and column counts of the input.

### Results

Peak RSS is the median (min-max) in MiB.

| Input | Input SHA-256 | Baseline build | Later build | Difference |
|---|---|---:|---:|---:|
| `sheet.xlsx` | `9d4f1c65b8e03bf9de38166ea00fd229d3447e6e654557fa157f7dd4cbeb87ef` | 22.0 (20.4-22.1) | 27.8 (27.5-28.0) | 5.8 |
| `shared-repetitive.xlsx` | `87d7a39f363c13d510106113a3410b1853d1f31525590035a69ea4c6d832d70c` | 18.4 (16.9-18.9) | 24.2 (23.9-24.4) | 5.8 |
| `shared-unique.xlsx` | `3df4ab0f2ee10d76ac6e86ee9c0cb7f3be2c770b7350210202fd8ae373003da8` | 22.3 (21.1-22.5) | 28.0 (27.7-28.1) | 5.7 |
| `records.jsonl.zst` | `4921b19d03ef8d9cb04ea731baaa5851f22859dc9da9811ef2ba6c56037e24d2` | 22.4 (22.1-27.5) | 27.0 (26.9-27.2) | 4.6 |
| `long.csv` | `2f1dadd2419779942e17632bf0fd90368d6907dcfdf93d7ba063d05ad80194ce` | 33.0 (32.8-33.2) | 38.6 (38.3-38.9) | 5.6 |
| `narrow.sqlite` | `800f66c4928f21a8d52e5fe41fe635f176b09c52bf26c7d5efc8e104b1060373` | 50.6 (50.5-50.7) | 55.5 (53.2-55.8) | 4.9 |
| `--version` | none | 7.8 (7.7-8.0) | 9.7 (9.6-9.8) | 1.9 |

### Where the memory is

Resident memory at process exit was read from `/proc/<pid>/smaps`, as medians of 7 interleaved runs:

| Part | Change in the later build |
|---|---:|
| Code of the executable | +4.0 to 4.3 MiB |
| Read-only data of the executable | +1.8 to 1.9 MiB |
| Heap, stacks and anonymous memory | +0.1 MiB |
| Shared libraries | -0.1 MiB |

That split is not the split at the peak, so reading it as the source of the growth is an inference. The executable grew from 28,334,424 to 53,078,272 bytes between the two builds.

Setting `IQLEB_CPU_BUDGET`, `IQLEB_PARQUET_JOBS` and `IQLEB_TEXT_PARALLEL_JOBS` to 1 moved the peak of `sheet.xlsx` by 0.1 MiB and of `long.csv` by 1.2 MiB.

### Why the difference is accepted

The growth is mainly file-backed pages of a much larger executable, and no allocation was found that accounts for it.

That the cause is the size of the linked program is an inference. `--version` grows by only 1.9 MiB, and code or constants newly touched during conversion were not traced.

Two alternatives were not measured: linking less code, and changing how the release binary is built or laid out.

## XLSX sheet walk

The `.xlsx` sheet walk scans the attributes of each cell once. This record compares a build that scans them three times with two later builds that scan them once. The target is an `inspect` at least 1.2 times faster; a prototype of the single scan measured about 1.24 times on a sheet of the same size. Neither comparison reaches the target:

| Later build measured on | Workbook | Before, median | After, median | Ratio |
|---|---|---:|---:|---:|
| 2026-11-05 | 57.6 MB | 5.37 s | 5.01 s | 1.07x |
| 2026-11-07 | 58.9 MB | 6.88 s | 6.73 s | 1.02x |

Each workbook has 1,000,000 rows x 10 columns (int, float, text and bool columns). It was converted from a generated CSV with `iqleb`; the 57.6 MB workbook was written by the `rust_xlsxwriter` 0.100 writer. The CSV generator is not in the repository, so a repeat needs another workbook of this shape. Each median is of 7 interleaved release runs on 4 vCPU. The outputs of the two builds are byte-identical.

The ratios compare whole builds, not the attribute scan alone.

The sheet walk is not tuned further, because the remaining cost per cell is not worth the code. A prototype that reuses one `String` for the cell text instead of allocating one per cell gained about 5%. The rest of the pass is decompression and quick-xml event reading.

## CSV and SQLite to Parquet

`iqleb convert long.csv -o out.parquet` and the same command for `narrow.sqlite` run 10% to 39% slower in the later build than in the baseline build. That range includes earlier batches of 5 to 7 runs; the two batches of 21 runs under [Wall time](#wall-time) show 20% to 36%. A third build, the changed build, is the later build with the faster checks described in [Changes measured](#changes-measured).

The numbers come from one cloud Linux VM. They compare builds on that host and are not comparable to the Windows figures in the [validation record](4-validation-record.md).

### Host and build

- Host: 4 vCPU Intel Xeon @ 2.10 GHz, 15 GiB RAM, kernel 6.18.44-fc-v2641.
- Build: rustc 1.97.0. Every binary was built with `cargo build --release --locked -p iqleb-cli` under the workspace release profile (`lto = true`, `codegen-units = 1`, `strip = true`) and `CARGO_INCREMENTAL=0`.

### Method

The inputs are the v2 corpus in `target/bench-corpus/v2/`, read with a warm page cache. Each batch made one warm-up pass, then ran the three binaries interleaved, reversing their order on every other repetition. Every product process ran under `unshare -n` (no network). Wall time and peak RSS come from `wait4` rusage.

All three builds wrote byte-identical Parquet for each fixture.

### Causes

For `long.csv`, a first-parent `git bisect` between the baseline and the later build (release builds, 7 interleaved runs per side at each step) names one change. It decodes `Date32` columns as text and converts every cell with `chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")`, which parses the format string again for each cell. In the later build, callgrind (`-j 1`) put that call at 16.3% of all instructions for `long.csv`.

`narrow.sqlite` has no single step. Its largest part is a fifth `typeof()` aggregate per column in the type probe, which finds integers beyond ±2^53. In the later build, the probe was 81.6% of the instructions for `narrow.sqlite`.

### Changes measured

The changed build differs from the later build in three checks:

- `strict_date` reads the digits of the `YYYY-MM-DD` shape it has already checked, and validates them with `NaiveDate::from_ymd_opt`.
- `strict_float` parses each value once instead of twice.
- The SQLite probe folds the wide-integer test into its integer term, so it calls `typeof()` four times per value instead of five ([SQLite type discovery](../sqlite-type-discovery.md#two-discovery-paths)).

The values accepted and refused are the same in both builds. Iqleb uses the three checks of the changed build.

### Wall time

Medians are in seconds, with min–max, over 21 interleaved runs per binary per batch. Ratios are against the baseline build in the same batch and are computed from the unrounded medians.

| Fixture | Batch | Baseline build | Later build | Changed build | Later / baseline | Changed / baseline |
|---|---:|---:|---:|---:|---:|---:|
| long.csv | 1 | 0.092 (0.083–0.107) | 0.125 (0.109–0.141) | 0.109 (0.096–0.132) | 1.36 | 1.18 |
| long.csv | 2 | 0.094 (0.083–0.117) | 0.127 (0.114–0.138) | 0.109 (0.097–0.126) | 1.35 | 1.15 |
| narrow.sqlite | 1 | 0.310 (0.280–0.424) | 0.381 (0.342–0.436) | 0.324 (0.302–0.396) | 1.23 | 1.04 |
| narrow.sqlite | 2 | 0.296 (0.278–0.330) | 0.356 (0.340–0.440) | 0.307 (0.290–0.378) | 1.20 | 1.04 |

### Peak memory

These are the peak RSS medians of batch 1, in MiB:

| Fixture | Baseline build | Later build | Changed build |
|---|---:|---:|---:|
| long.csv | 32.9 | 39.7 | 39.6 |
| narrow.sqlite | 50.6 | 56.5 | 56.3 |

The three checks do not alter peak RSS. For the difference from the baseline build, see [Peak memory of small conversions](#peak-memory-of-small-conversions).

### Remaining cost

In the changed build, `narrow.sqlite` is within 5% of the baseline build, and `long.csv` is still 15–18% slower.

Callgrind instruction counts for one `-j 1` run of `long.csv` were 541 M in the baseline build, 814 M in the later build and 643 M in the changed build. The Parquet encoder costs the same 197 M in the baseline and the later build.

The added 102 M is deliberate strictness:

- Decoding is 76 M higher. Integer, float and date columns are decoded as text and checked per cell, so that a value the type cannot hold unchanged widens the column instead of changing the value. [Column widening](../../reference/formats/tabular/delimited.md#column-widening) describes what happens when such a value comes after the sampled rows. Such values are zero-padded codes, integers beyond ±2^53, floats outside the `Float64` exponent range and non-ISO dates. `strict_float` costs 43 M, `strict_int` 22 M and `strict_date` 14 M, down from 132 M.
- Schema discovery is 24 M higher (114 M to 138 M). This record does not split that part further.
