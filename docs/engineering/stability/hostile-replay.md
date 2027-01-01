# Hostile-input replay

Part of [When the readers are stable](../stability.md). This page describes the replay that converts generated hostile files through the release command line, the guard that each case reaches, how the replay is checked against removed guards, and the recorded Windows run.

## Hostile replay

```text
cargo xtask hostile-replay [--reader <name>] [--exe <path>] [--verbose]
```

The command writes each hostile fixture at run time and converts it with the built release CLI. Each conversion runs in a child process with `IQLEB_MEMORY_BUDGET_MB` set to 256, unless the row of the case under [What each case reaches](#what-each-case-reaches) names another budget.

- `--reader` runs the cases of one reader.
- `--exe` uses an existing CLI instead of building one.
- `--verbose` also prints the refusal message of each case.

On a platform other than Linux, macOS and Windows, the command prints `SKIP` with the reason.

### What a case checks

The result of each conversion is compared with the case table on three points:

- The outcome. It is `converts`, or the `errorKind` that the CLI reports with `--json` (`needs-memory`, `invalid-data` and so on), joined with the typed `detailTag` of its `errorFields`, as in `needs-memory/memory-requirement`. The tag tells two guards of one kind apart. A signal, or a failed exit without a kind, is an outcome of its own and always fails.
- The words that a case expects in the refusal message, or in the report of a conversion. They tell apart guards that share a kind and a tag.
- The peak resident set size and the wall time, each against a bound written in the case.

The harness keeps at most 4 MiB of a child's output, and a case whose output is longer fails.

### Time and memory bounds

The default bounds are 28 MiB and 250 ms. A case that costs more has its own bounds:

- The time bound is about five times the measured time, or about four times for a host loaded with busy loops. The bounds hold on such a host: 10 of 10 runs passed with the replay and three busy loops pinned to one CPU by `taskset -c 0`.
- The memory bound is about 1.3 times the measured resident size.

The bounds catch a hang, not a small slowdown. The slowdown that fails a case is its bound divided by its measured time:

| Case | Growth that fails it |
|---|---|
| Time, slow case with its own bound | about 5 times |
| Time, case that finishes in 6 to 16 ms, against the 250 ms default | 15 to 40 times |
| Resident size, case measured near its bound | about 1.3 times |
| Resident size, other cases | about 1.5 to 2 times |

A doubling of any case's time is therefore not caught.

The bounds were measured on Linux, except those of the gzip, bzip2, xz, WebP, BMP and SQLite rows, which were measured on Windows. Every platform compares against the same bounds.

### Limits on the child on Linux and macOS

- The child runs under an address-space cap of 3 GiB (`setrlimit` `RLIMIT_AS`), so a missing charge ends as an allocation failure instead of swapping the host. macOS applies the cap only where the kernel honors it, so there the check of the resident size is the enforcement.
- The child runs in its own process group. On a timeout, which is the time bound of the case plus 30 s, the whole group is killed, so a grandchild that holds the output pipe cannot hold the harness.
- The peak resident size comes from the `wait4` resource usage of the child. It is the larger of the child and of the harness process at `fork`, so on Linux with glibc the harness trims its heap (`malloc_trim`) before it starts the child.

### Limits on the child on Windows

The same cases run through a job object:

- The child is created suspended, assigned to a new job and only then resumed (`NtResumeProcess`), so no instruction of it runs outside the job.
- The job carries `JOB_OBJECT_LIMIT_PROCESS_MEMORY` at the same 3 GiB. Windows has no address-space cap: the limit is on committed memory per process, so a reservation that is never committed is not counted. An allocation past the limit fails in the child, which then exits without an `errorKind` and fails its case as `failed-without-kind`.
- The peak resident size is `PeakWorkingSetSize` from `GetProcessMemoryInfo` on the exited child, rounded up to whole MiB. The harness process is not part of it, so nothing is trimmed before the start.
- On a timeout the whole job is terminated (`TerminateJobObject`), which is reported as `signal-9` like the kill on Linux. The job is terminated again when the child exits, so a grandchild that holds the output pipe cannot hold the harness.
- Windows has no signals. A child that crashes on its own exits with a status code and is `failed-without-kind`.

### Adding a case

The fixtures are generated, and none is committed. A new case is one row in `xtask/src/hostile_replay/cases.rs` and, when no generator exists, one function in a generator module beside it: `fixtures.rs`, `archives.rs`, `columnar.rs`, `documents.rs` or `sheets.rs`. The process limits are in `spawn.rs`, which declares the system calls without a crate.

A row starts as `Refuses(kind)` or `Converts`, exactly as the reader behaves when the row is added. A later change of the row means that the behavior of the reader changed, and the pull request says why.

### Cases per reader

The case table holds 95 cases. The last column lists the limits of a reader that no case reaches.

| Reader | Mechanisms covered | Not yet covered |
|---|---|---|
| Parquet | declared fixed-length value size, declared list element count, dictionary page offsets, page uncompressed size past 1 GiB, page header past 16 MiB, levels in the deprecated bit-packed encoding | |
| Avro | nested array counts without bytes, element cap across a batch, snappy block declaring more than the scan inflates, oversized value after the scanned-record cap, map entries without value bytes, one-byte union items, fixed values of size zero | |
| JSON, JSONL | bracket depth, nesting past the inference depth, record bytes, batch bytes, schema bytes, field count of a record, repeated key of the wrapper object and of a nested object | |
| CSV | unterminated quoted field, very wide header, record bytes of an unquoted line, header columns against the budget and the fixed limit, header name bytes | |
| XLSX | repeated shared text, declared uncompressed size, sheet part declaring past the inflated-parts ceiling, whole-grid dimension, shared-string entry, index and cache caps, cell XML cap, row past the grid, wide rows against the batch cap, used range, text of one row, text copied from shared strings, used range on the legacy path, memory of opening a workbook on the legacy path | |
| DOCX | declared sizes, per-entry expansion ratio, per-entry cap, actual against declared size, table padding | XML limits (part, text, depth, events, relationships), entry count and total expanded size, retained media, notes |
| Images | declared pixel dimensions of PNG, GIF, JPEG and TIFF, header decode estimate, decoder allocation cap, GIF working memory, animation pixel copies for a selected frame, lossless WebP against the decoder allocation cap, declared pixel dimensions of BMP | animated WebP, ICC profile bytes, every-frame fan-out |
| ODS | repeated rows and columns declaring a whole grid, content part past 64 MiB, long text in repeated rows | |
| XLSB | row past the grid, text cell record past 1 MiB | |
| XLS | declared dimensions of the whole sheet, one long shared string in many cells | embedded object streams ([why](#embedded-objects-in-xls)) |
| ORC | footer and metadata lengths past 64 MiB, stripe count, type count against the budget, stripe bytes against the budget | |
| Arrow IPC | footer length past the file, declared size of a compressed buffer, copying of delta dictionaries | |
| PDF | page count past 10,000, one stream inflating past 256 MiB, content tokens, object streams (decoded size and member size) | object count, total stream, interpreted and text bytes, reference chains, stream filters, page elements, form and marked-content depth, cross-reference and XMP limits |
| zstd | blank lines inflating past the 64 MiB expansion floor | zstd window limit |
| gzip | blank lines inflating past the 64 MiB expansion floor | |
| bzip2 | blank lines inflating past the 64 MiB expansion floor | |
| xz | declared dictionary past the decoder memory limit | expansion floor |
| SQLite | a value declaring more than the 64 MiB batch limit | schema object and row caps, schema load time |

### What each case reaches

The last column names the first guard that refuses the file, or says that the file converts.

| Reader | Case | Guard it reaches (first refusal) |
|---|---|---|
| Parquet | plain-text-control | none (converts) |
| Parquet | fixed-length-two-gib-value | fixed-length column charge, `parquet_guard/pages.rs` |
| Parquet | list-eight-hundred-million-elements | elements of one list row, `parquet_guard/list_rows.rs` |
| Parquet | dictionary-offsets-past-the-budget | dictionary offsets term of the page memory, `parquet_guard/pages.rs` |
| Parquet | page-past-1-gib-uncompressed | `MAX_PAGE_UNCOMPRESSED_BYTES`. The limit is fixed and no memory setting raises it. The case runs with a 16 GiB budget and a delta-binary-packed page, which is charged once, so the budget cannot refuse first; a plain byte-array page is charged three times |
| Parquet | page-header-past-16-mib | `MAX_PAGE_HEADER_BYTES`, the header read window (`parquet-header-overruns`) |
| Parquet | levels-in-the-bit-packed-encoding | `check_level_encodings`, `parquet_guard/pages.rs` (`parquet-bit-packed-levels`) |
| Avro | declared-counts-without-bytes | declared item bytes against half the budget, `avro/declared.rs` |
| Avro | declared-counts-past-the-element-cap | declared elements per batch, `avro/oversized.rs`, run with a 16 GiB budget |
| Avro | snappy-block-declares-3-5-gib | `MAX_SNAPPY_INFLATED_BYTES`: the error-path scan skips a block that declares more, instead of allocating it (`avro-allocation-limit`; without the limit the scan aborts, `signal-6`) |
| Avro | oversized-value-after-4-million-records | `MAX_SCANNED_RECORDS`: the scan stops after 4,194,304 records, so the message is the generic allocation limit; without it the tag is `avro-value-over-limit` |
| Avro | map-entries-with-no-value-bytes | declared map entries against half the budget, `avro/oversized.rs` (`repeats_zero_size`; each entry is one byte in the file, an empty key) |
| Avro | one-byte-union-items | nested items of one byte against half the budget (`nests_small_items`) |
| Avro | fixed-items-of-size-zero | declared items of a `fixed` of size 0 against half the budget (`is_zero_size`) |
| JSON | bracket-depth-control | none (converts) |
| JSON, JSONL | bracket-depth-two-hundred-thousand | the JSON parser's recursion limit (no Iqleb guard) |
| JSON | top-level-arrays-two-hundred-thousand | the JSON parser's recursion limit, for a file of nested arrays only |
| JSON | objects-nested-past-inference-depth | `MAX_INFERENCE_DEPTH`, converts with a note |
| JSON | record-past-16-mib | `MAX_JSON_RECORD_BYTES` (`invalid-data/json-record-too-large`) |
| JSONL | line-past-16-mib | `MAX_JSON_RECORD_BYTES` through `next_bounded_line` (same tag) |
| JSON | schema-names-past-1-mib | `MAX_JSON_SCHEMA_BYTES` (`invalid-data/json-schema-too-large`; 4,000 names of 300 bytes stay under the 4,096-field cap) |
| JSON | batch-of-two-mib-records | `MAX_JSON_BATCH_BYTES` (converts; only the resident size changes when the limit is removed, 68 to 211 MiB) |
| JSON | million-fields-in-one-record | `MAX_JSON_SCHEMA_FIELDS` (`invalid-data/json-too-many-fields`) |
| JSON | wrapper-key-repeated-after-a-million | the key digests of the wrapper object, `json/keys.rs` (`json-refused`; the million keys stay within 40 MiB) |
| JSON | nested-key-repeated-after-a-million | `first_duplicate`, `json/tree.rs` (`json-refused`; a comparison of every pair of keys would run past the time bound) |
| JSONL | batch-of-two-mib-lines-in-stringified-column | `MAX_JSON_BATCH_BYTES` in the manual decode path, which only a column that needs stringifying reaches (converts; 81 to 283 MiB) |
| zstd | blank-lines-past-the-expansion-floor | `MIN_DECOMPRESSED_BYTES` through `expansion_ceiling` (`decompression-bomb`; 640 RLE blocks of 128 KiB make a 2.5 KB file) |
| gzip | blank-lines-past-the-expansion-floor | the same floor (`decompression-bomb`; one dynamic-Huffman block at about 1000 to 1, past the 500-times ratio that fixed-Huffman deflate cannot reach) |
| bzip2 | blank-lines-past-the-expansion-floor | the same floor (`decompression-bomb`; two blocks of under 50 bytes each, built from the periodic block sort of a run) |
| xz | dictionary-of-one-gib | `XZ_LZMA_MAX_MEMORY` (`needs-memory/decoder-memory-limit`; without it the file converts) |
| CSV | ordinary-control | none (converts) |
| CSV | unterminated-quoted-field-64-mib | record bytes against the batch limit, `csv/quotes.rs` |
| CSV | fifty-thousand-columns | none (converts; resident size of a wide header) |
| CSV | unquoted-line-past-64-mib | the same record limit outside quotes |
| CSV | columns-past-the-budget | header columns against the memory budget, `csv/header.rs` (60,000 columns at 5 KiB each) |
| CSV | columns-past-the-fixed-limit | `MAX_COLUMNS`, run with a 16 GiB budget so the fixed limit is the one that refuses |
| CSV | column-names-past-the-budget | header name bytes against the memory budget, `csv/header.rs` |
| XLSX | repeated-shared-text-flat-memory | none (converts; shared-string resolution stays flat) |
| XLSX | declared-uncompressed-size-lie | declared part size no entry could hold, `guard/zip.rs` (`declared_size_damaged`) |
| XLSX | sheet-part-declares-past-1-gib | `MIN_INFLATED_PARTS_BYTES` through `inflated_parts_ceiling` (`decompression-bomb`) |
| XLSX | dimension-whole-grid-few-cells | none (converts; a sparse whole-grid dimension) |
| XLSX | legacy-path-used-range | cells against the sheet limit, `excel/xlsx_legacy.rs` (`excel-sheet-too-big`) |
| XLSX | shared-string-entry-past-16-mib | `MAX_SHARED_STRING_ENTRY_BYTES` |
| XLSX | shared-strings-past-the-index-budget | `MAX_SHARED_STRING_INDEX_BYTES` |
| XLSX | distinct-shared-strings-keep-the-cache-bounded | `MAX_SHARED_STRING_CACHE_BYTES` (converts) |
| XLSX | legacy-path-open | memory of opening the workbook, `excel/xlsx_open.rs` (`memory-requirement`) |
| XLSX | inline-cell-past-16-mib | `MAX_CELL_XML_BYTES` |
| XLSX | row-past-the-grid | `MAX_EXCEL_ROWS` |
| XLSX | wide-dense-rows-keep-the-batch-bounded | `MAX_BUFFERED_CELLS` (converts) |
| XLSX | cells-in-the-far-corners | `extent_ceiling` in `guard/prices.rs`: the used range measured from the cells, not the declared dimension (`excel-sheet-extent-too-big`) |
| XLSX | shared-text-of-a-row-past-64-mib | text of one row against the batch limit, `sax/row.rs` (`memory-requirement`) |
| XLSX | repeated-shared-text-past-1-gib | `MIN_RESOLVED_TEXT_BYTES` through `resolved_text_ceiling` (`decompression-bomb`) |
| DOCX | declared-uncompressed-size-lie | ZIP64 sentinel without an extra field, `document_security/package/directory.rs` |
| DOCX | entry-past-its-expansion-ratio | per-entry expansion ratio (`entry_ratio_limit`) |
| DOCX | expansion-disagrees-with-declared-size | actual against declared entry size, `document_security/package.rs` |
| DOCX | entry-past-the-256-mib-cap | per-entry cap `max_entry_bytes` |
| DOCX | table-padded-past-the-node-limit | `MAX_MODEL_NODES`, charged for the padded grid before the empty cells are added, `docx/tables.rs` |
| PNG | declared-two-billion-square | `MAX_IMAGE_DIMENSION` |
| PNG | estimate-past-one-gib | header decode estimate (`MAX_IMAGE_DECODE_BYTES`, 4 bytes a pixel) |
| PNG | decode-past-the-allocation-cap | decoder allocation cap (`MAX_DECODE_ALLOC_BYTES`) |
| PNG | gif-working-memory-past-the-cap | GIF working memory (`GIF_WORKING_BYTES_PER_PIXEL`), run with a 400 MiB budget so the 9500×9500 decode fits and the encode guard is the one that refuses |
| GIF | declared-65535-square | `MAX_IMAGE_DIMENSION` |
| TIFF | declared-two-billion-wide | `MAX_IMAGE_DIMENSION` |
| GIF | frame-1000-past-the-pixel-copy-ceiling | `MAX_ANIMATION_PIXEL_COPIES` (1,001 one-pixel frames on a 1000×1000 canvas, converted with `--page 1000`) |
| JPEG | declared-65535-square | damaged header (refused as damaged; no size guard) |
| WebP | decode-past-the-allocation-cap | decoder allocation cap that follows the memory budget (`budgeted_alloc_bytes`, a third of it and at most 1 GiB), for a lossless 16,383 by 16,383 header |
| BMP | declared-two-billion-square | `MAX_IMAGE_DIMENSION` through the declared-axes check made before the decoder starts |
| SQLite | control | none (converts) |
| SQLite | blob-declaring-100-mib | `SQLITE_LIMIT_LENGTH` set from the batch limit (`needs-memory/memory-requirement`; without it the missing overflow page reads as damage) |
| ODS | control | none (converts) |
| ODS | repeated-cells-whole-grid | declared cells against the 256 MiB sheet limit (`excel-sheet-too-big`) |
| ODS | content-past-64-mib | the content.xml pre-flight limit in `ods.rs` (half the memory budget, never below 64 MiB or above 4 GiB), run with a 128 MiB budget so the 65 MiB part is past the 64 MiB floor |
| ODS | repeated-long-text | text of repeated rows, `TEXT_COPIES` in `dimensions/limits.rs`; without the text the 3,000 cells fit (`excel-sheet-too-big`) |
| XLSB | control | none (converts) |
| XLSB | row-past-the-grid-reads-as-empty | the row limit of the `calamine` library: the cells are dropped and the sheet reads as empty |
| XLSB | row-past-the-grid-adds-no-cells | `MAX_ROW` in `excel/xlsb.rs`: the dropped row does not widen the used range (converts; without the limit it is refused as `excel-sheet-too-big`) |
| XLSB | text-cell-past-1-mib | `MAX_CELL_RECORD` (`excel-undecodable`) |
| XLS | control | none (converts) |
| XLS | dimensions-whole-grid | declared cells against the sheet limit (`excel-sheet-too-big`) |
| XLS | repeated-long-shared-text | text of each cell that points at the shared string, `XLS_TEXT_COPIES` in `dimensions/limits.rs`; without the text the 2,100 cells fit (`excel-sheet-too-big`) |
| ORC | empty-file-control | none (a file with no rows is refused as empty) |
| ORC | footer-past-64-mib | `MAX_ORC_METADATA_BYTES` in `tail.rs` |
| ORC | stripes-past-the-count-limit | `MAX_ORC_LIST_ENTRIES`, `orc/wire_counts.rs` (1,048,577 empty stripe entries of two bytes) |
| ORC | types-past-the-budget | 1 KiB per type against the budget, `admit_types` in `orc/admission.rs` |
| ORC | stripe-past-the-budget | three copies of a stripe against the budget, `admit` in `orc/admission.rs` (a 48 MiB stripe of zeros and a 128 MiB budget: a stripe that declares more than the file holds is refused earlier as damaged) |
| Arrow IPC | footer-length-lie | footer length range check in `footer.rs` (`arrow-ipc-damaged`) |
| Arrow IPC | buffer-declaring-4-gib-decompressed | declared decompressed bytes of a batch, `check_batch` in `arrow_ipc/footer.rs` (`batch-over-budget`) |
| Arrow IPC | delta-of-a-trillion-entries | `DELTA_WORK_LIMIT`, `arrow_ipc/deltas.rs` (a dictionary of zero-width values, so the entries take no bytes in the file) |
| PDF | control | none (converts) |
| PDF | pages-past-10000 | `max_pages` of `PdfLimits` |
| PDF | stream-inflates-past-256-mib | `max_stream_bytes` through the expansion ceiling (`pdf-budget`) |
| PDF | content-past-200000-tokens | `MAX_CONTENT_TOKENS` of one page, `pdf/content.rs` |
| PDF | object-stream-inflates-past-its-share | `OBJECT_STREAM_FLOOR_BYTES` plus 8 bytes for each byte of the file, at most 32 MiB, shared by all object streams |
| PDF | object-stream-member-past-256-kib | `MAX_MEMBER_BYTES` of one object in an object stream |

The ceiling on the inflated parts of an `.xlsx` workbook is reached by `sheet-part-declares-past-1-gib`, a sheet part whose directory entry declares 1 GiB + 1 bytes. The check runs on declared sizes, before anything is inflated. Raising `MIN_INFLATED_PARTS_BYTES` to `1 << 40` is killed by this case: the file then converts instead of being refused with `decompression-bomb`.

### Limits without a case

#### Run-end encoding in Parquet

A Parquet file cannot hold run-end encoding. The format has no such column type, and the library ignores a run-end-encoded type in the embedded Arrow schema of the file and reads the plain column.

#### Embedded objects in XLS

No row covers the object streams of an `.xls` file. The reader opens one stream of the compound file, the workbook, and only looks up whether a macro stream exists. It never reads the storage of an embedded object, so no limit on its size or content applies; only the check for overlapping streams follows its sector chain.

#### ICC profile size

No case reaches `MAX_ICC_PROFILE_BYTES`. A 20 MiB ICC profile in a PNG converted to JPEG converts with and without the limit: the profile is dropped or embedded, and the run reports nothing else. The replay compares outcome, tag, message words, resident size and time, so it cannot tell the two apart.

The limit is not redundant, because it changes the output bytes. A row would need a comparison of output bytes in the harness, and tests in `iqleb-image/tests` already assert the limit. Measured on 2026-11-28: raising the constant to `1 << 40` through `node scripts/mutation-sweep.mjs` is killed by `cargo test -p iqleb-image --test integration --test iccp_bomb profile`. These tests fail, also when the binary of each runs alone:

| Binary | Test |
|---|---|
| `integration` | `icc_profile::a_profile_past_one_mebibyte_is_dropped_and_one_at_the_limit_is_kept` |
| `iccp_bomb` | `a_profile_one_byte_past_the_limit_is_dropped` |

### Does the replay notice a removed guard

To check the replay, delete one guard at a time and run it. A guard whose removal passes has no case. With the fast release profile, each rebuild takes under a minute:

```sh
CARGO_INCREMENTAL=1 CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
  CARGO_PROFILE_RELEASE_INCREMENTAL=true CARGO_TARGET_DIR=<scratch> \
  node scripts/mutation-sweep.mjs --list removals.json
```

In Windows PowerShell 5.1:

```powershell
$env:CARGO_INCREMENTAL = "1"
$env:CARGO_PROFILE_RELEASE_LTO = "off"
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16"
$env:CARGO_PROFILE_RELEASE_INCREMENTAL = "true"
$env:CARGO_TARGET_DIR = "<scratch>"
node scripts/mutation-sweep.mjs --list removals.json
```

The `command` of each entry in `removals.json` rebuilds the CLI and runs `cargo xtask hostile-replay --exe <scratch>/release/iqleb`.

Two samples of guards in readers that have cases were removed this way. The results measure the chosen guards, not every guard in those readers:

| Sample | Removals that fail the replay | Removal that passes |
|---|---|---|
| 25 guards | 24 | `zip-total-actual-vs-declared` |
| 12 other limits | 11 | `MAX_ICC_PROFILE_BYTES` ([why](#icc-profile-size)) |

`zip-total-actual-vs-declared` is an equivalent mutation: the check before it requires the actual size of every entry to equal its declared size, so the sums cannot differ.

In the second sample, these nine limits were removed by raising the constant to `1 << 40`, `i32::MAX` or `u64::MAX`:

| Limits | What the replay notices |
|---|---|
| JSON record bytes, JSON schema bytes, Avro snappy inflated bytes, Avro scanned records, Parquet page uncompressed bytes, Parquet page header bytes, animation pixel copies | the outcome, or the tag and the message |
| JSON batch bytes, in the JSON and JSONL rows | the resident size alone; the outcome is `converts` either way |
| ICC profile bytes | nothing |

### Windows run

`cargo xtask hostile-replay` ran on 2026-11-23 on Windows 11 Home 10.0.26300 (x86_64, AMD Ryzen 9 8940HX, 32 GB): `hostile-replay: 59 passed, 0 failed in 19 s`. The run covers the 59 cases of that date, which the table below lists. The other 36 cases of the current table are not part of this run.

The Windows number is the `PeakWorkingSetSize` of the child and the Linux number is its `ru_maxrss`. Both are the peak resident memory of the one child process.

Two cases depend on how a reader handles a growing buffer. Windows copies a growing block into a new one, so both blocks are touched at once, while `mremap` on Linux moves the pages without a second copy:

- `ods content-past-64-mib`: the XML depth scan (`element_depth.rs`) runs before the size check of `content.xml`, and it skips text without buffering it. The peak is 8 MiB, and the case keeps the default 28 MiB bound because the refusal does not depend on the size of the part. Buffering the 65 MiB text node would grow one event buffer to 128 MiB, with a peak of 134 MiB measured on Windows and about 85 MiB on Linux.
- `pdf stream-inflates-past-256-mib`: the flate sink charges each 32 KiB chunk before it appends the chunk. The peak is 266 MiB against a bound of 360 MiB. Appending first would let the chunk that crosses 256 MiB grow the output to a capacity of 512 MiB before the refusal, with a measured peak of 522 MiB on Windows.

The Linux peaks of these two cases are not measured for the current readers.

| Reader | Case | Outcome | Peak MiB / bound | ms / bound | Verdict |
|---|---|---|---|---|---|
| parquet | plain-text-control | `converts` | 8/28 | 12/250 | PASS |
| parquet | fixed-length-two-gib-value | `needs-memory/memory-requirement` | 8/28 | 10/250 | PASS |
| parquet | list-eight-hundred-million-elements | `needs-memory/memory-requirement` | 8/28 | 10/250 | PASS |
| parquet | dictionary-offsets-past-the-budget | `needs-memory/memory-requirement` | 8/28 | 11/250 | PASS |
| avro | declared-counts-without-bytes | `needs-memory/memory-requirement` | 8/28 | 21/250 | PASS |
| avro | declared-counts-past-the-element-cap | `needs-memory/avro-refused` | 8/28 | 252/1500 | PASS |
| json | bracket-depth-control | `converts` | 8/28 | 11/250 | PASS |
| json | bracket-depth-two-hundred-thousand | `invalid-data/json-nested-too-deep` | 8/28 | 11/250 | PASS |
| json | objects-nested-past-inference-depth | `converts` | 8/28 | 11/250 | PASS |
| jsonl | bracket-depth-two-hundred-thousand | `invalid-data/jsonl-line-not-json` | 8/28 | 19/250 | PASS |
| json | record-past-16-mib | `invalid-data/json-record-too-large` | 26/48 | 23/250 | PASS |
| jsonl | line-past-16-mib | `invalid-data/json-record-too-large` | 26/48 | 23/250 | PASS |
| json | schema-names-past-1-mib | `invalid-data/json-schema-too-large` | 11/28 | 14/250 | PASS |
| json | batch-of-two-mib-records | `converts` | 46/90 | 246/1500 | PASS |
| jsonl | batch-of-two-mib-lines-in-stringified-column | `converts` | 56/110 | 278/1500 | PASS |
| avro | snappy-block-declares-3-5-gib | `read-failed/avro-allocation-limit` | 8/28 | 11/250 | PASS |
| avro | oversized-value-after-4-million-records | `read-failed/avro-allocation-limit` | 15/40 | 960/5000 | PASS |
| parquet | page-past-1-gib-uncompressed | `needs-memory/memory-requirement` | 8/28 | 13/250 | PASS |
| parquet | page-header-past-16-mib | `invalid-data/parquet-header-overruns` | 24/48 | 32/250 | PASS |
| gif | frame-1000-past-the-pixel-copy-ceiling | `needs-memory/image-decoder-limits` | 7/28 | 11/250 | PASS |
| csv | ordinary-control | `converts` | 10/28 | 14/250 | PASS |
| csv | unterminated-quoted-field-64-mib | `needs-memory/memory-requirement` | 72/105 | 98/800 | PASS |
| csv | fifty-thousand-columns | `converts` | 110/250 | 218/2500 | PASS |
| xlsx | repeated-shared-text-flat-memory | `converts` | 93/135 | 125/800 | PASS |
| xlsx | declared-uncompressed-size-lie | `invalid-data/excel-undecodable` | 8/28 | 11/250 | PASS |
| xlsx | sheet-part-declares-past-1-gib | `decompression-bomb` | 8/28 | 10/250 | PASS |
| xlsx | dimension-whole-grid-few-cells | `converts` | 8/28 | 11/250 | PASS |
| xlsx | shared-string-entry-past-16-mib | `read-failed/workbook-over-limit` | 40/48 | 415/800 | PASS |
| xlsx | shared-strings-past-the-index-budget | `read-failed/workbook-over-limit` | 40/64 | 778/2500 | PASS |
| xlsx | distinct-shared-strings-keep-the-cache-bounded | `converts` | 22/48 | 4426/20000 | PASS |
| xlsx | inline-cell-past-16-mib | `read-failed/workbook-over-limit` | 41/48 | 367/800 | PASS |
| xlsx | row-past-the-grid | `invalid-data/workbook-damaged` | 8/28 | 12/250 | PASS |
| xlsx | wide-dense-rows-keep-the-batch-bounded | `converts` | 96/110 | 4266/30000 | PASS |
| docx | declared-uncompressed-size-lie | `document-refused/document-refused` | 7/28 | 10/250 | PASS |
| docx | entry-past-its-expansion-ratio | `document-refused/document-refused` | 7/28 | 13/250 | PASS |
| docx | expansion-disagrees-with-declared-size | `document-refused/document-refused` | 8/28 | 9/250 | PASS |
| docx | entry-past-the-256-mib-cap | `document-refused/document-refused` | 7/28 | 21/250 | PASS |
| zstd | blank-lines-past-the-expansion-floor | `decompression-bomb` | 7/28 | 103/400 | PASS |
| png | declared-two-billion-square | `needs-memory/image-too-wide` | 7/28 | 10/250 | PASS |
| png | estimate-past-one-gib | `needs-memory/image-header-too-big` | 8/28 | 10/250 | PASS |
| png | decode-past-the-allocation-cap | `needs-memory/image-decoder-limits` | 8/28 | 9/250 | PASS |
| png | gif-working-memory-past-the-cap | `needs-memory/image-decoder-limits` | 93/130 | 32/600 | PASS |
| gif | declared-65535-square | `needs-memory/image-too-wide` | 7/28 | 10/250 | PASS |
| jpeg | declared-65535-square | `invalid-data/image-damaged` | 7/28 | 10/250 | PASS |
| tiff | declared-two-billion-wide | `needs-memory/image-too-wide` | 7/28 | 9/250 | PASS |
| ods | control | `converts` | 8/28 | 11/250 | PASS |
| ods | repeated-cells-whole-grid | `needs-memory/excel-sheet-too-big` | 8/28 | 10/250 | PASS |
| ods | content-past-64-mib | `needs-memory/ods-refused` | 8/28 | 783/1500 | PASS |
| xlsb | control | `converts` | 8/28 | 13/250 | PASS |
| xlsb | row-past-the-grid-reads-as-empty | `empty-input/sheet-is-empty` | 8/28 | 11/250 | PASS |
| xlsb | text-cell-past-1-mib | `invalid-data/excel-undecodable` | 8/28 | 32/250 | PASS |
| xls | control | `converts` | 8/28 | 11/250 | PASS |
| xls | dimensions-whole-grid | `needs-memory/excel-sheet-too-big` | 7/28 | 10/250 | PASS |
| orc | empty-file-control | `empty-input` | 7/28 | 9/250 | PASS |
| orc | footer-past-64-mib | `invalid-data/read-refused` | 7/28 | 9/250 | PASS |
| arrow-ipc | footer-length-lie | `invalid-data/arrow-ipc-damaged` | 7/28 | 9/250 | PASS |
| pdf | control | `converts` | 8/28 | 10/250 | PASS |
| pdf | pages-past-10000 | `document-refused/document-refused` | 28/50 | 631/4000 | PASS |
| pdf | stream-inflates-past-256-mib | `document-refused/document-refused` | 266/360 | 108/1000 | PASS |
