# Benchmark result schema (`benchmark-results.v1.json`) and regression gates

This page specifies the JSON file that the real-scale benchmark suite writes, how the file is rendered as Markdown, the thresholds of the regression gate, and the baseline workflow of a release. It is part of the [end-to-end CLI benchmark methodology](../benchmark-methodology.md).

The schema, `run`, `stress` and `render` are available. The commands `check` and `compare`, the workflow `bench.yml` and the release steps are specified here and not built yet.

## Versioned result schema (`benchmark-results.v1.json`)

Every `cargo xtask bench run` and `cargo xtask bench stress` writes one self-describing JSON document with `schema_version: "benchmark-results.v1"`.

### Top-level schema specification

All keys are required, and a key that is not in the schema is refused.

| Top-level key | Type | Required contents |
|---|---|---|
| `schema_version` | `string` | Exact literal `"benchmark-results.v1"`. Breaking changes must increment to `v2`. |
| `generated_at_utc` | `string` | RFC 3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`). |
| `git` | `object` | `{ "commit": "<40-hex>", "release_tag": null \| "<tag>", "dirty": <bool> }`. |
| `build` | `object` | `{ "profile": "release", "flags": ["--release", "--locked"], "lto": true, "codegen_units": 1, "strip": true, "rustc": "<rustc --version>" }`. |
| `host` | `object` | `{ "os": "<os>", "kernel": "<kernel>", "arch": "<arch>", "cpu_model": "<model>", "logical_cpus": <u32>, "ram_bytes": <u64>, "filesystem": "<fs>" }`. |
| `corpus` | `object` | `{ "tier": "smoke" \| "standard" \| "large", "manifest_sha256": "<64-hex>", "seed": <u64> }`. |
| `tools` | `object` | One entry for each of the 13 tool IDs. See [Tools](#tools). |
| `workloads` | `array` | Entries of Group 1 and Group 3 only. See [Workload entries](#workload-entries). |
| `cold_start` | `array` | Timed entries of Group 2, which is every ID except `footprint_*`. See [Cold-start entries](#cold-start-entries). |
| `footprint` | `array` | Size entries of Group 2, the `footprint_*` row of the workload matrix. See [Footprint entries](#footprint-entries). |
| `stress` | `array` | Entries of Group 4. See [Stress entries](#stress-entries). |
| `caveats` | `array` | At least one plain-text caveat: open known defects that affect a figure, operating systems that were not exercised, limits of the host on dropping the cache, and advantages of competitors. |

### Tools

`tools` always holds exactly these 13 canonical tool IDs: `iqleb`, `duckdb`, `polars`, `pandas_pyarrow`, `qsv`, `miller`, `libreoffice`, `python_calamine`, `python_openpyxl`, `imagemagick`, `pandoc`, `tar_zstd`, `sevenz`.

Each ID maps to `{ "status": "available" | "unavailable", "version": "<string>" | null, "binary_path": "<path>" | null, "skip_reason": "<string>" | null }`. A tool that `--tools` or the selected `--group` excludes is `"unavailable"`, and its `skip_reason` names the exclusion.

Every `workloads[].tool`, `cold_start[].tool`, `footprint[].tool` and `stress[].tool` MUST resolve 1:1 to a key in `tools`.

### Workload entries

| Key | Contents |
|---|---|
| `id` | Workload ID |
| `group` | `"tabular"` for Group 1, `"secondary"` for Group 3 |
| `family` | `"tabular"` \| `"image"` \| `"document"` \| `"archive"` |
| `fixture_id`, `input_bytes` | The input fixture and its size |
| `tool` | Tool ID |
| `threads_mode` | `"single"` \| `"default"` |
| `cache_mode` | `"warm"` \| `"cold_drop_caches"` \| `"cold_fadvise"` \| `"cold_uncached_copy"`. No command writes the last one; see the [cache protocol](corpus-and-workloads.md#wall-clock-duration-and-cache-protocol). |
| `status` | `"ok"` \| `"skip"` \| `"failed"` \| `"validation_failed"` |
| `command` | Verbatim argv array |
| `samples` | Array of `{ "wall_ms", "throughput_mib_s", "peak_rss_bytes", "output_bytes", "exit_code" }` |
| `summary` | `{ "median_wall_ms", "iqr_wall_ms", "p95_wall_ms", "median_throughput_mib_s", "peak_rss_max_bytes", "peak_rss_median_bytes", "output_bytes" }`, or `null` unless `status` is `"ok"` |
| `validation` | `{ "passed": <bool>, "details": "<string>" }`, or `null` when skipped |
| `notes` | Text |

### Cold-start entries

| Key | Contents |
|---|---|
| `id`, `tool` | Workload ID and tool ID |
| `status` | Same values as `workloads[].status` |
| `command` | Verbatim argv array |
| `samples` | Array of wall-clock durations in milliseconds |
| `median_wall_ms`, `iqr_wall_ms`, `p95_wall_ms` | Numbers, all three `null` when skipped |
| `validation` | As in a workload entry, `null` when skipped |
| `notes` | Text |

### Footprint entries

An entry gives the size of a binary, a package or an installed stack. It has no `id` key: `artifact` and `tool` together identify it, and the `footprint_*` ID of the [workload matrix](corpus-and-workloads.md#group-2-cold-start-latency-and-binaryinstall-footprint) is not stored.

| Key | Contents |
|---|---|
| `artifact`, `tool` | What was measured, and its tool ID |
| `bytes` | `u64` or `null` |
| `measurement_method` | The exact method or command |
| `status` | `"available"` \| `"unavailable"` |
| `notes` | Text |

The OCI image and the desktop installers record `status: "unavailable"` and `bytes: null`, with the exact measurement command, until the artifact exists on the build host.

### Stress entries

An entry gives the result of one bounded-memory or cancellation scenario. A metric that does not apply to the scenario is `null`.

| Key | Contents |
|---|---|
| `id`, `fixture_id`, `tool` | Scenario, fixture and tool ID |
| `status` | The values of `workloads[].status`, plus `"oom"` for a recorded out-of-memory outcome such as `stress_baseline_pandas_512m` |
| `budget_mb`, `cgroup_limit_mb`, `ulimit_as_mb` | The memory budget, the cgroup cap and the address-space cap |
| `peak_rss_bytes`, `overhead_bytes` | Peak memory, and the address space above that peak |
| `sustained_mib_s`, `peak_temp_disk_bytes`, `cancel_latency_ms` | Input throughput, peak temporary disk use, and the time from the signal to the exit |
| `exit_code` | Exit code of the process |
| `leftover_temp_files` | Array of file names |
| `validation` | As in a workload entry |
| `notes` | Text |

The stress suite uses three separate limits:

- `budget_mb` is the budget that `iqleb` gets in `IQLEB_MEMORY_BUDGET_MB`. Each conversion runs once for every value of `--budgets`, on every platform and without a cap from the operating system. The suite compares the peak memory with the budget after the run, and a higher peak fails the entry.
- `cgroup_limit_mb` is a cap that the operating system enforces. It is always 512 MiB and does not depend on `--budgets`. One more conversion by `iqleb`, with a budget of 256 MiB, and the `pandas` baseline run under it in a systemd scope. With `--docker`, a conversion with the same budget also runs in a container with `--memory=512m`. Where the cap is not available, such as off Linux or without a systemd user session, the entry is a `skip`; it never runs uncapped.
- `ulimit_as_mb` is the address-space cap that `--ulimit-probe` sets with `setrlimit`, on Linux only. The address-space overhead is recorded in an entry of its own, so that it is not taken for resident memory.

### Valid `benchmark-results.v1.json` example

The values are illustrative and come from no real host.

```json
{
  "schema_version": "benchmark-results.v1",
  "generated_at_utc": "2026-11-22T01:00:00Z",
  "git": {
    "commit": "0123456789abcdef0123456789abcdef01234567",
    "release_tag": null,
    "dirty": false
  },
  "build": {
    "profile": "release",
    "flags": ["--release", "--locked"],
    "lto": true,
    "codegen_units": 1,
    "strip": true,
    "rustc": "rustc 1.90.0"
  },
  "host": {
    "os": "linux",
    "kernel": "6.8.0",
    "arch": "x86_64",
    "cpu_model": "Example CPU @ 3.00GHz",
    "logical_cpus": 8,
    "ram_bytes": 17179869184,
    "filesystem": "ext4"
  },
  "corpus": {
    "tier": "smoke",
    "manifest_sha256": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
    "seed": 1337000001
  },
  "tools": {
    "iqleb": {
      "status": "available",
      "version": "iqleb 0.1.0",
      "binary_path": "target/release/iqleb",
      "skip_reason": null
    },
    "duckdb": {
      "status": "available",
      "version": "v1.2.0",
      "binary_path": "/usr/bin/duckdb",
      "skip_reason": null
    },
    "polars": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "polars not importable by python3"
    },
    "pandas_pyarrow": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "pandas or pyarrow not importable by python3"
    },
    "qsv": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "qsv binary not found on PATH"
    },
    "miller": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "mlr binary not found on PATH"
    },
    "libreoffice": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "soffice binary not found on PATH"
    },
    "python_calamine": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "python-calamine not importable by python3"
    },
    "python_openpyxl": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "openpyxl not importable by python3"
    },
    "imagemagick": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "excluded by --group tabular"
    },
    "pandoc": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "excluded by --group tabular"
    },
    "tar_zstd": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "excluded by --group tabular"
    },
    "sevenz": {
      "status": "unavailable",
      "version": null,
      "binary_path": null,
      "skip_reason": "excluded by --group tabular"
    }
  },
  "workloads": [
    {
      "id": "csv_to_parquet_snappy",
      "group": "tabular",
      "family": "tabular",
      "fixture_id": "csv_mixed",
      "input_bytes": 612480,
      "tool": "iqleb",
      "threads_mode": "single",
      "cache_mode": "warm",
      "status": "ok",
      "command": [
        "target/release/iqleb",
        "convert",
        "target/bench-corpus/real-scale-v1/smoke/tabular/mixed.csv",
        "-o",
        "target/bench-results/scratch/csv_to_parquet_snappy.parquet",
        "--codec",
        "snappy",
        "-j",
        "1",
        "--json"
      ],
      "samples": [
        {
          "wall_ms": 18.4,
          "throughput_mib_s": 31.7,
          "peak_rss_bytes": 14680064,
          "output_bytes": 241920,
          "exit_code": 0
        },
        {
          "wall_ms": 18.2,
          "throughput_mib_s": 32.1,
          "peak_rss_bytes": 14680064,
          "output_bytes": 241920,
          "exit_code": 0
        },
        {
          "wall_ms": 19.0,
          "throughput_mib_s": 30.7,
          "peak_rss_bytes": 14942208,
          "output_bytes": 241920,
          "exit_code": 0
        }
      ],
      "summary": {
        "median_wall_ms": 18.4,
        "iqr_wall_ms": 0.4,
        "p95_wall_ms": 18.9,
        "median_throughput_mib_s": 31.7,
        "peak_rss_max_bytes": 14942208,
        "peak_rss_median_bytes": 14680064,
        "output_bytes": 241920
      },
      "validation": {
        "passed": true,
        "details": "parquet verified: 5000 rows, 12 columns, codec=SNAPPY"
      },
      "notes": "wait4 ru_maxrss (Linux KiB * 1024)"
    },
    {
      "id": "xlsx_to_csv",
      "group": "tabular",
      "family": "tabular",
      "fixture_id": "xlsx_shared_strings",
      "input_bytes": 142336,
      "tool": "libreoffice",
      "threads_mode": "default",
      "cache_mode": "warm",
      "status": "skip",
      "command": [],
      "samples": [],
      "summary": null,
      "validation": null,
      "notes": "SKIP: soffice binary not found on PATH"
    }
  ],
  "cold_start": [
    {
      "id": "cold_version",
      "tool": "iqleb",
      "status": "ok",
      "command": ["target/release/iqleb", "--version"],
      "samples": [2.1, 2.2, 2.0, 2.3, 2.1],
      "median_wall_ms": 2.1,
      "iqr_wall_ms": 0.1,
      "p95_wall_ms": 2.3,
      "validation": {
        "passed": true,
        "details": "stdout matched semver token"
      },
      "notes": "15 timed iterations after 3 warmups in full run"
    }
  ],
  "footprint": [
    {
      "artifact": "iqleb CLI binary (stripped release)",
      "tool": "iqleb",
      "bytes": 18874368,
      "measurement_method": "fs::metadata(target/release/iqleb).len() after cargo build --release --locked -p iqleb-cli",
      "status": "available",
      "notes": "lto=true, codegen-units=1, strip=true"
    },
    {
      "artifact": "OCI container image",
      "tool": "iqleb",
      "bytes": null,
      "measurement_method": "docker image inspect --format '{{.Size}}' (no image yet)",
      "status": "unavailable",
      "notes": "OCI packaging is not available yet"
    }
  ],
  "stress": [
    {
      "id": "stress_sigint_cancel",
      "fixture_id": "csv_mixed",
      "tool": "iqleb",
      "status": "ok",
      "budget_mb": 512,
      "cgroup_limit_mb": null,
      "ulimit_as_mb": null,
      "peak_rss_bytes": 88080384,
      "overhead_bytes": null,
      "sustained_mib_s": null,
      "peak_temp_disk_bytes": 65536,
      "cancel_latency_ms": 42.5,
      "exit_code": 130,
      "leftover_temp_files": [],
      "validation": {
        "passed": true,
        "details": "exit 130, no file left"
      },
      "notes": "interrupted once a temporary file held data"
    }
  ],
  "caveats": [
    "Sample illustrative document for schema verification; not a published host measurement.",
    "Other operating systems were not exercised.",
    "Bare --codec zstd is level 3; cross-tool Zstd uses explicit --codec zstd:3."
  ]
}
```

### Deterministic Markdown rendering contract (`cargo xtask bench render`)

Rendering the same `benchmark-results.v1.json` file again MUST produce byte-identical Markdown, so that the differences between two releases are clean and auditable.

The sections have a fixed order. A table section without rows says `Not measured in this run.`

1. Provenance (`git`, `build`, `host`, `corpus`)
2. Tool inventory
3. Tabular, columnar and compressed results
4. Cold-start latency
5. Binary and install footprint
6. Secondary format families
7. Bounded-memory stress and cooperative cancellation
8. Caveats and reproduction commands

Rows are sorted, and hash-map iteration order must never reach the rendered output (`BTreeMap` or an explicit sort):

| Entries | Sort key |
|---|---|
| `tools` | tool ID |
| `workloads` | `(group, id, threads_mode, tool)` |
| `cold_start` | `(id, tool)` |
| `footprint` | `(artifact, tool)` |
| `stress` | `(id, budget_mb, tool)` |

Numbers have a fixed precision:

| Value | Format | Example |
|---|---|---|
| Wall time | `ms`, 1 decimal place | `18.4` |
| Throughput | `MiB/s`, 1 decimal place | `31.7` |
| Peak RSS | `MiB` (`bytes / 1_048_576.0`), 1 decimal place | `14.2 MiB` |
| Output size | `MiB`, 1 decimal place, or exact `B` when `< 1 MiB` | `241920 B` |
| Ratio | 2 decimal places | `1.12x` |

The ratio is the column `Time vs Iqleb` of the workload tables (sections 3 and 6). It is the `median_wall_ms` of the row divided by that of `iqleb` for the same workload and thread mode, so a value above `1.00x` means that the tool took longer than Iqleb. It is computed while rendering and is not a key of the JSON file. Without an `ok` row on both sides the cell is `-`.

Nothing that was skipped is silently dropped. A skipped workload renders as `SKIP (<reason>)`, and an unavailable tool or artifact as `UNAVAILABLE (<reason>)`.

### Schema verification

The tests in `xtask/src/bench/tests/` read the example JSON block above. A mismatch is fixed in whichever side is wrong, in the same change.

## Regression gate and release baseline workflow

### Same-host `< 60 s` regression gate (`cargo xtask bench check`)

`check` compares two Iqleb binaries on one machine, `--base-bin` and `--head-bin`. Both options are required. To judge a change, the base is a release build without the change and the head a release build with it.

`check` is started by hand. It is not a step of the release workflow below, which uses `run` and `compare`, and no pull request check runs it.

#### Workloads

The gate covers these release-build workloads on `--tier smoke`:

- `CSV -> Parquet` (`--codec snappy`, explicit `--codec zstd:3`, and bare `--codec zstd`)
- `.csv.gz -> Parquet` (`--codec snappy`)
- `JSON -> Parquet` and `JSONL -> Parquet`
- `XLSX -> Parquet`
- `SQLite (--table all) -> Parquet`
- `Parquet -> CSV`
- `iqleb inspect --json` of `csv_mixed` and `parquet_snappy`. The validation is that of `cold_inspect_csv` and `cold_inspect_parquet` in [Group 2](corpus-and-workloads.md#group-2-cold-start-latency-and-binaryinstall-footprint), with the expected values of these two fixtures.
- One image route (`cold_png_to_webp`), one document route (`doc_md_to_docx`) and one archive route (`archive_zip_to_tar_zst`) as representatives of their families

#### Order of the rounds

Every workload runs only in the `default` thread mode, the one users get, on the same cached `--tier smoke` corpus.

One round runs every workload once with each binary, one directly after the other. The binary that goes first changes with every round. The rounds of one workload are therefore spread over the whole run, and a burst of other load reaches a few rounds of many workloads instead of every round of one.

There is one warm-up round and then 45 timed rounds. The output of each binary's warm-up round is validated. Every timed round must exit `0` and give the same `output_bytes` as that warm-up round.

There is no mode that compares with a saved file. [Why 2 ms and 45 rounds](#why-2-ms-and-45-rounds) gives the reason.

#### Time limit

The 60 seconds cover all workloads for both binaries, with validation and the second measurement of a few of them. When most workloads are over a limit, the second measurement may take the run past 60 seconds, which is accepted. Building the binaries and generating the corpus the first time are not included.

#### Thresholds

| Check | Fails when | Defaults |
|---|---|---|
| Wall-clock slowdown | the median of `head_ms / base_ms` over the rounds is above `1.0 + max_slowdown_pct / 100.0`, and the median of `head_ms - base_ms` is at least `min_slowdown_ms` | `--max-slowdown-pct 25.0`, `--min-slowdown-ms 2.0` |
| OS peak RSS | `head_peak_rss_bytes > base_peak_rss_bytes * max_rss_ratio`, and `(head_peak_rss_bytes - base_peak_rss_bytes) >= 16_777_216` bytes | `--max-rss-ratio 2.0` |

Any non-zero exit code and any failed semantic validation fail the gate immediately with exit `1`.

- Every round gives one `head_ms` and one `base_ms` for a workload, measured directly after each other. The reasons for the pairs and for both numbers are in [Why 2 ms and 45 rounds](#why-2-ms-and-45-rounds).
- The peak RSS is the maximum over the timed rounds (`peak_rss_max_bytes`). The 16 MiB floor allows for the page granularity of the allocator.
- The memory ratio of `2.0` is meant for severe increases only. Unlike the time limits, it does not rest on a noise measurement: the figures in [Why 2 ms and 45 rounds](#why-2-ms-and-45-rounds) cover time only.
- The workloads over the time or the memory limit are measured once more together, with one new warm-up round and 45 new timed rounds of both binaries. A workload fails only when the same limit is exceeded in both measurements.

#### Bare `zstd` guard

`csv_to_parquet_zstd_bare` prevents a regression of bare `--codec zstd` against the base binary. The guard uses the limits of `bench/benches/zstd_default.rs`: `MAX_ZSTD_TIME_FACTOR = 3.0` against Snappy, and `zstd_size < snappy_size`.

- The size rule `bare_zstd_output_bytes < snappy_output_bytes` always applies to `head`, as it does in `bench run`. A breach fails at once, because the output size does not vary between rounds.
- `--enforce-bare-zstd-guard` also requires for `head` that the median over the rounds of `bare_zstd_ms / snappy_ms` is at most `3.0`. A ratio over the limit puts both workloads into the second measurement, and the guard fails only when the ratio is over the limit there too.

The flag protects the value of `DEFAULT_ZSTD_LEVEL`, which is `3`. A default of `22` breaks the limit on this tier: `--codec zstd:22` took 124 to 169 ms where `snappy` took 24 to 35 ms, about 5 times as long, on the machine described in [Why 2 ms and 45 rounds](#why-2-ms-and-45-rounds).

Cross-tool comparisons of Parquet Zstd use an explicit `--codec zstd:3`. Bare `--codec zstd` is measured separately, with a caveat.

#### Proof that the gate fails

The gate must be shown to exit `1` for an intentional slowdown and, separately, for an intentional memory spike. Each proof runs against a synthetically changed comparison binary, or uses a temporary mutation of tracked code. Such a mutation runs only through `scripts/mutation-sweep.mjs`, which restores the exact original bytes.

#### Why 2 ms and 45 rounds

The numbers below come from one shared 4-CPU cloud machine (Intel Xeon 2.10 GHz, 2026-12-24) with a release build. The same binary was entered twice, as two programs, in the default thread mode and in the round order described above. Any difference between the two is noise. Fourteen runs of 45 rounds each took 29 to 33 seconds.

"Medians" compares the two medians of a run. "Pairs" is the median of the ratios of the pairs, which the check uses. A difference is the larger value divided by the smaller one, minus 1.

| Workload | Median | Largest difference, medians, 45 rounds | Largest difference, pairs, 15 rounds | Largest difference, pairs, 45 rounds |
|---|---|---|---|---|
| CSV -> Parquet (`snappy`) | 32.9 ms | 8.3% | 7.1% | 4.9% |
| CSV -> Parquet (`zstd`) | 37.8 ms | 9.6% | 12.8% | 3.4% |
| CSV -> JSONL (not in the check) | 44.4 ms | 11.5% | 18.4% | 5.8% |
| Parquet -> CSV | 16.4 ms | 10.7% | 10.4% | 3.9% |
| `.csv.gz` -> Parquet | 42.3 ms | 10.5% | 8.2% | 2.3% |
| JSON -> Parquet | 18.0 ms | 4.9% | 7.9% | 3.7% |
| JSONL -> Parquet | 29.9 ms | 5.0% | 7.8% | 2.9% |
| XLSX -> Parquet | 33.6 ms | 11.0% | 19.3% | 6.1% |
| SQLite -> Parquet | 18.7 ms | 7.0% | 8.3% | 3.1% |
| `inspect` CSV | 26.1 ms | 27.7% | 16.3% | 3.3% |
| `inspect` Parquet | 9.9 ms | 13.5% | 11.1% | 5.8% |

Pairs are steadier than medians, because the speed of this machine changes from one moment to the next. In 100 runs of a counting loop without Iqleb, a quarter took less than 25 ms of CPU time and a quarter more than 36 ms; `inspect` of the CSV file behaved in the same way. When about half of the rounds are slow, a median can jump from one group to the other, which gave 27.7% between two equal programs. Two programs that run directly after each other mostly get the same speed, so their ratio is steadier.

45 rounds are needed to stay clear of the limit of 25%. With 15 rounds the pairs still differed by up to 19.3%, close to that limit; with 45 rounds by up to 6.1%. The method was chosen on 19 earlier runs, where the largest difference was 7.0%, and confirmed on these fourteen.

The floor of 2 ms matters only for short runs. For a run over 8 ms, which is every workload in the table, 25% is the stricter condition. The 2 ms apply to shorter runs, which the routes that are not measured yet may be. A fixed floor of 10 ms is too high: a conversion of about 11 ms could become almost twice as slow without failing.

A saved baseline would fail unchanged code. Earlier on the same day, the same binary took 23.1 ms for CSV -> Parquet (`snappy`) on the same machine, against 32.9 ms here. `check` therefore compares only two binaries that alternate in one run.

The gate does not find every slowdown. With noise of the size above against it, a slowdown just over 25% can be missed, and one of about 35% is over the limit. Program start is also a large part of a smoke run. A smaller slowdown needs longer conversions, such as those of `--tier standard`, and more than one comparison.

Not measured yet are explicit `zstd:3`, the image, document and archive routes, whose fixtures do not exist yet, and any other machine. They are to be measured in the same way, and the numbers here change if the noise requires it.

### Manual-dispatch GitHub Actions workflow (`bench.yml`)

The planned benchmark workflow follows the workflow rules on [current Actions status](../../ci.md#current-actions-status), [permissions](../../ci/README.md#permissions) and [third-party actions](../../ci/README.md#third-party-actions). It must meet these conditions:

- It is triggered only by `on: workflow_dispatch`, never by `push` or `pull_request`, and is never required for merging a pull request.
- It has top-level `permissions: {}` with job-level `contents: read`.
- It has an explicit `concurrency` group and `timeout-minutes`.
- It uses the repository's approved pinned actions (`actions/checkout`, `./.github/actions/setup-rust`, `actions/upload-artifact`).
- It uploads `benchmark-results.v1.json` and the rendered Markdown as workflow artifacts. The tier and the options of its bench command are not specified yet.
- It passes `actionlint` ([workflow lint](../../ci/environment.md#workflow-lint)).

### Release baseline refresh workflow

These steps for a tagged release are to be added to [Cutting a release](../releases/packaging-and-publishing.md#cutting-a-release) when `compare` is available.

#### 1. Measure locally

Use one machine with nothing else heavy running.

1. Check out the new release, build it, and run `cargo xtask bench run --tier standard --tools iqleb --threads default --output target/bench-results/head.v1.json`.
2. From the same checkout, repeat the run with `--bin <binary of the previous release>` and `--output target/bench-results/base.v1.json`. Both binaries then read the same corpus, and the previous tag needs no benchmark runner of its own.

The second run exits `1` when the older binary fails a newer workload. The file is written all the same, and `compare` lists that row. The `git` block of the second file names the new checkout, not the older binary. That file is only the comparison base and is never committed.

The refresh never runs through `bench.yml`: a hosted runner differs from run to run, and a local refresh costs no Actions minutes.

#### 2. Compare the two runs

Run `cargo xtask bench compare`.

- When the `host` blocks, the tiers or the `manifest_sha256` values of the two files differ, `compare` prints both values and exits `2`.
- It compares the `iqleb` rows of `workloads` with the same `id` and `threads_mode`: the two `median_wall_ms` and the two `peak_rss_max_bytes`, with the limits and the 16 MiB floor of `check`.
- A `head` row that is `failed` or `validation_failed` is always a breach, and so is a row that is `ok` in `base` and missing or not `ok` in `head`.
- Any other row that is not `ok` in `base`, or missing there, is listed and not compared.

The two runs do not alternate, so a slowdown that `compare` reports can be drift of the machine. Repeat both runs, and treat the slowdown as real only when it is reported again.

#### 3. Record the baseline

With `--write-baseline docs/engineering/benchmark-baselines/v<version>.json`, `compare` writes the `head` file in the form to commit:

- It keeps only the `iqleb` rows of `workloads`. The other blocks and all `tools` entries stay complete.
- It makes every path under the repository relative to it, and replaces the home directory in any other path with `~`, so the file names no person.
- It writes the file on exit `0`, and also when the only breaches are time or memory, because a release that is slower is recorded too.
- It writes nothing on exit `2`, or when an `iqleb` row of `head` is `failed` or `validation_failed`.

Nobody edits the file by hand. When no previous release exists, pass the new file as both `--base` and `--head`. The first file is added with the first release that follows these steps.

A committed file is reviewed, stays available offline, and needs no release asset. It records what a release measured on its machine. A later release measures the previous binary again instead of comparing with it.

#### 4. Refresh the comparison sheet

Update the planned comparison sheet, `benchmarks.md`, when measurements change materially.
