# JSON and JSON Lines

This page describes how Iqleb reads and writes JSON arrays (`.json`) and JSON Lines (`.jsonl` and `.ndjson`): which files it accepts, how it types columns, numbers and nested values, its limits, and the messages for files it refuses.

## Accepted files

A `.json` input must be a JSON array of objects, or an object that holds one. A `.jsonl` or `.ndjson` input holds one JSON object per line.

### JSON Lines in a .json file

A file with one JSON value per line, as `mongoexport` and the newline-delimited export of BigQuery write by default, is JSON Lines, not JSON. Iqleb refuses it from a `.json` name with a message that says so. There are two ways to read it:

- Name it `.jsonl` or `.ndjson`, and keep any compression suffix: `events.json.gz` becomes `events.jsonl.gz`.
- Pipe it through standard input with `iqleb convert - --from jsonl`.

The advice in the refusal fits the input. For standard input it says `pass --from jsonl`. For a compressed file it names the compressed spelling, such as `.jsonl.gz`, with the suffix that the file already carries.

### An object that holds the array

When the top-level value is an object with several arrays, Iqleb reads the largest array whose items are all objects. An array with a number or text among its items therefore never wins over an array of objects.

Notes report what was not read:

| Note | What it counts | `--fail-on-loss` |
|---|---|---|
| `jsonListsLeftOut` | The other arrays of objects. It names up to 12 of them | Refuses the conversion |
| `jsonMembersLeftOut` | The other members of the object, such as `"version":3` or an array with a number among its items. It names up to 12 of them. A `null` or an empty array is not counted | Accepts the conversion |

Arrays deeper in the file are not counted on their own.

When no array holds only objects, the file is refused. The message names the key of an array, the number of its first item that is not an object, and what that item is, for example `the array under key 'c' holds a string at record 3 rather than an object`. Record numbers count from 1 within that array, as they do for a top-level array. The refusal is plain English in every interface language.

The array that the message names is chosen in this order:

1. The array that holds the most objects.
2. When no array holds an object, the array with the most items, and the first of equally large arrays in the file.

| Input | Refusal |
|---|---|
| `{"results":[1,2],"other":[3]}` | Names `results` and record 1, with `a number` |
| `{"results":[[1],[2]]}` | Names `results` and record 1, with `an array` |
| `{}` or `{"a":1}`, an object with no array at all | `the top-level object contains no array of objects` |
| `{"c":[]}` | Refused as empty input |

### Member names of the top-level object

- A member name with an unpaired UTF-16 surrogate escape, such as `"\ud800"`, is refused with the escape and its line and column, like the same name in a record.
- A member name that repeats another member of the same object, after its escapes are decoded, is refused at the second occurrence with `duplicate key 'name' in wrapper object`, however far it lies from the first.
- Names that differ only in the escape spelling of a different character, or in Unicode normalization, are different names.

Reading the object keeps a 64-bit digest of each name, not the name. Memory grows by about 11 bytes per member, where keeping the names would take about 100. An object of 6,400,000 members adds about 70 MB. A repeated digest is confirmed by reading the names of the file again up to that member and comparing them exactly. Two different names that share a digest are therefore never refused, and a repeat is never missed.

### An array in a .jsonl file

A `.jsonl` or `.ndjson` file whose first non-space byte is `[` followed by `{` or `]` is not JSON Lines. It is refused as `invalid-data`. The message is the one for the line at fault, such as `the line is damaged or not valid JSON` or `expected an object, found an array`, followed by `; if this is a complete JSON array, name it .json to read it`. For a compressed file the advice names `.json.gz`, and for standard input it says `pass --from json`. Iqleb looks no further than the first 4 KiB for the opening bracket.

The advice is conditional because some of these files are still refused after the rename, with the message for `.json`:

- a truncated array;
- an array with an element that is not an object, or with trailing content;
- `[]`.

