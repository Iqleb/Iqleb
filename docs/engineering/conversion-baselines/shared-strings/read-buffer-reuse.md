# Reusing the shared-string read buffer

This record compares two ways to read the shared strings that the [cache](bounded-cache.md#bounded-shared-string-caching) does not serve: an 8 KiB `BufReader` allocated for every such lookup, and one buffer reused for a whole sheet pass.

The XLSX reader uses the second. Each sheet pass reads all of its misses through one buffer, created on the first miss of the pass and freed when the pass ends. [Reusing the read buffer](../../shared-string-caching.md#reusing-the-read-buffer) explains why that is safe.

The fixtures and the command are those of [bounded shared-string caching](bounded-cache.md#fixtures), whose [results](bounded-cache.md#results) also define discovery, convert and the allocation figures. Both builds have the cache.

## Results

The host is the one in the [validation record](../4-validation-record.md#validation-record), with three runs per build, alternating prebuilt binaries.

The reused buffer is not a speed change. With each fixture divided by the control within its run, every row's speedup is 1.00x–1.02x. Only the conversion of `table_unique` separated in every run, by 1.7%.

The machine ran slower than in its own warm-up for a cause that was not isolated, so the absolute times cannot be set against those of the [cache record](bounded-cache.md#results).

What the reused buffer removes is allocator traffic. Allocation counts and peaks repeated exactly across runs. Each cell with an arrow goes from a buffer per lookup to a buffer per pass, and the last column is the change of the peak:

| Fixture | Convert allocations | Convert allocated bytes | Discovery allocated bytes | Discovery peak change |
|---|---:|---:|---:|---:|
| table_repetitive | 1,301,537 → 1,301,514 | 59,893,660 → 59,705,234 | 43,288,223 → 43,099,807 | 0 |
| table_moderate | 1,310,509 → 1,309,006 | 75,331,501 → 63,018,925 | 57,732,442 → 45,419,866 | 0 |
| table_unique | 1,856,621 → 1,747,476 | 975,920,422 → 81,804,582 | 858,959,811 → 53,710,787 | +8,192 B |
| inline_control | 1,181,363 → 1,181,363 | 59,912,076 → 59,912,086 | 43,280,232 → 43,280,232 | 0 |

Bytes fall by exactly 8,192 for each allocation removed. The one peak that rises is the single buffer per pass that the design keeps, accounted [apart from the cache](../../shared-string-caching.md#accounting-the-four-costs-separately). No conversion peak moved.

### Correctness

These tests pin what a reused buffer has to keep:

- `a_zero_byte_cache_budget_resolves_without_caching`
- `every_entry_resolves_the_same_whatever_order_it_is_read_in`
- `a_resolution_that_fails_partway_leaves_the_next_one_whole`
- `a_walk_abandoned_partway_leaves_the_next_walk_resolving_every_string`
- `cancelling_a_workbook_conversion_partway_keeps_the_destination_and_the_next_one_whole`
- `the_read_buffer_is_accounted_apart_from_the_index_the_spool_and_the_cache`

Two deliberate faults check the tests. Seeking the file under the buffer instead of the buffer itself fails four of them. Creating the buffer before the first miss fails the last one.

### Rejected alternatives

- A buffer per table rather than per pass. Each read of a sheet takes two passes: pass 1 infers the column types, and pass 2 decodes the values. Measured: it saves one allocation where pass 2 misses. Where pass 2 does not miss, it raises the discovery peak by 8,248 bytes, because the buffer is then still alive at the peak.
- Keeping the event buffer, into which the XML parser reads each event of an entry, for a whole pass instead of one lookup. It keeps the capacity of the largest event it has read, so after one large entry a pass could hold as much as the 16 MiB per-entry budget. Not measured.
- Serving a nearby miss from what the buffer already holds. Every seek is absolute on purpose, so no read can start from bytes buffered for another entry. Not measured.

### Scope of the claim

These are warm-filesystem-cache measurements of four synthetic workbooks on one host. Where most lookups miss the cache, the build with the reused buffer allocates more than 90% fewer bytes, makes about 6% fewer allocations, and runs at most about 2% faster. No aggregate or product-level speedup figure is claimed.
