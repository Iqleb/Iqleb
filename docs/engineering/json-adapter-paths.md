# JSON adapter paths

This page describes the two adapters that read JSON arrays and JSON Lines: what each one does, which rules its scan has to hold, what it charges to the memory budget, and how it keeps its error messages.
The adapters share a schema but not a decode path.
Schema discovery, the pass that runs before either adapter decodes anything, is described in [`json-schema-discovery.md`](json-schema-discovery.md).

## The two adapters

A `.json` input is an array of objects. It can be wrapped in a top-level object, whose largest array of objects is then the data. `ArraySplitter` in `core/src/read/json/splitter.rs` frames that array one element at a time.

A `.jsonl` input is one object per line. `core/src/read/jsonl.rs` and the modules under `core/src/read/jsonl/` split the lines with `memchr`.

The columns of a conversion decide which path decodes the records:

| Columns | JSON array | JSONL |
|---|---|---|
| Every column is an integer, float, boolean or text column, and no nested value is written as JSON text | `FlatSchema` ([flat tables](#flat-tables)) | `FlatSchema` |
| At least one nested column, and no nested value is written as JSON text | A visitor over `serde_json` walks the members of the element and appends each value to the Arrow builder of its column as it is parsed | `arrow::json::Decoder` reads the bytes directly |
| At least one column writes nested values as JSON text | Each element is parsed into a record tree first, and the batch is built from the tree | Each line is parsed into the same record tree |

`JsonColumns::needs_value_stringify` selects the last row. It applies to a column that mixes a nested shape with scalars, that nests deeper than 32 levels or has [too many members](json-schema-discovery.md#bounds-on-a-struct) for a struct, or that holds nested values and is forced to text.

The record tree (`Record`, made of `Json` values) keeps the source text of numbers; see [Number literals](#number-literals).

`inspect` never uses `FlatSchema`. The sections after [Flat tables](#flat-tables) describe the paths of tables with a nested column or nested values written as JSON text, and of every `inspect`.

The same records can therefore cost different amounts, depending only on how they are framed. `bench/benches/json_adapters.rs` measures that difference: it writes each record shape twice, with byte-identical record text, and converts both files.

## Flat tables

`FlatSchema` in `core/src/read/json/columns.rs` appends each value to the Arrow builder of its column in one scan of the text, without a tape or a tree:

- It expects each name to be one of the next four columns after the one before it and compares the raw bytes. It looks the name up in a map only when that fails.
- In a float column, an integer of at most 2^53 is converted directly. A decimal whose digits without the point are at most 2^53 is divided by an exact power of ten, which gives the nearest double. Any other number goes to the parser of the standard library.
- A text column keeps the source text of a number.

Discovery has already refused every malformed record, so this decoder does not explain errors. A block that does not fit the schema needs a file that changed between the passes:

- JSONL blocks and framed elements are decoded again by the adapter's own path, and the error of that path is the one reported.
- A split array reports that the file changed.

### Workers

The grant of a conversion is the CPU slots and the memory it is admitted with; see [allocation policy](resource-pools/1-allocation-policy.md#optional-stages). `json/ordered.rs` decodes blocks on the CPU slots of the grant that the Parquet encoder does not use, with at least one and at most 16 workers, and returns them in file order. The workers share one reader under a lock, so a file is read and decompressed once and only the decoding is shared out.

At one time, at most two blocks more than there are workers are held, and at most 64 MiB together, unless one block alone is larger, such as 8,192 rows of a very wide table. In the decode pass a block counts as twice its text plus 16 bytes for each cell.

### Blocks

What a block is depends on the framing:

| Input | Block |
|---|---|
| JSONL | As many lines as one batch has rows, or 8 MiB, which is where the sequential reader also ends a batch |
| JSON array that can be split | About 1 MiB of text that ends at the end of a record |
| Any other JSON, such as an array inside an object, or an array whose split was not tried or not accepted | Elements framed one by one by `ArraySplitter` |

A plain JSONL file of 8 MiB or more whose grant has [text-decoding workers](resource-pools/1-allocation-policy.md#text-decoding-workers) is split into byte ranges by `text_parallel` instead, with the same decoder. [Intra-file parallel reading](large-files/1-streaming-and-parallel-reading.md#intra-file-parallel-reading-csvtsvpsvtxt-jsonlndjson) lists the conditions.

### Splitting an array

A part of an array ends after `},` and a line break, or before a `{` that follows `},` on the same line. Nothing checks whether that place is inside a string or a nested value, because a wrong cut leaves a part that the scanner does not accept.

`ArrayBlocks` in `json/array_blocks.rs` tries the split when discovery [runs in blocks](json-schema-discovery.md#discovery-in-blocks). If every part is accepted, the parts are whole records and the decode pass cuts at the same places.

The rows are then joined into batches of 8,192, so a file gives the same batches, and the same Parquet bytes, on one core as on many. This needs records short enough that a batch ends by its rows and not at 16 MiB of text. Discovery measures that.

Records are framed one by one in these cases:

- The records are too long for a batch to end by its rows.
- A block holds more than 16 MiB of cells, such as many short records over hundreds of columns, because a part is decoded whole.

### Spare capacity

A finished column gives back its spare capacity. The Parquet writer charges a batch by the memory its buffers hold, so spare capacity would end row groups early.

## What the element scan must hold

`ArraySplitter` decides where one element ends by reading bytes. It does not parse: it finds the extent of the element, and `serde_json` parses the slice. The scan is correct when it holds four invariants:

1. A quote closes a string only when it is not escaped. `"a\"b"` is one string that contains a quote, not two strings.
2. A backslash escapes the next byte, including another backslash. In `"x\\"` the second backslash is escaped, so the quote after it does close the string. A scan that looks back one byte from a quote to decide whether it is escaped gets this wrong.
3. Structural bytes inside a string are text. `{`, `}`, `[`, `]` and `,` within a string value change neither the depth of the element nor its end.
4. The first three hold across a refill. The buffer of the reader is 8192 bytes by default. An escape pair, a multibyte character, a number, a delimiter or a depth change can straddle that boundary, and an element can span several buffers. Scan state has to survive the refill, because the bytes are not all visible at once.

Each invariant has a regression test in `core/tests/json_framing/string_scanning.rs`, under "Category H".

The scan reads whole buffered slices, not one byte at a time. Inside a string it jumps to the next `"` or `\` with `memchr2`. Outside one it walks the slice and tracks depth. Escape and depth state is carried across refills and is not rediscovered, which is what makes the boundary cases work.

Line and column are updated per run, not per byte: the newlines in the run are counted, and the column is taken from the last one. The reported positions are the same as those of a count per byte.

The record-size ceiling (`MAX_JSON_RECORD_BYTES`, 16 MiB) is exact. A run that would carry the element past the ceiling is truncated to one byte past it and refused there, so no oversized element is ever fully materialized.

## What the batch build does

`JsonBatcher` holds what does not change between batches: the schema, the column names, their UI types, and a map from name to index. It walks each record once, appends each member to the builder of its column and stamps the columns that the row filled. Columns that the row did not mention take a null in the sweep that follows.

Lookups are ordinary hash lookups against that index. There is no perfect hash and no additional parser dependency, because no measurement justifies either.

### Builder capacity

The row count of some batches is known before the first value is appended:

- the preview sample that `inspect` builds from records discovery already parsed;
- every batch that the JSONL reader builds from record trees.

The builder of each column is then sized for the batch up front, with one slot per row and `TEXT_BYTES_PER_ROW` (16) bytes per row of text, and does not grow on demand.

That is a deliberate trade. It removes the repeated reallocation of a row-by-row push, and it costs resident bytes on a shape where most of those slots end up null. The [adapter path measurement](conversion-baselines/json-adapter/adapter-paths.md#json-adapter-paths), whose build also sized the batches of array conversions this way, shows both sides. The peak allocator bytes of its `sparse` fixture, thirteen columns pre-sized per batch for rows whose values are mostly null, were 22% higher, and the timing gain held anyway. A shape far more sparse than that fixture would eventually invert the trade. Nothing measured here says where that point is.

The batches of an array conversion are not sized up front. Each element is decoded as it is framed, and a batch ends at 8,192 elements or 16 MiB of element bytes, whichever comes first, so its row count is not known until it is complete. Its builders start empty and grow.

### Nested columns

The JSON decoder of Arrow builds nested columns, one column at a time, from a single-member view of each record. The view borrows the value and does not clone it into a fresh map:

- In a sample batch, and in a batch built from record trees, the value comes from the parsed record.
- In a streaming batch, it comes from the values that the column collected as its elements were decoded. A record that lacks the member contributes a null, which the view renders exactly as it renders a missing one.

The shapes, the strict-mode late-key errors and the null handling are the same either way.

Like the `.jsonl` decoder, this decoder coerces primitives. Discovery widens a list item or object field that mixes numbers, booleans and text to a text leaf, and it reads an integer above `i64::MAX` that fits a `u64` as text too. The decoder therefore writes a number or boolean in a text leaf as its text and does not refuse it.

## What a record's nested lists cost

A record under the record-size ceiling can still hold far more list elements than its bytes suggest. Each element of a nested list costs a tree node in the record, an entry in the tape of the decoder, and an offset, a validity bit and a child array at every level of the column that holds it. The memory is linear in the element count, not in the file size, so the record-size ceiling alone does not bound it.

### When the charge is taken

The reader charges the elements to the conversion `Budget` while the record is parsed, before the batch is built:

1. `Literals`, which every parse of a record carries, counts the lists around the value being finished and adds the cost of that value to a running total.
2. The strict visitors stop the parse as soon as the total passes what the `Budget` has left, or the [Parquet per-record bound](#the-parquet-per-record-bound) when that is lower.
3. The caller turns that stop into the `needs-memory` refusal by asking the ledger to settle the total.
4. A total that fits is reserved from the `Budget` and held by `NestedLedger` until the batch built from those records is finished. For the records that an `inspect` of a JSON array samples to infer a schema, it is held until the sample has been built.

The charge is taken as the tree is built, so the direct decode and the fallback parse count alike. A retry after an out-of-range number restarts the count with the parse.

### The Parquet per-record bound

For a Parquet target, one record can be charged at most what the writer could admit as one row. `record_bound` in `core/src/write/parquet.rs` derives the bound from the number of columns and the [writer allowance](large-files/2-resource-admission-and-expansion-ceiling.md#the-parquet-writer-allowance): it is three times one fifth of what the allowance leaves after the fixed needs of the writer for that many columns. A record over the bound is refused before its batch is built, with the `needs-memory` sentence, in which the limit is the bound and not the cap.

Raising `IQLEB_MEMORY_BUDGET_MB` raises the bound only while the writer allowance grows with it. The allowance stops at 512 MiB, which a memory share of 640 MiB reaches.

### Rates

The cost of a value depends on its kind and on how many lists enclose it. The rates are the constants in `core/src/read/json/nested_charge.rs`:

| Value | Scalar | List, or object with no members | Object with members |
|---|---:|---:|---:|
| An element of the list that a column holds | 112 bytes | 64 bytes | 224 bytes |
| Any value below such an element | 152 bytes | 168 bytes | 296 bytes |

- The rate is the same for every kind of scalar.
- A member of a plain object that is not inside a list costs nothing at these rates. The [cells for object members](../reference/formats/tabular/json.md#cells-for-object-members) are a separate charge.
- An object with no members costs what an empty list does, at every level, because it allocates nothing.

The rates were set by converting files of each shape with a build that charged nothing, taking the peak resident memory above an empty conversion, and fitting one rate for each kind of value to those peaks. The repository holds no record of the measured peaks and no benchmark that repeats the fit. A new fit starts from a build whose rate constants are 0, which charges no elements.

`core/src/read/json/nested_charge/tests.rs` pins each rate and the cost of the shapes described here, so a change to a rate fails a test and has to be re-measured.

### Where the charge differs from the use

The fit leans high, but it does not cover every shape. These shapes are charged less than they use, or about the same:

| Shape | Charge, as a share of the use |
|---|---|
| A list of one float or one string inside a list | About three quarters to nine tenths |
| A list of objects with float or string members | About three quarters to nine tenths |
| A list of one integer, boolean or null inside a list | About nine tenths to the same |

The rates fit the shapes they were measured on, so many valid shapes are charged more than they use:

- Lists inside lists, lists inside objects inside lists, and many records that each hold such lists are charged up to about three times what they use. The excess is largest for lists of eight to sixteen booleans or nulls.
- For a list of more than a few elements the charge is above the use for every kind of scalar: integers, booleans, nulls, floats and strings.
- Lists of sixteen floats or strings, and lists of sixteen elements inside object members, are charged about one and a half times what they use.
- A record that also puts a value into a nested column is charged for its text columns too.

A cap small enough that the charge of such a file does not fit refuses the file although it would have converted. The refusal names the state and the cap as for any other. When you size `IQLEB_MEMORY_BUDGET_MB` for such a file, allow for the charge, not for the memory that the file uses, and raise the variable as the message says.

### How long the charge is held

A value is held only as long as the tree built from it is. An array element is parsed whole when any nested-shaped column is written as JSON text:

- If the record puts no value into a nested column, its charge is checked when the record is parsed and given back as soon as the record has been taken into its columns.
- If the record puts a value into a nested column, null included, it is held until the batch is finished, text columns and all.

The JSONL record-tree paths hold their records until the batch is finished either way.

### JSONL without a record tree

A JSONL file that `arrow-json` decodes straight from the bytes never builds a record tree, so it has no `Literals` to count with. `jsonl/element_charge.rs` counts the list separators of each record in the bytes fed to the decoder, outside strings, and settles `count * STREAM_ELEMENT_BYTES` (40 bytes per element) through the same `NestedLedger`. The refusal, the Parquet per-record bound and the release at the end of the batch are therefore the ones the tree paths use.

It checks after every slice it feeds, so a record that does not fit is refused while it is being read and not after its batch exists.

Both flat-list rates, 112 and 40 bytes, were fitted to the largest peak above an empty conversion over the scalar kinds and the targets. `nested_charge/tests.rs` and `jsonl/tests/element_charge.rs` pin them.

### Sample cells

One path is not charged. The text that renders a sampled cell of a nested column for `inspect` stops at the length the cell is shown at (`SAMPLE_CELL_MAX_CHARS`, then the ellipsis rule in `cap_sample_cell`) and does not build a tree of the whole cell. Its state is bounded by that length and not by the cell. The text of a cell that fits is the text that a full render gives.

`inspect` does not examine a map key collision or an out-of-range temporal value after the shown prefix. `convert` still refuses it.

## Number literals

`serde_json` is built without `arbitrary_precision`, so no visitor sees how a number was written: `123456789012345678901234567890` and `1e5` both arrive as `f64`, and a `Value` tree would carry the rounded double. Switching the feature on would change every number in every crate that links `serde_json`, so the readers recover the literal themselves.

`json/tree.rs` holds the two pieces:

- `Literals` scans the same bytes that `serde_json` parses, yields number tokens in document order and skips strings. Every visitor either calls `skip()` for a number it does not need, which only counts, or `next()` for one it keeps, which first steps past the skipped ones.
- The record tree `Json` stores a number that is not an `i64` as its literal, so a `u64`, an out-of-range integer and a float all keep their source text.

### Classification

| Literal | Column type |
|---|---|
| An integer outside `i64`, including a `u64` above `i64::MAX` | `Utf8` |
| A literal with a fraction or exponent, or `-0` | `Float64` |
| A nonzero literal that a double rounds to zero, or one beyond the range of a double | `Utf8` |

An integer literal is one without `.`, `e` or `E` that is not `-0`.

The discovery visitor calls `next()` only for a double of magnitude 2^63 or more, which is the only size that can be an integer outside `i64`, and for a zero, which can be a literal that underflowed. Every other float costs it a counter increment.

A column that stays `Float64` keeps the double, so `1e5` there is written as `100000.0`.

### Output of a literal

A number bound for a text column is appended as its literal. A number inside a nested value written as JSON text prints as its literal.

The `Json` tree serializes for the decoder of Arrow with an integer literal as `u64` when it fits, and any other literal as text. The flat `.jsonl` decode also keeps the literal of a number in a text column.

## How the direct decode keeps its diagnostics

The direct decode puts the values of an element straight into builders, so the builders see them before the record is known to be well formed. The error contract of the array reader says which error a malformed file reports, with what message, at which record. That contract is the one of a build that parses every element of a batch into a record tree before it appends anything. The direct decode reports exactly the same errors and has no diagnostics of its own.

Parse errors:

- The visitor never reports a parse error. It stops at a syntax error, an element that is not an object, a member repeated at any depth, bytes after the element, or a key outside the schema.
- The element is then parsed again by the strict record parse, which returns the error with its kind, message and position.
- Each of those conditions fails the strict parse too, or is refused as a late key right after it. Whatever the stopped visitor had already appended belongs to a batch that is never emitted.

Values of the wrong type:

- A value that does not fit its column, such as text in an integer column, is recorded and decoding goes on. The first one is returned once the whole batch has been parsed.
- A malformed element anywhere in the batch therefore outranks a type mismatch. Among mismatches the earliest record wins, then its earliest member. Both orders are those of the record-tree build.

Absent, null and nested values:

- An explicit `null` and an absent member both append a null.
- A nested value is parsed by the same strict visitor as in the record tree and handed to the decoder of Arrow through the same single-member view. A field that appears inside it after discovery is still refused by the strict mode of Arrow, against the first record of the batch.
- Nested columns are checked in schema order, and a mistyped scalar anywhere in the batch outranks them.

Columns that write nested values as JSON text keep the record-tree parse, but append from it through the same per-batch loop, so both modes share one error order.

The tests in `core/src/read/json/tests.rs` pin this in both modes:

- 31 malformed or mistyped files swapped in between discovery and decode, each with its exact error kind and message;
- the same errors past the first 8,192-record batch, numbered from the start of the file;
- a value-for-value comparison of decoded batches against the record-tree build.

## What the measurements support

The measured facts are in the [adapter path](conversion-baselines/json-adapter/adapter-paths.md#json-adapter-paths) and [direct array decode](conversion-baselines/json-adapter/direct-array-decode.md#direct-array-decode) records. [`conversion-baselines.md`](conversion-baselines.md) is the index of all such records.

Two limits apply to what they support:

- The measurement compares the array and newline adapters of the measured builds on byte-identical records, with one thread each. Every fixture is asserted to stay under the 8 MiB `text_parallel` split threshold, and the outputs are compared before any timing. A difference between the adapters is the adapter, not the corpus, the schema, the writer or the thread count.
- The figures are for the measured builds. Those builds have no `FlatSchema`: the newline reader decodes flat records with `arrow::json::Decoder`, and the array reader with a `Map` per record or with the visitor.

In those builds, a `Map` per record accounts for most of what separates the two adapters on flat records. The flat rows of the table do not describe current conversions, which decode [flat tables](#flat-tables) with `FlatSchema` in both adapters. The records hold no measurement of that path.

The table gives the conversion time of the array reader as a multiple of the newline reader's, in one session:

| Fixtures | Build with a `Map` per record | Build with the direct decode |
|---|---:|---:|
| The four flat shapes | 1.71x–3.13x | 1.19x–1.39x |
| `nested` | 2.5x | 2.5x |
| `skewed` | 2.07x | 1.79x |

In the build with the direct decode, the array reader also allocates fewer bytes than the newline reader over the same flat records.

Where most of a record is a nested value, the gap barely moves, because that value is still parsed into an owned tree before the decoder of Arrow builds its column.
