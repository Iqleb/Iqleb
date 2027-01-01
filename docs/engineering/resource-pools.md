# Batch resource allocation and measurements

These pages describe how Iqleb divides CPU and memory among the files of a
batch, and how that division is measured.

## Sections

- [Allocation policy](resource-pools/1-allocation-policy.md)
- [Reproduction protocol](resource-pools/2-reproduction-protocol.md)
- [Small memory budgets](resource-pools/6-small-memory-budgets.md)

## Shared admission

The measurements compare two release builds: one in which every file sizes its
own pools, and one in which all files take their CPU and memory from the shared
process budget. They ran on 2026-09-13 on Windows 11 (AMD Ryzen 9 8940HX,
32 logical CPUs, 32 GiB RAM) with 32 CPU slots and a 3,072 MiB memory budget.
Each pair is without → with shared admission.

| Batch | Time, ms | Rust live peak, MiB | Process working-set peak, MiB | OS threads |
|---|---:|---:|---:|---:|
| One large | 101.31 → 115.87 | 45.75 → 45.74 | 114.82 → 101.09 | 37 → 36 |
| 32 small | 41.171 → 40.260 | 28.26 → 19.15 | 50.05 → 38.19 | 63 → 36 |
| Four large | 204.43 → 152.20 | 178.97 → 148.24 | 225.96 → 186.48 | 140 → 36 |

A second comparison in reverse order repeated the multi-file gains. The
one-large difference changed sign, so the runs show no single-file change.
Other systems were not measured.

## Animation frames

`map_frames` decodes an animation once for all its outputs. The alternative
decodes from frame 0 again for every output. The times compare two release builds
on the Windows 11 computer named above, with Rust 1.97.0. Each is the median wall-clock
time of five whole `iqleb convert --to bmp --page all --jobs 1` runs, after one
untimed run. The runs of the two builds alternated.

| 128×128 GIF | Decoding again for every output | Decoding once |
|---|---:|---:|
| 40 frames | 87.9 ms | 49.2 ms |
| 320 frames | 1,715.3 ms | 344.5 ms |

The outputs were byte-identical. Many small animations and plain files took the
same time either way.

## Wide schemas

Wide Parquet schemas are charged for each physical leaf column and use the PLAIN
fallback encoding. SQLite lowers its batch rows with the schema width. See the
[allocation rules](../architecture/notes.md#ordered-admission-and-retained-memory)
and the [measurements](conversion-baselines/wide-parquet.md#wide-parquet-admission).
