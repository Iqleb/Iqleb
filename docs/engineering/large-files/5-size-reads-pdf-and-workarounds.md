# Large files: size reads, PDF resources and workarounds

This page covers how readers charge an allocation whose size comes from the
file, which figure limits that charge, and how PDF resource dictionaries are
reused across pages. It ends with what to do when a file is refused for its
size.

## Charging a size read from a file

A size read from a file is charged before any allocation of that size. A reader
that sizes a buffer from a number in the file calls the API in
`core/src/read/guard/budget.rs` instead of writing its own check. The helpers
do not change a refusal sentence or a threshold of any existing reader.

Many readers call `Budget::for_conversion`, and the Excel readers build a
`Budget` with their own limit. Not every reader uses the API for every size; see
[the known limitation](../../security/security.md#memory-use-is-not-fully-limited).

### The budget and its charges

`Budget::for_conversion(path)` is meant to be created once per conversion. Its
limit is `memory_share()`, the memory share that Parquet, Arrow IPC and
the text pools also read. `IQLEB_MEMORY_BUDGET_MB` replaces the measured figure
(see [Which value is the budget](#which-value-is-the-budget)).

A `Budget` is cheap to clone (a shared atomic counter), and every clone charges
the same total. A charge is therefore cumulative across sheets, pages, row
groups and threads.

`Budget::reserve(stage, bytes)` adds to the total and returns a `Charge`. When
the total would pass the limit, it refuses with `needs-memory`, naming the file,
the stage and the figures in MiB. The sum is checked: a total that would
overflow `u64` is refused, never wrapped, even under a limit of `u64::MAX`.

Dropping the `Charge` gives its bytes back, and nothing else can. The counter
has no public `release`, so a holder cannot release bytes it did not charge, and
a charge cannot be released twice.

### The allocation helpers

| Helper | Charges | Returns |
| --- | --- | --- |
| `charged_vec::<T>(budget, stage, count)` | `count * size_of::<T>()`, with checked arithmetic | A `Charged<Vec<T>>`: the empty buffer with that capacity and its `Charge` |
| `charged_read_exact(reader, budget, stage, count)` | `count` | A `Charged<Vec<u8>>` with exactly `count` bytes read |
| `charged_repeat(budget, stage, unit_bytes, count)` | `unit_bytes * count`, for a structure built from a declared number of items | The `Charge` that the structure's owner holds |

- `charged_vec` and `charged_read_exact` reserve the capacity with
  `try_reserve_exact`, so a failed allocation is a refusal that reports the
  bytes asked for, not an abort.
- In `charged_read_exact`, a short input is an I/O error and the charge is
  released.
- A `Charged` value dereferences to its buffer. Dropping the value, on any
  thread, releases exactly what it charged.

`Charged::keep_charged_for_the_whole_conversion()` hands out the buffer and
leaves its bytes charged for as long as the `Budget` lives. The `Charge` handle
is discarded without giving its bytes back, so nothing releases them later and
the handle does not keep the budget alive. Use it only for memory that lives
as long as the conversion. A per-batch or per-page buffer stays a `Charged`, so
that a long conversion does not run out of budget by counting freed memory.

A `Charged<Vec<T>>` dereferences mutably, so a caller that pushes past the
capacity it charged for is not charged for the growth. A reader must fill the
buffer only up to the count it passed. The helpers do not enforce this rule, so
each call site needs a review for it.

### Which value is the budget

`IQLEB_MEMORY_BUDGET_MB` is the whole memory cap, not a quarter of anything:

| Value of the variable | Effect |
| --- | --- |
| A whole number of MiB greater than zero | It wins over the cgroup limit and the available-memory measurement. The 64 MiB floor does not apply to it: a value of 16 gives a 16 MiB cap. |
| Not set, or empty | The cap is a quarter of the available memory, bounded by the cgroup limit, and at least 64 MiB. |
| Zero, non-numeric or overflowing | The library ignores it and uses the measured cap of the row above. The command line refuses it with exit code 2. |

Two functions read that cap. They differ when the memory is shared or
unreadable:

| Function | Used by | Parallel jobs | Host memory unreadable |
| --- | --- | --- | --- |
| `memory_budget()` through `acquire_legacy_memory_budget()` | The legacy Excel preflights: `.xls` container and span checks, `.xlsb` normalization, the continued-string cap, the cell ceiling for `.ods` and legacy extents, the repeated-text charge and the zip expansion ceiling | The whole cap, as the legacy slot is serialized | 64 MiB |
| The resource arbiter (`process_resources()`, `memory_share()`) | Parquet, Arrow IPC, Avro, the text pools, admission, and `Budget::for_conversion` | The cap divided between the conversions running together. The [checks that take the whole cap](../../reference/formats/tabular/parquet-arrow.md#the-memory-cap), such as that of an Avro schema, are not divided | No cap, so a `Budget` is unbounded |

The variable sets the cap of both functions to the same figure and moves the
legacy Excel thresholds too. Their refusal sentences do not name it.

Without the variable the two figures can differ. This is deliberate:

- The legacy thresholds are derived from the budget (the cell ceiling, the
  charged bytes per cell, the container and span checks), so they cannot be
  computed against an unbounded budget. When the host's memory cannot be read
  they fall back to the 64 MiB floor, which is the conservative bound. The
  arbiter has no thresholds to derive and admits work by its own accounting.
- A whole-sheet read holds the one process-wide slot
  ([Admission of whole-sheet workbook reads](2-resource-admission-and-expansion-ceiling.md#admission-of-whole-sheet-workbook-reads)),
  so several `.xls` conversions in a `--jobs` batch never hold the cap together.
  The whole cap is therefore safe for the read that holds the slot. Dividing it
  by the job count would only refuse sheets that fit.
- Unifying the two functions would change which sheets are accepted or refused.

`core/src/read/guard/legacy_budget_slot.rs` pins the figures. Several threads
each see the whole cap and never hold the slot together. An unreadable host
gives 64 MiB for the legacy readers and an unbounded `Budget` for the arbiter.

The compression-ratio ceiling and the image decode ceiling are fixed and read
neither function.

### The address-space limit

On Linux an address-space limit (`ulimit -v`, `prlimit --as`) is read once per
process from `/proc/self/limits` (`core/src/address_space.rs`, a `OnceLock`).
Apart from the [two callers below](#callers-that-do-not-use-the-bound-figure),
everything that reads the budget above applies the smaller of the budget and the
usable address space. The usable address space is the limit minus a fixed
overhead of 256 MiB (`iqleb_image::usable_address_space`, the helper the image
decoder uses):

| Caller | Address-space limit it applies |
| --- | --- |
| `Budget::for_conversion` and `memory_share()` | The limit divided by the files converting at once |
| `process_resources().limits()` and the legacy `memory_budget()` | The whole limit |

A charge the limit cannot hold is refused with the needs-memory sentence,
instead of the process aborting on `memory allocation of N bytes failed`. The
sentence names the limit that is left, says that the address-space limit
(`ulimit -v`) binds, and advises the `ulimit -v` value in KiB that would allow
the charge. With no limit, or one above the charge, nothing changes.

#### Callers that do not use the bound figure

Two callers do not use the bound figure:

- The image decoder keeps its own sentence and its unbound budget
  (`unbound_memory_share()` and the `memory_budget()` of
  `core/src/convert/resources.rs`, not the legacy function of the same name),
  because it separates a short budget from a short address space itself.
- Admission by the resource arbiter plans against the unbound figure. Its
  `conversion working set` refusal therefore names the memory cap, not the
  address-space figure.

macOS and Windows read no limit.

`cli/tests/address_space_budget.rs` runs a child process under `ulimit -v` for
`convert` and `inspect`. It converts CSV, JSON, Parquet, xlsx, ORC and Avro
byte-identically under 512 MiB and without a limit.

#### The overhead and the allocator's arenas

The 256 MiB overhead covers everything `RLIMIT_AS` counts that is not a charged
buffer: the process's own mappings (binary, libraries, thread stacks) and the
allocator's bookkeeping.

By default, glibc malloc also reserves a 64 MiB arena (`PROT_NONE`, counted in
full) for each thread that allocates, up to eight per core. No fixed overhead
can hold that. When `address_space::read` finds a limit, it therefore calls
`mallopt(M_ARENA_MAX, 1)` (glibc targets only), and no thread reserves a new
arena after that. Each thread reuses an arena that already exists, which is the
main `brk` heap when no other thread allocated first.

`iqleb convert` and `iqleb inspect` read the limit before they start their first
thread (`iqleb_core::share_arena_under_address_space_limit`), so that no thread
has reserved an arena by then. With no limit the arena count keeps glibc's
default.

A single arena serializes small allocations across threads, a cost that only a
limited process pays. It does not move the refusal thresholds: the share is the
limit minus 256 MiB.

`address_space::tests::threads_that_allocate_under_a_limit_leave_the_share_free`
caps a child at its size plus 32 MiB for thread stacks plus a 96 MiB buffer,
lets eight threads allocate at once, and then reserves the buffer. Any arena
beyond the main heap takes 64 MiB of that room, so the reservation fails without
the call.

The test cannot tell a limit of 1 from 2: libtest runs the child's test on its
own thread, so two arenas exist before the read, and glibc reuses them under
either limit. A process holding only the main heap at the read maps one more
64 MiB arena with a limit of 2.

#### Measured effect of the single arena

Measured with the release CLI (Linux x86_64, glibc, 4 CPUs) converting a
137.8 MiB, 2,000,000-row CSV to Parquet:

| Build | `ulimit -v` in KiB | Result |
| --- | --- | --- |
| Without the `mallopt` call | 350000 | 5 of 5 runs aborted with `memory allocation of N bytes failed` |
| Without the `mallopt` call | 300000, 320000, 400000, 450000 and 524288 | Converted, in a single run at each |
| With the `mallopt` call | 280000, 300000, 320000, 340000, 350000, 360000, 380000, 400000, 450000 and 524288 | Converted, in 3 runs at each |

In the aborted runs six threads had reserved four arenas (256 MiB, the whole
overhead), and the next `mmap` failed with `ENOMEM`. With the call, no arena was
reserved after the read, and the 350000 output is byte-identical to the
unlimited one.

The moment of the read matters too:

| When the CLI reads the limit | `VmSize` at the read | Threads at the read |
| --- | --- | --- |
| After the Ctrl-C and progress-spinner threads start, each with a reserved arena | 186 MiB | 3 |
| Before the first thread starts, as the CLI does | 54 MiB | 1 |

With the early read, `strace` shows no arena reservation in the whole conversion
of a two-row CSV to Parquet under `ulimit -v 524288`. Without a limit the same
conversion starts five threads and reserves four arenas.
`cli/tests/address_space_arenas.rs` traces both cases, and `inspect` of an
`.xlsx`. It needs strace like the
[offline socket guard](../../security/offline-socket-guard.md#when-strace-is-unavailable).

#### Jobs under an address-space limit

The same limit caps the jobs (`ResourceArbiter::map`,
`address_space::max_jobs`). A batch runs at most `limit / (256 MiB + 64 MiB)`
files at once, and at least one, so every share keeps 64 MiB after the overhead
when more than one file runs. A limit of 512 MiB runs one file at a time, 1 GiB
runs three and 2 GiB runs six.

Without the cap, a default-jobs batch under 512 MiB runs two files. Each share,
`limit / 2 - 256 MiB`, is then 0 and the `Budget` is 1 byte, so Parquet, ORC and
other charging readers refuse files that convert alone.

A file that does not fit even alone is refused with the needs-memory sentence.

`cli/tests/address_space_jobs.rs` converts a Parquet, a JSON and an ORC pair
under `ulimit -v 524288` with default jobs, with `--jobs 1` and without a limit,
and compares the outputs.

### The capped child of the nested-text test

`core/tests/parquet_nested_text_charge.rs` proves the charge of nested Parquet
text with an address-space cap, not with a measurement. Each capped test runs
again in a child process that sets `RLIMIT_AS` to its current size plus
`HEADROOM` and then converts.

`RLIMIT_AS` counts every mapping, reserved or touched, so the cap is only a
statement about Iqleb when the allocator's own reservations are out of it. Two
rules keep it that way: the child's allocator is pinned, and `HEADROOM` is
derived from the fixture.

#### The pinned allocator

`pinned_child` in `core/tests/common/capped_child.rs` sets `GLIBC_TUNABLES` to
one arena (`glibc.malloc.arena_max=1`) and a fixed mmap threshold
(`glibc.malloc.mmap_threshold=131072`, glibc's starting value). All threads then
share the `brk` heap, and every buffer of 128 KiB or more is its own mapping,
whatever was freed before. The variable is glibc's; the helper is
`cfg(target_os = "linux")`.

With glibc's defaults each allocating thread reserves a 64 MiB arena, and the
threshold rises to the size of the last freed mapping. The same buffer is then a
separate mapping in one run and part of a reservation already counted in the
next.

Measured with those defaults and a 300 MiB headroom, the list test peaked
5.5 MiB under the headroom, of which 192 MiB were three arena reservations.
Whether the last 50 MiB buffer fitted depended on the size of the test binary:
0 of 30 runs failed plain, and 15 of 30 failed with `LD_PRELOAD` of an unused
`libanl.so.1`, which moves the cap by a few pages.

#### The headroom is below the fixture's text

| Constant | Formula | Value |
| --- | --- | --- |
| `TEXT`, the decoded text of the one column | `ROWS * WIDE` | 307,200,000 bytes, 293 MiB |
| `HEADROOM` | `TEXT - TEXT / 8` | 268,800,000 bytes, 256 MiB |

A reader that does not charge nested text asks for the column in one piece:

- Without the dictionary hint for text in lists or in structs, the first failed
  request is 419,430,400 bytes.
- Without the compaction in `expanded`, it is exactly `TEXT`.

No placement lets a request of `TEXT` or more fit under a cap below `TEXT`, so
the proof does not depend on what else is mapped. The eighth is the margin under
`TEXT`.

The charging reader needs far less. At this headroom the list test peaks 83 MiB
above the child's starting size and the struct test 95 MiB, and both still pass
at 170 MiB.

A headroom of 300 MiB is not used because it is above `TEXT`: a request of
`TEXT` can be placed under it. A reader without the charge then fails only on
the sum of its buffers and of whatever else is mapped, 192 MiB of arena
reservations included.

The struct test counts the rows of its CSV output through a buffered reader.
Reading the output whole needs `TEXT` bytes in one buffer, in the test's own
code, which is the request the cap exists to refuse.

#### The share under the cap

Under the cap the share is the address-space figure, not the budget the test
passes. The child's limit is its starting size (89 MiB for the measured test
binary) plus `HEADROOM`, and the share is that limit minus the 256 MiB overhead.
That gives 89 MiB for both converting tests, whose `IQLEB_MEMORY_BUDGET_MB` is
160 and 320. This figure limits what the readers charge. Admission
[uses the unbound figure](#callers-that-do-not-use-the-bound-figure), so its
refusal names the budget the test passes.

The refusal test does not depend on the cap for its verdict. Its file is refused
before any decode with `conversion working set requires 256 MiB; limit is 160
MiB`, and its peak stays at the starting size. The sentence is the same with
glibc's default allocator settings and a headroom of 300 MiB.

#### When the cap starts to fail

Never raise a cap that starts to fail, and never retry the test. The failing
request and the mappings at that moment
(`strace -f -e trace=mmap,munmap,mremap,brk`) say whether Iqleb or the allocator
took the space.

### The other capped children

The core tests that cap a child's address space were measured on Linux x86_64
with glibc 2.39 and a debug build. An arena reserved before the cap is set is
part of the starting size, so it does not count against the cap and gives the
child up to 64 MiB of room that no test states.

Two kinds of test need special treatment: those with less than one arena
(64 MiB) between the peak and the cap, and those whose cap is above the request
that their defect makes. The caps and peaks in this table are in MiB above the
starting size, measured with the default allocator and before the treatment in
the last column:

| Test | Measured cap | Measured peak | Treatment |
| --- | --- | --- | --- |
| `columnar_dictionary_expansion`, one wide value | 300 | 292 | Pinned, with a cap of `TEXT - TEXT / 8`. A cap of 300 is above `TEXT` (293). The peak was the test's own read of the whole CSV, and the test passed without a count when that read did not fit, so the rows are counted through a buffered reader. |
| `caption_line_split_memory`, at N | 72 | 59 | Pinned, with a cap of 16. A list of all lines needs 32, which a cap of 72 lets through. At 8N the cap is 72 and the list needs 256. |
| `parquet_reader_row_charge`, many short rows | 110 | 87 | Pinned. The product sets 256 aside, and without the pinned child the limit is above that only because an arena is part of the starting size. |
| `parquet_text_lookup_memory` | 128, 192 | 108, 132 | Pinned, with the same caps. The peak is real use, 108 and 148 when pinned, and is the same in every run. |
| `markdown_tree_bound_memory`, titled links at the bound | 700 | 672 | Not pinned. The conversion also uses the arena that was reserved before the cap, so a pinned child needs a higher cap. The peak was the same in every run. |

`declared_size_preflight` uses a total cap of 704 MiB. Its files declare 1 GiB
for one page and 200 million list elements (763 MiB), so neither request can be
placed, and the 256 MiB budget still decides. A total cap of 3 GiB is too high:
both requests fit under it, and the tests accept two kinds of refusal.

The other tests keep at least 64 MiB and need no treatment. Each expects the
refusal itself or a conversion that succeeds. `parquet_declared_value_memory`
accepts both results.

A new test of this kind uses `pinned_child` and
`cap_address_space_above_overhead`. The product subtracts
`ADDRESS_SPACE_OVERHEAD_BYTES` from the limit, so the helper reserves that much
before it sets the cap. Without the reservation the memory budget of the child
depends on the size of the test binary.

The [nested-text test](#the-capped-child-of-the-nested-text-test) uses
`cap_address_space_above_current` instead. With the overhead reserved, its list
test may use its whole budget of 320 MiB and stays only 8 MiB under the cap.

### How `iqleb-image` charges

`iqleb-image` is a separate crate and cannot reach the helpers in `core`. It
uses a charge callback, bound from `core/src/image.rs` next to the other budget
sources (`set_charge_source`). The alternative, moving `Budget` to a crate both
depend on, would add a workspace member and change `Cargo.lock`; the callback
needs neither.

The callback takes the bytes of one allocation and returns `Ok(())` or a
`ChargeShortfall { required, limit }`. Core answers it from a fresh
`Budget::for_conversion` (`Budget::shortfall`), so the limit is `memory_share()`
and the figures are the ones the `core` helpers refuse with. Without a bound
source the limit is `MAX_DECODE_ALLOC_BYTES`.

The check is stateless: it compares one allocation with the limit and holds
nothing. Unlike a `Charged` buffer, it does not add up across the allocations of
one conversion. The decoder `Limits` charge the decoded pixels; the callback
covers the buffers sized by a number in the file.

`iqleb-image/src/charge.rs` holds `charged_vec` and `charged_read_exact`, the
names `cargo xtask alloc-lint` recognizes, and is exempt from the scan like
`budget.rs`. That command scans `core/src` and `iqleb-image/src` for allocations
whose size is not bounded by a constant or charged by a helper. It fails on a
site that is not in the allow-list, `.agents/policy/alloc-lint-allowlist.txt`.
[The alloc-lint check](../../ci/local-preflight.md#the-alloc-lint-check) gives
the rules and the form of an entry.

A refusal travels out of an `io` path as an `io::Error` carrying the refusal.
`guard::limit_rejection` turns it into `ImageMemoryDetail::Charged`, which core
maps to the same `needs-memory` detail as `too_large`:
`<stage> requires <N> MiB; limit is <M> MiB`.

- The frame iterators route a charge refusal through `guard::charge_rejection`.
- The optional TIFF repairs in `TiffPageReader::new` treat any other read error
  as "no repair", but pass a charge refusal on instead of dropping it.

#### Charged buffers

- In `tiff_pages/ifd.rs`: the directory table, strip byte counts and tag value
  reads.
- In `tiff_pages/lossless_page.rs`: the directory table, overlay, chunk and page
  buffers.
- The wide animated PNG chunk read (`APNG chunk`) and the animated WebP frame
  payload read (`animated WebP frame`). Both use `charged_read_to_end`, which
  charges the declared length and then reads up to it, so a short chunk reads
  short and is not an I/O error.
- The whole-file copy a JPEG color repair makes (`guard::colour_corrected`, when
  an Adobe segment needs a patch). It charges the file length as
  `JPEG colour repair` before it reads the file.

#### Buffers on the allow-list

Some sites keep an entry in the allow-list of `cargo xtask alloc-lint`. Every
`iqleb-image` entry carries its own reason:

- The site is bounded by a constant, a stack array, a `u16` length or the file
  length.
- The decoder `Limits` already charge the buffer: `Limits::reserve` itself, the
  GIF frame buffers inside `composition_bytes`, and the TIFF palette and plane
  copies inside `working_bytes`.
- The buffer is a row of an image already decoded.

## PDF resource dictionaries shared by many pages

A PDF page names its fonts, forms and marked-content properties through a
`/Resources` dictionary, and many pages usually share one. The reader builds the
name table of each of the `/Font`, `/XObject` and `/Properties` categories from
the dictionary text. The other resource categories (`/ExtGState`, `/ColorSpace`,
`/Pattern`, `/Shading`) are not read per page.

### When a name table is kept

`CategoryCache` in `core/src/rich_content/pdf/structure/page_attrs.rs` keeps the
tables. A dictionary is keyed by where it sits in the file:

- A table is kept across pages only once the same dictionary is looked up on a
  later page.
- A dictionary looked up more than once on one page has its table kept from the
  second lookup, so one page builds it at most twice. That table is released
  when a later page next looks a dictionary of that category up, unless that
  lookup is for the same dictionary, which keeps it.

A document whose pages each have their own dictionary therefore keeps nothing
from one page to the next, and its peak memory is that of a reader without the
cache.

A dictionary shared by many pages is walked twice and then reused. Its work is
proportional to its size once, plus the names each page uses, instead of its
size once per page. That holds while no more than 64 distinct shared
dictionaries are in rotation. Beyond that, the oldest table is dropped before
its dictionary comes round again, so each page walks its dictionary as it would
without the cache. The conversion is still correct and still finishes.

### How the kept tables are charged

The PDF budget (`PdfBudget`) is separate from the `Budget` of the
[first section](#the-budget-and-its-charges). Its limits are fixed and do not
depend on `memory_share()` or `IQLEB_MEMORY_BUDGET_MB`. The retained-bytes limit
is 512 MiB for one document and counts the bytes that the parser keeps. An
object charge adds one object and its bytes, and a retained charge adds bytes
only. The [pinned limits](../../security/document-processing/02-pinned-limits.md)
list the other PDF limits.

Every kept table is charged to the PDF budget (`PdfBudget::cache_reserve`) at
twice the size of its entries, plus 16 bytes per entry, plus its names. The
cache has these bounds:

- It never holds more than one eighth of the retained-bytes limit, 64 MiB.
- It never leaves less than a quarter of that limit, 128 MiB, free.
- It never holds more than 64 tables. The oldest is dropped first, and all are
  dropped with the document.

A table that does not fit is not kept, and the page reads its dictionary
directly.

The cached bytes are not part of what the limit refuses. When a retained or
object charge would exceed the limit only because of the cached bytes, the
budget drops the cache (the tables are released at the next lookup) and checks
again against the whole limit. Only the retained bytes can refuse a conversion.

A page whose invisible text is read in a second pass keeps the cache charge,
because restoring the budget leaves the cached bytes alone.

### Remembered category lookups

Finding a category in a `/Resources` dictionary (`dictionary_entry`) is
remembered from its first lookup:

- The answer for a dictionary of at least 256 bytes is kept.
- At most 4096 answers are kept at a time. When that number is reached, the next
  new answer drops all of them first.
- A key longer than 64 bytes is never kept.
- The remembered answers are dropped with the document.

A smaller dictionary is scanned on every lookup, which costs at most 256 bytes a
time whatever the number of pages.

## Working around it

### A file refused for memory

Most `needs-memory` refusals give the figure of the limit that was too small.
What helps depends on that limit:

- The memory share: convert the file alone or with `--jobs 1`, because the cap is
  divided between the conversions running together.
- The memory cap: close other apps and try again, or set
  `IQLEB_MEMORY_BUDGET_MB` to a larger number of MiB. See
  [Conversion memory](../../reference/formats/tabular/parquet-arrow.md#conversion-memory).
- The address-space limit: raise `ulimit -v` to at least the value in KiB that
  the sentence gives.

Some limits do not grow with the cap. For Parquet output, a cap above 640 MiB
does not raise the [column limit](../../reference/formats/tabular/parquet-arrow.md#wide-tables-in-parquet-output)
or the [metadata allowance](../../reference/formats/tabular/parquet-arrow.md#many-rows-of-a-wide-table).
The PDF limits are [fixed](#how-the-kept-tables-are-charged) too: a PDF over the
retained-bytes limit needs to be split into smaller files first.

### A workbook over the cell ceiling

If an `.xls`, `.xlsb` or `.ods` workbook trips the
[cell ceiling](3-workbook-cell-ceiling.md), the data itself is fine. It needs to
reach Iqleb in a shape that fits in memory. The options, cheapest first:

- Export a smaller range or split the workbook in the tool that produced it,
  then convert the parts.
- Convert to a streaming format upstream. If the source can emit CSV or JSONL
  instead, Iqleb reads that in flat memory at any size. A large export is best
  delivered as CSV to begin with.
- Select a single, smaller sheet with `--sheet` if only one sheet in a large
  `.xls` or `.xlsb` workbook is oversized. An `.ods` opens every sheet before
  selection, so split or export that workbook instead.
- Save as `.xlsx` or `.xlsm` if the source tool can. The streaming
  reader of that format has no cell ceiling that depends on memory (see
  [how each format declares its size](3-workbook-cell-ceiling.md#how-each-format-declares-its-size)).
  Fixed limits on the extent of a sheet still apply (see
  [workbook limits](../../reference/formats/tabular/workbook-limits.md)).
  The fixed 32 GiB ZIP declared-size guard is the remaining archive backstop,
  and no ordinary workbook reaches it.

### An image over the decode ceiling

An image that trips the decode ceiling has no equivalent workaround inside
Iqleb: resizing is editing, which Iqleb deliberately does not do (see the
README's [What Iqleb Is Not](../../../README.md#what-iqleb-is-not)). Reduce the
dimensions in an image editor first, and convert the result.
