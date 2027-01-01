# SQLite

This page describes how Iqleb reads SQLite databases: which tables it lists, how values become typed columns, and which databases, tables and values it refuses.

## SQLite database invariants

A database is opened in read-only mode (`SQLITE_OPEN_READONLY`). Iqleb never writes to a database file.

### File names

The file name you give is always a file name, never a SQLite URI. `file:sales.db` reads the file called `file:sales.db`, not `sales.db`, and `?` and `%` escapes in a name are kept literally.

The bundled SQLite parses any name that starts with `file:` as a URI, so Iqleb opens a relative name as `./<name>`. Absolute names never begin with `file:`. Neither does any name on Windows, which is opened by its absolute path.

On Windows, a database can be read from a path longer than 260 characters. SQLite requires a Unicode path, so Iqleb refuses a database if its file name or a parent folder contains a character that isn't valid Unicode, and asks you to rename that component.

### Which tables are listed

Ordinary tables and virtual tables are listed and converted. These are not:

- Views, because running a view is query execution, not format conversion. Naming a view is refused with a message that says it is a view.
- The `sqlite_*` tables, which are internal to SQLite.
- Shadow tables, in which built-in virtual-table modules such as FTS5 full-text search and R-Tree store their indexes, for example `docs_data` or `spans_node`.
- Virtual tables whose module this build of Iqleb doesn't include, for example SpatiaLite's `SpatialIndex` or sqlite-vec's `vec0`. Such a table neither fails the run nor becomes the default table. Selecting it by name is refused with a message that names the missing module.

None of them appears in `inspect`, `--list-tables` or `--table all`. Internal and shadow tables are also absent from the all-tables conversion of the desktop app, and selecting one of them by name reports that it was not found.

#### How shadow tables are recognized

Iqleb recognizes a shadow table from the `CREATE VIRTUAL TABLE` row of its owner. It hides only the tables named `<owner>_<suffix>`, for the suffixes of that module:

| Module | Suffixes |
|---|---|
| FTS5 | `config`, `content`, `data`, `docsize`, `idx` |
| FTS3 and FTS4 | `content`, `docsize`, `segdir`, `segments`, `stat` |
| R-Tree and `rtree_i32` | `node`, `parent`, `rowid` |

Names are compared without regard to case. A user table such as `docs_notes` next to an FTS5 table `docs` is therefore still listed.

The shadow tables of a module that this build doesn't include can't be recognized without it, and are listed.

#### Databases with no readable table

