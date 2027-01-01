# Allocation policy

This page describes how one process shares CPU slots and memory among concurrent
conversions, and which optional threads a conversion gets.

## Process arbiter

`core/src/convert/resources.rs` owns the shared process arbiter used by `convert`,
`convert_to_writer` and `convert_pdf_to_docx_on_existing`.

`map_conversions` plans outer concurrency and installs each worker's CPU and memory
share. The `map_parallel` executor does the mapping. The command line, desktop
files, sheets and frames, and the shell batch driver use this helper.

An explicit `ResourceArbiter` and `convert_with_resources` let embedders share a
chosen budget. All such calls must use the same arbiter to coordinate: independent
arbiters do not impose a combined limit on one another.

The process budget defaults to:

- CPU slots: the number of logical CPUs available to the process.
- Memory: a quarter of the available memory, and at least 64 MiB.

`IQLEB_MEMORY_BUDGET_MB` replaces the memory default, and `IQLEB_CPU_BUDGET` can
only lower the number of CPU slots. See
[default budgets](../large-files/2-resource-admission-and-expansion-ceiling.md#default-budgets)
for container limits, unreadable memory and when the values are measured.

### Animation frames

The batch command of the command line and the frames command of the desktop app
reach `map_conversions` through `map_frames`. It plans the same workers and starts
no threads of its own.

- A worker that claims adjacent frame items of one GIF, PNG, WebP, TIFF, ICO or
  ICNS file decodes the file once, outside the per-file permit. For an animation
  it holds the canvas between those conversions.
- A GIF, TIFF, animated PNG or animated WebP file can lower the number of workers,
  so that frame decodes that run at once fit the memory budget.
- Each decoded frame goes to a worker blocked on a rendezvous channel, or is
  converted in place.
- The frame reaches `convert` through a thread-local keyed by path and frame index.
  A missing or mismatched frame falls back to decoding that frame alone.

## Admission

An admitted file owns a complete grant until teardown. Ordinary admission waits on
a condition variable without holding any partial CPU or memory charge. Each inner
pool consumes its allocation without acquiring global permits. This removes a cycle
in which every outer job could hold permits while waiting for an inner permit.

Failed admission does not create an output staging file or consume permits.

### Nested calls and progress callbacks

Same-thread recursive conversions and nested `map_conversions` calls return
`needs-memory`.

Callback execution is also tracked on the shared arbiter. If resources remain
unavailable for 250 ms while a progress callback is active and none finishes, the
waiting call returns `needs-memory` with the source path and a callback-contention
explanation.

- A callback that finishes restarts the 250 ms, so short callbacks that follow or
  overlap each other never add up to a refusal.
- Other wakeups do not restart the 250 ms. A callback that starts a scoped child
  thread and waits therefore cannot deadlock that child's resource admission. The
  refusal only comes later while other conversions keep finishing callbacks.
- A cross-thread call with enough spare capacity can proceed.
- Callback contention can also refuse an unrelated waiting file. That file can be
  retried after the callback returns.

### Outer jobs

At least one outer job runs. The number is capped by:

- the requested concurrency
- the available CPU slots
- the number of 640 MiB full Parquet working sets that fit in the memory budget
- on Linux, the address-space limit of the process, when one is set

## Optional stages

Optional inner stages use the CPU and memory remaining in the file's share.

| Stage | Size |
|---|---|
| Reader-to-writer queue | Four batches, or one when the share is [too small for four](#memory-charge) |
| Parquet workers | Up to four |
| Text-decoding workers | The remaining CPU slots |
| CSV, TSV and PSV formatting threads | Up to four |

Uncompressed batch inputs of at most 64 KiB run inline, to avoid starting a pool for
a small amount of work. A single CPU runs reading and encoding inline with the same
batch, row-group, encoded-page and metadata checks.

Environment pool overrides are capped by the allocated counts.

### Parquet workers

Parquet encode workers need three CPU slots: the caller, the reader and one worker.

`IQLEB_CPU_BUDGET` only lowers the slots the host offers, so the worker-failure tests
in `core/tests/parquet_parallel.rs` (panic, premature exit, duplicate row-group
receipt) cannot force workers on a smaller host. Below three slots they print a
`skipping` reason to standard error and pass.

### Text-decoding workers

Text decoding workers need at least two CPU slots after the caller and the pipeline
reader, and the additional 512 MiB text allowance after pipeline admission. Otherwise
the text reader stays sequential. Batch shares, compressed inputs, small files, custom
CSV dialects and the reader's split checks can also prevent parallel reading.
Worker-count overrides do not bypass these limits.

Delimited text (CSV, TSV, PSV and TXT) converted to Parquet is never given text
workers, because splitting the file made that conversion slower. Its reader decodes
batches on threads of its own instead, one less than the CPUs granted to the file, and
holds at most 32 MiB of text for them. See
[delimited text to Parquet](../large-files/1-streaming-and-parallel-reading.md#delimited-text-to-parquet).

For JSONL converted to Parquet, the reader needs three slots after the caller and the
pipeline reader. When it is admitted, optional Parquet workers leave it at least two
of the remaining CPU slots:

| CPU slots | Grant for JSONL to Parquet, with sufficient memory |
|---:|---|
| 4 | One caller, one pipeline reader, two Parquet workers; the text reader stays sequential |
| 5 | One caller, one pipeline reader, two text workers, one Parquet worker |

A text input whose reader is not admitted leaves every remaining slot to the Parquet
workers, up to four, as any other input does.

A delimited-text reader holds about 8 MiB of input per batch whatever the row size. A
CSV of long cells therefore converts within the admitted working set, and
`IQLEB_MEMORY_BUDGET_MB` still refuses a budget below that set with `needs-memory`.

### CSV, TSV and PSV formatting threads

CSV, TSV and PSV output formats each batch as row slices on up to four extra threads.
They take the CPU slots left after the caller and the pipeline reader and a 128 MiB
allowance. They are admitted only when the input is above 64 KiB or compressed and no
parallel text reader is admitted.

The texts are written in row order, so the bytes do not depend on the thread count.

Compressed output (`.csv.gz` and the like) stays on the calling thread. Its encoder is
flushed after each batch, so its bytes depend on how the text arrives. It still holds
the slots and the allowance, because admission does not see the output name.

A batch also stays on the calling thread in these cases:

- Its text cannot be bounded in advance (`Decimal256`, intervals, nested types).
- The bound is below 1 MiB or above 64 MiB.
- A thread fails to start or to format its slice. The calling thread then formats the
  whole batch again, so an error is the same as without extra threads.

### JSON and JSONL formatting threads

JSON and JSONL output formats its rows in slices of about 60 KiB of text on up to four
extra threads (`core/src/write/json/sharing.rs`). These threads have no reservation of
their own. For each batch the writer reads the process arbiter and borrows CPU slots
that no file holds:

- It never borrows more than the file's own share leaves.
- It borrows only while 32 MiB of that share and of the budget are unreserved.
- Under the same memory condition it also uses the file's own text-reader slots, whose
  threads wait while the writer is behind.
- A grant of another `ResourceArbiter` borrows nothing.

The check and the start of the work are not one step. Two files can borrow the same
free slot, and a file admitted in the middle of a batch runs beside the borrowed
threads until the next batch is read.

The texts are written in row order, so the bytes do not depend on the thread count.
These limits bound what is held:

- At most `3 * threads + 2` slices are held at once, each at most 120 KiB of text plus
  one record.
- Slices of several batches can be pending. Such batches stay in memory after the
  pipeline released their credit, up to 1 MiB together. Above that the writer finishes
  them before it reads the next batch.

Some work does not use the extra threads or the usual row path:

- A slice with a record that could exceed 1 MiB is formatted on the calling thread.
- The per-row map is used for a record that could exceed the 16 MiB record limit, when
  a name repeats, and when the keys of a map column are not text.
- When a thread cannot start or panics, the calling thread formats its slice.
- Gzip output stays on the calling thread and gets each record and separator in its own
  write, because the bytes of its encoder depend on how the text arrives. The other
  codecs give the same bytes for any split.

## Memory charge

| Part | Charge |
|---|---|
| Reader | 128 MiB |
| Parquet output | 512 MiB |
| Enabled pipeline | 320 MiB with a queue of four batches, 128 MiB with a queue of one |
| Enabled text workers | 512 MiB |
| Enabled CSV, TSV or PSV formatting | 128 MiB |

The pipeline is charged 64 MiB for each batch in the queue and for one more. It needs
at least two CPU slots. What the file's memory share leaves after the reader and the
Parquet output selects the queue:

| Memory left | Queue |
|---|---|
| At least 320 MiB | Four batches |
| At least 128 MiB, below 320 MiB | One batch |
| Below 128 MiB | No pipeline; reading and encoding run inline |

Two kinds of input change these figures:

- An image input is charged at least `width × height × 4` bytes from its header. For
  WebP, PNG, BMP and TIFF output it is charged at least the estimated peak of encoding
  that format. Both are capped at the process budget.
- An uncompressed delimited file of at most 64 KiB whose usual plan does not fit the
  budget is charged 32 MiB for the reader, when the output is a table format or
  Markdown, or PDF from a `.csv` or `.tsv` file.

A share below 640 MiB gives the Parquet writer everything above the reader, down to
128 MiB (80 MiB for such a small delimited file), and leaves nothing for optional
stages. See [small memory budgets](6-small-memory-budgets.md#small-memory-budgets).

These allowances do not allocate memory up front. Reservation peaks are observable
through `ResourceArbiter::usage`. Active charges return to zero on success, error and
unwinding.

## Limits of the policy

This policy bounds admitted pipeline working sets and optional compute pools. It is not
a system-wide quota or a hard RSS bound.

- Codec native allocations, transient decoder allocations, schema metadata, allocator
  overhead, and whole-file image, document and legacy readers keep their own limits.
- SQLite and XLSX use fixed producer threads. OS, runtime and control threads are
  outside the optional pool count.
- Separate operating-system processes have separate budgets.
- Temporary-disk and decompression limits are independent and keep their own failure
  and cleanup behavior.

Benchmarks must therefore report measured memory alongside the reservation counters.
