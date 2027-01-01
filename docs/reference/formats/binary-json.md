# MessagePack, BSON and CBOR

This page describes how Iqleb reads and writes MessagePack (`.msgpack`, `.mpk`), BSON (`.bson`) and CBOR (`.cbor`): the accepted shapes, the type mapping, the refusals, the limits and the output layout.

The three formats are binary encodings of the same record shapes as JSON and JSON Lines, and they belong to the same family of tabular formats. Each converts to the other two and to any other tabular format. A conversion never edits a value, and it runs entirely on your computer.

## Input shapes

| Format | Accepted shapes |
|---|---|
| MessagePack | One array of maps, or a stream of top-level maps. |
| CBOR | One array of maps (definite or indefinite length), or a CBOR sequence of top-level maps. A leading self-describing tag (55799) is accepted. |
| BSON | A stream of documents, as `mongodump` writes them. A single document is a stream of one. |

These inputs are refused:

- a record that is not a map;
- a file that holds any other shape;
- data after the end of the array;
- an empty file or an array with no records, because there is no data to convert.

The schema is found in the same way as for JSON:

- A conversion reads every record once before it writes. `inspect` reads the first 10,000 records.
- Columns keep the order in which they first appear.
- A member that is missing from a record is null.
- Nested maps and arrays follow the [nested-value rules](tabular/json.md#nested-structures) of JSON.
- If a record that `inspect` reads after the sample holds a key that the schema does not contain, the read stops with an error that names the key and the record. `inspect` does not read the whole of a large file, so it does not see keys in records beyond those it reads.

## Types

| Source value | Column |
|---|---|
| Integers of every width (MessagePack `fixint` to `int64`, CBOR major types 0 and 1, BSON int32 and int64) | integer (64-bit) |
| An unsigned integer above 9223372036854775807, or a CBOR negative integer below -9223372036854775808 | text with the exact digits |
| Floats (MessagePack float32 and float64, CBOR half, single and double, BSON double) | float |
| Strings | text |
| Booleans | boolean |
| Null (CBOR `undefined` reads as null) | null |
| Binary (MessagePack `bin`, CBOR byte string, BSON binary of any subtype) | binary |
| Timestamps (MessagePack timestamp extension, BSON datetime, CBOR tag 1 and tag 0 date-time text) | timestamp, microseconds, no zone |
| BSON ObjectId | text, 24 lowercase hexadecimal digits |
| BSON Decimal128 | text with the exact decimal value (`1.50`, `123.45`, `-5E-9`, `Infinity`, `NaN`) |

For the legacy BSON binary subtype 2, the inner length must match the number of bytes that follow it. Only those bytes form the value.

### Columns that mix kinds

A column that mixes kinds follows the JSON widening rules: integer with float is float, and anything else becomes text. In a text column:

- binary is written as `base64:` followed by the Base64 text, as binary columns are elsewhere in Iqleb;
- a timestamp is written as `2023-11-14T22:13:20`.

Only top-level columns can be binary or timestamp columns. Binary and timestamp values inside a nested map or array are kept as that text, because the types of a nested column come from the JSON rules.

### Timestamp precision on input

A timestamp is read to the microsecond. BSON milliseconds are exact in the column. Digits below a microsecond, such as the nanoseconds of a MessagePack timestamp, are truncated. A value outside the range of microsecond timestamps is refused.

## Refused values

A value that the JSON adapters cannot represent is refused with its record number and byte offset. It is never read as another value. These values are refused:

- a map key that is not a string, and a key repeated in one map, at any depth;
- NaN and infinite floats;
- a MessagePack extension other than the timestamp extension (-1);
- a CBOR tag other than 0, 1 and the self-describing tag, which includes the big-number tags (2 and 3) and decimal fractions (4);
- a CBOR tag 0 that does not hold an RFC 3339 date-time, and a tag 1 that does not hold an integer or a float;
- a BSON element type other than double, string, document, array, binary, ObjectId, boolean, datetime, null, int32, int64 and Decimal128. Regular expressions, JavaScript, internal timestamps, `MinKey`, `MaxKey`, symbols and the deprecated types are therefore refused;
- text that is not valid UTF-8.

## Limits

| Limit | Value |
|---|---|
| One record (map or document) | 16 MiB, the JSON record limit; the writers apply it too |
| Values in one record | 1,048,576 |
| Nesting depth | 128 |
| Columns | 4,096, the JSON field limit |

Declared lengths are checked against the bytes that the file has left before anything is allocated. A length prefix beyond the file, an array of four billion elements and a string of four gigabytes are refused immediately, in constant memory.

A CBOR array, map or string of indefinite length is read within the same record limits. An item of indefinite length that is never closed is refused when the file ends; it does not hang the reader.

The decoded records of a batch count toward the memory budget of the conversion. A batch ends early when its records hold much memory.

## Output

| Format | Layout |
|---|---|
| MessagePack | One array of maps. The array header is written first, and its count is filled in when the last row is done. |
| CBOR | One indefinite-length array of maps. |
| BSON | One document per row, back to back. |

Columns keep their order. Binary columns are written natively: `bin` in MessagePack, a byte string in CBOR and binary subtype 0 in BSON.

### Timestamps

Timestamp columns of every unit and zone are written natively:

- MessagePack writes the shortest timestamp extension that holds the value (32, 64 or 96 bit), with nanosecond precision.
- CBOR writes tag 1 with integer seconds, or with float seconds when the value has a fraction and the float reads back as exactly the same microseconds. If the float would shift the instant by half a microsecond or more, or lose digits when it is read back, CBOR uses tag 0 with RFC 3339 text. When that text would need a year outside 0000 to 9999, the conversion stops with an error.
- BSON writes a datetime in milliseconds, so a value with digits below a millisecond is truncated. A `timestampPrecision` note then names each affected column and counts its values, and `--fail-on-loss` refuses the conversion. Whole milliseconds add no note. A zone is not stored: the instant is written.

### Other columns

All other columns are written as the JSON writers render them:

- Dates and times are text, and decimals are text with their exact digits.
- Nested columns are maps and arrays.
- A BSON integer is int32 when it fits and int64 otherwise. An unsigned 64-bit value above the signed range is written as text.
- NaN and infinity are written as the text `NaN`, `inf` or `-inf` and counted in a note, as the JSON writers do. A reader then sees that column as text.

### Empty tables and output refusals

A table with no rows is written as an empty array, or as an empty file for BSON. It carries a note that the columns are not stored.

The following outputs are refused:

- a BSON output with a NUL byte in a column name, because a BSON name cannot hold one;
- an output name with a compression suffix, because these outputs are never compressed;
- standard output, as for Parquet and Excel.

## Round trips

JSON Lines converted to any of the three formats and back is value-identical for the types they share: integers (including `-9223372036854775808` and `9223372036854775807`), floats, text, booleans, null, and nested maps and arrays.

Other types differ as follows:

- JSON has no binary or timestamp columns, so these come back as `base64:` text and ISO text.
- A BSON datetime keeps milliseconds.
- A nested binary or timestamp value is text.
- BSON ObjectId and Decimal128 read as text and are written back as text.

## Implementation

### Why no library is used

The readers and writers are Iqleb's own code and add no dependency. The [dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency) prefers to build small, well-specified formats in-house. These crates were evaluated:

| Option | License | Assessment |
|---|---|---|
| `rmpv` 1.3.1 (with `rmp` 0.8.15), MessagePack | MIT, MSRV 1.85 | Qualifies on license, MSRV and `cargo xtask deny`. A patent position is not confirmed from a primary source. Iqleb's reader and writer are 399 lines. |
| `bson` 3.1.0 | MIT, MSRV 1.81 | Does not compile without the `compat-3-0-0` feature. Brings `ahash`, `bitvec`, `indexmap`, `rand`, `serde_bytes`, `simdutf8`, `time`, `uuid` and more. Iqleb's reader and writer are 328 lines. |
| `ciborium` 0.2.2 | Apache-2.0, MSRV 1.58 | Present only through a development dependency of `bench`; using it in the product changes `Cargo.lock`. Iqleb's reader and writer are 401 lines, including indefinite lengths and the limits above. |

The line counts are from the evaluation. The three formats shared 447 further lines: record input and limits, the driver and the writer's cell extraction. With all three crates added, `cargo xtask deny` reported `advisories ok, bans ok, licenses ok, sources ok`, and the lock file grew by 127 lines.

### Fuzzing

`core/fuzz` holds a target for each reader: `msgpack_read`, `bson_read` and `cbor_read`. Their seeds cover every refusal of the readers on this page, and `core/tests/malformed_inputs` replays them on the stable toolchain.
