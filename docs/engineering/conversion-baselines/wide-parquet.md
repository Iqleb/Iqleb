# Wide Parquet admission baselines

This page records how tables with many columns are admitted to the Parquet writer, and what they use. It is part of [Conversion performance and resource baselines](../conversion-baselines.md), which links the method, the hardware and the corpus baselines.

## Wide Parquet admission

The Parquet writer reserves encoder memory for each physical column before it writes. The measurement compares a build without that term (fixed admission) to a build with it (width-aware admission).

### Measurement

Measured on 2026-09-20 on Windows 11, x86_64 MSVC, Rust 1.97.0. Both builds ran the same command in the development profile, with the same deterministic v2 corpus, default conversion options and the same measuring allocator:

```sh
cargo run --locked -p iqleb-bench --example wide_admission
```

The harness asserts successful conversion and reopens each output to check its row count. Its `--allow-refusal` option permits runs of a build that refuses some fixtures.

| Fixture | Physical columns | Fixed admission: outcome | Fixed admission: peak Rust bytes | Width-aware admission: outcome | Width-aware admission: peak Rust bytes |
|---|---:|---|---:|---|---:|
| `wide.json` | 2,049 | encoder refusal | 2,231,893,100 | 500 rows | 223,533,661 |
| `wide.sqlite` | 1,999 | pipeline refusal | 137,033,074 | 2,000 rows | 217,009,112 |
| `sweep-0032.sqlite` | 32 | 2,000 rows | 39,338,979 | 2,000 rows | 5,722,851 |
| `sweep-0320.sqlite` | 320 | encoder refusal | 392,679,019 | 2,000 rows | 43,952,931 |
| `sweep-0500.sqlite` | 500 | encoder refusal | 613,526,679 | 2,000 rows | 63,914,839 |
| `sweep-0501.sqlite` | 501 | encoder refusal | 614,753,450 | 2,000 rows | 64,022,274 |
| `sweep-1000.sqlite` | 1,000 | batch/level-buffer refusal | 86,854,899 | 2,000 rows | 120,307,005 |
| `sweep-2000.sqlite` | 2,000 | pipeline refusal | 134,490,577 | 2,000 rows | 217,116,693 |

These are single-run observations of admission and allocation, not throughput benchmarks:

- Peaks reset before each conversion. They include existing live Rust allocations and all conversion threads.
- They exclude native SQLite allocations and the overhead of the allocator and the operating system. They are not total process RSS or a hard bound on physical memory.
- A successful conversion can peak above a refusal of the same fixture, because it reaches encoding and output stages that the refused run never enters.
- The JSON fixture has 2,048 generated fields plus `id`, hence 2,049 physical columns.
- Other systems and native desktop interaction were not exercised.

### Larger tables

With width-aware admission, the measured release command-line program converted all of these tables on Windows 11:

| Columns | Rows | Peak working set |
|---:|---:|---:|
| 500 | 47,000 | 102 MiB |
| 100 | 1,400,000 | 60 MiB |
| 1,000 | 20,000 | Not sampled |
| 2,000 | 5,000 | 384 MiB |
| 2,000 (a CSV under 8 MiB) | 2,000 | Not sampled |

The sections below describe the current rules, whose constants can differ from those of the measured build.

### What the writer reserves

The Parquet stage reserves 512 MiB by default:

- 64 MiB for cumulative metadata;
- 128 MiB for incoming and assembling batches;
- 320 MiB for the window of admitted row groups.

Each row group takes these amounts from the window:

- its input, backing and level bytes;
- a workspace of four times those bytes plus 32 MiB and the column allowance;
- encoded pages of 32 MiB or 4 KiB per column, whichever is more.

The input target of a group shrinks when the column allowance requires it. A row slice whose shared backing buffers push it over the group input target is copied into its own buffers and halved until it fits. A single row that cannot fit is refused.

### Column allowance

Physical columns are counted with the Parquet schema converter, which includes nested leaves. The allowance depends on their number:

| Physical columns | Encoding | Reserved per column |
|---|---|---|
| Up to 16 | Default encoders | 2 MiB |
| More than 16, while this allowance, the fixed 32 MiB of workspace and the encoded pages together fit the 320 MiB window | PLAIN fallback encoding | `DICTIONARY_COLUMN_WORK_BYTES` (80 KiB) |
| More than 16, when they do not fit and dictionaries are dropped | PLAIN | `PLAIN_COLUMN_WORK_BYTES` (1 KiB) |