A last line that has no newline and stops inside a string, a number or a word, or after a colon, gets the message for a [file that ends early](#files-that-end-early) without this advice.

### Other content in a .json file

A `.json` file that is not JSON at all, such as CSV or prose, is refused with `the JSON is damaged or not valid at line 1, col 1. If this is delimited text, name it .csv, .tsv or .psv` (detail tag `json-maybe-delimited-text`).

A valid JSON value that is not an array or object, such as `42` or `null`, is refused with `the top-level value is not an array`.

CSV in a `.jsonl` file and JSON in a `.csv` file get no such advice. The messages are those of the reader that the file name selects.

## JSON and JSONL

The rules in this section apply to `.json`, `.jsonl` and `.ndjson` files, except where a rule names one of them.

### Finding the columns

Before a conversion decodes any values, it reads the whole file once to find all keys and type requirements across all records:

- A field that first appears in the last record is in the output schema.
- Conflicting types are resolved before decoding, to the lowest common denominator.

`iqleb inspect` reads a sample, for speed. Its schema preview can therefore show a narrower column type than a full conversion.

A file whose records have no keys, such as `[{}, {}]` or JSONL lines that each hold `{}`, has no columns. It is refused with `empty-input`, like an empty array or an empty JSONL file. `iqleb inspect` also refuses a file whose first 10,000 records have no keys, even if a later record has one.

### Records with different keys

The table has one column for every distinct top-level key in the file, in first-appearance order, and one row for every record. A record that lacks a key gets an empty cell. Nothing is dropped, reordered or refused because the records share few keys.

The time and the disk space grow with rows times columns, up to the limit of 4,096 columns. For example, a JSONL file in which line i holds only the key `k<i mod 4000>` converts to one row per line and up to 4,000 columns. With 100,000 lines (1.17 MB) it becomes 400 million cells and about 400 MB of CSV.

A conversion adds a `sparseColumns` note when both of these hold:

- The table has at least 16 columns.
- The cells that hold a value are at most one sixteenth of rows times columns. A key that is present counts, a `null` value included.

An example is `Wrote 64 columns, but only 64 of 4,096 cells hold a value: the records share few keys, so most cells are empty.` In the structured detail of the note, `count` is the column count. The note is not a loss, so `--fail-on-loss` does not refuse it, and the output bytes are the same with or without it.

The note needs a complete schema pass over `.json` or `.jsonl` input, which reads every record. `inspect` reads a sample and adds no such note.

### Numbers

A JSON number is typed by how it is written:

| Number | Column type |
|---|---|
| An integer without a fraction or exponent that fits in a signed 64-bit number | `integer` |
| An integer outside that range, such as `18446744073709551615` or `123456789012345678901234567890` | `string` for the whole column. Every number in the column keeps the digits it was written with, so a `1` beside it stays `1`, not `1.0` |
| A number with a fraction or an exponent, and `-0` | `float` |
| A number outside the range of a 64-bit float, such as `1e400` or `1e-400` | `string` for the whole column; see [Numbers outside the range of a 64-bit float](#numbers-outside-the-range-of-a-64-bit-float) |

A column of only `float` numbers is a 64-bit float column. `1e5` in it is stored, and written, as the number `100000.0`, and its digits are not kept as written. Text keeps them only when another value makes the column text. A decimal with more digits than a 64-bit float can hold is read as the nearest float, without the `decimalPrecision` note that a [CSV cell](delimited.md#decimals-with-more-than-15-significant-digits) gets.

Numbers that are stored or written as text keep their source text:

- In a text column, `1e5` stays `1e5` and `2.50` stays `2.50`.
- A number inside a nested value that is written as JSON text keeps its text too.
- A number that is stored as text inside a nested list or object keeps its text, such as `1.50`, `1E+2`, `-0` or `3.14159265358979323846` in `[1.50, "x"]`. This holds in `.json` and in `.jsonl`, whatever other columns the file has and wherever in the file the record sits.

A nested number that stays a float is stored, and written, as a 64-bit float.

### Numbers outside the range of a 64-bit float

A number that a 64-bit float cannot hold is promoted to text, at the top level and inside a list or object:

- Too small: a number whose significand is nonzero but whose exponent is too small, such as `1e-400`, would read as `0.0`. Its column becomes text, and `1e-400` is written as the text `1e-400`. The same literal inside a list or object makes that child text. Zero with any exponent (`0e-999`), `-0.0`, and subnormals such as `5e-324` stay numbers.
- Too large: a finite number above the range, such as `1E400`, `-1e999` or a 400-digit integer, makes its column text and is written exactly as it appears in the file.

Inside a nested value that is written as JSON text, a number that is too large stays a bare number (`{"b":1e400,"e":[-1e999,7]}`), while a string from the file that reads `"1e400"` stays quoted. Inside a struct column it is a text field.

A number above the float range is never the reason for a refusal:

- A record that also holds a duplicate key is refused for the duplicate key, and one with a syntax fault for the fault, in `.json` and `.jsonl` alike.
- The rule also holds in a top-level object that holds the array, in its data array and in every other member, however deeply nested. `{"data":[{"a":1e400}]}` and `{"x":1,"data":[{"a":1e400}]}` convert like `[{"a":1e400}]`, with the number kept as text. `{"data":[{"a":1}],"n":[1e400]}` converts too. A duplicate key or syntax fault beside the number is reported as that fault.

A number that is not valid JSON, such as `01e400`, is refused.

### Nested structures

Nested objects and arrays convert to Arrow structs and lists. Objects that all have the same members, in any order, are written faithfully to Parquet, JSON and JSONL. Flat grids (CSV, TSV, XLSX) hold a nested value as a cell of JSON text.

#### Objects with different members

A struct has the union of the members that its objects have. When the objects of a column, or the objects inside its lists, do not all have the same members, each object is written with every member, and a member that it lacked is written as `null`:

- `{}` beside `{"k":1}` becomes `{"k":null}`, which is also what a real `{"k":null}` becomes.
- `[{"a":1}]` beside `[{"b":2}]` becomes `[{"a":1,"b":null}]` beside `[{"a":null,"b":2}]`.

The conversion adds a `valueDetailLost` note that names each such column once, for example `Lost detail in columns: o nested -> members missing from some objects are written as null`. Parquet and Arrow IPC output still hold real structs. A member that is `null` in one object and a number in another is not a missing member and adds no note.

#### Mixed types

When the items of a list mix numbers, booleans and text, in one record or across records, the list keeps its structure and those values are stored as text. The same holds for an object when one of its fields mixes these types across records. This applies to both `.json` and `.jsonl` files:

- `[1, "x", true]` becomes `["1", "x", "true"]`.
- `{"size": 1}` beside `{"size": "L"}` becomes `{"size": "1"}` beside `{"size": "L"}`.

A column that mixes scalars with objects is written as cells of JSON text.

#### Columns written as JSON text

Up to 32 levels of nesting are kept as structs and lists. A column is written as JSON text instead when it holds:

- a value nested deeper than 32 levels;
- an object, or a union of objects, with more than 4,096 distinct member names at one place, such as per-row identifiers used as member names;
- a nested value beside a plain one at the same place.

Each cell is then the value exactly as written, and numbers keep their source text, so nothing is lost. However, JSON, JSONL, Parquet and Arrow IPC output hold a string where a shallower value holds a struct or list, and `inspect` reports `string`.

The conversion adds a `typeNormalized` note that names each such column, for example `Changed column types: a nested -> JSON text (nests deeper than 32 levels, has more than 4096 distinct members in one object, or mixes nested and plain values)`.

Parquet and Arrow IPC input refuse a column deeper than 32 levels instead, because a file that deep is more likely crafted than exported.

#### The nesting limit of the parser

A JSON or JSONL record nested more than about 126 levels, or a `.json` file of nothing but arrays nested more than 128 levels, is refused as invalid, whatever the column. The file is valid JSON that the recursion limit of the parser cannot read, so the message does not call it damaged: `the JSON is nested deeper than the parser's recursion limit allows`.

- For `.json` the detail tag is `json-nested-too-deep`, which has no parameters.
- For `.jsonl` the same text takes the place of `the line is damaged or not valid JSON`, with the detail tag `jsonl-line-not-json`.

### Text encoding

JSON and JSONL input must be UTF-8. A UTF-8 byte order mark is accepted and stripped. The setting `--input-encoding` does not apply to JSON and JSONL, so the advice for any other encoding is to save the file again as UTF-8.

These inputs are refused as `invalid-data`, with the encoding named:

- A file with a UTF-16 or UTF-32 byte order mark, or a byte that is not valid UTF-8. The message names the line where one is known. In a `.json` file, a byte that is not valid UTF-8 gets this refusal wherever it sits, including inside an object key and between values, and not a JSON syntax error.
- A file that looks like UTF-16 or UTF-32 without a byte order mark. The message names `UTF-16LE`, `UTF-16BE`, `UTF-32LE` or `UTF-32BE` "with no byte order mark" (`detailTag` `not-utf8`).

#### UTF-16 and UTF-32 without a byte order mark

The first check looks at the first two code units. The file is UTF-16 when they are a JSON start character (`[`, `{`, space, tab, line feed or carriage return) and a second character from U+0001 to U+00FF, in UTF-16LE layout (`5B 00 7B 00`) or UTF-16BE layout (`00 5B 00 7B`). The characters that follow do not matter, so text with `一` (U+4E00) or an ideographic space (U+3000) is named correctly.

Otherwise the positions of the NUL bytes in the first 1,024 bytes decide:

| NUL bytes are at | Amount | Named as |
|---|---|---|
| Only odd offsets | See below | `UTF-16LE` |
| Only even offsets | See below | `UTF-16BE` |
| Three of every four offsets, with none at the fourth | At least half of the first 1,024 bytes | `UTF-32LE` or `UTF-32BE` |

For UTF-16, there must be at least two NUL bytes, and one of these must hold:

- The NUL bytes make up at least a quarter of the first 1,024 bytes.
- At least three quarters of the bytes at the same offsets, odd or even, are control bytes other than tab, line breaks, vertical tab and form feed.

An extra check extends the UTF-16 rule to scripts such as Devanagari, Tamil and Malayalam. With two or more NUL bytes, at only even or only odd offsets, it counts all control bytes toward the three-quarter threshold when it finds both of these:

- a UTF-16 line feed;
- at least two code units with a high byte from 9 to 13 and a low byte other than tab, line feed or carriage return.

The extra check skips these samples:

- a sample in which a CR LF pair starts at a low byte position;
- a tab-separated sample with at least two rows, consistent column counts and no bare CR, when it has CR LF line endings;
- a tab-separated sample with at least two rows, consistent column counts and no bare CR, when it has a cell containing only a NUL while some tab or line feed byte shares its two-byte unit with a byte of 32 or more. In UTF-16 a tab and a line feed pair with NUL, so the NUL between two of them is not a cell.

At the 1,024-byte limit, the last partial row of a tab-separated sample can have fewer columns or end between CR and LF.

A NUL byte inside a string, or in a file that is otherwise UTF-8, is not affected by the checks for a missing byte order mark.

### Surrogate escapes

A character above U+FFFF that is written as a UTF-16 surrogate-pair escape, such as `\ud842\udfb7` for U+20BB7, reads as that character. Python's `json.dumps` and the `to_json` function of pandas write this form by default. It is read in every JSON and JSONL path, in values, list items, object members and keys, with uppercase or lowercase hex digits.

A surrogate escape that is not half of a valid pair cannot be stored as UTF-8:

- a high surrogate that no low one follows, as in `\ud83d` at the end of text cut in the middle of an emoji, or before `\u0041`;
- a low surrogate on its own;
- a low surrogate followed by a high one.

Python's `json`, pandas and `JSON.parse` accept such an escape, and JavaScript's `JSON.stringify` writes it for a lone surrogate. DuckDB and `jq` refuse it. Iqleb refuses the file as invalid data and does not substitute U+FFFD, in line with the rule that no replacement character is ever substituted for undecodable text. This applies to values, list items, nested members and keys alike.

The message names the first such escape and the line and column of its backslash, for example ``remove or replace the unpaired UTF-16 surrogate escape `\ud83d`, which can't be stored as UTF-8, at line 2, col 18``. Remove or replace that escape and convert again. The wording of the parser ("unexpected end of hex escape", "lone leading surrogate") is not shown for it.

### Writing NaN and infinity

JSON has no number for NaN or infinity. A NaN, `inf` or `-inf` is written as the string `"NaN"`, `"inf"` or `"-inf"` in a float column (`float16`, `float32` or `float64`), and inside a list, struct or map column at any depth. Nested JSON text uses the same strings. A reader sees such a column as text, because numbers and strings are mixed in it.

The conversion succeeds and adds one note of the kind `nonFiniteAsText`:

- It names each affected top-level column and counts its non-finite cells. Nested cells are counted under the column that holds them.
- The text lists the first 12 columns, with each name cut to 40 characters, and counts the rest (`and N more`).
- In the structured detail, `columns` carries every column name and `count` the total number of cells. `--json` reports the text in `notes`.
- A float column or nested column without non-finite values adds no note.
- The note does not change the bytes that are written.

`--fail-on-loss` refuses these conversions.

Other outputs treat the values as follows:

| Output | NaN or infinity inside a nested column | NaN or infinity in a top-level float column |
|---|---|---|
| CSV, TSV, PSV, delimited text | The column is written as JSON text, so the value becomes the same string inside that text cell. It adds the `nonFiniteAsText` note, counted per top-level column, and `--fail-on-loss` refuses the conversion | A bare `NaN`, `inf` or `-inf`, not counted in this note |
| XLSX, ODS | Written and noted as in the delimited outputs, and refused by `--fail-on-loss` | Noted as `nonFiniteEmptied`, not counted in this note |
| Parquet, Arrow IPC | The nested floats are kept, without a note | The floats are kept, without a note |

### Tables without rows

A table with columns and no rows is written to `.json` as `[]` and to `.jsonl` as an empty file. Such a table can come from Parquet, Arrow IPC, Avro, ORC, a CSV or TSV with only a header, or a workbook with only a header row.

Neither output holds a key, so the column names, their number, order and types are not stored. The conversion succeeds and reports an `emptyTableColumnsNotStored` note on the command line, in the `notes` of `--json` and in the desktop app. The note lists the columns and says to use CSV, TSV, Parquet, Arrow or XLSX to keep them. Writing the same table to `.csv`, `.tsv`, `.xlsx`, `.parquet` or `.arrow` keeps its columns. A table with rows carries no such note.

Iqleb refuses these files with `empty-input` when it reads them back, as it does any empty array or empty JSONL file. `--verify` therefore fails them with `verify-read-failed` and does not print `✓ verified`.

### Limits

A file over one of these limits is refused and does not exhaust system memory. The member limit is the exception: a column over it is [written as JSON text](#columns-written-as-json-text).

| Limit | Value | On input | On output to `.json` and `.jsonl` |
|---|---|---|---|
| Fields | 4,096 | Distinct top-level fields | `json-field-limit` for a table with more columns |
| Members | 4,096 | Distinct member names that an object inside a column keeps as a struct, counted over the union of every object in the column | No limit of its own |
| Metadata | 1.0 MiB (1,048,576 bytes) | Combined field names and nested structure descriptors | `json-schema-limit` for a table whose column names total more |
| Record | 16.0 MiB (16,777,216 bytes) | One JSON object, or one JSONL line without its line break | `json-record-limit` for a longer record |

Sizes in refusals are binary and use KiB, MiB and GiB.

The output limits equal the input limits for fields, column names and records, because Iqleb could not read a larger file back and `--verify` could not check it. The writer shares the constants of the reader.

#### Too many columns

For `.json` and `.jsonl` output, a table with more than 4,096 columns, from Parquet, Arrow, ORC, Avro, a wide CSV or any other input, is refused with `json-field-limit` before the output file is created. The message names the column count and suggests CSV, Parquet or Arrow. The check reads only the schema. For a delimited-text input the column count comes from the header, before the body is read. A table of exactly 4,096 columns converts and verifies.

#### Long column names

For `.json` and `.jsonl` output, a table whose column names total more than 1,048,576 bytes is refused with `json-schema-limit` before the output file is created. The message names the total in bytes and the 1.0 MiB limit, and suggests CSV, Parquet or Arrow. An existing destination is left untouched. The check also applies to MessagePack, BSON and CBOR output, whose readers share the limit, and it reads only the schema. A table whose names total exactly 1,048,576 bytes, such as 4,096 columns of 256-byte names, converts and verifies.

The nested structure descriptors are not counted when a file is written, because the count of the reader depends on which members the rows hold. A conversion that passes can therefore still be refused on reading back by `--verify`.

#### Large records

In a `.json` file that is an object holding the data array, the record limit applies to each record and to each other member that is not an array. Such a member is refused by its key, with a message that begins `the value of the top-level member 'notes' is larger than the 16.0 MiB safety limit`. An array that sits beside the data array can be any size in total, because Iqleb reads past it one item at a time and does not hold it in memory.

On output, the limit applies to the compact JSON text of a record. Key names, quotes and escapes are included, so a quote or control character in a cell counts two to six bytes. A record of more than 16 MiB is refused with `json-record-limit`. The message names the record number, counted from 1, its encoded size and the limit, and suggests Parquet, Arrow or CSV. A record of exactly 16 MiB converts and verifies. Parquet, Arrow, CSV and the other writers have no such limit.

The writer encodes each record once, in memory, and keeps at most 16 MiB of it. A record over the limit is refused before a byte of it is written. The output is published through the usual temporary file, so a refused conversion leaves no output and leaves an existing file at the path untouched. Output streamed to `-` has already sent the records before the refused one.

### Memory for nested values

Two charges count against the memory cap of the conversion (see [conversion memory](parquet-arrow.md#conversion-memory)). A file that does not fit is refused as `needs-memory`. Set `IQLEB_MEMORY_BUDGET_MB` to raise the cap.

#### Values inside lists

The lists, objects and values that sit inside another list in a JSON or JSONL record are charged while the record is read, before the batch is built, for every target and for `inspect` alike. The charge is per element and rises with the nesting depth:

- An element of a flat list of scalars is charged too.
- A member of a plain object that is not inside a list is not charged.
- An object with no members costs what an empty list does.
- A record with a value in a nested column is also charged for its text columns.
- A record whose nested values all go into columns written as JSON text is not held for the batch.

The charge is held until the batch built from those records is complete. The records that `inspect` reads to infer the schema are held until their first batches are built. The sample cell that `inspect` shows for a nested column is rendered only as far as the length it is shown at, whatever the reader, so it adds no state beyond that length.

A record that does not fit is refused with the sentence that other memory refusals use: ``JSON nested-list state requires N MiB; limit is M MiB``. M is the cap and N is the charge at the point where the record passed it, so the record needs at least that much.

The rates are set from the memory that a record of each shape was measured to need. They err on the high side for many shapes, so under a small cap a file can be refused that would have converted:

- Lists inside lists, lists inside objects inside lists, and many records that each hold such lists are charged up to about three times what they use, most for lists of eight to sixteen booleans or nulls.
- A list of more than a few elements is charged too much for every kind of scalar: integers, booleans, nulls, floats and strings. Lists of sixteen floats or strings, or of sixteen elements inside object members, are charged about one and a half times what they use.
- A few shapes are charged a little less than they use: a list of one float or string inside a list, and a list of objects with float or string members.

When you size `IQLEB_MEMORY_BUDGET_MB` for such a file, allow for the charge, not for the memory that the file uses.

A JSON Lines file whose columns are flat or typed from the file is decoded without a record tree. Its list elements are charged as the bytes of each record are read, before the batch is built, at a rate set from measurement. The charge is per list element, so a record of a few million list elements needs a memory cap that allows for it. The refusal and the Parquet limit per record are the same as for the other paths. The output bytes of a file that converts under the default cap do not depend on this charge.

For a Parquet target the reader also bounds the charge of each record by a limit derived from what the Parquet writer admits for one row of the schema of the file. The reader therefore refuses a record that the writer cannot write. The bound is per record, not per batch, so a record that the writer can write converts. The refusal uses the same sentence, in which M is that bound per record and not the cap. The row group check of the Parquet writer still applies once the batch exists.

#### Cells for object members

A nested column is built as a table. Every record, and every item of a list of objects, gets a cell for each member name that the column holds at that place, whether or not it holds that member. Those cells are charged before the batch is built. A batch that does not fit is refused with ``JSON nested-object batch requires N MiB; limit is M MiB``.

## Damaged and invalid files

`convert` and `inspect` give the same sentence for a damaged `.json` file. The sentence names the position and never quotes the parser. These faults have their own sentences instead: a comment, a cut inside a string, number or word or after a colon, a bare `NaN` or `Infinity`, and a data array key that is not found, all described below; an unpaired surrogate escape (see [Surrogate escapes](#surrogate-escapes)); and nesting that is too deep (see [The nesting limit of the parser](#the-nesting-limit-of-the-parser)).

| File | Message | Kind | Detail tag |
|---|---|---|---|
| `.json` | `the JSON is damaged or not valid at line 1525, col 24` | `invalid-data` | `json-damaged`, with the parameters `line` and `col` |
| `.jsonl` | `the line is damaged or not valid JSON` at its line and column | `invalid-data` | `jsonl-line-not-json` |

The `.json` sentence covers a file with a flipped byte and a file that was cut:

- a missing or misplaced `,`, `:` or quote;
- a bad escape or number;
- a raw control character in a string;
- a misspelled `true`, `false` or `null`;
- a leading, doubled or trailing comma, and a missing comma between elements;
- content after the root value.

Between the members of a top-level object that holds the array, a few faults have sentences of their own, each with its line and column: `expected ':' after an object key`, `expected a string key in the object`, `invalid object key` and `expected a value`. When the key of the data array is not found in the top-level object, the message is `the wrapped array key was not found`, without a position.

A `.jsonl` message gives the position in the file, whether the file is read on one thread or in parallel ranges. An example is `'data.jsonl' isn't valid — expected JSONL: the line is damaged or not valid JSON at line 3, col 6`.

### NaN and Infinity as bare words

A bare `NaN`, `Infinity` or `-Infinity` is not JSON, because RFC 8259 has no such token. A JSON or JSONL file that holds one, as Python's `json.dumps` writes by default, is refused and not read as a float. The message names the token, its line and column, and the fix:

- JSONL: ``'scores.jsonl' isn't valid — expected JSONL: `NaN` isn't a JSON value; write null instead, or pass allow_nan=False to Python's json.dumps at line 2, col 20``
- A JSON array: ``'scores.json' isn't valid — expected JSON: `NaN` at line 1, col 46 isn't a JSON value; write null instead, or pass allow_nan=False to Python's json.dumps``

The string `"NaN"` is an ordinary string and is read as one.

### Control characters in strings

A raw control character inside a JSON string, a line feed included, is refused at its own line and byte column, both counted from 1. This is the position that Python's `json` module reports. `[{"a":"x<LF>y"}]`, where `<LF>` is a raw line feed, is refused `at line 1, col 9`. A backslash before a line feed is reported at the backslash. The same holds in the string of a member beside the data array, in a nested array item and in a nested object.

In a `.jsonl` file a raw line feed ends the line, so the string is reported as not closed before the end of the line.

### Comments

JSON has no comments, so a `//` or `/* */` comment is refused and named: ``JSON has no comments; remove the `//` comment at line 1, col 1``, with ``/* */`` for a block comment. This holds wherever the comment sits: before the array, between elements or members, inside a record, or on a `.jsonl` line, which keeps its line and column.

A comment at the top of a `.json` file does not get the [advice about delimited text](#other-content-in-a-json-file). That advice is for content such as CSV, markup and prose.

### Files that end early

A `.json` file that ends inside a string, a number or a word, or right after a colon, is refused with what was open and where the file ends:

| The file ends | Example message |
|---|---|
| Inside a string | `a string is not closed before the end of the file at line 1, col 11` |
| Inside a number | `a number is not finished before the end of the file at line 1, col 9` |
| Inside `true`, `false` or `null` | `a word such as true, false or null is not finished before the end of the file at line 1, col 10` |
| Right after a colon | `a value is missing after the colon before the end of the file at line 1, col 7` |
| Between the records of a top-level array | `the array is not closed before the end of the file` |

The first four messages apply to a record in an array and to a member beside the data array alike, with these exceptions in a top-level object that holds the array:

- A file that ends right after the colon of a member of that object is refused with `expected a value` and the position.
- A file that ends inside a number or word that is itself the value of such a member, or a direct item of an array that is the value of such a member, gets the sentence for damaged JSON.
- A file that ends between the records of the data array is refused with `an array is not closed before the end of the file`.
- A file that ends between the members of that object, or after the last one without the closing `}`, is refused with `the object is not closed before the end of the file`.

A damaged `.jsonl` line that a newline follows keeps its line and column. It uses the messages for an open string, number, word or colon with "line" in place of "file", for example `a string is not closed before the end of the line at line 1, col 9`. A line cut after a finished value says `the record is not closed before the end of the line`.

The last line of a `.jsonl` file, with no newline after it, that ends inside a record is a file cut short. It is refused as `the file ends early, so it looks incomplete; download or copy it again` (`file-ends-early`).

## Implementation

The reader decodes JSONL by one of these paths:

| JSONL input | Decoder |
|---|---|
| A conversion in which every column is flat | Iqleb's own line decoder, which passes a block that it cannot decode to the streaming `arrow-json` decoder |
| A conversion with nested columns that are consistently typed, and `inspect` of a file whose columns are all flat or consistently typed | The streaming `arrow-json` decoder |
| A file with a column of nested values that is written as JSON text | A record tree built with `serde_json` |

The `arrow-json` decoder, in the pinned version 59.3.3, decodes a surrogate-pair escape incorrectly for every character in an even plane (planes 2, 4, 6, … 16). Its function `char_from_surrogate_pair` joins the two halves with `|` where `+` is needed, so the code point comes out 0x10000 too low.

Before the bytes reach that decoder, the JSONL reader rewrites each valid escaped pair (`\uD800`–`\uDBFF` then `\uDC00`–`\uDFFF`) to the literal UTF-8 character. It uses a bounded streaming adapter:

- The adapter keeps newlines, so line numbers do not move.
- It pairs a backslash with the byte after it, so `\\` followed by `ud842` is never read as an escape.
- It holds back a pair cut across a read boundary until its twelve bytes are in.
- It passes a lone surrogate through as it is, and the file is then refused.

The discovery pass and `.json` files use `serde_json` to decode the pair, which needs no rewrite.

## Tests and fixtures

- `core/tests/json_damage_wording.rs` flips and truncates a small `.json`, a `.json` with the array inside an object, and a `.jsonl` at every byte. It asserts that none of the phrases of the parser appears and that the detail tag is never `foreign`.
- `core/tests/json_recursion_limit_wording.rs` pins both messages for the nesting limit of the parser. The `bracket-depth-two-hundred-thousand` and `top-level-arrays-two-hundred-thousand` hostile-replay cases expect them.
