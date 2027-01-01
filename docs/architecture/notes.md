# Architecture notes

This page records why the main subsystems of Iqleb are designed the way they are, and the invariants that a change to them must keep. It also names the traps that are not visible in the code.

## Test placement

Test code lives in separate test files in the associated test folder, not in implementation files, so implementation files stay small and easy to read. [Test placement](../contributing/workflow.md#test-placement) has the rules and exceptions.

## Comment policy

Source code, implementation files and tests contain no comments. Executable code and tests are the source of truth. Do not add inline comments, explanatory notes, doc comments, block comments or TODOs to them.

The Markdown documentation in `docs/` holds what a comment would otherwise explain:

- durable rationale and invariants
- security boundaries and compatibility constraints
- designs that were considered and not chosen
- user-visible contracts

The only comments kept are those strictly required by a language or compiler directive (for example `#[allow(...)]`), a tool, a generated-file header or a legal contract.

An audit of a behavioral change runs the relevant checks and reports their results. It does not infer functionality from comments.

Remove existing comments in disjoint batches and preserve unrelated edits. The comment-only classifier, `scripts/ci/comment-only.mjs`, decides whether a diff contains only supported prose-comment edits:

```sh
node scripts/ci/comment-only.mjs --base origin/main --merged
```

A diff that it accepts needs no functionality verification, and its output is the evidence for the pull request. Every other edit needs a check that exercises the change, such as the tests it can affect, with the output as evidence. See [Comment-only source diffs](../ci/gates/ci-jobs.md#comment-only-source-diffs) for what the classifier accepts.

## 1. Engine core and conversion architecture

### The Arrow RecordBatch backbone

All tabular conversions pass through streams of Apache Arrow in-memory `RecordBatch` values. Readers decode an input into record batches, and writers consume those batches.

A single typed intermediate representation avoids an $N \times M$ matrix of specialized format-to-format converters. Every tabular format needs only one reader and one writer.

The type contract has exactly eight types, the `UiType` variants in `core/src/types.rs`: Integer, Float, String, Boolean, Timestamp, Date, Binary and Nested. See the [tabular format reference](../reference/formats/tabular.md#intermediate-representation-apache-arrow).

String is always the lossless fallback type and should never cause a conversion to abort.

### Format family isolation

A conversion stays within a format family unless a declared bridge allows the pair; see [Cross-family routes](product-boundaries.md#cross-family-routes). A spreadsheet cannot become an image, and an image cannot become a CSV file.

Arbitrary cross-family conversions have no meaning. The format matrix enforces the rule at compile time with const-evaluated arrays.

An invalid conversion is refused immediately with a readable sentence. It never produces a corrupted or empty output.

### Re-encoding to the same format

A conversion to the same format, such as Parquet to Parquet or PNG to PNG, is supported only when there are options that change the result. Examples are the compression codec and row group size of Parquet, and the quality and lossless modes of images.

Such a conversion is a purposeful re-encode rather than a plain file copy.

### Parallel text reading and quoting boundaries

A large uncompressed flat text file (CSV, TSV, PSV, TXT or JSONL of 8 MiB or more) may be split into byte-range chunks that workers decode.

- The file's admitted share of the process CPU and memory budgets caps the worker count. A file with no spare worker allocation is decoded sequentially.
- CSV, TSV, PSV and TXT converted to Parquet are never split this way, because splitting makes that conversion slower. They are read once in order, and workers decode the batches. This mode does not count as parallel text in the [stage reservations](#stage-reservations).

An arbitrary byte offset in a CSV file does not show whether it lies inside quotes. The meaning of a double quote depends on the field structure before it, all the way back to the start of the record.

The chunk boundary scanner, `scan_record_ends`, therefore tracks `in_quotes`, `quote_pending` and the previous byte, which matches standard parser semantics. A double quote `"` opens quoting only at the start of a field: immediately after a delimiter, a record terminator or the start of the file. A stray quote inside the body of a field does not flip the quoting state.

A custom quote, escape or comment marker bypasses the chunk splitter. The sequential Arrow CSV reader then reads the file and receives the complete dialect for inference and decoding. The optimized scanner's assumptions about default records thus apply only to files that meet them.

### Teardown of a bounded producer

When a consumer abandons a bounded producer/consumer stream, disconnect the receiver before you join the producer. A worker blocked on a full channel can observe the shutdown only after the receiver is dropped, so joining first can deadlock both sides.

Cancel the credit window before you disconnect and join. Credits follow work through worker-local storage, result queues and ordered retirement. Completing or receiving a future result does not make its capacity available for new work.

### Ordered admission and retained memory

Text decoding and Parquet encoding admit a contiguous window of work, limited by both item credits and byte credits.

The retirement loop keeps receiving results while the earlier item that it needs is delayed. It never stops receiving to enforce a limit on the reorder map. Every admitted item already owns its output allowance, so future items cannot consume the capacity needed to publish that earlier item.

#### Stage reservations

| Stage | Reservation ceiling |
|---|---|
| Parallel text | 512 MiB |
| Reader-to-writer pipeline | 128 or 320 MiB |
| CSV, TSV and PSV formatting | 128 MiB |
| Parquet writer | 512 MiB, or 128 to 511 MiB under a smaller budget |

Parallel text is charged for:

- 8 MiB for the scanner and the boundary-plan vectors.
- For each admitted range, 128 times its raw byte length for decoder working storage, plus two 16 MiB allowances for decoded storage and handoff.

Delimited text converted to Parquet takes no parallel text reservation, and its decoding workers have no reservation of their own. What bounds their work is the read-ahead: at most one chunk more than there are workers, and at most 32 MiB of text, are in flight.

A retained chunk of parallel text, including its Arrow backing buffers and batch descriptors, is limited to 16 MiB.

The reader-to-writer pipeline is charged for two or five prepaid batch slots, which include the current batch of the producer and of the consumer.

- The process allocation selects the depth. An allocation with one CPU, or without memory for two slots, runs the checked iterator inline.
- Each batch is limited to 64 MiB of Arrow backing storage and descriptors.
- A larger reader batch is cut into copied row slices of about 32 MiB before it is queued, so it is held outside the slots while it is cut. Only a single row over 64 MiB is refused.

CSV, TSV and PSV formatting is charged for the texts of one batch, whose bound is at most 64 MiB, twice, to allow for buffer growth. This stage is never admitted together with parallel text or the Parquet writer.

The Parquet writer divides its 512 MiB into:

- 128 MiB for assembling a group and for the incoming batch
- 64 MiB of cumulative allowances for the footer and page metadata
- 320 MiB for admitted groups

Each admitted group reserves:

- Its Arrow buffers and level arrays.
- Four times that charge, plus 32 MiB and an allowance for each physical column, for encoder working storage.
- 32 MiB for encoded pages, or 4 KiB per column when that is more.

The allowance for each physical column depends on the schema:

| Schema | Encoding | Reserved per column |
|---|---|---|
| Up to 16 physical columns | Default encoders | 2 MiB |
| More columns, while the 80 KiB reservation fits | PLAIN fallback encoding, dictionaries retained | 80 KiB; the encoder's reported memory measures 74 KiB |
| More columns, when it does not fit | PLAIN encoding, dictionaries turned off | 1 KiB |

With the full 512 MiB, a schema of 55,512 columns is the widest that fits the 320 MiB group allowance. A smaller writer allowance scales the MiB figures of the division and of each group, and the 32 MiB flush target, in proportion. The per-column figures do not shrink.

#### Admission of a conversion

The process arbiter admits all enabled stage reservations of a conversion atomically, together with a 128 MiB reader allowance. Parallel text, the pipeline and the Parquet writer plus that allowance sum to 1,280 or 1,472 MiB. Capacity is not allocated up front.

A share that cannot hold the reader and a 512 MiB writer gives the writer the rest of the share, down to 128 MiB, and enables neither parallel text nor the pipeline. An uncompressed delimited file of at most 64 KiB has lower minimums for table output and some other outputs; see [What a conversion reserves](../reference/formats/tabular/parquet-arrow.md#what-a-conversion-reserves).

Outer batch jobs receive their CPU and memory shares before conversion, and inner stages never request global permits. Concurrent calls share one process arbiter. A complete allocation is held until the teardown of its workers finishes.

#### How memory is charged

- Actual buffer sizes are checked, including the backing buffers that Arrow slices retain. An allocation that several arrays share, such as the body of an uncompressed Arrow IPC record batch, is counted once.
- Text output vectors stop growing at their limit, and no output is cut off:
  - The JSON and JSONL writers stop adding records to a buffer once it reaches its target size, write it, and continue with the next record.
  - The CSV, TSV and PSV writers format a batch on several workers only when the computed bound of its texts is 1 to 64 MiB. Any other batch is written in order without workers.
- Parquet page stores reserve capacity before they retain a page, and metadata charges are kept until the file finishes.
- Persistent Parquet page-index metadata is charged from finalized data-page counts. Transient header and payload blobs remain charged to the encoded-group budget.
- Row groups flush at a target of 32 MiB of input and level buffers, as well as at the requested maximum row count. The group-input target is lower when schema overhead requires it.
- Level-buffer reservations count nested array lengths and ancestor positions for every descendant leaf, including empty or null lists. One row can contain many values and therefore need substantial encoding storage.
- SQLite reduces both batch rows and numeric builder capacities to target 8 MiB of numeric values across the schema. The generic 64 MiB check of backing buffers still applies, and a single batch may use the whole 64 MiB allowance.

#### When a limit is reached

Boundary planning declines parallelism before it allocates an oversized plan or dispatches a range whose reservation cannot fit. The normal sequential reader then applies.

| Condition | Error kind |
|---|---|
| Oversized retained batch or chunk | `needs-memory` |
| Parquet schema or row too large for the group allowance | `needs-memory` |
| Encoded pages or encoder workspace exhausted during encoding | `write-failed` |
| One JSON or JSONL output record over 16 MiB | `json-record-limit` |
| Parquet file metadata exhausted | `needs-memory`, naming the columns and row groups |

These failures preserve the destination, because every output is written to a temporary file that is renamed to the final name only after the conversion succeeds. A failed conversion removes the temporary file. See [how staging files are claimed and reclaimed](#abandoned-staging-and-reservation-files-are-reclaimed).

Output rows and their order do not change. A Parquet flush triggered by bytes can produce smaller row groups than the requested maximum row count.

#### What the limits do not cover

The limits apply to the state that the pipeline retains. They do not limit the allocator or the resident memory (RSS) of the process. Schema inference, a decoder's current allocation before its batch-size check, codec scratch space, thread stacks and allocator overhead are separate.

The synchronized delayed-first tests exercise saturated result queues and check count peaks, byte peaks and forward progress. They do not measure RSS.

## 2. Security guards and decompression bombs

### Layered resource limits for untrusted input

Compressed text has no trustworthy uncompressed size, and workbook metadata can trigger allocations that the compressed byte count does not represent. A small input can therefore cause excessive decoded work, temporary-file growth or in-memory expansion.

Decoded text bytes are capped during streaming decompression at:

$$\text{max}(64\text{ MiB},\, \text{compressed\_len} \times 500)$$

The zstd frame window is capped at $2^{27}$ bytes (128 MiB). The XZ/LZMA decoder is capped at 128 MiB of memory in all, so a declared dictionary above 96 MiB is refused. See [compression](../reference/formats/tabular/compression.md).

The cap on decoded bytes is enforced while reading. It is not a static check before the conversion, because a compressed stream cannot be inspected without decompressing it.

These are layered admission and read limits, not a proof of constant total process memory, CPU time or disk usage. Codec windows, metadata bounds, dense-sheet extent checks, bounded batches and temporary-output rules cover different allocation paths. Do not collapse them into one blanket guarantee.

### Compressed output

A CSV, TSV, PSV, delimited-text, JSON or JSONL destination with a trailing compression suffix (`.gz`, `.zst`, `.zstd`, `.bz2`, `.xz` or `.lzma`) selects its encoder from the final user-visible path. The encoder must finish before the temporary output is atomically renamed.

Archive targets accept the suffix that belongs to their own format, such as `.tar.gz`. Every other output format refuses a compression suffix, so that raw bytes are never left under a name that looks compressed.

### Bounds checks on the Parquet footer and page headers

Standard Parquet decoders read declared metadata lengths directly from the Thrift footer and allocate memory with `Vec::with_capacity`. A crafted 1 KB file that declares billions of rows or massive byte buffers makes such a decoder run out of memory immediately and abort the process.

The bounds checkers in `parquet_guard` inspect the Thrift footer metadata and the page headers before the decoder allocates memory. Declared lengths are strictly bounded against the physical bytes that remain in the column chunk.

The nesting depth of Thrift structs on the wire is separate from Parquet's logical schema hierarchy, which uses `num_children`. A cap on the wire-level skip depth does not bound the recursive reconstruction of the schema. Schema recursion therefore has its own strict limit, derived from `MAX_NESTED_DEPTH` (32), the number of nested levels that Iqleb supports in a column:

- The footer check refuses a schema with more than 64 nested groups, twice that constant. A list or map takes two nested groups for each level of nesting, so 64 groups is the deepest schema that can still be within 32 levels.
- A schema that passes the footer check is checked again when its columns are planned. A column nested more than 32 levels deep is refused there.

Both refusals are `schema-too-deep` and name the limit of 32 levels. A schema with 33 to 64 nested groups is therefore not refused for its depth if no column is nested more than 32 levels deep. See [Schema depth](../reference/formats/tabular/parquet-arrow-limits.md#schema-depth).

### Workbook dimension checks

A malicious or corrupted `.xlsx` or `.ods` file can declare massive sheet boundaries, for example millions of rows or columns, that exhaust memory while the sheet is inflated.

- Declared dimensions are treated as untrusted hints and checked before a dense sheet is inflated.
- The actual row and cell extent is measured separately, because the declaration does not determine the dense range.
- The row elements that are present are used to recover trailing empty rows.
- Streaming workbook paths use their own bounded archive, metadata and SAX checks.

### Panic containment boundaries

Third-party decoding libraries may panic on corrupted or adversarial byte sequences. A parser panic must surface as a localized error message or a toast in the desktop app, and must not crash the whole desktop process or batch job.

Critical reader routines, footer parsing and batch loops therefore run inside `std::panic::catch_unwind` boundaries, such as `PanicGuardedPages` and `guarded()`.

## 3. Format-specific edge cases

### Trailing empty rows in workbooks

Calamine derives a dense range from the cells that carry values. Trailing rows with no cell values can therefore disappear, even when the sheet contains explicit row elements.

The reader treats the declared dimension as a hint and measures row elements separately. It preserves the sheet's observed trailing height without trusting the declaration to define an allocation.

### Timestamp precision in workbooks

Excel represents dates as floating-point day serials, and a naive conversion truncates timestamps to milliseconds. The XLSX writer calculates the day serial with its microsecond fraction, and the reader recovers the sub-millisecond part from the raw serial number.

A stored serial can hold less than a microsecond column needs. The serial is decimal text, and openpyxl and XlsxWriter, the engines behind pandas' `to_excel`, write it with 16 significant digits. At current dates these resolve only about 0.86 µs: `01:00:00` is stored as `45366.04166666666`, which rounds to `00:59:59.999999`.

The workbook readers (`.xlsx`, `.xls`, `.xlsb`) therefore read a column to the millisecond when every datetime serial in it counts as a stored whole millisecond. A serial counts in any of these cases:

- It equals the serial that a writer computes for that millisecond, rounded to 16 or to 15 significant digits and read back. The rounding is done once from the exact value, or half-up from the shortest decimal text one digit at a time, as LibreOffice does.
- It is below 65,536 in magnitude and already rounds to a microsecond that is a whole millisecond.
- It is 65,536 or more in magnitude and lies within one double of the whole millisecond. Neighboring doubles there are more than a microsecond apart.

Two forms of the computed serial are accepted, because the writers compute it differently:

- openpyxl computes `days + (seconds + microseconds / 1e6) / 86400`.
- XlsxWriter counts from 1899-12-31 and adds the 1900 leap day after the fraction. This rounds differently on the 16 days whose serial is a power of two, such as 1989-09-17.

The round-trip property model in `core/tests/roundtrip_props/xlsx_serial.rs` applies the same rule. [Precision of Excel timestamps](../reference/formats/tabular/spreadsheets.md#precision-of-excel-timestamps) describes the effect for users.

The rule applies per column because one text can mean two times. Iqleb's shortest round-trip serial for `00:59:59.999999` is the text that pandas writes for `01:00:00`, and a value within about a microsecond of a whole millisecond can match that way. A column therefore keeps its microseconds unless every value in it matches:

- Of Iqleb's own values 1 µs either side of every second of a day at current dates, 23,040 of 172,799 match, so that column keeps its microseconds. With only 16 digits rounded once, 9,728 would match.
- A lone `00:59:59.999999` reads back as `01:00:00`.
- A whole millisecond reads the same either way, and Excel's 17-digit serials resolve microseconds at current dates.

The rule has these limits:

- XLS and XLSB hold binary doubles, often the ones a writer got from 16 or 15 digits, and LibreOffice keeps them when it saves a workbook as `.xls`. They follow the same rule, as do header rows.
- ODS holds ISO text, which is read as written.
- A 16-digit column that holds values between whole milliseconds also keeps its microseconds. Those values can still read 1 µs off, because the text is no more precise than that.

### Extreme integer cell values

Cells that hold exact boundary integers, such as `i64::MAX` or `i64::MIN`, can be cast to floating-point numbers by mistake during cell classification. Type sniffing must preserve 64-bit integer values without floating-point degradation.

### ISO 8601 date cells

`ST_CellType` lets a date cell (`t="d"`) carry an ISO 8601 string in `<v>` instead of a day serial. A decoder that treats every unrecognized cell type as numeric parses that string as a float and aborts the whole conversion. It then cannot read a workbook with such cells from Strict Open XML, LibreOffice Calc, Google Sheets or `openpyxl` at all.

The streaming decoder maps every non-numeric `ST_CellType` value explicitly. It leaves the numeric path as the fallback for `n` and for a cell with no `t` attribute. An ISO date cell decodes to `DateTimeIso`, which classifies like the serial it stands for:

| Value | Column type |
|---|---|
| A date at midnight | `date` |
| A date-time | `timestamp` |
| A time-only value, such as `06:00:00` | `string`, as on the calamine path for `.ods` |

An empty or whitespace-only `<v>` is an empty cell, not an unparseable date.

### One mapping for dates and times in workbooks

`core/src/read/excel/cells.rs` is the one place that maps a stored form to a column type. The same date or time therefore reads the same from a serial, an ISO text cell and an ODS cell.

- An `xsd:date` with a zone is read as the written date.
- A time-only cell is `HH:MM:SS` text and its column is `string`, because Arrow batches here have no time type. The Parquet, Arrow IPC and Avro readers apply the same rule to time columns. A timestamp would need a date that the workbook does not hold.
- A fraction of a second follows the seconds of a time-only cell in three, six or nine digits, as in `22:30:00.250`. A whole second has none. ISO text and ODS durations keep up to nine digits. Serials are rounded to the millisecond, or to the microsecond when the column holds a serial that does not fit a whole millisecond. An ISO or ODS value with a non-zero digit past the ninth keeps its own text.
- An elapsed-time serial, such as a cell in the format `[h]:mm:ss`, is also text and makes its column `string`, below and above 24 hours alike. The text is hours, minutes and seconds whatever the format shows, so 1.5 is `36:00:00`. A fraction of a second is kept to the millisecond, and a negative value starts with `-`. An elapsed-time serial below -693594, or of 2958466 or more, is written as its number.
- Serial 0 is ambiguous, because calamine does not hand over the number format for `.xls` and `.xlsb`. `TemporalColumn` reads it as midnight only when its column holds another time-only cell or an elapsed-time serial, so a stray 0 does not turn a date or timestamp column into text.
- An ODS `PTnHnMnS` duration under 24 hours is a time-only cell.
- An ODS duration that is negative or 24 hours or longer keeps its ISO 8601 text, such as `PT30H00M00S`, and makes the column `string`. Every other ODS duration in that column then keeps its ISO 8601 text too. The value is not refused.
- In a 1904 workbook a serial from 0 up to 1 has no date part, so it reads like the 1900 one rather than on 1904-01-01. The exception is a zero in a format with no time-of-day part, which is the date 1904-01-01.
- Every other 1904 serial is a plain day count from 1904-01-01. calamine applies the 1900 leap-day skip to serials below -1402 as well, so `precise_datetime` moves those back by one day.

An unreadable value in a `date` or `timestamp` column fails with the detail tag `excel-date-time-unparseable` and the workbook path. This includes values in the last partial batch and values from the calamine readers.

### Excel's date range

Excel's 1900 date system covers only 1900-01-01 (serial 1) through 9999-12-31 (serial 2958465):

- Excel shows serial 0 as `1900-01-00` and a negative serial as `####`.
- openpyxl and pandas read a negative serial one day early.
- A serial of 2958466 or more is not a date at all.

The XLSX writer refuses a non-null top-level `Date32` or `Timestamp` value outside those years with `excel-date-out-of-range`, before the destination is replaced. The refusal has a kind of its own because the existing ones would mislead:

- `temporal-out-of-range` would claim that the value is outside Iqleb's calendar.
- `value-out-of-range` would send a delimited input back through the late-type recovery loop, which would write the column as text.

The writer does not fall back to ISO 8601 text plus a note. A note is easy to miss next to an output that opens as a valid workbook, and the clean result would be a silent loss of the stored type.

Two kinds of value are not affected. Nested temporal values are already JSON text. The workbook readers turn a time-only cell into text, so a time-only column is written to XLSX as text cells.

Inside the range, a timestamp later than 9999-12-31 23:59:59.999 is written as that instant, because its own serial could round up to 2958466.0. The final microseconds of 9999-12-31 therefore stay in range. Excel still rounds a displayed time to whole seconds, so a timestamp in the last half second of 9999-12-31 shows as `####` even though its stored serial is valid.

### Namespace-prefixed workbook parts

An XML element may carry any prefix bound to its namespace:

- The .NET Open XML SDK writes SpreadsheetML parts as `<x:worksheet xmlns:x="…">`, `<x:sst>` and `<x:styleSheet>`.
- Python's ElementTree binds the relationships namespace as `ns1`, so a sheet's relationship ID can be `ns1:id` rather than `r:id`.

A reader that compares qualified names never finds those elements and reports the part as truncated. A text search for `<workbookPr` misses a prefixed 1904 date system and shifts every date by 1,462 days.

The streaming XLSX reader follows these rules:

- It matches elements by local name, as calamine does.
- It takes a sheet's relationship ID from a prefixed attribute whose local name is `id`. An unprefixed `id` is in no namespace, so unlike calamine it is not read as one.
- The 1904 date system applies when any element whose local name is `workbookPr` sets `date1904`. Excel 2013 and later also write an `x15:workbookPr` inside `extLst`, after the real one. That element has no `date1904`, so it does not undo the setting.
- Namespace URIs are not checked, so parts without an `xmlns` declaration still read.
- Unprefixed attributes such as `r`, `t`, `s` and `date1904` are still matched exactly.

### Built-in East Asian and Thai date formats

The streaming XLSX/XLSM reader (`builtin_classification` in `core/src/read/excel/styles.rs`) handles all built-in East Asian and Thai `numFmt` IDs. It reads each Thai ID like its Latin counterpart:

| Thai ID | Read as | Latin counterpart |
|---|---|---|
| 71-74, 81 | Date | 14-17 |
| 77 | Timestamp | 22 |
| 75-76, 78, 80 | Time of day | 20, 21, 45, 47 |
| 79 | Elapsed duration | 46 |

It also reads a custom format as a date when its only date tokens are `aaa`, `aaaa`, `e`, `ee`, `gg`, `ggg` or `A/P`, as LibreOffice does:

- The token must be unquoted, outside brackets and not backslash-escaped.
- `E+` and `E-` stay scientific notation, and `General` is skipped.
- Any `0`, `#` or `?` placeholder in the first section keeps the format a number, as in `0 "gg"`, `[Red]0.00`, `\e0`, `0 aaa`, `aaa0` and `0A/P`.

Every other path is `.xls`, `.xlsb` and the calamine fallback for an `.xlsx` that the streaming reader cannot resolve. These paths keep calamine's classification when the workbook does not define the ID or uses those tokens. calamine 0.40 classifies built-in IDs internally, treats only 14-22, 27-36, 45-47 and 50-58 as dates or times, and does not expose XF ids. As a result:

- The East Asian IDs 27-36 and 50-58 read as dates and times on every path.
- The Thai IDs 71-81 and the custom tokens read as numbers on these other paths, so a date shows as a day serial such as `45306`.
- An `.xls` `FORMAT` record that defines an ID below 164 is honored.

The workaround is to save the file as `.xlsx` or to apply a custom date format. A fix in Iqleb is not built, because it needs a second BIFF8/BIFF12 style parser. Revisit this when calamine classifies the Thai IDs.

Two points about these results:

- ID 79 is an elapsed duration, as ECMA-376 18.8.30 defines it, where LibreOffice shows a date-time.
- IDs 71-74 and 81 are whole days only when the serial has no fraction, as for 14-17.

### Float precision in JSON and JSONL

Standard JSON float parsers can shift a full-precision floating-point number by 1 ULP (unit in the last place), which causes subtle data drift across round trips. JSON parsing must be built with exact float round-tripping (`serde_json` with `float_roundtrip` enabled), which guarantees exact bit-level parity with the string representation.

### Schema discovery in JSON and JSONL

JSON and JSONL records carry their own keys, so a new key, or a value that contradicts an earlier type, can appear in the last record. A schema fixed from a bounded sample either drops that field or fails after rows have already been written.

Conversion therefore fixes the schema from every record before it decodes any of them. Inspection keeps sampling, so a preview never scans a whole streaming input. The two are allowed to disagree, and conversion is the authoritative one. BSON, CBOR and MessagePack records also carry their own keys, and `core/src/read/binary_json.rs` follows the same split between conversion and inspection.

Discovery must not retain the dataset. Each record's keys and types are folded into schema state, and the record is dropped. The visitor shares the decoder's numeric, null, nested-shape and escaped-key rules instead of reimplementing them. Any record that it does not accept is read again by the decoder's own parse, so both passes accept the same records and report the same errors.

A conversion thus reads its input twice and assumes that it is stable across both reads, because it takes no snapshot:

- It compares the file's length, modification time and identity where the platform gives them. A JSON file is compared after discovery and at the end of the read, a JSONL file only after discovery. A JSONL file decoded in parallel chunks also fails when a chunk ends early. Each of these cases fails with `the file changed while it was being read`.
- A key that only the decode pass sees also means that the file changed. It fails before the destination is replaced.

Progress is reported against both traversals, so it advances once instead of filling twice.

### SQLite sidecar files and read-only folders

Reading a live SQLite database in WAL (write-ahead logging) mode causes SQLite to create temporary `-shm` and `-wal` files beside the database. Iqleb accepts this. Opening SQLite with `immutable=1` would prevent the sidecars, but it would silently skip uncheckpointed rows. Correctness takes priority over avoiding sidecars.

The immutable mode is only a fallback for read-only folders. It is taken when the first open fails with one of these codes:

- `SQLITE_CANTOPEN` (Windows)
- `SQLITE_READONLY_DIRECTORY` or `SQLITE_READONLY_CANTINIT` (Linux, macOS)

`open_immutable` still refuses when a non-empty `-wal` or any `-journal` file exists, so a hot journal or an unusable `-wal` is never read through.

The temporary copy to which standard input is staged is private, so `cli/src/piping/staging.rs` removes its `-wal` and `-shm` files with it.

Folder-permission tests need a user to whom the permission applies. Run as root, they run themselves again as uid 65534 in a child process (`rerun_without_privileges` in `core/tests/sqlite_database_files/unwritable_folders.rs`). They fail if the child fails or cannot be started. The child runs a copy of the test binary in the temporary directory, and the message for a child that cannot start says that this directory must be traversable by uid 65534.

### SQLite math functions

The bundled SQLite is built with `SQLITE_ENABLE_MATH_FUNCTIONS`, through `LIBSQLITE3_FLAGS` under `[env]` in `.cargo/config.toml`. A `VIRTUAL` generated column that calls `sqrt`, `ceil`, `power` and similar functions therefore reads as it does in any standard SQLite build. A build that overrides `LIBSQLITE3_FLAGS` in its own environment must keep the flag.

### Mixed types in SQLite columns

SQLite types each value, not each column, so a single column can contain both integers and strings. Such a mixed column is promoted to text and does not fail the conversion.

### SQLite identifiers that are not UTF-8

Standard SQLite statements can panic if table or column names contain characters that are not UTF-8. Metadata is retrieved with `pragma_table_xinfo` and identifier escaping, which ensures clean error reporting.

A database with a table or column name that is not valid UTF-8 is refused as `invalid-data` with the detail tag `sqlite-database-damaged`. Iqleb does not replace the invalid bytes.

### Optional ORC metadata length

`orc.proto` declares the PostScript field `metadataLength` as `optional uint64`, so an ORC file written without stripe statistics omits field 5 entirely. A reader that treats the field as mandatory, as published `orc-rust` 0.9 does in `read_metadata`, cannot open such a file at all.

An absent field 5 means a zero-length File Metadata section, not a malformed file. Iqleb's tail pre-flight defaults it to `0`, and so do both `read_metadata` and `read_metadata_async` in the pinned `orc-rust` fork (`iqleb-orc09` branch). `footerLength` stays mandatory in both layers.

No tail has to be rewritten for this case. `GuardedFile` serves these bytes as they are on disk, `len()` is the file's own length, and every chunk request is checked against it. The ceilings are the same as for any other ORC file:

- 64 MiB for the footer and metadata together.
- 256 MiB for a chunk. A read inside the stripe streams that were already admitted may be larger.

`GuardedFile` replaces only one range, the stripe footer, whose writer time zone `core/src/read/orc/writer_zone.rs` normalizes.

The default in the fork is required. A fork revision without it makes `orc::orc_without_a_metadata_section_opens_and_converts` fail with "Metadata length is empty".

### ORC timestamp nanoseconds

The Apache ORC C++ writer stores the negative fraction that pyarrow gives a pre-1970 timestamp as is. `1969-07-20 20:17:40.5` therefore arrives as -14182939 seconds and -500000000 nanoseconds. Published `orc-rust` 0.9 mishandles such values in two ways:

- It casts that count to `u64`, which overflows.
- It refuses any value with digits below the requested unit, so one nanosecond timestamp fails the whole file at Iqleb's microsecond precision.

The pinned fork decodes the nanoseconds as signed, as the C++ reader does, in `i128` arithmetic that no input can overflow. It truncates toward zero to the requested unit, as Arrow's cast between timestamp units does for a Parquet or Arrow nanosecond column. It still fails a value outside the unit's `i64` range.

An ORC nanosecond timestamp thus converts exactly like the same Parquet value. Two tests read the pyarrow fixtures in `core/tests/fixtures/orc-timestamps/`, which `scripts/fixtures/gen_orc_timestamps.py` regenerates:

- `orc::a_pre_1970_orc_timestamp_keeps_its_fractional_second`
- `orc::orc_nanosecond_timestamps_convert_like_the_same_parquet_values`

A fork revision without the rule fails both. The second also fails if the Parquet conversion changes alone.

### Animated WebP compositing

Iqleb composites animated WebP frames itself, because `image-webp` 0.2.4, behind `image` 0.25.10, differs from libwebp:

- It clears a disposed frame's rectangle only when the caller sets a background color.
- It sends every pixel of a blended frame through its blend, so an opaque channel value `c` comes out as `c - 1`.
- It approximates partial alpha differently.

It never exposes a frame's decoded pixels, so its output cannot be corrected afterward, and replacing it would change `Cargo.lock`.

`iqleb-image/src/frames/webp.rs` walks the `ANMF` chunks that start within the RIFF size, as libwebp's demuxer does. It decodes each frame's bitstream as a still WebP through the same decoder. It then composites the frame as `WebPAnimDecoderGetNext` in libwebp 1.6.0's `src/demux/anim_decode.c` does in its default non-premultiplied RGBA mode. The canvas starts transparent black, and the `ANIM` background color is ignored.

A frame is a key frame in any of these cases:

- It is the first frame.
- It covers the canvas, and it either has no alpha or does not blend.
- The previous frame was disposed and either covered the canvas or was a key frame.

Frames are drawn as follows:

- A key frame is drawn on a cleared canvas without blending.
- Any other frame is drawn over the previous canvas, after the previous frame's rectangle is cleared if that frame was disposed.
- Among those other frames, one that does not blend replaces its rectangle. One that blends copies pixels whose alpha is 255 and pixels inside the cleared rectangle, and blends the rest with libwebp's integer arithmetic.

A frame has alpha when it carries an `ALPH` chunk or its `VP8L` header sets `alpha_is_used`, as libwebp's demuxer decides. Iqleb follows that decision because libwebp draws a lossless frame whose bit is clear as a key frame even when its pixels are translucent. A file whose `VP8X` header declares no alpha is composited with the frames' own alpha and then written opaque, as `image-webp` and Pillow return it.

Two checks keep every frame within the canvas that the pre-flight checked:

- A frame rectangle outside the canvas is refused, so no composited frame is larger than the canvas.
- `image-webp` decodes a lossy `VP8 ` bitstream at the size its key-frame header states before it compares that size. Iqleb reads the header first and refuses a different size with the same `Inconsistent image sizes` error, so no frame is decoded larger than the canvas either.

### Which WebP bitstream the size check reads

`check_vp8_size` in `iqleb-image/src/frames/webp.rs` reads the bitstream that `image-webp` will decode, which depends on the path. `guard::decode_with` runs the check for every WebP before the decoder is built, and a read that runs out of data is left to the decoder.

For a still, which includes the still built for each frame, the walk skips the `VP8X` chunk by its declared size, as `image-webp` does. It stops at the first `VP8 ` or `VP8L` chunk, and a first `VP8 ` chunk is compared with the canvas. The two walks differ in where they end:

- `image-webp`'s own walk stops just past the RIFF size, refuses a still with both kinds inside it, and decodes a `VP8L` found alone there.
- Iqleb's walk runs to the end of the file, so stopping at the first image chunk keeps a lossless still decodable whatever follows its RIFF size.

For an animation decoded as one image, as `decode_from_path` does for `inspect`, `read_frame` in `image-webp` decodes the first `ANMF` frame's first chunk, or the chunk after its `ALPH` chunk whatever that chunk is named. The check compares that chunk with the frame's rectangle. `read_frame` never compares the chunk's size itself, and without the check a larger one panics after the full decode.

Only a key frame is compared. The key-frame bit is clear in a VP8 key frame and set in a `VP8L`'s `0x2f` signature, so a lossless bitstream whose bytes 3 to 5 happen to read `9d 01 2a` is left to its own decoder.

### Truncated JPEG and animated WebP

Two decoders accept a file whose data ends early:

- `image` 0.25.10 runs zune-jpeg in non-strict mode, so a JPEG whose data ends early decodes with the missing part zero-filled to flat gray. Without a check, a 902-byte file whose `SOF` claims 11000×11000 produces a 363 MB gray image.
- `image-webp` 0.2.4 stops at the end of the file without comparing it with the RIFF size. Without a check, an animation cut at a frame boundary reports and converts fewer frames.

The strict decoders already refuse truncated PNG, BMP, TIFF, GIF and lossy still WebP. Iqleb supplies the missing bytes of a few provable cuts, as described in [PNG and BMP files without their end](#png-and-bmp-files-without-their-end).

A truncated JPEG or animated WebP is refused as invalid data, with the `ImageError::InvalidImage` that every undecodable image gets and a message that says `file is truncated`. `iqleb-image/src/integrity.rs` checks the container before the pixels are decoded.

A JPEG needs an `EOI` marker after its last scan:

- The walk skips each length-prefixed segment by its length, so an `EOI` inside an `APPn` EXIF thumbnail does not count.
- It treats `FF00` stuffing, `FFD0`-`FFD7` restart markers and `FF` fill bytes in entropy data as part of the scan.
- A progressive file passes when its last scan is followed by an `EOI`. Bytes after that `EOI` are allowed.
- A JPEG that lacks an `EOI` although its data is complete is refused too.

An animated WebP, recognized by the animation bit in its `VP8X` flags, needs a file length of at least its RIFF size plus 8. Extra bytes after the RIFF size are allowed. A still WebP is not checked, so a lossless still keeps decoding whatever follows its RIFF size. A lossless still whose image data is cut is refused all the same, because `image-webp` reports an error when the bitstream runs out.

The check runs in these places:

- `guard::decode_with` runs it for JPEG and WebP next to `check_vp8_size`, before the dimension budget and the allocation. The 902-byte file is therefore refused without allocating its claimed canvas.
- `frame_count`, `decode_frame` and `decode_frames` run the WebP check, through `count_webp_in` and `with_frames`.
- `read_header_with` never runs it, so inspecting the dimensions of a cut JPEG stays possible.

There is no note and no opt-in flag for a truncated file, because both would reach the core, CLI and IPC surface.

### PNG and BMP files without their end

A PNG without its `IEND` chunk and a BMP without the padding of its last row are accepted, unlike a JPEG without `EOI`, because the data is complete and the cut is provable.

`iqleb-image/src/end_supply.rs` computes the missing end bytes only after the decoder reaches the end of the file:

- For a PNG whose last whole chunk is `IDAT` or `fdAT` and whose remaining bytes are a prefix of `IEND`, it supplies the rest of `IEND`.
- For an uncompressed BMP that misses at most the row padding its header implies, it supplies those zero bytes.

`gif_extensions::Lenient` serves the bytes when a file read reaches the end, which covers still and animated PNG alike. `decode_from_memory` decodes again on the completed bytes and keeps the first error if that fails. Healthy files never reach the end of the file, so they pay nothing.

The decoder still decides completeness. A PNG whose zlib stream or rows are short fails after the supplied `IEND`. `invalid_image` words that failure as truncated because the file lacks its end, whatever the decoder reported, so a damaged zlib stream in a file without `IEND` is worded the same. `decode_from_memory` keeps the decoder's own text.

Two similar cuts stay refused: a PNG whose last `IDAT` data is complete but whose CRC is missing, and an RLE BMP without its end-of-bitmap code.

### Translatable reasons in document diagnostics

A `Diagnostic` that a document adapter in `core/src/rich_content` builds can carry a `reason`: a stable id plus parameters such as counts, pages, lines and code points. The desktop app uses it to show the sentence in the user's language.

The Markdown, DOCX, PDF, EPUB, HTML, RTF, mail, markup and plain text adapters and the EPUB and HTML writers have reason enums. Some diagnostics have no reason and use the English fallback:

- The omission and loss diagnostics of the FB2, notebook, ODT, PowerPoint and text clipping adapters.
- Some that PDF text extraction and the PDF to HTML route add, such as `page without text`.
- Those built with `Diagnostic::refusal`. The adapters build none today.

The ids are enumerated in one place, `core/src/rich_content/reasons/`, with one enum per domain file, all listed in `mod.rs`. They are lower-kebab and prefixed with their domain, except the shared `content-left-out`, and `diagnostic_reason_ids()` lists them all. A producer passes a reason from that enum and never an inline string, so every id that is used is also in the list that the tests check.

The desktop app renders the sentence from `src/locales/<language>/reasons/<domain>.json`, which holds one `reason<PascalCaseId>` key per id in every locale. The English entry is exactly `construct: message` with the parameters substituted. The Rust tests `core/tests/diagnostic_reasons_*.rs` and `core/tests/diagnostic_reason_locales.rs` fail in these cases:

- The English entry differs from that text.
- A locale lacks an id.
- A template uses a parameter that the producer does not pass.

The desktop app falls back to the English `construct: message` text for an id it does not know, a sentence whose parameters are missing, or a diagnostic with no reason.

`construct` and `message` are always English strings, and the CLI text and `--json` output do not contain the reason. `reason` is skipped when serializing until the desktop app calls `emit_diagnostic_reasons()` at start-up, so only the IPC contract carries it.

## 4. Operating system and platform integrations

### Windows shell extension and native context menus

On Windows 11, the context menu verbs use a lightweight COM DLL that implements `IExplorerCommand` and is packaged through a sparse MSIX manifest. Windows 10 uses standard HKCU registry verbs.

The context menu runs `iqleb-app.exe convert-silent <paths> --to <fmt>` through direct process creation (`CreateProcess`). No shell interpreter such as `cmd.exe` or `powershell.exe` is involved, which prevents argument injection.

The shell extension handles file paths as native `OsString` from end to end, so files with uncommon NTFS character encodings convert without loss.

### The Tauri IPC Unicode boundary

Tauri's JavaScript IPC bridge transfers file paths as UTF-8 `String`. An NTFS file name that contains unpaired UTF-16 surrogates loses them at the JavaScript string boundary, where each is replaced by `U+FFFD`. The desktop window therefore cannot open such a file, while the context-menu path, which uses `OsString`, passes the name on unchanged and converts the file. SQLite input is the exception: on Windows it needs a path of valid Unicode, so such a database is refused. This is an architectural limitation of JavaScript string boundaries.

Every path that the backend sends to the window must survive the round trip through a JavaScript string, because Open and Reveal send it back and `KnownOutputs` accepts only paths it holds: the outputs of this run of the app and those of the stored conversion history (`admit` in `src-tauri/src/history.rs`). `plan_folder`, which lists a dropped folder, passes a name that isn't valid Unicode through `to_string_lossy`, so its conversion fails as a file that cannot be read (SEC-10 in [`security.md`](../security/security.md)).

### Repeated inputs in a folder plan

`plan_folder` lists each distinct input once, the way `iqleb convert` does. These all collapse to one entry:

- Two spellings of one file.
- A folder dropped with one of its own children.
- The same folder dropped twice.

`plan_output` takes the files of that list and does not expand folders or drop repeats itself.

The key is the same as the command line's: the canonical path, except that a symlink is keyed by its canonical parent folder plus its own name. A symlinked file and its target therefore stay two inputs, and each writes its output beside itself, while a path through a symlinked folder equals the real path. The command line's `input_key` is private to the binary crate, so the desktop app keeps a copy of its few lines.

Windows decides equality by the canonical path with its verbatim prefix and case as `canonicalize` returns them. That has not been exercised on Windows.

### Hidden names in a dropped folder

`is_skipped_in_folder` makes `plan_folder` skip every entry whose name starts with a dot or `~$`, or equals `Thumbs.db` or `desktop.ini` in any letter case. A folder drop therefore leaves out:

- The `._data.csv` AppleDouble companions that macOS writes to USB drives and network shares.
- Hidden files and folders such as `.hidden.csv` and `.git`. A hidden subfolder is skipped by the same rule and never entered.
- The `~$a.xlsx` owner files that Excel and Word keep beside an open document.
- Explorer's `Thumbs.db` and `desktop.ini`.

A file dropped by its own name converts as asked, skipped name or not.

`iqleb convert` takes no directory argument: it asks for the folder's files or a glob. A quoted wildcard skips only names that start with a dot (`require_literal_leading_dot`), so `'*.xlsx'` still matches `~$a.xlsx`.

Neither the desktop app nor the command line consults the Windows hidden file attribute. That has not been exercised on Windows.

### Write failures are worded once

One operating-system write failure (a full disk, a size limit, a read-only file system) has one wording, whichever library reports it. Without this rule, the message would carry the library's own prefix (`External:`, `Io error:`, `PNG:`), and one unusable temporary folder would be reported against the input, the output or the folder itself, depending on which reader or writer staged the file.

A writer that gets an error from a library reduces it to the operating system's own text with `IqlebError::write_error`, or with `iqleb_image::os_failure_text` for an image encoder. The function finds the `io::Error` inside the error's source chain and keeps its text, such as `File too large (os error 27)`. An error with no operating-system cause keeps its existing text.

A file staged in the temporary folder is refused with `IqlebError::temp_unusable(what, cause)` alone. It fixes the path to the temporary folder, so in every staged format the folder is the file named after `Failed while writing` and in `errorFields.path`, and the sentence names `what` could not be staged.

Text is parsed for three libraries. Iqleb then reads the code or strips the `at path` suffix from the text:

- `image`'s PNG encoder and `rust_xlsxwriter` hand the operating-system error over as a string or a panic message (`Os { code: 27, ... }`).
- `tempfile` hides the cause behind its path wrapper.

The `SIGXFSZ` default action, which kills the process before a size-limit write can fail, is not covered by this rule.

### Only regular files are replaced

`TempOutput` commits by renaming its staged file over the destination, and a rename replaces whatever node has that name. Without a check, `-o /dev/null` run as root would replace the null device with a regular file, and a FIFO or a symbolic link destination would be replaced the same way.

`preflight_output_directory` refuses an existing destination that `symlink_metadata` doesn't report as a regular file, with the `output-not-regular-file` detail. The check runs once the input's size has been read, so that a missing input is reported as `Could not read` first, and before the input is opened. Iqleb never writes such a destination in place: the command line points users to `-o -`, and the desktop app only picks names that don't exist, apart from a regular file it may replace under [Replace only ever takes the planned name](#replace-only-ever-takes-the-planned-name).

Symbolic links are refused, not followed. Writing through a link would let one planted in a shared directory such as `/tmp` redirect a conversion run as root onto any file, and `-o /dev/stdout` would replace a file that the shell had opened for appending.

The check isn't atomic with the rename, so a destination that changes type between the preflight and the commit is still replaced.

### A folder caught mid-removal is not a link escape

On Windows, a folder that another run or thread is removing answers in two misleading ways for a moment:

- Resolving it can succeed and name a place under the volume's hidden `\$Extend\$Deleted` folder, because the handle was opened just before the name went away.
- Probing or creating it can fail with "Access is denied" until the remover closes its handle.

`cli/src/inputs/created_dirs.rs` handles both:

- It accepts a resolved path only if the folder still exists afterward. Otherwise the folder is treated as missing and, for a requested folder, created again.
- `outlast_removal` repeats a denied probe after 1, 4, 16 and 64 ms before believing it. A folder that is really denied costs 85 ms more and reports the same error.

The link check itself is not relaxed: a path that resolves outside `--output-dir` while its folder still exists is refused. The race test in `cli/src/inputs/tests/pending_removal.rs` fails within a few rounds without either half.

### A parent still being removed is waited out

On Linux, while `rmdir` of a parent is in progress, `stat` can still report the parent as a folder although creating anything inside it already fails with "No such file or directory". A remover that is preempted inside that window outlasts any number of immediate retries.

When `create_tracked` gets that error, it calls `mkdir` on the parent before reporting it. That `mkdir` waits on the directory lock that the removal holds, then either finds the parent still there or creates it again. The next attempt of the caller's `retry_not_found` (in `create_output_dir` and `canonical_requested`) then sees the settled state and creates the folder.

Recreating the parent gives no new reach. It is always an ancestor of the folder that `create_tracked` was already asked to create, so the run would have created it anyway had it been missing a moment earlier. It is recorded with the other created folders, so cleanup removes it again if it stays empty. Refusing with an error instead would fail a conversion only because another run tidied up an empty folder at the same moment.

On macOS the same window makes `mkdir` answer "Invalid argument" (`EINVAL`), so `outlast_removal` repeats that error there too.

The test `a_folder_inside_a_parent_another_thread_is_still_removing_is_created_once_the_removal_ends` in `cli/src/inputs/tests/pending_removal.rs` failed in each of six Linux runs without the `mkdir` on the parent.

### Windows path edge cases

`core/tests/windows_path_edges/` pins how one conversion treats awkward Windows paths, one file per concern.

These convert like ordinary paths:

- Paths past `MAX_PATH`.
- Verbatim `\\?\C:\` paths and `\\.\C:\` device-namespace drive paths.
- Arabic, right-to-left-mark and emoji names, up to 254 UTF-16 units.
- A folder whose name ends in a space, reached through a verbatim path.

At the level of the engine, which these tests call, an existing output is replaced by default (`OnExisting::Replace`) and kept under `OnExisting::Preserve`. This also holds when it is spelled in another letter case, with a verbatim prefix, or with trailing dots or spaces. The programs choose their own defaults: the command line refuses an existing output unless `--overwrite` or `--skip-existing` is given, and the desktop app adds a number.

An output that names the input is refused as `output-is-input`, and the input keeps its bytes. This holds for the same text and for a spelling through `.`, `..`, `/`, another case, a verbatim prefix or trailing dots and spaces.

Win32 drops trailing dots and spaces from the last name, so `-o data.jsonl.` writes `data.jsonl`, as the CLI reference documents for format inference. Iqleb does not refuse such a name. Through a verbatim path the operating system keeps them, which is why a `folder ` directory is reachable only that way.

Reserved device names:

- The device test asks Windows itself. For each of `NUL`, `CON` and `COM1` in mixed case, with no suffix, an extension, trailing dots or spaces, it opens the name in a scratch folder. Every name that does not leave a regular file there must be refused as `write-failed` with nothing written. That keeps the test true on Windows versions that reserve fewer names with extensions.
- A `NUL` input is refused without writing an output.
- Under a verbatim prefix, `NUL.jsonl` and `COM1.jsonl` are ordinary files and are written.
- `\\.\NUL`, `\\?\NUL` and `\\.\CON` are devices and are refused.

Read-only targets:

- The read-only attribute on a Windows folder does not stop file creation, so a conversion into such a folder succeeds.
- A folder whose ACL denies adding files (or a `0o555` folder on Unix) is refused as `write-failed` naming the folder, and nothing is left in it.
- A read-only existing output is not replaced: the refusal is `write-failed`, the old bytes are kept and no staging file is left.
- Replacing an output that is a hard link to the input renames a new file over that name, so the input keeps its bytes.

`\\server\share` and `\\?\UNC\` paths need a real network share, which these tests must not touch, so they are not exercised. 8.3 short names are not exercised either, because a volume can have them turned off.

### Desktop inputs must be regular files

A named pipe with no writer blocks `open(2)` forever, and a blocked open never observes the cancellation token. If the desktop app opened one, the single-file screen would stay on `Reading…` with no button, and a batch would keep the row `In progress` and `Cancelling…`.

`ensure_regular_input` in `src-tauri/src/inputs.rs` runs `std::fs::metadata`, which follows symbolic links, before the first open in each of these:

- The single-input commands `inspect_file`, `image_thumbnail`, `convert_file`, `convert_sheets`, `convert_frames`, `convert_slides`, `convert_members`, `convert_plan`, `estimate_pdf_pages`, `plan_pdf_pages`, `plan_split` and `plan_video`.
- Each input of `convert_combined_pdf`.
- Each batch row.
- The Explorer shell conversion and Open in Excel.

A FIFO, socket or device is refused with the `io` error kind: `Could not read '<path>': it is a FIFO, not a regular file; convert a regular file instead`. Regular files, including links to them, pass.

The same single-input commands, and `convert_combined_pdf` for each input, refuse a folder, or a link to one, with the `input-is-folder` error kind (`'<path>' is a folder, not a file`, localized), never with the operating-system text `Is a directory (os error 21)`. An `.rtfd` folder is the exception: it is one document, so it passes.

A dropped folder is handled as follows:

- The drop handler sends one dropped path with a supported extension to `inspect_file`. When that answers `input-is-folder`, it opens the path's folder plan, so a dropped `sales.parquet/` behaves like the same folder named `sales`.
- A `.fwf` or `.dat` path asks for its layout at once and is not inspected before that, so `path_kinds` says whether it is a folder. Its plan then opens, unless that screen was left or read again before the answer.
- A folder in a multi-drop is walked into the same selection plan.

The check is not atomic with the open, so a file replaced by a FIFO in between, or a stalled network mount, can still block. Neither is covered. The command line applies the same rule in `check_regular_input`.

### Keep subfolders in a folder plan

While Keep subfolders is on (the default), a folder plan saved to a chosen folder writes each result in the same subfolder of that folder as its original has under the opened folder. `convert_plan` takes `mirror: { root }`, and `src-tauri/src/inputs/mirror.rs` maps each input through `iqleb_core::mirrored_output_dir`. That is the same mapping as the command line's `--source-root`, so the desktop app and the command line place a file in the same subfolder.

A name that is taken follows the window's If it exists choice, not the command line's flags. The mirrored names are reserved like every desktop output, so "Add a number" (the default) writes `name (n)` and "Replace" replaces an existing regular file. Replace never takes an input of the same run, which `Replaceable` checks by file identity, also when the chosen folder is inside or equal to the opened folder. The command line's `--overwrite` and `--skip-existing` are not offered, because the Saving group already holds that choice for every desktop conversion, and leaving files out is the plan's Skip.

There is no fan-out inside a plan: a workbook, deck or PDF in the folder converts to one output, as in every plan. Its sheets, slides or pages are converted by opening that file alone, which the plan offers on every file.

Containment rules:

- An input outside the opened folder fails alone with `outside-source-folder`.
- A mirrored subfolder that resolves outside the chosen folder through a link fails alone with `outside-output-folder` before anything is created.
- Subfolders that a run created and left empty are removed.
- When the chosen folder sits inside the opened folder, the files already in it are left out of the run, each with a skipped outcome of kind `inside-output-folder`.

A run has at most one root. Several dropped folders open one selection plan, which has no root and no Keep subfolders, because Iqleb never guesses a common ancestor.

The switch appears only where it changes something: for a folder plan (not a selection) saved to a chosen folder whose files sit in subfolders. Next to the originals, every result already lands beside its input.

### Several files open as one plan

Two or more paths, files or folders, open one selection plan through `plan_folder`. A selection has no root, so it never offers Keep subfolders.

With two or more pictures going to PDF, the plan offers one switch, off by default, to write one PDF for all pictures. When it is on:

- The pictures leave `convert_plan`, and `convert_combined_pdf` writes them in the order the plan lists them.
- The PDF has an operation ID of its own when other files ran first, so Cancel stops it and the run shows one result row for it.
- A failure of that PDF is retried with Try the failed files again, like any failed file.
- A second switch puts every frame of an animation in the PDF.

### Staging and reservation names have a fixed length

A staging name built as `<output name>.<nonce>.iqleb-tmp`, or a reservation marker built as `.<name>.iqleb-reserve`, would be longer than the destination's name. A legal name of about 229 to 255 bytes on Linux and macOS, or UTF-16 units on Windows, then couldn't be written, and the error would blame the output directory. Both names therefore have a fixed length:

| File | Name | Length |
|---|---|---|
| Staging file | `.<nonce>.iqleb-tmp` | At most 45 bytes |
| Reservation marker | `.<hash>.iqleb-reserve` | The hash is 64-bit FNV-1a over the reservation identity, in 16 hex digits |

Both temporary files stay beside the destination, so the commit is still a rename within one directory. FNV-1a is written out in `src-tauri/src/inputs.rs` because `DefaultHasher` may change between Rust releases, and builds that use the same identity rules derive the same marker. A hash collision can only make a second name skip to its next counter.

The reservation identity depends on the system:

- On Windows and macOS, each path component that is valid Unicode uses Unicode lowercase. A component that isn't representable as Unicode keeps its native units and uses ASCII-only folding. Linux preserves case.
- On macOS the path is first put into canonical decomposed form (NFD) by `iqleb_core::output_identity`, because APFS and HFS+ give the composed and the decomposed spelling of a name one file. The command line's collision check uses the same function.
- Windows and Linux keep such spellings apart, so the identity doesn't normalize there. A macOS volume that keeps them apart, such as some network shares, costs a refused batch or a number in the name, never a lost result.

The destination keeps its original spelling, and the identity doesn't reproduce every file-system-specific name comparison.

When the full name would push the staging path past the path limit, `TempOutput::reserve` uses the shorter `.<sequence>-0-0.iqleb-tmp`, which still has the three hex parts that the desktop sweep recognizes. The limit is 4,095 bytes on Linux and 1,023 elsewhere on Unix, and the room reserved includes the one-byte mode probe. A path with no room even for that is refused with `output-name-rejected` naming the path length. The shorter name is not used on Windows.

Older and newer builds that run at the same time may not see each other's reservation for some non-ASCII names, because the marker hash of a build without Unicode lowercase, or without the decomposed form on macOS, differs for those names. Marker hashes of ASCII names are the same in all of these builds.

`preflight_output_directory` first reserves a staging file, so a missing or unwritable directory keeps its directory advice. It then reports a destination whose metadata lookup fails with `ErrorKind::InvalidFilename` against the file, with the `output-name-rejected` detail. That error kind is `ENAMETOOLONG`, or Windows error 123 for a name that is too long or has a character such as `?` or `|`. The desktop allocator treats such a name as free, so the conversion reports it for that item alone.

### Abandoned staging and reservation files are reclaimed

A killed or crashed process runs no destructor, so the reservation markers of its batch and the staging file of each output in progress stay beside the inputs. Without a sweep, later conversions would skip the marked names forever: converting the same inputs again would write `name (1)` although `name` was never written.

The desktop app ends through `process::exit` when its last window closes, which runs no destructor either, so it removes its live claim files when Tauri reports the exit. On macOS, closing the window only hides it.

#### How a file is claimed

Staging files are `ClaimedFile`s (`core/src/claim.rs`): created exclusively and held open until their owner renames or removes them. Reservation markers and the copy of standard input are `ClaimedFile`s too, but on Unix each is created exclusively and closed at once:

- A marker is closed because of the [open-file limit](#open-file-limit).
- The copy of standard input is closed because macOS treats an `flock` as conflicting with the byte-range locks that SQLite takes, so a locked copy reads as `database is locked`.

A held file is claimed in a different way on each system:

- On Windows the handle is opened without `FILE_SHARE_DELETE`, so no other handle can delete or rename the file. The live-claim registry, not the `ClaimedFile`, owns that handle. It is closed under the registry lock just before the owner's own rename or delete, or by the second-interrupt sweep before it deletes the file. Every other handle that Iqleb opens on a claimed file keeps Rust's default sharing, which includes delete, so neither path is blocked by Iqleb itself.
- On Unix the owner holds an exclusive `flock` (`File::try_lock`) and renames or unlinks while still holding it. After locking, it checks that the path still names the file it created. If a sweep removed the file in between, it treats the name as taken.

A process that exits closes its handles, which ends its claims.

Two different sweeps delete these files:

- The interrupt sweep, or second-interrupt sweep, runs in the command line. The first interrupt, such as Ctrl+C, asks the conversion to cancel. A [second interrupt](conversion-cancellation.md#second-interrupt) deletes every file that is still in this process's live-claim registry (`remove_live_claims`) and exits. The desktop app makes the same call when it exits.
- The [desktop sweep](#the-sweep) runs when the desktop app reserves output names for a conversion. It deletes files that another process, or an earlier run, left behind in the output folder.

One owner gives the handle up early. The video-to-audio re-encode (`core/src/convert/video_audio.rs`) reserves a staging file and then lets the video pipeline publish the decoded audio onto that path, so it calls `TempOutput::unhold` first. The path stays in the live-claim registry, so the interrupt sweep and the owner's drop still remove the file. What guards the file after that call is listed under [Released staging file](#released-staging-file). That inner publish always replaces, whatever the caller asked for the final output, because its target is the route's own staging file.

#### The rename to the final name

On non-Windows targets, `publish_over` calls `std::fs::rename` directly with no fallback.

On Windows, the rename is tried again for up to 200 ms after "access denied" (5) or a sharing violation (32), because a virus scanner or the search index can hold a new file for a moment (`core/src/claim/held.rs`). Each try works as follows:

1. It renames. If that succeeds while a previous try left a displaced backup tracked, the displaced backup is discarded.
2. If the rename fails and a displaced backup is already tracked, that backup is inspected again and reconciled instead of calling `ReplaceFileW` again.
3. Otherwise, only when `std::fs::rename` fails with OS error 5 (`ERROR_ACCESS_DENIED`) and the destination is an existing regular file that is not read-only (`symlink_metadata`), Iqleb reserves a unique empty placeholder beside the staging file, named `.<pid:x>-<seq:x>-<nanos:x>.iqleb-old` (`create_new`). It records the placeholder's `(volume_serial_number, file_index)`, closes the handle, and calls `ReplaceFileW`. Holding the handle open would make `ReplaceFileW` fail with error 1175.

If reserving the placeholder fails, the first error is returned and no unowned `<staging>.old` path is touched. When `ReplaceFileW` succeeds, the owned backup is discarded. When it fails, the first error is reported, and `inspect_backup` checks the file identity and size:

- An untouched zero-byte placeholder is discarded without calling `move_noreplace`.
- A missing backup clears the tracked entry.
- A different or unreadable file is restored with `move_noreplace`, and stays tracked as `displaced` across tries if the restore fails.

The sweep never removes `.iqleb-old` files. A crash between reserving the placeholder and calling `ReplaceFileW` leaves a zero-byte `.iqleb-old` file, and a failed restore leaves the displaced old output. That is preferred to the risk of deleting an unowned neighbor.

#### Owner-only until published

On Unix no other account can read a working copy. Every file that Iqleb creates beside an output or in a staging area, except in the private folders below, is created exclusively with mode `0600`:

- Staging files, reservation markers and staged standard input.
- The temporary copies that the Excel readers make.
- The file inside the private staging directory of the Word and PowerPoint writers. The directory itself is `0700`.

Scratch files with no name, such as spooled rows (`core/src/scratch.rs`), cannot be opened by path.

A working copy that keeps the default mode lives in a folder of mode `0700`, which no other account can enter:

- The values of a table on its way to PDF or Markdown, for the conversion, and on its way to PDF for the desktop page estimate (`PrivateStaging`, in the temporary directory).
- The `.html-tables` alias of a page that the command line or the desktop app reads as tables (a hard link, a symbolic link or a copy, in the temporary directory).
- The pages of a comic book (`.iqleb-comic-*`, beside the output).

The mode is set when the folder is created, so a run that is killed leaves only a folder of that kind.

`ClaimedFile::rename` and `link_noreplace` give the staging file its final mode through the open descriptor just before publishing. An overwrite keeps the destination's permission bits. Any other destination gets the default `0666` minus the umask, read from a short-lived empty probe file created beside the staging file. The probe is registered with the live claims, so an interrupted run removes it, and is named in the staging shape, so the desktop sweep reclaims it after a crash. If the final mode cannot be applied, the file stays `0600`, never more accessible.

These modes do not apply on Windows.

#### The sweep

`remove_if_abandoned` removes a file only when all of these hold:

- No process holds it.
- No live `ClaimedFile` of the sweeping process owns it.
- Its modification time is more than five seconds from the local clock, in either direction.

On Windows it tries the delete, which fails while the owner's handle denies delete. On Unix it takes the lock and checks the file's identity first. On both, the per-folder gate described under [Open-file limit](#open-file-limit) keeps a sweep out of a folder where another process still has a reservation.

Every desktop conversion (single file, batch, sheets, frames, context menu) sweeps each output folder once before it reserves names there. The preview of the names, `plan_output`, reserves nothing and does not sweep. The sweep is passed every regular file that Iqleb's own naming proves it made:

- `.<16 lowercase hex>.iqleb-reserve`, and empty.
- `.<hex>-<hex>-<hex>.iqleb-tmp` (process ID, sequence, nanoseconds).

A leading dot and a suffix alone are not proof. A user's `.notes.iqleb-reserve` or a finished export named `.archive.iqleb-tmp` keeps its bytes, and the command line's `IQLEB-case-probe-*.iqleb-tmp` probe is left alone. A user file that copies the exact nonce shape of a staging file still looks abandoned, because a partial staging file has no content marker to check.

Older builds reserved with a marker directory. The sweep never removes one, because an older process that still owns it looks exactly like an abandoned one, so a directory that marks a current name keeps that name skipped.

#### Open-file limit

On Unix a marker is a closed, empty file made with `create_new`, so reserving names holds no descriptor per file. If each of N markers were held open for the whole run, a batch near the default `ulimit -n` of 1,024 (256 on macOS) would leave no descriptor for the engine's own files, and every row would fail with `needs-memory` or `write-failed`. Another process still cannot take the name, because it sees the marker.

What stops a sweep from removing a closed marker is a shared `flock` on a per-folder gate file, `.iqleb-<hash of the folder>.lock`. It is held while any reservation in that folder is alive and released with the last one. A sweep takes the same gate exclusively and skips the folder when it cannot. The process that sweeps its own folder drops its gate for the sweep and takes it back after. The batch therefore holds one descriptor per output folder, not per file. The kernel drops the lock on a crash, which lets the next sweep reclaim the folder's markers.

Gate files:

- They are empty and are never deleted, because deleting one while another process holds it would void that lock. One gathers per output folder ever used.
- On Linux and macOS they live in `iqleb/gates` under `$XDG_STATE_HOME`, or under `~/.local/state` when that is unset or not an absolute path. The app keeps that folder at mode 0700 and the files at 0600, so only the account that runs the app can reach them.
- On Windows they stay in the account's temporary directory. Windows takes the same gate, which also covers the instant in which the owner has released its delete-denying handle and not yet renamed. Its markers and staging files stay handle-based claims.
- A reservation that cannot take the gate within two seconds is refused with `output-reservation-failed`.
- If the gate file cannot be opened, or its file system has no locks, the batch is not protected from another instance's sweep.

A reservation that still hits `EMFILE`, `ENFILE` or Windows error 4 reports `output-reservation-failed` naming the open-file limit. On Linux and macOS a batch is refused before any conversion when the soft `RLIMIT_NOFILE` is below the worker count plus 64. The limit is read from `/proc/self/limits` on Linux and with `getrlimit` on macOS. Other Unix systems skip that check and rely on the reservation error. The cap of 2,000 convertible files per folder plan still applies; the descriptor limit matters only for the number of output folders.

The command line's fan-out (`--sheet all`) keeps shared workbook archives open for the whole run, and each can also hold the descriptor of its shared-string table, so up to 64 workbooks cost up to 128 descriptors. On Linux, `bound_sharing_by_open_files` caps sharing at `(soft limit - jobs - 16) / 2` workbooks, read from `/proc/self/limits` like the desktop check, and shares none when that is 0. Elsewhere, or when the limit cannot be read, the cap is 64. A workbook that is not shared is opened for each conversion, so a low limit slows the run and never changes its outputs. The margin of 16 covers the standard streams, the output folder gate, and the descriptors that a job holds while it reads and writes (about 4 per job at `ulimit -n 12`).

#### How an open-file limit failure is worded

An `EMFILE`, `ENFILE` or Windows error 4 behind a `write-failed` is worded as the open-file limit with the `output-open-file-limit` detail. The advice is `ulimit -n` or fewer `--jobs`, never another output directory. For this detail and its input-side counterpart below, the desktop app shows its own advice instead: close other apps or convert fewer files at a time.

On the input side, the same errors behind `Could not read` (kind `io`) or `read-failed` carry the same sentence and the `input-open-file-limit` detail, so scripts can tell the two sides apart, and the file name stays. `IqlebError::io` and `IqlebError::read` classify the error for every reader, sniffing and compression path that uses them. These paths need more:

- The Parquet footer decoder wraps the `io::Error` in a `ParquetError::External`, so `footer_error` unwraps it before it can be worded as an invalid file.
- A library message that ends with the operating-system error, such as ORC's `External error: Failed to read, source: Too many open files (os error 24)`, is recognized by `IqlebError::read`. A header, key or table name that merely contains the text is not.
- `page_error` turns a Parquet page failure that ends that way into the same `Could not read` (`io`) refusal as the footer path, before it can claim a damaged data page.
- `IqlebError::temp_unusable` keeps its `couldn't write X in the temporary directory` prefix but ends a descriptor-limit cause with the open-file-limit advice (`output-open-file-limit`) instead of the `TMPDIR` remedy.
- The workbook sniff (`zip_kind_of` in `core/src/read/excel.rs`) lets an `EMFILE` while opening an `.xlsx`, `.xlsm`, `.xlsb` or `.ods` package surface as an `io` failure instead of "looks like a ZIP package that holds no workbook".
- The DOCX route words an `EMFILE` like every other writer. `map_docx_write_error` turns a `DocxWriteError::Io`, or a `code: io` refusal whose message names the operating-system error (package write, reopen, atomic output), into `write-failed` with `output-open-file-limit`. A `code: io` refusal from DOCX import staging becomes `read-failed` with `input-open-file-limit`.

#### Release-to-rename gap

On Windows a commit closes the delete-denying handle just before it renames the staging file. Unguarded, a sweep in that instant deletes the file, and the conversion fails with a write error after all its work. Without the rules below, that happened in about 1 run in 12 to 30 with eight conversions started at once into one folder.

The gate cannot close that gap inside one process, because a conversion that sweeps a folder drops its own shared gate lock for the sweep. The claim registry does. It lists a claim's path until the `ClaimedFile` is dropped, which is after the rename, and the sweep skips every path it lists, matching the file name and the canonical folder. The registry lock is not held while the sweep resolves folders: the sweep copies the claimed paths with the same file name and compares their canonical folders after releasing the lock.

For a process that holds no gate, such as the command line, the five-second grace period narrows the gap and does not close it. As a commit releases the handle for its rename or link, it sets the file's modification time, so a sweep that reads the time after that sees a file modified moments ago. Three details of the grace period:

- A claim that gave its handle up through `unhold` has nothing to stamp at its rename, so its grace runs from the last write to the file. The interrupt sweep and a dropped claim do not stamp the file, because they delete it.
- Five seconds is the 2-second timestamp step of FAT plus three seconds for a stalled owner.
- A time ahead of the clock counts the same way: up to five seconds ahead is recent, and further ahead is abandoned. A leftover stamped in the future by a clock set back, a restored snapshot or a FAT time-zone shift is therefore still reclaimed.

A crashed run's files are older than five seconds for every later sweep. A conversion started within five seconds of the crash leaves them and numbers its names past the leftover markers, and the next one reclaims them.

On Unix the staging file keeps its lock until the claim is dropped, so the gap does not open there. The registry and grace-period rules still apply.

#### Released staging file

`TempOutput::reserve` takes no lock on the folder. It holds only the file: a handle that denies delete on Windows, an `flock` on Unix. The per-folder gate is taken by the desktop app alone, while one of its reservations in that folder is alive, so a command-line re-encode runs without it.

Dropping the sweep gate or the desktop pending lock unlocks it explicitly instead of only closing its file. A child that another thread is starting holds a duplicate descriptor until it execs, which would keep the `flock` taken and make the next sweep of that folder skip it.

After `unhold`, the staging file of a video-to-audio re-encode is guarded as follows, besides that gate in a desktop run:

- Against a sweep by its own process: the live-claim registry, until the route ends.
- Against a sweep by another process while the decoded audio is being written: on Unix the `flock`, which `unhold` does not release; on Windows a command-line run has nothing once the file is five seconds old. The reserved file is still empty then, and the inner publish renames the decoded audio onto that name whether or not the file is there.
- Against a sweep by another process after the inner publish: the five-second grace, on both systems. The `flock` stays with the replaced empty file, so it does not cover the published one. The route opens its decoder at once, and `convert_audio` then reads the file's size by path; from there on it uses only the open handle.

No gate is added for this window, because losing the file costs nothing once the encoder has started. What remains is a run without the gate that stalls for more than five seconds between the inner publish and that size read while another process sweeps the folder: it fails with a read error and leaves the destination untouched. The encoder writes to a staging file of its own, which stays held, and only that file becomes the output. A test removes the released file during the encode and gets the same output bytes. On Windows that rests on the decoder's handle sharing delete, which has not been run there.

#### Remaining gaps

- The sweep reads the modification time and then deletes, and the two are not one step. On Windows a process that holds no gate can release its handle and stamp the file between a sweep's time check and its delete. That conversion then fails with a write error and leaves the destination untouched. Closing the gap needs a delete-access handle that shares nothing and a second read of the time through it.
- The grace period compares the file's time with the local clock, so it does not cover a network folder whose server clock is more than five seconds behind or ahead.
- Where `flock` isn't supported, Unix files stay unclaimed, and the sweep, unable to lock them, removes none.
- An older build's staging file has no claim, so a sweep can remove it while that build is still writing it, and that conversion fails.

### A scratch-file name refused as access denied

`tempfile` 3.27 makes one attempt per anonymous temporary file and treats only `AlreadyExists` as a taken name. On Windows the exclusive create it uses (`CREATE_NEW` with `FILE_FLAG_DELETE_ON_CLOSE`) answers error 5, access denied, when the random `.tmpXXXXXX` name belongs to one of these:

- An existing directory. `tempfile::tempdir` draws from the same names, and a host that runs the test suite gathers thousands of leftover ones.
- A file that is still delete-pending.

Without a retry, one unlucky name fails a whole conversion as an unwritable temporary directory.

`scratch::file` in `core/src/scratch.rs` is the only way `iqleb-core` makes an anonymous temporary file. It asks again, up to 4 times in all, when the refusal is `PermissionDenied`, and each attempt draws a new name. The XLSX writer's worksheet file is created inside `rust_xlsxwriter`, so `write/xlsx.rs` repeats `add_worksheet_with_constant_memory` under the same rule. That is safe because the call creates its file before it changes the workbook.

A temporary directory that really is unwritable refuses every attempt and is reported with the usual wording. The retry is tested through an injected creation function (`core/src/scratch_tests.rs`), because the colliding name cannot be chosen from outside `tempfile`.

### A refused thread start does not fail a conversion

A refused `thread::Builder::spawn` (`RLIMIT_NPROC`, a pids limit, a busy host) does not fail a conversion inside `iqleb-core` or the command line. Every stage falls back to the calling thread. The desktop app's `spawn_blocking` calls are an exception, described at the end of this section. The fallbacks are:

- `pipelined` runs the reader inline.
- The Parquet writer encodes inline when no encode worker starts, and continues with the workers that did start otherwise.
- `map_parallel` runs a share of the items on the calling thread and ignores a refused extra worker.
- The parallel text reader continues with the workers that started. When not even its first worker starts, it decodes the same ranges in order on the calling thread, byte-identical to the threaded path.
- The command line's standard-input copy falls back to a plain blocking copy on the calling thread, which gives up cancellation polling while it waits on a read.
- The staging cleanup thread ignores a refused spawn.

The streaming XLSX sheet reader (`xlsx_stream`) and the SQLite reader keep their state in an owned value that a refused spawn hands back (`spawn_or_return` in `core/src/worker_fallback.rs`). The same second pass or row scan then runs on the calling thread into an anonymous Arrow IPC spool file in the temporary directory. The batches stream back from it in the order the worker would have sent them, followed by any error it would have sent. A pull iterator over a zip entry or rusqlite rows would have to own what it borrows, which `iqleb-core` cannot write under `#![deny(unsafe_code)]` without a dependency. The spool costs disk instead of a thread and keeps memory bounded by one batch. A spool that cannot be created or written is worded with the temporary-directory sentence and its operating-system text, never as a damaged file. The `--verify=counts` re-read of an `.xlsx` output goes through the same reader and so passes under the limit.

The desktop crate starts a thread in three places outside its tests:

- The Linux opener reaper in `commands/open.rs` uses `thread::Builder::spawn`. A refused start drops the child and still returns success, because the opener launched.
- `take_back` in `keyboard.rs` on Windows uses `thread::Builder::spawn`. A refused start leaves the keyboard where it is.
- `refresh_on_start` in `finder_menu.rs`, called on every system when the app starts, uses `std::thread::spawn`, which panics on a refused start.

The `tauri::async_runtime::spawn_blocking` calls in `src-tauri/src` are not wrapped. They are in `history.rs`, `inputs/saving.rs` and, under `commands`, in `batch`, `choose_folder`, `convert`, `convert_combined`, `estimate_pdf_pages`, `inspect`, `plan_folder`, `plan_output`, `plan_pdf_pages`, `plan_split` and `video_plan`. tokio 1.53.3 panics with "OS can't spawn worker thread" in its blocking pool only when no idle blocking worker exists and the operating system refuses a new one, and it offers no fallible `spawn_blocking`.

The other parallel code in `src-tauri` only reads `available_parallelism` and passes the job count to `iqleb-core` (`map_conversions`, the Parquet writer), which the fallbacks above cover.

## 5. Development and testing methodology

### Mutations are applied and reverted in one operation

A deliberate code mutation that checks whether a test suite catches it can stay in the tree if the work is interrupted or killed between the break and the revert.

Every mutation and its revert therefore belong to the same atomic operation, and a mutation is never left in place between two commands. Run mutations through `node scripts/mutation-sweep.mjs`, which applies one at a time and restores the exact original bytes of the file. See [Mutation sweeps](../contributing/workflow/evidence-and-sweeps.md#mutation-sweeps).

### Single source of truth for the format matrix

Format definitions maintained in both TypeScript (`src/`) and Rust (`core-formats/`) would drift apart. `core-formats/src` is the single authoritative matrix: `lib.rs` re-exports `input_format.rs`, `output_format.rs`, `family.rs` and `matrix.rs`.

`cargo xtask gen-frontend-formats` generates `src/formats.generated.ts`. The fast preflight profile's `frontend-formats` step and the `generated_frontend_formats_are_up_to_date` test of `xtask` fail on drift. What CI runs is owned by [CI status](../ci.md#current-actions-status).

### Replace only ever takes the planned name

"If it exists: Replace" lets the desktop app overwrite a user's file. A name search that replaced whatever it found could destroy the input (CSV to CSV, a hard link in the chosen folder, `DATA.CSV` to `DATA.csv` on Windows), a directory, or a file that another conversion is writing.

Every desktop output name comes from `find_name` in `src-tauri/src/inputs.rs`, for a reservation and for `plan_output` alike, so the plan line and the conversion cannot disagree about the rule. Only the first candidate, the planned name itself, may be replaced, and only when `Replaceable::takes` (`src-tauri/src/inputs/saving.rs`) finds that all of these hold:

- It is a regular file by `symlink_metadata`.
- Its file identity can be read: device and inode on Unix, volume serial and file index on Windows.
- That identity belongs to none of the command's inputs and none of the files in `saving.keep`, which are the files a folder plan lists but does not convert and the results its other rows wrote.
- For an OBJ output, no `.mtl` of the same stem exists, because the engine would replace that companion file too.

Anything else falls through to the numbered names, which are only ever taken when free. The check fails closed: an unreadable identity is not replaceable.

A name already in the process-wide reserved set is skipped before the replace test, so two conversions never share one target. Reservations for "If it exists: Add a number" still claim their name with a marker file, so two conversions racing for one name each get their own. The replacing write is the engine's `OnExisting::Replace` (staging file beside the target, rename over it), so the old file survives a failed or canceled conversion.

### The window may save only to known folders

The webview may name an output folder only if `KnownFolders` holds it. It is filled by `choose_output_folder`, whose dialog runs in the backend, and by the `saveTo` and `recentFolders` keys that `load_settings` reads. `save_settings` strips unknown folders from a patch. This mirrors `KnownInputs` and `KnownOutputs`: the webview cannot widen where the app writes.

### Every error kind crosses the IPC contract

The desktop app chooses an error's title and body from its `kind`. A kind with no frontend mapping would fall back to "Something went wrong" and the backend's English message, so an unwritable output folder would look like an app defect in every locale.

`IqlebError::kind()` and `IqlebError::KINDS` in `core/src/error/kinds.rs`, and `AppErrorKind` in `src-tauri/src/error.rs`, each come from one table. `AppError` is built only by `From<IqlebError>` and by `AppError::new`, which accepts only an `AppErrorKind`, so every kind that the backend returns is in one of those tables.

`cargo xtask gen-ipc-contract` exports the union as `ERROR_KINDS` and `ErrorKind` in `src/ipc.generated.ts`, and its contract test fails when a kind is listed twice. `ERROR_TITLE_KEYS` in `src/i18n.ts` must name every `ErrorKind`, so `pnpm typecheck` fails until a new kind has a title entry, and `src/i18n.test.ts` pins which kinds use the generic title.

#### Kinds with the generic title

These kinds map to `errorInternal` and to its translated sentence, `errorBodyInternal`, so the backend's English message is never shown:

- `internal`.
- The protocol guards `forbidden`, `invalid-operation`, `operation-in-progress`, `conversion-running`, `invalid-image-quality`, `invalid-png-preset` and `not-yet-supported`. The last one refuses [declared column types](desktop-ipc/planning-and-conversion.md#declared-column-types) in every convert command except `convert_file`, which accepts them. The window sends them to no command that refuses them.
- The engine kinds that no desktop flow produces: `invalid-line-ending`, `invalid-output-delimiter` and `unsupported-output-delimiter`, because the window never sends delimited-output options, and `unsupported-streaming-output`, which only the command line produces.

None of them arises in normal desktop use (an output moved after a conversion is `output-missing`, not `forbidden`), so seeing one means that Iqleb itself misbehaved, which is what the generic title says. Give such a kind a specific title once a desktop flow can reach it. `verify-mismatch`, `verify-read-failed` and `verify-image-mismatch` have their own titles and sentences in every interface language, because the desktop app checks every conversion.

A failure that normal use can reach never travels as `internal`. Each of these has a title and a sentence with a next step:

| Kind | Meaning | Fields |
|---|---|---|
| `app-file-locked` | Another window holds the lock of the settings or the history | `file` |
| `app-file-failed` | The system refused to read or save one of Iqleb's own files | `path`, and a `foreign` `detail` |
| `workbook-path-too-long` | Open in Excel saved a workbook whose path Excel cannot open | `path`, `limit` |
| `open-failed`, `reveal-failed` | The system's opener refused | `path`, and a `foreign` `detail` |
| `invalid-svg-size` | The SVG size is not valid | `given` |

`system_error` in `src-tauri/src/error.rs` builds the `path` and `detail` fields of `app-file-failed`, `open-failed` and `reveal-failed`. The window never reads the words of a message to decide what to show.

#### Moved or deleted outputs

`forbidden` stays a protocol guard. `open_output_path` and `reveal_output_path` answer it for a path never recorded as an output, neither by this run of the app nor by the stored conversion history, which the window can't send in normal use. A recorded output that was later moved, renamed or deleted is normal use, so `KnownOutputs` (`src-tauri/src/known_outputs.rs`) keeps the exact string it recorded beside the canonical path. That string is the `display()` text that the window receives as `outputPath`.

`lookup` returns one of three answers:

| Answer | When |
|---|---|
| `Known` | The path resolves to a recorded canonical path |
| `Missing` | The path no longer resolves and its exact string was recorded |
| `Unknown` | Every other case |

Only `Missing` becomes `output-missing`, with `file` (the base name) and `folder` (the parent) fields that `errorTitle` and `errorBody` translate in every locale. The opener is never called for it. A path that still resolves but isn't recorded, such as a recorded name replaced by a symlink, is `Unknown`, so keeping the strings does not weaken the allow-list. Strings are compared exactly, with no normalization, so another spelling of a missing output is `forbidden`.

The Open and Reveal buttons of the result card and of batch, sheet and frame rows hand every rejection, `output-missing`, `open-failed` and `reveal-failed` alike, to the app's error notice.

#### Foreign detail

An error whose `detail` field carries text that the desktop app can't translate must also set `detailTag`: `foreign` for operating-system or dependency text, `document-refused` for the engine's own words about a document.

`errorBody` quotes both inside a translated sentence that has a place for `{detail}`. A sentence without that place leaves the text out. Where the sentence has the place, an untagged, non-empty `detail` or a tag that the desktop app doesn't know makes it fall back to the backend's English message.

#### Text options markers

`invalid-dialect-marker` names its field in `option`. `invalid-csv-dialect` sends a `reason` token (`same-marker` or `control-character`) with the fields involved in `marker` and `otherMarker`. `DialectProblem`'s `Display` keeps the command line's English clause.

`errorBody` replaces each of those field tokens with its Text options field label through `DIALECT_MARKER_KEYS`, and `errorBodyKey` picks the body by `reason` through `CSV_DIALECT_BODY_KEYS` in `src/i18n.ts`. Each sentence makes the field its subject, so a label of any gender or number fits. An unknown token keeps the English message.

#### Document refusals

`errorBodyKey` picks a `document-refused` body by the refusal's stable `code` through `DOCUMENT_REFUSAL_BODY_KEYS` in `src/i18n.ts`:

- `cancelled` and `io` reuse the cancellation and write-failure bodies.
- `encrypted`, `invalid-utf8` and the codes of a damaged document (`malformed`, `unsafe-path`, `invalid-input`) say what to do next and leave the engine's words out, because those words name parts of a file format that the reader has never seen.
- The two refusals that a PDF meets most often also leave the engine's words out and name the format to choose instead: no table for a table format (`no-table-detected`), and no text for a text format (`unsupported-content` at the stages `reflow` and `pdf-text`).
- The limit, unsupported, active-content and external-resource bodies quote the engine's words, because they hold the fact that decides what to do.
- A code that marks an internal failure, such as `validation` or `parser-panic`, keeps the generic body, which quotes the engine's words.

Each sentence describes the document rather than `path`, because a write-side refusal's `path` names the output. No body shows the raw `code` or `stage`.

`a_document_refusal_tags_each_code_by_who_wrote_its_text` in `core/src/error/tests.rs` pins the tag of each code, and `src/i18n.documentRefusals.test.ts` pins the sentence that each one gets.

#### Conversion refusals

`unsupported_conversion_reason` in `core/src/error/messages.rs` returns both the stable `reason` of an `unsupported-conversion` refusal and its English sentence, and `errorBodyKey` in `src/i18n.ts` picks the desktop body by that `reason`:

| Reason | Meaning |
|---|---|
| `same-family` | Iqleb would read a file with the target's extension back as the input's own format, as with CSV to CSV, TXT to delimited text or Markdown to Markdown |
| `unsupported-pair` | Any other target in the input's family that the matrix doesn't offer |
| `cross-family` | A target in another family |

The tag `same-family` is narrower than its name suggests. The name stays so that consumers of `--json` are unaffected.

Families are compared first, because TXT input and plain-text output share `.txt`. A `reason` that the desktop app doesn't know keeps the engine's English message instead of another reason's sentence.

### No message is shown in the engine's words

This rule is about the engine's complete English message, `error.message`. A translated sentence may still quote the engine's `detail`, as described under [Foreign detail](#foreign-detail) and [Document refusals](#document-refusals).

A component never reads `error.message`, because the same failure would then be translated in one place and English in another, such as the status tooltip of a folder plan, a past conversion or the video plan. It calls `errorTitle` and `errorBody`, or `errorSentence` (`src/i18n.ts`) where only one line fits. `errorSentence` is the translated body, or the title when the body cannot be translated, never the engine's sentence. `errorBody` still falls back to `message` when a kind has no body key or a field it needs is missing, which no engine error of this build does in normal use.

For refused videos, fonts and 3D models, the engine sends `video-refused`, `font-refused` and `model-refused` with a stable `refusal` code and an English sentence, without the values in it. `MEDIA_REFUSAL_BODY_KEYS` in `src/i18n.ts` gives each code one of 21 translated sentences, grouped by what the reader can do: codes that only say which limit was passed share one. The refused video plan uses the same sentences through its `refusalKind`. `src/i18n.mediaRefusals.test.ts` reads the codes from `core/src/video/error.rs`, `core/src/font` and `core/src/model`, so a new refusal fails there until it has a sentence.

A message says what happened, what stayed as it was, then what to do next. `src/i18n.nextSteps.test.ts` pins the next step of the messages that refuse something, in every interface language.

### The flat-grid property names the first refused character in row order

Two cells of one generated table can each hold a character that ODS cannot write, such as U+0000 in one column and U+0001 in another. The ODS writer streams rows and refuses the first one it meets cell by cell. An oracle that names the first such character column by column would name a different one and fail `flat_grids_flatten_nesting_to_one_json_text_cell` on a few runs in a thousand.

The oracle in `core/tests/roundtrip_props.rs` therefore scans the column names, then the cells row by row, left to right, which is the order in which the writer meets them. The refusal is correct either way: the user gets `write-failed` naming a column and one character that the file cannot hold, and nothing is written. The property requires both the refusal and the named character.

`ods_refusal_names_the_first_unrepresentable_character_in_row_order` in `core/tests/roundtrip_props/regressions.rs` pins the shrunk case.

### Fragment-based release notes

Concurrent feature branches that edit a shared `CHANGELOG.md` conflict with each other. Each issue with a user-visible change therefore adds its own fragment file, `docs/changes/issue-<num>.md`, and `cargo xtask release-notes` collects the fragments at release time. Legacy fragments keep their names.
