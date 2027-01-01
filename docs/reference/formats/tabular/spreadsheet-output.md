# Writing Excel and ODS workbooks

This page describes how Iqleb writes a table to an Excel workbook (`.xlsx`) or an OpenDocument spreadsheet (`.ods`), what a text cell becomes in Excel, and which values and tables it refuses. It is for users who convert to these formats and for contributors who change the writers.

For reading workbooks, see [Spreadsheets](spreadsheets.md). The workbook that a PDF converts to, with one sheet for each detected table, follows [PDF conversion](../documents/pdf-conversion.md).

## Long numbers and codes as text

A spreadsheet keeps 15 significant digits of a number. Iqleb therefore writes a whole number of more than 15 digits, above 999,999,999,999,999 in either direction, as a text cell with its exact digits.

- The rule applies to `.xlsx` and `.ods` output.
- It applies to delimited text and to typed sources such as Parquet and SQLite.
- In `.xlsx` it also applies to a decimal with no fraction.
- A number read from a workbook (`.xlsx`, `.xls`, `.xlsb`, `.ods`) stays a number, unless its format pads it with zeros; see [Spreadsheets](spreadsheets.md).

In delimited text, a column of codes such as `1E5` also stays text. The column is text when, in the first 10,000 rows, at least one cell is digits, `e` or `E`, digits, and every other non-empty cell is that or plain digits. A decimal point, a sign, `nan` or `inf` means measurements, and the column stays numeric.

`--column-type` wins over both readings. `--all-strings` is not affected by these rules: it reads every column without a declared type as text.

A `numbersAsText` note names each column, counts the cells and says that `SUM` skips them. The note is not a loss, so `--fail-on-loss` passes.

Known limits:

- A hand-typed column of `1e5` and `2e3` becomes text.
- Codes mixed with decimals, or long identifiers in a float column, stay numbers without a note.

## Row limit

Output to `.xlsx` and `.ods` holds at most 1,048,576 rows, and the header row counts against that limit. The largest sheet therefore holds 1,048,575 data rows. For `.ods`, this is the grid that Iqleb's reader, LibreOffice and calamine keep a sheet to, so those readers would lose the last row of a longer file.

A table with one more data row is refused with `excel-row-limit` before the destination is replaced. The message names the header row and groups both numbers with thousands separators.

| Field of `errorFields` | Value |
|---|---|
| `rows` | The count of data rows, without the header |
| `atLeast` | `true` when the source streams and the count is a lower bound, as with CSV; `false` when the total is known up front, as with Parquet |

`--output-no-header` does not apply to `.xlsx` or `.ods`, which always write their header row, so the limit is the same.

