# Parquet and Arrow IPC

This page describes how Iqleb reads and writes Parquet and Arrow IPC (Feather) files: the type each column becomes, the notes a conversion adds, the statistics `inspect` reports, and the memory a conversion may use. The type policy also covers Avro, and the statistics and memory sections cover the other tabular formats where they say so. ORC has a page of its own: [ORC](orc.md). Size limits, damaged files and refusals are in [Parquet and Arrow IPC limits](parquet-arrow-limits.md).

## Column types and fidelity

### Column type policy

The Parquet, Arrow IPC and Avro readers map every source column to one of the engine's types before the destination is known. The mapping is the same for every destination, so a Parquet or Arrow IPC output gets the projection that text formats need. This is deliberate: timestamps use a naive-UTC microsecond representation, and decimal digits stay exact as text. Iqleb does not carry decimal, time-of-day or time-zone types through to Parquet or Arrow IPC output.

This mapping is provisional: it may change in a later 0.x release. In v0.1.0 a decimal column is text in Parquet and Arrow IPC output, so a typed reader has to cast it before it can calculate, for example to sum the column. The reasons for writing these types as text are in the [decision record](../../../architecture/decisions/typed-output-preservation.md).

| Source column | Written as | Value change |
|---|---|---|
| `decimal32(p, s)`, `decimal64(p, s)`, `decimal128(p, s)`, `decimal256(p, s)`; Avro `decimal` | Text; numeric cells in `.xlsx` | None; the exact digits, as `12.50`. See [Decimals](#decimals) |
| `time32`, `time64`; Avro `time-millis`, `time-micros` | Text | None; `09:00:00`. See [Times of day](#times-of-day) |
| `duration`, `interval`; Avro `duration` | ISO 8601 duration text | None. See [Durations and intervals](#durations-and-intervals) |
| `timestamp` with a time zone, any unit; Avro `timestamp-millis`, `-micros`, `-nanos` | Naive microsecond timestamp | The zone is dropped and the value is the UTC instant, so `1970-01-01 00:00-05:00` becomes `1970-01-01T05:00`. A Parquet `isAdjustedToUTC=true` column is written with `isAdjustedToUTC=false` |
| `timestamp[ns]`; Avro `timestamp-nanos`, `local-timestamp-nanos` | Naive microsecond timestamp | Digits below a microsecond are truncated toward zero, not floored. `-1` ns becomes `1970-01-01T00:00:00`, and a pre-1970 value moves toward 1970 by less than a microsecond |
| `float16`, `float32`; Avro `float` | `float64` | Exact in binary, so text outputs print the widened value, such as `0.10000000149011612` for a `float32` holding `0.1` |
| A Parquet `VARIANT` group | A `struct` of the stored `metadata`, `value` and, when shredded, `typed_value` fields | The annotation is not interpreted. See [Variant, geometry and geography](#variant-geometry-and-geography) |
| A Parquet `GEOMETRY` or `GEOGRAPHY` byte array | `binary` holding well-known binary | The annotation is not interpreted. See [Variant, geometry and geography](#variant-geometry-and-geography) |
| An Arrow IPC field with `ARROW:extension:name` metadata, such as `arrow.parquet.variant` or `geoarrow.wkb`, at the top level or inside a struct, list or map | The storage type, unchanged | The extension is not interpreted. See [Arrow extension types](#arrow-extension-types) |
| `FixedSizeBinary(n)` in Parquet or Arrow IPC input, including a Parquet `UUID` | `binary` | The width and any logical type, such as `UUID`, are dropped; the bytes are exact |
| Avro `fixed(N)` | `FixedSizeBinary(N)` | None; the width is kept and no note is added. See [Avro logical types](#avro-logical-types) for `fixed(0)` |
| A Parquet or Arrow IPC list, struct or map with a decimal, time, duration or interval leaf; an Arrow IPC one with a dictionary leaf | JSON text | The structure and leaf types become one text value; see [nested fallback rendering](../../../engineering/nested-fallback-rendering.md). Some nested Parquet `INTERVAL` leaves are refused; see [Durations and intervals](#durations-and-intervals) |
| A Parquet list, struct or map with a dictionary-encoded leaf, such as a list of categoricals | The same list, struct or map, with `string` leaves | The values are the same, and no note is added. See [Dictionary leaves](#dictionary-leaves) |
| `fixed_size_list`, `large_list` | `list` | The fixed width and the 64-bit offsets are dropped, with no note; the items are exact |
| An Arrow IPC `list_view` or `large_list_view`, or a Parquet one recorded in the embedded Arrow schema, at the top level or inside a struct, list or map | `list` | No note. See [List views](#list-views) |
| An Avro array, map or record with a decimal, `time-millis`, `time-micros` or `duration` leaf | The same list, map or struct, with that leaf as `string` | The structure stays, so a Parquet or Arrow IPC output is `list<string>`, `map<string, string>`, or a struct with a `string` field. See [Avro nested columns](#avro-nested-columns) |

### Integers

The Parquet and Arrow IPC readers widen 8-, 16- and 32-bit integers, signed or unsigned, to `int64`.

A `uint64` column keeps its type and full range, up to 18446744073709551615, at the top level and inside nested columns:

- Parquet and Arrow output write it as `uint64`.
- CSV, TSV, PSV, delimited text, JSON and JSONL write its exact digits.
- `inspect` labels it `integer`.
- `.xlsx` output is subject to the limit on number precision described in [Writing spreadsheets](spreadsheet-output.md).

### Decimals

A decimal is written as the exact text of its digits. This covers the narrow `decimal32` and `decimal64` types of Arrow 18 and later (pyarrow 19, Arrow C++ 21), read from an Arrow IPC or Parquet file. They take the same path as the wider types, with the same form of note text, `decimal32(5, 2) -> text`, and the same output in every format. A `decimal32` or `decimal64` column is never widened to `decimal128` or kept as a decimal in a Parquet or Arrow IPC output, which hold it as `string`.

- A stored value with more digits than the declared precision keeps all of them, as pyarrow prints it: `12810` in `decimal128(3, 2)` is `128.10`, never `1.28`. This holds in the converted output, the `inspect` sample, and the `inspect` minimum and maximum.
- A negative scale writes the integer `unscaled × 10^-scale` in plain digits, so `-12` at scale -2 is `-1200`. Zero is `0`, never `000`.
- In `.xlsx`, the value is a number, with the format `0.00` for scale 2; see [Writing spreadsheets](spreadsheet-output.md).

The `typeNormalized` note lists a decimal column as `-> text` for CSV, TSV, PSV, delimited text, JSON, JSON Lines, Parquet, Arrow IPC and ODS output, and `--fail-on-loss` refuses those conversions. Only `.xlsx` adds no note for it.

The text column carries its scale as field metadata under `iqleb.decimal_scale`, which only the `.xlsx` writer reads.

### Times of day

The fraction of a time of day is the shortest of 0, 3, 6 or 9 digits that holds the value. `22:46:58.969`, `01:02:03.500`, `01:02:03.123456`, `01:02:03` and, for a nanosecond column, `01:01:01.000000005` are examples. The rule is the same in every input, in `convert` and `inspect`, at the top level and inside nested leaves.

### INT96 timestamps

A Parquet `INT96` timestamp, as Spark, Hive and Impala write it, is read to the microsecond. A date such as 0001-01-01 or 9999-12-31 therefore keeps its value, at the top level and inside nested columns.

A file that records the Arrow schema it was written from, as pyarrow does by default, is read in the time unit that schema gives the column.

Digits below the unit are cut, not rounded. When the file records no Arrow schema, this adds no note. A column that the recorded schema gives in nanoseconds adds the note of any other nanosecond timestamp: `ns -> us (truncated)` without a time zone, and `timestamp(ns) tz=<zone> -> naive us (UTC instants, truncated)` with one.

### Durations and intervals

Interval and duration values become ISO 8601 duration text. The rule is the same for a Parquet `INTERVAL`, an Avro `duration`, and an Arrow interval or duration.

| Value | Text |
|---|---|
| 1 year | `P1Y` |
| 1 month 2 days 3 seconds | `P1M2DT3S` |
| 3 months | `P3M` |
| 36 hours | `PT36H` |
| Zero | `PT0S` |
| All parts negative | Starts with a minus sign, as in `-PT1.5S` |
| Mixed signs | A minus sign on each negative part, as in `P1M-2D` |

- Twelve months are written as a year. Days are never folded into months or hours into days, because their lengths vary.
- Seconds keep up to nine decimal places without trailing zeros.
- An interval or duration inside a nested column that falls back to JSON text keeps Arrow's own notation.

A Parquet `INTERVAL` holds its months, days and milliseconds as unsigned 32-bit numbers and is read that way. There is one exception: the file records the Arrow schema it was written from, and that schema makes the column an Arrow `Interval(YearMonth)` or `Interval(DayTime)`. Such a column is read the way arrow-rs reads it, which is exact for an Arrow interval that arrow-rs wrote with each part as a signed number.

A column that the recorded schema types as anything else is read with unsigned parts and keeps its months. An example is the `FixedSizeBinary(12)` that arrow-rs writes under a custom Parquet schema.

Inside a nested column, a Parquet `INTERVAL` is read only when the recorded schema makes that leaf an Arrow `Interval(YearMonth)` or `Interval(DayTime)`. Every other one there is refused with `unsupported-parquet-column` and the column's name, because Iqleb cannot read its months there.

### Dictionary leaves

The Parquet reader decodes a dictionary before it plans the column. The structure of a list, struct or map with a dictionary-encoded leaf therefore stays, and no note is added. The same table from Arrow IPC becomes JSON text with the note `nested -> JSON text (dictionary)`.

The values are the same. `.json` and `.jsonl` write a nested array from Parquet and a JSON string from Arrow IPC.

### List views

An Arrow IPC `list_view` or `large_list_view`, and a Parquet one recorded in the embedded Arrow schema, is read like `list` and `large_list`. `inspect` reports the column as nested, and every writer writes a list, with no note.

- A view whose items cannot be read as a list (a decimal, time, duration, interval or dictionary item) is JSON text, as the same items under a `list` are.
- The list view columns of one record batch are refused as `needs-memory` when their slots would together expand to more than the part of the [memory share](#conversion-memory) that a record batch may use. The message names the largest column. Examples from Arrow IPC are a million items viewed by 100,000 slots, or eight columns that each come close to the limit.
- Each record batch is charged on its own.
- After such a refusal, re-save the columns as lists, or raise `IQLEB_MEMORY_BUDGET_MB` as the message says.

For Arrow IPC:

- Each slot becomes the items that its offset and size select, in any order. Slots that overlap or share items are written out in full, and values that no slot selects are dropped.
- A list view column that is JSON text is charged too.
- A view whose offsets or sizes run past its items is refused as damaged.

### Variant, geometry and geography

Iqleb does not interpret the Parquet annotations `VARIANT`, `GEOMETRY` and `GEOGRAPHY`, and decodes nothing. Variant's own binary encoding and the WKB bytes are exact, and text outputs show them as `base64:` text. The CRS and the geography edge algorithm are dropped. Parquet and Arrow IPC output write the plain struct or `binary` column without the annotation.

A `valueDetailLost` note names the column, such as `var VARIANT -> struct of stored bytes (Variant encoding, not decoded)` or `geom GEOGRAPHY -> binary (WKB bytes; CRS and algorithm dropped)`. `--fail-on-loss` therefore refuses the conversion, and `inspect` lists the note.

- A column that holds several such annotations lists only the first.
- A nested column that is also converted has a second entry. It is under `typeNormalized` for a change of type alone, such as a struct with a decimal that becomes JSON text, and under `valueDetailLost` for lost digits or meaning. In the JSON text case, the `VARIANT` bytes of the column appear inside that text and not as a struct.

### Arrow extension types

Iqleb does not interpret an Arrow extension type. The storage values are exact, and text outputs show them as they show any column of the storage type (`base64:` text for `binary`). A reader of the output sees the storage type and not the extension's meaning. Parquet output keeps the field's extension metadata only in its embedded Arrow schema.

A `valueDetailLost` note names the column and the extension, such as `geom geoarrow.wkb extension -> stored values (extension meaning not applied)`. `--fail-on-loss` therefore refuses the conversion, and `inspect` lists the note. The note does not change the output bytes.

- The note names the first extension found in a column: the column itself, then its children in order.
- An extension name over 40 characters is shortened, and an empty name is ignored.
- A column whose own conversion changes only its type is also listed by `typeNormalized`. A column whose own conversion loses digits or meaning is listed twice by `valueDetailLost`.
- Whether the extension type is registered with a reader library does not matter, because Iqleb reads only the field metadata.

### Avro nested columns

An Avro array, map or record never becomes JSON text in a Parquet or Arrow IPC output, whatever its leaves. The same logical table therefore converts to a different schema from Avro than from Parquet or Arrow IPC. The Avro reader builds each column from the Avro schema and does not take the fallback described in [nested fallback rendering](../../../engineering/nested-fallback-rendering.md).

Each leaf converts where it stands, at any depth, through unions with `null`, and under a nested array, map or record:

| Avro leaf | Leaf in the output |
|---|---|
| `decimal` (bytes or fixed), `time-millis`, `time-micros`, `duration` | `string`, such as `1.50`, `01:00:00`, `01:02:03.000456`, `P1M2DT3S` |
| `uuid` on a `string` or a 16-byte `fixed` | `string`, with no note |
| `date` | `date32`, with no note |
| `timestamp-millis`, `timestamp-micros` | Naive microsecond timestamp |
| `local-timestamp-millis`, `local-timestamp-micros` | Naive microsecond timestamp, with no note |
| `float` | `float64` |

A `["1.50"]` decimal array is `list<string>` in Parquet and Arrow IPC. CSV, TSV, PSV, delimited text and `.xlsx` write it as the JSON text `["1.50"]`, and `.json` and `.jsonl` write it as a nested array. The values are the same in every output.

### Avro logical types

Avro `local-timestamp-millis` and `-micros` are already wall-clock values and stay naive microsecond timestamps unchanged. Avro `timestamp-millis`, `-micros` and `-nanos` are instants, so their output cannot be told apart from a local timestamp.

`fixed(0)` is `FixedSizeBinary(0)` in Arrow IPC output. Parquet cannot store a zero-width column, so the Parquet writer stores it, at any depth, as a `binary` column of empty values. No note is added.

The Avro specification says that a logical type that does not fit its underlying type is ignored. For `uuid` this means:

| Field | Result |
|---|---|
| `bytes` marked `uuid` (a record field, a union branch, an array item or a map value) | Plain `bytes`, like the other mismatched pairings: `base64:` text in text outputs, also for a 16-byte value, and binary in Parquet and Arrow IPC. `inspect` reports `binary` |
| `string` marked `uuid` | A `string` column. A value that parses as a UUID is rendered in the canonical lowercase hyphenated form, and a value that is not one keeps its text. The type does not depend on the data |
| `fixed(16)` marked `uuid` | UUID text |
| `fixed(n)` for another `n`, marked `uuid` | Read as `fixed` |

Iqleb hides the mismatched `uuid` pairings from the Avro library, which would otherwise refuse the file at the first such value. It rewrites only the `logicalType` of the `bytes` or `string` schema in the header that it hands to the library, and plans the columns from the schema as the file declares it. A file with no such pairing is not rewritten for this reason. A header that cannot be parsed or rewritten, or whose metadata map has more than a fixed number of entries, is passed through as it is.

### Changes without a note

These changes are not reported. They keep the values, except that a `Date64` value with a time of day keeps only its calendar date:

- 8-, 16- and 32-bit integers widen to `int64`.
- `LargeUtf8` and `Utf8View` become `string`, and `LargeBinary` and `BinaryView` become `binary`.
- `Date64` becomes `date32`. A value with a time of day keeps the calendar date of its instant (milliseconds divided by 86,400,000, rounded down), so `-1` is `1969-12-31`, which matches pyarrow. The same holds for a `date64` leaf at any depth inside a list, struct or map. A value whose date is outside the `date32` range is refused, at the top level or nested.
- `timestamp[s]` and `timestamp[ms]` without a zone widen to microseconds.
- A flat dictionary or run-end-encoded column becomes its value type.
- A `null`-typed column becomes text.

### Dates and timestamps out of range

A non-null date or timestamp that cannot be represented gets the same refusal in every unit:

`Non-null <type> value <value> in column '<column>' of '<file>' is outside Iqleb's supported calendar range and cannot be represented without changing it to null or blank.`

The type is the Arrow type that the file stores (`Timestamp(Second)`, `Timestamp(Millisecond)`, `Timestamp(Microsecond)`, `Date32` or `Date64`, with or without a time zone) or, for Avro, the logical type (`timestamp-millis` or `local-timestamp-millis`). The value is printed as stored, before any unit conversion.

A `timestamp[s]`, `timestamp[ms]` or `date64` value is refused when its conversion to microseconds overflows 64 bits or its conversion to a `date32` day count overflows 32 bits:

- a second count beyond 9,223,372,036,854;
- a millisecond count beyond 9,223,372,036,854,775;
- a `date64` beyond 2,147,483,647 days.

The check runs before the conversion, so no `Arithmetic overflow`, `Cast error` or `Json error` text reaches the user. A null beside such a value stays null, and the check does not change a value that converts. Inside a nested column that stays nested, such a value is refused too, but with the wording of the Arrow library.

A second or millisecond value that does convert but lies beyond the years 1 to 9999 depends on the output:

- CSV, JSON and JSONL refuse it with the `Timestamp(Microsecond)` wording and the converted value.
- XLSX words it as an Excel date range refusal.
- Parquet and Arrow IPC outputs keep it.

A timestamp beyond those years inside a nested column that [falls back to JSON text in the reader](../../../engineering/nested-fallback-rendering.md) is refused for every output, and the message names the stored type and value.

### Fidelity note

When a Parquet, Arrow IPC, Avro or ORC input has a column that the [column type policy](#column-type-policy) changes, the conversion adds a note that names each such column and its change:

- `Changed column types: amount decimal128(10, 2) -> text` for a change of type alone (kind `typeNormalized`);
- `Lost detail in columns: at timestamp tz=UTC -> naive (UTC instants); ts_ns ns -> us (truncated)` when digits or meaning are lost (kind `valueDetailLost`).

A file, or a nested column, with both has both notes. [Changed columns](../../notes.md#changed-columns) lists every case.

A nested column names its change in one of these forms:

- `nested -> JSON text (decimal128(10, 2))`, which lists the leaf types that forced the fallback;
- `nested leaves float32 -> float64`, when the column stays nested.

An Avro nested column always stays nested, so its note never reads `nested -> JSON text`. It names each changed leaf type as `nested leaves decimal(10, 2) -> text`, `nested leaves time-millis -> text`, `nested leaves duration -> ISO 8601 text` or `nested leaves timestamp-millis -> naive (UTC instants)`. Several changes in one column are joined by commas. Each leaf type is named once per column, however many leaves have it, including leaves reached through a named type that the schema reuses.

A top-level decimal column written to `.xlsx` is not listed, because its cells are numbers; see [Writing spreadsheets](spreadsheet-output.md). The note text, the `--json` `notes` and the structured `columns` all omit it. A decimal inside a nested column that falls back to JSON text, and a time-of-day column, stay listed.

Each note lists the first 12 columns and counts the rest. The full list is in `columns` of the note's structured detail, kind `typeNormalized` or `valueDetailLost`.

The command line prints the note on standard error as a `note:` line, or lists it in the result's `notes` with `--json`. The desktop app shows it with the finished conversion, and `inspect` reports it before conversion. The note appears for every destination, including text formats, because the reader decides it before the destination is known. It changes no output value: the files written are the same with or without it.

## Required fields, metadata and nulls

Required fields and metadata are part of the projection. Outputs with no place for metadata drop it with no note.

The Parquet and Arrow IPC readers keep each field's nullability and metadata, and the file's schema metadata. A required `int64` column, including one nested in a struct, list or map value, is written required with the metadata it had.

- A field whose type changes in the [column type policy](#column-type-policy) keeps its nullability and its metadata, except extension-type keys (`ARROW:extension:*`). Those describe the old type and are dropped.
- A decimal column's metadata is the source's plus `iqleb.decimal_scale`. A source value of `iqleb.decimal_scale` is never carried over, because only decimal columns set it.

### Required fields under a null parent

A required struct or leaf inside a list or map element that is null in some row converts like any other, whatever the leaf type. parquet-avro and Spark write such files for non-nullable nested schemas. The Parquet reader leaves null slots under the null element, and the type widening ignores them. The field stays required in the output, also in Arrow IPC output, where no required field under a null element carries a null of its own.

The Arrow IPC reader accepts a required field whose null sits under a null ancestor struct or a null fixed-size list slot, as pyarrow writes and validates it. This includes a required list, large list, fixed-size list or map item. The reader refuses:

- a null under a valid ancestor;
- a null in a required top-level field;
- offsets that are not monotonic or that run past their child.

An Arrow IPC fixed-size list whose item field is required converts when the items under a null slot are null, as pyarrow reads it. The items of a null slot are unspecified, so the list column keeps the null slot as a null list and drops those items, for a list, large list, fixed-size list or map item. A null item in a valid slot of a required item field is refused.

### Null counts of an Arrow IPC column

A record batch whose column node declares one of these null counts is refused as damaged by `convert`, `inspect` and `--verify` (`invalid-data`, `the data of a column in the Arrow IPC file is inconsistent`):

- a negative null count;
- a null count larger than the number of rows;
- a count other than zero that disagrees with the validity bitmap, which is also the verdict of pyarrow's `validate(full=True)`. A count of zero is described below.

For a count of -1, Iqleb is stricter than pyarrow, which reads it as unknown and finds the nulls in the bitmap. A refusal here therefore does not mean that pyarrow calls the file invalid.

A count of zero beside a bitmap is read as no nulls, as pyarrow reads it, for a scalar or dictionary column. A fixed-size list column whose required item holds nulls with its count zeroed is refused.

A single flipped bit that zeroes the count of a column whose bitmap marks a null therefore converts that null as a value. No other byte of the file contradicts a count of zero, and refusing it would refuse what pyarrow reads. See [damage that changes values](../../../engineering/damage-replay-value-changes.md).

## Empty objects and empty groups

### Objects with no fields in Parquet output

Parquet has no type for an object with no fields. A column or nested field that only ever holds `{}`, or an Arrow struct or Avro record with no fields, is written to Parquet as the JSON text `{}`, and nulls stay null. A column where any object has a field stays a Parquet struct. JSON, JSONL and Arrow IPC output keep empty objects as they are.

The conversion adds a note that names each such column, for example `Wrote empty objects ({}) in column 'meta' as JSON text — Parquet can't store an object with no fields.` The command line prints it on standard error as a `note:` line, or lists it in the result's `notes` with `--json`, and the desktop app shows it with the finished conversion.

### Groups with no children in Parquet input

A Parquet column that is a group with no children, such as `optional group e {}` or an `{inner: {}}` struct, has no stored values, so no row can say whether the group is present. It is read as a column of nulls with its name and shape (`struct<>`), and written like any other empty-struct column.

pyarrow reads a root empty group, and a struct whose only child is an empty group, the same way. It refuses an empty group inside a struct that has other children (`non-leaf node has no children`), which Iqleb keeps as a null field of that struct.

An empty group is left out, for example, in these cases:

- Keeping the groups would give two columns, or two fields of one struct, the same name.
- The group is inside a list or a map. The group is then left out with its column when nothing else is in it.

The conversion then adds a `Lost detail in columns` note that names the column (`tags empty group left out (no values stored)`), which `--fail-on-loss` refuses. A file whose every column is left out in this way is refused as invalid Parquet with a message that says so, not as having no data.

An empty group inside a list or a map cannot be kept as nulls, and this is final behavior. The number of items in each row is stored only in the levels of a leaf below the list. A list whose element is an empty group therefore stores nothing from which a row's items can be counted, and reading it as a column of nulls would report a null list for rows that may hold items.

The reference readers do not agree on a rule to follow:

- pyarrow reads `list<struct<>>` and `list<list<struct<>>>` as a column that is null in every row.
- pyarrow refuses, with `non-leaf node has no children`, a map whose value is an empty group (the key column stores the counts, but the value has no children) and a list of empty groups inside a struct that has other fields.
- pyarrow cannot write any of these shapes.

## The embedded Arrow schema of a Parquet file

The `ARROW:schema` footer entry of a Parquet file is a suggestion that refines the type the Parquet schema already gives a column, never a replacement for it.

These hints are applied, also inside structs, lists and maps:

- the 64-bit offset and view variants of text and binary (`LargeUtf8`, `Utf8View`, `LargeBinary`, `BinaryView`);
- dictionary encoding, which is read as the dictionary's value type;
- `Int64` read as a timestamp, duration or `Date64`, and `Int32` as a time;
- a timestamp zone in the unit the column has;
- a nanosecond `INT96` timestamp read in the unit the hint names;
- `Date64` over a date;
- `Decimal32`, `Decimal64` and `Decimal256` over a decimal;
- `LargeList`, `ListView` and `LargeListView` over a list;
- the field names and metadata.

These hints are ignored, so the column converts as the Parquet schema says and as pyarrow reads it:

- a text hint over a `BYTE_ARRAY` column without a string annotation, which stays `base64:` binary, whether the hint is plain or a dictionary of text;
- a binary hint over a text column;
- a timestamp hint in another unit than the column's `INT64` timestamp, because the stored integers are never read as another unit;
- a time hint over a plain `Int64`;
- `FixedSizeList` over a list. Parquet stores a variable-length list, so the column is read as the list it is, with the same values.

Ignoring these hints does not change how files written by pyarrow, Polars, DuckDB and arrow-rs convert.

A hint that names a unit or logical type for a plain `INT32` or `INT64` column (time, timestamp, duration, `Date64`) is applied as written, because arrow-rs writes those types without an annotation. A damaged hint can therefore change such a column. This is an accepted limit, because the hint is not cross-checked.

A hint that cannot be matched to the column at all is refused as `the embedded Arrow schema is damaged`.

## Parquet row groups

A Parquet file holds at most 32,767 row groups when Iqleb writes it. `--row-group-size` is therefore a maximum: a larger group is used when the file would otherwise need more. See [`iqleb convert`](../../cli.md).

The reader accepts files with more than 32,768 row groups, such as the output of micro-batch writers, and reads all their rows.

## Feather files compressed by pyarrow 0.17

pyarrow 0.17 compressed the buffers of a Feather V2 file before the Arrow format had a `BodyCompression` field. It marked the codec in the record-batch message's custom metadata as `ARROW:experimental_compression` (`LZ4`). `convert` and `inspect` refuse such a file and never read it as raw bytes:

`it was compressed by pyarrow 0.17, before the Arrow format had a compression field, and Iqleb does not read that layout — save it again with pyarrow 1.0 or later.`

The check runs on every record batch and dictionary batch that the footer lists, before any value is decoded. It follows pyarrow:

- The key counts only in a message of metadata version V4 that has no `BodyCompression` field. A version 5 file, or a batch with a `BodyCompression` field, is read normally.
- The key on the schema message is ignored.
- Any value of the key refuses the file, including one that pyarrow reads as uncompressed, which no writer produced.

Iqleb does not decode the legacy layout, which has an 8-byte uncompressed length before each LZ4 frame, because the Arrow library it reads with takes the codec only from `BodyCompression`.

`convert --dry-run` does not check the file's content, so it plans `would convert` for such a file. It does the same for a file with a dense union column, which `convert` refuses.

## Statistics in `inspect`

`inspect` takes its statistics from the footer of a Parquet file when it can, and otherwise scans rows.

### Statistics from the Parquet footer

`inspect` reports a Parquet file's null counts, minimums and maximums from the footer only when every top-level column that is not nested has a null count there and none of them is an `INT96` column. Any other file is answered by scanning, as a file with no statistics is, and the statistics scope says so. A large file then reports the first 8,192 rows scanned, because Parquet is read in 8,192-row batches.

The format leaves the order of `INT96` values undefined, and writers record no usable minimum or maximum for them. pyarrow and parquet-rs write no `INT96` statistics at all.

What a footer answer shows:

- A row group that is null throughout a column contributes nothing to that column's minimum and maximum, which come from the other row groups. A column that is null in every row group shows blanks.
- A decimal column's minimum and maximum are shown as the same exact text as its values, so a value wider than the declared precision reads `128.10` there too.
- Nested columns and binary minimums and maximums stay blank.
- The footer counts only the nulls of a nested column's leaves, so a list, struct or map column has a blank null count too (`—` in the text table, `nullCount: null` in `--json`). The same column answered by scanning has its real row-level null count.

### Footer values that are not exact

For some columns the footer cannot give the minimum and maximum:

- A string column whose footer minimum or maximum is truncated or inexact in a row group that has values. A truncated minimum is a lower bound, and a truncated maximum may not be an upper bound. A truncated footer value is never shown, because it is only a bound.
- A column whose sort order is not signed, when a row group records its minimum and maximum only in the deprecated `min`/`max` fields. These columns are an unsigned integer, a string, binary, an enum, JSON, a UUID, or any other fixed-length byte array without a signed logical type. Old writers such as parquet-mr before 1.10 compared them in signed byte order, so the fields can give a minimum above the maximum, and the Parquet format tells readers to ignore them.
- A float column with no minimum or maximum in a row group that has non-null values. Polars and other writers record none for a column that holds a NaN, and a column of only NaN has none to record. A column that is null in every row group is not scanned for this reason.

What happens depends on the number of rows:

| File | Column | Answer |
|---|---|---|
| At most 8,192 rows | Any of these | The file is answered by scanning, which sees every row, skips NaN and leaves an all-NaN column blank |
| More than 8,192 rows | `string`, float or integer, signed or unsigned | The column is scanned on its own for its minimum and maximum. Every other column keeps its footer answer |
| More than 8,192 rows | Any other type | The minimum and maximum are left blank, and the null counts are kept |

Columns that keep their footer minimum and maximum:

- A column that the format sorts as signed (signed integers, floats, booleans, dates, times, timestamps and decimals) uses the deprecated fields too. A footer that has `min_value` and `max_value` always uses those.
- A decimal, whether stored as `INT32`, `INT64` or, above 18 digits, `FIXED_LEN_BYTE_ARRAY`, whatever exactness flags the writer set. Only a `BYTE_ARRAY` text column needs the flags, because only its statistics can be truncated. A Polars `decimal(38, 6)` column in a file of more than 8,192 rows therefore shows them like a pyarrow or DuckDB one.

A writer that sets no exactness flags on a text column counts as inexact. Writers differ:

| Writer | String column statistics |
|---|---|
| parquet-rs, and Iqleb's own Parquet output for longer strings | Cut at 64 bytes |
| Polars 2.0 | `min_value`, `max_value` and a null count, without the flags |
| fastparquet | No minimum or maximum |
| pyarrow | `min_value` and `max_value` with both flags |
| DuckDB | `min_value` and `max_value` with both flags, and the deprecated `min`/`max` fields as well |

### Scanning one column of a large file

The scan of a single column reads only that column, not the whole file, and its minimum and maximum are exact.

- A float scan skips NaN, leaves an all-NaN column blank and shows a `-0.0` minimum as `0.0`. An all-NaN column is still named under `scanned`.
- An unsigned integer scan orders by unsigned value.

The columns scanned in one `inspect` may hold at most 256 MiB (268,435,456 bytes) of uncompressed data in the footer's column chunk sizes, counted in column order. A column that would take the total past that limit is not scanned. Its minimum and maximum show `(left out)` in the text table, and the `stats:` line and `--json` say so.

The `stats:` line then reads, for example, `whole file, from Parquet metadata (20,000 rows); minimum and maximum of s read from the data`. `statsScope` in `--json` gains a `gaps` object, such as `{"scanned": ["s"], "leftOut": [{"column": "t", "reason": "scan-limit"}]}`. The key is absent when nothing was scanned or left out.

| `reason` | Meaning |
|---|---|
| `scan-limit` | The column is over the byte limit |
| `scan-failed` | The column's pages could not be read; `inspect` still answers from the footer |
| `footer-inexact` | A column of any other type whose footer gives no exact value, such as a binary or fixed-length byte-array column in a non-signed order. It is not scanned and stays blank, shown as `(left out)` |

### How many rows a scan covers

`inspect` scans a file in the batches its reader produces. It stops between batches, once it has read at least 8,192 rows or the file ends. A file of at most 8,192 rows is scanned whole, so its statistics do not depend on how the writer chunked it. Above that, the rows scanned depend on the reader's batch size:

| Input | Rows reported for a larger file |
|---|---|
| Parquet | `first 8,192 rows scanned`, whatever its row groups |
| Arrow IPC in 100-row record batches | `first 8,200 rows scanned` |
| ORC in 600-row stripes | `first 8,400 rows scanned` |
| Avro with more than 16,384 rows | `first 16,384 rows scanned` |
| JSONL with more than 10,000 rows, where the schema sample is 10,000 records | `first 10,000 rows scanned` |
| Delimited text with more than 16,384 rows | `first 16,384 rows scanned`, only under the conditions in [Delimited files of 8 MiB or more](#delimited-files-of-8-mib-or-more) |

- Parquet and an Arrow IPC or ORC file have a row count that the reader knows before it decodes anything, so the scan ends with the first batch that reaches 8,192 rows.
- A source with no known row count reads one batch past that point, to find out whether the file has ended. The Avro and JSONL figures are the same at any file size (measured on files from 3 MiB to 61 MiB).
- A single record batch or stripe is decoded whole, so a file whose batches are larger than 8,192 rows reports that many rows.

A file with more rows than were scanned says how many were scanned, and only then adds that `inspect` reads only the start of a large file. A file whose end the scan reaches reports `all N rows scanned` and its row count.

Because the scan stops only between batches, the figures of a file above 8,192 rows can depend on the writer's batch layout. The same 20,000 rows are scanned in full as one Arrow IPC record batch, and for 8,200 rows as 100-row batches, with different null counts, distinct counts, minimums and maximums.

An Arrow IPC file's row count is the sum of the row counts in the record-batch headers listed in its footer, which the reader already checks before it decodes anything. It costs one small read per batch and no decoding, whatever the row count. An Arrow IPC stream has no footer and is refused.

### Delimited files of 8 MiB or more

A delimited file (`.csv`, `.tsv`, `.psv`, `.txt`) with more than 16,384 rows reports `first 16,384 rows scanned` only when at least one of these is true:

- it is smaller than 8 MiB;
- it is compressed;
- it is read with a non-default quote, escape or comment character;
- it is read with a non-UTF-8 input encoding.

An uncompressed UTF-8 delimited file of 8 MiB (8,388,608 bytes) or more is read in the parallel reader's chunks, about 512 KiB of the file each, on any CPU count, and each chunk ends a batch. The scan ends at the first chunk boundary at or past 8,192 rows and reads one more chunk, so the rows scanned depend on the row width and no figure is fixed. A chunk holds about 512 KiB divided by the row width in rows, and the scan reads whole chunks. The figure is therefore a few chunks' worth of rows and moves with the width and, slightly, with the file size.

Measured on three-column files of 8.5, 12, 16, 24 and 40 MiB, each figure within 10%:

| Row width | Rows scanned | Range |
|---|---|---|
| Exactly 100 bytes | About 16,000 | 15,928 to 16,712 |
| Exactly 400 bytes | About 10,000 | 9,574 to 10,824 |
| Exactly 1,000 bytes | About 9,000 | 8,753 to 9,201 |

A file whose rows are so wide that all of them fit in the scan is scanned whole. Read the figure from `statsScope.rows` or the `stats:` line, and never assume 16,384.

The columns' types do not depend on this figure. The 10,000-row sample decides them at any size, and a conversion widens a column whose later value contradicts its type, as described under dynamic column widening in [Delimited text](delimited.md). The output is therefore the same for a 300 KiB and a 20 MiB file. Only `inspect` differs: a value that contradicts a type inside the rows scanned makes it report the column as text with the widening note, and a value beyond them leaves the type and shows no note.

### Workbook sheets

A sheet of any workbook format (`.xlsx`, `.xlsm`, `.xls`, `.xlsb` or `.ods`) is the exception to the rule that `inspect` reads only the start of a large file. The reader makes one pass over the whole sheet before the first batch, because the column types are the merge of every cell and a late text cell turns a numeric column into a string. `inspect` therefore takes about half the time of a conversion and grows with the sheet: about 6 s for 1,000,000 rows x 10 columns of `.xlsx` on one measurement host. See [Cost of inspect](../../../engineering/large-files/3-workbook-cell-ceiling.md#cost-of-inspect).

The statistics of a sheet still cover the first 8,192 rows only. `rowCount` is the exact count of that pass, never the sheet's `<dimension ref>`, which a writer can omit or get wrong.

- Above 8,192 rows, the `stats:` line reads `first N rows scanned (column types and the row count come from reading the whole sheet)`. `--json` carries the same facts as `rowCount` and `statsScope` with `complete` `false`.
- At most 8,192 rows, it reports `all N rows scanned`.

## Conversion memory

Iqleb caps the memory that its conversions may use. This page and the pages that link here use three terms:

- The memory cap is the total for all conversions. By default Iqleb measures it, and `IQLEB_MEMORY_BUDGET_MB` replaces it.
- The memory share is the part of the cap that one conversion gets: the cap divided among the conversions running.
- The memory budget is the limit that a check compares its charges with. It is the memory share, or the whole cap for the checks listed under [the memory cap](#the-memory-cap). The two are equal when one conversion runs alone. The default budget is the one that applies when `IQLEB_MEMORY_BUDGET_MB` is not set.

### The memory cap

The cap is a quarter of the memory available when a conversion or batch starts with none running, and at least 64 MiB.

- The desktop app measures again whenever it starts work while idle, so memory freed by closing other apps counts for the next conversion. A conversion that is already running keeps its reservation.
- When the host's memory cannot be read, for example without `/proc`, the cap is not applied. Set `IQLEB_MEMORY_BUDGET_MB` to impose one.

`IQLEB_MEMORY_BUDGET_MB` replaces the measured cap with a limit in MiB, a whole number greater than zero, and is never re-measured. It is the whole cap, not a quarter. It wins over the container's memory limit and the available-memory reading, and the 64 MiB minimum does not apply to it, so a value of 16 gives a 16 MiB cap.

- An empty value counts as not set.
- Any other value, such as a zero, negative, fractional, non-numeric or too-large one, is refused by the command line with exit 2 (see [Environment variables](../../cli/execution-and-planning.md#environment-variables)). The library ignores such a value and measures instead.

The legacy Excel readers (`.xls`, `.xlsb`, `.ods`) and their dimension and expansion checks take the whole cap, which is not divided between parallel jobs. The other readers take the share of each conversion, except in the checks below. `IQLEB_MEMORY_BUDGET_MB` sets both. When the host's memory cannot be read, the legacy readers use 64 MiB and the other readers apply no cap.

These checks also take the whole cap:

- the columns in the header of a delimited file;
- the fields of an Avro schema, and the items that Avro arrays and maps declare;
- the size of a Parquet page, the widest row of a Parquet list column, the declared width of a `FIXED_LEN_BYTE_ARRAY` column over one batch of rows, and the `FIXED_LEN_BYTE_ARRAY` footer statistics that `inspect` skips;
- the element counts that the nested lists of an Arrow IPC record batch declare, and the expansion of its run-end-encoded columns;
- the size of the `content.xml` of an `.ods` output;
- the working memory for writing a WebP, PNG, BMP or TIFF image, or a JPEG image with `--max-size`; see [Output working memory](../images/limits-and-memory.md#output-working-memory).

### What a conversion reserves

Before a file converts, Iqleb reserves its working set from the cap:

| Conversion | Needs | Uses when the cap allows |
|---|---|---|
| To Parquet | 256 MiB, about 1 GiB of available memory | 640 MiB, about 2.5 GiB available |
| To any other output | 128 MiB | |
| A small delimited file to Parquet | 112 MiB | |
| A small delimited file to another table format, to Markdown, or to PDF except from `.psv` and `.txt` | 32 MiB | |

Of the 640 MiB for Parquet output, 128 MiB are for reading, and 512 MiB are the Parquet allowance, the memory of the writer. One row group may hold 320 MiB of that allowance, and the [metadata allowance](#many-rows-of-a-wide-table) is 64 MiB of it. Under a cap between 256 and 640 MiB, the Parquet allowance is the cap less 128 MiB, and its parts shrink in proportion.

A small delimited file is an uncompressed `.csv`, `.tsv`, `.psv` or `.txt` file of at most 64 KiB. The measured cap is at least 64 MiB, so with about 448 MiB of available memory such a file converts to all of these outputs, and with less it still converts to all but Parquet. A `.txt` file converted to a document format other than Markdown, for example to Word, needs 128 MiB.

Below the usual minimum, a small delimited file takes the whole cap, so its limits on columns shrink with it: 32 MiB holds 6,553 columns. The highest resident memory measured on Linux for such files, above that of `iqleb --version`, was:

| Cap | Output | Highest resident memory |
|---|---|---|
| 32 MiB | | 25 MiB |
| 112 MiB | Parquet | 33 MiB |
| 112 MiB | The other outputs | 74 MiB |

### Messages

A file refused for memory names what it needs and the cap in MiB, for example:

`conversion working set requires 256 MiB; limit is 200 MiB. Close other apps and try again, or set IQLEB_MEMORY_BUDGET_MB to 256 or more to raise the limit.`

The desktop app shows the same figures translated and advises closing other apps and trying again, without naming the variable.

### Parquet output under a smaller cap

Under a cap between 256 and 640 MiB, a conversion to Parquet takes the whole cap, reads without extra worker threads, and writes smaller row groups with the same values in the same order. The file's bytes and hash therefore differ from the 640 MiB output. A 300,000-row, eight-column table gives these row group counts:

| Cap | `.xlsx`, delimited text and Parquet input | JSONL, Avro and ORC input |
|---|---|---|
| 256 MiB | 9 | 8 |
| 300 MiB | 7 | 6 |
| 400 MiB | 4; the count can differ a little by input format | |
| From 512 MiB, including 600 MiB | 3 | 3 |

An Arrow IPC input is read in its own batches, so its row groups follow how the file was batched, and it can be refused with `needs-memory` under a small cap.

How far below 640 MiB the layout starts to change depends on the row width and the values. The same tables were byte-identical from 540 MiB, or 512 MiB for JSONL. Only a cap of 640 MiB or more is guaranteed to give the 640 MiB layout. The default cap depends on the memory available when the run starts, so pin it with `IQLEB_MEMORY_BUDGET_MB=640` or more before you compare Parquet hashes across machines or runs. Do not use such a hash as a cache key otherwise.

A file whose batches, rows or columns do not fit the smaller Parquet allowance is refused with `needs-memory`. A very large one can exhaust its [metadata allowance](#many-rows-of-a-wide-table) partway through and is refused with `needs-memory` at that point. Either way the destination is kept.

### Wide tables in Parquet output

A wide table is limited by its column count, not by the cap. A row group may hold 320 MiB of the 512 MiB Parquet allowance, and the refusal reports 320 MiB as its limit. A conversion needs about 6 KiB per column for short cells, and more for long ones.

| Table | Converts up to | Refused |
|---|---|---|
| A table that writes one row group | 55,512 columns | 55,513 columns |
| 2 rows, columns named `c0`, `c1`, ... of the value `1` | 54,708 columns | 54,709 and 55,511 columns |
| 3 rows of the same columns | 51,710 columns | |

A table that writes two or more row groups meets the [metadata allowance](#many-rows-of-a-wide-table) first, which holds at most 111,023 column chunks (columns times row groups). A table of 2 rows and 40,000 columns converts in about 316 MiB of resident memory.

A table with more columns is refused with `needs-memory` and a message that does not suggest `IQLEB_MEMORY_BUDGET_MB`, because raising the cap above 640 MiB does not raise this limit. Below that cap the same message suggests `IQLEB_MEMORY_BUDGET_MB`, which does raise the limit up to that of the full Parquet allowance.

Up to about 3,200 columns the writer keeps dictionary encoding, which reserves about 80 KiB per column. Wider tables are written without dictionaries, so the file can be larger but holds the same values. The Arrow IPC and text outputs have no such column limit.

### Many rows of a wide table

Many rows of a wide table can exhaust the metadata allowance. Each column chunk is charged at about 800 bytes, which is above the 760 bytes measured for the writer's in-memory metadata and the 126 bytes the footer takes on disk. The allowance holds more chunks when each chunk takes less:

| Table | Column chunks that the allowance holds |
|---|---|
| 1,000 columns | 82,999 |
| 2 row groups of 54,709 columns named `c0`, `c1`, ... | 109,417 |
| 55,512 columns | 111,023 |

A table of 1,000 columns of the value `1` closes a row group every 1,048 rows (the size depends on the cell values), so it converts up to about 86,000 rows (82 row groups). A larger one, such as 1,000 columns of 300,000 rows, is refused with `needs-memory` at 83 row groups, which are 83,000 column chunks.

The refusal names the columns, row groups and column chunks reached when the metadata ran out, says that the table needs at least that many, and gives the number of chunks that fit. The row groups it names are those written so far, not the table's total. A 1,000 by 300,000 table needs about 287.

Changing `--row-group-size` does not change this limit. `IQLEB_MEMORY_BUDGET_MB` raises it only from a cap below 640 MiB, and the message depends on the cap:

- Under a cap below 640 MiB, it suggests `IQLEB_MEMORY_BUDGET_MB` and states the most chunks that the full metadata allowance holds.
- At the full Parquet allowance, and under any cap of 640 MiB or more, raising the cap does not lift the limit. The message says so and advises converting a subset of the columns or splitting the rows into several files.

### Single large rows

A single row is bounded by the output:

| Output | Largest value |
|---|---|
| Parquet | For a one-row table of two columns, a text cell of up to about 50.4 MiB. A 52 MiB cell is refused with `Parquet row group of 2 columns requires 329 MiB; limit is 320 MiB` |
| Arrow IPC and CSV | A cell up to the 64 MiB pipeline batch limit. A 64 MiB cell is refused with `pipeline batch requires 65 MiB; limit is 64 MiB` |
| JSON and JSONL | A record up to 16.0 MiB; see the record limit in [JSON](json.md) |

Parquet charges a row group at 5 times its input bytes plus a fixed workspace against the 320 MiB that a row group may hold. The bound on a cell falls with a cap under 640 MiB and does not rise above it: it is about 37.6 MiB at 512 MiB, 18.4 MiB at 320 MiB, and 12 MiB at 256 MiB.

For one cell between about 50 MiB and 64 MiB, write Arrow IPC or CSV. The measurements are in [Large files](../../../engineering/large-files/1-streaming-and-parallel-reading.md#single-row-bound-by-output-format).

### Address-space limits

An address-space limit (`ulimit -v`, `prlimit --as`) also lowers the cap, but only on Linux, where it is read once per process from `/proc/self/limits`. Iqleb keeps 256 MiB of that limit for its own program, libraries and thread stacks, and gives the rest to the conversion.

With glibc, while a limit is set, the threads of Iqleb share one memory-allocator arena instead of reserving 64 MiB each. A conversion that Iqleb admits is therefore not cut short by those reservations.

macOS and Windows have no such read. A process under an address-space or job-object memory limit there is held only to the [memory cap](#the-memory-cap) and can still abort on an allocation that the cap admits.

### Columnar decoded size

A dictionary-encoded string column decodes to the number of rows times the length of the value each row refers to, which can be far larger than the file. The Parquet and Arrow IPC readers charge that product before a batch is built.

The decoded dictionary bytes of a batch are charged against half of the conversion's memory share, never less than 32 MiB and never more than 2 GiB minus one byte. A slice therefore never exceeds what 32-bit string offsets can address.

- Arrow IPC charges each decoded batch row by the length of the value its key refers to, nested lists, maps and structs included. It slices a batch that would exceed the charge into smaller ones before it casts the batch.
- Parquet reads the first page of every byte-array column chunk, takes the longest dictionary value in each column (the widest across row groups), and sums those over the columns. When that sum times the 8,192-row batch size could exceed the charge, it reads the text columns as keys plus dictionary, charges each row by the value it resolves to, slices, and then expands them. A file whose sum times 8,192 fits the charge is decoded without these steps.
- ORC sizes a batch from the stripe's string statistics.

A batch shrinks down to one row. A row that alone exceeds the charge is refused with `needs-memory` (`a decoded dictionary row requires N MiB; limit is M MiB`).

The Parquet writer likewise splits an input batch that exceeds its per-batch limit (an eighth of the Parquet allowance, at most 64 MiB) into smaller batches by rows. It refuses only a single row above that limit (`Parquet input batch requires N MiB; limit is M MiB`).

Splitting does not change the rows or their order. It can move the row-group boundaries of a Parquet output only where the memory budget forces a smaller batch, because the writer sizes a row group from the memory that the arrays occupy. In the same case it can move the record-batch boundaries of an Arrow IPC output, with equal values.

Iqleb does not cap the decoded output size of a file.

### Batch size for Parquet text and fixed-length columns

These Parquet columns are read in batches sized by the widest value that the walk over their pages finds. A row wider than a batch may hold is refused with `needs-memory`.

| Column | How the width is found |
|---|---|
| String or fixed-length binary whose pages encode each value relative to the previous one | The widest value the walk finds; for a fixed-length column, at least its declared length |
| String stored with explicit lengths | The longest length that the page states |
| String stored plain | The page's uncompressed size divided by its value count, nulls included, because the walk does not decompress the page |
| Fixed-length binary, whatever its page encoding | The declared length per row |

Over whole pages, the average for a plain page bounds a batch's decoded bytes per row. The values of the at most two pages that a batch only partly covers are bounded by the page charges in [Parquet and Arrow IPC limits](parquet-arrow-limits.md), as for every column. A repeated column counts per leaf value, not per row, and its rows are charged separately.

The decoded text of a Parquet batch is charged before the batch is built, for text columns inside a struct, list or map as for top-level text columns. The batch shrinks to fit a share of the memory budget, or the file is refused as `needs-memory` when one row alone does not fit. This does not change the values or the output of a file that converts.

### Nested lists in Arrow IPC

The element counts that the nested lists of an Arrow IPC record batch declare are charged to the memory budget before the batch is normalized, at an estimated size per element above zero. A file whose declared counts alone would pass half of the memory budget is refused as `needs-memory` with the usual `IQLEB_MEMORY_BUDGET_MB` advice, before anything is allocated for them.

The charge covers every list, large list, list view, fixed-size list and map at any depth, and each record batch is charged on its own. It does not change the output of a file whose counts fit. The Parquet and Avro readers make their own checks, and the ORC check is described in [ORC](orc.md).

## Implementation

The Avro reader plans a column with `plan_value` in `core/src/read/avro/plan.rs`. The fallback to JSON text that it does not take is `NestedToJson`.

## Tests and fixtures

- `core/tests/generated_decimals.rs` pins that decimal digits stay exact as text.
- `core/tests/arrow_ipc/` and `core/tests/parquet_nested.rs` pin nullability and metadata across several batches and row groups.
- `cli/tests/address_space_budget.rs` covers the Linux address-space refusal in a child process.
- `core/tests/arrow_ipc/experimental_compression.rs` pins the refusal of files compressed by pyarrow 0.17. It uses files assembled in code and the 594-byte pyarrow test file `core/tests/fixtures/arrow-experimental-compression/pyarrow_0_17_lz4.feather` (Apache-2.0, from the pyarrow 26.0.0 source distribution, the table `a = [0, 1, 2, 3, 4]`).
- `cli/tests/arrow_experimental_compression.rs` pins the difference between `convert --dry-run` and `convert` for such a file.
- `cli/tests/arrow_union_dry_run.rs` pins the same `--dry-run` difference for a dense union column. It uses the 1,322-byte file `core/tests/fixtures/arrow-union/union.arrow`, written by the `arrow` crate's IPC file writer (column `u` with Int64 and Utf8 children, three rows).
