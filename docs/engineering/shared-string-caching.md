# Bounded shared-string caching

This page describes how the XLSX reader resolves shared strings: the bounded cache in front of the spooled table, the read buffer behind that cache, what both may cost, and why they are built this way.

An `.xlsx` workbook does not store a string cell's text in the sheet. It stores an index into `xl/sharedStrings.xml`, a table of `<si>` elements, and every string cell in the workbook points into that one table.

Iqleb's reader never holds that table in memory. It spools the part to a temporary file and indexes the byte offset of each `<si>`. To resolve index *n*, it seeks to `offsets[n]` and parses that one XML fragment again. The reader's memory therefore stays flat on a workbook whose string table is larger than RAM. The spooled copy on disk is bounded by a [ratio ceiling](#accounting-the-four-costs-separately), not by a fixed size.

## What resolution costs without a cache

Without a cache and without a reused buffer, each resolution does the same work, however many times the same index is asked for:

- one `seek` on the spooled file
- a new `BufReader`, whose default 8 KiB buffer is a heap allocation
- a new `quick_xml::Reader` over it
- one `read_event_into` and, for a non-empty `<si>`, a `concat_runs` walk over the element's `<t>` runs, unescaping into a new `String`

The two allocations dominate that cost, not the seek. The spooled part is in the operating system's page cache after indexing, so the read rarely reaches the disk, while the 8 KiB buffer is allocated and freed on every call.

There are more calls than cells, because the reader walks the sheet part twice and both passes resolve every string cell they see:

1. Pass 1 infers column types, widths and timestamp precision on the calling thread.
2. Pass 2 decodes and emits batches on a spawned worker.

A sheet with 60,000 string cells therefore issues 120,000 `resolve` calls in one conversion. The separate schema scan that `convert()` makes before it converts JSON and similar record formats does not apply to a workbook, because pass 1 already finds the column types. On the benchmark corpus an uncached reader made roughly 900 MB of transient allocation per fixture, for a table whose entire distinct vocabulary was 112 bytes.

## Which fixtures measure the cache

A workbook that Iqleb writes does not reach this code. The XLSX writer uses `rust_xlsxwriter`'s constant-memory worksheet, which emits `t="inlineStr"` cells and no `xl/sharedStrings.xml` part. The benchmark fixtures `shared-repetitive.xlsx` and `shared-unique.xlsx` are produced by `convert()`, so they have no shared-string table. Measured against them, a shared-string cache showed a few percent of movement in both directions, all of it host noise on a path that never ran.

The fixtures that exercise the cache are written with a plain worksheet, so a real table is emitted. They span the reuse spectrum behind the same 60,000 references:

| Fixture | Distinct strings |
|---|---:|
| `shared-table-repetitive.xlsx` | 20 |
| `shared-table-moderate.xlsx` | 1,500 |
| `shared-table-unique.xlsx` | 56,942 |

`shared-repetitive.xlsx` stays in the benchmark as an inline-string control. It has the same rows and the same vocabulary as the repetitive fixture but no shared-string table, so any movement it shows is host drift and not a cache effect.

The figures with and without the cache are in [`bounded-cache.md`](conversion-baselines/shared-strings/bounded-cache.md#bounded-shared-string-caching).

## The budget, and why it is small

`MAX_SHARED_STRING_CACHE_BYTES` is 1 MiB per `SharedStrings`, that is, per in-flight XLSX conversion. It is deliberately much smaller than the ceilings around it, which are 32 MiB for the offset index and the ratio ceiling for the spooled part.

The reason is that conversions run concurrently. `map_conversions` admits as many jobs as the host's CPU and memory arbiter allows, so this constant is multiplied by the batch width, not paid once. At 1 MiB a 32-job batch adds at most 32 MiB. At 4 MiB the same batch adds 128 MiB, a real cost on a small machine for a cache whose benefit saturates early.

It saturates early because the shape that benefits most needs the least room:

- A repetitive workbook's whole vocabulary fits in kilobytes, so 1 MiB holds all of it and the hit rate is effectively total.
- A near-unique workbook cannot be held at any budget worth paying for. It still gets a partial benefit, because whatever the cache admitted during pass 1 is there for pass 2.

The budget is accounted, not assumed. `cache_entry_bytes` charges each entry `CACHE_ENTRY_OVERHEAD_BYTES` (96) plus the string's own length. The 96 bytes are a deliberate over-estimate of what an entry costs: a `String` header, a `u32` key and `HashMap`'s own per-slot overhead at worst-case occupancy, plus room for the allocator rounding a short string's buffer up.

Over-charging makes the accounted budget an upper bound on real memory. Measured on the near-unique fixture, the cache's real peak contribution was roughly 60% of its accounted budget. With an under-estimate the constant would not bound real memory.

## Freeze on full, rather than evict

The cache admits an entry only when its charge fits in what is left of the budget, and it keeps every entry it has admitted. It never evicts.

FIFO eviction, which admits every entry and drops the oldest to make room, is the obvious alternative. It is not used, because it measured 4.5–7.2% slower than the uncached reader on the near-unique fixture. On that workload every index is distinct, so every lookup misses, and each miss still pays for a hash, an insert, a `String` clone, a queue push and an eviction. That is a real cost on a real workbook shape, for a benefit that the shape can never collect.

With freeze-on-full, a miss on a full cache costs one failed hash lookup and a size comparison: no insert, no clone, no eviction bookkeeping. The floor is the uncached path plus a lookup that fails in constant time. The near-unique fixture shows a small improvement over the uncached reader instead of a regression, because the entries admitted before the freeze still serve pass 2 hits.

What freeze-on-full gives up is adaptivity. A workbook whose first 1 MiB of distinct strings is never referenced again, and whose later strings are referenced constantly, keeps the wrong entries. That is a real shape, and this design serves it no better than no cache. It does not serve it worse, which is the property that matters: the reader must not become slower on any workbook to become faster on some.

## Where the cache lives

`SharedStrings` is built on the calling thread for pass 1, behind an `Arc`, and pass 2 takes that `Arc` to its worker thread. The type must therefore be safe to send and share between threads. When one workbook is read for several sheets (`--sheet all`), one `Arc<SharedStrings>` is memoized for the workbook and shared by every reader of it.

Both passes hand the sheet walker a shared `&SharedStrings`, and each walk resolves through a `SharedStringReader` that borrows it.

- The cache is behind a `Mutex` (`SharedStrings::cache`), locked briefly in `SharedStringReader::resolve`.
- The read buffer needs no lock, because it belongs to the reader and `resolve` takes the reader by `&mut self`.

## Accounting the four costs separately

A shared-string table has four independent memory or disk costs, bounded by four different rules:

| Cost | Bound | Grows with |
|---|---|---|
| Offset index | 32 MiB (`MAX_SHARED_STRING_INDEX_BYTES`) | Number of `<si>` entries, 8 bytes each, including the record of which entries were already read |
| Spooled part | `min(max(64 MiB, 500 x the part's compressed size), 32 GiB)` (`guard::expansion_ceiling`, `xlsx_stream/parts.rs`) | Size of `xl/sharedStrings.xml`, declared and actually decoded; on disk, not in memory |
| Resolved cache | 1 MiB (`MAX_SHARED_STRING_CACHE_BYTES`) | Distinct strings actually resolved, until it freezes |
| Read buffer | 8 KiB (`SHARED_STRING_BUFFER_BYTES`) per sheet pass | Nothing: fixed size, allocated on the pass's first cache miss and freed when the pass ends |

The record of which entries have already been read is one spare bit of each entry's offset, so resolving allocates nothing for it.

The costs are kept separate rather than folded into one number because they behave differently:

- The index is proportional to the table and unavoidable.
- The spool is on disk.
- The cache is optional and capped below what the workbook could demand.
- The buffer is a fixed cost that belongs to one sheet pass rather than to the table. The two passes run one after the other, so a conversion holds at most one buffer at a time.

## What the cache does not change

The cache sits in front of `read_entry`, not around it, so a miss does everything that an uncached read does.

Errors are never cached. An out-of-range index, a missing backing file and an offset that does not point at an `<si>` fail with the same messages as without a cache. A failed resolve leaves the cache untouched, so a bad index stays an error however many times it is asked for.

The spool's ceiling is enforced while the part is copied, and the 32 MiB index budget and the 16 MiB budget for each `<si>` while it is indexed. All three apply before any resolve happens. A workbook past any of them is refused as `read-failed` with the detail tag `workbook-over-limit`; the messages are in [Shared-string table](../reference/formats/tabular/workbook-limits.md#shared-string-table). An entry larger than the whole cache budget resolves normally and is never admitted.

The limit on [text copied from shared strings](../reference/formats/tabular/workbook-limits.md#text-copied-from-shared-strings) is charged on every resolve, whether or not the cache serves it.

A cached index returns the same text that its first read returned. The benchmark checks this end to end, outside timing: it decodes every fixture back to CSV and compares all 60,000 string cells with the corpus generator.

`from_temp_file_bounded` takes the cache budget as a parameter. At 0 the cache admits nothing and the reader behaves as an uncached one, which makes the cache's contribution separable in a test and not only in a benchmark.

## Reusing the read buffer

Each sheet pass resolves through one `SharedStringReader`. It creates a single `SHARED_STRING_BUFFER_BYTES` (8 KiB) buffer on the pass's first cache miss, reads every later miss in that pass through it, and frees it when the pass ends. A pass that never misses never allocates it.

The buffer covers the cost that the cache alone leaves: an 8 KiB `BufReader` allocated on every miss. For the repetitive shapes the cache removes nearly all of those calls, so the cache alone cuts allocation churn by roughly 95%. For the near-unique shape most calls still miss, so the cache alone improves that fixture's allocated bytes by single digits rather than by an order of magnitude.

### Why reuse is safe

A result cache is safe because a resolved string never changes. A reused buffer is mutable state carried from one call to the next, so its safety rests on other properties:

- Every read starts with a seek to the entry's absolute offset. `BufReader` discards what it holds when a seek to an absolute position succeeds, so no read can start from bytes buffered for another entry. A failed seek returns its error before anything is read.
- A failed read leaves nothing behind. A resolve that fails partway through an entry, for example on an unknown entity after 12,000 bytes of text, stops with the buffer in the middle of that entry. The next miss's seek discards it. Only a completed read is admitted to the cache, so the failure is not cached either.
- The buffer never outlives its pass. Its owner is the pass's `SharedStringReader`, a local of `walk_sheet_bounded`, not `SharedStrings`. The buffer is freed with the pass however the pass ends: finished, refused, abandoned by `inspect()` once it has its sample, stopped because its consumer went away, or torn down by a cancellation. A later pass starts without one. A conversion canceled partway keeps the user's destination and leaves the next conversion of the same workbook whole.
- Freezing is not affected. The cache is consulted before the buffer and admits only completed reads, so the buffer changes how a miss is read, not which lookups miss. At a zero-byte budget every lookup misses, and all of them resolve through one reused buffer.

### Why the buffer belongs to a pass

The buffer belongs to a pass rather than to `SharedStrings` because of pass 2. On a workbook whose vocabulary fits the cache, pass 1 fills the cache and pass 2 never misses, so a buffer that lived as long as the table would sit unused through pass 2.

Measured, a variant that kept one buffer per table compares as follows:

- It raised `inspect()`'s peak by 8,248 bytes, the buffer and the field holding it, on both fixtures whose vocabulary fits.
- It saved one allocation, and only where pass 2 misses too.

Scoped to a pass, the buffer is freed before pass 2 starts, and the peaks of those fixtures do not move. Neither design moves a conversion's peak, which is evidently reached while no shared-string table is alive.

### What a miss still allocates

A miss still allocates per call: `quick_xml::Reader`'s record of the elements it has open, the event buffer, the resolved `String`, and the copy that the cache keeps when it admits one.

The event buffer stays per-call on purpose. It grows to the largest event it has read, so keeping it for a pass could hold as much as the 16 MiB per-entry budget after one large entry. That is a worse trade than the few small allocations it would save.

The figures with and without the reused buffer are in [`read-buffer-reuse.md`](conversion-baselines/shared-strings/read-buffer-reuse.md#reusing-the-shared-string-read-buffer).

## Implementation

| File | Holds |
|---|---|
| `core/src/read/excel/xlsx_stream.rs` | The two passes |
| `core/src/read/excel/xlsx_stream/parts.rs` | Spooling `xl/sharedStrings.xml` to a temporary file |
| `core/src/read/excel/shared_strings.rs` | The offset index, the cache and the read buffer |
| `core/src/read/excel/sax/walk.rs` | The sheet walker, `walk_sheet_bounded` |
| `core/src/write/xlsx/parts.rs` | The writer's constant-memory worksheets |

Each offset is a `u64` in an `AtomicU64`. `SecondPass` holds the `Arc<SharedStrings>` that goes to the worker, and pass 2 borrows the table from it through `SheetContext`. If the worker thread cannot be started, pass 2 runs on the calling thread.

## Tests

Two accessors exist only in test builds. `SharedStrings::resources()` reports the index, the spool and the cache, and `SharedStringReader::buffer_bytes()` reports the read buffer.

| Test | What it checks |
|---|---|
| `the_index_the_spool_and_the_cache_are_accounted_separately` | Warming the cache moves its figure without moving the index or the spool |
| `the_read_buffer_is_accounted_apart_from_the_index_the_spool_and_the_cache` | The buffer is zero before a pass's first miss and exactly one buffer after each miss that follows. The cache's figure is exactly what its admitted entries are charged, while the index and the spool do not move. A later pass that the cache serves entirely never allocates a buffer. |
| `xlsx_reader_resolving_holds_bounded_memory_at_n_and_8n` | Resolving allocates nothing for the record of entries already read |
| `an_out_of_range_index_stays_an_error_once_the_cache_is_warm` | Errors are not cached |
| `an_entry_larger_than_the_whole_cache_budget_is_never_admitted` | A very large entry resolves and is not admitted |
| `a_repeated_index_resolves_to_the_same_text_as_its_first_read` | A cached index returns the same text |
| `a_zero_byte_cache_budget_resolves_without_caching` | At a zero-byte budget, every lookup resolves through one reused buffer |
| `every_entry_resolves_the_same_whatever_order_it_is_read_in` | Entries resolve the same forwards, backwards, repeatedly and around an entry larger than the buffer |
| `a_resolution_that_fails_partway_leaves_the_next_one_whole` | A failed read does not affect the next one |
| `a_walk_abandoned_partway_leaves_the_next_walk_resolving_every_string` | A later pass starts without a buffer and resolves every string |
| `cancelling_a_workbook_conversion_partway_keeps_the_destination_and_the_next_one_whole` | A canceled conversion keeps the destination, and the next conversion is whole |