With `--split-rows` an `.xlsx` output continues on further sheets instead, and with `--split-by <COLUMN>` each value of a column gets its own sheet. See [the rules](../../cli.md#splitting-a-table-for-excel---split-rows-and---split-by).

For a text input, the time of the refusal depends on the file:

- An uncompressed UTF-8 delimited text file with the default quote and no quote character among its first 1,048,578 non-empty lines is refused while those lines are counted, before anything is converted, because each such line is one record.
- Any other text file is refused when the writer reaches the limit.

## Column limit

A sheet holds at most 16,384 columns in both formats. For `.ods`, Iqleb applies the `.xlsx` ceiling.

| Output | Refusal of a wider table |
|---|---|
| `.xlsx` | `excel-column-limit`, which names the column count, before anything is written and, for a delimited-text input, before the body is read |
| `.ods` | `write-failed`, before the destination is replaced |

Both messages advise CSV or Parquet only, because JSON and JSONL output stops at 4,096 columns. A table of 16,385 columns converts to CSV and Parquet, and also to TSV and Arrow IPC.

## Cell length limit

A cell or a header name holds at most 32,767 characters in both formats, counted as characters, not bytes. A longer value is refused, and an existing destination is preserved.

### Refusal in `.xlsx`

The refusal is `excel-cell-length`. It names the column, the 1-based data record (0 for a header name) and the length.

| Value that is too long | Wording |
|---|---|
| A header name | `column 2 of 'x.csv' (starting 'hhhh…') has 32,768` |
| A data cell | `holds 40,000 characters in record 4` |
| A data cell of a delimited input | `holds 40,000 characters on line 4` |

A delimited input here is a `.csv`, `.tsv`, `.psv` or delimited `.txt` file, not a fixed-width one. The line is the file line on which the record starts. It counts blank lines, `--comment` lines, a `sep=` line and the extra lines of quoted line breaks. `--json` adds `errorFields.line` beside `errorFields.row`, which still holds the record. The translated sentence of the desktop app names the line in the same form.

A column name is echoed up to its first 40 characters, followed by `…`, in the message and in `errorFields.column` of `--json`. `errorFields.position` holds the 1-based column number. A name of a megabyte therefore gives a short refusal. The `duplicate-column` refusal limits the echoed name in the same way, in the message and in `errorFields.name`.

### Refusal in `.ods`

The refusal is `write-failed`, before the destination is replaced. For a delimited input, not a fixed-width one, it names the file line on which the record starts, as the `.xlsx` refusal does. For other inputs it names the data row.

## Excel workbooks

These sections apply to `.xlsx` output.

### Excel number precision

`.xlsx` stores every number as a double. Whole numbers follow [Long numbers and codes as text](#long-numbers-and-codes-as-text). Integers inside nested columns are written as JSON text and are unaffected. CSV, JSON, JSONL, Parquet and Arrow keep every value exact.

### Excel decimal columns

A decimal column from a Parquet, ORC, Arrow IPC or Avro file is written to `.xlsx` as numeric cells, so Excel can total and sort it. The number format is built from the scale of the column: `0.00` for scale 2, `0` for scale 0 or below. A null stays an empty cell.

The cell holds the nearest double, so a value with more than 15 significant digits can lose its exact digits. A decimal with no fraction and more than 15 digits is written as text instead.

The conversion adds a note of the kind `decimalPrecision` that names each affected column and counts the cells it rounded: `Rounded 2 decimals to the nearest double-precision number in 'd_big' (1), 'd38' (1)`. Counts add up across batches.

A number in a delimited text file that loses digits when it is read gets a note of the same kind; see [Delimited text](delimited.md).

A cell counts as rounded when its decimal digits, without the sign, the decimal point and leading or trailing zeros, differ from the shortest digits that identify the nearest double.

| Value | Note |
|---|---|
| `1.50`, `-99999.99`, a 15-digit value | None |
| A wider value that is an exact double, such as `1234567890123456.5` | None |
| `123456789012345678.90` | `decimalPrecision` |

A decimal256 column and a negative scale follow the same rule.

These cases are not numeric cells:

- The same column converted to CSV or JSON keeps every digit and is listed as `-> text`.
- A decimal inside a nested column is written as JSON text and is unaffected.
- Time-of-day columns are written as text.

### Excel date range

Dates and timestamps are written to `.xlsx` as Excel date serials, which cover 1900-01-01 through 9999-12-31. A non-null value outside that range is refused with `excel-date-out-of-range`, which names the column and the value. Without the refusal, Excel would show the serial as `####`, or other readers would shift it by a day. An existing destination is preserved.

A year above 9999 or below 0001 is printed without a leading `+`. Dates inside nested columns are written as JSON text and are unaffected.

The message advises another format:

| Value | Advice |
|---|---|
| 0001-01-01 through 1899-12-31 | CSV, JSONL, or Parquet, which keep it |
| Outside 0001-01-01 through 9999-12-31 | Parquet or Arrow IPC, because CSV, TSV, JSON and JSONL refuse such a value with `temporal-out-of-range`; see [delimited text](delimited.md) |

The advice leaves out the format that the input already is, which its extension decides. A `.parquet` input is advised `CSV or JSONL`, or `Arrow IPC` for a year outside 0001 through 9999.

A time-only workbook cell, such as `06:00`, is read as text; see [Spreadsheets](spreadsheets.md). A time-only column from any workbook that converts to `.xlsx` is therefore written as text cells. An `.xlsx` input cannot target `.xlsx`.

A timestamp on 1899-12-31 is named as a time of day: `Excel format supports dates from 1900-01-01 through 9999-12-31, not a time of day alone; column 't' of 'a.parquet' contains 1899-12-31T10:10:10, a time of day. Convert to CSV or JSONL instead.` A date on 1899-12-31 keeps the date sentence.

The last instant that a serial holds is 9999-12-31 23:59:59.999 (serial 2958465.9999999884). A timestamp later in that last millisecond, up to `9999-12-31T23:59:59.999999`, is written as that instant, because its own serial would round into year 10000. The [rounding note](#excel-timestamp-precision) counts it and says so.

### Excel timestamp precision

`.xlsx` stores a timestamp as a double-precision date serial, which holds fewer microseconds the further the date is from 1900. Near 9999, neighboring doubles are about 40 microseconds apart, so `9999-01-01T00:00:00.000001` and `9999-01-01T00:00:00.000002` are written as the same cell.

The conversion succeeds and adds a note of the kind `timestampPrecision`. It names each affected column and counts the cells whose serial does not read back to the same microsecond.

- Whole days and contemporary microseconds add no note.
- A whole second adds no note only when the reader will snap its column. That happens when every timestamp in the column is a stored whole millisecond.
- Beside any value that is not a stored whole millisecond, a whole second whose serial reads back off is counted too, such as `07:20:07` as `07:20:06.999998`.

This limit is in the written serial. It is separate from the rule by which the reader takes serials stored with 15 or 16 digits as whole milliseconds; see [Columns read to the millisecond](spreadsheets.md#columns-read-to-the-millisecond). CSV, JSON, JSONL, Parquet and Arrow IPC keep every microsecond.

### NaN and infinite floats

SpreadsheetML has no number for NaN or infinity. Iqleb writes a NaN, `inf` or `-inf` float as an empty cell, so the rest of the column stays numeric. The cell reads back as null, like an Excel error cell such as `#NUM!`; see [Spreadsheets](spreadsheets.md). The text cells `NAN`, `INF` and `-INF`, which the XLSX library would write, would turn the whole column into text on read-back.

The conversion succeeds and adds a note of the kind `nonFiniteEmptied` that names each affected column and counts its non-finite cells. The desktop app shows it as its own notice, separate from the `typeNormalized` "changed type" notice.

- Finite values, `-0.0` and subnormal numbers add no note.
- A row whose every cell is empty keeps the empty-string formula that [Spreadsheets](spreadsheets.md) describes for blank rows.
- Floats inside nested columns are written as JSON text, where a NaN or infinity becomes a string. This adds a separate `nonFiniteAsText` note that counts those nested cells for each top-level column; see [JSON](json.md).
- CSV, JSON and JSONL write `NaN`, `inf` and `-inf`. Parquet and Arrow IPC keep them as floats.

### Columns listed in a note

The text of the `decimalPrecision`, `timestampPrecision` and `nonFiniteEmptied` notes lists the first 12 columns, each name cut to 40 characters, and counts the rest (`and N more`). The structured detail of the note keeps every column: `columns` carries the names and `count` the total number of cells.

### Empty column names

A column whose name is the empty string gets a single space as its header cell in `.xlsx`, so row 1 is never empty. The workbook reads back with every data row, and the column is named `column_N`, as for any blank header.

The reader would skip an empty header cell as a leading empty row. In a table of one column, that would make the first value the header.

### Column widths

The `.xlsx` writer sets a width for every column, because a spreadsheet shows `###` for a date or number that does not fit and shows `1E+12` for a long integer.

The width of a column is its widest content in characters plus 2 for padding. It is never below the default of Excel (9.140625, 64 pixels) and never above 60. The content is the header and the following:

| Column type | Characters |
|---|---|
| Date | 10 (`yyyy-mm-dd`) |
| Timestamp | 19 (`yyyy-mm-dd hh:mm:ss`; the format shows no fractional seconds) |
| Integer or float | 20. The longest int64 or uint64 is 20 characters, and a float shows up to 15 significant digits plus sign and point |
| Boolean | 5 |
| Any other | The longest of the first 1,024 values of the first batch |

- The pass over text values reads no more data than the first batch, so the writer keeps its constant memory.
- An East Asian wide character or an emoji counts as 2, and a combining mark or control character as 0.
- A value or header wider than the cap is clipped by the spreadsheet where the next cell is not empty. The cap exists because one huge text value must not make a column of 255 characters.
- Cells, styles and number formats are not changed by the widths.

Each width other than the default is stored with 0.7109375 added for the cell padding of Excel. The default of 9.140625 is the stored width itself:

| Column | Stored width |
|---|---|
| The default | 9.140625 |
| 8 characters | 10.7109375 |
| A 20-character integer column | 22.7109375 |
| At the cap | 60.7109375 |

Widths depend only on the schema, the header and the first batch, so the output stays deterministic and independent of `--jobs`. Equal adjacent widths share one `<col>` range, so a sheet of 16,384 columns writes one element when they match.

### Document properties

Converting the same input with the same options gives byte-identical `.xlsx` output whenever it runs. Iqleb is offline and reads no clock for the workbook, and no option or environment variable sets another time.

| Part | Content |
|---|---|
| `docProps/core.xml` | `dcterms:created` and `dcterms:modified` are `1980-01-01T00:00:00Z`, the same date as every entry in the package. `dc:creator` and `cp:lastModifiedBy` are empty, so no user or host name is written |
| `docProps/app.xml` | `<Application>Iqleb</Application>`, the same string that the DOCX writer writes, and no `AppVersion` |
| ZIP header of every part | Names Unix as the host system, whichever system wrote the file, so the operating system does not change those headers |

The defaults of the XLSX library, `Microsoft Excel` and `12.0000`, would claim that Excel 2007 made the workbook. The writer therefore renames the application after the library has saved the workbook, and copies the content of every other part of the package unchanged.

The properties of an `.ods` file are under [ODS package](#ods-package).

### Large Excel sheets (ZIP64)

A worksheet part over 4 GiB (about 150 million populated cells) needs ZIP64 entries, which the ZIP container cannot add after the fact. A table such as 1,000 columns x 300,000 rows converts.

The `.xlsx` writer bounds the sheet XML before it saves, at 128 bytes per cell of rows x columns plus 8 bytes per byte of text. When that bound reaches 4,294,967,295 bytes, one byte less than 4 GiB, it allows ZIP64 entries while the library saves the package. Without that step, such a sheet would fail after minutes with the error of the ZIP library, `Large file option has not been set`.

The finished workbook depends on the real size of each part, not on the bound:

- Only a part that reaches 4,294,967,295 bytes gets a ZIP64 entry, which adds a field of 20 bytes to its header. Such a workbook needs a reader that supports ZIP64, as Excel, LibreOffice and Iqleb's own reader do.
- A part below that size has a plain entry, even when the bound is above the threshold.

See [Writing a sheet past 4 GiB](../../../engineering/large-files/3-workbook-cell-ceiling.md#writing-a-sheet-past-4-gib) for the design.

## Text to Excel value fidelity

This section shows what a cell of a CSV, TSV or other delimited text file becomes in `.xlsx` output, read back with the calamine library. Each outcome is one of these:

- kept as the exact text, in some cases with a note;
- a typed cell of equal value;
- a typed cell with a note that names the column and counts the cells;
- an empty cell, for empty text and null;
- a refusal.

| Source text | `.xlsx` cell | Outcome |
| --- | --- | --- |
| `00123`, `"00456"`, `007` | text `00123`, `00456`, `007` | Kept as text: a zero-padded code is not a number |
| `12345678901234567890`, `9223372036854775808` | text | Kept as text: past int64 |
| `4111111111111111`, `1234567890123456` | text | Kept as text with a `numbersAsText` note |
| `9007199254740993` | text | Kept as text with a `numbersAsText` note |
| `1E5`, `2e3` | text | A column of codes is kept as text with a `numbersAsText` note |
| `0.1`, `1.10` | number `0.1`, `1.1` | Typed, equal value |
| `123456789.123456789` | number `123456789.12345679` | Typed with a `decimalPrecision` note |
| `"1,5"`, `"1,234.5"`, `"12,000"` | text | Kept as text: a comma is not read as a decimal or thousands separator |
| `MAR1`, `1-2`, `03/04/2025`, `13/04/2025`, `04/13/2025`, `03/04/25` | text | Kept as text: only ISO dates are dates, so day and month order and two-digit years are never guessed |
| `10:11:12`, `23:59` | text | Kept as text: a time of day alone is not a timestamp |
| `2025-03-04`, `2025-03-04 10:11:12`, `2025-03-04T10:11:12.5` | date or date-time cell | Typed, same instant (sub-microsecond limits under [Excel timestamp precision](#excel-timestamp-precision)) |
| `1899-12-31`, `1850-01-01` | none | Refused with `excel-date-out-of-range`, naming the column and value |
| `=1+1`, `+1`, `@SUM(A1)`, `-x` | text, no formula | Kept as text; see cells that start like formulas in [delimited text](delimited.md) |
| `true`, `FALSE`, `True` | boolean | Typed, equal value, spelling changed |
| `yes`, `no`, `Y`, `1` in a text column | text | Kept as text: not a boolean |
| `""` and an empty cell | empty cell | Empty text and null both become an empty cell |
| a cell of 32,767 characters | text | Kept as text |
| a cell of 32,768 characters | none | Refused with `excel-cell-length`; see [Cell length limit](#cell-length-limit) |

With `--all-strings`, which is "Read every column as text" in the desktop app, every non-empty cell in every row of this table is written as a text cell that holds the exact source text. This includes `1E5`, `TRUE`, `9007199254740993`, the dates before 1900 and `2025-03-04T10:11:12.123456`. An empty cell stays empty.

## ODS workbooks

`--to ods` writes the one table being converted as one sheet, `Sheet1`, of a data-only OpenDocument spreadsheet: a bold header row, then the data rows.

- It writes values, never formulas, macros, charts or the styling of an input workbook. It is not a complete round trip of a workbook.
- Each sheet of a workbook is converted to its own file (`--sheet all`). Iqleb does not write the sheets of a workbook to one combined `.ods` file.
- An `.ods` input cannot target `.ods`.

### ODS cell types

| Source value | `.ods` cell |
|---|---|
| Integer or float | `float` cell. A whole number of more than 15 digits is a text cell; see [Long numbers and codes as text](#long-numbers-and-codes-as-text) |
| Boolean | `boolean` cell, with the `TRUE` or `FALSE` display text that pandas reads |
| Date | `date` cell (`office:date-value="2024-02-29"`) |
| Timestamp | `date` cell with the full time of day to the microsecond (`2024-02-29T12:34:56.123456`), so no timestamp precision is lost, unlike in `.xlsx` |
| Text | `string` cell |
| Decimal column from Parquet, ORC, Arrow IPC or Avro | Text, so its digits are exact |
| Nested value | Flattened as for `.xlsx` |
| Null | A cell with no value type (`<table:table-cell/>`), with runs of them collapsed by `table:number-columns-repeated` |
| Empty string | `string` cell with an empty paragraph |
| NaN or infinite float | A null cell, noted as `nonFiniteEmptied`, because an ODS number cannot hold it |

### ODS nulls and empty rows

The file tells a null and an empty string apart, so no `emptyStringsAsNull` note is raised. Iqleb's own reader and most others read both as an empty cell.

ODS readers, Iqleb's included, drop trailing rows that hold no content. A row in which every value is null is therefore written with an empty-text cell in its first column. It reads back as an empty cell, and the table keeps its row count.

### ODS text and column names

These characters are written as markup in text cells and in column names:

| Character | Written as |
|---|---|
| Tab | `text:tab` |
| Line feed | `text:line-break` |
| Runs of spaces, including leading and trailing ones | `text:s` |
| Carriage return | The character reference `&#13;`, because XML parsers turn a literal one into a line feed |

A lone CR, CRLF, LFCR and a CR at either edge of a cell all read back as written. Column names that differ only by line break style (`x\ny`, `x\ry`, `x\r\ny`) stay distinct and read back as written.

A character that XML cannot hold refuses the conversion, and the message names the code point. These are the control characters below U+0020 other than tab, line feed and carriage return, and also U+FFFE and U+FFFF.

### ODS date range

Timestamps and dates must fall in years 0001 to 9999. A value outside is refused with `write-failed`, which names the column and the value as `.xlsx` output does: a year above 9999 or below 0001 is printed without a leading `+`. The message advises Parquet or Arrow IPC, because CSV, TSV, JSON and JSONL refuse such a value with `temporal-out-of-range`; see [delimited text](delimited.md).

The file stores the exact value, but some programs show another one. LibreOffice displays some dates before the year 1600 a few days off the stored value. LibreOffice and pandas show timestamps truncated to the second.

### ODS content size limit

The writer stops when the `content.xml` of the table would pass the ceiling that Iqleb's reader uses. That ceiling is half of the [memory budget](parquet-arrow.md#conversion-memory). Unless `IQLEB_MEMORY_BUDGET_MB` sets it, the budget is a quarter of the memory available when the write starts, which makes the ceiling an eighth of that memory. The ceiling is never below 64 MiB and at most 4 GiB.

- A CSV of 100,000 rows of 10 columns (7 MB, about 70 MB of `content.xml`) writes on a machine with about 0.6 GiB available or more.
- The smallest possible row is about 100 bytes, which puts the bound near 650,000 rows of a single numeric column at the 64 MiB floor.

A table that would pass the ceiling fails with `write-failed`, and the message names the ceiling, as `64.0 MiB` on a machine at the floor. Converting the table to CSV, JSONL or Parquet has no such bound.

The reader samples its budget again when it reads. A table written near the ceiling can therefore be refused by `convert` or `inspect` later, or on a machine with less available memory, which the writer does not know. The writer adds no note about this and has no lower ceiling of its own. Either would refuse or flag a file that most machines read without trouble, and the refusal on the small machine already names the ceiling in force and the budget that raises it.

For example, a file whose `content.xml` is above 64 MiB writes with a large budget. With `IQLEB_MEMORY_BUDGET_MB=128`, `convert` and `inspect` refuse that file as `needs-memory` and name `64.0 MiB`. A budget of 64 is refused earlier, by the conversion admission check.

### ODS package

The package is a ZIP with these parts:

| Part | Content |
|---|---|
| `mimetype` | First in the package, stored uncompressed |
| `content.xml` | The table, streamed one batch at a time, so memory does not grow with the row count |
| `styles.xml` | Carries `office:version="1.3"` |
| `meta.xml` | Only the fixed creation date `1980-01-01T00:00:00`, and no generator or application name |
| `META-INF/manifest.xml` | Carries `manifest:version="1.3"` on its root and on the `/` entry, as LibreOffice writes it |

`content.xml` and `meta.xml` also carry `office:version="1.3"`. Because the creation date is fixed, the same input gives the same bytes on every run.

## Failed and interrupted writes

### ODS staging

The `.ods` package is staged beside the destination and replaces it only when complete. A refusal, an I/O failure or a cancellation leaves an existing destination and the source untouched.

### Excel staging

An `.xlsx` conversion stages data in two places:

- Its rows are staged in the temporary folder. A write that fails there names that folder, as the other staged conversions do, and still gives the text of the operating system. See the temporary folder rule in the [CLI reference](../../cli.md#target-selection---to).
- The finished package is staged once more, in a hidden `.iqleb-tmp` file in the folder of the destination, before it is copied into the staged output. While the conversion runs, the destination folder needs free space of about twice the size of the compressed workbook. A full disk there is reported as a failed write to the destination.

A killed run (`SIGKILL`, a crash or a power loss) leaves that hidden file, as it leaves the staged output. The sweep that the desktop app makes of each folder reclaims both. The command line has no sweep, so a killed `iqleb` leaves them until they are deleted by hand.

### Full disk on write

These rules apply to every output format, not only to workbooks. A write fails when the destination is full, over its quota or size limit, on a read-only file system, unwritable or hit by an input/output error. The causes of the operating system are `ENOSPC`, `EDQUOT`, `EFBIG`, `EROFS`, `EACCES` and `EIO`.

Such a write is refused with `write-failed` and the text of the system itself: `Failed while writing 'out.xlsx': No space left on device (os error 28)`.

- The wording is identical for `.xlsx`, `.ods`, `.csv`, `.tsv`, `.psv`, `.jsonl`, `.json`, Parquet, Arrow IPC, `.png`, `.tiff`, `.bmp`, `.webp`, `.gif`, `.jpeg`, `.pdf` and standard output.
- The message has no `Csv error:`, `Io error:`, `External:` or image-format (`PNG:`, `TIFF:`, ...) prefix, and no Rust `Os { code: ... }` dump.
- An `.xlsx` or `.ods` save that fails stops writing at the first error, so the `ZipWriter::drop` line of the ZIP library is never printed. The partial output is removed and an existing destination is preserved.
- A Markdown or PDF to `.docx` conversion whose temporary folder is full also fails with `write-failed`. It names the temporary folder and advises `TMPDIR`, with no `ZipWriter::drop` line and no leftover output.

## Implementation

The `.xlsx` writer is in `core/src/write/xlsx.rs` and the `.ods` writer in `core/src/write/ods.rs`.

The checkbox "Read every column as text" of the desktop app sends the same option as `--all-strings`: `allStrings` in the dialect that the app passes to the conversion becomes `CsvOptions.all_strings`.

## Tests and fixtures

- `core/tests/xlsx_value_fidelity.rs` pins every row of the table under [Text to Excel value fidelity](#text-to-excel-value-fidelity).
- `core/tests/ods_write_portability.rs` pins the example under [ODS content size limit](#ods-content-size-limit): a CSV whose `content.xml` is above 64 MiB writes with a large budget, and `convert` and `inspect` on that file with `IQLEB_MEMORY_BUDGET_MB=128` refuse it.
