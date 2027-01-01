# Parquet delta-length walk: cost and page-size cap

This page covers the check of delta-encoded Parquet pages: which pages it reads, what it costs, and why that cost is accepted.

The page-header walk (`core/src/read/parquet_guard/pages.rs`) checks the length
streams of every `DELTA_BINARY_PACKED`, `DELTA_LENGTH_BYTE_ARRAY` and
`DELTA_BYTE_ARRAY` data page before the `parquet` crate decodes it. It also sizes
the decoder's batches from the widest value it finds. To do so, the check reads
the page again, inflates it again and walks it.

The `parquet` crate does not refuse every page whose lengths contradict one
another. In a `DELTA_BYTE_ARRAY` page, it takes a negative prefix length as 0 or
as a shorter prefix, and cuts one that is longer than the previous value.
Without the check, such a damaged file converts with exit code 0 and altered
strings. [Delta-encoded
pages](../reference/formats/tabular/parquet-arrow-limits.md#delta-encoded-pages)
lists what the check refuses.

## Page-size rule

A delta page is read, inflated and walked when its stored size plus its
inflated size is at most the conversion's memory budget. This is the same value
the walk charges every page against (`IQLEB_MEMORY_BUDGET_MB`). Both buffers
exist only while that page is walked.

A page over the budget is left to the decoder. When it is a byte-array page, the same
pass refuses it for the same budget (`needs-memory`), so that case loses no
protection that matters.

Smaller caps apply to two other checks of the same pass:

- The first-page level comparison reads a page only when its stored size and its
  inflated size are each at most 2 MiB (`MAX_CHECKED_PAGE_BYTES`).
- List-row counting uses twice that, 4 MiB. In a compressed version 1 page the
  limit covers the stored size plus the inflated size. In an uncompressed or
  version 2 page it covers only the repetition levels, the part that is read.
  Where the pass also counts the rows of a list column to size its batches, the
  limit is the memory budget instead.

### Why there is no 2 MiB cap on delta pages

A fixed cap would cost speed as well as safety. A delta page that is not walked
has no known widest value, so the walk assumes the page's whole inflated size as
the widest value, and the decoder sizes its batches for it. A file with large
delta pages would then convert far slower than the same file with small pages.
The [measurements](#measurements) below show both variants.

## Measurements

Release build of the command line, `convert --to csv`, median of 5 runs after
one warm-up, the three binaries run in rotating order on one machine, with
builds of 2026-11-05. The files were written by pyarrow 26.0.1
(`data_page_version` 1.0, no dictionary, 4,000,000 rows, one row group) with
three columns:

- `DELTA_BINARY_PACKED`: increasing `int64`;
- `DELTA_BYTE_ARRAY`: strings of 20 characters with long shared prefixes;
- `DELTA_LENGTH_BYTE_ARRAY`: strings of 4 to 45 characters.

The three variants are:

- "No walk": only the delta branch of the page walk is disabled, as in the
  [second measurement](#second-measurement).
- "2 MiB cap": a delta page above 2 MiB, stored or inflated, is not walked. In
  the delta branch, `checked_page_bytes` has this limit; it takes the place of
  `delta_page_bytes`.
- "Budget cap": the rule above, which Iqleb uses.

| File | Pages | No walk | 2 MiB cap | Budget cap |
|---|---|---|---|---|
| snappy, 58 MB | 20,000 rows per page (all under 2 MiB) | 1.047 s | 1.271 s (+21.4%) | 1.301 s (+24.4%) |
| uncompressed, 148 MB | 20,000 rows per page | 1.029 s | 1.122 s (+9.1%) | 1.165 s (+13.2%) |
| snappy, 58 MB | 1,000,000 rows per page (up to 25 MB inflated) | 1.334 s | 2.448 s (+83.5%) | 1.521 s (+14.0%) |
| uncompressed, 148 MB | 1,000,000 rows per page | 1.202 s | 2.256 s (+87.6%) | 1.295 s (+7.7%) |

The two caps treat pages under 2 MiB alike. Their differences of 3 to 4 points
in the first two rows are the run-to-run noise of this machine.

"No walk" is the closest reproducible control for a build without the check. A
separate measurement against a build from before the check gave 19.2% (snappy)
and 7.7% (uncompressed) for a 54 MB file.

To reproduce the table:

1. Write the files with pyarrow code in the style of `tools/parquet-writers`
   (`write_table(..., use_dictionary=False, column_encoding={...},
   max_rows_per_page=N, write_batch_size=N)`).
2. Build one release binary for each variant, with the source change that the
   list of variants names, with `cargo build --release --locked -p iqleb-cli`.
   "Budget cap" needs no change.
3. Alternate them under `node scripts/watch-command.mjs`.

### Second measurement

Two release builds of the command line (`cargo build --release --locked -p
iqleb-cli`, `CARGO_INCREMENTAL=0`) were compared: one unmodified, and a control
with the delta branch of the page walk skipped (`if false && ...` in
`parquet_guard/pages.rs`). `convert --to csv`, one warm-up per binary, median of
5, the two binaries alternating, one machine.

The files have the same writer settings as above: pyarrow 26.0.1,
`data_page_version` 1.0, no dictionary, one row group, 4,000,000 rows, 20,000
rows per page, and three columns written `DELTA_BINARY_PACKED`,
`DELTA_BYTE_ARRAY` and `DELTA_LENGTH_BYTE_ARRAY`. The value generator differs
(`"prefix_shared_long_%010d"` strings and cyclic 4 to 45 character strings), so
the files are 7 MB (snappy) and 108 MB (uncompressed), not 58 MB and 148 MB. The
absolute times are not comparable with the first table; the ratios are.

| File | Control | With the walk |
|---|---|---|
| snappy, 7 MB | 0.882 s | 1.085 s (+23.1%) |
| uncompressed, 108 MB | 0.931 s | 1.048 s (+12.6%) |

## Accepted cost

On pages under 2 MiB, the walk costs about 23% on snappy and about 13% on
uncompressed delta-heavy files. This is far above the 3% target for
this check. The cost is accepted because, without the walk, a damaged file can
convert with altered strings and no error, and because the alternative below does
not work with the public interface of the `parquet` crate. The crate's
`experimental` feature stays off.

## Rejected alternative: validate inside the decoder

Validating inside the decoder's single read and inflate needs the Arrow reader
built on a page reader of Iqleb's own. The `parquet` crate (checked at 59.3.1)
offers three entry points, and none works:

- `ChunkReader`, which `ParquetRecordBatchReaderBuilder` takes, hands out the
  stored, still compressed bytes. Inflating happens afterward inside
  `SerializedPageReader`, so a wrapper there sees nothing it can walk.
- `ParquetRecordBatchReader::try_new_with_row_groups` is public, but its
  `RowGroups` trait and the `array_reader` module that builds the readers sit
  behind the `experimental` feature (`experimental!(mod array_reader)`).
  `experimental` enables `variant_experimental`, which adds `parquet-variant`,
  `parquet-variant-json` and `parquet-variant-compute` to `Cargo.lock`, and the
  feature is documented as having no API stability.
- A `ChunkReader` that serves already inflated pages (rewritten page headers
  and column codec set to uncompressed) would drop the second inflate, which is
  most of the snappy cost. But it holds an inflated page per read, rewrites
  every offset the footer carries, and still walks each page, so the
  uncompressed file would stay above 3%.

Any version of the change also reverses an ordering. The walk refuses before the
decoder produces any batch. A check inside the page pull refuses after earlier
batches of the same row group were produced. To keep a refusal atomic, the
earlier batches would have to be held back or the output discarded.

The proof that the work stays bounded (a step counter equal at N and at 8N on
the walk's per-page work) would have to be redone against whichever structure is
chosen.

## Tests

- `a_delta_page_is_read_while_its_stored_and_inflated_bytes_fit_the_budget`
  (`parquet_guard/tests/page_integrity.rs`) tests a page at the budget and one
  byte over, for each of the two sizes.
- `a_delta_page_over_two_mebibytes_is_checked_like_a_small_one`
  (`core/tests/parquet_page_integrity.rs`) tests uncompressed and snappy pages.
  An unmodified 700,000-row page converts, and the same page with a bad first
  prefix length is refused.
