# Stata and SAS

This page describes how Iqleb reads Stata data files (`.dta`) and SAS transport files (`.xpt`): the column types, missing values, labels, limits and refusals. Both formats are input only, and every tabular output accepts them.

## Stata data files

Iqleb reads Stata `.dta` files of releases 113 to 119 (Stata 8 to 18), little-endian and big-endian. The reader is Iqleb's own, written from StataCorp's published file-format description, and it adds no dependency.

A file has one dataset, so `--sheet` and `--table` do not apply.

The reader never edits, relabels or recomputes data. Each column keeps the values the file stores. What the file says about them is carried beside the data and reported.

### Type mapping

| Stata storage type | Display format | Column | Notes |
|---|---|---|---|
| `byte`, `int`, `long` | any other | `int64` | The declared width is kept as column metadata `iqleb.stata.storage_type`. |
| `float` | any other | `float64` | The shortest decimal that round-trips the stored 32-bit value, so `0.1` stays `0.1`, as Stata and pandas export it. |
| `double` | any other | `float64` | Exact. |
| `byte`, `int`, `long`, `float`, `double` | `%td`, `%d` and their variants | `date32` | Days since 1960-01-01. A `float` or `double` that holds a fractional day, or a day outside the 32-bit range, is refused as `invalid-data`, naming the column. |
| any numeric | `%tc` and its variants | naive microsecond timestamp | The exact stored count of milliseconds since 1960-01-01 00:00:00, without a zone. Missing values stay null. A fraction of a millisecond is refused as `invalid-data`, naming the column. |
| `double` | `%tC` | `float64` | Left as the stored number. Converting leap-second time needs a leap-second table, which the file does not carry. |
| any numeric | `%tw`, `%tm`, `%tq`, `%th`, `%ty` | as the storage type | Left as stored numbers. The display format is kept as column metadata. |
| `str1` to `str2045` | | `string` | The text up to the first NUL byte. An empty string stays an empty string, because Stata has no string missing value to carry as null. |
| `strL` | | `string` | See [Long strings](#long-strings). |

#### Long strings

The text of a `strL` cell is read from the file's long-string section:

- An entry of the text type (130) ends at its first NUL byte.
- An entry of the binary type (129) is read whole. It is read as text when it is valid text without a NUL byte, because some programs mark all their text as binary. Otherwise it is written as `base64:<payload>`, so every byte is kept.
- In a file with bytes written as `base64:<payload>`, a long string that starts with `base64:` or `text:` gains one `text:` prefix.
- A pointer with no entry, or a section that overruns the file, is refused as `invalid-data`.

### Text encoding

| Releases | Encoding | A cell that is refused, naming the column and row |
|---|---|---|
| 118 and 119 | UTF-8 | Invalid UTF-8 |
| 113 to 117 | Windows-1252 | A byte that Windows-1252 leaves undefined (`0x81`, `0x8d`, `0x8f`, `0x90`, `0x9d`) |

Releases 113 to 117 do not declare an encoding. Their text is read as Windows-1252, which is what Stata for Windows wrote.

The Stata reader decodes no other single-byte code page, such as Windows-1256, and takes no `--input-encoding`. Text that a release 113 to 117 file holds in another code page is decoded as Windows-1252 too, so its characters come out wrong unless an undefined byte makes the file refused.

A long string of the binary type is not refused for such bytes: it is written as `base64:<payload>` (see [Long strings](#long-strings)).

A column name, display format, value-label name or variable label that is not valid text is refused by what it is, for example `a column name is not valid text`, without a row.

### Missing values

A Stata missing value (`.` and `.a` to `.z`, in every numeric type) is read as null. The conversion reports how many cells of each kind it read, for example `missing values read as null: . 5, .a 4, .z 2`, or `no missing values`.

`inspect` reads only the start of a file and says that the counts are reported when the file is converted.

### Labels

The data label of the file is not read.

A variable label and a value-label table are kept as column metadata, in Arrow IPC and Parquet output. They are never applied to the data: a labeled column holds its codes.

| Metadata key | Content |
|---|---|
| `iqleb.stata.variable_label` | The variable label |
| `iqleb.stata.value_labels` | A JSON object from each code to its label. The label of an extended missing value is keyed by its name, such as `".a"` |
| `iqleb.stata.display_format` | The display format |
| `iqleb.stata.storage_type` | The storage type |

A conversion adds one `statisticalFileReport` note that gives the release, the shape of the file, and how many columns carry each kind of label. That note is not a loss, so `--fail-on-loss` accepts it.

No other output has a place for labels. A conversion to one of them also adds a `labelsLeftOut` note with the columns that carry a label. That note is a loss: `--fail-on-loss` refuses the conversion and writes no file.

- A file without labels gives no `labelsLeftOut` note.
- Converting on from a Parquet or Arrow IPC file that holds the labels gives the `labelsLeftOut` note too.

### Limits

| Limit | Value |
|---|---|
| Variables | 120,000 |
| Row | 16 MiB |
| Value-label entries | 1,000,000 |
| Long strings | 1,000,000 |
| One long string | 64 MiB |
| One section | 256 MiB; a larger one is refused as `needs-memory` |

Rows are read in batches of at most 8 MiB. These are charged to the memory budget of the conversion ([conversion memory](parquet-arrow.md#conversion-memory)):

- each batch and the long-string index;
- the long strings that the cells of a batch resolve to. A batch whose long strings do not fit is refused as `needs-memory`;
- the value labels, which are refused as `needs-memory` when they do not fit.

Many cells can point to the same long string. Iqleb adds up the long strings that cells resolve to across the conversion. The conversion is refused with `decompression-bomb` once the total passes the larger of 1 GiB and 500 times the size of the file on disk, before that string is read.

The sentence and the `expanded` field of the refusal state the limit, the size of the file and how many times larger the copied text is: `more than 1.0 GiB of cell text copied from repeated long strings, 2048 times the size of this 512.0 KiB file`. The XLSX reader applies the same ceiling to text copied from repeated shared strings; see [Text copied from shared strings](workbook-limits.md#text-copied-from-shared-strings).

### Refusals

- A file that does not start like a Stata file, or a release before 113, is refused as `invalid-data`, naming the problem.
- A file whose header declares more data than the file holds, or that ends inside a section, is refused as truncated. Every declared size is checked against the length of the file before anything is allocated.
- A file with no variables is refused as `empty-input`. A file with variables and no rows is not refused: it converts to the column names and types alone.

Stata files are never encrypted and have no compression, so neither is read nor refused.

#### The section map

In releases 117 to 119 the sections are consecutive and the section map names where each one starts. The map is therefore redundant, and the reader checks it. The length from one map offset to the next must equal the tags plus the size that the header implies for that section:

- For types, names, formats, value-label names and variable labels, the size is the variable count times the width of an entry.
- For the data section, the size is the row count times the row width that the storage types give.

A flipped bit in the variable count, the row count or a storage type code changes one side and not the other. The file is then refused instead of converting with fewer columns, fewer rows or a different value. The refusal says that the file is truncated when the declared data would pass the end of the data section in the map. Any other mismatch is refused as damaged (`the section map is damaged`).

Stata and the pandas and ReadStat writers place each map offset from the position they actually wrote, so a valid file is exact. The sort list, the characteristics and the long-string section vary in length and are not checked against the header.

In releases 113 to 115 the bytes after the data are the value-label tables. The reader walks them to the end of the file and refuses the file as damaged if they do not end exactly there, so there is no separate length check.

### Stata tests and fixtures

- `core/fuzz/fuzz_targets/stata_read.rs` fuzzes the whole read path.
- The fixtures under `core/tests/fixtures/stata/` were written by pandas' independent `DataFrame.to_stata` for releases 114, 117, 118 and 119, in both byte orders. `generate.py` rebuilds them and their expected CSV.
- Releases 113 and 115, extended missing values and label tables are built byte by byte in `core/tests/stata/`.
- No file written by Stata itself has been tested, because no Stata installation was available.

## SAS transport files (.xpt)

Iqleb reads SAS transport files in format version 5, the format that the SAS XPORT engine and FDA submissions use. The reader is Iqleb's own and adds no dependency. `.sas7bdat` and `PROC CPORT` files are not read.

Every `.xpt` route is beta ([Beta routes](../../beta-routes.md#xpt-to-parquet)). The record layout was checked against SAS's technical note TS-140 on 2026-10-27. No patent or usage statement for the format is confirmed from a primary source, and the routes are beta for that reason. They leave beta after the primary-source check, which is open and due before v0.1.0, and when they meet the [graduation checklist](../../beta-routes.md#graduating-a-route-to-stable). If a primary source contradicts the implementation, the routes are fixed first or become unsupported.

### Members

A transport library holds one or more data sets, called members. Each member is a table, and the member name is the table name. You choose a member as you [choose a SQLite table](sqlite.md#choosing-a-table):

| Option | Result |
|---|---|
| none | The first member. A file with other members gives the [`sheetChosen`](../../notes.md) note, which `--fail-on-loss` refuses |
| `--table NAME` or `--table N` | That member; N counts from 0 |
| `--list-tables` | The list of members |
| `--table all` | One output per member |

Locating the members reads the whole file once. A run that converts many members of one file makes the list of members once.

### SAS type mapping

| Transport variable | Declared SAS format | Column | Notes |
|---|---|---|---|
| numeric, 2 to 8 bytes | any other | `float64` | An IBM 360 floating-point value, converted exactly. A fraction wider than 53 significant bits, which no IEEE double can hold, is rounded to the nearest double. A shortened number is zero-extended first. |
| numeric | a date format | `date32` | Days since 1960-01-01. A fractional day, or one outside the 32-bit range, is refused as `invalid-data`, naming the column. |
| numeric | a datetime format | naive microsecond timestamp | Seconds since 1960-01-01 00:00:00, without a zone, rounded to the microsecond. |
| numeric | any other, such as `TIME`, `HHMM`, `E8601TM`, `BEST` or a format that writes only part of a date (`MMYY`, `YEAR`) | `float64` | Left as the stored number (a time stays its seconds since midnight). The format is kept as column metadata. |
| character | | `string` | The text without its trailing blanks. An empty string stays an empty string: it is not null. |

These are the formats that Iqleb reads as a date or a datetime:

- Dates: `DATE`, `DDMMYY`, `MMDDYY`, `YYMMDD`, `MONYY`, `WORDDATE`, `WORDDATX`, `WEEKDATE`, `WEEKDATX`, `EURDFDE`, `E8601DA`, `B8601DA` and `IS8601DA`. `DDMMYY`, `MMDDYY` and `YYMMDD` can also end with the letter `B`, `C`, `D`, `N`, `P` or `S`, which only picks the separator, as in `YYMMDDN`.
- Datetimes: `DATETIME`, `DATEAMPM`, `MDYAMPM`, `E8601DT`, `B8601DT` and `IS8601DT`.

Format names are compared in upper case. The width and decimals that the file declares are not part of the name.

The lists come from the format descriptions in SAS's *Formats by Category* (SAS Language Reference). A format is read as a date or a datetime only when SAS documents it as writing that kind of value in full. These formats stay numbers:

- formats that take a datetime and write only its date (`DTDATE`, `E8601DN`, `IS8601DN`);
- formats that write a time zone (`E8601DZ`, `E8601LZ`);
- formats that write a time or a datetime (`TIMEAMPM`, `TOD`);
- formats that write only a part of a date.

#### SAS time values

`TIME`, `HHMM`, `E8601TM` and `B8601TM` columns stay `float64` seconds, with the format kept as metadata. They do not become a time-of-day type, for two reasons:

- A SAS time is not limited to one day: a duration of 100 hours is legal. Mapping these formats to Arrow `Time64` would need a rule for values outside 0 to 86,400 seconds that either loses the value or refuses a valid file.
- A new column type would reach every writer and `inspect` without changing what a converted file holds.

A Parquet or Arrow IPC input that holds a `Time32` or `Time64` column is a separate case. The reader renders it as clock text and `inspect` reports `string`. A value outside one day is refused as `temporal-out-of-range`. `core/tests/temporal_rendering/time_columns_every_output.rs` pins this for every tabular output.

### SAS text encoding

Character data in a transport file records no encoding. The NAMESTR record has a language field but no character set, so Iqleb guesses nothing.

- Without `--input-encoding`, ASCII is read. A byte above `0x7f` in a column name, label, format or value is refused as `invalid-data`, and the message names the option. For a value it also names the column and row; for the others it says which of the three holds the byte.
- `--input-encoding` names the encoding of the whole file: `utf-8`, `windows-1252` or any single-byte code page that the option lists, as for dBase tables. A byte that the encoding does not define is refused, never replaced. For a value, the message names its column and row.
- UTF-16, `gbk` and `big5` are refused.
- Latin-1 is not accepted as an alias of Windows-1252.
- The member name (eight bytes, also shown by `--list-tables`) is always ASCII. A member name with a byte above `0x7f` is refused whatever the option says.

Output text is always UTF-8.

### SAS missing values

A numeric cell is a SAS missing value (`.`, `._`, `.A` to `.Z`) when its first byte is `.`, `_` or `A` to `Z` and its other bytes are all zero. It is read as null. The conversion reports how many cells of each kind it read, for example `missing values read as null: . 5, .A 2`, or `no missing values`.

`inspect` reads only the start of a file and says that the counts are reported when the file is converted.

### SAS labels

The label of the data set is not read.

A variable label and a display format are kept as column metadata, in Arrow IPC and Parquet output, and are never applied to the data.

| Metadata key | Content |
|---|---|
| `iqleb.sas.variable_label` | The variable label; present only when the label is not empty |
| `iqleb.sas.display_format` | The format as SAS writes it, for example `DATE9.` or `8.2`; empty when the file declares none |
| `iqleb.sas.storage_type` | `numeric(8)` or `character(12)`, for example |

A conversion adds one `statisticalFileReport` note that gives the member, the shape of the table and how many columns carry a label and a format. That note is not a loss, so `--fail-on-loss` accepts it.

Every other output leaves the variable labels out and adds the `labelsLeftOut` note described in [Labels](#labels), which is a loss. A display format without a label gives no `labelsLeftOut` note.

### Row count

Version 5 does not record how many observations a member holds. The data is a plain run of fixed-size observations, padded with blanks to a multiple of 80 bytes. The next member starts at the first 80-byte record that is a member header.

The row count is the smallest count whose data ends within the final padding, which is fewer than 80 bytes. A trailing run of observations that are entirely blank is therefore read as padding when it fits in those 79 bytes. Only a table of character columns can have such observations.

### SAS refusals and limits

A file is refused as `invalid-data` when it does not start with the library header. These cases are refused by name:

- transport version 8 (`LIBV8`);
- a `PROC CPORT` file;
- a member declared with 136-byte records, which is the VAX/VMS layout;
- text outside ASCII when no `--input-encoding` is given.

Other refusals depend on the structure of the file:

- A member that is not a data set is refused as damaged (`the member header is damaged`).
- A file that ends inside a header or an 80-byte record, or inside the data its headers declare, is refused as truncated. Every declared size is checked against the length of the file before anything is allocated.
- Data that is not a whole number of observations is refused as damaged.
- A member with no variables, or a file with no members, is refused as `empty-input`. A member with variables and no rows is not refused: it converts to the column names and types alone.

| Limit | Value |
|---|---|
| Variables per member | 9,999 (the header has four digits) |
| Observation | 16 MiB |
| Members | 10,000 |
| One section | 256 MiB; a larger one is refused as `needs-memory` |

Rows are read in batches of at most 8 MiB, and each batch is charged to the memory budget of the conversion.

#### VAX/VMS members

TS-140 says that VAX/VMS writes 136-byte NAMESTR records, and that its floats are in neither the IBM nor the IEEE representation. Reading them needs a third float decoder as well as a second NAMESTR layout. No independent writer produces such a file, so nothing could check either against a real one.

Iqleb therefore refuses these members by name. Support would need a real VAX/VMS file and a primary description of its float format. `vax_namestr_records_are_refused_by_name` in `core/tests/xpt/refusals.rs` pins the refusal.

#### Transport version 8

The version 8 layout (`LIBV8`, `MEMBV8`, `NAMSTV8`, `LABELV8`/`LABELV9`, 32-character names, long labels) is described by SAS's TS-140-2, which has not been read for Iqleb. The layout is therefore not confirmed, and version 8 is refused.

ReadStat's is the only other implementation reachable offline; pandas' `read_sas` does not read version 8. A reader built on a single implementation would rest on a layout that nothing independent confirms, so Iqleb has none. Support would need TS-140-2 or a second independent implementation, and fixtures from an independent writer.

### Sources of the record layout

The record layout is SAS's *Record Layout of a SAS Version 5 or 6 Data Set in SAS Transport (XPORT) Format* (technical note TS-140, last update October 2021). The reader also draws on two independent implementations that cite it, pandas' `sas_xport.py` and ReadStat's `readstat_xport_read.c`, and it was checked against files written by ReadStat.

On 2026-10-27 every layout fact in the reader was checked against TS-140 itself, and none contradicted it:

- the record texts of the library, member, descriptor, NAMESTR and observation headers, and their 80-byte blank padding;
- the size field of the member header (`0140`, or `0136` on VAX/VMS) and the variable count at offset 54 of the NAMESTR header;
- the 140-byte NAMESTR fields, streamed in 80-byte records: type at 0, length at 4, name at 8, label at 16, format name at 56, format length at 64 and decimals at 66. The remaining fields are not read;
- numeric lengths of 2 to 8 bytes: an IBM double truncated, so zero-extended on reading;
- blank padding after the last observation, with no trailer record;
- the missing-value tags: `.` is `0x2E`, `_` is `0x5F`, `A` to `Z` are `0x41` to `0x5A`, and every other byte is `0x00`;
- the IBM float: a sign bit, a 7-bit exponent in excess 64, and a 56-bit fraction with the radix point left of the first hex digit.

The reader places each column by the running sum of the declared lengths. It does not read the NAMESTR position field (`npos`), which TS-140 describes as the position of the value in the observation.

A layout fact that TS-140 does not settle is refused by name instead of guessed; see [SAS refusals and limits](#sas-refusals-and-limits).

### SAS tests and fixtures

- `core/fuzz/fuzz_targets/xpt_read.rs` fuzzes the whole read path.
- The fixtures under `core/tests/fixtures/xpt/` were written by ReadStat through `pyreadstat` 1.3.7 (development only), for version 5, and for version 8 to test the refusal. `generate.py` rebuilds them, their expected CSV and the fuzz seeds.
- The `read_sas` function of pandas 3.1.0 agrees with the first six rows of the numbers fixture. Only those rows are compared, because it undercounts the last row and misreads a zero.
- Several members, IBM float edge cases, shortened numbers, every missing kind and damaged headers are built byte by byte in `core/tests/xpt/`.
- No file written by SAS itself has been tested.
