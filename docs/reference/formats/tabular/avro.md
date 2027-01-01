# Avro

This page describes how Iqleb reads Avro object-container files (`.avro`): values and types, codecs and schemas, size limits, and the refusal of damaged files. Avro is a read-only format.

[Refused inputs](refused-inputs.md) lists the refusals that Avro shares with the other tabular readers.

## Avro binary values

Avro `bytes` and `fixed(N)` become Arrow `Binary` and `FixedSizeBinary(N)`. Parquet and Arrow IPC output keeps the exact bytes, and fixed values keep their width. This includes nullable unions and binary leaves in records, arrays and maps. `inspect` labels these columns `binary`, nullable or not.

JSON, JSONL, delimited text, XLSX and inspection show binary values as `base64:<payload>`, with canonical padded Base64 as in RFC 4648:

- The bytes `00 ff 61` become `base64:AP9h`.
- An empty binary value is `base64:`.
- A null stays null, or an empty cell in a spreadsheet or delimited text.

## Unions with more than one non-null branch

A union with more than one non-null branch is written as text, also in Parquet and Arrow IPC. The identity of the union branch and the fixed width of a type are not kept.

| Branch | Text |
|---|---|
| `bytes`, `fixed`, and binary leaves inside a nested branch | The same `base64:` form as above |
| `string`, when the union has a binary branch | Unchanged, except that a string that starts with `base64:` or `text:` gains one `text:` prefix. Literal strings and binary payloads therefore cannot be confused |
| `float`, `double` | The text of a plain float column in `.csv`: `1e22`, `5e-324` and `-0.0` stay short, and a `float` prints its widened value, such as `0.10000000149011612` |
| `date` and timestamps | The same text as in a plain column. The fraction is trimmed to the digits that the value needs (`2020-01-02T03:04:05`, `2020-01-02T03:04:05.678`, `2020-01-02T03:04:05.678901`), so a `timestamp-millis` value never shows microsecond digits that it does not have |
| Array, map, record | JSON text. Its leaves match direct output: non-finite floats are the strings `NaN`, `inf` and `-inf`, and `date` and timestamp leaves are ISO text, not epoch integers |

## Logical types

