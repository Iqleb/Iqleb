# Refused inputs

This page lists the refusals that several tabular readers share: empty files, files of another format under a wrong name, files that end early, damaged pages and blocks, text that is not valid UTF-8 and time values out of range. It is for users who see one of these messages and want to know what it means. The refusals of a single reader are on [the page of that format](#refusals-of-one-reader).

## Empty files

A zero-byte input of any supported format, in any extension, is refused as `empty-input` with `'file' contains no data to convert.` The refusal comes from `convert` and `inspect`, including `--sheet all` and `--page all`, standard input and each file of a batch. The exit code is 1 and nothing is written.

The check is one read of the file length at the entry points of `convert` and `inspect`, before any format-specific code runs. A library therefore never reports its own length arithmetic for a file with no bytes.

These inputs differ:

- Zero-byte CSV, TSV, PSV, JSONL and NDJSON files keep the more specific reason of their reader: `no header row found` or `no JSON lines found`.
- An empty Markdown document is valid, so Markdown is exempt.
- A `.txt` file that holds no bytes, or only a byte-order mark, is an empty plain-text document. With a document target, or with no `--to`, it converts to an empty document. Only with a tabular target does it give `no header row found`. See [Plain text documents](../documents/word-markdown-and-markup.md#plain-text-document-ingestion-txt).
- A file that is not empty but too short for its format keeps its own damage wording.
- A compressed file that holds no payload gets the refusal in [Empty compressed files](compression.md#empty-compressed-files).

## Files of another format under a wrong name

### Binary data under a text name

A file saved under a `.csv`, `.tsv`, `.psv`, `.txt`, `.json` or `.jsonl` name whose first bytes are the signature of a binary format is refused before decoding, as `invalid-data`. The message names the real format and the extension to use, and gives no encoding advice:

`expected a .csv text file: it starts like a Parquet file; rename it to .parquet`

For standard input the message ends with `pass --from <format>` instead of a rename hint.

| Signature | Format |
|---|---|
| `PAR1` | Parquet |
| `ORC` | ORC |
| `Obj\x01` | Avro |
| `ARROW1\0\0`, with a final `ARROW1` | Arrow IPC |
| `<stata_dta>` | Stata, release 117 to 119 |
| `HEADER RECORD*******LIBRARY HEADER RECORD!!!!!!!` | SAS transport |
| `SQLite format 3\0` | SQLite |
| `PK\x03\x04` | A ZIP package: `.xlsx`, `.ods` or `.docx` |

`PAR1` and `ORC` are also printable text. They count only when a control byte other than white space follows within the next 64 bytes and the end of the file matches the real format:

- For Parquet, a footer length followed by a final `PAR1`.
- For ORC, a postscript that starts with byte `0x08` and ends with `ORC` and its length byte.

These inputs do not get this refusal:

- A text file that starts with `PAR1,b`, with `ORC` and then a newline, or with `PAR1,a` followed by an escape sequence converts.
- A Parquet or ORC file truncated so that its trailer is gone is not recognized. It gets the ordinary invalid-UTF-8 message, without the rename hint.
- A compressed text input, such as `.csv.gz`, is not checked. See [Compression](compression.md).
- Delimited text in another encoding is read by its byte order mark or a detected code page, or refused with encoding advice. See [Input encoding](delimited.md#input-encoding).

### Columnar files under another columnar extension

A Parquet, Arrow IPC, ORC or Avro file saved under another of those four extensions, or passed with the wrong `--from`, is refused as `invalid-data` by `convert` and `inspect` alike:

`'x.orc' isn't valid — expected ORC file: it starts like a Parquet file; rename it to .parquet`

For standard input the message ends with `pass --from <format>` instead of a rename hint.

The check runs before the reader. It reads only the first 1,024 bytes and the last 256, and uses the signatures in [Binary data under a text name](#binary-data-under-a-text-name).

These inputs keep the message of the reader itself:

- a damaged file that still has the signature of its own format
- a file with no supported signature
- an Arrow IPC stream
- a compressed copy

### Variants of Arrow IPC

Iqleb reads only the Arrow IPC file format (Feather V2). An Arrow IPC stream and a Feather V1 file are refused as `read-failed` with the detail tag `input-variant-unsupported`. The message names the variant rather than calling the file invalid.

## Files that end early

A file that ends early is the usual result of an interrupted download or copy. Parquet, Arrow IPC, JSONL, Avro and ORC files that end early are refused as `invalid-data` with the detail tag `file-ends-early`, by `convert` and `inspect` alike. The message is `the file ends early, so it looks incomplete; download or copy it again`, after the name of the expected format:

| Format | Wording before the message |
|---|---|
| Parquet | `expected Parquet` |
| Arrow IPC | `expected Arrow IPC (Feather)` |
| JSONL | `expected JSONL` |
| Avro | `expected an Avro object container file` |
| ORC | `expected ORC file` |

### Parquet and Arrow IPC

A Parquet file ends early when it starts with `PAR1` and either of these is true:

- It is shorter than 12 bytes.
- It ends in four bytes that match `PAR1` in fewer than three positions.

An Arrow IPC file ends early when it starts with `ARROW1` and either of these is true:

- It is shorter than 10 bytes.
- It ends in six bytes that match `ARROW1` in fewer than five positions.

A closing magic that differs in exactly one byte is a damaged footer, not a cut, because a one-byte difference in a magic that should be intact cannot tell a flipped byte from a cut. Such a file keeps `the footer is damaged` (Parquet) or `the footer or schema of the Arrow IPC file is damaged`. One byte is also the difference of `PARE`, the magic of an encrypted Parquet footer, which is refused as encrypted.

A file with damaged bytes anywhere else, whose closing magic is intact, keeps its own message.

### JSONL

A JSONL file ends early when its final line has no newline after it and ends inside a record: inside a string, a number or a word, after a colon, or between values. The message does not name the open item, the line or the column.

- A line cut in one of those places but followed by a newline is a damaged line, and its message names the open item, the line and the column. See [JSON](json.md).
- A final line with no newline whose fault is not an early end is a damaged line too. It gets the message that its fault gets on any other line, which names the line and the column but no open item.
- A file cut exactly at a record boundary, with or without the final newline, converts with the rows before the cut. Nothing in it says that rows are missing.
- A file whose cut falls inside a multi-byte character is refused as not valid UTF-8.

### Avro

An Avro file ends early when the reader runs out of bytes where it still expects some:

- in the magic bytes
- in the header
- after the record count and the size of a block are both complete
- inside the data of a block
- inside the sync marker that ends a block

Other cuts and extra bytes give another result:

| File | Result |
|---|---|
| Cut exactly between two blocks | A valid shorter file, which converts with the rows before the cut, as the Java and fastavro readers do. Nothing in it says that rows are missing |
| Cut inside the record count or the size of a block | `a data block is damaged`, because a complete file followed by a few stray bytes looks the same |
| Cut inside a zero-record block | `read-failed` with `the Avro zero-record block is truncated` |
| Block with a wrong sync marker or damaged inside | `a data block is damaged` |
| Complete file followed by a stray byte | `a data block is damaged` |

### ORC

An ORC file ends early when its last 64 KiB holds no postscript that ends in the `ORC` magic field followed by the postscript length byte. A prefix of a valid file never holds one.

| File | Result |
|---|---|
| Holds such a postscript but cannot be decoded, which includes a complete file followed by extra bytes | `the ORC reader could not decode this file; it is probably damaged` (`orc-undecodable`), or a refusal that [names the damaged column](orc.md) |
| One to three bytes long | `file is shorter than the ORC header and postscript` |
| Four to eight bytes long and starts with `ORC` | Ends early |
| Cut, but its end happens to parse as a postscript | Refused by whichever later check it fails |

In the last case, a footer whose root type is not a struct gives `read-failed` with `Iqleb reads ORC files whose root type is a struct; this file's root is int` (`orc-top-level-not-struct`), where the last word is the type of the root. An unsupported compression kind keeps its own message.

### Damage that reads as an early end

The Avro and ORC readers cannot tell a cut from a damaged length that runs past the end of the file, or from a flipped byte in the magic of an ORC postscript. Those files read as ending early too.

## Damaged pages and blocks

Damage inside a Parquet data page or an Avro data block, after the footer or the header and schema were accepted, is refused as `invalid-data`. The wording of the expected format is the one that the footer and header refusals use, and the sentence of the decoder is not shown.

| Format | Expected format | Message | Detail tag |
|---|---|---|---|
| Parquet | `expected Parquet` | `a data page is damaged` | `parquet-data-page-damaged` |
| Avro | `expected an Avro object container file` | `a data block is damaged` | `avro-data-block-damaged` |

Files that decode are not affected, and a healthy file takes no extra pass.

For Parquet, two page errors have another message:

- An unsupported codec, such as LZO, has its own message. See [Parquet and Arrow IPC limits](parquet-arrow-limits.md). Any other feature that the decoder reports as not implemented, with the prefix `NYI:`, keeps the sentence of the library.
- A `non UTF-8 data` page error gets the refusal in [Text that is not valid UTF-8](#text-that-is-not-valid-utf-8).

For Avro, these faults are a damaged block:

- data that fails to decompress with deflate, snappy (its CRC included) or zstandard
- a negative or oversized length
- a wrong sync marker
- a block cut in the middle of a read, including a flipped byte that makes a block end early
- a value out of range inside an intact block: a `boolean` byte other than 0 or 1, an `enum` index past the symbols or negative, a `union` index past the branches or negative, and an `int`, `date` or `time-millis` value past 32 bits

An Avro file cut off at its end is described in [Files that end early](#avro). The allocation-limit refusals keep their own message, and so does a string that is not valid UTF-8.

## Text that is not valid UTF-8

A string that is not valid UTF-8 in a Parquet, Arrow IPC, Avro or ORC file is refused as `read-failed`, by `convert` and `inspect` alike. The message names the column and, where it can, the place:

`Failed while reading 'x.parquet': column 'name' holds a string that isn't valid UTF-8 (row 4). Iqleb doesn't replace bytes; have the file's writer store the text as UTF-8 and try again`

- `--json` carries the same text with the `detailTag` `column-text-not-utf8` and the column in `errorFields.column`.
- The sentence of the library is not shown: `encountered non UTF-8 data`, `Invalid UTF8 sequence` or `Invalid utf-8 string`.
- The bytes are never replaced. Columnar files have no re-encoding option, so unlike the refusal for [delimited text](delimited.md), the advice is to fix the writer.

### The place in the message

The place is the first bad value in file order. For Parquet it is the first bad value of the [named column](#which-column-is-named).

| Format | Place | Counted from |
|---|---|---|
| Parquet | The row | One |
| Parquet, when no row can be named, such as for a dictionary entry that no row uses | The row group, as in `(row group 0)` | Zero, the numbering of pyarrow and parquet-tools |
| Avro | The row | One |
| Arrow IPC | The record batch | Zero |
| Arrow IPC, when the dictionary of a dictionary column holds the bad value | None. The file fails before any batch is read, so the message names the column only | Not applicable |
| ORC | The stripe, as in `(stripe 1)`, with `stripe` in the `unit` field | Zero |

Arrow IPC names no row when its decoder reports the failure. The decoder validates a whole batch and reports only an index inside it, and Iqleb does not invent a row.

### Which column is named

A struct field is named with its parent, as in `person.name`. List items and map keys and values are named by the list or map column, because the text renderers name them that way.

For Parquet, Iqleb names the first bad column, which is the leftmost one. Struct fields count in order, and the keys of a map before its values. The row is the first bad row of that column, so a column further right can hold an earlier bad row.

For ORC, Iqleb names the first column in file order that fails to decode in the failed stripe:

- When that column is a struct, Iqleb decodes the fields of the struct one at a time, takes the first field in file order that fails, and repeats this inside that field while it is a struct.
- It stops at a list or a map.

### Parquet values

Iqleb checks every value of every string column, including the members of lists, structs and maps. A value that is not valid UTF-8 on its own is refused with the same message even when the page as a whole is valid text. When a character is split across adjacent values, the message names the value where the invalid sequence starts, not the value that holds its remaining bytes.

The row is found in every page encoding (plain, dictionary, `DELTA_LENGTH_BYTE_ARRAY` and `DELTA_BYTE_ARRAY`), with or without nulls.

A dictionary entry that is not valid UTF-8 is refused even when no row uses it, as DuckDB does, and the message names the row group. The dictionary page is part of the string column, and Iqleb does not guess which entries the writer meant to keep.

Two limits apply to the lookup of the row in a repeated column, which is a list, a nested list, or the keys or values of a map:

- The levels that each page declares are charged to the [memory budget](parquet-arrow.md#conversion-memory) of the conversion before they are read. When a lowered budget does not cover them, the message is the memory refusal.
- A page that declares more than 2,097,152 levels is not read for the row, and the message names the row group.

### Arrow IPC columns

Iqleb can place a bad string in a `Utf8View` column, and in a list, large list, list view, large list view, struct, map or run-end-encoded column of text. A failure that it cannot place, such as a string inside an Arrow union, is refused as `invalid-data` with `the data of a column in the Arrow IPC file is inconsistent`, never with the text of the library.

### Cost for valid files

A valid file takes no extra validation pass over plain and large strings:

- The column is looked up only after the decoder has failed.
- The check of each Parquet value compares its first byte with the character boundary that the decoder has already validated.

A string column that the decoder returns as `Utf8View` is different: each of its values is validated in full.

## Time values out of range

An Arrow IPC or Parquet `time32` or `time64` value must be from 00:00:00 up to, but not including, 24 hours. Both 00:00:00 and 23:59:59.999 convert. A negative value, or one of these values or above, fails the conversion with `temporal-out-of-range`:

| Unit | First value refused |
|---|---|
| Seconds | 86400 |
| Milliseconds | 86400000 |
| Microseconds | 86400000000 |
| Nanoseconds | 86400000000000 |

- The refusal applies to every output format. An existing destination is preserved.
- The message names the file, the column and the stored value with its unit, such as `86400000 ms`. Inside a list or struct column, the column is named with its path.
- An Arrow IPC column that is dictionary-encoded or run-end-encoded is checked like a plain one.
- The check reads the minimum and maximum of each batch of the column, so it adds no pass over the file.

`inspect` does not fail the file. It reports the schema, the row count and the sample, with the stored value marked `(out of range)`, as for an out-of-range date or timestamp. A minimum or maximum in a Parquet footer that is out of range is marked `(out of range)` too.

## Refusals of one reader

Each of these pages describes the refusals of its own reader:

- [Avro](avro.md)
- [ORC](orc.md)
- [Parquet and Arrow IPC limits](parquet-arrow-limits.md)
- [Limits of `.xlsx` and `.ods` workbooks](workbook-limits.md)
- [`.xls` and `.xlsb` workbooks](legacy-excel.md)
- [JSON](json.md)
- [Delimited text](delimited.md)
- [SQLite](sqlite.md)
- [XML](xml.md)
- [Geodata](geodata.md)
- [Stata and SAS](stata-sas.md)
- [dBase and fixed-width text](dbf-fixed-width.md)
- [vCard and iCalendar](vcard.md)
- [Compression](compression.md)

## Implementation

### How a damaged page or block is recognized

Parquet decodes pages as a stream of Arrow batches. Their errors reach Iqleb as the `ParquetError` variant of `arrow::error::ArrowError`, a string with no finer type. The mapping takes that variant and leaves out the `NYI:` errors by prefix.

Avro errors are mapped by the `apache_avro::Details` variants of block framing and decompression, never by message text. Values out of range inside an intact block are the variants `BoolValue`, `GetEnumValue`, `GetEnumUnknownIndexValue`, `ConvertI32ToUsize`, `GetUnionVariant`, `ConvertI64ToUsize` and `ZagI32`.

### How a bad string is found

- Parquet: the lookup reads the raw values of each string column of the row groups under the failed batch.
- Arrow IPC: the lookup reads the failed batch again, or the dictionaries, once per string column with the other string columns declared as binary, which has the same buffer layout.
- Avro: the lookup walks the blocks, which also yields the row.
- For a Parquet or Avro file the scan can count the row exactly.
- ORC: the pinned `orc-rust` fork reports neither the stripe nor the column. Iqleb knows the failed stripe from the reader. It finds the column by decoding that stripe one top-level column at a time, only after the decoder has failed. It decodes each field of a struct with the null rows of the structs around it and of the root struct of the file.

### Messages and tests

The readers share one `file-ends-early` detail, which the desktop app shows in every interface language.

`core/tests/parquet_cut_ends_early.rs`, `arrow_ipc_cut_ends_early.rs` and `jsonl_cut_ends_early.rs` cut small files at every byte after the header.
