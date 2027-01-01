# dBase and fixed-width text

This page describes how Iqleb reads dBase and FoxPro tables (`.dbf`) and fixed-width text (`.fwf`, and `.txt` or `.dat` with `--fixed-widths`). Both are read-only formats.

## dBase tables (DBF)

Iqleb reads these versions:

- dBase III, IV and 5 tables, and early FoxPro tables: version bytes `0x02`, `0x03`, `0x83`, `0x8B`, `0x8E`, `0x7B`, `0xCB`, `0xF5`, `0xFB`, `0x43` and `0x63`.
- Visual FoxPro tables: version bytes `0x30`, `0x31` and `0x32`.

Any other version byte, including dBase 7, is refused by name. Index files (`.mdx`, `.ndx`, `.cdx`) are never opened.

The reader (`core/src/read/dbf.rs`) is Iqleb's own. It parses the header, checks it against the file before it reads a record, and streams the records in batches.

### Field types

| Field type | Written as | Value rule |
|---|---|---|
| `C` character | `string` | Trailing spaces and NUL bytes are padding and are trimmed; leading spaces are kept. A blank field is the empty string |
| `C` or `M` flagged as binary (FoxPro, field flag `0x04`) | `binary` | Every stored byte, trailing spaces and NUL bytes included, without decoding; text outputs write it as [`base64:`](avro.md#avro-binary-values). A blank or zero block number of a memo is null |
| `N` numeric, no decimals, up to 18 digits | `int64` | Scientific notation (`1.23E+15`) is read as its exact value, and refused when that is not a whole number or does not fit |
| `N` numeric with decimals, or over 18 digits | `string` | The digits exactly as stored, trimmed, as the [column type policy](parquet-arrow.md#column-type-policy) writes any decimal. Scientific notation is written out in full (`1.25E-3` as `0.00125`) |
| `F` float | `float64` | A value that is not finite is refused |
| `L` logical | `boolean` | `T`, `t`, `Y`, `y` are true; `F`, `f`, `N`, `n` are false; `?` and a blank are null |
| `D` date | `date32` | `YYYYMMDD`; a blank, all zeros or zero bytes are null; an impossible date is refused |
| `T` datetime (FoxPro) | naive microsecond timestamp | Julian day and milliseconds; day 0, whatever its milliseconds, and eight spaces are null |
| `I` integer, `+` auto-increment | `int64` | The stored 32-bit value |
| `B` double (FoxPro) | `float64` | The stored 64-bit value |
| `Y` currency (FoxPro) | `string` | The stored value divided by 10,000, exactly, with four decimals, such as `-12.5000` |
| `M` memo | `string` | The memo text, decoded with the table's encoding; a blank or zero block number, or one of zero bytes, is null |

These rules apply to every `N` and `F` field:

- A field that is blank, or filled with zero bytes or `*` (the null of GDAL), is null. A value that is only partly `*` is refused.
- An exponent of an `N` field outside -308 to 308 is refused.

Zero bytes after a number, a date or a memo block number are padding. A zero byte before or between the digits is refused.

A nullable FoxPro field reads as null when its bit is set in the hidden `_NullFlags` column. The reader recognizes that name in any letter case, including `_NULLFLAGS`. It leaves the column out of the result, like every Visual FoxPro column marked as a system column. In a dBase or older FoxPro table that mark is a reserved byte, so it is ignored and the column is read.

### Field names, widths and unsupported fields

- A field type that is not in the table above is refused, and the message names the field and the type. These are `G` general, `P` picture, `V` and `Q` variable-length, the dBase 7 types, and `B` outside FoxPro tables. A column of type `0`, which only Visual FoxPro has, is refused in other tables in the same way.
- A field whose width does not suit its type is refused, and the message names the field and the type.
- Two fields with one name are refused.
- An empty field name becomes `column_N`.
- A character field wider than 255 bytes, as Clipper and Harbour write it, is read at its full width. Such a field keeps the high byte of its width in the decimals byte of the descriptor.

### Encoding

The language-driver byte (header offset 29) selects the text encoding. Field names are decoded with the same encoding.

| Language-driver byte | Encoding |
|---|---|
| A byte for a DOS page | CP437, CP850, CP852, CP737, CP857, CP860, CP861, CP863, CP865 or CP866 |
| A byte for a Windows page | 874, or 1250 to 1257. `0x7D` is the Hebrew page and `0x7E` the Arabic page |
| Any other byte, including `0x00` | Refused by name: `its language driver byte is 0x00, which Iqleb does not map to a text encoding — name the encoding with --input-encoding` |

`--input-encoding` replaces the driver byte with `utf-8`, `windows-1252` or any code page that the option lists. Use it for a DOS Arabic table (`cp720`, `cp864`), a DOS Hebrew table (`cp862`) or a table written as UTF-8. Iqleb does not detect these, because no driver byte for UTF-8 or for those DOS pages is confirmed against a primary source. The Visual FoxPro and dBase format documentation has not been checked for them, and Iqleb does not guess a byte. `0x7D` and `0x7E` are the only Hebrew and Arabic bytes detected.

- UTF-16 is refused.
- Multi-byte pages (Shift-JIS, GBK, Big5, Korean) are not mapped.
- A byte that the encoding does not define is refused with its record and field, never replaced.

### Memo sidecars

A table with a memo field needs its sidecar file:

| Table | Sidecar |
|---|---|
| dBase III, IV and 5, and early FoxPro | `.dbt` |
| Visual FoxPro and FoxPro 2 (`0xF5`) | `.fpt` |

Iqleb looks only in the folder of the input path, for the file stem of the table with the extension in lower or upper case. It never searches elsewhere. A table with a memo field and no sidecar is refused with the expected name, for example `its memo fields need the file 'notes.dbt' beside it, and that file is not there`.

The end of a memo block depends on the format:

- A dBase III block ends at the first `0x1A`.
- A dBase IV block states its length after an `0xFF 0xFF 0x08 0x00` marker.
- A FoxPro block states its type and length.

A block past the end of the sidecar, a malformed block, a binary FoxPro block and a memo over 64 MiB are refused with the record and field.

Many records can point to the same memo block, so a small file can expand to a large amount of text. Iqleb adds up the memo text that the records resolve to across the conversion. The conversion is refused with `decompression-bomb` once the total passes the larger of 1 GiB and 500 times the size of the table and its sidecar on disk, before that memo is copied.

The message and its `expanded` field state the limit, the size of the file and how many times larger the copied text is: `more than 1.0 GiB of cell text copied from repeated memo blocks, 2048 times the size of this 512.0 KiB file`. The XLSX reader applies the same ceiling to text copied from repeated shared strings; see [Spreadsheets](spreadsheets.md).

### Deleted records and the report

A record whose flag byte is `0x2A` is deleted and is skipped. `inspect` and `convert` add the note `Skipped 2 records flagged as deleted.` (kind `deletedRecordsSkipped`, which is not a loss), and `rows` counts only the records that were converted. The count comes from one pass over the flag bytes before any record is read.

A flag byte that is neither `0x20` nor `0x2A` is refused with its record number.

### Limits

The header is checked against the file before any record is read. A table is refused when:

- the header, or the header plus the declared records, ends past the end of the file. The table is then refused as truncated;
- its field list has no terminator;
- it has more than 2,046 fields;
- the widths of its fields do not add up to the record length that the header declares;
- bytes follow the last record, other than one `0x1A` end marker.

Records are read in batches of at most 16 MiB, and a batch ends early once its memo text passes 64 MiB. Memory therefore follows the batch, not the declared record count. The decoded memo text of a batch counts against the memory budget of the conversion, and a file that needs more is refused with `needs-memory`.

## Fixed-width text

A `.fwf` input, and a `.txt` or `.dat` input given `--fixed-widths`, is read as fixed-width text:

```sh
iqleb convert report.txt --fixed-widths 10,5,8 --to parquet
```

The layout comes only from that option, in one of two forms:

- widths, such as `10,5,8`;
- start-end pairs, counted from 1 and inclusive, such as `1-10,11-15,16-23`.

A `.fwf` or `.dat` input without `--fixed-widths` is refused. A `.dat` file whose columns are separated by a character is not read as delimited text; rename it to `.csv` first.

The desktop app asks for the layout when a `.fwf` or `.dat` file is opened on its own. A folder or a selection of files has no place for a layout, so these files fail there.

### Layouts that are refused

A layout is refused before the file is read when it:

- mixes the two forms;
- is empty, or has an empty or zero entry;
- has a pair that ends before it starts, or that overlaps the column before it;
- has more than 4,096 columns, or a position past 1,048,576.

### How a line is read

- Widths and positions count characters (Unicode scalar values), not bytes, so a multi-byte character takes one position. A combining mark takes its own position. A UTF-8 byte order mark is skipped, and `--input-encoding` decodes the text first.
- Every field is trimmed of leading and trailing spaces (U+0020) and nothing else, because padding is not data. `  7   Al Bo    ` reads as `7` and `Al Bo`. A field that is empty after trimming is an empty cell, read as the CSV reader reads one.
- A line ends at `\n` or `\r\n`; a lone `\r` is data. The last line needs no ending.
- A line shorter than the layout, such as a ragged last line, gives empty cells for the missing columns. Characters after the last column and between start-end pairs are not read.
- The first line holds the column names, cut at the same positions. With `--no-header` the columns are `column_1`, `column_2` and so on. A blank name becomes `column_N`. A first line such as `sep=;` is a line like any other; only delimited text reads it as the [delimiter line](delimited.md) of Excel.

### Types and targets

- Cells are text, and nothing is inferred. [Declared column types](../../cli.md#declared-column-types---column-type-and---schema-file) (`--column-type` and `--schema-file`) apply as for CSV, including the fallback of the whole column to text and its note.
- The delimited-text reader reads the records, one per line, so its resource ceilings, error positions (line numbers are the lines of the file) and notes are the same. It runs sequentially, not in parallel chunks.
- A `.fwf` or `.dat` input converts to Parquet, Arrow IPC, CSV, TSV, PSV, delimited text (`--to delimited-text`), JSON, JSONL, MessagePack, BSON, CBOR, XLSX, ODS and Markdown. Its row in `core-formats/src/matrix.rs` is the source of this list. A `.txt` input given `--fixed-widths` converts to the same targets as any other `.txt` input. These leave out Markdown, and also delimited text, because its output is a `.txt` file.
