# JSON and JSONL schema discovery

This page describes how Iqleb finds the columns of an input whose records carry their own keys, what that costs, and what `inspect`, `convert` and `--verify` each promise about the result.

JSON, JSON Lines, MessagePack, BSON and CBOR are such inputs. Parquet, Arrow and CSV state their schema up front, in a Parquet footer, an Arrow stream header, or a CSV header row plus a delimiter, so their readers can promise the output columns before they read a single value. A JSON array or a JSONL file can introduce a new key, or a value that contradicts an earlier one, in its last record.

The two scopes apply to all five formats. The rest of the page details the JSON and JSONL readers.

## Two scopes

`read::SchemaScope` chooses how much of the input decides the schema:

| Scope | Used by | Reads | Guarantee |
|---|---|---|---|
| `Complete` | `convert`, `convert_to_writer`, `verify_output`, fuzz targets | Every record | The written schema is the union of every record's keys and promoted types |
| `Sample` | `inspect` | The first 10,000 records | Bounded latency; the schema is provisional |

The JSON, JSONL, MessagePack, BSON and CBOR readers use the scope to decide how many records discover the schema. Three other readers use it only as a switch between the two scopes:

- SQLite types the columns from the whole table in `Complete` scope, and from the first 8,192 rows in `Sample` scope. A SQLite preview is therefore provisional too; see [what inspect reads](../reference/formats/tabular/sqlite.md#what-inspect-reads).
- Stata and XPT take the schema from the headers of the file in both scopes. Only `Complete` scope counts the missing values for the conversion note.

Every other reader ignores the scope.

Conversion is authoritative and inspection is a preview, so they can disagree. A preview of a file whose 10,001st record turns an integer column into text reports `integer`, and converting the same file writes `string`. This is by design, and it is why inspection reports `statsScope.complete = false` and no row count when it stopped early.

### Records without keys

When every record is `{}`, the schema has no columns. Either scope refuses it with `empty-input` and no detail, as the Avro and ORC readers refuse a schema with no fields.

A preview sees only its sample. It therefore also refuses a file whose first 10,000 records have no keys, even when a later record has one and a conversion writes it.

### Batches of a preview

The batches that a preview reads never reach past its sample:

- The JSON reader emits the records it sampled before any other.
- The JSONL reader, which reads the input again, ends a batch at the last sampled line. In this scope it never splits the file into parallel ranges.

Both keep reading past the sample only when asked for another batch, so running out of batches still means that the input ended. The JSONL sample counts records, not lines, so blank lines do not shrink it.

## What discovery does

`core/src/read/json/discovery.rs` folds the contribution of each record into `JsonColumns` and drops the record. No record or value is retained. What remains is:

- the column names in first-appearance order;
- one `ColKind` per column;
- one nested type tree per column that holds nested values;
- one flag per column for [missing members](#missing-members);
- the counts of records and of cells that hold a member.

### The visitor

A `serde` visitor walks the record over the same `serde_json` parser that the decode pass uses, so discovery never builds a `Value` tree. Object keys are borrowed straight out of the input buffer unless they carry escapes, and a scalar contributes its kind without being materialized.

The visitor is a fast path, not a second dialect. The caller's own record parse reads again any record that the visitor does not accept: one that is malformed, that is not an object, or that repeats a key. That parse is what produces the error. Discovery therefore accepts exactly the records that decoding accepts, and fails with the same message and position.

### The scanner for flat records

Before the visitor, a record of plain scalars goes through `core/src/read/json/flat.rs`, a scanner that checks the JSON grammar and reads only what the kind of each value depends on. It accepts a subset:

- no nested value;
- no escape in a name;
- no number with a fraction or an exponent that is outside the range of a double.

Text with escapes is checked by `serde_json`. A number with an exponent or more than 18 digits is checked by the rules of `json/tree.rs`.

Everything else, valid or not, goes to the visitor, so the scanner never decides a refusal. After 16 misses in a row a discovery stops trying the scanner, so a file of nested records does not pay for two scans.

### Shared type rules

The type rules are shared, not reimplemented. The visitor reports the `ColKind` that `kind_of` reports and the `DataType` that `infer_value_type` builds. Unit tests in that module assert that the two agree on numeric boundaries, nulls, nested shapes, escaped keys and repeated keys.

### Wide integers in nested values

At the top level, a column of integers stays an integer column even when some are beyond 2^53. When such an integer shares the column with a real, the column becomes text, because a double cannot hold every integer of that size. Integers of at most 2^53 beside reals give a float column.

A nested leaf follows the same rule:

1. During discovery such an integer is typed `UInt64`, a marker that no other input produces.
2. `merge_types` merges the marker with `Int64` into `UInt64` and with `Float64` into `Utf8`. In the `Utf8` case the decoder writes every digit of the integer and of the real from its source text.
3. Before the schema is returned, `coerce_nulls` maps a surviving `UInt64` marker back to `Int64`.

A leaf of integers only therefore stays an integer, and small integers beside reals stay `Float64`.

### Repeated keys

A key repeated inside one record is refused at any nesting depth: in a top-level row, a nested object, an object inside an array, or selected wrapper content.

Both the JSON array path and the JSONL line path parse strictly. The first repeat of a name, after escape decoding, fails the parse, whether or not its value differs from the earlier one. The error names the position of the record and, for a nested duplicate, a dotted path to the object that holds it. An array on that path contributes no segment, in the same way that the nested-type path of a column has no per-element component.

RFC 8259 only says that member names SHOULD be unique, so a repeat is not a grammar error, and many parsers keep the last value. Iqleb refuses it because keeping one value would silently lose the other.

### Missing members

A struct merge keeps the union of the members, so the merged type does not show whether every object had them all. `TypeAcc::absorb` and `infer_value_type` therefore report through a flag whenever a struct merge adds a member to either side. `FieldFacts::Nested` carries the flag, and `JsonColumns::ragged` keeps it per column.

`text_fallback_note` lists each flagged column that stays nested in a `valueDetailLost` note, beside the `typeNormalized` note of the columns written as JSON text. The flag costs a comparison of member counts per struct merge. Members in a different order do not set it.

### Bounds on a struct

A struct is bounded the way the top-level schema is:

- `infer_value_type` and the visitor give no type to an object with more than `MAX_JSON_SCHEMA_FIELDS` (4,096) members.
- `TypeAcc::absorb` gives none to a struct merge whose union has more.

The column then becomes `Shape::Unrepresentable` and is written as the JSON text of each original object, with the same `typeNormalized` note as a column nested deeper than 32 levels (`MAX_INFERENCE_DEPTH`).

Without the bound, rows that each carry a different member name (`{"o":{"key0":0}}`, `{"o":{"key1":1}}`, ...) build one struct with every name, and the decoder writes every member of every row. Time, memory and output then grow with rows times names.

A struct merge indexes the names of one side in a hash map, so it costs the sum of the two sizes and not their product.

Nested names also count toward the schema-byte ceiling (`MAX_JSON_SCHEMA_BYTES`, 1 MiB). It refuses a file whose column names and nested types together exceed it.

## Discovery in blocks

A conversion of a file of 1 MiB or more discovers its schema on every CPU slot of its [grant](json-adapter-paths.md#workers), up to 16. The writer has not started yet, so those slots are free. With a single slot, the single pass runs instead.

`json/ordered.rs` runs the workers. They take turns to read the next block, which is 1 MiB of whole JSONL lines or of JSON array elements ([how an array is split](json-adapter-paths.md#flat-tables)). Each worker folds its block into its own `JsonColumns`.

`JsonColumns::merge` joins the parts in file order. The names, order, kinds, nested types and notes are the same as those of one pass, because every rule that joins two types gives the same result however the records are grouped.

A block never produces an error. When a block holds anything that a single pass would refuse, or a merge goes over the field or schema-byte ceiling, the parts are dropped and the single pass runs from the start of the file. The refusal and its line or record number are therefore always those of the single pass. A refused JSONL file can take one extra parallel pass. A refused array can take two: one for the plain split and one for the framed elements.

The byte count of a column that became JSON text depends on when it changed, so a merge counts all the bytes of such parts. It can reach the ceiling early, which only means that the single pass decides.

At one time, at most two blocks more than there are workers are held, and at most 64 MiB together, unless one block alone is larger.

## What it costs

Discovery is a second traversal of the records. The full cost of a conversion is more than two passes over the file:

| Step | Cost |
|---|---|
| Wrapper selection | A top-level JSON object is scanned before discovery to choose the largest array of objects |
| Discovery | One traversal of every record, or more when [blocks](#discovery-in-blocks) give way to the single pass |
| Decode | One more traversal, which parses records into batches |
| Decompression | Paid separately by each traversal of a compressed input; there is no decompressed cache |
| Chunk planning | A boundary scan of its own, where the parallel JSONL path is eligible |

Discovery reports the bytes it has examined as it goes, so a long scan is visible and does not look like a stall. The first report is immediate and the rest are throttled.

The scan observes the cancellation token of the conversion at the same interval at which it reports progress, under the `planning` stage. A canceled conversion stops inside the scan and does not finish it first.

The ceilings in `core/src/read/json.rs` are enforced during discovery as well. The limits on the schema field count, cumulative schema bytes, record bytes and batch bytes apply to the union that a discovery pass accumulates, so a stream of endlessly new keys is refused and not collected.

## Stable-input policy

Conversion reads the input twice, so it assumes that the input does not change between the two reads. It is not a snapshot: no lock is taken and no copy is made.

The reader records the size, the modification time and, on Unix and Windows, the identity of the file when it opens it. A difference is refused with `the file changed while it was being read`. The comparison runs at these points:

- JSON: when discovery or decoding fails, between discovery and decoding, and at the end of the input.
- JSONL: once, between discovery and decoding. A parallel range that comes up short is refused with the same message.

A change that this comparison does not see can still make decoding meet a key that the schema does not have. Decoding then fails with the late-key error, or with `the file changed while it was being read` when the array was [split](json-adapter-paths.md#splitting-an-array).

The output is written to a temporary file and renamed on success, so a failure leaves the previous destination in place.

The command line stages standard input into a temporary file, within its staging budget, before it converts. That makes a pipe replayable and puts it under the same policy.

A duplicate key has the same gap as a late key. Discovery refuses one wherever it appears, but that guarantee covers the bytes that discovery read. A record can be rewritten to introduce a duplicate after discovery has passed it. On a path whose decode does not itself walk the record again with the strict visitor, that duplicate is not guaranteed to be caught. This is the same concurrent-modification exposure as a late key, not a separate one.

## Irreversible output

`convert_to_writer` streams to a writer that the caller supplies. For the command line that is standard output. Discovery runs before the first byte is emitted, so a late key or a late type conflict is settled while nothing has been written yet.

Emission itself cannot be undone. Once bytes have gone to the writer, a later failure, such as an I/O error on the destination or an input that changed during the run, returns an error and leaves those bytes where they are. No rollback is promised or attempted. The message of the command line on that path says the same: the constraint is the written output, not an input that cannot be rewound.

## What `verify_output` checks

`verify_output` re-reads the written output and compares its row count and column count with the conversion. It does not compare values. A conversion that wrote every row and column but corrupted a value passes it.

The expected counts come from two places:

- The column count comes from opening the original input again with `Complete` scope, so it is the one that the writer used and not one that a sample would infer. For a JSON or JSONL input this repeats schema discovery over every record.
- The row count is the one that the conversion reported. For a Parquet or Arrow input, it is the total that the reader finds in the input, when it finds one.

It re-reads CSV, TSV, PSV and delimited TXT output with every column as text, because only the counts matter. A value that does not fit the type a sample would infer, such as a late word in a column of numeric codes or text that looks like a date, cannot fail the verification of a correct file.

### Outputs without rows

- A zero-row conversion to delimited text without a header row writes an empty file, which has no columns to count. Verification accepts that output as zero rows when the conversion reported zero rows, and fails it when the conversion reported any.
- A zero-row conversion to JSON or JSONL writes `[]` or an empty file, which Iqleb's own reader refuses as `empty-input`. Verification does not excuse that refusal. It fails with `verify-read-failed`, because `✓ verified` means that the output was read back.

### Where it runs

The command line runs it for tabular conversions. An `.xlsx` split into sheets has its own count check. Image and structural document outputs have their own levels, and other outputs are refused before converting; see [Output Verification](../reference/cli.md#output-verification---verify). So `✓ verified` always means that the output was re-read and checked.

### Limits of the JSON writers

A JSON or JSONL output that the reader refuses on size would fail this re-read. The writers therefore hold their output to the limits of the reader and do not leave `--verify` to find the breach:

- The column cap and the total length of the column names are checked from the schema before the output file is created. The bytes that the reader also counts for nested types are not checked, so `--verify` [can still refuse such an output](../reference/formats/tabular/json.md#long-column-names).
- The 16 MiB record limit (`MAX_JSON_RECORD_BYTES`) is checked per record in `core/src/write/json/rows.rs`.

The record check first computes an upper bound of the encoded size from the lengths of the values, for a whole batch and then for a single row. A record whose bound is within the limit is encoded directly. Any other record goes through `write_record`, which keeps at most the limit and counts the rest. An oversize record is therefore refused with its full encoded size before any of its bytes are written, and the temporary-file publish leaves nothing behind.

The reader counts the bytes of the compact record text without the separator or newline, and accepts exactly the limit, as the writer does.

### Value verification

`verify_output` is the `--verify` (counts) level. The `--verify=values` level is separate. It digests the batches handed to a Parquet or Arrow IPC writer and compares them with a digest of the staged file before publication (`core/src/value_verify.rs`; see [Value verification](../reference/cli.md#value-verification---verifyvalues)). It also checks an `.xlsx` split into sheets. JSON, JSONL and the other targets refuse it before anything is converted, and have only the count level.

Value fidelity of the other targets is covered by tests that state their expectations independently of the reader, not by `--verify`:

- `core/tests/json_discovery.rs` writes the expected records by hand.
- `core/tests/json_late_keys.rs` compares conversions with the selected source records.

Stronger runtime verification of those targets would need format-aware value comparison and is not implemented.