A database with no tables Iqleb can read is refused as `empty-input`. A database with only views is refused this way, as having no tables. The refusal is the same with no selector, `all`, an index or a table name, except for the name of a view or of a virtual table whose module is missing. Each of those two is refused with its [own message](#which-tables-are-listed).

When virtual tables of a missing module are the only tables, the message names up to three of them and their modules:

`the database has no tables Iqleb can read, and views aren't converted ('ghost' needs the SQLite module 'nosuchmod', which this build of Iqleb doesn't include)`

Naming such a virtual table is refused with the module reason alone.

### Choosing a table

| Option | What is converted |
|---|---|
| none | The first table that `iqleb inspect <file> --list-tables` lists. A database with other tables gives the [`sheetChosen`](../../notes.md) note, which `--fail-on-loss` refuses. Its count includes virtual tables whose module is missing |
| `--table NAME` | The table with that name. The exact spelling is tried first, then the name without regard to ASCII case |
| `--table N` | Table N of that list, counted from 0. A table whose name is exactly that number is chosen first; see [Selecting by name or index](spreadsheets.md#selecting-by-name-or-index) |
| `--table all` | Every listed table, one output for each |

### WAL databases

In WAL (Write-Ahead Logging) mode, SQLite creates companion `-wal` and `-shm` files to read uncheckpointed transactions. Iqleb recognizes a WAL database by bytes 18 and 19 of its header. A database therefore stays in WAL mode after the app that wrote it has closed it cleanly and SQLite has removed those files.

Reading a WAL database needs a folder you can write to, unless its `-wal` and `-shm` files already exist beside it. In a folder you can't write to:

- A WAL database with no `-journal` file, and with no `-wal` file or an empty one, is read as an immutable file. Nothing is created beside it, and there are no uncheckpointed rows to miss.
- A database whose `-wal` file exists but can't be read is refused with `read-failed`. The message says that SQLite must create a `-shm` file beside the database and asks you to copy the database to a folder you can write to.

SQLite reports a denied folder as `SQLITE_CANTOPEN` on Windows, and as `SQLITE_READONLY_DIRECTORY` or `SQLITE_READONLY_CANTINIT` on Linux and macOS. Iqleb falls back to the immutable read for all three. It does not fall back for `SQLITE_READONLY_ROLLBACK` (a hot `-journal`), `SQLITE_READONLY_RECOVERY` or `SQLITE_READONLY_DBMOVED`.

A database read from standard input (`iqleb convert - --from sqlite`) is a private temporary copy. The `-wal` and `-shm` files that SQLite creates beside it are removed with the copy, whether the run succeeds or fails, and the temporary directory keeps no `iqleb-stdin-*` entry. A database file you name keeps its `-wal` and `-shm` files.

### What inspect reads

`inspect` reads only the start of a table, as it does for CSV. The column types and the statistics come from the first 8,192 rows, which are also the rows of the sample.

| Table size | Row count | Column types |
|---|---|---|
| 8,192 rows or fewer | Exact | Exact, because the table is read whole |
| More than 8,192 rows | `rows: not counted (inspect reads only the first rows)`; the JSON `rowCount` is `null` | From the first 8,192 rows |

A column whose type widens later, such as an integer column with a text value in row 8,193, shows its narrower type. A conversion discovers the types from the whole table, so it may write a wider one.

The time `inspect` takes does not grow with the number of rows.

### Dynamic storage classes

SQLite associates types with individual values, not with columns. Iqleb types a column from the values it holds:

- A column with mixed data, such as the integer `42` and the string `'n/a'`, is promoted to text, which preserves all original values.
- An integer and a real number in one column normally promote it to a float column. Integers beyond ±2^53 are the exception; see [Large integers beside real numbers](#large-integers-beside-real-numbers).
- A column with no value takes its type from its declaration; see [Columns with no value](#columns-with-no-value).

#### Columns with no value

A column of a table with no rows, or a column whose every value is NULL, has no value to take a type from. It takes the affinity of its declared type, by SQLite's own rules, checked in this order:

| Declared type | Column |
|---|---|
| Contains `INT` | `int64` |
| Contains `CHAR`, `CLOB` or `TEXT` | `string` |
| Contains `BLOB` | `binary` |
| None | `string` |
| Any other name | `float64` |

The last row covers `REAL`, `FLOA` and `DOUB`, and also the NUMERIC affinity of `BOOLEAN`, `DECIMAL(10,2)`, `DATE` and `DATETIME`.

The schema-only export `CREATE TABLE t(id integer, price real, name text, raw blob, ok boolean)` therefore converts and inspects as `int64`, `float64`, `string`, `binary`, `float64`. Parquet and Arrow IPC carry those types.

A column with at least one value is typed from its values, whatever it declares.

#### Real numbers in a text column

A real number in a column promoted to text is written as a plain float column prints it. That is the shortest form that reads back as the same double, with a fraction or an exponent: `1.0`, `1e22`, `5e-324`, `-0.0`, `1.7976931348623157e308`. An integer in the same column stays whole, so a real `1.0` and an integer `1` differ.

#### Large integers beside real numbers

A 64-bit float cannot store every integer beyond ±2^53 (9,007,199,254,740,992) exactly. When a column holds any integer beyond ±2^53 and a real number, SQLite, CSV, TSV, PSV, delimited text, JSON and JSONL inputs promote the column to text instead of float. `9007199254740993` beside `0.5` is written as the text `9007199254740993` and `0.5`. The same integer in a column without a real number stays an integer.

The rule also applies to nested values. The elements of a list, or an object field across records, that mix an integer beyond ±2^53 with a real number are typed as text. `[9007199254740993,1.5]` is written as `["9007199254740993","1.5"]`, while `[1,1.5]` stays a list of floats.

When the first such integer in a float column of delimited text comes after the inferred sample, the conversion widens that column to text and notes it.

The rule does not apply to XLSX input. Its numbers are read in double precision, so a column that mixes such an integer with a fraction is a float column.

#### Binary data (BLOBs)

- A column that contains only BLOBs or nulls is written directly as raw bytes to Parquet and Arrow IPC.
- In text formats (CSV, TSV, JSON, JSONL) and XLSX, binary bytes are encoded as tagged canonical Base64: `base64:<payload>`, for example `base64:AP9h`. Empty binary is `base64:`.
- In a column that holds both BLOB and TEXT values, a text cell that begins with `base64:` or `text:` gets the prefix `text:`, so it cannot be taken for a BLOB.
- In a column without a BLOB, text is written as it is stored. A text cell there that begins with `base64:` therefore looks like an encoded BLOB.

#### Text that is not valid UTF-8

A value that SQLite stores as `TEXT` but that is not valid UTF-8 is refused, not silently replaced with lossy characters. `convert` and `inspect` alike refuse it as `value-out-of-range` (exit 1) with the detail tag `sqlite-text-not-utf8`. The message names the table, the column, the row, and the first offending byte with its offset in the value:

`Column 'name' has a value that doesn't fit: in table 'customers', row id 500: the TEXT value isn't valid UTF-8 (byte 0xE9 at offset 3). Iqleb doesn't replace bytes; re-save the value as UTF-8 and try again`

The row is the `rowid`, which is the `INTEGER PRIMARY KEY` value where there is one. When the `rowid` can't be confirmed, the message says `row N` instead, counting from 1 in scan order. A `WITHOUT ROWID` table, which has no `rowid`, is such a case.

A `BLOB` column is not text and is unaffected. A database stored as UTF-16 is read through SQLite's own conversion, so the offset counts bytes of the converted UTF-8.

### Collations

Iqleb never sorts or compares text, so a collation does not change the result. A column may declare a collation that this SQLite build does not provide, such as Android's `LOCALIZED` or `PHONEBOOK`, or one that an application registered with `create_collation`. Such a table converts and inspects exactly like one with no collation, whether it has 400 columns or fewer, or more. A table of up to 2,000 columns, SQLite's own limit, reads the same as a narrow one. The built-in collations (`NOCASE`, `RTRIM`, `BINARY`) make no difference either.

The one exception is a `WITHOUT ROWID` table. The bundled SQLite refuses every statement on it, `SELECT *` included, while any of its columns declares an unknown collation (`no query solution`). Iqleb reports that table as unreadable.

### Generated columns

A `GENERATED ALWAYS AS (...)` column is computed while the row is read. Its value counts toward the [limits on values and batches](#limits-on-values-and-batches) like a stored one. A short generated column over stored columns converts normally.

A `VIRTUAL` generated column can call SQLite's optional math functions (`sqrt`, `ceil`, `floor`, `power`, `log`, `ln`, `pi`, `mod`, `sin` and others). Its table converts like any other: `side` of `sqrt(area)` reads as `2.0` and `3.0` for areas `4.0` and `9.0`, as it does in Python, DuckDB and the `sqlite3` shell.

A virtual column that calls a function this build lacks is refused with `read-failed` and `table 'shapes' can't be read: unknown function: <name>()`.

Views are not converted, so the computed values of a view are never read.

### Limits on values and batches

Every text or blob cell, stored or generated, counts toward a batch limit of 64 MiB. A row that passes the limit is refused as `needs-memory`, and the message names the table and the column:

| Case | Message |
|---|---|
| The cells of a row together pass the limit. The row is refused before the next cell is copied, with the running total at the cell that crossed the limit | `SQLite column 'g1' of table 't' requires 65 MiB; limit is 64 MiB` |
| A single string or blob is above the limit | `SQLite column 'big' of table 't' requires more than the 64 MiB limit` |

The message for a single value shows no size. SQLite itself refuses such a value and stops at the limit, so the real size is never known: a 67 MiB and a 381 MiB value read the same. A value such as `zeroblob(400000000)` or `hex(...)` is never built, not even to find its size. The desktop app shows the same sentence in its own language, and the `memory-requirement` detail then carries no `requiredMib`.

Batches also follow the memory budget of the conversion ([conversion memory](parquet-arrow.md#conversion-memory)):

- A batch is closed once it holds half the 64 MiB limit.
- Each batch is charged to the reader's memory budget from before its rows are copied until the next batch is asked for.
- A batch is closed before a row that would take it past half that budget.
- The reader waits while earlier batches hold the memory.
- A row that does not fit is refused as `needs-memory`.

`inspect` reads its rows under the same batch limit and memory budget, and is refused with the same messages. The pass that discovers the column types keeps no rows, so the row total and the memory budget do not apply to it. When SQLite refuses a single value above the limit in that pass, the refusal is the same as for a value refused while rows are read.

The text that one table produces is also bounded against the size of the database and its write-ahead log. Stored text never reaches the bound. A table whose generated values go past it is refused with `decompression-bomb`. The bound is the larger of 1 GiB and 500 times the size of the database and that log together. It counts the bytes of every text and blob cell.

### Limits on the schema

Iqleb finds the table list from one read of the database's schema, so the cost grows with the schema. SQLite's own cost of loading a schema grows faster than the schema does. Iqleb therefore bounds the schema before any table is read:

| Bound | Message |
|---|---|
| At most 60,000 schema objects | `Failed while reading 'big.db': its schema counts as 60,001 schema objects (a table, view or trigger is one, an index or a virtual table is three), and Iqleb reads at most 60,000` |
| At most 150,000 schema rows of any kind, implicit indexes included | `its schema has more than 150,000 entries (implicit indexes included), and Iqleb reads at most 150,000` |
| At most 30 seconds of measured time to load the schema | `loading its schema takes more than 30 seconds, and Iqleb gives up after that` |

A database over the object bound or the row bound is refused as `read-failed` with the detail tag `sqlite-schema-too-large`, for `convert`, `--list-tables` and `inspect` alike. The time limit has the same kind and detail tag.

- Iqleb stops SQLite's loading of the schema once it passes 150,000 rows, so a refusal costs the loading of about 150,000 rows at most.
- The time limit exists because loading the row of a virtual table costs far more than loading a plain row. It is a limit in time, so a slow or loaded machine can refuse a database that sits near the other bounds.

#### How objects are counted

| Schema entry | Counts as |
|---|---|
| Table, view or trigger | 1 |
| Shadow table of a virtual table | 1, as a table |
| Index | 3 |
| Virtual table | 3 |
| Index that SQLite makes for a `PRIMARY KEY` or `UNIQUE` constraint | 1/4 |

A statement is a virtual table when its first keywords are `CREATE VIRTUAL TABLE`, whatever the case, whitespace or comments between them.

#### Databases that reach the bounds

Each of these reaches the object bound:

| Content | About how many |
|---|---|
| Plain tables, views or triggers | 60,000 |
| Indexes | 20,000 |
| FTS5 tables (each is a virtual table and five shadow tables) | 7,500 |
| FTS4 tables (each is a virtual table, five shadow tables and an implicit index) | 7,200, and about the same number of FTS3 tables |
| R-Tree tables (each is a virtual table and three shadow tables) | 10,000 |
| Tables that each have a primary key and three unique constraints | 30,000, which is also where the row bound is reached |
| GeoPackage layers that each carry an R-Tree index, written with GDAL's defaults (`ogr2ogr -f GPKG out.gpkg in.shp`) | 3,700 |
| GeoPackage layers that each carry an R-Tree index, written with `-dsco ADD_GPKG_OGR_CONTENTS=NO` | 4,200 |

A GeoPackage layer written with GDAL's defaults counts as sixteen objects: the feature table, the R-Tree virtual table, its three shadow tables, seven R-Tree triggers and two `gpkg_ogr_contents` triggers. A layer written with `-dsco ADD_GPKG_OGR_CONTENTS=NO` counts as fourteen.

A database at the bound opens in seconds to tens of seconds, depending on its objects and the machine, and `inspect` takes about twice as long. A database with many times more objects would take minutes, which is why the bound exists. A database of 100,000 plain tables is refused for the same reason, although it would convert in seconds, because the cost of loading a schema is spent inside SQLite and cannot be metered.

### Damaged databases

#### A file shorter than its header says

A database file shorter than its header says is refused before any table is read. The kind is `invalid-data`, the detail tag is `sqlite-file-ends-before-header-size`, and the message names the file and says `the file is shorter than its header says`. `convert`, `--verify` and `inspect` behave alike. Without this check, SQLite reads the missing bytes of a cut last page as zeros and changes cells without an error.

- The header size is the page count at offset 28 times the page size at offset 16, where a page size of 1 means 65536.
- As in SQLite, the header size counts only when it is nonzero and the change counter (offset 24) equals the version-valid-for number (offset 92). Otherwise the size comes from the file length and nothing is refused.
- The size is not checked for a longer file, for a file with a non-empty `-wal` file beside it, or for a header with an invalid page size.
- A file that starts with the 16-byte `SQLite format 3` magic but ends before the 100-byte header is complete (16 to 99 bytes) gets the same refusal, not SQLite's own wording.

#### Damage that SQLite reports

A database whose pages, schema or text are damaged, so that SQLite reports a corrupt or unusable database, is refused as `invalid-data` with the detail tag `sqlite-database-damaged`:

`'<file>' isn't valid — expected a SQLite database: SQLite could not read this database; it is probably damaged`

The refusal covers these reports from SQLite:

- `database disk image is malformed`
- `malformed database schema`
- `file is not a database`
- `unsupported file format`
- an invalid UTF-8 sequence in a table or column name

The refusal is the same for `convert` and `inspect`, and while Iqleb finds the tables, finds their types or streams their rows. It never uses the engine's own wording or the tag `foreign`. The desktop app shows the detail in every interface language.

### Tables that SQLite cannot read

A table that SQLite itself cannot read is listed but unreadable. These tables are unreadable:

- A contentless FTS4 table (`fts4(content="")`). It stores no content, so SQLite refuses `SELECT` on it. The message adds `its content is not stored (contentless FTS4 table)`.
- A virtual table whose module fails when it is read.
- A table with a `VIRTUAL` generated column that calls an unknown function.
- A `WITHOUT ROWID` table with an unknown collation.

Any SQLite failure while finding the types of one table or streaming its rows is refused as `read-failed`, with the table named and SQLite's own wording kept as the cause:

`Failed while reading 'virt.db': table 'f4c' can't be read: SQL logic error`

The wording is identical in `convert --table N`, `convert --table NAME` and `inspect`. With `--table all`, the failure line names its table, the other tables still convert, and the run ends with `1 of N conversions failed.`

These cases have their own refusals, which are used instead of that wording:

- A table whose own pages are corrupt is refused with `sqlite-database-damaged`; see [Damage that SQLite reports](#damage-that-sqlite-reports).
- A file cut inside or after the 100-byte header is refused with `sqlite-file-ends-before-header-size`; see [A file shorter than its header says](#a-file-shorter-than-its-header-says).
- [Text that is not valid UTF-8](#text-that-is-not-valid-utf-8), [an oversized value](#limits-on-values-and-batches) and [a virtual table whose module is missing](#which-tables-are-listed) keep their own messages.
- A failure that is not about one table, such as a file that cannot be opened, has no table name in its message.

## Implementation

- The bundled SQLite is built with `SQLITE_ENABLE_MATH_FUNCTIONS`, set by `LIBSQLITE3_FLAGS` under `[env]` in `.cargo/config.toml`, which every build of this workspace reads.
- The only comparison the reader makes is the range test that finds integers beyond ±2^53. It names `COLLATE BINARY`, so SQLite never looks up the declared collation.
- The size of a generated value is not in the file and is known only once SQLite evaluates it. The reader therefore sets `SQLITE_LIMIT_LENGTH`, which makes SQLite refuse any single string or blob above the batch limit.
- To name the column of an oversized value, the reader probes the failing row alone (`LIMIT 1 OFFSET <row>`) and halves the column list until one column is left. The cost does not grow with the column count. A probe that has to scan checks for cancellation every 4,096 rows.
- When the failing row is unknown, the probes scan the table, at most about nine times. This is the case for a table of 400 columns or fewer, whose types are found by one aggregate query.
- The `rowid` of a value that is not valid UTF-8 is looked up only when the error occurs, so a valid table reads in one pass. The row is found in table order, and it is accepted only when re-reading its column shows the same invalid byte at the same offset. An index can therefore never make the message name another row.
