# Deterministic offline corpus, metrics, and workloads

This page specifies the files that the end-to-end CLI benchmarks convert, how the runs are measured and compared, and which workloads, baseline tools and output checks they use. It is part of the [end-to-end CLI benchmark methodology](../benchmark-methodology.md).

Parts of the specification are not implemented yet:

| Part | State |
|---|---|
| Tabular fixtures, `cargo xtask bench generate` | Implemented |
| [Group 1](#group-1-tabular-columnar-and-compressed-workloads), `cargo xtask bench run` | Implemented; the Avro and ORC workloads are recorded as `skip` |
| [Group 4](#group-4-bounded-memory-multi-gb-streaming-stress-and-cancellation), `cargo xtask bench stress` | Implemented |
| Image, document and archive fixtures | Specified, not generated |
| [Group 2](#group-2-cold-start-latency-and-binaryinstall-footprint) and [Group 3](#group-3-secondary-format-families) | Specified; `--group cold-start`, `footprint` and `secondary` are refused |
| `cargo xtask bench check` | Specified, not implemented |

## Deterministic offline corpus architecture

`cargo xtask bench generate` writes the corpus into `target/bench-corpus/real-scale-v1/<tier>/`. The default tier is `smoke`. For its use, see [bench/README.md](../../../bench/README.md#real-scale-corpus).

### Determinism, seeding, and cache reuse

The generator uses an in-house fixed-seed `splitmix64` generator with the base seed `1337000001`. Each fixture derives its own stream seed from `(base_seed, fixture_id)`, so a fixture added in a later corpus revision does not change the bytes of the existing ones.

Fixtures are never made by invoking `iqleb convert`, because the program under test must not produce its own input:

- `iqleb_bench_corpus` writes the tabular fixtures with `rusqlite`, `rust_xlsxwriter`, `arrow` and `parquet`.
- `xtask` is specified to write the other families with `image` and deterministic pure-Rust ZIP, POSIX USTAR TAR, DOCX, Markdown and HTML encoders.
- Chunk and row-group sizes are fixed, and archive and header timestamps are fixed at zero.

Every fixture and `manifest.json` is written to a sibling staging file and renamed into place atomically, so an interrupted generation never leaves a corrupt cached fixture.

Before it generates, `cargo xtask bench generate` checks `target/bench-corpus/real-scale-v1/<tier>/manifest.json`. It reuses the corpus when `schema_version`, `generator_version`, `tier`, `seed`, the list of fixtures, and the size and SHA-256 digest of every fixture on disk match. Any mismatch, a missing file or `--force` regenerates the corpus.

Generating into two fresh directories on the same host must give identical SHA-256 digests for every fixture and for `manifest.json`.

### Compressed fixtures

The corpus needs no compressor in `bench/Cargo.toml`. That manifest lists neither `flate2` nor `zstd`, and the compression module inside `parquet` is private without its `experimental` feature. The `.csv.gz`, `.jsonl.zst` and `.tar.zst` fixtures therefore have two possible producers:

1. The host programs, when they are on `PATH`. The uncompressed CSV, JSONL or TAR bytes are streamed through them.
   - `gzip -n -6 -c`: `-n` omits the file name and timestamp, for byte-identical output.
   - `zstd -3 -T1 --no-progress -c`: `-T1` fixes the single-threaded frame layout.
2. The streaming codecs compiled into `iqleb-core`, for a host without `gzip` or `zstd`, such as bare Windows. `iqleb_bench_corpus` already depends on `iqleb-core`.
   - `iqleb_core::archive::GzipWriter` with a zero timestamp at level `6`.
   - `iqleb_core::archive::CodecWriter::new(iqleb_core::archive::Codec::Zstd)` at level `3`.

The generator names the producer on standard error. A host program that is present but fails ends the generation; the second producer is not tried.

TAR entries have a zero modification time, user and group ID `0`, mode `0644` and sorted relative paths.

Repeated runs on one host give byte-identical fixtures whatever its CPU count or [memory budget](../../reference/cli.md#multi-file-and-glob-execution). Hosts with different compressors can write different bytes for the compressed fixtures. The digests of those fixtures, and so the digest of `manifest.json`, can then differ between hosts, which is expected.

### Corpus tiers and fixture matrix

| Tier | Purpose | Size |
|---|---|---|
| `--tier smoke` | Local iteration, unit tests and the `< 60 s` regression gate | Scaled down; target generation time under 10 seconds |
| `--tier standard` | Real-scale end-to-end benchmarks | ~1 GB CSV, 500 MB Parquet, 100k-row shared-string XLSX, 1M-row multi-table SQLite; specified: 20 4K PNGs, 100 MB archives |
| `--tier large` | Streaming stress runs with bounded memory | Multi-GB (2 GB+) fixtures and a 1M-row XLSX stress workbook |

Every fixture records its exact `bytes` and `sha256` in `manifest.json`. The tables name the other ground truth that each one records.

Fixtures of the `tabular` family. Each of them, except `sqlite_multitable`, records the exact `rows`, `columns` (`12`) and a 12-entry `expected.schema`.

| Fixture ID | Path | `--tier smoke` | `--tier standard` | `--tier large` |
|---|---|---|---|---|
| `csv_mixed` | `<tier>/tabular/mixed.csv` | 5,000 rows x 12 cols (~0.6 MiB) | ~1 GiB CSV | ~2.2 GiB CSV |
| `csv_mixed_gz` | `<tier>/tabular/mixed.csv.gz` | Gzip of `csv_mixed` (5,000 rows) | Gzip of `csv_mixed` (~1 GiB uncompressed) | Gzip of `csv_mixed` (~2.2 GiB uncompressed) |
| `jsonl_mixed` | `<tier>/tabular/mixed.jsonl` | 5,000 records x 12 fields | ~1 GiB NDJSON/JSONL | ~2.2 GiB NDJSON/JSONL |
| `jsonl_mixed_zst` | `<tier>/tabular/mixed.jsonl.zst` | Zstd of `jsonl_mixed` (5,000 records) | Zstd of `jsonl_mixed` (~1 GiB uncompressed) | Zstd of `jsonl_mixed` (~2.2 GiB uncompressed) |
| `json_array` | `<tier>/tabular/mixed.json` | 2,000 records x 12 fields | 200,000 records (~40 MiB JSON array) | 500,000 records (~100 MiB JSON array) |
| `xlsx_shared_strings` | `<tier>/tabular/workbook.xlsx` | 1,000 rows x 12 cols | 100,000 rows x 12 cols | 1,000,000 rows x 12 cols |
| `sqlite_multitable` | `<tier>/tabular/multi.sqlite` | 5 tables, 5,000 total rows (1,000 each) | 5 tables, 1,000,000 total rows | 5 tables, 2,000,000 total rows |
| `parquet_snappy` | `<tier>/tabular/data_snappy.parquet` | 5,000 rows x 12 cols | ~500 MiB, Snappy | ~2.0 GiB, Snappy |
| `parquet_zstd` | `<tier>/tabular/data_zstd.parquet` | 5,000 rows x 12 cols | ~500 MiB, Zstd level 3 | ~2.0 GiB, Zstd level 3 |
| `arrow_ipc` | `<tier>/tabular/data.arrow` | 5,000 rows x 12 cols | 2,000,000 rows x 12 cols (~250 MiB Arrow IPC) | 5,000,000 rows x 12 cols |
| `small_csv_cold` | `<tier>/cold_start/tiny.csv` | ~10 KiB CSV | ~10 KiB CSV | ~10 KiB CSV |
| `small_parquet_cold` | `<tier>/cold_start/tiny.parquet` | ~10 KiB Parquet | ~10 KiB Parquet | ~10 KiB Parquet |
| `small_xlsx_cold` | `<tier>/cold_start/tiny.xlsx` | ~10 KiB XLSX | ~10 KiB XLSX | ~10 KiB XLSX |

- The 12 mixed columns hold int64, float64, bool, ISO date and timestamp, UTF-8 text and controlled NULLs.
- `xlsx_shared_strings` has a real shared-string table (`xl/sharedStrings.xml`), with dates, floats, integers and NULLs.
- `sqlite_multitable` has 8 columns in each table, mixed INTEGER, REAL, TEXT and BLOB with NULLs. It records `tables` (`5`), the total `rows`, the uniform `columns` (`8`) and `expected.table_columns`.

Fixtures of the other families. They are specified and not generated yet.

| Fixture ID | Family | Path | `--tier smoke` | `--tier standard` | `--tier large` | Other ground truth |
|---|---|---|---|---|---|---|
| `small_png_cold` | `image` | `<tier>/cold_start/tiny.png` | ~100 KiB synthetic PNG | ~100 KiB synthetic PNG | ~100 KiB synthetic PNG | `width`, `height` |
| `images_4k_batch` | `image` | `<tier>/images/batch/` (directory of numbered PNGs) | 2 synthetic 640x360 PNGs | 20 synthetic 3840x2160 (4K) PNGs | 40 synthetic 3840x2160 (4K) PNGs | `entries` (image count), `width`, `height`, `expected.files` (`path`, `bytes`, `sha256`, `width`, `height` of each file); `bytes` is the total and `sha256` the canonical directory digest |
| `tiff_multipage` | `image` | `<tier>/images/multipage.tiff` | 3-page 512x512 TIFF | 10-page 1920x1080 TIFF | 20-page 1920x1080 TIFF | `pages`, `width`, `height` |
| `doc_markdown` | `document` | `<tier>/documents/report.md` | 10 sections, tables, lists, code blocks (~32 KiB) | 120 sections, tables, nested lists, links (~1 MiB) | 240 sections (~2 MiB) | `entries` (headings or sections) |
| `doc_html` | `document` | `<tier>/documents/report.html` | Semantic HTML matching `doc_markdown` | Semantic HTML matching `doc_markdown` | Semantic HTML matching `doc_markdown` | `entries` (sections) |
| `doc_docx` | `document` | `<tier>/documents/report.docx` | Valid OOXML DOCX matching `doc_markdown` | Valid OOXML DOCX matching `doc_markdown` | Valid OOXML DOCX matching `doc_markdown` | `entries` (section or paragraph markers) |
| `archive_zip` | `archive` | `<tier>/archives/mixed.zip` | 4 entries, ~2 MiB | 32 entries, ~100 MiB | 64 entries, ~256 MiB | `entries`, `expected.archive_entries` (`path`, uncompressed `bytes`, `sha256` of each entry) |
| `archive_tar_zst` | `archive` | `<tier>/archives/mixed.tar.zst` | 4 entries, ~2 MiB | 32 entries, ~100 MiB | 64 entries, ~256 MiB | `entries`, `expected.archive_entries` identical to `archive_zip` |
| `archive_7z` | `archive` | `<tier>/archives/mixed.7z` | 4 entries, ~2 MiB | 32 entries, ~100 MiB | 64 entries, ~256 MiB | `entries`, `expected.archive_entries` identical to `archive_zip` |

The three archives hold identical entries of mixed compressibility: text, structured data and pseudo-random bytes. `archive_tar_zst` uses Zstd level 3.

#### Optional fixtures

`archive_7z` is specified and not generated yet. It needs a host `7z` on `PATH`, and is never generated by invoking `iqleb convert`.

- With `7z`, the generator stages the uncompressed entry files of `archive_zip` and `archive_tar_zst` in a temporary directory, with sorted relative paths and zero timestamps. It packs them offline with `7z a -t7z -mx=5 -mmt=1` and records the same `expected.archive_entries` array: entry count, relative paths, uncompressed sizes and SHA-256 digests.
- Without `7z`, the generator logs that it skips the fixture and still generates the others. The workload that reads it, `archive_7z_to_zip`, is recorded with `status: "skip"` and the reason `"archive_7z fixture unavailable (host 7z binary not installed during corpus generation)"`.

Avro (`.avro`) and ORC (`.orc`) fixtures are not generated. They may be added only when they can be written deterministically and offline without an unapproved crate ([Choosing a dependency](../dependency-policy.md#choosing-a-dependency)). Until then their workloads are recorded as `skip`, with the reason `fixture avro_mixed is not in manifest.json` or `fixture orc_mixed is not in manifest.json`.

### Ground-truth `manifest.json` schema (`bench-corpus-manifest.v1`)

Every generated tier directory holds a `manifest.json`. Its SHA-256 digest is embedded in `benchmark-results.v1.json`.

The `expected` object of each fixture has eight base fields (`rows`, `columns`, `tables`, `pages`, `entries`, `width`, `height`, `schema`) and three structured fields (`table_columns`, `files`, `archive_entries`) for multi-table SQLite databases, image directories and archives. A field that does not apply is written as `null`.

| `expected` field | Type | Invariant when non-null |
|---|---|---|
| `rows` | `u64 \| null` | Exact data row count (for multi-table SQLite, exact sum of rows across all tables). |
| `columns` | `u64 \| null` | Exact column count (for `sqlite_multitable`, the uniform column count `8` shared by all 5 tables). |
| `tables` | `u64 \| null` | Exact SQLite table count (`5` for `sqlite_multitable`). |
| `pages` | `u64 \| null` | Exact page count (`tiff_multipage`). |
| `entries` | `u64 \| null` | Exact image file count (`images_4k_batch`), document section/heading marker count (`doc_*`), or archive entry count (`archive_*`). |
| `width`, `height` | `u32 \| null` | Exact pixel dimensions for image fixtures. |
| `schema` | `[{ "name": string, "kind": string }] \| null` | Canonical column schema for single-table fixtures; whenever non-null, `expected.schema.len() == expected.columns` must hold. |
| `table_columns` | `[{ "table": string, "rows": u64, "columns": u64 }] \| null` | Non-null for multi-table SQLite fixtures (`sqlite_multitable`), `null` otherwise. Must satisfy `table_columns.len() == expected.tables`, `sum(t.rows) == expected.rows`, and for uniform-width tables every `t.columns == expected.columns`. |
| `files` | `[{ "path": string, "bytes": u64, "sha256": string, "width": u32 \| null, "height": u32 \| null }] \| null` | Non-null for multi-file directory fixtures (`relative_path` ending in `/`, such as `images_4k_batch`), `null` for single-file fixtures. Sorted lexicographically by `path`; must satisfy `files.len() == expected.entries`, `sum(f.bytes) == fixture.bytes`, and top-level `fixture.sha256` equals the SHA-256 of canonical `<path>:<bytes>:<sha256>\n` lines across `files`. |
| `archive_entries` | `[{ "path": string, "bytes": u64, "sha256": string }] \| null` | Non-null for archive fixtures (`archive_zip`, `archive_tar_zst`, `archive_7z`), `null` otherwise. Sorted lexicographically by POSIX relative `path`; must satisfy `archive_entries.len() == expected.entries` with exact uncompressed byte size `bytes` and uncompressed content `sha256` per entry. |

The following document shows the form, with the 12-column mixed schema of the tabular fixtures. It lists one fixture of each kind, including kinds that are specified and not generated yet. The sizes and digests are illustrations, not those of a generated corpus.

```json
{
  "schema_version": "bench-corpus-manifest.v1",
  "generator_version": "m6-v1",
  "tier": "smoke",
  "seed": 1337000001,
  "fixtures": [
    {
      "id": "csv_mixed",
      "family": "tabular",
      "format": "csv",
      "relative_path": "tabular/mixed.csv",
      "bytes": 612480,
      "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
      "expected": {
        "rows": 5000,
        "columns": 12,
        "tables": null,
        "pages": null,
        "entries": null,
        "width": null,
        "height": null,
        "schema": [
          { "name": "id", "kind": "int64" },
          { "name": "account_id", "kind": "int64" },
          { "name": "amount", "kind": "float64" },
          { "name": "tax_rate", "kind": "float64" },
          { "name": "quantity", "kind": "int64" },
          { "name": "active", "kind": "bool" },
          { "name": "created_date", "kind": "date32" },
          { "name": "event_ts", "kind": "timestamp_us" },
          { "name": "region", "kind": "utf8" },
          { "name": "category", "kind": "utf8" },
          { "name": "status", "kind": "utf8" },
          { "name": "note", "kind": "utf8" }
        ],
        "table_columns": null,
        "files": null,
        "archive_entries": null
      }
    },
    {
      "id": "sqlite_multitable",
      "family": "tabular",
      "format": "sqlite",
      "relative_path": "tabular/multi.sqlite",
      "bytes": 524288,
      "sha256": "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae",
      "expected": {
        "rows": 5000,
        "columns": 8,
        "tables": 5,
        "pages": null,
        "entries": null,
        "width": null,
        "height": null,
        "schema": null,
        "table_columns": [
          { "table": "accounts", "rows": 1000, "columns": 8 },
          { "table": "audit_log", "rows": 1000, "columns": 8 },
          { "table": "events", "rows": 1000, "columns": 8 },
          { "table": "orders", "rows": 1000, "columns": 8 },
          { "table": "products", "rows": 1000, "columns": 8 }
        ],
        "files": null,
        "archive_entries": null
      }
    },
    {
      "id": "images_4k_batch",
      "family": "image",
      "format": "png",
      "relative_path": "images/batch/",
      "bytes": 184320,
      "sha256": "b35abd4230414ab2ce4daf9f44b1e0c99562828a501137ceba10c84b5ecb7545",
      "expected": {
        "rows": null,
        "columns": null,
        "tables": null,
        "pages": null,
        "entries": 2,
        "width": 640,
        "height": 360,
        "schema": null,
        "table_columns": null,
        "files": [
          {
            "path": "frame_0001.png",
            "bytes": 92160,
            "sha256": "1263b96f3827e17292e322f736cd6fa4d45bc874a498d5c202855e3b95a7439c",
            "width": 640,
            "height": 360
          },
          {
            "path": "frame_0002.png",
            "bytes": 92160,
            "sha256": "6a714ba5d36fa938b02d20701f1d4c828fc38d9a6521e5a62f8871389935358b",
            "width": 640,
            "height": 360
          }
        ],
        "archive_entries": null
      }
    },
    {
      "id": "archive_zip",
      "family": "archive",
      "format": "zip",
      "relative_path": "archives/mixed.zip",
      "bytes": 1148224,
      "sha256": "4e07408562bedb8b60ce05c1decfe3ad16b72230967de01f640b7e4729b49fce",
      "expected": {
        "rows": null,
        "columns": null,
        "tables": null,
        "pages": null,
        "entries": 4,
        "width": null,
        "height": null,
        "schema": null,
        "table_columns": null,
        "files": null,
        "archive_entries": [
          {
            "path": "blobs/random_001.bin",
            "bytes": 786432,
            "sha256": "8546add709d1ab145be626c1d1aa408035c0532f89bf156d155a7de18a7a9dd3"
          },
          {
            "path": "data/events.csv",
            "bytes": 524288,
            "sha256": "0c0b4ee85ff7a59a2de1de6719d65acccb56885fa89843f24676e3fd2d3ef2ec"
          },
          {
            "path": "data/records.jsonl",
            "bytes": 524288,
            "sha256": "030f165fb90aa0debd07122a72ee98fb8bda2adfd599c648811a48218fa24b1e"
          },
          {
            "path": "docs/readme.txt",
            "bytes": 262144,
            "sha256": "f8a2dd1109b2aa9db21f9e761239f51e145baa253703bc1f9c51bb96a10b40b1"
          }
        ]
      }
    }
  ]
}
```

## Metrics contract

### Wall-clock duration and cache protocol

Every timed workload reports these figures over all its timed iterations, and `benchmark-results.v1.json` also keeps every raw sample:

- the median wall-clock time, `median_wall_ms`
- the interquartile range, `iqr_wall_ms = Q3 - Q1`, with linear percentile interpolation
- the 95th percentile, `p95_wall_ms`, which is mandatory for cold-start latency and recorded for all workloads to show the tail

Untimed warm-up iterations run first and are discarded. The timed iterations then run in rounds across the tools, see [Fairness and anti-cherry-picking rules](#fairness-and-anti-cherry-picking-rules).

| Runs | `--iterations <N>` default | `--warmup <N>` default |
|---|---|---|
| `smoke` | `3` | `1` |
| `standard` | `5` | `1` |
| `large` | `3` | `1` |
| Cold-start latency | `15` | `3` |

The `cache_mode` of an entry names the state of the page cache:

| `cache_mode` | When | What the runner does |
|---|---|---|
| `warm` | Default | The warm-up leaves the program and its input files in the page cache of the operating system. |
| `cold_drop_caches` | `--cold-cache`, and `/proc/sys/vm/drop_caches` is writable | Flushes buffers and drops the clean page cache before every iteration. |
| `cold_fadvise` | `--cold-cache`, and the page cache cannot be dropped without privileges | Flushes buffers and calls `posix_fadvise(..., POSIX_FADV_DONTNEED)` on the input before every iteration. |

`--cold-cache` works on Linux only; other hosts refuse it. A cold run adds a note on this host constraint to `caveats`. A run must never be labeled `cold_drop_caches` unless the drop succeeded.

### Input throughput

The throughput of a sample is `throughput_mib_s = input_bytes / (1_048_576.0 * (wall_ms / 1000.0))`, in binary MiB of `1,048,576` bytes. The summary reports the median of the samples as `median_throughput_mib_s`.

For a batch of files, such as 20 4K PNGs, `input_bytes` is the exact sum of all input file sizes.

### OS peak RSS across platforms

The runner reads the peak resident memory (RSS) that the operating system recorded for each child process. This measures native C libraries (`zstd-sys`, bundled `libsqlite3-sys`, `liblzma`, glibc arenas) and external runtimes (Python and Arrow C++, DuckDB, LibreOffice) in the same way. The `GlobalAlloc` tracker of `iqleb-bench` counts only Rust allocations ([measurement method](../conversion-baselines/2-measurement-method.md#measurement-method)).

| Platform | Mechanism | Unit | What it covers |
|---|---|---|---|
| Linux | Raw `extern "C"` call of `wait4(pid, &mut status, 0, &mut rusage)` | `rusage.ru_maxrss` is in KiB: `peak_rss_bytes = ru_maxrss * 1024` | Kernel high-water mark (`VmHWM`) over all threads and native allocators of the child process |
| macOS | The same `wait4` call | `rusage.ru_maxrss` is in bytes: `peak_rss_bytes = ru_maxrss` | Kernel resident high-water mark of the child process |
| Windows | Raw `extern "system"` Win32 calls: `K32GetProcessMemoryInfo` (`PeakWorkingSetSize`, `PeakPagefileUsage`) and a job object (`CreateJobObjectW`, `AssignProcessToJobObject`, `QueryInformationJobObject` with `JobObjectExtendedLimitInformation`) | Bytes | `PeakWorkingSetSize`, the peak physical working set and the closest match to Unix RSS. When a child of the started program committed more memory than the program itself, `PeakProcessMemoryUsed` instead: the peak private commit of the largest process in the job |

The `notes` of an entry name the counter that was read. Working set and commit are different quantities, so figures from different counters are not compared.

The summary reports `peak_rss_max_bytes`, the worst peak of the timed iterations, and `peak_rss_median_bytes`.

On Linux the peak of a started program can include memory of the process that starts it. A process that held 200 MiB got 200 to 212 MiB for `iqleb --version`, both with `posix_spawn` and with `fork` and `exec`; the same command needs 8.9 MiB when a small program starts it. Two rules follow:

- The runner holds no fixtures or outputs in memory when it starts a program.
- It starts programs with `fork` and `exec`, because `posix_spawn` passes the peak on even after the memory is freed.

On 2026-12-24, `bench run --bin /usr/bin/true` reported peaks from 1.3 MiB, so the memory of the runner does not distort the figures.

### Cold-start CLI latency

Cold-start latency is specified and not measured yet. It is measured over fresh child processes, 15 timed iterations after 3 warm-ups by default, in rounds across the tools. It reports `median_wall_ms`, `p95_wall_ms` and `iqr_wall_ms` for:

- `iqleb --version`
- `iqleb formats --json`
- `iqleb inspect` on the small CSV, Parquet and XLSX fixtures (`small_csv_cold`, `small_parquet_cold`, `small_xlsx_cold`)
- two small conversions: 10 KiB CSV to Parquet (`small_csv_cold`) and 100 KiB PNG to WebP (`small_png_cold`)

The baselines include fresh processes of Python (`pandas`, `pyarrow`) and LibreOffice (`soffice --headless`); [Group 2](#group-2-cold-start-latency-and-binaryinstall-footprint) lists them for each workload.

### Output file size

Every conversion sample records the exact `output_bytes`, which is the sum of all output files for `--table all` and for batches. The JSON and the Markdown therefore show speed beside size, for example for Snappy, Zstd level 3 and bare Zstd, for WebP and JPEG, or for ZIP, TAR.ZST and 7Z.

### Binary and install footprint

Footprint is specified and not measured yet. Every footprint entry in `benchmark-results.v1.json` must include `bytes`, `status` (`"available"` or `"unavailable"`) and the exact `measurement_method` that reproduces the figure. Estimated sizes are not allowed.

| Artifact | Measurement | When it is missing |
|---|---|---|
| Stripped release `iqleb` program, built with `cargo build --release --locked -p iqleb-cli` | `fs::metadata("target/release/iqleb").len()`, the exact size on disk | - |
| Desktop installers: `.deb`, Windows installer or zip, macOS `.dmg`, as the [release pipeline](../releases.md#what-a-release-contains) produces them | Size of the file | `status: "unavailable"` and `bytes: null` when not built on the benchmark host |
| OCI container image | `docker image inspect --format '{{.Size}}' <image>` | `status: "unavailable"` and `bytes: null` while there is no image |
| Standalone `duckdb`, `qsv`, `mlr`, `zstd`, `pandoc` | Program size, for example with `stat` | `status: "unavailable"` |
| `pandas` + `pyarrow`, `polars`, `python-calamine`, `openpyxl` | Recursive byte sum of `site-packages` in an isolated virtual environment | `status: "unavailable"` |
| `libreoffice`, `imagemagick`, `p7zip` | Installed size from the package manager, for example `dpkg-query -Wf '${Installed-Size}\n'` | `status: "unavailable"` |

### Out-of-band semantic validation

Validation runs strictly outside the timed measurement, after the child process has ended and `wait4` or the Win32 process teardown has completed. Its CPU time, disk I/O and memory are never added to the figures of a workload. Every workload of the four groups has a check, listed in the workload tables.

- An output that is missing, empty, truncated or malformed, or that disagrees with `manifest.json`, gives `status: "validation_failed"`, `validation.passed: false` and a message in `validation.details`. The comparison covers row, column and table counts, image dimensions, page count, document structure and archive entry digests.
- A tool that does not exit successfully gives `status: "failed"`.
- In both cases the runner exits non-zero, so a fast run with a broken output is never reported as a valid timing.

`bench check` is specified to publish no timing. It validates the output of each binary's warm-up round and requires the same exit code and `output_bytes` from every timed round ([regression gate](schema-and-gates.md#same-host--60-s-regression-gate-cargo-xtask-bench-check)).

## Fairness and anti-cherry-picking rules

1. Release builds only. The runner builds `iqleb` with `cargo build --release --locked -p iqleb-cli` and the `[profile.release]` of `Cargo.toml` (`lto = true`, `codegen-units = 1`, `strip = true`). Debug builds are forbidden for performance reports. The Git commit, its dirty status and `rustc --version` are recorded automatically. A program given with `--bin` is not checked against this build, and `caveats` says so.
2. Matched codecs and levels.
   - Snappy is compared with Snappy in every Parquet-capable tool (`--codec snappy`).
   - Zstd level 3 is compared with Zstd level 3: `--codec zstd:3` for `iqleb`, `COMPRESSION zstd, COMPRESSION_LEVEL 3` for DuckDB, `compression='zstd', compression_level=3` for Polars and PyArrow.
   - Bare `--codec zstd` is a workload of its own. `DEFAULT_ZSTD_LEVEL` in `core/src/format/codec.rs` is 3. Level 22 gives the smallest output, but it is about 34–43x slower than Snappy, and level 3 took 1.06 to 1.22 times as long as Snappy. [Bare zstd against the default codec](../../../bench/README.md#bare-zstd-against-the-default-codec) has the input and the figures; `bench/benches/zstd_default.rs` guards the default. Comparisons between tools still pass `--codec zstd:3`, so a change of the default cannot change them silently.
3. An explicit thread policy. Results are always labeled with `threads_mode`, and one speedup ratio never mixes the two modes. `cargo xtask bench run` measures both modes by default; `--threads single` or `--threads default` limits the run to one.
   - `threads_mode: "single"`: `iqleb` runs with `-j 1` and the [environment variables](../../reference/cli/execution-and-planning.md#environment-variables) `IQLEB_CPU_BUDGET=1`, `IQLEB_PARQUET_JOBS=1` and `IQLEB_TEXT_PARALLEL_JOBS=1`. Every other tool runs with its own single-thread control, see the [tool matrix](#open-source-baseline-tool-matrix).
   - `threads_mode: "default"`: each tool uses its own default concurrency on the logical CPUs of the host.
4. Interleaved rounds. The runner executes `round 1: tool_1, tool_2, ...; round 2: tool_1, tool_2, ...`, not all iterations of one tool before the next. Thermal throttling, frequency drift and background noise of the host then affect all tools alike.
5. Verbatim provenance. The version string of every tool and the full argument array of every workload (`command: [...]`) are written to `benchmark-results.v1.json`. `iqleb convert` runs with `--json`, which turns off the thread of the `indicatif` progress spinner (`spinner` in `cli/src/single.rs`); the recorded `command` shows it.
6. No network. All runs use local files under `target/bench-corpus/real-scale-v1/`.
7. Explicit `SKIP` for missing tools. A tool that is not installed is recorded in `tools` with `status: "unavailable"` and a concrete `skip_reason`, and its workloads with `status: "skip"`, as the [independent readers](../independent-readers.md#running-it) do. It is never omitted silently, never gets invented numbers and never fails a run.
8. Disclosure of other tools' advantages. A published report must show every workload where another tool is faster or uses less memory. It must also explain semantic differences, for example the vectorized, multi-threaded in-memory engines of DuckDB and Polars against the bounded-memory streaming of Iqleb, different type inference, or the full spreadsheet layout evaluation of LibreOffice against SAX streaming.

## Open-source baseline tool matrix

The runner looks for programs on `PATH`, and for Python packages in `/opt/bench-venv/bin/python3`, `python3` and `python`, in this order. The version of a Python package is read with `importlib.metadata`.

`imagemagick`, `pandoc`, `tar_zstd` and `sevenz` belong to the groups that are not implemented yet. The runner does not look for them and records them as `unavailable`.

| Tool ID | Tool | Found as | Version | Single-thread control (`threads_mode: "single"`) | Default-thread control (`threads_mode: "default"`) | `SKIP` when |
|---|---|---|---|---|---|---|
| `iqleb` | Iqleb CLI, the program under test | `target/release/iqleb` or `--bin <path>` | `iqleb --version` | `-j 1`, `IQLEB_CPU_BUDGET=1`, `IQLEB_PARQUET_JOBS=1`, `IQLEB_TEXT_PARALLEL_JOBS=1` | Thread overrides unset | Never; a missing program is a hard error |
| `duckdb` | DuckDB CLI | `duckdb` | `duckdb --version` | `PRAGMA threads=1;` | DuckDB default | The program is absent. SQLite input also needs the installed `sqlite` extension, because the run stays offline |
| `polars` | Polars (Python) | `polars` package | Package version | `POLARS_MAX_THREADS=1` | `POLARS_MAX_THREADS` unset | `polars` is not importable |
| `pandas_pyarrow` | pandas and PyArrow (Python) | `pandas` and `pyarrow` packages | Both package versions | `OMP_NUM_THREADS=1`, `pyarrow.set_cpu_count(1)`, `pyarrow.set_io_thread_count(1)` | PyArrow default thread pool | `pandas` or `pyarrow` is not importable |
| `qsv` | qsv | `qsv` | `qsv --version` | `-j 1`, `RAYON_NUM_THREADS=1` | qsv default | The program is absent |
| `miller` | Miller | `mlr` | `mlr --version` | Single-threaded by design | Single-threaded by design | The program is absent |
| `libreoffice` | LibreOffice headless | `soffice` | `soffice --version` | `MAX_CONCURRENCY=1` (best effort; one document, headless) | Default headless | The program is absent |
| `python_calamine` | `python-calamine` with `pyarrow` | `python_calamine` and `pyarrow` packages | Both package versions | `RAYON_NUM_THREADS=1`; for Parquet output also `pyarrow.set_cpu_count(1)` and `pyarrow.set_io_thread_count(1)` | Default | `python-calamine` or `pyarrow` is not importable |
| `python_openpyxl` | `openpyxl` with `pyarrow` | `openpyxl` and `pyarrow` packages | Both package versions | Single-threaded Python (`read_only=True`); the PyArrow controls for Parquet output | Single-threaded Python; PyArrow default for Parquet output | `openpyxl` or `pyarrow` is not importable |
| `imagemagick` | ImageMagick | `magick` (IM 7) or `convert` (IM 6) | `magick --version` or `convert --version` | `-limit thread 1` (`MAGICK_THREAD_LIMIT=1`) | Default OpenMP threads | Neither program is found |
| `pandoc` | Pandoc | `pandoc` | `pandoc --version` | Single-threaded (`+RTS -N1 -RTS` with a threaded RTS) | Default | The program is absent |
| `tar_zstd` | `tar` and `zstd`, with `unzip` and `zip` for the ZIP steps | `tar`, `zstd`, `unzip`, `zip` | `tar --version`, `zstd --version` | `zstd -T1` | Multi-threaded (`zstd -T0` where supported) | A required program is absent |
| `sevenz` | 7-Zip (`p7zip` or 7-Zip) | `7z` | `7z i` | `7z -mmt=1` | Multi-threaded | The program is absent |

Routes that each tool can cover. The workload tables say which of them are measured.

| Tool ID | Routes |
|---|---|
| `iqleb` | All supported routes of Groups 1–4 |
| `duckdb` | CSV, `.csv.gz`, JSON, JSONL, `.jsonl.zst`, SQLite and Parquet to Parquet, CSV and JSONL |
| `polars` | CSV, `.csv.gz`, JSON, JSONL, `.jsonl.zst`, Parquet and Arrow IPC to Parquet, CSV, JSONL and Arrow IPC |
| `pandas_pyarrow` | CSV, `.csv.gz`, JSON, JSONL, `.jsonl.zst`, Parquet and Arrow IPC; cold start; the baseline of the bounded-memory stress runs |
| `qsv` | CSV to JSONL; CSV and Parquet inspection where the build of `qsv` has the subcommands |
| `miller` | CSV to and from JSON and JSONL |
| `libreoffice` | XLSX to CSV; cold-start latency |
| `python_calamine`, `python_openpyxl` | XLSX to Parquet and CSV |
| `imagemagick` | 4K PNG to WebP and JPEG; several images or a multi-page TIFF to PDF |
| `pandoc` | Markdown to DOCX, HTML and EPUB; DOCX to Markdown; HTML to Markdown |
| `tar_zstd` | Repacking 100 MiB between ZIP and TAR.ZST |
| `sevenz` | Repacking 100 MiB between ZIP and 7Z |

A `qsv` build without the subcommand of a workload is not skipped: its run is recorded as `failed`.

## Workload matrix and out-of-band semantic validation

### Excluded routes

Every benchmark route must be registered in `core-formats/src/matrix.rs`. These routes are excluded because Iqleb does not support them:

- YAML, TOML and SQLite output. SQLite, Avro and ORC are read-only inputs ([tabular formats](../../reference/formats/tabular.md#supported-formats)).
- AVIF and HEIC ([unsupported pictures](../../reference/formats/unsupported-and-beta.md#images-and-pictures)), and EXR, HDR and DDS, which are not registered formats.
- Documents to PDF ([document formats](../../reference/formats/documents.md#supported-formats--conversion-directions), [decision](../../architecture/decisions/markdown-pdf-decision.md#decision)). Iqleb writes PDF from [images](../../reference/formats/images/decoders-and-beta-formats.md#images-to-pdf), with `--combine` for several of them, from comic archives, and as beta routes from tables and presentations, but it does not lay out general documents.

### Group 1: tabular, columnar, and compressed workloads

`iqleb_bench_corpus validate --format <format>` checks every output outside the timing and without the `iqleb` program. It decodes the whole file and requires the exact `rows` and `columns` of `manifest.json` (`12` columns, except for SQLite), the expected column names and no lost values. Except in CSV, it also checks the kind of each column; [bench/README.md](../../../bench/README.md#cross-tool-runner) lists the differences it allows. For Parquet, the codec in the file metadata must be the one the workload asks for.

| Workload ID | Route and options | Fixture ID | Baseline tools | Details of the check |
|---|---|---|---|---|
| `csv_to_parquet_snappy` | `CSV -> Parquet` (`--codec snappy`) | `csv_mixed` | `duckdb`, `polars`, `pandas_pyarrow` | `parquet`; Snappy |
| `csv_to_parquet_zstd3` | `CSV -> Parquet` (`--codec zstd:3`) | `csv_mixed` | `duckdb`, `polars`, `pandas_pyarrow` | `parquet`; Zstd |
| `csv_to_parquet_zstd_bare` | `CSV -> Parquet` (bare `--codec zstd`) | `csv_mixed` | `iqleb` (compared with its own Snappy run) | `parquet`; Zstd; also requires `output_bytes < snappy_output_bytes` |
| `csv_gz_to_parquet_snappy` | `.csv.gz -> Parquet` (`--codec snappy`, [transparent compression](../../reference/formats/tabular/compression.md#transparent-compression)) | `csv_mixed_gz` | `duckdb`, `polars`, `pandas_pyarrow` | `parquet`; Snappy; same rows as the uncompressed `csv_mixed` |
| `jsonl_zst_to_parquet_snappy` | `.jsonl.zst -> Parquet` (`--codec snappy`) | `jsonl_mixed_zst` | `duckdb`, `polars`, `pandas_pyarrow` | `parquet`; Snappy; same rows as `jsonl_mixed` |
| `json_to_parquet_snappy` | `JSON array -> Parquet` (`--codec snappy`) | `json_array` | `duckdb`, `polars`, `pandas_pyarrow` | `parquet`; Snappy |
| `jsonl_to_parquet_snappy` | `JSONL -> Parquet` (`--codec snappy`) | `jsonl_mixed` | `duckdb`, `polars`, `pandas_pyarrow` | `parquet`; Snappy |
| `xlsx_to_parquet_snappy` | `XLSX -> Parquet` (`--codec snappy`, shared-string table) | `xlsx_shared_strings` | `python_calamine`, `python_openpyxl` | `parquet`; Snappy; `100,000` rows at `standard`; the shared strings must resolve to values |
| `xlsx_to_csv` | `XLSX -> CSV` | `xlsx_shared_strings` | `libreoffice`, `python_calamine`, `python_openpyxl` | `csv`; header of `12` columns; `100,000` data rows at `standard` |
| `sqlite_all_to_parquet_snappy` | `SQLite (--table all) -> Parquet` (`--codec snappy`) | `sqlite_multitable` | `duckdb` (one export per table) | `parquet` on each of the 5 output files; Snappy; exactly `5` files; rows and columns of each table as in `expected.table_columns`, which add up to `1,000,000` rows at `standard` |
| `parquet_snappy_to_csv` | `Parquet (Snappy) -> CSV` | `parquet_snappy` | `duckdb`, `polars`, `pandas_pyarrow` | `csv` |
| `parquet_zstd_to_jsonl` | `Parquet (Zstd) -> JSONL` | `parquet_zstd` | `duckdb`, `polars`, `pandas_pyarrow` | `jsonl`; parses every line |
| `parquet_to_arrow` | `Parquet -> Arrow IPC` | `parquet_snappy` | `polars`, `pandas_pyarrow` | `arrow`; reads all record batches |
| `arrow_to_parquet_snappy` | `Arrow IPC -> Parquet` (`--codec snappy`) | `arrow_ipc` | `polars`, `pandas_pyarrow` | `parquet`; Snappy |
| `csv_to_jsonl` | `CSV -> JSONL` | `csv_mixed` | `duckdb`, `polars`, `qsv`, `miller` | `jsonl`; parses every line |
| `avro_to_parquet_snappy` | `Avro -> Parquet` (`--codec snappy`) | `avro_mixed` ([optional](#optional-fixtures)) | `polars`, `pandas_pyarrow` | `parquet`; Snappy; `skip` while the fixture is not in `manifest.json` |
| `orc_to_parquet_snappy` | `ORC -> Parquet` (`--codec snappy`) | `orc_mixed` ([optional](#optional-fixtures)) | `polars`, `pandas_pyarrow` | `parquet`; Snappy; `skip` while the fixture is not in `manifest.json` |

### Group 2: cold-start latency and binary/install footprint

These workloads are specified and not implemented yet.

| Workload / artifact ID | Command or artifact | Fixture ID | Baselines | Out-of-band semantic validation / verification check |
|---|---|---|---|---|
| `cold_version` | `iqleb --version` | none | `duckdb` (`duckdb --version`), `pandas_pyarrow` (`python3 -c "import pandas, pyarrow"`), `libreoffice` (`soffice --version`) | Exit `0` and standard output contains a non-empty semantic version token. |
| `cold_formats_json` | `iqleb formats --json` | none | none (`iqleb` startup baseline) | Exit `0`, standard output parses as valid JSON with `schemaVersion == 1` and non-empty `formats` array. |
| `cold_inspect_csv` | `iqleb inspect --json` | `small_csv_cold` | `duckdb` (schema describe), `pandas_pyarrow` (`pandas.read_csv`) | Exit `0`, valid JSON with exact column count and row count matching `manifest.json`. |
| `cold_inspect_parquet` | `iqleb inspect --json` | `small_parquet_cold` | `duckdb`, `pandas_pyarrow` (`pyarrow.parquet.read_metadata`) | Exit `0`, valid JSON with `statsScope.source == "metadata"` and exact `rowCount` / `columns.len()`. |
| `cold_inspect_xlsx` | `iqleb inspect --json` | `small_xlsx_cold` | `python_calamine`, `python_openpyxl` | Exit `0`, valid JSON with exact `columns.len()` and `rowCount`. |
| `cold_csv_to_parquet` | 10 KiB `CSV -> Parquet` (`--codec snappy`) | `small_csv_cold` | `duckdb`, `polars`, `pandas_pyarrow` | `iqleb_bench_corpus validate --format parquet` confirms exact `rows` and `columns`. |
| `cold_png_to_webp` | 100 KiB `PNG -> WebP` | `small_png_cold` | `imagemagick` | `image` crate decodes output WebP and asserts exact `width x height` matching `manifest.json`. |
| `footprint_iqleb_cli` | Stripped release `target/release/iqleb` | none | Standalone programs and runtime stacks (`duckdb`, `polars`, `pandas_pyarrow`, `libreoffice`, `imagemagick`, `pandoc`, `tar_zstd`, `sevenz`) | Exact byte count verified on disk (`fs::metadata` / directory walk / package query) with verbatim `measurement_method`; packages that are not built (desktop bundles, OCI image) marked `status: "unavailable"`. |

### Group 3: secondary format families

These workloads are specified and not implemented yet. Each check runs outside the timing and compares the output with the `expected` object of the fixture in `manifest.json`.

The WebP and JPEG checks open every output file with an independent `image` decoder. An archive check reads every entry with an independent reader and compares the exact entry count, relative paths, uncompressed sizes and SHA-256 digests with `expected.archive_entries`.

| Workload ID | Family | Route | Fixture ID | Baseline tools | Details of the check |
|---|---|---|---|---|---|
| `image_4k_png_to_webp` | `image` | Batch 4K `PNG -> WebP` | `images_4k_batch` | `imagemagick` | Exact number of `.webp` files, `expected.files.len()` (`20` at `standard`), and exact `width x height` of each against `expected.files` (`3840x2160` at `standard`) |
| `image_4k_png_to_jpeg` | `image` | Batch 4K `PNG -> JPEG` (`--quality 85`) | `images_4k_batch` | `imagemagick` | Exact number of `.jpg` files, `expected.files.len()`, and exact `width x height` of each against `expected.files` |
| `image_combine_to_pdf` | `image` | Several images with `--combine -> PDF` ([images to PDF](../../reference/formats/images/decoders-and-beta-formats.md#images-to-pdf)) | `images_4k_batch` | `imagemagick` | `%PDF-` header, `%%EOF` trailer and a PDF `/Type /Page` count equal to `expected.files.len()` (`expected.entries`) |
| `tiff_multipage_to_pdf` | `image` | Multi-page `TIFF -> PDF` | `tiff_multipage` | `imagemagick` | Valid PDF header and trailer, and a page count equal to `expected.pages` |
| `doc_md_to_docx` | `document` | `Markdown -> DOCX` | `doc_markdown` | `pandoc` | Opens the output ZIP; `[Content_Types].xml` and well-formed `word/document.xml`; all section heading markers (`expected.entries`) |
| `doc_md_to_html` | `document` | `Markdown -> HTML` | `doc_markdown` | `pandoc` | Parses the UTF-8 HTML; heading elements and section markers match `expected.entries` |
| `doc_md_to_epub` | `document` | `Markdown -> EPUB` | `doc_markdown` | `pandoc` | Opens the output ZIP; uncompressed `mimetype` (`application/epub+zip`), `META-INF/container.xml`, OPF spine entries and the section markers (`expected.entries`) |
| `doc_docx_to_md` | `document` | `DOCX -> Markdown` | `doc_docx` | `pandoc` | Reads the UTF-8 Markdown; number of heading or section markers equal to `expected.entries` |
| `doc_html_to_md` | `document` | `HTML -> Markdown` | `doc_html` | `pandoc` | Reads the UTF-8 Markdown; number of heading or section markers equal to `expected.entries` |
| `archive_zip_to_tar_zst` | `archive` | `100 MiB ZIP -> TAR.ZST` ([TAR filters](../../reference/formats/archives/formats-and-routes.md#zstandard-xz-bzip2-and-lz4-tar-filters-and-archives-of-one-file)) | `archive_zip` | `tar_zstd` | Zstd and TAR reader |
| `archive_tar_zst_to_zip` | `archive` | `100 MiB TAR.ZST -> ZIP` | `archive_tar_zst` | `tar_zstd` | ZIP reader, which also verifies CRC-32 |
| `archive_zip_to_7z` | `archive` | `100 MiB ZIP -> 7Z` ([7z](../../reference/formats/archives/formats-and-routes.md#7z)) | `archive_zip` | `sevenz` | `7z t` or an independent extractor |
| `archive_7z_to_zip` | `archive` | `100 MiB 7Z -> ZIP` | `archive_7z` | `sevenz` | ZIP reader, which also verifies CRC-32; `skip` when [`archive_7z`](#optional-fixtures) was not generated |

### Group 4: bounded-memory multi-GB streaming stress and cancellation

The stress suite measures whether Iqleb streams within its memory budget on multi-GB inputs (`--tier large`, 2 GB+) and on a 1M-row workbook, and whether a [canceled conversion](../../architecture/conversion-cancellation.md#what-cancellation-guarantees) cleans up. For the smallest budgets, see [Small memory budgets](../resource-pools/6-small-memory-budgets.md#small-memory-budgets).

#### Conversions within a memory budget

Each conversion runs once with `IQLEB_MEMORY_BUDGET_MB=256` and once with `512` (`--budgets`). The metrics are the OS peak RSS, the sustained MiB/s, the peak temporary disk bytes and the exit code.

The peak temporary disk bytes are sampled every 50 ms, so a short conversion can read 0. A sample adds the sizes of all files in the temporary directory of the run (`TMPDIR`, `TMP` and `TEMP`) and of the staging files in the output directory, which include the hidden output file while it grows.

A run passes with exit `0`, a peak RSS that is not above the budget, no temporary file left behind, and an output that passes the [Group 1 check](#group-1-tabular-columnar-and-compressed-workloads) for its format.

| Scenario ID | Fixture ID | Route |
|---|---|---|
| `stress_csv_to_parquet` | `csv_mixed` | 2 GB+ `CSV -> Parquet` (`--codec snappy`) |
| `stress_csv_gz_to_parquet` | `csv_mixed_gz` | 2 GB+ `.csv.gz -> Parquet` (`--codec snappy`) |
| `stress_jsonl_zst_to_parquet` | `jsonl_mixed_zst` | 2 GB+ `.jsonl.zst -> Parquet` (`--codec snappy`) |
| `stress_parquet_to_csv` | `parquet_snappy` | 2 GB+ `Parquet -> CSV` |
| `stress_parquet_to_jsonl` | `parquet_zstd` | 2 GB+ `Parquet -> JSONL` |
| `stress_parquet_to_arrow` | `parquet_snappy` | 2 GB+ `Parquet -> Arrow IPC` |
| `stress_xlsx_to_parquet` | `xlsx_shared_strings` | 1M-row (`1,000,000 x 12`) `XLSX -> Parquet` (`--codec snappy`, shared-string table) |

The sizes are those of `--tier large`. Smaller tiers only show that the command works.

#### Refusals, caps and cancellation

All these scenarios convert `csv_mixed`.

The ID `stress_csv_to_parquet` also names a run of the table above. In the results, `cgroup_limit_mb` tells them apart: it is `512` for the run under the cap and `null` for the runs without one.

| Scenario ID | Run | Limit | Result |
|---|---|---|---|
| `stress_budget_floor_refusal` | `CSV -> Parquet` at `IQLEB_MEMORY_BUDGET_MB=255` and `CSV -> JSONL` at `127` | 1 MiB below the `ResourceArbiter` floor: 256 MiB for Parquet, 128 MiB for other outputs | Must exit `1` before reading data, with a `needs-memory` refusal that names the required MiB, and write no output or temporary file |
| `stress_csv_to_parquet` | `CSV -> Parquet` with a budget of 256 MiB under a memory cap | 512 MiB without swap, in a `systemd-run --user --scope` unit | Must pass the output check and leave no temporary file. `skip` unless the host is Linux with a systemd user session that enforces the cap |
| `stress_baseline_pandas_512m` | `pandas_pyarrow` converts `CSV -> Parquet` | The same cap | Records the observed outcome: `ok` with the output check, or `oom` (`MemoryError`, exit `137` or signal 9), and the peak RSS. `skip` without `pandas_pyarrow` or the cap |
| `stress_docker_cgroup_512m` | `CSV -> Parquet` with a budget of 256 MiB in a container (`--docker`) | `docker run --rm --memory=512m --memory-swap=512m --network none` | Must pass the output check. Records the cgroup peak, which includes cached file pages. `skip` when the host is not Linux, the Docker daemon is unavailable or the image `debian:stable-slim` is not present locally |
| `stress_ulimit_probe` | `CSV -> Parquet` with a budget of 256 MiB (`--ulimit-probe`, Linux) | An address-space limit, the one that `prlimit --as=...` sets, from 256 to 8192 MiB in steps of 128 MiB | Records the smallest limit that converts, and `overhead_bytes`, its difference to the peak RSS. Never fails the run |
| `stress_sigint_cancel` | `iqleb convert` with a budget of 512 MiB, interrupted with `SIGINT` (`Ctrl+Break` on Windows) as soon as a temporary file holds data | - | Must exit `130` ([exit codes](../../reference/cli/execution-and-planning.md#exit-codes)) and leave no file: no `.*.iqleb-tmp`, no `iqleb-stdin-*` and no partial output in the output directory or `TMPDIR`. Records `cancel_latency_ms` (from the signal to the end of the process), `exit_code` and `leftover_temp_files`. `skip` when the conversion ends before it can be interrupted |

The address-space probe exists because virtual memory exceeds resident memory: by default glibc reserves a 64 MiB arena for each thread. Under an address-space limit, Iqleb tells glibc to use one arena. The probe shows how the measured overhead compares with `ADDRESS_SPACE_OVERHEAD_BYTES = 256 MiB`, the allowance that admission uses.

#### What the cancellation test does not cover

The test covers a cooperative interrupt of a streaming tabular conversion. The [cancellation contract](../../architecture/conversion-cancellation.md#what-it-does-not-guarantee) has these boundaries:

- Cooperative cancellation runs on `SIGINT`, `SIGTERM` and `SIGHUP` (Unix) and on `Ctrl+C` and `Ctrl+Break` (Windows).
- `SIGKILL` runs no `Drop` handlers and can leave staging files behind.
- A second interrupt ends the program at once and removes the staging files that Iqleb has registered (`ClaimedFile`). The private temporary staging directories of DOCX and PDF conversions are not registered, so a second interrupt or `SIGKILL` can leave them behind. After a single interrupt, the conversion removes its directory when it stops.

## Implementation

- `xtask/src/bench/corpus.rs` writes and checks the manifest; `bench/src/real_scale/` holds the generator and the validator.
- `xtask/src/bench/runner.rs`, `workloads.rs` and `tools.rs` hold the Group 1 runs, and `stress.rs` holds Group 4.
- `spawn::measure` in `xtask/src/hostile_replay/spawn.rs` starts the programs and reads the peak memory.
- The test `the_workloads_are_the_rows_of_the_specification` in `xtask/src/bench/tests/rules.rs` reads the Group 1 table of this page and compares it with the workloads in the code.
