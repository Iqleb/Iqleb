# Large files: resource admission and the expansion ceiling

This page describes how conversions in one process share CPU slots and memory, and how far a compressed text file may expand. It also covers what an `.xls` or `.xlsb` sheet is charged, and why one whole-sheet workbook read runs at a time.

## Process resource admission

One default arbiter admits the conversions of a process. These share it:

- `convert` and `convert_to_writer`
- the direct PDF, Markdown and DOCX conversion helpers
- CLI batches
- desktop file, sheet and frame batches
- shell conversions

Separate Iqleb processes have separate arbiters.

### Default budgets

The CPU budget is the host's available logical CPU count. The memory cap is one quarter of the available physical memory, and at least 64 MiB.

On Linux, the available memory is first capped by the cgroup's memory limit minus its anonymous memory:

- Page cache that the kernel can reclaim does not lower that cap. Neither do tmpfs files or kernel memory, which only the other three quarters cover.
- Iqleb finds its own cgroup from `/proc/self/cgroup` and applies the rule to that cgroup and each ancestor up to the mount root. The tightest level wins. A limit on a nested cgroup therefore counts too, such as a systemd `MemoryMax=` on the unit or scope that runs Iqleb.
- It reads the v1 memory controller when the host has one, and cgroup v2 otherwise.
- `max`, or a v1 value near `i64::MAX`, counts as no limit.
- A level with a missing or unparseable file is skipped. The cap can then only be looser than the nested limit, never spuriously tighter.

### When the host memory cannot be read

In a sandbox or a minimal container without `/proc`, the host's memory may be unreadable. The process arbiter then treats memory as unmeasured and unbounded, not as 0 bytes, and never presents the 64 MiB floor as a measurement.