Avro logical types follow the [column type policy](parquet-arrow.md#column-type-policy):

| Logical type | Column |
|---|---|
| `decimal` backed by bytes or fixed | Decimal text |
| `time-millis`, `time-micros` | Text |
| `timestamp-millis`, `timestamp-micros`, `timestamp-nanos` | Timestamp in microseconds without a zone; instants become naive UTC |
| `local-timestamp-*` | Timestamp in microseconds; the value stays naive |

Nanosecond values are truncated toward zero. A fidelity note names each column that this mapping changes.

An Avro `decimal` stored as `bytes` with a zero-length payload reads as `0` at its scale (`0.00`), as fastavro reads it. This holds at the top level and inside a union, array or map. Such a value is never refused for memory.

### Values out of range

An Avro `time-millis` or `time-micros` value must be from 00:00:00 up to, but not including, 24 hours. A negative value, or one of 86400000 ms or 86400000000 µs and above, fails the conversion with `temporal-out-of-range`. The message names the file, the column and the stored value, as it does for an out-of-range Arrow or Parquet time. The value is never written as a bare integer beside `HH:MM:SS` text.

An Avro `date` or `timestamp-*` value in a multi-branch union, or inside a nested column that the output writes as JSON text, follows the text date range of [delimited text](delimited.md). A year outside 0001 through 9999 is refused, not written as `+10000-01-01` text.

An existing destination is preserved.

## Maps

An Avro `map` column is written with its entries sorted by key in byte order, in every output format and in `inspect`. The Avro reader holds a map in an unordered hash map and does not keep the order that the file stores. Converting the same file twice gives identical bytes.

A Parquet `MAP` column keeps the order of the file.

## Codecs

Iqleb reads the codecs `null`, `deflate`, `snappy` and `zstandard`. A file compressed with another codec is refused as `read-failed` with the detail tag `input-variant-unsupported`, and the message names the codec.

## Schemas

A file whose rows are not records is refused as `read-failed` with the detail tag `input-variant-unsupported`, and the message names the row type.

A valid schema that Iqleb cannot map, such as `big-decimal`, has its own refusal. It is not reported as damaged.

### Names that contain a dollar sign

A record, enum or fixed name or namespace that contains `$` converts, although the name grammar of the Avro specification excludes `$`. The reflect writer of Avro Java produces such names for a nested Java class, for example `org.apache.avro.mapred.TestReflectJob$`.

- Iqleb rewrites names only when the schema fails to parse and contains `$`. A schema that parses is read untouched.
- The rewrite covers the names of named types, their namespaces, their aliases and the references to them, in the header that Iqleb hands to the Avro library. It replaces `_` with `__` and `$` with `_d`, so two different names never merge.
- The rewritten names are not column data, but they appear in the messages of a recursive-schema or size refusal.
- Field names and enum symbols are not rewritten.

These schemas are refused with `the schema is damaged or not valid`:

- A schema with a field or symbol that contains `$`.
- A schema with a name that contains `-` or starts with a digit.
- A schema that is readable JSON but fails to parse for any other reason. Schema text that is not JSON is refused as [a damaged header](#damaged-files).

### Recursive schemas

Recursive schemas are not supported. A schema that refers to itself, such as `LongList` in the Avro specification, is refused as `invalid-data`, whatever the data holds. The message names the record.

### Number of fields

A schema is charged to the [memory budget](parquet-arrow.md#conversion-memory) as soon as the file header is read, before any column is built. The charge is 2,560 bytes for every field, and the fields of nested records count too. The budget for this check is the whole memory cap: by default a quarter of the available memory, never below 64 MiB.

With a 320 MiB budget, a flat schema of 50,000 fields converts. One of 200,000 fields is refused as `needs-memory`, and the message names the field count:

`Avro schema of 200000 fields requires 489 MiB; limit is 320 MiB`

Setting `IQLEB_MEMORY_BUDGET_MB` to the figure in the message lets the file convert.

### Reused types

The work that a schema can cause is bounded by the text of the schema, not by the way it reuses names:

- A named type (record, enum or fixed) is counted once, however many fields refer to it.
- Each reference adds the full size of the type it names to a total of reused schema nodes.

A schema whose references add up to more than 262,144 schema nodes is refused as `invalid-data` under `expected an Avro object container file`, with a sentence that names the count and the limit. A schema at the limit converts.

Within this limit, a record used in several fields keeps its full nested columns. A recursive reference is refused; see [Recursive schemas](#recursive-schemas).

### Nesting depth

A schema that nests past 32 levels is refused with a message that begins as follows:

`Column 'a' nests deeper than Iqleb can safely process (past 32 levels)`

- For a schema that the JSON parser can read, the message names the first field past the limit.
- A schema nested deeper than the recursion limit of the JSON parser, about 125 levels, is valid, but the Avro library cannot read it. The message then names the innermost field around the deepest point. When several fields nest too deeply, this can be a different field than the first one past the limit.

## Size limits

### Blocks and values over 64 MiB

Iqleb reads at most 64 MiB at once of an Avro data block, or of a string or bytes value. A compressed block counts after it inflates. The `apache-avro` reader fixes its allocation ceiling at 64 MiB as a memory guard, and Iqleb does not raise it. A larger block or value, and an array or map that declares too many items, is refused as `read-failed`.

| Cause | Detail tag | Message and advice |
|---|---|---|
| A block over 64 MiB | `avro-allocation-limit` | Names the size, when the reader knows it, and the 64 MiB limit. When the block holds many records, the same data written in smaller blocks converts, so the advice is a smaller `sync_interval` (fastavro) or block size in the writer |
| A string or bytes value of one record over 64 MiB, even alone in its block | `avro-value-over-limit` | Has the same `size` and `limit` fields, says that one Avro value is too large, and advises to split it in the source system, because no block size helps |
| An array or map that declares too many items | `avro-refused` | `an Avro array or map declares N items, more than Iqleb reads at once`, with no MiB figure and no advice about smaller blocks, because smaller blocks do not shrink one array |

An array or map is refused with the message in the last row of the table in two cases:

- One array or map block declares more than 64 Mi items.
- The running item count, times the in-memory size of one decoded value, passes 64 MiB. That is about a million items.

Iqleb tells a block from a value by decoding the oversized block record by record, only after the refusal, so it does not change how ordinary files are read. The walk stops at the first block that inflates past 64 MiB or holds more than about four million records, and then keeps the advice about smaller blocks. A refusal therefore never takes noticeably longer.

### Other fixed limits

Each of these declared sizes is checked before it is allocated or trusted:

- A data block, or a string or bytes value, [over 64 MiB](#blocks-and-values-over-64-mib).
- A header entry over 64 MiB.
- The payload of a zero-record block over 64 MiB.
- An array or map block count over 64 Mi items, or one whose running size passes 64 MiB.
- A `fixed` size over 64 MiB, a `decimal` precision whose text could need more than 64 MiB, or a record whose field list would need more than 64 MiB in memory.
- A `deflate`, `snappy` or `zstandard` block over the 64 MiB decompression ceiling of the Avro library.

## Memory of arrays and maps

Some arrays and maps hold far more memory than the size of the file shows. Iqleb checks them against the memory budget before the reader decodes anything.

### Which schemas are checked

| Schema | Stage named in the message |
|---|---|
| An array or map whose items take no bytes in the file: `null`, a `fixed` of size 0, or a record whose fields all take none | `Avro arrays and maps of items with no bytes` |
| An array or map nested inside another array or map, whose items take at most one byte, such as an array of arrays of booleans, strings or longs. Each such item expands to a decoded value many times its stored size | `Avro nested arrays and maps of items of one byte` |

Items that carry two bytes or more are not charged by this check. A file whose schema has neither shape is not read an extra time. A schema nested deeper than 32 levels of records, unions and arrays is the exception to both rules: it is always charged, and its file is read twice.

### What is charged

Every item count that the file declares is charged at the in-memory size of one decoded value:

- A map entry or a record field also carries its key.
- The names of the fields of a record are counted once for every decoded record.
- The counts of nested arrays and maps add up over each batch of 8,192 rows.

A file whose largest batch passes half the budget is refused as `needs-memory`, at any `IQLEB_MEMORY_BUDGET_MB`. The message names the figure, as in these examples:

- `Avro arrays and maps of items with no bytes requires 130 MiB; limit is 129 MiB`
- `Avro nested arrays and maps of items of one byte requires 300 MiB; limit is 299 MiB`

Setting `IQLEB_MEMORY_BUDGET_MB` to the figure in the message usually lets the file convert. A file near the fixed 64 MiB pipeline-batch limit or the working-set check can still be refused by that separate limit.

A file that declares more than 67,108,864 such items in one batch of rows is refused whatever the budget, with `its Avro arrays or maps declare N items for one batch of rows, more than Iqleb reads at once`.

### Cost of the check

| File | Extra work |
|---|---|
| Items with no bytes, or a schema nested deeper than 32 levels | The file is read twice, once by this check and once to convert. This adds about a third to the time of a large file |
| Nested items of at most one byte, not compressed | The byte sizes in the block headers bound the items of each batch of rows without reading the data. The file is read an extra time only when that bound could pass half the budget or the cap on items. The cap is counted here at the in-memory size of one decoded value, so a batch of ordinary rows passes at the default budget |
| Nested items of at most one byte, compressed | The file is read an extra time. This added about a sixth to the time of a 500 MB `deflate` file of nested booleans |

### Accuracy of the charge

The charge is an estimate, not a bound. It can be too low:

- It counts the headers of a map key and of a field name, but not the rounding of each string by the allocator. A map of records with unique keys can therefore use about 1.3 times the budget at the largest size that still converts.
- A unique-key array of such maps can pass this check before the 16 MiB cell limit refuses it.

It can also be too high:

- A valid file near the budget can be refused, for example 8,192 rows of 420 `null` items, or a map with duplicate keys that collapse on decoding.
- A damaged file that declares a huge count before it ends is refused as `needs-memory`, not with `a data block is damaged`.

## Blocks with no records

A data block that holds no records is skipped and the blocks after it are read, as the Java, fastavro and official Python readers do. This holds for the `null`, `deflate`, `snappy` and `zstandard` codecs. A file that starts with such blocks, or contains them, converts every row, and `inspect` counts the same rows.

A zero-record block is refused as corrupt, never read as the end of the file, in these cases:

- Its payload does not decode to nothing. Under `null`, that is any payload.
- Its sync marker is wrong.
- The file ends inside it. This is reported as a truncated zero-record block, not as `the file ends early`.
- Its `snappy` payload declares a decompressed length other than 0. An empty block needs no bytes, so the length is read from the first bytes of the payload, and nothing is allocated for it.
- Its `zstandard` payload has a frame that declares content, or a structure that does not end where the payload does.

The `zstandard` payload of a zero-record block is checked frame by frame before any decoder runs. A frame that declares a decoding window above the block budget of 64 MiB is refused as `needs-memory` before it is allocated, although the block is empty. A window up to the budget converts. This block budget is a fixed constant of the empty-block check and is not charged to the cumulative conversion memory budget.

A negative block count is refused by the Avro library.

## Damaged files

A damaged Avro file is refused as `invalid-data`:

| Cause | Message | Detail tag |
|---|---|---|
| The header cannot be read although the file does not end inside it: a failed read, a wrong length, a broken metadata map, or schema text that is not JSON | `the header is damaged` | `avro-header-damaged` |
| The schema is not valid for any other reason | `the schema is damaged or not valid` | `avro-schema-damaged` |
| A bytes, float, double, duration or fixed value needs more bytes than its data block holds | `a data block is damaged` | `avro-data-block-damaged` |
| The file is cut inside the record count or size of a block, even after its first byte | `a data block is damaged` | `avro-data-block-damaged` |
| The file is cut inside its header, inside a data block or inside the sync marker after the block | `the file ends early` | `file-ends-early` |

The refusals of a cut file are the same for `convert`, `inspect` and `--verify`. A cut that falls exactly between two blocks leaves a valid file, which converts with the rows before the cut.

The sentence of the Avro library stays out of these messages. The refusals for `wrong magic in header`, for an unsupported codec and for the allocation limit keep their own text.

When Iqleb refuses a damaged Avro file, the message never contains the `Json error:` text of the parser or the Arrow decoder. This holds for a flipped byte and for a cut at any place, including the schema JSON.

A header is also refused as `the header is damaged`, never with the allocation text of the Avro library, in these cases:

- Its metadata map declares so many entries that the count alone passes the 64 MiB allocation limit.
- It holds one key or value over that limit.
- Its schema is too deep for the JSON parser, and the only deep part is outside every field, so there is no column to name.

## Implementation

- The schema readers in `names.rs`, `pairing.rs` and `width.rs`, in `core/src/read/avro/`, discard parse failures and defer to the schema parser, so they print nothing themselves.
- `schema_depth.rs` finds the field that a message about depth names. It scans without recursion and stops after 1,048,576 open brackets or fields.
- The mapping of header and schema failures follows the `apache_avro::Details` variant at the point where the reader is opened.
- The count of reused schema nodes runs once the header, the schema text and the named types have been parsed. It runs before the schema validation, the planning, the type notes and the check for items with no bytes, so those stay proportional to that bound.
- The refusal of an oversized block or value comes from the `MemoryAllocation` variant of `apache_avro::Error`, never from its message text. `apache-avro` raises the same error for the two array and map cases, where the reported figure is a count or an internal size, not file bytes. Only a string or bytes length is therefore shown as a size. The walk that follows the refusal steps through the records by schema without building values and mirrors those three checks.
- The `apache-avro` block reader ends the file at a zero-count block, so `core/src/read/avro/blocks.rs` removes those blocks from the byte stream before `apache-avro` sees them.
- The `deflate` and `zstandard` payloads of zero-record blocks are decoded through a reader that is asked for one byte at most, which a counting-reader test checks. `deflate` declares no size.
- A seeded byte-flip and truncation test checks that no message contains the text `Json error:`.
