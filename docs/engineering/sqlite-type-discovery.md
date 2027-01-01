# SQLite type discovery and snapshot consistency

This page is the contract for how Iqleb finds the type of each SQLite column, what that costs, and what it promises about a database that changes while it is being read.

## Why types come from values

The declared type of a SQLite column is not a promise. Type affinity only tries to coerce a value on insert. A value that does not fit the affinity of its column is stored unconverted, without an error, so a column declared `INTEGER` can hold a `TEXT` value. A column declared `ANY`, which is legal only in a `STRICT` table, accepts every storage class by design.

Iqleb therefore does not take a `CREATE TABLE` at its word. It classifies each value by the storage class that SQLite used to store it: `NULL`, `INTEGER`, `REAL`, `TEXT` or `BLOB`. It folds those classes into one `ClassMask` per column.

A conversion reads every value of the table. `inspect` reads the first 8,192 rows (`BATCH_SIZE`, `core/src/read/mod.rs`).

Declared type and affinity matter only for a column with no non-NULL value, which takes the affinity of its declaration. See [Columns with no value](../reference/formats/tabular/sqlite.md#columns-with-no-value).

## Two discovery paths

`core/src/read/sqlite/probe.rs` has two ways to turn the rows of a table into one `ClassMask` per column. The column count decides, against `PROBE_CHUNK` (400):

| Columns | Function | Work | Rust/FFI round trips |
|---|---|---|---|
| Up to `PROBE_CHUNK` | `column_masks` | One aggregate query that folds all rows inside the SQLite engine | One per chunk of up to `PROBE_CHUNK` columns, regardless of row count |
| More than `PROBE_CHUNK` | `stream_masks` | One `SELECT *` scan that classifies each value in Rust | One per row |

Which path ran is invisible in the output. It changes only how the table is scanned.

### Aggregate query

`column_masks` runs one `SELECT count(*), ...` query per chunk, with one `probe_expression` per column. SQLite folds the contribution of every row to every column into one result row per chunk.

A probe is the sum of four terms:

- The integer term is a `max()` over the rows: 17 (`INTEGER | WIDE_INTEGER`) for an integer beyond ±2^53, 1 for any other integer and 0 for any other value.
- The real term is `coalesce(max(typeof(c) = 'real'), 0) * 2`.
- The matching `'text'` and `'blob'` terms are weighted 4 and 8.

Each `max()` is nonzero when any row stored that class. `coalesce` turns the `NULL` of an empty table into 0. The weights are the `ClassMask` bits.

The test for wide integers is part of the integer term, not an aggregate of its own, so a probe calls `typeof()` four times per value. A probe with a separate fifth aggregate is slower: without the fifth call, the median time of `narrow.sqlite` to Parquet is about 14% lower ([record](conversion-baselines/5-measurement-records.md#csv-and-sqlite-to-parquet)).

### Single-pass scan

`stream_masks` matches the `ValueRef` of every column in every row to the same storage classes that `typeof()` reports. It also flags integers beyond ±2^53. A `NULL` contributes no bit on either path.

### Why the threshold is 400 columns

Two reasons set the split:

- Cost. The chunked design exchanges per-row round trips for chunk queries: it needs `ceil(columns / PROBE_CHUNK)` of them, a number that grows with the column count. `stream_masks` needs exactly one scan, however wide the table is. For a narrow table, one query replaces thousands of per-row round trips.
- A SQLite limit. SQLite refuses a statement with more than 2,000 aggregate terms (`more than 2000 aggregate terms`). With five `max()` aggregates per probe, 400 columns is the widest query that prepares, and a threshold of 500 makes tables of 401 to 500 columns unreadable. With four aggregates per probe, 500 columns still prepare. A probe holds four aggregates in the current code, and the constant stays at 400.

Because `stream_masks` takes every wider table in one scan, `column_masks` never needs a second chunk, and discovery never makes more than one pass over the table.

The [SQLite discovery record](conversion-baselines/sqlite-discovery.md#sqlite-type-discovery-redesign) has the timings of both designs. Its builds used a threshold of 500 columns and four aggregates per probe. It times `stream_masks` from 501 columns up, and does not time the two paths against each other at 400 columns or fewer.

### From mask to type

Both paths produce the same `ClassMask` per column, and `ClassMask::kind()` maps it to the same `UiType`:

| Values in the column | Type |
|---|---|
| `INTEGER` only | integer |
| `REAL` only, or `INTEGER` and `REAL` | float |
| `INTEGER` and `REAL`, with an integer beyond ±2^53 | text, because a float cannot hold that integer exactly ([Large integers beside real numbers](../reference/formats/tabular/sqlite.md#large-integers-beside-real-numbers)) |
| `BLOB` only | binary |
| Any `TEXT`, or `BLOB` beside another class | text, with BLOBs carried losslessly as [tagged Base64](../reference/formats/tabular/sqlite.md#binary-data-blobs) |
| No value, or only `NULL` | the affinity of the declared type (`ClassMask::declared`), or text when the column declares none |

`NULL` values beside other values do not change the type.

## Validation, not affinity

Only a column with no non-NULL value consults its declared type (`declared_types`, `ClassMask::declared`). Every other column is typed by value. The `ANY` column of a `STRICT` table is classified the same way as a loosely typed column of any other table: by what is stored, value by value.

This is deliberate. Affinity is a coercion hint that SQLite applies on insert, and `STRICT ANY` is an explicit opt-out of type enforcement for that column. Neither is evidence of what a query returns.

## One read transaction

`open()` issues `BEGIN DEFERRED` immediately after it has a connection, before table discovery. That one transaction spans table and column discovery, mask inference on either path, and row pumping.

A run that converts many tables of one database can share the list of tables (`share_sqlite`). The list is then read once and reused by the later conversions of that run, and the transaction of each later conversion covers only the remaining steps.

The transaction is never committed. It is rolled back explicitly only to return a connection to the pool (`Shared::give_back`, `core/src/read/sqlite/tables.rs`). The connection is read-only, so a commit and a rollback are equivalent. SQLite rolls back an open transaction when its connection closes, which covers every other exit path uniformly, including every error returned with `?`.

### What it prevents

Without a shared transaction, each step is its own implicit autocommit read. A writer that commits between mask inference and pumping can then change what pumping sees without changing what inference saw.

In WAL mode, the inferred schema and the pumped rows can then come from different snapshots. A row can arrive whose value does not fit the computed mask, with one of two results:

- The conversion fails later on a type mismatch.
- The value happens to fit the wider promoted type, and the conversion succeeds silently. Whether that happens depends on the shape of the row, so the result is not consistent.

### Behavior by journal mode

| Journal mode | Effect of the transaction on a concurrent writer |
|---|---|
| WAL | The writer commits. The conversion keeps reading the snapshot of its first read. |
| Rollback journal | The transaction holds a SHARED lock, so the writer cannot acquire the write lock it needs until the transaction ends. Its write fails. |

Both behaviors are correct for the concurrency model of their mode. WAL is designed to let readers and writers proceed concurrently against stable snapshots. Rollback-journal mode is designed to serialize them.

## What does not depend on the path

The choice of path and the shared transaction affect cost and consistency, not semantics. The `ClassMask` promotion rules, columns that mix BLOB, TEXT and INTEGER, null and empty columns, and generated columns (`STORED` and `VIRTUAL` alike) give the same result on both paths.

## Tests

- `core/tests/sqlite_values/` and `core/tests/sqlite_tables.rs` cover the promotion rules, mixed columns, null and empty columns, and generated columns.
- `a_table_wider_than_probe_chunk_still_resolves_generated_columns` exercises `stream_masks` with 520 declared columns plus two generated ones. It confirms that the wider path resolves generated values the same way as the narrower path.
- `a_strict_any_column_is_validated_by_value_not_by_declared_type` and `a_declared_integer_column_holding_text_reads_as_text`, in `core/tests/sqlite_values/type_mapping.rs`, assert that the storage class of a value wins over the declared type or affinity of its column.
- `a_concurrent_wal_write_between_discovery_and_pump_does_not_affect_the_read_snapshot` and `a_concurrent_write_in_rollback_journal_mode_is_locked_out_until_the_read_finishes`, in `core/tests/sqlite_database_files.rs`, each open a second connection during a conversion and assert the outcome for the journal mode. A debug-only pause hook, `IQLEB_SQLITE_TEST_PAUSE_AFTER_DISCOVERY`, synchronizes the two connections.