- Each file still has its own allowance: 128 MiB for the reader plus up to 512 MiB for the Parquet writer, 640 MiB in total. Optional stages add their [fixed reservations](#optional-stages). Only the shared total is unbounded. To bound it, set `IQLEB_MEMORY_BUDGET_MB`.
- A cgroup limit that can be read still applies.
- The legacy Excel limits that derive from the budget keep their 64 MiB floor.

### When the budgets are measured

The CPU default is sampled once, when the process first converts a file.

A batch is one call of `map_conversions` (`core/src/convert/resources.rs`). The command-line, desktop and shell batches listed above go through it. A call of `convert`, `convert_to_writer` or a direct conversion helper that is not made from a batch is a conversion outside a batch.

The memory default is sampled again whenever `map_conversions` starts, or a file is admitted, while no reservation is held. A long-running process therefore judges new work by the memory available then. A held reservation stays valid if the budget shrinks.

A batch keeps the one value it measured at its start. That reading is also the legacy Excel budget and the basis of the `.ods` writer's content ceiling for every output of the batch, so a `--sheet all` run probes the host memory once, however many outputs it writes. The reading lives until its `map_conversions` batch ends. The next batch, and any conversion outside a batch, measures again.

### Setting the budgets

`IQLEB_CPU_BUDGET` sets the number of CPU slots and `IQLEB_MEMORY_BUDGET_MB` the memory cap in MiB, for controlled deployments and reproducible benchmarks. Both must be positive. A CPU override cannot exceed the host parallelism, and a memory override is never re-measured.

A zero or unparseable override is refused before anything is converted. The run exits `2` and prints `error: IQLEB_CPU_BUDGET must be a whole number greater than zero (got '0').` or the matching `IQLEB_MEMORY_BUDGET_MB` line, which asks for a whole number of MiB. See [Environment Variables](../../reference/cli/execution-and-planning.md#environment-variables).

### How a file is admitted

Admission reserves the reader allowance and the complete enabled pipeline, text-worker and Parquet-writer windows together. Reservations are accounting ceilings: they do not allocate those bytes eagerly.

- A job that waits for admission holds neither CPU nor memory permits.
- The inner workers of an admitted job never acquire global permits.
- The allocation is released after worker teardown, on success, failure or unwinding.

Admission refuses these cases with `needs-memory`:

| Case | Outcome |
|---|---|
| A file needs more than the process allowance | The file is refused, and its siblings keep their outcomes |
| A progress callback starts a conversion on its own thread | The nested conversion is refused |
| A call cannot obtain capacity for 250 ms while a progress callback is active and none finishes | The waiting call is refused. This includes a callback's child thread, which would otherwise wait for its parent. The file can be retried |

Other concurrent callers wait for capacity.

The refusal of a file that needs more than the process allowance gives the requirement and the limit in MiB. It also says to close other apps and try again, or to raise `IQLEB_MEMORY_BUDGET_MB`. The two callback refusals name the callback instead.

### The reader allowance

Every conversion reserves 128 MiB for its reader, except a [small delimited file](#small-delimited-files) whose usual plan does not fit the cap.

An image input reserves at least its header's `width × height × 4` bytes, and a larger estimate that includes the encoder's working memory for WebP, PNG, BMP and TIFF output. The reservation is capped at the whole process budget. A batch of large images therefore runs fewer at once instead of stacking their pixel buffers.

### The Parquet writer allowance

Parquet output adds a writer allowance of 512 MiB when its memory share holds 640 MiB. A smaller share gives the writer everything above the reader, down to 128 MiB. A share between 256 MiB and 640 MiB is therefore reserved whole.

Parquet output needs a memory cap of at least 256 MiB: 128 MiB for the reader and 128 MiB for the writer. Under a smaller cap it is refused with `needs-memory`, except for a [small delimited file](#small-delimited-files).

The writer derives its batch, row-group, encoded-page and metadata ceilings from that allowance. An allowance below 512 MiB writes smaller row groups, and so different Parquet bytes, or refuses what does not fit.

### Wide, tall tables and the metadata ceiling

The 512 MiB allowance has three parts:

| Part | Size |
|---|---:|
| File metadata | 64 MiB |
| Two input batches of 64 MiB | 128 MiB |
| Row groups that are being encoded (the group allowance) | 320 MiB |

The metadata part is the metadata ceiling. Each column chunk (columns times row groups) is charged at about 800 bytes. The writer's in-memory metadata measures 760 bytes per chunk with page indexes, against 126 bytes in the written footer. A 1,000-column table therefore has room for about 80 row groups.

A 1,000-column table closes a row group every 1,048 rows when every cell is `1`; the size depends on the cell values. Such a row group is one reader batch, charged at about 24 KB per row, because a row group closes at 32 MiB of input and two batches do not fit.

The group allowance sets a second limit. For a 1,000-column table, 65 MiB of it is workspace: 32 MiB for the encoder, 32 MiB for encoded pages and 1 KiB for each column. A group in flight is charged five times its input on top of the workspace, so the most input that one row group could hold is (320 - 65) / 5 = 51 MiB. The 32 MiB limit is lower, so it is the one that closes the groups of this table.

A dense integer table of 1,000 columns by 300,000 rows needs about 287 row groups, which are 287,000 chunks. It is refused at 83 row groups, and neither of these settings changes that:

| Setting | Why it does not help |
|---|---|
| `IQLEB_MEMORY_BUDGET_MB` at 768, 1,024 or 2,048 | The Parquet allowance and its metadata share stop growing at 640 MiB |
| `--row-group-size` from 1,024 to 131,072 | A row group closes at 32 MiB of input, here one reader batch of about 1,040 rows, whatever the requested size. The first 80,000 rows of the table give the same 77 row groups (82 at 1,024) |

With either the default budget or 2,048 MiB, the row groups of those 80,000 rows are the same and the peak stays at 282 to 327 MiB.

The refusal comes from the metadata ceiling, not from the process memory. An experimental release build of the command line, with the metadata ceiling lifted to 1 GiB, converted the same table from CSV on a Linux host with 4 logical CPUs and 16 GiB. That build is not in the repository.

| Cells | Peak resident set | Time | Row groups | Footer |
|---|---:|---:|---:|---:|
| Every cell is `1` | 490 MiB | 20 s | 287 | 34.7 MB |
| Random integers up to 999,999 | 523 MiB | 41 s | 287 | 36.8 MB |

No split of the 512 MiB allowance fits the table:

- One in-flight group is charged about 225 MiB: 65 MiB of workspace plus five times the 32 MiB group. That leaves 95 MiB of the 320 MiB group allowance to lend to metadata. The ceiling would reach about 159 MiB, or 208,000 chunks, against the 287,000 that the table needs.
- Groups of any other size need more in-flight charge or more chunks. The minimum is about 395 MiB, against the 384 MiB that metadata and groups share.

Fitting such a table would need memory beyond the 512 MiB allowance, reserved from the process budget. Iqleb does not do this.

The refusal reports the chunks and the limit in chunks. It suggests the budget only when a cap under 640 MiB is what holds the table back. See [Many rows of a wide table](../../reference/formats/tabular/parquet-arrow.md#many-rows-of-a-wide-table).

### Optional stages

| Stage | Reservation |
|---|---|
| Reader-to-writer pipeline | 320 MiB when the share has that much left after the reader and writer allowances, for a queue of four batches. 128 MiB when it has at least 128 MiB left, for a queue of one batch |
| Parallel text reading | 512 MiB |
| Parallel CSV, TSV and PSV formatting | 128 MiB |

The pipeline needs a second CPU slot. It is reserved first, and the other stages use what remains of the share.

With too little room for the optional stages, a conversion uses fewer workers or runs inline.

### Small delimited files

An uncompressed delimited file of at most 64 KiB has lower floors:

| Output | Floor |
|---|---|
| Parquet | 112 MiB: 32 MiB for the reader and at least 80 MiB for the writer, because the writer refuses a table of 16 columns with an allowance of 64 MiB |
| Another table format, a Markdown table, or PDF from a `.csv` or `.tsv` file | 32 MiB |

These floors apply only when the usual plan does not fit the cap. A cap that holds the usual plan reserves that plan.

Under a lower floor, the file takes the whole cap. The reader and the Parquet writer then refuse a table with too many columns for the cap, not for the floor.

The size limit is 64 KiB because a 1 MiB file of 16,000 blank columns took 89 MiB to convert to `.xlsx`. `core/tests/small_delimited_memory.rs` measures the resident memory.

### What admission does not bound

Admission bounds the aggregate working sets of admitted conversions and the optional worker pools. It is not an operating-system memory quota. These keep their own constraints:

- native codec allocations
- a decoder's transient allocation before a batch check
- allocator overhead
- readers that hold a whole image, document or legacy file

SQLite and XLSX have fixed producer threads in addition to the optional pools. Because of runtime and control threads, the CPU budget is not a strict guarantee of the number of operating-system threads.

The decompression limits and the limits on the process's temporary disk space apply independently.

The [resource benchmark record](../resource-pools.md) distinguishes reservations, measured Rust allocations, process working set and temporary-output sampling.

## The expansion ceiling on compressed text

The decoded size of a compressed text file is capped at the larger of 64 MiB and 500 times the file's size on disk.

Streaming keeps a `.csv.gz`, `.csv.zst`, `.csv.bz2`, `.csv.xz` or `.csv.lzma` flat in memory, but it does not bound the work and disk that the file costs. Without a ceiling, a 200 KB archive crafted to inflate to 400 GB would quietly fill a 400 GB temporary file next to your input before anything went wrong.

The decoded bytes are counted as they come out of the decoder. When they cross the ceiling, the conversion stops with the machine-readable kind `decompression-bomb`:

```
'export.csv.gz' expands to over 64.0 MiB when decompressed, above the 64.0 MiB
safety limit — this can be a corrupt file or a crafted "decompression bomb".
Convert a smaller export instead.
```

The two halves of the ceiling cover different files:

- The ratio of 500 bounds amplification, so a genuinely large archive is never refused for being large. A 1 GB input is allowed 500 GB.
- The 64 MiB floor means that nothing small is refused on ratio alone, however well it compressed. A 2 KB `.csv.zst` of one repeated row expands a thousandfold and still converts.

### Which inputs it covers

Only the streaming text readers pass through the decompression layer (`core/src/read/text_open.rs::open_after_bom`). A compression suffix is admitted on exactly `.csv`, `.tsv`, `.psv`, `.txt`, `.json`, `.jsonl` and `.ndjson`, and this section describes those text wrappers alone.

Parquet, Arrow IPC, Avro, ORC, SQLite, the workbooks, the image formats and the document formats open their path directly. `InputFormat::from_path` therefore refuses a wrapper over them with the kind `unsupported-compressed-input`, before reader dispatch. See [Which inputs accept a wrapper](../../reference/formats/tabular/compression.md#which-inputs-accept-a-wrapper).

### The probe before a full read

Before a pass that reads the whole file, a probe looks for a file that expands past the ceiling, so that most such files are refused before the first row is read. `read::open` runs the probe (`core/src/read/expansion_probe.rs`) for the text formats when the schema scope is `Complete`, which is what conversion, verification and fuzzing ask for.

The probe only decodes; it parses nothing:

1. It decodes a small first window, bounded in decoded and in compressed bytes, and projects the whole size from the ratio it saw.
2. If the projection is under a fixed fraction of the ceiling (`PROBE_PROJECTION_DIVISOR`), the probe stops and the reading pass runs.
3. Otherwise it decodes to the end of the stream, or to the first byte past the ceiling. A stream that crosses the ceiling is refused with the sentence above, which names the ceiling for both sizes.

Decoding costs a small fraction of conversion, so this refusal costs far less than converting up to the ceiling.

The probe refuses only when it has decoded more than the ceiling, so it never refuses a file that fits. Some files are not refused by the probe:

- A stream that fails to decode in the probe is left to the reading pass and its own sentence.
- A file whose first window is dense and whose expansion comes later projects low. It skips the full probe and is refused by the streaming count, at the cost of converting up to the ceiling.
- The sampling passes behind `inspect` use the `Sample` scope and open the stream without the probe. An `inspect` of a file over the ceiling still returns its bounded sample.

A file that is over the ceiling and also invalid in its first rows (a ragged row, bytes that are not valid text, a bad JSON line) is refused with the expansion sentence, not the parse sentence. The exit code is the same for both.

The probe is a one-time cost, paid only by a file whose first window projects to the fraction above or more. Measured on release builds with a text file just under the floor, compared with a conversion without the probe (no script in the repository repeats these timings):

| Compression | Conversion time |
|---|---|
| bzip2 | Up to about 14 percent longer |
| gzip | Up to about 5 percent longer |
| xz, zstd | The same within noise |

Peak memory is the same with and without the probe.

### Decoder memory

Two more limits bound the decoder's own memory. The decoded-byte ceiling still bounds work and temporary-file growth for every supported compression suffix.

| Suffix | What the file declares | Limit |
|---|---|---|
| `.zst`, `.zstd` | The back-reference window that a frame's decoder would use | 2²⁷ bytes (128 MiB), so that decoder memory is not left to the file |
| `.xz`, `.lzma` | A dictionary allocation | 128 MiB for the liblzma decoder, set before it accepts the declaration |

See [Dictionary and window limits](../../reference/formats/tabular/compression.md#dictionary-and-window-limits) for the messages and the largest dictionary that converts.

The numbers of the ceiling, the probe and these limits live in `core/src/read/guard/limits.rs`.

### Workbooks held as a whole grid

Streaming does not help `.xls`, `.xlsb` and `.ods`. Their reader (calamine) materializes the selected sheet as a single in-memory grid before any rows are emitted. The grid holds every cell of the sheet's bounding box, at 32 bytes each. A sheet with tens of millions of cells therefore needs gigabytes of RAM, however the conversion is driven.

- `.ods` gets a repeat-run pre-flight before that materialization.
- `.xls` and `.xlsb` get the [per-cell charge](#the-xls-and-xlsb-per-cell-charge).
- `.xlsx` and `.xlsm` are streamed and do not share this limitation. See the [streaming table](1-streaming-and-parallel-reading.md#streaming-vs-whole-file-formats) and [One more pass over an .xlsx sheet](3-workbook-cell-ceiling.md#one-more-pass-over-an-xlsx-sheet).

## The `.xls` and `.xlsb` per-cell charge

The sheet-size gate of the two legacy formats charges what the reader holds per cell, not the 32 bytes of a streamed sheet. A sheet is held twice once it is read:

1. calamine collects the cells of a sheet as 40-byte sparse cells.
2. It builds the dense grid of 32 bytes per cell from them while that vector is still alive.
3. It later hands the caller a clone of the grid.

The charge applies to the bounding box of the cell records, so a sheet of mostly blank cells is charged for every cell it spans.

The measured figures below are the peak resident set of the release CLI divided by the cells of the sheet, from generated sheets with 256 columns. The peak per cell falls as the sheet grows, because a fixed cost of about 11 MB is spread over more cells. None rose with the size of the sheet.

The host was Linux on x86_64 with 4 logical CPUs and 16 GiB. The sheet generators are not in the repository; `core/tests/legacy_bytes_held.rs` repeats the comparison with the budget, not these figures.

### `.xlsb`

An `.xlsb` sheet is charged 96 bytes per cell of the bounding box, whatever the cell holds. Numeric, boolean, error, blank and cached formula result cells measured 86 down to 73 bytes per cell, a marginal cost of 72, so 96 covers those kinds.

A text cell (inline, shared or a formula string result) carries a heap allocation on top of that. Its text is charged on top of the 96 by its own weights; see [the text charge](3-workbook-cell-ceiling.md#cell-text-that-is-copied).

### `.xls`

The `.xls` reader holds more than the grid:

- It copies the whole file and the workbook stream into memory while it parses.
- It keeps a formula string for every formula cell for the whole conversion.
- It allocates a string for every text cell, which the clone of the grid allocates again.
- It keeps one string per entry of the shared string table.

A sheet is therefore charged:

| Part | Charge |
|---|---|
| each cell of the bounding box | 128 bytes |
| each formula record | 96 bytes, and 4 bytes per byte of its expression |
| each text cell (`LABELSST`, `LABEL`, `RSTRING`, a formula string result) | 32 bytes |
| text of those cells | 4 bytes per byte of UTF-8 |
| the shared string table | 1 byte per byte of its strings, and 48 bytes per entry, once per workbook |

The entries of the table are the ones present in its records, not the count its header declares. They are charged once, however many cells name them.

The pre-flight reads a sheet's records the way the reader does, so every cell that the reader materializes is in the bounding box that is charged.

This table shows the measured peak per cell for a large sheet, and what the same cell is charged, both in bytes. The sheets had from 1 million to 16.7 million cells, with a smaller maximum for the 100-character kinds, and the command ran under `ulimit -v 6000000`. The first figure is for the smallest sheet:

| Cell kind | Measured | Charged |
|---|---|---|
| number (`NUMBER`) | 119 to 109 | 128 |
| `RK` | 111 to 101 | 128 |
| `MULRK`, boolean, error, blank | 107 to 66 | 128 |
| formula, cached number, boolean or error | 205 to 194 | 236 |
| text of 2 characters (`LABELSST` or `LABEL`) | 155 to 143 | 168 |
| formula with a 2 character string result | 255 to 246 | 276 |
| text of 100 characters, shared or inline | 476 to 413 | 560 |
| text of 100 characters, one per cell in the string table | 566 to 558 | 708 |
| text of 8 characters, one per cell in the string table | 230 to 211 | 248 |
| formula with a 100 character string result | 531 to 523 | 668 |

### What the charge admits

These sheets peak at or below the budget that admits them, and `core/tests/legacy_bytes_held.rs` checks that with a counter of the bytes held:

- an `.xls` sheet
- an `.xlsb` sheet of numbers, or of inline or shared text, narrow and wide

Under the default budget of a 16 GiB host (about 3.75 GiB), a dense numeric sheet is refused at about 31 million cells for `.xls` and 41.9 million for `.xlsb`. The `.xls` grid of 65,536 by 256 (16,777,216 cells) converts there: it is charged 2 GiB for numbers and 3.7 GiB for formula cells.

The refusal names the cells and the charged figure. The figure is rounded up to a tenth, so a budget set to it in whole MiB is accepted.

The charge keeps a margin over the measured peak, so a sheet whose peak is below its budget by less than the margin is refused too:

- In the table under [`.xls`](#xls), cells that hold text or a formula with a string result are charged about 8 to 36 percent above their measured peak.
- A sheet of about a million cells with tens of characters each, or of formulas whose result is a string, can therefore be refused under a budget that is well above its peak. For example, an `.xls` sheet of 1 million cells with 30 single-byte characters each is charged 280 bytes per cell, about 267 MiB. It is refused under a budget of 256 MiB, although it peaks at about 82 percent of that budget.

A conversion also needs a working set of 128 MiB before the sheet is looked at, so the figures matter from a budget of 128 MiB upward.

## Admission of whole-sheet workbook reads

One process admits one whole-sheet workbook read at a time (`acquire_legacy_memory_budget`, `core/src/read/guard/memory.rs`).

The read that holds the slot is checked against the whole process budget (`IQLEB_MEMORY_BUDGET_MB` or the measured budget), not against the memory share of one job in a `--jobs` batch, because no other such read runs while it holds the slot.

- Admitted: when `core/src/read/excel.rs::open` starts, before the workbook is loaded. A second read waits for the slot.
- Held: through loading, every pre-flight, the sheet range and the batch iterator that reads from it.
- Released: when that iterator is dropped, which is when the output has been written or the conversion failed or was canceled.

Listing sheets (`sheets`) takes the slot too, and releases it when the list is built.

### Which readers use the slot

| Reader | Admission |
|---|---|
| `.xls`, `.xlsb`, `.ods` | The slot, through `open` and `sheets` |
| `.xlsx`, `.xlsm` | Streamed without the slot; a workbook the streaming reader cannot take falls back to `open` and the slot |
| Other whole-file readers | Not part of this slot; each is admitted by the process resource arbiter ([Process resource admission](#process-resource-admission)) |

### Tests

`core/tests/legacy_batch_admission.rs` pins this admission with the counting allocator of the other legacy tests. Four large `.xls` files converted at four jobs under a lowered budget hold what one read holds and stay within the budget. Two files converted at one job hold the same, so `--jobs 1` holds no more by that counter.
