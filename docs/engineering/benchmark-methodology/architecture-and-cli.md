# Benchmark architecture and CLI contract

This page describes what the real-scale benchmark suite is for, how it is built, and the contract of its `cargo xtask bench` commands. It is part of the [end-to-end CLI benchmark methodology](../benchmark-methodology.md).

## Scope and differentiation from existing harnesses

Iqleb has three separate surfaces for performance and test data. The real-scale CLI suite complements the other two and does not replace them.

| | `iqleb-bench` Criterion micro-benchmarks | `tools/mockdata` test datasets | Real-scale CLI suite |
|---|---|---|---|
| Entry point | `cargo bench -p iqleb-bench` ([bench/README.md](../../../bench/README.md#the-corpus), [conversion-baselines.md](../conversion-baselines.md#sections)) | Python / `uv` command line ([mock-data.md](../mock-data.md#why-this-and-bench-both-exist)) | `cargo xtask bench <subcommand>` |
| Files | `target/bench-corpus/v2/` and `target/bench-corpus/scratch/resource-pools-v1/` | `data/test_datasets/` (gitignored) | `target/bench-corpus/real-scale-v1/<tier>/` (separate, gitignored) |
| What runs | In-process Rust library calls (`iqleb_core::convert`, `inspect`) | External dataset generator | The compiled release `iqleb` binary as a black-box child process, beside open-source command-line baselines |
| Memory it sees | Rust `GlobalAlloc` counter only, which omits native C allocators ([2-measurement-method.md](../conversion-baselines/2-measurement-method.md#measurement-method)) | Not a benchmark runner | Peak memory of the process as the operating system reports it: Rust heap, managed runtimes, and native C allocators (`zstd`, bundled `libsqlite3`, `liblzma`, libc arenas) |
| Primary role | Fine-grained profiling of adapters and phases, allocation tracking, and `bench/benches/zstd_default.rs` | Format QA fixtures, seeded defect corpora, and financial decimal datasets | Reproducible end-to-end CLI performance, bounded-memory stress tests, and regression checks between two builds or releases |

The operating system's figure comes from `wait4` on Linux and macOS. On Windows it is the peak working set, or the peak commit of the largest process in the Job Object when the tool does its work in a child process.

The suite keeps these constraints:

- Iqleb's own harness needs no Python environment ([mock-data.md](../mock-data.md#why-this-and-bench-both-exist)). Corpus generation, `iqleb` benchmarks, validators, stress checks and regression gates are Rust programs. The Python packages (`pandas`, `pyarrow`, `polars`, `python-calamine`, `openpyxl`) are optional baseline competitors that report `SKIP` when absent.
- The corpus is written only under `target/bench-corpus/real-scale-v1/<tier>/` by default, so it never collides with Criterion's `target/bench-corpus/v2/` ([3-reproduction-protocol.md](../conversion-baselines/3-reproduction-protocol.md#reproduction-protocol)).
- Throughput is measured against the source input bytes, `input_bytes / (1_048_576.0 * wall_seconds)`, as in [bench/README.md](../../../bench/README.md#the-groups).

### Explicit non-claims

- No universal speedup. A measurement holds for the recorded git commit, release build flags, corpus manifest SHA-256, host hardware, OS kernel, filesystem and installed competitor versions.
- No claim for a platform that was not exercised. Results measured on Linux say nothing about performance, peak RSS or binary footprint on Windows or macOS. Every published report must state which operating systems were not exercised.
- No relaxation of the offline boundary. Corpus generation, benchmark execution, semantic validation and stress runs use no network and never download remote fixtures or packages.
- No data-editing benchmarks. Workloads only convert or inspect files within the supported format families ([product-boundaries.md](../../architecture/product-boundaries.md#format-families-and-fidelity)).

## Architecture and options analysis

### Chosen architecture: Rust without manifest changes

The suite has two parts:

- `cargo xtask bench <subcommand>` is the orchestrator, in `xtask/src/bench/`.
- `iqleb_bench_corpus` is a helper binary in `bench/src/bin/`, which Cargo `autobins` discovers inside `iqleb-bench`. It generates and validates tabular and columnar files.

Both use only what the two crates already depend on, so the design needs no edit to any `Cargo.toml` or to `Cargo.lock` and no new crate ([dependency-policy.md](../dependency-policy.md#choosing-a-dependency)).

Generated corpora live under the gitignored `target/bench-corpus/real-scale-v1/` and result files under the gitignored `target/bench-results/`. Neither is ever committed.

### Rejected alternatives

| Alternative | Why rejected |
|---|---|
| Node.js or Python harness scripts | Iqleb's own benchmark harness must not require Python ([mock-data.md](../mock-data.md#why-this-and-bench-both-exist)). Any `*.test.mjs` test file forces an edit of the shared file `.github/workflows/ci.yml`, as `xtask/src/preflight/node_suites_tests.rs` checks. Node.js has no native `wait4` or Win32 Job Object call for peak RSS when `/usr/bin/time` is unavailable, and no native encoders or validators for Parquet, Arrow IPC, SQLite and shared-string XLSX. |
| One binary inside `bench/` with added dependencies | Adding `clap`, `serde_json`, `sha2`, `image` or archive crates to `bench/Cargo.toml` changes `Cargo.lock`, triggers `cargo-deny` and the check of the third-party notices, risks failures of the [`other-platform` check](../../ci/local-preflight.md#the-other-platform-check) of the local preflight on a host without a cross-compilation toolchain, and forces full workspace test runs on every harness change. |
| `xtask` alone, without an `iqleb-bench` helper | `xtask/Cargo.toml` does not depend on `arrow`, `parquet`, `rusqlite` or `rust_xlsxwriter`. Generating or validating Parquet, Arrow IPC, SQLite and shared-string XLSX files inside `xtask` alone would either duplicate format encoders from scratch or rely in a circle on the `iqleb` binary under test to generate and validate its own data. |

## Single-command UX and interface contracts

Development, the refresh of a release baseline and manual CI runs all use the same entry point, `cargo xtask bench <subcommand>`.

| Part | State |
|---|---|
| `generate`, `run`, `stress`, `render` | Available. `run` accepts the groups `all` and `tabular`. |
| Groups `cold-start`, `footprint` and `secondary` of `run` | Specified here, not built yet. `run` refuses them with exit `2`. |
| `check` and `compare` | Specified here, not built yet. `cargo xtask bench` refuses them as unknown subcommands with exit `2`. |

The full contract, including the parts that are not built yet:

```sh
cargo xtask bench generate [--tier smoke|standard|large] [--corpus-dir <path>] [--force]

cargo xtask bench run [--tier smoke|standard|large] \
  [--group all|tabular|cold-start|footprint|secondary] \
  [--threads single|default|both] [--iterations <N>] [--warmup <N>] \
  [--cold-cache] [--bin <path>] [--tools <csv>] [--corpus-dir <path>] \
  [--output <path>] [--markdown <path>]

cargo xtask bench stress [--tier smoke|standard|large] [--budgets 256,512] \
  [--bin <path>] [--docker] [--ulimit-probe] [--corpus-dir <path>] \
  [--output <path>] [--markdown <path>]

cargo xtask bench check [--tier smoke] --base-bin <path> --head-bin <path> \
  [--max-slowdown-pct <f64>] [--min-slowdown-ms <f64>] \
  [--max-rss-ratio <f64>] [--enforce-bare-zstd-guard] [--corpus-dir <path>]

cargo xtask bench render --input <json> [--output <md>]

cargo xtask bench compare --base <json> --head <json> \
  [--max-slowdown-pct <f64>] [--min-slowdown-ms <f64>] [--max-rss-ratio <f64>] \
  [--write-baseline <json>]
```

### Defaults

These defaults apply to `generate`, `run` and `stress`, where the command has the option:

| Option | Default |
|---|---|
| `--tier` | `smoke` |
| `--group` | `all`, which today runs the same workloads as `tabular` |
| `--threads` | `both` |
| `--iterations`, `--warmup` | By tier, see [Wall-clock duration and cache protocol](corpus-and-workloads.md#wall-clock-duration-and-cache-protocol) |
| `--tools` | Every tool of the selected group that is installed. `iqleb` always runs, also when the list leaves it out. |
| `--bin` | The release `iqleb` of the checkout, which the command builds first |
| `--budgets` | `256,512`, in MiB. A value below `256` is a usage error. |
| `--corpus-dir` | `target/bench-corpus/real-scale-v1/` |
| `--output` | `target/bench-results/run-<tier>.v1.json` for `run`, `target/bench-results/stress-<tier>.v1.json` for `stress` |
| `--markdown` | No Markdown file |

A plain `cargo xtask bench run` therefore measures the tabular workloads on the smoke tier, with one thread and with the default threads of each tool. `render` writes to standard output without `--output`. The limits of `check` have their defaults in [Thresholds](schema-and-gates.md#thresholds), and `compare` uses the same limits.

### Exit-code semantics

Exit `1` is a failure and exit `2` a usage error. A usage error is an unknown subcommand or option, a missing value or required option, or a value that the option does not accept.

#### `generate`

- Exit `0`: every fixture was generated, or the cached corpus matched its manifest. `manifest.json` is written atomically, and its path is printed. A cached fixture whose size or SHA-256 differs from the manifest is not an error: the corpus is generated again.
- Exit `1`: an I/O failure, a failed build or run of the helper, or helper metadata with another generator version, seed, tier or fixture list than expected.

#### `run`

- Exit `0`: every executed workload succeeded and passed semantic validation outside the timing. The JSON file, and the Markdown file when asked for, are written. An unavailable baseline tool is recorded as `SKIP` and never fails the run.
- Exit `1`: an executed tool crashed, exited unexpectedly, produced corrupt or truncated output, or failed semantic validation (`status: "validation_failed"`).

#### `stress`

- Exit `0`: every `iqleb` scenario passed or was recorded as `SKIP`.
  - A budgeted streaming conversion stayed within its constraints and passed semantic validation.
  - A conversion interrupted with SIGINT exited `130` and left no `.*.iqleb-tmp`, `iqleb-stdin-*` or partial output file. A conversion that ends before it can be interrupted is a `SKIP`.
  - The findings of the address-space probe (`--ulimit-probe`) and the outcome of the `pandas` baseline are recorded as they are and never decide the exit code.
- Exit `1`, for any of these:
  - `iqleb` failed or ran out of memory within an admitted budget, or its peak memory went above the budget
  - an output failed semantic validation
  - a budget 1 MiB below the floor was not refused with exit `1` and `needs-memory`, or the refusal left a file
  - a canceled conversion did not exit `130`
  - a temporary or partial file stayed on disk

The floor is the lowest memory budget that Iqleb admits for a conversion: 256 MiB for Parquet output and 128 MiB for other outputs. Only small delimited text files have a lower one, see [Small memory budgets](../resource-pools/6-small-memory-budgets.md#small-memory-budgets). The suite tests the refusal itself, at 255 and 127 MiB, whatever `--budgets` says. See [Refusals, caps and cancellation](corpus-and-workloads.md#refusals-caps-and-cancellation).

#### `render`

- Exit `0`: the `benchmark-results.v1.json` input was parsed and rendered deterministically to standard output or `--output`.
- Exit `1`: another schema version, a file that does not match the schema, malformed JSON, or a read or write failure.

#### `check` (not built yet)

`check` prints its table to standard output and writes no result file.

- Exit `0`: all smoke workloads passed validation, and none exceeded a slowdown limit (`--max-slowdown-pct`, `--min-slowdown-ms`) or `--max-rss-ratio` in both measurements. With `--enforce-bare-zstd-guard`, the same holds for the bare-`zstd` time ratio.
- Exit `1`, for any of these:
  - a slowdown or peak-RSS limit exceeded in both measurements
  - a semantic validation failure
  - an `output_bytes` that differs between rounds
  - bare `zstd` output that is not smaller than Snappy
  - an enforced bare-`zstd` time ratio exceeded in both measurements
- Exit `2`: a missing binary option.

#### `compare` (not built yet)

- Exit `0`: the `head` results stayed within the slowdown limits (`--max-slowdown-pct`, `--min-slowdown-ms`) and `--max-rss-ratio` of `base` across all matched workloads.
- Exit `1`: any breach of a limit, a `failed` or `validation_failed` row in `head`, or a row that is `ok` in `base` and missing or not `ok` in `head`.
- Exit `2`: missing or invalid input JSON, or files from different hosts, tiers or corpora.

### Internal helper contract (`iqleb_bench_corpus`)

`xtask/src/bench/` builds the helper with `cargo build --release --locked -p iqleb-bench --bin iqleb_bench_corpus` and calls it to generate tabular and columnar files and to validate outputs independently:

```sh
iqleb_bench_corpus generate --tier <smoke|standard|large> --output-dir <dir> [--force]

iqleb_bench_corpus validate \
  --format <parquet|arrow|csv|tsv|json|jsonl|xlsx|sqlite> \
  --path <file> \
  --expected-rows <u64> \
  --expected-cols <u64> \
  [--table-count <u64>]
```

`generate` writes the tabular, columnar, spreadsheet, SQLite and compressed text fixtures into `<dir>` from fixed seeds. It prints JSON metadata (`entries: [...]`) to standard output, which `xtask` turns into `manifest.json`. The fixtures of the secondary families (images, documents and archives) are to be merged into the same manifest; they are not built yet.

`validate` decodes `<file>` independently of `iqleb`, with `parquet`, `arrow`, `rusqlite` and streaming text parsers.

- It checks the exact row count, the exact column count, schema compatibility, and the table count when one is given.
- It exits `0` on an exact match. For any truncation, corruption or mismatch it exits non-zero with a diagnostic message on standard error.
- It reads `parquet`, `arrow`, `csv`, `tsv`, `jsonl` and `sqlite`. It refuses `json` and `xlsx`, which no Group 1 workload writes. Their validators come with the first workload that writes them.

## Implementation

`xtask/Cargo.toml` already holds `serde_json`, `sha2`, `image`, `clap` (optional), `iqleb-formats` and `tempfile` (dev-dependency). The suite builds on these `xtask` modules:

| Module | Role |
|---|---|
| `xtask/src/checksums.rs` | SHA-256 hashing |
| `xtask/src/hostile_replay.rs` | building and locating the CLI binary |
| `xtask/src/hostile_replay/spawn.rs` | peak memory and timeouts of a child process, with raw `extern "C"` `wait4`/`setrlimit` on Unix and a Job Object on Windows |
| `xtask/src/sample_images.rs`, `xtask/src/hostile_replay/archives.rs`, `xtask/src/hostile_replay/documents.rs` | synthetic image, archive and document encoders, for the secondary families that are not built yet |

`bench/Cargo.toml` (`iqleb-bench`) already holds `iqleb-core`, `rusqlite`, `rust_xlsxwriter`, `arrow` and `parquet`, with Cargo `autobins` and `autotests` active by default. The generator and the independent reader-validator therefore compile from `bench/src/real_scale/` and `bench/src/bin/` without a manifest change.