The requested compression codec is kept in every case. PLAIN encoding can change the bytes and the size of a wide output. Decoded types, values, nulls and column order are preserved.

The allowance is a conservative admission figure for the locked Parquet implementation, not a universal guarantee of RSS per column. PLAIN is selected because the delta encoders of that implementation allocate eagerly:

- The default integer delta encoder allocates 1 MiB.
- The byte-array delta fallback allocates two such buffers, and leaves them out of its reported encoder memory while a dictionary is active.

### Batch sizes of the readers

- SQLite caps both the rows of a batch and the capacity of its numeric builders at `min(8192, max(1, 8 MiB / columns / 8))`.
- The sequential CSV reader, used below 8 MiB, sizes its batches by width, so a slice of one batch is not charged for 8,192 rows of a 2,000-column table. It starts from the row count that the parallel text readers use: (16 MiB minus 1 KiB per text column) / 128 bytes / columns, at least 1 and at most 8,192. Where that is below 16 rows, the batches after a full first one take 1,048,576 cells divided by the columns, and at least 16 rows. [Rows per batch](../large-files/1-streaming-and-parallel-reading.md#rows-per-batch) gives the column counts at which this applies.
- The generic pipeline limit is 64 MiB. A batch over it is cut into copied row slices, and only a single row over it is refused.

### Metadata charge

The metadata of finished pages stays in memory until the file ends. It is charged against the 64 MiB metadata allowance from the page counts of the finished indexes, not for each header and payload blob. Counting headers and payloads separately would exhaust the allowance at four groups of about 2,000 columns. Encoded page blobs, which are transient, are charged to the encoded-page budget of their group.

Each column chunk (row groups times columns) is charged in two parts:

- `576 + 4 * path bytes` when its column writer is created. This part is never refunded between groups.
- When the chunk is finished, four times the bytes of its statistics and index values, plus 128 bytes for each page and 32 bytes per page for each definition and repetition level. Values that the writer cannot truncate count in full.

The two constants, 576 bytes per chunk and 128 bytes per page, bring a one-page chunk to about 800 bytes. That is just above the 760 bytes measured for the writer's in-memory metadata. Charges further above the measured size waste the allowance, so these alternatives are not used:

| Charge per chunk | Charge per page | One-page chunk | Chunks admitted |
|---|---|---:|---:|
| 4,096 bytes | About 1 KiB | About 5.3 KB | Below 13,000 |
| `256 + 4 * path bytes` | About 1 KiB | About 1.3 KB (integer column) | About 50,000 |

The footer on disk holds only about 126 bytes per chunk. [Many rows of a wide table](../../reference/formats/tabular/parquet-arrow.md#many-rows-of-a-wide-table) gives the number of chunks that the allowance holds with the current constants.

Exhausting the allowance is a `needs-memory` refusal that names the column count and the row groups written so far, not a raw `write-failed`. The destination is preserved and no staging output is left.

### Refusal before writing

The schema must leave room for one row. The check charges a one-row null batch of the schema like a row group: five times its backing and level bytes, on top of the column allowance, workspace and encoded pages. If that does not fit, the conversion is refused before the destination is created. The message names the column count: `Parquet row of N columns requires X MiB; limit is Y MiB`.

By default this check refuses a table only at tens of thousands of columns; see [Conversion memory](../../reference/formats/tabular/parquet-arrow.md#conversion-memory). A single row that passes the check and still cannot fit later is refused with the same column count.

### Tests

The tests in `core/tests/wide_parquet.rs` verify:

- mixed integer and string JSON;
- SQLite values and nulls across inline and worker paths;
- a 60,000-column Arrow input, which is refused before encoding. The refusal reports `Parquet schema encoders requires 325 MiB; limit is 320 MiB`, preserves the existing destination, leaves no staging output, and releases CPU and memory resources.

The tests in `core/src/write/parquet/tests/` cover nested physical columns and the metadata charge.

The two large generated cases, 500 columns by 47,000 rows and 100 columns by 1,400,000 rows, are ignored to save CI time. Run them with:

```sh
cargo test -p iqleb-core --test integration wide_parquet -- --ignored
```
