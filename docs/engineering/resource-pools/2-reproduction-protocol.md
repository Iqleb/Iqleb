# Reproduction protocol

This page describes how to run the batch resource benchmark and what its figures
include.

## Running

Run the benchmark in the release benchmark profile:

```sh
cargo bench -p iqleb-bench --locked --bench resource_pools
```

- `IQLEB_CPU_BUDGET=32` and `IQLEB_MEMORY_BUDGET_MB=3072` give the allocation of
  the [recorded run](../resource-pools.md#shared-admission). A host with fewer
  logical CPUs clamps the CPU budget.
- `IQLEB_BENCH_SCENARIO` selects `one-large`, `many-small` or `multi-large`, so
  that each scenario can run in a fresh process.

Every build takes its resources from the shared process budget, and no setting turns
that off. The command therefore reproduces only the figures with shared admission.
The build without it is not published.

## Workload

The harness generates deterministic CSV records `id,name,value`: an integer row
number, a formatted multiplicative name and an integer modulo 997.

| Scenario | File jobs | Rows per file |
|---|---:|---:|
| `one-large` | 1 | 1,000,000 |
| `many-small` | 32 | 1,000 |
| `multi-large` | 4 | 1,000,000 |

- All jobs of a scenario read the same file. Identical inputs isolate batch
  concurrency from variation in individual files; this is not a heterogeneous
  production workload.
- Files remain cached between runs, so these are warm filesystem-cache
  measurements.
- Each job writes a separate Parquet output with Snappy and the default
  row-group size.
- Every output is converted back to CSV and its complete bytes are compared,
  outside Criterion timing.

## What is measured

Criterion collects ten samples after a one-second warmup and targets five seconds
of measurement.

The instrumented executable counts Rust allocations, allocated bytes and live
allocation peaks. It does not count native allocations or temporary internal
storage within the system allocator.

`bench/measure-resource-pools.ps1` starts a fresh process per scenario and samples
three values at 20 ms intervals:

| Value | Limit of the figure |
|---|---|
| OS peak working set | Includes validation and Criterion analysis |
| Thread count | Includes Criterion's own threads |
| Current output staging bytes | Can miss short-lived files and is not a bound on all temporary disk |

The separately printed single-batch observation reports input bytes, allocation
counts and first and last file completion latency. It includes reader discovery,
decoding, writing and commit. It is not a per-phase timing breakdown or a
measurement of physical I/O bytes.

Throughput counts logical input bytes once, even when discovery or boundary
planning rereads the file.
