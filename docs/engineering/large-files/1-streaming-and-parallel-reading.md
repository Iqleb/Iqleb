# Large files: streaming and parallel reading

This page describes how Iqleb reads large data files: which formats stream and which are held whole, what bounds the memory of each reader, and how one large text file is decoded on several CPUs. It gives the measurements behind the limits.

Many limits are parts of the memory that conversions may use. [Conversion memory](../../reference/formats/tabular/parquet-arrow.md#conversion-memory) defines the three terms:

- The memory cap is the total for all conversions. By default it is a quarter of the memory available when a run starts, and at least 64 MiB. `IQLEB_MEMORY_BUDGET_MB` replaces it.
- The memory share is the part of the cap that one conversion gets.
- The memory budget is the limit that a check compares its charges with: the share, or the whole cap for some checks. The two are equal when one conversion runs alone.

## Streaming vs whole-file formats

The table covers the formats that these pages describe. The reference pages of the other [tabular formats](../../reference/formats/tabular.md#supported-formats) give their limits.

| Format | Read strategy | Memory |
|---|---|---|
| CSV, TSV, PSV, TXT | Streamed in row batches. Eligible large plain files are [decoded by a worker pool](#intra-file-parallel-reading-csvtsvpsvtxt-jsonlndjson) | Bounded. Batches shrink with the column count and close at 8 MiB of input. One record and the header have their own limits ([details](#delimited-text-batches-and-limits)) |
| JSONL, NDJSON | Streamed in blocks of lines, decoded on the file's free CPU slots when every column is a plain scalar ([flat tables](../json-adapter-paths.md#flat-tables)). Eligible large plain files are decoded by a worker pool | Retained parallel work has count and byte limits, plus JSON record and schema limits |
| JSON, top-level array | Streamed element by element. Blocks of elements are decoded on the file's free CPU slots when every column is a plain scalar ([flat tables](../json-adapter-paths.md#flat-tables)) | Flat. Conversion keeps no inference sample and reads the file twice, first to fix the schema from every record. Only `inspect` samples |
| JSON, top-level object that holds the array | Streamed. Every member name of the object is checked for repeats | Flat, apart from one 64-bit digest per member name ([details](#json-objects-that-hold-the-array)) |
| MessagePack, BSON, CBOR | Streamed record by record, in batches. Conversion reads the file twice, first to fix the schema from every record | Bounded. A batch closes at 8,192 rows, at 16 MiB of input, or when its decoded records reach a quarter of the memory budget, at most 256 MiB. One record is limited too ([limits](../../reference/formats/binary-json.md#limits)) |
| Any of the above as `.gz`, `.zst`, `.zstd`, `.bz2`, `.xz` or `.lzma` | Decoded on the fly, then streamed | Flat for narrow files. Compressed CSV memory scales with the column count like plain CSV, with batches sized by width |
| Parquet | Read by row group through its own metadata, one batch at a time | Bounded by batch size, independent of row-group size. The schema is charged before it is used ([details](#parquet-reading)) |
| Avro (`.avro`) | Streamed from an object-container file into bounded Arrow batches | Bounded. Peak memory includes one decoded block, the current batch, one pending record and the Arrow output being built ([details](#avro-reading)) |
| ORC (`.orc`) | Streamed from ORC stripes into bounded Arrow batches | Bounded by the current batch and the limits on metadata, single chunks and stripe streams ([details](#orc-reading)) |
| Arrow IPC, Feather (`.arrow`, `.feather`) | Read one record batch at a time through the file's block index | Bounded by the file's own batch size, with limits on compressed batches, dictionaries and expanded columns ([details](#arrow-ipc-reading)) |
| SQLite (`.db`, `.sqlite`, `.sqlite3`) | Streamed row by row from one table, in batches | Flat, with [one extra pass over the table](#sqlite-reading) first |
| HTML tables (`--from html-tables`) | Whole page parsed into memory | About 16 times the file size is charged against the memory share before the file is opened. A larger page is refused as `needs-memory`. Expanded cells are bounded at 4,000,000 and columns at 2,048 |
| Workbooks (`.xlsx`, `.xlsm`) | Streamed through a SAX pass over the sheet XML | Flat with respect to sheet-body size and row count ([details](#workbook-reading)) |
| Workbooks (`.xls`, `.xlsb`) | Whole sheet held in memory | Grows with the sheet, including every copy of a shared string that a cell refers to and, for `.xlsb`, the text stored in the cells themselves. A sheet whose cell text would exceed the memory budget is refused as `needs-memory` |
| Workbooks (`.ods`) | Whole sheet held in memory, after a pre-flight of repeated runs | Grows with the expanded sheet, including the text of each repeated cell. A sheet whose expanded cell text would exceed the memory budget is refused as `needs-memory` |
| Images, all formats | Whole image decoded to a pixel buffer | Grows with the pixel count, not the file size. Every format is limited to a third of the memory budget, up to 1 GiB ([the image decoder limit](4-fan-out-stdin-and-image-ceilings.md#the-image-decoder-limit)) |

For the streaming text formats, batches flow from input to Arrow to output without holding the whole file. Memory also depends on record width, decoder buffers, the bounded parallel window and the output format.

Compression keeps the streaming shape. A `.csv.gz`, `.csv.zst`, `.csv.bz2`, `.csv.xz` or `.csv.lzma` is inflated as it is read, never as one decoded input buffer.

## Delimited text: batches and limits

Retained parallel work has count and byte limits, and individual decoder allocations have separate limits. The limits in this section keep one decoder bounded.

### Rows per batch

Every decoder batch shrinks with the column count:

- Rows per batch = (16 MiB minus 1 KiB per text column) / 128 B / columns, at most 8,192 and at least 1.
- Decoder memory is therefore bounded, rather than growing by 320 KiB per column.
- The rule includes the type-check pass over integer columns that `inspect` and `convert` run first.

Very wide files have a floor. The decoder has a fixed cost per column and batch, which otherwise dominates: a 6.4 MB file of 400 rows and 16,000 empty columns takes 34 s at 8 rows per batch and about 2 s with the floor.

- The floor applies to a sequential read or type-check pass whose columns leave fewer than 16 rows per batch. That is past about 8,000 columns, or about 5,460 when every column is text.
- Such a read starts with the small batch, so a file of one or two rows does not pay for a larger one.
- Once a full batch is followed by more input, the read decodes at least 1,048,576 cells per batch: 65 rows at 16,000 columns, 32 at 32,000. It never uses fewer than 16 rows, so above 65,536 columns a batch holds 16 rows and more cells than that.
- The 8 MiB input bound below still closes a batch that holds long cells, so the floor adds at most the fixed per-cell state of a million cells, or of 16 rows above 65,536 columns.
- Narrower files are not affected by the floor.

### Input bytes per batch

Sequential reads, the type-check pass and error re-reads also close a batch at the next record boundary once it has read 8 MiB of input. Long cells, such as embedded documents, base64 or logs, are then held about 8 MiB at a time instead of 8,192 rows' worth.

A batch is never smaller than one row and may overshoot the bound by one row. A quoted field that holds line breaks is never split.

### Longest record

No single record, header included, is buffered past 64 MiB. The input is checked before the header, the schema sample, the type pass and the data decoder see it. A record that is still unfinished at 64 MiB is refused as `needs-memory`, naming the file.

A header with no line break, an unclosed quote, a renamed binary file or a decompressed single line therefore costs about 64 MiB instead of several times the file.

### Header width

The header's column count is read before any per-column state exists. Two charges are made for the header:

| Charge | Amount | Reason |
|---|---|---|
| Column state | 5 KiB per column | A measured 3.5 KB per column (names, Arrow schema, type sample and decoders), and up to 4.8 KB with a Parquet writer, is held whatever the file size |
| Column names | The retained bytes of the names, times 9 | The copies that the reader, `inspect` and the writers keep. The most any format keeps is 9, for Parquet; every other writer and `inspect` keep 7 or fewer |

The name bytes are the real size of the field content, without delimiters, enclosing quotes or line ends.

- The column charge alone is compared with the memory budget or 512 MiB, whichever is smaller. A header above it is refused as `needs-memory`, naming the file and the column count. The 512 MiB bound makes this a cap of 104,857 columns, however much memory the host has.
- The sum of both charges is compared with the memory budget. A header above it is refused as `needs-memory`, naming the file and the bytes of names, however few its columns.
- The reader accepts any header within both limits. The output can still hold fewer columns.

A delimited-text file wider than a target's fixed column ceiling is refused from the header's column count, before its body is read. Such a ceiling exists for JSON and JSONL (4,096 columns), for `.xlsx` and `.ods` (16,384), and in the Parquet writer's admission for its memory allowance (about 55,500, fewer under a small memory budget). See [Column limit](../../reference/formats/tabular/delimited.md#column-limit).

## JSON objects that hold the array

When the top level of a `.json` file is an object that holds the array, every member name is checked for repeats.

The reader keeps one 64-bit digest per member name, which takes about 11 bytes of memory, so 6,400,000 members add about 70 MB. Member values are never kept. The digest is keyed per read, and a repeated digest is confirmed by re-reading the names up to that member, so a collision refuses nothing valid.

The first pass reads and validates every member, to choose the array and refuse repeats. The passes that read the rows skip the members before the array without keeping their names, and stop reading the object at the array's end, because the first pass already validated the unchanged file.

6,400,000 siblings (119 MB) convert in 3.7 to 4.6 s at about 75 MB peak. With full validation in every pass the same file takes 10.0 to 11.5 s. The difference is 2.7 to 2.9 times, measured on two hosts.

One case is not detected: a file that is edited in place while it is being read, after the first pass has read it, and whose modification time is restored. No second validation refuses it. The output equals converting the file that the first pass validated. Such an edit needs write access to the input.

## Parquet reading

### Batches and row groups

A Parquet row group is a unit of the file's layout, not a unit of how much the reader holds at once. The `parquet` crate decodes a group page by page, and the reader caps every pull at `BATCH_SIZE` rows. A file written with one huge row group therefore reads in the same bounded memory as one written with many small ones. A fixture of 1.5M rows in a single row group checks a 48 MiB limit on read-side peak heap (`core/tests/parquet_streaming_memory.rs`).

Progress is counted in bytes. `bytes_read` is computed from each row group's `compressed_size` in the footer, which costs nothing because the footer is already parsed. It advances in row-group-sized jumps and lands on the file's exact on-disk size once the last row is read. The continuous byte counter of CSV and JSONL converges on the same value (`core/tests/single_pass.rs`).

### Schema charge

The footer's schema is charged to the memory budget before any per-column state is built:

- The charge is a fixed amount per leaf column, per nested group and per byte of column name.
- It is less per column for a file that stores no rows. The row count is the larger of the footer's and that of its row groups.
- A schema too wide for the budget is refused as `needs-memory`, naming the column count, for `convert` and `inspect` alike.

The charge is one constant per kind, for every codec and every column kind. A file can therefore be refused at a column count several times lower than the one at which its real peak would exhaust the budget. The charge covers the schema only, not the values of many rows.

A Parquet table's column count bounds it too. The limits are in [Conversion Memory](../../reference/formats/tabular/parquet-arrow.md#conversion-memory).

### Footers with many row groups

The reader decodes a footer of more than 32,768 row groups in chunks of 32,768, because the `parquet` crate refuses a longer list outright, whatever ordinals the file stores. `parquet_guard.rs` walks the footer first, so a list that claims more entries than the footer holds is refused before any chunk is decoded.

### Page headers

Before decoding, `check_page_headers` walks every page header of every column chunk. It reads 128 bytes at each header and doubles the read only when the header does not fit, so the walk costs time proportional to the number of pages, not to the chunk size.

The small first read changes no refusal. A header that is still incomplete at the smaller of the 16 MiB header cap and the bytes left in the chunk is refused as over budget.

The sizes that page headers declare are checked as described in [Declared sizes](#declared-sizes).

## ORC reading

The ORC reader supports the standard uncompressed, Zlib, Snappy, LZ4 and Zstandard codecs. It refuses LZO-compressed ORC, because the available decoder allocates its complete output before it can be bounded safely.

### Stripe walk

The reader walks the stripes itself. It reads each stripe's footer and streams in turn from the file metadata, which it holds once, so the time grows with the number of stripes. A file of 16,000 one-row stripes converts in under a second. The stripe cursor of `orc-rust` needs 31 s for that file, because it copies the whole stripe list for every stripe.

### Stripe memory

The reader holds the streams of the stripe it is decoding in memory as stored: compressed bytes stay compressed. The pinned `orc-rust` decoder copies each stream it decodes twice more, so a stripe whose index and data streams add up to _S_ bytes holds about 3 × _S_.

Before it reads a stripe, the reader charges 3 × _S_ to the conversion's cumulative memory budget: the memory cap, or a file's share of it when several run at once. It releases the charge when the stripe is finished, so one stripe is charged at a time whatever the number of stripes.

| Limit | Applies to | Refusal |
|---|---|---|
| The conversion's memory budget | 3 × _S_ | `needs-memory` (`ORC stripe requires 1125 MiB; limit is 1024 MiB`) with the `IQLEB_MEMORY_BUDGET_MB` value that admits the stripe |
| 512 MiB, the ceiling of the pinned decoder, which the budget does not raise | The sum of one stripe's streams | `needs-memory` naming the size and the ceiling (`ORC stripe streams requires 628 MiB; limit is 512 MiB`), without advice, because the budget cannot admit it. Re-save the file with smaller stripes |

The footer and the metadata together are limited to 64 MiB as stored. The footer, the metadata and each stripe footer are also limited to 64 MiB each when decompressed.

A 256 MiB guard on a single chunk applies to what is read outside the streams of a stripe, such as the stripe footer. It does not apply to a stream inside a stripe, which may be as long as the stripe ceiling. A stripe of 400 MiB with one string column of 350 MiB converts.

A damaged file is refused as damaged. Examples are a stripe footer whose stream lengths do not add up to the stripe's declared lengths, and lengths that run past the end of the file.

Measured on a 393 MB stripe: 1,143 MB resident, 1,125 MiB charged. The default 64 MiB stripes of pyarrow are charged at about 192 MiB.

### Batch size

The reader sizes its batches from the text and binary column statistics in the file metadata, so wide text converts in smaller batches. With no such statistics it keeps the default 8,192 rows. Batches never span two stripes.

## Arrow IPC reading

### Compressed batches

A compressed Arrow IPC batch cannot be split before it is decoded, so the reader admits it by the decompressed size it declares.

- The limit is two thirds of the memory share of the conversion (the memory cap, or a file's fraction of it when several run at once), never below 64 MiB and never above 1 GiB. The fraction is two thirds because the measured peak is 1.3 to 1.5 times the batch.
- The pipeline then slices an admitted batch into pieces of at most 64 MiB.
- A batch above the limit is refused as `needs-memory` before any buffer is allocated, naming its size and the limit. The refusal gives the `IQLEB_MEMORY_BUDGET_MB` value that would admit the batch, when the 1 GiB ceiling allows one, and advises to re-save with a smaller chunk size.

Declared sizes come from the file. Their sum for the batch is saturating, so it cannot wrap, and it is checked against the limit before the library sees the sizes. A file cannot make the reader allocate more than the limit by declaring a size.

The size and the advised `IQLEB_MEMORY_BUDGET_MB` in the refusal come from that sum, scaled by the job count when several conversions share the budget. Setting the advised value converts the file.

An uncompressed batch is never decoded into a larger one, so it has no such check.

### Delta dictionaries

Before reading, and from the footer alone, the reader bounds the work it would take to extend dictionaries by delta dictionary batches. A file above the bound is refused as `needs-memory`, by design.

The bound is an estimate of the dictionary work, not a guarantee:

- An accepted file can still take long to convert, and isolated shapes take longer than the estimate.
- Narrow types are over-estimated, booleans most, so a file near the bound can be refused though it converts faster.

Iqleb accumulates dictionaries with its own accumulator. Its counted work is linear in the number of dictionary messages in the cases that its step-counter tests cover, several dictionary columns included. Not every case is linear, which is why the bound is kept, not removed or raised.

The bound is `DELTA_WORK_LIMIT` in `core/src/read/arrow_ipc/deltas.rs`: 40,000,000,000 units of a quarter of a nanosecond, or an estimated 10 seconds of work. The refusal does not show that unit. It scales the estimate so that the bound reads as `DELTA_COPY_LIMIT`, 28 GiB: `Arrow IPC delta dictionary copying requires <n> MiB; limit is 28672 MiB`. The ratio of the two figures is the ratio of the estimated work to the bound, not an amount of memory.

Both values are constants, so raising `IQLEB_MEMORY_BUDGET_MB` does not admit the file. Only delta batches are charged, so a file re-saved without them is not subject to the bound.

A file that replaces an earlier dictionary, which the Arrow file format does not allow, can be refused as damaged.

### Run-end-encoded columns

The Arrow IPC reader expands a run-end-encoded column to a plain array before conversion. Every logical row is charged for what the expansion allocates, with saturating arithmetic and before any allocation. There are two checks:

1. The footer check compares the declared length times the narrowest value width with the memory budget, before the batch is decoded.
2. The check on each decoded batch charges the exact total from the run lengths, for every column, whatever its type or nesting. It refuses as `needs-memory` when the total is above the memory budget. A total equal to the budget converts.

| Part of the expansion | Charged per logical row |
| --- | --- |
| The index buffer that the expansion builds | Once, for every value type |
| The value at its source width | Once |
| The normalized copy that the cast makes | Once, at the width of the normalized type |
| Text produced for time, duration, interval and decimal values | A fixed allowance per value |
| Text and binary content | The length of the value times the number of rows its run covers, twice for the wide and view forms, plus the offsets |
| Struct | The sum of its children |
| List, map, fixed-size list | The offsets, and each element of each repeat at its own cost |

- A run-end-encoded column inside a struct, list, map, fixed-size list or list view is charged at its own logical length, times the amplification of any list view above it.
- The width of the run ends does not change the charge.
- A sliced column is charged for its own rows and the runs they touch.
- Columns of one batch are summed.

The exact constants are in `core/src/read/guard/run_end_expansion.rs`. `core/src/read/guard/run_end_expansion_tests.rs` pins the constants and the exact values. `core/tests/arrow_ipc_run_end_charge.rs` checks the charge at the limit and one row over for each value type class.

### List view columns

The Arrow IPC reader charges the expansion of every list view column of a record batch before it builds anything. It refuses as `needs-memory` when the columns of the batch together exceed an eighth of the memory share, never below 64 MiB and never above 1 GiB. A total equal to the limit converts. This limit is smaller than the decode limit for [compressed batches](#compressed-batches).

Before conversion, the reader normalizes each column to one of the engine's [column types](../../reference/formats/tabular/parquet-arrow.md#column-type-policy). It has two ways to normalize a list view column, and charges both. The cast plan copies the items into a list. The JSON text plan renders them as text.

| Plan | Charged for the slots of a view, each shared range counted once per slot that selects it |
| --- | --- |
| Cast to a list | An index entry per item taken, plus every buffer of the child once per extra copy the slots make |
| JSON text | A fixed text allowance per item taken, plus every buffer of the child once per copy beyond the resident one |

Nested views multiply, and the charges of all view columns of a batch are summed. The reader's other plans need no estimate, because they never receive a view column: `Keep` leaves a column unchanged, `Time` writes times as text, and `Iso8601` writes durations and intervals as text.

The JSON text allowance is `JSON_ITEM_TEXT_BYTES` in `core/src/read/guard/view_expansion.rs`. It is chosen so that the text built for a column that passes stays well under the decode limit, which is a fraction of the memory budget.

A valid file whose estimate alone exceeds the limit is refused. The refusal names the column and advises to re-save it as a list or to raise `IQLEB_MEMORY_BUDGET_MB`.

`core/src/read/guard/view_expansion_tests.rs` pins the exact values, and `core/tests/arrow_ipc_view_text_charge.rs` pins the limit and one over.

### Nested list element counts

The element counts of nested lists are charged separately, before the columns are normalized (`check_declared_counts` in `core/src/read/arrow_ipc/views.rs`; details withheld, see SECURITY.md). The charge is a minimum size per declared element, summed over the batch and compared with half the memory budget. `core/tests/arrow_ipc_declared_counts.rs` pins it.

## Declared sizes

A file cannot make a reader allocate more than the memory budget by declaring a size.

For Parquet, `check_page_headers` makes these comparisons:

| Declared value | Compared with |
|---|---|
| A fixed-length column's `type_length` times the rows of its first batch | The memory budget |
| A dictionary page's uncompressed size plus eight bytes per entry, or more when the reader copies the dictionary values | The memory budget |
| A repeated column's page size, or its value count times the sum of its value width and four bytes of levels, whichever is larger | The memory budget |
| A compressed page's uncompressed size | What its codec can expand its compressed length to |

For Arrow IPC, the pre-flight compares a run-end-encoded column's logical length times the narrowest width of its values with the budget before a batch is decoded. Each decoded batch is then charged the full per-row cost of its expansion (see [Run-end-encoded columns](#run-end-encoded-columns)).

A page of a flat column can declare any value count, because the decoder streams it. A repeated column's page past about a tenth of the budget in values, or a run-end-encoded batch past the budget in bytes, is refused as `needs-memory`, with the advice to re-save with smaller pages or chunks.

## Batches over the pipeline limit

Whatever the reader, a batch over the 64 MiB pipeline limit is cut into copied row slices before it reaches the writer. Long text, BLOBs or wide rows therefore do not cause a `needs-memory` refusal on their own. A single row is still refused above [a bound that depends on the output](#single-row-bound-by-output-format).

Some readers never produce an oversized batch, because they flush at 8 MiB of input at a record boundary: the delimited-text readers, and the JSONL reader when every column is a plain scalar, so that Arrow's decoder builds the batches.

For the other readers, the oversized parent batch is still held while it is cut, so its size, not the limit, sets the peak:

- The parent batch and the one copied slice are held outside the credit pool and are not charged against the ceiling.
- A slice can briefly exceed 64 MiB when row sizes are skewed, because the copy happens before the size check.

The `long_row_memory` test pins the text and Parquet worker counts at two, so its heap cap does not depend on the machine's CPU count.

### Single-row bound by output format

A slice cannot be smaller than one row, so one row whose text is large is bounded by the output. The figures are measured on 4 CPUs with a CSV of two columns whose second column is one cell of that size (default budget, release CLI).

| Output | Largest single cell that converts | Refusal beyond it |
|---|---|---|
| Parquet | About 50.4 MiB (52,847,872 bytes converted, 52 MiB did not) at a budget of 640 MiB or more; lower under a smaller budget | `needs-memory`: `Parquet row group of 2 columns requires 329 MiB; limit is 320 MiB` |
| Arrow IPC | 67,108,096 bytes, just under 64 MiB | `needs-memory`: `pipeline batch requires 65 MiB; limit is 64 MiB` (64 MiB exactly is refused) |
| CSV, from a non-CSV input | 63 MiB converted | The same pipeline limit |
| JSON, JSONL | 16.0 MiB less the record's own JSON overhead (16,776,256 bytes converted) | `Record 1 encodes to 33554446 bytes as JSON, over the 16.0 MiB single-record limit Iqleb can read back` |

For data with a cell between about 50 MiB and 64 MiB, write Arrow IPC or CSV. A cell over 16 MiB cannot be written as JSON or JSONL at all.

#### How the Parquet bound follows from the budget

The Parquet writer charges the row group at 5 times its input bytes plus a fixed workspace, and admits a row group only within its allowance. P is the Parquet memory:

| Quantity | Value | At P = 512 MiB |
|---|---|---|
| P | The memory budget minus the 128 MiB reader share, at least 128 MiB and at most 512 MiB | 512 MiB for any `IQLEB_MEMORY_BUDGET_MB` of 640 or more, and for the default cap when 2.5 GiB of memory or more is available |
| Allowance | 5P/8 | 320 MiB |
| Fixed workspace | P/8 plus 2 MiB per column, up to 16 columns | 68 MiB for two columns |
| Largest single row | (allowance - workspace) / 5 | 50.4 MiB |

Under a smaller budget P shrinks and the bound with it. Measured bounds are 37.6 MiB at a budget of 512 MiB, 18.4 MiB at 320 MiB and 12 MiB at 256 MiB.

Raising the budget above 640 MiB does not move the bound, which the measurements confirm. A 52 MiB cell is refused under the default, 640, 1,024 and 2,048 MiB alike, with peak resident memory of 122 MiB, because the refusal is made before the row group is encoded. The same cell converts to Arrow at 121 MiB.

| Cell size | Peak, to Parquet | Peak, to Arrow |
|---|---|---|
| 8 MiB | 75 MiB | 41 MiB |
| 16 MiB | 116 MiB | 64 MiB |
| 32 MiB | 184 MiB | 82 MiB |

## Avro reading

Avro object containers are read a record at a time and accumulated into an Arrow batch until either 8,192 rows or an estimated 64 MiB of decoded values is reached. A record that would cross that batch ceiling stays pending while the current batch becomes Arrow arrays, so the peak includes both sets of values and the new arrays.

Uncompressed, Deflate, Snappy and Zstandard blocks are supported.

### Value and block limits

- The decoder caps encoded and decompressed block buffers at 64 MiB each. A block, or a single string or bytes value, over that ceiling is refused as `avro-allocation-limit` with Iqleb's own message.
- Oversized fixed, record, enum and decimal schema shapes are refused before any row is read.
- Text rendering and total decoded-value amplification are capped.
- Malformed or truncated values are reported as read errors.

A schema whose first union branch is null gets a bounded validation pass first, which is needed to tell a real null tag from a truncated tag. Conversion then streams normally.

### Schema charge before parsing

The schema in the file header is charged to the memory budget before the Avro library parses it. Every field entry in the schema, including the ones that hold a record, is charged 2,560 bytes. The figure covers parsing, the per-column plans, builders and writer state, which were measured at:

| Schema | Cost | Measured peak |
|---|---|---|
| Flat fields | About 2.3 KiB per field | 897 MiB for a 15.9 MB file of 400,000 `long` fields |
| Leaves of nested records | About 2.9 KiB per leaf | 292 MiB for 100,000 leaves in 1,000 records |

- The count walks the header JSON without building it, so a refusal needs about 25 MiB however wide the schema is.
- It reads no header value over the library's 64 MiB allocation limit, which the library then refuses itself.
- Only the `fields` of a record are counted.
- A schema that does not fit is refused as `needs-memory`, naming the field count, the requirement and the budget.
- The check runs before the codec is looked at, so under a small budget a wide file with an unsupported codec gets the memory refusal first.
- A record that is reused by name is counted once, where the schema declares it. A narrow schema that refers to one wide record thousands of times is charged for the record, not for each use, and is still bounded only by the memory the plan and builders take.

### Binary values

Avro binary plans use Arrow `Binary` and `FixedSizeBinary`. The Arrow JSON decoder accepts these as hexadecimal strings, so Iqleb uses bounded hex for that internal handoff only, and budgets both the encoded text and the decoded bytes. Null fixed values also count their full Arrow buffer width toward the limit, including fixed fields beneath a null record.

Text outputs use tagged Base64 after Arrow decoding. Heterogeneous unions already require a text fallback, so their binary leaves use Base64 directly, including when a nested union branch is serialized as JSON text.

## Workbook reading

### `.xlsx` and `.xlsm`

A SAX parser of Iqleb's own over the sheet XML reads these two extensions in place of calamine. The read is bounded in memory but not in time: it costs a second full pass, for the reasons in [One more pass over an .xlsx sheet](3-workbook-cell-ceiling.md#one-more-pass-over-an-xlsx-sheet).

The sheet walk does not scale with the sheet body's total byte or row count. Peak memory includes:

- The bounded batches and their channel. A batch holds up to 8,192 rows, fewer when the sheet is wide: rows times columns stay within 64 MiB of buffered cells, so a sheet with one cell per row at column XFD stays bounded (`core/tests/xlsx_sparse_wide_memory.rs`).
- The styles table from `styles.xml`, whose declared and actually decoded size are both capped at 16 MiB.
- A capped shared-string index of one `u64` offset per entry. The spooled copy of the table is on disk, bounded by its compression ratio.
- A capped cache of resolved strings.
- One cell's worth of XML.

Batches also close at half the 64 MiB batch limit of cell text, and a row that holds more than the limit is refused as `needs-memory`. Shared strings that are referenced many times therefore cannot multiply.

The metadata parts have ceilings:

| Part | Ceiling |
|---|---|
| `xl/styles.xml`, `xl/workbook.xml` | 16 MiB |
| `xl/sharedStrings.xml` | The larger of 64 MiB and 500 times its compressed size, at most 32 GiB |

These ceilings are refusals, not truncations. A part that exceeds one, or that cannot be read in full, fails the conversion, naming the workbook and the OOXML part. It does not degrade to Excel's General classification, an empty string index or the 1900 epoch. Only an optional part that is genuinely absent falls back.

### `.xls`, `.xlsb` and `.ods`

These formats are held whole in memory through calamine.

`--sheet all` on an `.xls` shares one parsed workbook between the sheet jobs of one input. The long-string and zero-date restorations that run after calamine read the sheet list and the workbook styles from one index, built on first use and kept with the shared workbook.

- Each job opens the file again and reads only the records of its own sheet, so a sheet's cost does not include a walk over every other sheet's `BOUNDSHEET` record.
- The index holds the sheet offsets and the date styles, not a copy of the workbook, so `--jobs N` does not multiply it.
- Each output costs a constant amount of its own work, so the total is linear in the number of outputs. The host-memory probes run once per run.

## SQLite reading

SQLite is flat in memory but not in time. The format types every value rather than every column, so the reader scans the chosen table once to measure which storage classes each column really holds, then reads it again to convert. A database costs roughly two passes where a Parquet file costs one.

The first pass allocates nothing per row, because it runs inside SQLite as a single aggregate query. It lets a column that mixes integers and text become a text column from the start, instead of failing halfway through the conversion.

### Many tables

The time of `--table all` on a SQLite database grows linearly with the table count, so there is no need to convert tables one at a time. It converts one table at a time.

A run over 64 tables or more lists the schema once and keeps the read-only connections of finished table jobs for the next job. Each connection then parses the schema once, instead of every job parsing it again. A database with fewer than 64 tables, `--table NAME` and the default first table keep one connection per conversion.

Whole runs with `--table all --to csv` over one-row tables:

| Tables | A fresh connection for every job | Connections kept between jobs | Peak with connections kept |
|---|---|---|---|
| 64 | not measured | 0.04 s | 17 MiB |
| 500 | about 1.5 s | 0.14-0.15 s | 21 MiB |
| 2,000 | 24 s | 0.52-0.53 s | 31 MiB |
| 5,000 | 166 s | not measured | not measured |

The figures with connections kept are from two runs each on 4 CPUs with the release CLI, on tables of two columns.

## Intra-file parallel reading (CSV/TSV/PSV/TXT, JSONL/NDJSON)

`--jobs` parallelizes across files and, for Parquet output, across row groups within one file. A single large text input is also split and decoded by a worker pool when all of these hold:

- It is plain (uncompressed), seekable and backed by a file.
- It is CSV, TSV, PSV, TXT or JSONL.
- It is past a size threshold, 8 MiB by default.
- It is not delimited text converted to Parquet, which has [its own route](#delimited-text-to-parquet).
- Its [allocation](#cpu-and-memory-allocation) has CPU slots for text workers: four slots in all, or five for JSONL converted to Parquet.
- Its memory share still has the 512 MiB text allowance left after the reader, pipeline and Parquet charges.
- It is not one of the [inputs that are not split](#inputs-that-are-not-split).

The file is split into many small byte-range chunks, 512 KiB each by default, each snapped forward to the next real record boundary. The workers share a process resource allowance with other files, the reader-to-writer pipeline and the Parquet encoder.

### Inputs that are not split

- Compressed inputs. The on-disk byte offsets of a `.csv.gz` do not correspond to record boundaries in the decoded content, so splitting it is not meaningful.
- Inputs below the threshold. Standard input is staged to a temporary file (see [staged standard input](4-fan-out-stdin-and-image-ceilings.md#staged-standard-input)) and follows the same threshold, which it is usually well under.
- Files with a custom quote, escape or comment character, files read by fixed column widths, and files whose encoding has to be converted first.
- JSONL that `inspect` samples.
- Files for which the reader makes no plan, as described in [Decoded size of a range](#decoded-size-of-a-range) and [Plan limits and overrides](#plan-limits-and-overrides).

JSON and JSONL [find their schema in blocks](../json-schema-discovery.md#discovery-in-blocks), whether the file is split or not. JSON, and JSONL that is not split, also decode flat tables in blocks from one reader.

### CPU and memory allocation

- Before opening a reader, the converter acquires a complete CPU and memory allocation.
- Batch mapping divides the memory cap among its outer jobs. Each file's optional inner workers fit inside its share.
- A one-CPU allocation uses inline reading and Parquet encoding.
- Pool overrides, including explicit Parquet jobs, are upper bounds and cannot exceed the admitted allocation.

Text work holds byte and count credits until each chunk is retired in order, including decoded vectors in workers and the reorder map. See [ordered admission and retained memory](../../architecture/notes.md#ordered-admission-and-retained-memory) for the separate text, pipeline, Parquet and metadata allowances, the refusal behavior, and the limits of this guarantee.

### Output equivalence

The output has the same rows in the same order whichever path reads the input. JSON and TSV output bytes also match the sequential path. Parquet can encode identical records into different bytes, so record equivalence does not guarantee byte equivalence for that format.

### Delimited text to Parquet

Delimited text converted to Parquet does not use the splitter. On a 257 MB, five-column CSV, splitting made that conversion 36–49% slower at CPU budgets of 8 to 32 on a 32-CPU Windows host, because of the [boundary scan](#record-boundaries-for-the-splitter) and because the text workers took CPUs from the Parquet encoders. JSONL to Parquet, and text converted to any format other than Parquet, still split.

The route to Parquet reads the file, or its decompressed stream, once and in order, and hands it out a batch at a time:

1. `csv/cutter.rs` cuts the stream into chunks of whole records. A chunk holds the rows of one batch of the sequential reader, or fewer once it passes 8 MiB. Only quotes and newlines are looked at here.
2. `csv/plain.rs` sends the chunks to workers and takes the batches back in order. At most one chunk more than there are workers, and at most 32 MiB of text, are in flight.
3. `csv/plain_batch.rs` finds every field end in the chunk, then builds one column at a time. `csv/cells.rs` reads the common form of each type directly and passes every other form to the strict parsers.

There is one worker less than the CPUs granted to the file. The workers share those CPUs with the Parquet encoders, so more threads than CPUs can be ready at once. On 4 CPUs, 3 workers measured as fast as 4 and faster than 1. With one CPU there are no workers, and the reader decodes each chunk itself.

The batches have the rows, and the buffers have the allocated sizes, that the sequential reader gives them. The writer cuts row groups by allocated bytes, so a buffer that grew in other steps would move the row groups of wide tables. `core/src/read/csv/plain_tests.rs` compares both.

This path never refuses a file. It ends at a chunk that it cannot read, and the sequential Arrow reader opens the file again, skips the rows already delivered and carries on. Every refusal and every row number therefore comes from that one reader, and a file with a refusal near its end is read twice. The chunk cannot be read in these cases:

- Blank lines or a lone carriage return that change its row count.
- An unequal field count.
- A cell of the wrong type.
- Text after a closing quote.
- Bytes that are not UTF-8.
- A read error.
- A worker that panicked.

A custom quote, escape or comment character, a table of more than 1,024 columns and a scan for late type changes go to the sequential reader from the start.

### Record boundaries for the splitter

#### CSV boundary scan

The boundary snap has to respect RFC 4180 double-quote escaping, because a quoted field can legally contain a newline that must not be mistaken for a record separator. That cannot be determined from an arbitrary byte offset in isolation: the in-quotes state at any point depends on every quote before it.

The reader therefore first makes one sequential byte-comparison pass (`memchr`-accelerated) up to the last split point, to find every split point correctly. Only then does it decode the resulting chunks in parallel. The pass stops at every delimiter as well as at quotes and line ends, and no worker starts until it finishes.

On the 257 MB CSV above, the pass took about 430 ms on the Linux host, over a third of a sequential conversion to Arrow, and 230–250 ms on the Windows host. To measure it, set `IQLEB_TEXT_PARALLEL_CHUNK_BYTES` to 16 MiB: the plan runs the whole pass, then declines because every range exceeds the roughly 3.7 MiB [a range can span](#plan-limits-and-overrides), and the file is read sequentially.

The scan matches the sequential reader in these details:

- It starts after a leading UTF-8 BOM and skips empty records made only of CR or LF terminators. Spaces, delimiters and quoted empty fields still count as record content.
- When a header is present, data starts after its complete quoted record, including any embedded newlines or doubled quotes. A raw newline inside the header cannot start a data chunk.
- Quote state persists across scan buffers. CR, LF and CRLF record endings are recognized outside quoted fields.
- Text after a closing quote is read the way the CSV tokenizer reads it, as the rest of an unquoted field.

#### JSONL boundary scan

JSONL needs no quote tracking. RFC 8259 requires a literal newline inside a JSON string to be escaped, so every `\n` byte is already a safe boundary. The plan still reads the file up to the last split point, searching only for newlines, and takes its line counts from that read. On 460 MB of JSONL the read cost about 40 ms, within run-to-run variation.

#### Malformed quoting

The boundary scan declines to plan when a quote that opens before the last split point is still open at the end of the file. It stops at that split point, so it never reads the final range.

Refusing malformed quoting is left to the readers, which apply the rules in the [tabular format reference](../../reference/formats/tabular/delimited.md#quoting--parallel-scanning) to every byte they decode:

- The sequential reader applies them to the whole file.
- Each parallel range decoder applies them to its own range.
- The schema-inference read applies them to the header row that the data ranges skip.

### Line numbers in errors

Errors from a parallel read name the same absolute line as the sequential reader's.

| Error | How the line is found |
|---|---|
| Malformed quoting | A range decoder counts lines from its own start. Only when it refuses does it count the newlines before that start, so a successful conversion never pays for the count |
| Other errors of Arrow's CSV decoder, such as a record with the wrong number of fields or invalid UTF-8 | Arrow numbers them from the start of whatever bytes it is given. The boundary scan therefore also counts the records before each split point the same way the decoder counts them, the header included and empty records skipped. Each range decoder adds that count to the line in Arrow's message |
| JSONL: a malformed line, an oversized line, or a value that does not fit | A range starts its line count from the lines before it |

Arrow words a value that does not parse as its column's type in two ways:

| Column type | Wording | Where both readers take the column and line from |
|---|---|---|
| Timestamp | Starts with `Error parsing column N at line L:` and quotes the value after that | The start of the message, so nothing inside the value can move them |
| Integer, float, boolean, date | Quotes the value and then says `for column N at line L` | Arrow's own `' as type '<T>' for column N at line L. Row data: '` suffix: the last one whose preceding value text also appears in the row data that follows it. A value that contains `' for column `, a line number, or the whole suffix moves neither |

Both wordings reach the late-type recovery that widens the column to text. Arrow numbers the line in these two messages from zero, one below its other errors, so the readers add one more to it and the message names the record that holds the value.

### Decoded size of a range

The decoded batches of one range must stay inside the 16 MiB chunk limit. The two kinds of text keep to it in different ways.

#### JSONL: the range is cut

A JSONL record can be a few bytes and still decode to a cell for every column in the file, so a byte range holds no bound on its decoded size. The plan therefore also cuts a range once it holds the number of records that keep its decoded batches inside the limit.

That number is 16 MiB divided by the product of the columns and a per-cell cost. The per-cell cost is 12 bytes plus 128 bytes divided by the rows of one decoder batch, rounded down to a whole number. The rows come from the formula in [Rows per batch](#rows-per-batch). With 2,001 columns and no text column, a batch has 65 rows, so a cell costs 12 + 1 = 13 bytes and a range holds 644 records.

| Columns | Records per range, no text column | Records per range, all text columns |
|---|---|---|
| 2,001 | 644 | 598 |
| 4,090, near the file's 4,096-column ceiling | 256 | 241 |

Without the cut, a plain JSONL file past 8 MiB with about 1,900 sparse columns is refused as `needs-memory` (`decoded text chunk requires 17 MiB; limit is 16 MiB`), while the same shape under 8 MiB converts.

- The cut only changes where a range ends. A file whose byte target already holds fewer records is planned by bytes alone.
- A file that would need more ranges than the [plan allowance](#plan-limits-and-overrides) (about 170,000), or a schema so wide that one record exceeds the limit, is read by the sequential reader, as a file under 8 MiB is. The remaining column limit is the 4,096-column JSONL ceiling.
- The Arrow IPC batch boundaries of a capped plan differ from the sequential reader's, as they do for any parallel read. The CSV and JSON output is byte-identical.

#### Delimited text: the file is read sequentially

A delimited-text file gets the sequential fallback rather than the cut. The plan is not made when a default-size chunk (512 KiB) of the sparsest possible records would decode past the chunk limit.

The estimate adds the decoder's reserve for every batch of the chunk to the bytes of its cells, which are fewer for a text column than for a typed one. A file of mostly empty text columns is therefore read in parallel only up to a moderate number of columns (an empty field is a text column until a value types it). A file of numbers has no such limit.

Without this check, a sparse CSV past the parallel threshold with thousands of columns is refused as `needs-memory` for its decoded text chunk, while the same file converts under the threshold or with `IQLEB_TEXT_PARALLEL_MIN_BYTES` raised.

The output of a declined plan is the sequential reader's, Arrow IPC batch boundaries included.

After its first full batch, the sequential decoder never uses a batch size below [a floor of 16 rows](#rows-per-batch). The worker pool is not planned for a file whose chunks could not hold that floor, because the file would then be cut into a batch or two per chunk. That is the case above 16,384 columns, where a chunk of records of two bytes per column holds fewer than 16 rows.

### Plan limits and overrides

The text workers have a fixed allowance of 512 MiB. Boundary planning declines parallelism when its plan or the reservation of one range would exceed its part:

| Part | Allowance | Largest use |
|---|---|---|
| The plan itself: the list of ranges and the scan buffer | 8 MiB of memory | About 170,000 ranges, at 48 bytes each |
| The ranges being decoded | The other 504 MiB | One range of about 3.7 MiB. A range reserves 128 times its bytes, plus 32 MiB, which is twice the 16 MiB chunk limit |

The 8 MiB of plan memory is not the 8 MiB file size from which a file is split.

| Variable | Overrides | Status |
|---|---|---|
| `IQLEB_TEXT_PARALLEL_MIN_BYTES` | The size threshold | For testing, not documented as a user-facing tuning knob |
| `IQLEB_TEXT_PARALLEL_CHUNK_BYTES` | The chunk size | For testing, not documented as a user-facing tuning knob |
| `IQLEB_TEXT_PARALLEL_JOBS` | The job count | Documented in [Environment Variables](../../reference/cli/execution-and-planning.md#environment-variables) |

### How far `inspect` scans

`inspect` reads the first decoder batches and two more, so how far it scans depends on batch size. A sequential read decodes 8,192-row batches and reaches roughly 16,000 rows, fewer when long cells close batches at 8 MiB of input. With `IQLEB_TEXT_PARALLEL_CHUNK_BYTES=4096` a batch holds only a few thousand rows, and `inspect` stops near 9,000 (9,281 rows on a 100,000-row single-column CSV). Conversion output is identical either way.

A late value past the smaller window therefore widens the `inspect` preview only in the sequential geometry. For that reason the `inspect` assertions in `core/tests/late_type_recovery/` skip themselves whenever `IQLEB_TEXT_PARALLEL_MIN_BYTES` is set.

## Files that change during a read

A reader that opens a path more than once could mix two versions of a file. The text, JSON, MessagePack, BSON, CBOR and spreadsheet readers record the file's length, modification time and identity when they first open the path, and compare them again later. The identity is the device and inode on Unix, and the volume serial number and file index on Windows.

A file that was replaced, truncated, extended or touched between two compared points fails with `Failed while reading '<file>': the file changed while it was being read`, exit 1, with no output and no temporary file left.

| Reader | When the file is compared |
|---|---|
| CSV, TSV, PSV, TXT, JSONL | After the schema discovery and type-check passes, before the plan is used |
| The late-type recovery that widens a column to text and reads the file again | At the re-read, against the values recorded before the first pass |
| `.json` | After its top-level shape is classified, after the discovery pass and before the decode pass reopens the path, and again when the decode pass ends |
| Delimited text converted to Parquet | As for CSV, and again before the sequential reader opens the file a second time |
| MessagePack, BSON, CBOR | After the discovery pass, and again when the last batch has been read |
| `.xlsx`, `.xlsm`, `.xlsb`, `.xls`, `.ods` | After the package has been opened, which includes the shared-strings and sheet passes, and again when the last batch has been read |

For `.json`, MessagePack, BSON and CBOR files and for workbooks, an error that a changed file causes mid-read, such as a damaged archive after a truncation, is reported as the change. A replacement that lands after the last comparison is not detected.

### Parallel text reads

The plan opens the input once, and every range worker reads its bytes from that one handle with positional reads (`read_at` on Unix, `seek_read` on Windows). The parallel reads therefore see one snapshot of the file as it was when it was planned.

- Data appended after planning is not read. The output holds the planned prefix. This includes growth after the re-read of the late-type recovery has started.
- A file truncated in place makes a range read fewer bytes than planned, and the run fails with the changed-while-reading error above.
- A file replaced by rename (`mv`) before the plan is made is refused by the comparison, for delimited text and JSONL alike.
- A replacement that lands after the comparison is converted completely from the original, because the handle keeps the original file alive.

### Reads without this protection

The sequential text reader, used for inputs below the split threshold and for compressed inputs, reopens the path after the comparison and is not covered beyond it.

The other readers that reopen the path (Parquet, Arrow IPC, ORC, Avro, SQLite) do not make these comparisons. Parquet, Arrow IPC and SQLite were observed to convert either the whole old file or the whole new one when the file was replaced mid-read. The same was observed for `.xls` and `.ods`, whose readers do make the comparisons.

## Row groups in Parquet output

Parquet row groups flush at a byte threshold as well as at a row count. `--row-group-size` is a maximum row count.

The format caps a file at 32,767 row groups, so the writer raises the effective row count:

- When the input's row count is known, to `ceil(rows / 32767)`.
- Otherwise, by doubling it at each halving of the groups still available: after 16,384, 24,576, 28,672 and so on.

A table whose byte-driven groups alone pass 32,767 ends in the Parquet writer's own error.

## Tests

`core/tests/csv_header_names_writer_copies.rs` measures the copies of the column names that the reader, `inspect` and each writer keep.

### Parallel-path marker

Debug test runs can set `IQLEB_TEXT_PARALLEL_TEST_MARKER` to a temporary path. The reader writes the effective worker count there only after its first worker claims a range. Parallel regressions pair that marker with successful output or fault-injection checks, so a sequential fallback cannot count as evidence for the parallel path.

Only debug builds write the marker, so under `cargo test --release` the regressions that require the marker fail on a host with at least four logical CPUs.

### Parallel reader regressions

For each input format that can take the parallel reader, the `core/tests/text_parallel_e2e_*.rs` modules have a regression that requires the marker and compares the output with the sequential reader's.

- The TSV, PSV and TXT cases convert to JSON, whose bytes match on either path, and which the route from delimited text to Parquet does not affect.
- Their inputs quote fields that hold the delimiter, doubled quotes and line breaks. The 64-byte test chunks aim split offsets inside those fields, which the boundary scan must move past the closing quote.
- The TXT input is semicolon-delimited, so its case fails unless the sniffed delimiter, not the comma fallback, reaches the boundary scan. Each of its lines holds a semicolon, because the [sniffer](../../reference/formats/tabular/delimited.md#sniffing-and-schema-inference) picks a delimiter only if it appears on each of the first ten non-blank lines.
- CSV converted to Parquet never splits the file, so the CSV cases in `text_parallel_e2e_delimited.rs` convert to JSON. One more case requires the marker to be absent for CSV to Parquet.
- The custom-dialect regression requires the marker to be absent, so a dialect that must stay sequential cannot pass by reading in parallel.
- The large CSV regressions compare every JSON record and the complete output bytes against `IQLEB_TEXT_PARALLEL_MIN_BYTES=999999999`, including two 50,000-row cases.

### Budgets and CPU counts

The harnesses behind `core/tests/text_parallel_e2e_*.rs` (in `core/tests/text_parallel_e2e/support.rs`) and `cli/tests/csv_parallel_headers.rs` run every child conversion with `IQLEB_CPU_BUDGET=4` and `IQLEB_MEMORY_BUDGET_MB=2048` unless the test sets its own, so the host's free memory does not decide admission. The custom-dialect regression runs under the same budgets. The memory budget is an accounting ceiling rather than an allocation, and the test inputs stay far below it.

The CPU budget cannot exceed the host's logical CPUs. The text reader needs four slots, or five for JSONL converted to Parquet (see [allocation policy](../resource-pools/1-allocation-policy.md#allocation-policy)).

| Host | Result |
|---|---|
| Five or more logical CPUs | All cases run, and a missing marker fails the test. The two JSONL to Parquet cases run at `IQLEB_CPU_BUDGET=8`, which the host's CPU count caps |
| Four logical CPUs, including a four-vCPU CI runner | A missing marker fails the test. The two JSONL to Parquet cases skip |
| Fewer than four | The parallel assertions skip |

On a four-CPU host no test drives the JSONL parallel reader end to end. No other case in those files reads JSONL, and the allocation unit tests in `core/src/convert/resources/tests/text_allocations.rs` pin only the five-CPU boundary.

A skip is written straight to standard error, because `cargo test` hides `eprintln!` output from passing tests.
