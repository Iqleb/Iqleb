# Mock data for format testing

`tools/mockdata` is a Python framework that generates test files in CSV, TSV, TXT, JSON, JSONL, Parquet and XLSX at any row count, and writes a `MANIFEST.md` that describes each one. It also writes [seeded corpora](#seeded-defect-corpora) in many more formats, each built around one class of defect or file shape.

This page covers the committed sample corpus, larger generated corpora, the corpus families, and how the generated files are checked. To run the tool or to add a schema, column type or format, see [`tools/mockdata/README.md`](../../tools/mockdata/README.md).

The framework is test tooling. No product code under `core/`, `cli/`, `src-tauri/` or `src/` depends on it, and it is absent from every release artifact. The Rust integration tests read the committed sample corpus, not the framework.

## What is committed, and what is not

Only the 10-row `sample` corpus is checked in: every schema in every format it supports, 45 files, about 290 KB. A clone carries enough to open, compare and reason about, and nothing more.

```
data/test_datasets/
  sample/     10 rows       committed     csv/ excel/ json/ jsonl/ parquet/ tsv/ txt/
  small/      10,000        generated
  medium/     1,000,000     generated
  large/      10,000,000    generated
```

The `.gitignore` rule for this directory ends in `/*`. Git cannot re-include a path whose parent directory is excluded, so the rule excludes the contents of `data/test_datasets` and then adds `sample` back.

### Regenerating the sample corpus

Regenerate the committed corpus after any change to a schema or a column type:

```sh
uv run --project tools/mockdata python -m mockdata samples
```

`tools/mockdata/tests/test_samples.py` fails until the corpus matches its generator. It regenerates the corpus into a temporary directory and compares:

- CSV, TSV, TXT, JSON and JSONL files by their bytes;
- Parquet and XLSX files by their decoded content, because both embed the version of the library that wrote them. A `pyarrow` upgrade would otherwise fail the test for a reason unrelated to the data;
- the committed `MANIFEST.md` against a fresh rendering of `manifest.json`, so a manual edit fails the test.

The same file checks that the whole corpus stays under 2 MiB.

## Generating a larger corpus

```sh
uv run --project tools/mockdata python -m mockdata list                  # schemas, formats, profiles
uv run --project tools/mockdata python -m mockdata generate --profile small
uv run --project tools/mockdata python -m mockdata generate --profile large --dry-run
uv run --project tools/mockdata python -m mockdata generate \
    --schema customers --rows 50000 --formats csv,parquet --codec zstd
```

In Windows PowerShell 5.1, replace the `\` line continuations with `` ` ``, or keep the command on one line:

```powershell
uv run --project tools/mockdata python -m mockdata generate `
    --schema customers --rows 50000 --formats csv,parquet --codec zstd
```

- `--dry-run` writes a sample of up to 2,000 rows of each planned file to a temporary directory, measures it and extrapolates, so the disk cost is known before it is spent.
- `--formats parquet` generates one format at a time, which helps when disk space is short. The manifest accumulates across runs and is not replaced.
- `medium` (1,000,000 rows) is the largest profile that every format holds whole. Past that, XLSX [truncates](#excels-row-ceiling).
- A schema can be defined outside the package; see [Adding things](../../tools/mockdata/README.md#adding-things).

### Measured cost

One run in a development container with 8 vCPUs, `pyarrow` 25 and `orjson` installed. Sizes are as written. The `large` profile holds only the `events` schema, so its seven files are one per format; `sample` and `small` hold all seven schemas.

| Profile | Rows | Files | Total | Wall clock |
|---|---|---|---|---|
| `sample` | 10 | 45 | 291 KB | under a second |
| `small` | 10,000 | 45 | 176.7 MB | 22 s |
| `large` | 10,000,000 | 7 | 7.31 GB | 407 s |

The `large` run by format, at 10,000,000 rows of the 8-column `events` schema (`--codec zstd`):

| Format | Rows written | Size | Wall clock |
|---|---|---|---|
| `parquet` | 10,000,000 | 363.8 MB | 18.9 s |
| `txt` | 10,000,000 | 1010.7 MB | 19.6 s |
| `csv` | 10,000,000 | 1010.7 MB | 20.8 s |
| `tsv` | 10,000,000 | 1010.7 MB | 21.4 s |
| `excel` | 1,048,575 | 72.7 MB | 97.5 s |
| `json` | 10,000,000 | 1.96 GB | 114.6 s |
| `jsonl` | 10,000,000 | 1.96 GB | 114.6 s |

- JSON and JSONL take roughly twice the disk space of CSV and five times as long to write, because every record repeats every field name. That cost is the reason to have them as large fixtures.
- Parquet is about a third of the size of the smallest text format and the fastest to write.
- XLSX is the slowest per row by a wide margin, although it stops at about a tenth of the rows.

## Excel's row ceiling

XLSX holds 1,048,576 rows including the header, so 10,000,000 rows cannot fit. The `--excel-overflow` option chooses what happens:

| Value | Result |
|---|---|
| `cap` (default) | Writes 1,048,575 data rows and records `truncated at Excel's 1,048,576-row sheet limit (header included)` in that file's manifest entry. A workbook at exactly the ceiling is a useful fixture. |
| `shard` | Writes `events_large.part01.xlsx`, `events_large.part02.xlsx` and so on. Each holds a full sheet, except the last, and has its own manifest entry. |
| `skip` | Writes no `.xlsx`. The run reports a skip with the reason, and the manifest gets no entry. |

## Reading the manifest instead of the data

`MANIFEST.md` in each output root describes a file without the need to open it. For each file it gives the name, path, format, row count, column count, size, schema, profile, seed, generation time and a description.

Column definitions (name, logical type, Arrow type, null percentage and distribution) appear once per schema in a `Schemas` section that every file links to. Repeating them for each file would make up two thirds of the committed corpus by size, because the `wide` schema has 200 columns.

`manifest.json` beside it holds the same content in machine-readable form, and the Markdown is rendered from it. Regenerating one profile leaves the entries of the other profiles intact. An entry whose file no longer exists is removed on the next render, so the manifest never lists a missing file.

## Determinism

The values of a column depend on the seed, the schema name, the column name and the column's own definition. Two consequences follow:

- The same request produces byte-identical files. For `.parquet` and `.xlsx` this holds only with the same library versions and, for `.xlsx`, on the same platform; the workbook's creation date is pinned. No option exposes the batch size, because changing it would change the values drawn.
- Adding, removing or reordering a column leaves the values of every other column unchanged, because each column is seeded from its own name and not from its position. The exception is a file of more than one batch: the batch size is a power of two derived from the column count, and a column count that moves it to another size changes the values drawn.

## Seeded defect corpora

`generate` writes datasets by profile. `corpus` writes many small structured variants of one class of defect or file shape, for a differential run that needs more inputs than the repository's fixtures:

```sh
uv run --project tools/mockdata python -m mockdata corpus <family> --seed S --count N --out DIR
```

It prints one line:

```
corpus <family> seed S count N digest <sha256>
```

- `--seed` and `--count` are required.
- `DIR` must be empty or missing, and outside any git checkout, so the command never writes into the repository tree.
- The command writes exactly `N` files into `DIR`, except for [`producers`](#installed-producers).
- A smaller `--count` is a prefix of a larger one for the same seed, so any reported size can be regenerated.
- The digest is the SHA-256 of `<relative path>\0<sha256 of the file>\n` for every file in sorted path order.
- `valid_shapes` also takes `--scale`, and its line reads `count N scale ci digest <sha256>`.

A differential run compares two Iqleb binaries, a base and a head. It converts each input to every allowed target and inspects it with both, and compares the results. To add the generated files to the repository's fixtures, pass the directory as it is:

```sh
node scripts/diff-fixtures.mjs --base-ref origin/main --corpus DIR
```

The command exits with 1 on any difference. A new refusal is a case that the base converts and the head refuses; with `--fail-on-new-refusal`, only new refusals and timeouts give exit code 1. See [Differential evidence](../contributing/workflow/evidence-and-sweeps.md#differential-evidence).

### Families

"Standard library" means that the family needs only Python. "Locked" means that the version is pinned in `tools/mockdata/uv.lock`.

Text and JSON:

| Family | Files | Needs |
|---|---|---|
| [`delimited`](#delimited) | 48 named cases, then seeded variants | standard library |
| [`wide_notes`](#wide_notes) | seeded wide tables for the notes that list columns | standard library |
| [`jsonnumbers`](#jsonnumbers) | 486 named cases, then seeded variants | standard library |
| `textshapes` | seeded CSV, JSON Lines and XML files with the same eight kinds of records: plain, quoting, BOM, CRLF, sparse, Unicode, header only and many | standard library |
| `captions` | seeded SRT, WebVTT and LRC files | standard library |
| `contacts` | seeded vCard and iCalendar files | standard library |
| `geodata` | seeded GeoJSON, GPX and KML files | standard library |

Documents and workbooks:

| Family | Files | Needs |
|---|---|---|
| `docx` | seeded DOCX files of paragraphs, headings, tables, formatted runs, an empty body or hundreds of paragraphs, with every ZIP time and document date pinned to 2000-01-01 | `python-docx` (the locked `corpus` extra) |
| [`rst-reader`](#rst-reader) | seeded reStructuredText documents of prose, inline markup and names, in rotation, with link targets | standard library |
| `valid_shapes` | valid XLSX, ODS and XLS files at format limits; takes `--scale ci` ([details](valid-shapes.md)) | standard library |
| `workbook` | seeded `.ods`, `.xlsx` and `.xlsm` packages, Deflate or Stored, with optional extra fields and whitespace padding | standard library |
| [`xls`](#xls) | seeded Excel 5/95 and 97-2003 workbooks | standard library |
| [`xlsb`](#xlsb) | seeded `.xlsb` workbooks of shared-string, inline-string and mixed text cells | standard library |

Columnar files and databases:

| Family | Files | Needs |
|---|---|---|
| [`parquet`](#parquet) | seeded schemas, row counts and writer options | `pyarrow` (locked) |
| [`parquet-pages`](#parquet-pages) | seeded files that vary page checksums, codecs, page versions and encodings | `pyarrow` (locked) |
| [`parquet_text`](#parquet_text) | seeded string and list-of-string columns with an optional invalid UTF-8 defect, over four page encodings | `pyarrow` and `numpy` (locked) |
| [`parquet_large`](#parquet_large) | seeded files of 8,191 to 16,385 rows with long strings, a float column with NaN, and list and struct columns, under four footer-statistics writers | `pyarrow` and `numpy` (locked) |
| [`parquet_wide`](#parquet_wide) | seeded files of 1 to 50,000 columns and zero to 200 rows, under six codec settings | `pyarrow` (locked) |
| [`columnar_text`](#columnar_text) | seeded text columns in Parquet, Arrow IPC and ORC files | `pyarrow` and `pyorc` (locked) |
| [`arrow_ipc`](#arrow-ipc-families) | seeded lists and list views | `pyarrow` (locked) |
| [`arrow_ipc_dictionaries`](#arrow-ipc-families) | seeded dictionaries that grow by delta batches | `pyarrow` (locked) |
| [`arrow_ipc_runs`](#arrow-ipc-families) | seeded run-end-encoded columns | `pyarrow` (locked) |
| [`orc`](#orc) | seeded ORC files from two writers | `pyarrow` and `pyorc` (locked) |
| `avro` | seeded object container files: reused named types, logical types, nested arrays, maps and unions, empty blocks, and the `null`, `deflate`, `snappy` and `zstandard` codecs | standard library |
| [`sqlite`](#sqlite) | seeded `.sqlite` databases with plain, `WITHOUT ROWID` and generated-column tables, views, triggers, indexes, FTS5 and R-Tree tables with their shadow tables, user tables named like shadow tables, and tables of a missing module | standard library |

Images:

| Family | Files | Needs |
|---|---|---|
| [`images`](#images) | seeded still and animated PNG, BMP, GIF and TIFF files in rotation | standard library |
| [`stills`](#stills) | seeded PNG, JPEG, BMP, WebP and APNG files in rotation, 200 of each per 1,000 | standard library |
| [`jpeg_app14`](#jpeg_app14) | seeded JPEGs over every Adobe `APP14` transform, 216 combinations per cycle | standard library |
| `image_fanout` | seeded multi-page TIFF and animated GIF, APNG and WebP files, up to 5,000 frames (TIFF up to 40 pages, WebP up to 200 frames) | `Pillow` (locked) |

Archives:

| Family | Files | Needs |
|---|---|---|
| `tar-reader` | seeded `.tar.gz` archives of small files followed by hard links to seeded earlier files | standard library |
| `tar-reader-entries` | seeded `.tar.gz` archives of files, directories, symbolic links and FIFOs (some with bodies), hard links, hard links to hard links, and extended-header files | standard library |
| `zip-reader` | seeded `.zip` archives of stored and deflated files, symbolic links, directories, FIFOs and empty entries | standard library |
| `zip-package` | seeded `.zip` packages under common packaging conventions, each at two entry counts | standard library |

Real writers:

| Family | Files | Needs |
|---|---|---|
| [`producers`](#installed-producers) | files written by LibreOffice, pyarrow, reportlab, fpdf2, WeasyPrint, Chromium, Pillow and tifffile | the installed producers |

### What a digest depends on

The bytes of a file depend on the library that writes them, so a digest holds only for the versions that produced it.

| Family | The digest depends on |
|---|---|
| `delimited`, `jsonnumbers` | the seed and the standard library's `random`, which is stable across the supported Python versions |
| `stills` | the seed and `random`; its Deflate streams are stored blocks, so the zlib build does not matter |
| `xls`, `xlsb` | the seed and the standard library; `xlsb` is Deflate-compressed, so that includes the zlib build |
| `parquet`, `parquet-pages`, `orc` | the `pyarrow` and `pyorc` pinned in `tools/mockdata/uv.lock` |
| `docx` | the `python-docx` and `lxml` pinned in the `corpus` extra of `uv.lock` |
| `sqlite` | the SQLite library of the Python that runs the command; `uv run` pins the interpreter only to a range |

The digest of any other family marked "locked" likewise holds for the pinned library versions. The command does not print a lock hash.

`docx` needs the extra:

```sh
uv run --project tools/mockdata --extra corpus python -m mockdata corpus docx --seed S --count N --out DIR
```

Without the extra the other families still run, and `docx` fails on import.

### delimited

This family writes its named cases first, in the order below, and truncates them at `--count`. Cell values come from the seed, so the digest differs by seed even when only named cases are written.

1. `late_type_r{9999,10000,10001}_c{1,2,5,20,60}.csv`: integer columns where the record at that data row carries marker text (`NA`, `N/A`, `null`, `abc`, `-`, `?`) in one or more seeded columns, followed by three valid rows. They check that the late-type note names every affected column.
2. `wrapper_{class}_{start,middle,end}.json`: a JSON object of nine members with the defect in the first, fifth or last member. They check that a syntax error in a wrapper object is located by line and column. `valid` and `dupkey` parse as JSON; the other classes do not.
3. `late_type_r1000000_c{1,2,3}.csv`: the late-type failure at row 1,000,000, limited to one to three columns because each file is about 10 MB.
4. `variant_NNNN_<tags>.{csv,tsv,psv,txt,jsonl}`: seeded files with LF, CRLF or CR line ends, an optional BOM, minimal or all-field quoting, embedded delimiters, quotes and newlines, one to 120 columns, and optionally a ragged row, a late type failure or both. The tags in the name give the line end and say whether the file has a BOM, a late failure or a ragged row.

The wrapper classes are:

| Class | Defect |
|---|---|
| `valid` | none |
| `colon` | missing colon |
| `strkey` | number as key |
| `value` | missing value |
| `badkey` | bad escape in the key |
| `dupkey` | duplicate key |
| `missingcomma` | missing comma |
| `trailingcomma` | trailing comma |
| `unclosed` | object never closed |
| `unterminated` | string never closed |

### wide_notes

This family writes `wide_NNNN_<kind>_c<width>.csv` (and `.xlsx` for `formulas`) in rotation over five kinds. It checks that the notes that name columns stay short when many columns are affected or the names are long.

| Kind | Content |
|---|---|
| `late` | 10,001 rows of `1`, then a row with markers or text in a seeded subset of columns, then one more row of `1` |
| `markers` | a marker in a seeded subset of typed columns within the sample |
| `rounding` | integers past 2^53, 17-digit decimals and timestamps past 9999 |
| `nonfinite` | `nan` and `inf` |
| `formulas` | a workbook whose seeded columns hold uncalculated formulas with `fullCalcOnLoad` |

The width is drawn from 1 to 5,000 columns, or from 1 to 200 for `late`. In about 30% of the files every third column has a 60-character tail on its name.

### jsonnumbers

This family places every number shape of the JSON grammar where a reader can meet it. It checks that a number outside the float range gets the same treatment in a wrapper object as in a plain array.

- Numbers: integers at and past the `i64` and `u64` limits, fractions, exponents, `1e400`, `-1e400`, `1e-400`, `1E+999`, `0e999999999999`, and a one-million-digit integer.
- Places: a plain array, a `.jsonl` line, a wrapper's data array, a non-data wrapper member (array, scalar or nested object) and a record, nested up to 64 levels.
- Invalid input: 22 kinds of malformed or ambiguous JSON beside `1e400`, such as a missing colon, a leading zero, `NaN`, a comment or a duplicate key.

File names are `num_<form>_<n>`, `depth_<place>_d<depth>_n<n>`, `bad_<form>_<kind>`, `big_<form>` and `variant_NNNN_<spot>_d<depth>`. The 486 named cases are truncated at `--count`, so a count of 600 includes 114 seeded variants. The named cases do not depend on the seed.

### rst-reader

This family writes `rst_reader_NNNN_<kind>.rst`, rotating `prose`, `markup` and `names`.

The step test of the reStructuredText inline reader (`core/src/rich_content/markup/build/work_tests.rs`) cannot run Python. It builds its text with the Rust function `rst_reader_family` and compares the reader's work counter at N and at 8N words.

### xls

This family writes `xls_NNNN_<shape>_<biff5|biff8>.xls` files with up to 11 rows of numbers, labels and formula cells. The formula cells have number, text, boolean and error cached results. The files are built by hand in the BIFF5 or BIFF8 record layout.

The shape says what else the workbook holds:

| Shape | Extra content |
|---|---|
| `plain` | nothing |
| `text` | a well-formed `NAME` record |
| `short` | a `FORMULA` record of 16 to 21 bytes with id `0x0006`, `0x0206` or `0x0406` and a seeded result: number, text, boolean, error or empty |
| `name` | a `NAME` record of 14 to 30 bytes with a seeded formula byte count and character count |

### xlsb

This family writes `xlsb_NNNN_<kind>.xlsb` packages of one to 600 rows and one to six columns under a header row of inline text, in rotation over three kinds:

| Kind | Cells |
|---|---|
| `shared` | name items of the shared-string table (`BrtCellIsst`) |
| `inline` | hold their own text (`BrtCellSt`) |
| `mixed` | draw from those two and the short, rich-string and formula-string records |

Texts are up to 3,000 characters of ASCII, Latin-1, CJK or a single letter. `shared` and `mixed` files have one, three or forty shared items. The family checks that a change to the `.xlsb` reader's memory charge causes no [new refusal](#seeded-defect-corpora) at the default memory budget.

### parquet

This family writes `parquet_NNNN.parquet` files of zero to 300 rows and one to eight columns. The column types are int32, int64, float64, bool, string, binary, date32, timestamp, decimal128, list and struct. The null rate, compression, dictionary, statistics, data page version and row-group size are seeded.

### parquet-pages

This family writes `parquet_pages_NNNN.parquet` files for the page checksum and delta-length checks. Each has an int32, an int64, a float64, a string and a binary column, and zero to 6,000 rows with a seeded null rate and string prefix.

| Option | Values |
|---|---|
| Codec | none, snappy, gzip, zstd, lz4 or brotli |
| Data page version | 1.0 or 2.0 |
| Data page size | 512 bytes, 4 KiB or 1 MiB |
| Row-group size and statistics | seeded |
| Page checksum | in about 60% of the files |
| Encoding mode | dictionary, plain or delta |

Delta mode uses `DELTA_BINARY_PACKED` for the integers, `DELTA_BYTE_ARRAY` for the string and `DELTA_LENGTH_BYTE_ARRAY` for the binary column.

### parquet_text

This family writes `text_NNNN_<shape>_<kind>_<encoding>_<expected>.parquet` files of 5 to 16,385 rows in one `t` column. The codec, data page version and row-group size are seeded, and a flat column can hold nulls.

| Name part | Values |
|---|---|
| `<shape>` | `flat`, or `list` for a list of strings |
| `<kind>` | `none`, or the one defect in the file (see below) |
| `<encoding>` | the page encoding: `dict`, `plain`, `deltalen` or `deltabyte` |
| `<expected>` | `ok`, or `r<N>`, the 1-based row of the first value that is not valid UTF-8 on its own |

The defects are written with unchecked buffers:

| Kind | Defect |
|---|---|
| `lone_continuation` | a value that starts with a continuation byte |
| `truncated` | a value that ends inside a character |
| `split` | a character cut across two adjacent values |
| `bad_lead` | a byte that no character starts with |

`r<N>` is the row that a reader must name. The file name is the oracle, so a check compares the message with it and needs no manifest. Every seventh file has 8,192, 8,193 or 16,385 rows, so that the defect can fall in a later batch.

### parquet_large

This family writes `large_NNNN_<rows>_<writer>.parquet` files in a cycle of sixteen.

`<rows>` steps through 8,191, 8,192, 8,193 and 16,385. These are the row counts on either side of the 8,192-row batch that `inspect` uses to decide between the footer and a scan (`core/src/read/parquet/stats.rs`).

`<writer>` steps through four footer shapes:

| Writer | Footer |
|---|---|
| `plain` | pyarrow with statistics: minimums and maximums with both exact flags true |
| `nostats` | pyarrow without statistics |
| `inexact` | a pyarrow footer rewritten so that the minimum and maximum of every string column carry no exact flags |
| `truncated` | a pyarrow footer rewritten so that those values are cut to 16 bytes, the maximum's last byte raised so that it still bounds the values, with no exact flags, as parquet-rs and Polars record them |

Every file has these columns, with a seeded codec, dictionary, data page version and row-group size:

| Column | Type |
|---|---|
| `id` | int64 |
| `s` | nullable string of 40 to 200 bytes |
| `f` | float64 with NaN |
| `l` | list of int32 |
| `st` | struct of an int32 and a long string |

The `ParquetWriter` of pyarrow cannot write the `inexact` or `truncated` shape. `tools/mockdata/mockdata/parquet_footer.py` therefore decodes the Thrift compact footer, edits the column statistics and writes it back, with no dependency beyond the standard library. With no edit it reproduces the footer byte for byte (`tools/mockdata/tests/test_corpus_parquet_large.py`).

On `inexact` and `truncated` files of 8,193 rows or more, `iqleb inspect --json` names the string columns it scanned in `statsScope.gaps.scanned`.

### parquet_wide

This family writes `parquet_wide_NNNN_<width>.parquet` files. The width is 1, 2, 17, 300, 1,000, 5,000, 10,000 or 50,000 columns.

| Width | Rows | Column types |
|---|---|---|
| up to 5,000 | zero to 200 | int64, string, float64, struct and list |
| 10,000 | zero or one | int64, string, float64, struct and list |
| 50,000 | zero or one | int64 |

The compression (none, snappy, gzip, brotli, lz4 or zstd), dictionary, statistics, data page version and row-group size are seeded.

### columnar_text

This family writes `columnar_text_NNNN_<writer>.{parquet,arrow,orc}` files of 1 to 20,000 rows, in rotation over eight writers:

| Writer | File |
|---|---|
| `parquet_dictionary`, `parquet_plain`, `parquet_delta` | dictionary, plain and delta-encoded Parquet |
| `ipc_plain`, `ipc_dictionary` | plain and dictionary-encoded Arrow IPC with no compression, zstd or lz4 |
| `orc` | ORC |
| `parquet_one_value`, `ipc_one_value` | Parquet and Arrow IPC files whose one dictionary column refers to a single value of up to 2,000 characters from every row |

The files of `parquet_dictionary`, `parquet_plain`, `parquet_delta`, `ipc_plain` and `ipc_dictionary` have an id, a repetitive or wide string column, a nullable copy of it and a double. The ORC files have the same columns without the nullable copy.

### Arrow IPC families

| Family | Shapes | Value types |
|---|---|---|
| `arrow_ipc` | lists, large lists, list views, large list views, views of views and structs of views, with overlapping, out-of-order, empty and null slots | integer, string, binary, float, boolean, date, timestamp, decimal and struct |
| `arrow_ipc_dictionaries` | dictionaries that grow by delta dictionary batches, in one to three columns, with short and long runs | twenty-two types: integers, floats, booleans, text, binary, dates, timestamps, durations, intervals, decimals, lists, maps, structs and views |
| `arrow_ipc_runs` | run-end-encoded columns with 16, 32 and 64-bit run ends, many runs, and runs nested in structs and lists | integer, float, boolean, string, binary, date, timestamp, decimal and struct |

### orc

This family writes `orc_NNNN_<compression>.orc` files of eight kinds in rotation, one per index modulo 8:

| Index modulo 8 | File |
|---|---|
| 0, 1 | a pyarrow timestamp column: microsecond or nanosecond, whole-second and fractional values mixed, nulls |
| 2 | a pyorc timestamp column |
| 3 | a pyorc decimal column whose precision steps through 1 to 38 |
| 4, 5 | a pyorc file of one to five columns drawn from every scalar type and nested list, map and struct types |
| 6 | a pyarrow table of timestamp, decimal, list and struct columns |
| 7 | a zero-row pyorc file |

Each file uses one of the five ORC compressions Iqleb reads (uncompressed, snappy, zlib, lz4 and zstd; Iqleb refuses LZO) and a seeded stripe size and batch size. The process time zone is set to UTC, so the writer zone of pyarrow does not depend on the machine.

### sqlite

This family writes `sqlite_NNNN.sqlite` databases. Each has:

- one to five plain tables;
- up to two virtual tables: FTS5, R-Tree or a module that does not exist;
- with a 40% chance per table, a plain table named like one of its shadow tables.

It checks that the table list of a SQLite database stays correct with shadow-table names, look-alike names and an unavailable module.

### images

This family writes files in rotation over 25 layouts:

| Format | Layouts |
|---|---|
| PNG | 15: gray, palette, gray with alpha, RGB and RGBA at every legal bit depth |
| BMP | 8, 24 and 32 bits |
| GIF | one and three frames |
| TIFF, uncompressed | gray and RGB at 8 and 16 bits, RGBA at 8 bits |

Sides are 1 to 257 px, with noise, gradient or flat pixels.

### stills

This family writes `image_NNNN_<kind>.<ext>` files, one kind per index modulo 5 in the order PNG, JPEG, BMP, WebP, APNG. A count of 1,000 gives 200 of each. Sides are 1 to 159 px, or 2 to 159 px for the canvas of an APNG.

| Kind | Content |
|---|---|
| PNG | one of 15 depth and color-type pairs (1 to 16 bits; gray, RGB, palette, gray with alpha, RGBA), with or without Adam7 interlacing, filter type 0 or 2, and optional `gAMA`, `pHYs` and `tRNS` chunks |
| JPEG | a baseline file of one or three components, 4:4:4, 4:2:0, 4:2:2 or 4:4:0, with a seeded quantization value, a seeded DC level for every block and no AC coefficients |
| BMP | 1, 4, 8, 24 or 32 bits per pixel, bottom-up or top-down |
| WebP | a flat lossless image with or without alpha, plain or inside a `VP8X` container |
| APNG | two to four frames over the nine 8-bit and 16-bit color types Iqleb reads, with sub-rectangles, dispose and blend operations, and a hidden default image in a quarter of the files |

### jpeg_app14

This family writes `jpeg_NNNN_<layout>_ids<n>_adobe<t>_<jfif|nojfif>_<mode>.jpg` files. It walks a fixed table of 216 combinations and repeats it when `--count` is larger.

| Name part | Values |
|---|---|
| `<layout>` | `grey`, `three` or `four` components |
| `ids<n>` | the number of the component-id set, 0, 1 or 2. In that order the ids are 1, 0 or 7 for `grey`; (1,2,3), (0,1,2) or (R,G,B) for `three`; (1,2,3,4), (0,1,2,3) or (C,M,Y,K) for `four` |
| `adobe<t>` | `none` for no `APP14` marker, or the transform byte 0, 1, 2, 3 or 255 |
| `jfif`, `nojfif` | with or without a JFIF marker |
| `<mode>` | `baseline` or `progressive` |

- The side is a seeded 1 to 47 px, and the quantization value and the DC level of every block are seeded.
- `three` files are 4:4:4 or 4:2:0.
- A progressive file is one interleaved DC scan followed by one AC scan per component that holds only end-of-band codes.
- The files have no ICC profile, no restart markers and no AC coefficients, so they check how the color model is chosen, not texture.

### Installed producers

The `producers` family runs the real writers that are installed. It writes at most `N` files, one per pair of producer and format, and a pair whose producer is missing writes nothing. An ODS or XLSX file from LibreOffice comes with a `<name>.values.csv` file, outside the count, that holds the values it was made from.

`cargo xtask producer-replay` drives this family; see [Producer replay](stability/status-and-replays.md#producer-replay).

### Adding a family

Every module of `mockdata/corpus/` is a family. `corpus/__init__.py` imports each sibling module by discovery, and the module registers its name with `FAMILIES.register` or `per_index`. The name may differ from the module name: `parquet_pages.py` registers `parquet-pages`. A new family adds no line to a shared file. `test_every_corpus_module_registers_a_family` fails when a module registers nothing.

A family is a function of `(seed, count)` that yields `(relative path, bytes)`. It draws only from `derive(seed, ...)` and pins every timestamp or random id that the library writes.

`tools/mockdata/tests/test_corpus_determinism.py` finds the family by its registration and checks that one seed gives one digest, that a smaller count is a prefix and that another seed gives a different digest. It leaves out `producers`. A test file for the family holds only the checks of its content.

## Why this and `bench/` both exist

`bench/src/` generates a fixed corpus in Rust, sized for criterion and cached under `target/bench-corpus/`: CSV, JSON and JSONL files, compressed JSON, XLSX, SQLite, Parquet and Arrow IPC, described in [`bench/README.md`](../../bench/README.md#the-corpus). Where `convert()` of `iqleb-core` cannot write a shape, it uses `rusqlite`, `rust_xlsxwriter`, `arrow` and `parquet` directly. That corpus is part of the benchmark harness, because `cargo bench` must not need a Python environment.

`tools/mockdata` covers everything else: arbitrary scale, null rates, distributions, adversarial text, nested types, formats the bench corpus does not cover, and a manifest that describes the files. Neither replaces the other.

## Extending it

A column type, a schema, a distribution or a format is one decorated class or function. [`tools/mockdata/README.md`](../../tools/mockdata/README.md#adding-things) has worked examples and the rules that matter: draw with NumPy over the whole batch, declare the formats a schema supports, and never edit `MANIFEST.md`.

A schema can also be written as a `.json` or `.yaml` file and passed with `--spec`, without any Python.

## Verification

### The files are valid Iqleb input

These results come from runs of `iqleb` on generated files:

- `iqleb inspect` on `small/csv/customers_small.csv` infers all thirteen column types exactly as the generator declares them (integer, string, float, boolean, date, timestamp).
- `iqleb inspect` on `large/parquet/events_large.parquet` reports `rows: 10,000,000`, which matches the manifest.
- `sample/parquet/nested_sample.parquet` converts to JSONL with its struct and list columns intact.
- `sample/csv/text_edge_sample.csv` round-trips its right-to-left and emoji text unchanged.

The CSV writer stores an empty string as `""` and a null as a bare empty field. Iqleb reads both as null, so `text_edge` does not keep that distinction through CSV; see [Empty strings and nulls](../reference/formats/tabular/delimited.md#empty-strings-and-nulls).

### The engine reads the committed corpus

Three modules of the `integration` test binary (`core/tests/integration.rs`) read the sample corpus on every Rust test run:

| Module | Checks |
|---|---|
| `generated_datasets` | converts every committed file to two other formats and compares the result with the shape that `manifest.json` declares |
| `generated_decimals` | exact fixed-point decimals from Parquet to other formats |
| `roundtrip` | exact fixed-point decimals through intermediate formats |

A generator change that produces files the engine cannot read fails the Rust gate, with the corpus file named.

The `decimal128` columns of the `financials` schema must come out of the engine as the exact digits the generator wrote, trailing zeros included. A rescaled or floating-point decimal is still a valid number, so only an exact comparison finds the error. The schema exercises three precisions across three Parquet physical encodings through `store_decimal_as_integer=True`:

| Column | Precision | Scale | Stored as |
|---|---|---|---|
| `tax_rate` | 5 | 4 | `INT32` |
| `amount`, and the nullable, signed `adjustment` | 18 | 2 | `INT64` |
| `unit_price` | 38 | 6 | 16-byte fixed-length byte array |

The decimal modules verify that:

- Parquet physical encodings, type lengths and logical metadata match the declared precisions;
- exact string values, declared fractional scales, negative numbers and null entries survive without truncation or loss of float precision across Parquet, Arrow IPC, CSV, TSV, JSON and JSONL;
- full round trips through intermediate formats keep the values, for example Parquet to Arrow IPC to text or Parquet.

### The framework's own tests

The Rust gate (`cargo xtask preflight`) does not run the Python tests. Run them with:

```sh
uv run --project tools/mockdata pytest -q
```

Running the tests or regenerating the sample corpus requires `uv` and Python 3.11 or later. `uv` installs `pyarrow` and the other locked packages. The suite takes about two minutes. It covers:

- declared and actual Arrow types for every registered column type;
- null rates and categorical weights within tolerance at 50,000 rows;
- exact values and declared scale for the `decimal128` type;
- a round trip through an independent reader for every writer;
- the `cap`, `shard` and `skip` branches of Excel overflow;
- manifest fields, incremental update and pruning;
- the committed-corpus comparison described in [Regenerating the sample corpus](#regenerating-the-sample-corpus);
- the determinism and content of the corpus families.

A test whose optional package is missing is skipped. The `orjson` comparison needs the `fast` extra, the `.yaml` spec test needs the `yaml` extra, and the `docx` family needs the `corpus` extra.
