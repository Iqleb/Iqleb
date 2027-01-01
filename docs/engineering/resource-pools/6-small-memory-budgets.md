# Small memory budgets

This page describes which conversions run under a memory budget below 640 MiB,
how the Parquet writer adapts, and what a refusal says.

## Smallest budgets

The usual working set of a conversion to Parquet is 640 MiB: 128 MiB for the
reader and 512 MiB for the writer. A fixed reservation of that size would refuse
every conversion to Parquet on a host with less than about 2.5 GiB of available
memory, even for a 16-byte CSV. The writer's part therefore shrinks with the
budget.

| Input | Output | Smallest budget admitted |
|---|---|---:|
| Any | Parquet | 256 MiB |
| Any | Any other | 128 MiB |
| Uncompressed CSV, TSV, PSV or TXT file of at most 64 KiB | Parquet | 112 MiB |
| Uncompressed CSV, TSV, PSV or TXT file of at most 64 KiB | Another table format, Markdown, or PDF from CSV or TSV | 32 MiB |

The two small-file rows apply only when the budget does not hold the usual
minimum above them. Admission is the first check: a conversion can still be
refused later when its data needs more than its allowance.

## Writer allowance

A memory share that cannot hold 640 MiB gives the Parquet writer everything above
the reader's 128 MiB, down to 128 MiB, and the conversion reserves the whole
share. Below 256 MiB, a small delimited file reserves 32 MiB for its reader and
leaves the writer the rest, from 80 MiB up to 128 MiB.

The writer derives each ceiling from its allowance in fixed proportions:

| Part of the allowance | Use |
|---|---|
| An eighth | Metadata |
| An eighth | The incoming batch |
| An eighth | The group being assembled |
| Five-eighths | Admitted groups |

The flush target, the encoder working storage and the encoded pages are each
limited to a sixteenth of the allowance; the limit for encoded pages is never below
4 KiB for each column. Per-column encoder allowances are fixed.

## Refusals

An admission refusal, and a `needs-memory` refusal by the writer for a schema, a record, a batch or a row
that needs more than its allowance, give the requirement and the limit in MiB. The
admission refusal, and the writer refusal when the allowance is reduced, also say to
close other apps and try again, or to raise `IQLEB_MEMORY_BUDGET_MB`:

```text
conversion working set requires 256 MiB; limit is 255 MiB. Close other apps and try again, or set IQLEB_MEMORY_BUDGET_MB to 256 or more to raise the limit.
```

That advice is part of the typed `memory-requirement` detail. The desktop app
translates it, without the variable name, and the command line prints the English
sentence.

Two limits are checked only while a row group is encoded: its encoded pages
and the memory its encoders hold. Exceeding one is refused with `write-failed` instead. Its
message gives figures in bytes and no advice. The one for encoded pages names only
the limit, a sixteenth of the writer's allowance: 8,388,608 bytes at a budget of
256 MiB, where the allowance is 128 MiB.

## Consequences of a small budget

- A smaller allowance shrinks both the row groups and the metadata allowance, so
  the largest file that the writer can finish shrinks with the square of the
  allowance. A very large file can fail partway with `needs-memory` when its
  metadata outgrows the allowance. The refusal names the columns and row groups.
- Below 640 MiB the row-group layout also depends on the budget. Unless
  `IQLEB_MEMORY_BUDGET_MB` sets the budget, a process samples it again whenever it
  starts work with no conversion running.

## Measurements

These results come from Linux in a 4-CPU container with a debug `iqleb` build.

| Input, converted to Parquet | `IQLEB_MEMORY_BUDGET_MB` | Result |
|---|---:|---|
| 16-byte `tiny.csv` | 639 and 256 | Byte-identical to the 640 MiB output |
| CSV of 2,000,000 rows and five columns, 86.4 MiB | 400 and 639 | Byte-identical to the 640 MiB output, 30.7 MB |
| The same CSV | 256 | 35.9 MB in smaller row groups, with a 62 MiB peak RSS |
| The same CSV | 255 | Refused before the file is read |
| CSV of 20,000 rows and 20 columns of random 100-letter text, 38.5 MiB | 400 and 640 | Converts |
| The same CSV | 256 | Refused with `write-failed` and `Parquet error: encoded row group exceeds 8388608 bytes` |

Every output of the 86.4 MiB file converts back to a CSV byte-identical to the
input. The `write-failed` refusal leaves no new output file, and an existing
destination is kept unchanged.

## Tests

| Test | What it pins |
|---|---|
| `a_tiny_csv_converts_to_parquet_under_a_256_mib_budget` in `core/tests/resource_pools.rs` | A small CSV converts at 256 MiB, with the bytes of a larger budget |
| `a_parquet_refusal_names_the_memory_it_needs_and_the_fix` in `core/tests/resource_pools.rs` | The refusal message at 255 MiB |
| `core/src/convert/resources/tests/small_inputs.rs` | The minimums of small delimited files, and that larger, compressed and other files keep the usual ones |
| `parquet_allocations_shrink_to_fit_a_small_budget` | The allocation shapes |
| `a_schema_too_wide_for_a_small_budget_is_refused_and_converts_with_more` in `core/tests/wide_parquet.rs` | A refusal under 256 MiB that converts at 640 MiB |
| `memory_refusal_does_not_abort_a_sibling_with_a_smaller_working_set` in `cli/tests/batch_parallel.rs` | At 128 MiB, a job that converts a file above 64 KiB to Parquet is refused before its reader starts |
