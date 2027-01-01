# Validation record

This page records two runs of the `baselines` benchmark on one host, and how far they differ. Both runs used the same build and the same cached `v1` corpus.

| Condition | Value |
|---|---|
| Operating system | Windows 11 Home |
| CPU | AMD Ryzen 9 8940HX (16 cores / 32 logical CPUs) |
| Memory | 32 GiB installed RAM (31.1 GiB reported) |
| Toolchain | Rust 1.97.0 (`2d8144b78`), Cargo 1.97.0, `x86_64-pc-windows-msvc` |
| Profile | release (`lto = true`, `codegen-units = 1`) |
| Source | the tree of 2026-09-14 |

## Run-to-run variance, 2026-09-15

An arrow separates run 1 from run 2.

| Fixture | Input bytes | Output bytes | Rows | discover_ms (run 1 → 2) | Criterion convert, ms (run 1 → 2) | peak_rust_bytes | allocations |
|---|---:|---:|---:|---:|---:|---:|---:|
| long_csv | 6,058,008 | 2,228,920 | 100,000 | 12.903 → 11.707 | 41.404 → 40.907 | 26,201,675 | 63,223 |
| json | 3,184,214 | 695,420 | 30,000 | 28.492 → 26.919 | 105.43 → 99.784 | 15,659,119 | 472,876 |
| xlsx | 832,609 | 540,189 | 20,000 | 132.301 → 131.733 | 155.58 → 152.26 | 13,823,652 | 1,861,561 |
| sparse_json | 6,647,451 | 363,657 | 40,000 | 46.976 → 49.576 | 224.37 → 224.95 | 33,120,776 | 907,812 |
| nested_json | 3,384,123 | 122,752 | 5,000 | 197.662 → 199.537 | 227.17 → 226.50 | 117,342,222 | 2,139,582 |
| skewed_json | 3,420,363 | 346,951 | 20,000 | 51.366 → 49.716 | 139.34 → 133.98 | 39,470,767 | 908,383 |
| json_gz | 593,234 (compressed) | 695,420 | 30,000 | 25.035 → 32.861 | 105.36 → 102.10 | 15,660,850 | 472,886 |
| jsonl_zst | 591,585 (compressed) | 695,420 | 30,000 | 16.822 → 17.535 | 29.527 → 29.484 | 15,179,439 | 1,361 |
| xlsx_shared_repetitive | 414,578 | 157,136 | 20,000 | 93.369 → 95.457 | 109.34 → 105.99 | 11,372,306 | 1,341,283 |
| xlsx_shared_unique | 536,380 | 551,363 | 20,000 | 95.923 → 94.381 | 113.65 → 111.31 | 15,607,370 | 1,341,382 |
| sqlite_narrow | 4,378,624 | 6,767,371 | 50,000 | 128.953 → 130.545 | 190.32 → 184.87 | 61,935,587 | 4,289 |

`wide.json` and `wide.sqlite` have no row. The measured build could inspect both files but refused both conversions, because its memory admission did not take the column count into account. The current code converts them; see [Wide Parquet admission](wide-parquet.md).

The heterogeneous batch had 5 files, 32 jobs and 21,337,055 input bytes:

- It took 262.66 → 266.87 ms.
- It peaked at 81,200,107 → 79,691,223 Rust bytes.
- It reserved 30 CPU slots and 3,840 MiB in both runs, inside the host's budget.

Allocation counters repeat between runs to within a few counts.

The two runs used the same code, yet six of the twelve benchmarks crossed Criterion's significance threshold, by 2.3% to 5.5%. Treat a single-digit percent difference between two runs of this suite as noise until a change is measured against several repeats.
