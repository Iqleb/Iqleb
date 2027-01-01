# ORC

This page describes how Iqleb reads ORC files (`.orc`): timestamps and time zones, decimals, nested and null values, memory and size limits, and the refusal of damaged, encrypted or unsupported files.

ORC columns follow the [column type policy](parquet-arrow.md#column-type-policy).

## Timestamps

An ORC timestamp is read to the microsecond, and a pre-1970 value keeps its fractional second, including one that pyarrow or pandas wrote.

Digits below a microsecond, such as the nanoseconds that pandas writes, are truncated toward zero, as in a Parquet or Arrow nanosecond timestamp. A pre-1970 value therefore moves toward 1970 by less than a microsecond.

A `timestamp with local time zone` column means a UTC instant at any depth. Text shows that instant without a zone. A `timestamp` column reads the wall clock of the time zone of its writer; see [Writer time zone](#writer-time-zone).

A timestamp column written by the ORC C++ library (pyarrow, pyorc) keeps every value when whole-second and fractional values are mixed. This holds in `convert` and in the minimum, maximum and sample of `inspect`. That writer stores negative sub-second counts as a patched-base run with a negative base, and the reader decodes the base as negative.

### Daylight saving time after 2099

An ORC `timestamp` column written in a time zone that observes daylight saving time reads the wall clock that the yearly rule of the zone gives, for any year. The zone data of the reader ends in 2099. From 2100 on, the reader repeats the last yearly rule of the zone, and gives the same values as pyarrow, pyorc and the ORC Java reader. `2100-07-01T12:00:00Z` reads as follows:

| Writer zone | Value |
|---|---|
| `America/Los_Angeles` | `2100-07-01T05:00:00` |
| `Europe/Berlin` | `2100-07-01T14:00:00` |
| `Australia/Sydney` | `2100-07-01T22:00:00` |

The JSON text that Iqleb writes for a list, struct or map follows the same yearly rule as the ORC reader. This concerns a `timestamp` with a time zone such as `Europe/Berlin`, which comes from another input format, such as Parquet or Arrow IPC. Its text has an offset: from 2100 on, `2100-07-01T12:00:00Z` in `Europe/Berlin` reads `2100-07-01T14:00:00+02:00`.

### Dates before 1900

The result depends on the writer that the file footer names:

- ORC Java (Hive, Spark) uses the zone rules of Java. Before the first recorded transition of a zone, these use the standard offset of the zone, where `chrono-tz` uses local mean time. For such a file, an instant before `1900-01-01T00:00:00Z` is read with the standard offset of the zone, as the ORC Java reader returns it. `1900-01-01 00:00:00` written in `Asia/Kolkata` reads `1900-01-01T00:00:00`, and `1883-11-17 12:00:00` written in `America/Los_Angeles` reads `1883-11-17T12:00:00`. The Spark 2.4 sample `before_1582_ts_v2_4.snappy.orc` reads `1001-01-07T01:02:03.123456`.
- A file from another writer (ORC C++: pyarrow, pyorc) keeps local mean time, as its own reader does.

### Writer time zone

Every ORC stripe footer carries the Java `TimeZone` ID of the writing JVM. The `orc-rust` reader accepts only IANA names. When it refuses the zone of a stripe, Iqleb reads the footer of that stripe, replaces the zone in memory and lets the reader open the stripe again. The file on disk is never changed.

| Zone in the stripe footer | Result |
|---|---|
| One of the 25 IDs in `java.time.ZoneId.SHORT_IDS` that are not IANA names: `ACT`, `AET`, `AGT`, `ART`, `AST`, `BET`, `BST`, `CAT`, `CNT`, `CST`, `CTT`, `EAT`, `ECT`, `IET`, `IST`, `JST`, `MIT`, `NET`, `NST`, `PLT`, `PNT`, `PRT`, `PST`, `SST`, `VST` | The zone that Java gives the ID. `PST` is `America/Los_Angeles`, with daylight saving time, and `IST` is `Asia/Kolkata` |
| `EST`, `MST` or `HST` | Read as they are, because they are IANA names |
| Empty | `UTC`, also when the file has a `timestamp` column, because an absent zone means UTC to the reader |
| Any other unknown zone, in a file with no `timestamp` column | `UTC` |
| Any other unknown zone, in a file with a `timestamp` column. The custom Java form `GMT+hh:mm` is such a zone | The file is refused as `document-refused` with the code `unsupported-feature`. The sentence names the zone, cut after 64 characters, and never calls the file damaged |

Only a `timestamp` column needs the zone. A `timestamp with local time zone` column is stored as UTC and ignores it.

A file can have a short ID when, for example, a Spark 2.4 JVM was started with `-Duser.timezone=PST`.

### Agreement with other readers

A timestamp read through a short ID reads like the same timestamp under its IANA zone:

- For each of the 25 IDs, a file written by pyorc 0.11.0 (ORC C++) with timestamps in 1950, 1985 and 2020 reads the same in Iqleb as in pyorc.
- In an independent check, 50,000 timestamps from 1950 to 2100 matched.

Before about 1950, a local-mean-time offset can differ from that of another reader, as it can for an IANA zone. Differences against pyorc were seen as late as 1942, for `Africa/Addis_Ababa`.

For a file written by ORC Java, a timestamp before 1900 reads the wall clock that was written. For any other file, agreement with other readers is not guaranteed before 1950, nor after 2100 beyond the yearly rule.

## Decimals

### Footers with no precision

An ORC decimal whose footer records no precision and no scale, as Hive 0.11 wrote them, is read as `decimal(38, 10)`, with the exact digits as text. The Apache files `orc_split_elim.orc` and `orc-file-11-format.orc` are examples.

The first row of `decimal1` in `orc-file-11-format.orc` holds seven fractional digits and reads `12345678.6547456000`. pyarrow reads the same column at scale 6 and prints `12345678.654745`. The two agree on every value of up to 6 fractional digits, and pyarrow drops the rest.

| Footer of the decimal column | Result |
|---|---|
| No precision and no scale | `decimal(38, 10)` |
| No precision and a recorded scale of 0 | `decimal(38, 10)` |
| No precision and a scale that is not zero | Keeps that scale and truncates toward zero, as pyarrow does |
| A precision above 38, or a scale above the precision | Refused |
| A scale that fits only after it is cut to 8 bits, such as 128, 255 or 256 | Refused |

At scale 10, a value with more than 10 fractional digits that are not all zeros would lose digits, and a value that does not fit in 38 digits would overflow. In both cases the file is refused as damaged. The value is never rounded or wrapped.

### Decimal64 layout

An ORC decimal of precision 18 or less that is written as `DIRECT_V2` is read. This is the Decimal64 layout, stored as signed RLE v2 with no secondary stream.

Default writers do not produce this layout. pyarrow 26 and pyorc 0.11 never write it. ORC Java writes it only when the file version `UNSTABLE_PRE_2_0` is selected, which pyarrow reports as `unknown format version UNSTABLE-PRE-2.0`. The Apache ORC examples `decimal64_v2.orc` and `decimal64_v2_cplusplus.orc` are such files.

Iqleb reads a column in this layout only when all of these conditions hold:

- The postscript of the file names the `UNSTABLE-PRE-2.0` file version.
- The column is a decimal of precision 18 or less.
- Its stripe holds a `DATA` stream and no `SECONDARY` stream for it.

Every other set of streams is read as the older layout (a `DATA` and a `SECONDARY` stream) or refused as damaged. A legacy file in which one byte of the kind of the `SECONDARY` stream was changed is therefore refused, and does not print a wrong value.

## Integers

An ORC integer column of file version 0.11 (run-length encoding v1) can hold a run that wraps around the integer range. ORC Java writes one for `-9223372036854775808, 9223372036854775807, 9223372036854775806`. Such a run converts to those values, as the ORC Java reader and pyarrow read them.

## Nested and null values

- A column of type `struct<>`, a struct with no fields, converts to `{}` in JSON, JSON Lines, CSV and Arrow IPC, and to the JSON text `{}` in Parquet. This holds at the top level, inside a list and inside another struct. Null parents stay null.
- A row that is null at the root of an ORC file, as pyorc and ORC C++ write it for a `struct` with null rows, reads as a row of null cells. Every other row stays in place.
- Dictionaries inside a list or a map may hold more entries than the stripe has rows, and the integer statistics of the variants of a union may lie outside the range of the column. ORC Java and ORC C++ write such files, and they are read.
- A column of ORC `uniontype` is refused as `Column '<name>' uses an Arrow type (a union) that Iqleb can't convert yet.`, without the type dump of the library.

## Fidelity notes

A timestamp adds no note, whether it is a top-level column or a leaf inside a list or struct column. The ORC reader itself reads timestamps to the microsecond. A `timestamp` column has no zone to drop, and a `timestamp with local time zone` column already means a UTC instant.

An ORC decimal, a `float32`, or a nested column with a decimal or `float32` leaf adds the same [fidelity note](parquet-arrow.md#fidelity-note) as the other readers. The note appears once per file, however many stripes the file has.

## Memory

The ORC reader makes the charges in this section against the [memory budget](parquet-arrow.md#conversion-memory) of the conversion. They cover stripes, list and map elements, text and the type list.

### Stripes

An ORC stripe is held in memory while it is decoded. Its index and data streams, as stored, are charged three times before they are read: the stream bytes, and two copies that the decoder makes. A stripe of 393 MB holds about 1.2 GB and converts when the memory budget is at least 1125 MiB. Under a lower budget it is refused as `needs-memory`, with the `IQLEB_MEMORY_BUDGET_MB` value that admits it:

`ORC stripe requires 1125 MiB; limit is 1024 MiB`

A stripe whose streams add up to more than 512 MiB is refused as `needs-memory`. The message names the size and the ceiling:

`ORC stripe streams requires 628 MiB; limit is 512 MiB`

This message gives no advice, because the budget cannot raise the ceiling. Re-save the file with stripes under 512 MiB. Hive and Spark write 256 MiB by default. A single stream may be as long as the ceiling.

A stripe footer that contradicts the file is refused as damaged. Examples are stream lengths that do not add up, or that run past the end of the file.

### Lists and maps

Before the decoder opens a stripe that has list or map columns, the reader reads the list and map length streams of the stripe itself. It counts the elements that those columns declare for one batch of rows. Each declared element is charged at a minimum number of bytes that is not zero, before any element is allocated. This charge is in addition to the charge of the stripe.

A stripe that does not fit is refused as `needs-memory` naming the `ORC list elements`, with the `IQLEB_MEMORY_BUDGET_MB` advice, at the default budget and at a lowered one.

The working copies of the scan, which are the stored length stream and its decoded form, are charged to the same budget while the scan runs and released after it. A stream that does not fit is refused with the same message before it is decoded. This also holds for the reads that the reader itself makes of a stripe footer, and of the present streams that it checks before decoding.

A length stream that cannot be read this way is left to the decoder, which refuses it.

### Text

The ORC reader estimates the text of a batch and charges the estimate against the memory budget before the batch is built. It reads a stripe whose estimate is over in smaller batches. A row whose estimate is over is refused as `needs-memory`.

### Wide files

The type list is charged to the memory budget before the footer is decoded, at 1,024 bytes per type, and the charge is held until the schema is planned. A list whose charge does not fit is refused as `needs-memory` naming `ORC type list`, with the wording and the `IQLEB_MEMORY_BUDGET_MB` advice of an over-budget stripe, for `convert` and `inspect`.

The figure of 1,024 bytes rests on these measurements:

| Step | Memory per column |
|---|---|
| Schema parse of `orc-rust`, including its own decode of the footer | About 445 bytes |
| Column plan | About 400 bytes |
| Peak of the two together | Near 850 bytes; 892 MB for the widest list that the entry limit allows (1,048,575 columns) |
| Footer decode by Iqleb | About 210 bytes |

The schema parse of `orc-rust` cannot be bounded from inside it, so the check before it is the bound.

With a 256 MiB budget, a footer of 500,000 or 1,048,575 columns is refused with at most 128 MiB of address space above that of the process. One of 100,000 columns is read within 256 MiB.

## Limits on the footer and metadata

The footer and the metadata section are counted on their raw protobuf bytes, after any decompression and before either is decoded, without allocating per entry.

### Entry limits

Each of these lists in the footer is limited to 1,048,576 entries: stripes, types, user metadata items, column statistics, encryption entries, field names and type attributes. The column statistics of the footer and of every stripe in the metadata section share one limit. A larger list is refused as `invalid-data` under `expected ORC file`:

`the ORC footer or metadata lists <count> <list>, above Iqleb's 1048576-entry limit`

### Structure limits

A list past one of these limits is refused as damaged (`orc-undecodable`):

- The footer lists at most one column statistics entry per type.
- The footer lists at most one subtype reference per type other than the root.
- The metadata section lists at most one stripe statistics entry per stripe. A file whose statistics disagree with its own stripe count is refused as damaged too.
- Each stripe statistics entry lists at most one column statistics entry per type.

A footer with fewer statistics than types, a file with no metadata section, and unknown fields of any wire type convert.

### Type list

The type list is checked once, before the reader opens the file, in a single pass whose cost is proportional to the size of the footer. Every type in the list is checked, including a type that no other type refers to. Each type is looked at once, so a type list in which several types refer to the same children is not walked once per path. The lookup that names the columns of an encrypted file has the same bound, and many encryption variants are not each matched against every column.

A footer whose type list is not a tree is refused as `invalid-data` with the detail tag `orc-undecodable` and the sentence `the ORC reader could not decode this file; it is probably damaged`. This holds for `convert`, `inspect` and `--verify`. The refusal never has the wording of the library (the `foreign` kind of detail). These are the cases:

- A subtype index past the end of the list.
- A type that refers to itself or to an earlier entry, which includes every cycle.
- A type with two parents, or one that lists the same child twice.
- A struct whose field names and subtypes differ in number.
- A list that does not have exactly one child, or a map that does not have exactly two.
- A union with more than 127 variants. This is the limit of the `orc-rust` reader, which refuses a larger union itself.

These checks cover every type before the depth limit is applied, so a footer with such a defect is refused as damaged even when another path of it is deeper than the limit.

A schema that is a valid tree but nests deeper than 32 levels is not damaged. It is refused as `schema-too-deep`, for `convert` and `inspect`.

## Files that Iqleb does not read

### LZO compression

An ORC file whose postscript names the LZO compression is refused as `read-failed`. The message names the codec and the codecs that Iqleb reads:

`Failed while reading 'lzo.orc': the file uses the ORC compression LZO, which Iqleb can't read. It reads uncompressed, zlib, snappy, lz4 and zstd; re-save the file with one of them.`

`--json` carries `detailTag` `orc-codec-unsupported` and `errorFields.codec`. The check reads the postscript before any footer or stripe, so it applies whether the sections are compressed blocks or stored as they are. The Apache file `TestVectorOrcFile.testLzo.orc`, which pyarrow reads, is such a file.

### Root type that is not a struct

An ORC file whose root type is not a struct is a valid ORC file, but not a table. It is refused as `read-failed` with the detail tag `orc-top-level-not-struct`, before the reader opens it, for `convert`, `inspect` and `--verify`:

`Failed while reading '<file>': Iqleb reads ORC files whose root type is a struct; this file's root is bigint`

The message uses the type name of ORC, which is also `root` in `errorFields`. pyarrow says `Only ORC files with a top-level struct can be handled`.

A footer that lists no types is damaged and is refused as `orc-undecodable`, also before the reader opens the file.

### Encrypted files

An ORC file whose footer declares an encryption section with at least one encrypted variant is refused for `convert`, `inspect` and `--verify`, before any stripe is read. Hive and Spark column encryption (ORC 1.6) writes such files. The error kind is `document-refused`, with the `encrypted` code and the stage `orc-footer`.

The message contains:

- The encrypted top-level columns: the first five, and a count of the rest. A column nested in an encrypted column is named by its top-level column.
- The reason: without their keys, the file holds only the masks of the writer, not the data. A mask can be nulls from `nullify`, hashes from `sha256`, or whatever the writer chose.
- A request for an unencrypted copy from the program that wrote the file.

Such a file is refused, and not converted with a note, because a table with an all-null `ssn` column is not the data that the user holds. A note would leave `--fail-on-loss` as the only way to stop the conversion.

An `encryption` section with no variants encrypts nothing, and the file converts. Iqleb never tries a key. The check reads the footer that is already decoded for the other checks, so it costs nothing extra.

## Damaged files

A damaged ORC file is refused as `invalid-data`. The message names the column when Iqleb can find it.

| Cause | Message | Detail tag |
|---|---|---|
| The data of one column is damaged and the rest of the file is intact | `the ORC reader could not decode column 'event_time'; the file is probably damaged` | `orc-column-undecodable`, with `errorFields.column` |
| A byte is damaged anywhere else in the file: the footer, the metadata, a stripe footer, a stream, a compressed block or a dictionary | `'<file>' isn't valid — expected ORC file: the ORC reader could not decode this file; it is probably damaged` | `orc-undecodable` |
| The file is cut short, so its last bytes are not a complete postscript, footer and metadata, as after a download that stopped early | `the file ends early` | `file-ends-early` |
| The footer declares a file-level row count that differs from the sum of the row counts of its stripes | Names both counts, under `expected ORC file` | `read-refused` |

- The last three refusals are the same for `convert`, `inspect` and `--verify`.
- The protobuf (`wire type`, `varint`, `protobuf`), Arrow or deflate wording of the library is never shown.
- The `orc-rust` reader asserts on a root that is not a struct and panics on some damaged stripe data, so Iqleb contains panics around the ORC reader. A contained panic is refused as `orc-undecodable`. The panic text of the library (an assertion expression, an index-out-of-bounds message or a Rust path) is never shown.
- The desktop app shows the details of `orc-top-level-not-struct` and `orc-undecodable` in every interface language.
- A real read failure of the operating system, a type that the reader does not support, an LZO-compressed stream and a memory limit keep their own messages.
- A footer with no file-level row count is not checked against its stripes. With a wrong count, the reader would otherwise convert only the rows that the stripes declare.

### How the damaged column is named

Examples of damage in one column are a `timestamp` `SECONDARY` stream or a `decimal` `DATA` stream with a flipped byte. `orc-rust` reports one error for the whole batch, with no column name. Iqleb therefore decodes the failed stripe again, one top-level column at a time. It names the first column in file order whose decode fails with a damage error. It recognizes that error by its type, never by searching its message.

- When that column is a struct, Iqleb walks its fields as the refusal of invalid text does, and decodes each field with the null rows of the structs around it. It names the first field in file order whose decode fails, with its parent, such as `person.when` or `a.b.when`.
- Every field of a struct is decoded with the null rows of the struct. Null rows that mark more rows than the fields hold therefore make every field fail, and the first field in file order is named, such as `person.id`.
- List items and map keys and values are named by the list or map column.
- A struct whose fields all decode on their own is named by itself.
- The name is printed verbatim, so a column named like another Iqleb sentence does not change the sentence.

The sentence `the ORC reader could not decode this file; it is probably damaged` stays for damage that no single column reproduces. A file that ends early is refused with `the file ends early`, without a column name.

### Present streams

The `PRESENT` stream of a column is the bitmap that marks its null rows. A damaged one is refused naming the column: `the ORC reader could not decode column 'v'; the file is probably damaged` (`detailTag` `orc-column-undecodable`, `errorFields.column`).

`orc-rust` reads a `PRESENT` stream that fails to decode as one with no null rows. That would print values in rows that are null and move later values up. Before the decoder opens a stripe, Iqleb therefore decodes every `PRESENT` stream itself and checks that it holds a bit for each row that the column has:

| Column | Rows expected |
|---|---|
| Top-level column | The rows of the stripe |
| Struct field | The rows that its struct marks present |
| List items, map keys and values | The sum of the list or map lengths |

A stream that ends before that count, or whose last run is cut short, is refused. Bytes after the last needed bit are not read, as the decoder does not read them.

Struct fields are named by their path (`person.id`), and list items and map keys and values by the list or map column. A damaged `PRESENT` stream of the root struct gives `the ORC reader could not decode this file; it is probably damaged`.

A `PRESENT`, `LENGTH` or stripe footer stream that cannot be read or decompressed is left to the decoder, which refuses it.

### Contradictions in the file

A file whose postscript, footer and stripe footers contradict each other is refused as damaged, never read as other values:

- Stream lengths that do not add up to the index and data lengths of the stripe.
- A stream or encoding that is repeated, missing or of a kind that the type of the column cannot have.
- Stripes that overlap or do not end where the metadata starts.
- A footer row count that is not the sum of its stripes.
- Statistics of the wrong number or type.
- A type that nothing references.
- A dictionary with more entries than its data holds.

A dictionary size is decoded 4,096 entries at a time, so a footer that declares billions of entries ends in the damaged-file refusal without allocating for them.

A stripe whose footer repeats information that the file contradicts is refused with the damaged-file sentence:

- A stream entry with no column number.
- A fixed-width column, at any depth, that has a `PRESENT` stream with set bits and no `DATA` stream.
- A string or binary column that has `DATA` or `DICTIONARY_DATA` bytes and no `LENGTH` stream.
- A compressed stream whose 3-byte chunk headers do not tile it exactly.
- A boolean, byte, float or double column whose stripe footer gives it any encoding but `DIRECT`, the only one that those types have in every writer version. Without this check, a flipped bit in a type kind of the file footer could turn an integer column stored as `DIRECT_V2` into a byte column and convert its run-length integers as bytes.

A top-level column of a fixed-width type (boolean, integer, float, date, timestamp or decimal) that lists no `DATA` stream is refused naming the column. The check applies to a stripe whose root has no `PRESENT` stream. The only exception is a column whose `PRESENT` stream is exactly the run-length encoding of one zero bit per row. Without this check, a double column whose only `DATA` stream is relabeled `PRESENT` would convert with every value blank.

A run-length encoded integer run that claims values wider than the integer width of the column is refused with the damaged-file sentence too. Neither such a file nor one with a malformed [type list](#type-list) is read wrongly or ends in a stack overflow.

### Changes that cannot be detected

A type kind that leaves the stored form unchanged still converts, because nothing else in the file differs between the two. Examples are a byte column read as an integer column in a file that stores integers as `DIRECT`, or a change among `SHORT`, `INT` and `LONG`.

The format cannot check the decimal scale stream against the values, so a changed byte there can convert with changed values.

## Implementation

- The `orc-rust` reader is a fork, pinned by `rev` in `Cargo.toml`. The decoding of negative patched bases and of the Decimal64 layout is in that fork. The [dependency policy](../../../engineering/dependency-policy.md) holds the rule for moving the pin.
- The type list check and the other footer checks are Iqleb's own. They run before `orc-rust` opens the file.

## Tests and fixtures

- `core/tests/orc_damaged_column_names.rs` covers the naming of damaged columns. Its `present_streams` module covers damaged `PRESENT` streams.
- `core/tests/orc_wide_footer_memory.rs` covers the memory of wide footers.
- The damaged `decimal_layout_d64_data_as_length.orc` is refused naming column `b`, the column that lost its stream. pyarrow says `DATA stream not found in Decimal64V2 column. ColumnId=2`.

`core/tests/fixtures/orc-hardening/stream-sets/` holds a pyorc file of 1,537 bytes. Five single-byte edits of it change the stream kind of a double column, a stream length, the footer type kind of a decimal and of a binary column, and a subtype id. Each edited file is refused as damaged, through `convert` and `inspect`.

`scripts/orc-fixtures/footer_sweep.py` changes every byte of that file with 12 mutations each and converts each changed ORC file to CSV. When the CSV has changed values, `pyarrow.orc` and `pyorc` read the same changed ORC file. Of the 18,117 files that differ from the original, 5,792 convert with exit code 0 and changed values. `pyarrow.orc` or `pyorc` refuse three of those 5,792. All three are inside the data of the stripe and none is in a footer:

| Offset | Changed value |
|---|---|
| 666 | A timestamp seconds value outside the nanosecond range |
| 704 and 705 | The decimal scale stream, which the format cannot check against the values |
