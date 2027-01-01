# Tabular interoperability with real producers

This page records how Iqleb's tabular conversions are checked against other programs, in both directions. Files written by those programs convert to the values their sources hold, and readers that are not part of Iqleb read its output back to those values.

A match means the projection documented in [Spreadsheets](../reference/formats/tabular/spreadsheets.md), [Writing Excel and ODS workbooks](../reference/formats/tabular/spreadsheet-output.md) and [Parquet and Arrow](../reference/formats/tabular/parquet-arrow.md). It does not mean that the source schema is preserved identically.

| Check | Programs | Run | Result |
|---|---|---|---|
| [Producer files](#producer-files-libreoffice-pyarrow-and-openpyxl) | LibreOffice, pyarrow, openpyxl, Python `csv` and `json` | 2026-11-24, repeated 2026-12-25 | 31 PASS, 0 FAIL |
| [Independent libraries](#independent-libraries-in-both-directions) | pyarrow, DuckDB, pandas, LibreOffice and others | 2026-12-24 | 43 checks, no unlisted difference |
| [Spreadsheet workbooks](#spreadsheet-workbooks) | LibreOffice, openpyxl, xlwt, pandas | 2026-12-30 | 29 checks, no difference |

All runs are on Linux, and none of them is a release-candidate run. Microsoft Excel and the packaged Windows app are [not covered](#not-covered).

## Producer files: LibreOffice, pyarrow and openpyxl

### Conditions of 2026-11-24

| Item | Value |
|---|---|
| Binary | `cargo build --release --locked -p iqleb-cli`, `iqleb 0.1.0`, sha256 `207c775934578092a0e996f3ef3bf220e2096422f5616d7cef98585a7d97b0fc` |
| Host | Ubuntu 24.04.5 LTS, kernel 6.18.44, rustc 1.97.0 |
| Producers and readers | LibreOffice 24.2.7.2 420(Build:2) (`soffice --headless`), pyarrow 18.1.0 and openpyxl 3.1.5 in a Python 3.13.18 venv (`pip install pyarrow==18.1.0 openpyxl==3.1.5`) |
| Result | 31 PASS, 0 FAIL; source hashes unchanged after the run (T09) |

The run was repeated on 2026-12-25 with a debug build and the same versions of the producers and readers: 31 PASS, 0 FAIL. The two builds differ in P-PQ-3, the XLSX output of an integer past 15 digits:

| Build | Output for an integer past 15 digits |
|---|---|
| 2026-11-24 | A rounded number with a `Rounded 1 integer …` note, as documented for that build |
| 2026-12-25 | A text cell with every digit. The P-PQ-3 row below describes this output |

### Fixtures

The sources and producer scripts are in [`core/tests/fixtures/producer-interop/`](../../core/tests/fixtures/producer-interop/README.md), with the manifest of cell values, producer steps and hashes. All content is synthetic and written for this record.

`book.fods` is the source workbook. LibreOffice converts it to `.xlsx`, `.ods` and a `Summary`-only `.csv`. Its sheets, in order, are:

- `Lookup`, which is hidden;
- `Summary`, with leading-zero text IDs, Arabic and other non-Latin text, an integer of 12 digits, a negative integer, decimals, booleans, dates, date-times, a multi-line quoted cell, a two-decimal number format, empty cells and an all-empty column;
- `Second`, with two rows.

`generate_pyarrow.py` writes one table in five forms: Parquet with two row groups, Arrow IPC file, Arrow IPC stream, and Feather V2 with LZ4 and with Zstandard. The table holds:

- int64, including 2^53 + 1 and the int64 minimum;
- empty and Arabic strings;
- `decimal128(10, 2)`;
- `timestamp[us]` with a pre-1970 value, and `date32`;
- float and bool;
- a dictionary column;
- nulls in most columns.

`generate_openpyxl.py` writes a synthetic workbook and `text_ids.csv` for the T rows. The sha256 of `text_ids.csv` starts with `d617cb63`.

### Reproduce the producer checks

The commands need `soffice`. Run them in an activated Python virtual environment, so that `python` finds the installed pyarrow and openpyxl.

```sh
cargo build --release --locked -p iqleb-cli < /dev/null
pip install pyarrow==18.1.0 openpyxl==3.1.5 < /dev/null
F=$PWD/core/tests/fixtures/producer-interop
W=$(mktemp -d)
for f in 'xlsx:Calc MS Excel 2007 XML' ods 'csv:Text - txt - csv (StarCalc):44,34,76,1,,0,true,true,false,false,false,2'; do
  soffice -env:UserInstallation=file://$W/lohome --headless --convert-to "$f" --outdir $W $F/book.fods < /dev/null
done
python -I $F/generate_pyarrow.py $W < /dev/null
python -I $F/generate_openpyxl.py $W < /dev/null
python -I $F/check_interop.py $PWD/target/release/iqleb $W < /dev/null
```

The last command prints one tab-separated row per check (ID, route, result, exact `iqleb` command, proof) and a `SUMMARY pass=N fail=N` line.

LibreOffice writes a creation time into `.xlsx` and `.ods`, so their bytes differ per run. The pyarrow files and `text_ids.csv` are byte-stable for the same versions.

### Results

Every row in the tables below passes. In the commands:

- `$W` is the work directory of the reproduction commands, and outputs go to `$W/out`.
- Every `convert` command also takes `--overwrite`.

LibreOffice reads Iqleb's output with `soffice --headless --convert-to 'csv:Text - txt - csv (StarCalc):44,34,76,1,,0,true,true,false,false,false,1'`.

A row with two IDs covers two checks of the script, which use the same command shape and the same pyarrow fixture. T09 is a separate step: `sha256sum -c` over every input before and after the run finds the source hashes unchanged.

#### Files written by LibreOffice

| ID | Route | Command | Independent reader |
|---|---|---|---|
| L-XLSX-1 | LibreOffice XLSX, named sheet → Parquet | `iqleb convert $W/book.xlsx --sheet Summary --to parquet -o $W/out/lo-xlsx-summary.parquet` | pyarrow: 10 columns in order, 3 rows, every value equals the manifest; `int64, double, bool, date32[day], timestamp[us]`, all-empty column `string` |
| L-XLSX-2 | LibreOffice XLSX, named sheet → CSV | `iqleb convert $W/book.xlsx --sheet Summary --to csv -o $W/out/lo-xlsx-summary.csv` | Python `csv`: `00123`, `123456789012`, `true`, `2024-01-15T10:30:05`, multi-line quoted cell intact, nulls empty |
| L-XLSX-3 | LibreOffice XLSX, default sheet → Parquet | `iqleb convert $W/book.xlsx --to parquet -o $W/out/lo-xlsx-default.parquet` | pyarrow: `Summary` columns, not the hidden first sheet |
| L-XLSX-4 | LibreOffice XLSX, `--sheet all` → Parquet | `iqleb convert $W/book.xlsx --sheet all --to parquet --output-dir $W/out/lo-xlsx-all` | pyarrow: `book-Lookup`, `book-Second`, `book-Summary`; `Second` = `{x: [1, 2], y: [one, two]}` |
| L-XLSX-5 | LibreOffice XLSX, sheet list | `iqleb inspect $W/book.xlsx --list-sheets` | `0 Lookup worksheet (hidden)`, `1 Summary`, `2 Second` |
| L-ODS-1…5 | LibreOffice ODS, the same five routes | As L-XLSX-1…5 with `$W/book.ods` | the same values, types, files and listing |
| L-CSV-1 | LibreOffice CSV, `--all-strings` → Parquet | `iqleb convert $W/book-Summary.csv --all-strings --to parquet -o $W/out/lo-csv.parquet` | pyarrow: every column `string`; `00123`, `007`, `0` kept; `TRUE` and `2024-01-15 10:30:05` as LibreOffice wrote them |

#### Files written by pyarrow

| ID | Route | Command | Independent reader |
|---|---|---|---|
| P-PQ-1 / T06 | pyarrow Parquet → JSONL | `iqleb convert $W/pyarrow-18.1.0.parquet --to jsonl -o $W/out/pa.jsonl` | Python `json`: all 9 columns equal; `9007199254740993` and `-9223372036854775808` exact; decimal as text `"12.50"` with the `Changed column types` note; empty string kept apart from null |
| P-PQ-2 / T11 | pyarrow Parquet → CSV | `iqleb convert $W/pyarrow-18.1.0.parquet --to csv -o $W/out/pa.csv` | Python `csv`: `9007199254740993` and `-9223372036854775808` exact |
| P-PQ-3 / T07 | pyarrow Parquet → XLSX | `iqleb convert $W/pyarrow-18.1.0.parquet --to xlsx -o $W/out/pa.xlsx` | LibreOffice and openpyxl: `9007199254740993` and `-9223372036854775808` read as text with every digit, with the `Wrote 2 values as text in 'big' …` note ([long numbers](../reference/formats/tabular/spreadsheet-output.md#long-numbers-and-codes-as-text)); empty string written as an empty cell with the `Wrote 1 empty string …` note; `00123` and Arabic text kept |
| P.arrow / T08 | pyarrow Arrow IPC file → Parquet | `iqleb convert $W/pyarrow-18.1.0.arrow --to parquet -o $W/out/.arrow.parquet` | pyarrow: all values equal; decimal → `string` per the [column type policy](../reference/formats/tabular/parquet-arrow.md#column-type-policy); dictionary → `string` |
| P-lz4.feather | pyarrow Feather V2 (LZ4) → Parquet | `iqleb convert $W/pyarrow-18.1.0-lz4.feather --to parquet -o $W/out/-lz4.feather.parquet` | pyarrow: as P.arrow |
| P-zstd.feather | pyarrow Feather V2 (Zstandard) → Parquet | `iqleb convert $W/pyarrow-18.1.0-zstd.feather --to parquet -o $W/out/-zstd.feather.parquet` | pyarrow: as P.arrow |
| P-stream | pyarrow Arrow IPC stream saved as `.arrow` | `iqleb convert $W/out/stream.arrow --to parquet -o $W/out/stream.parquet` | exit 1, `it is an Arrow IPC stream, and Iqleb reads the Arrow IPC file format (Feather V2) — save it as a file instead.`, no output written; documented limitation |
| P-PQ-4 | pyarrow Parquet → Arrow IPC | `iqleb convert $W/pyarrow-18.1.0.parquet --to arrow -o $W/out/pa-out.arrow` | pyarrow: int64 values exact, strings, floats and booleans equal |

#### Files written by openpyxl and Python

| ID | Route | Command | Independent reader |
|---|---|---|---|
| T01 | openpyxl XLSX, named sheet → Parquet | `iqleb convert $W/openpyxl-book.xlsx --sheet Summary --to parquet -o $W/out/t01.parquet` | pyarrow: column types `string, string, int64, double, bool, date32[day], timestamp[us], string, string`, and `id_text` = `00123`, `007`, `0` |
| T02 | openpyxl XLSX, named sheet → CSV | `iqleb convert $W/openpyxl-book.xlsx --sheet Summary --to csv -o $W/out/t02.csv` | Python `csv`: every cell equals the value that `generate_openpyxl.py` writes |
| T03 | openpyxl XLSX, default visible sheet | `iqleb convert $W/openpyxl-book.xlsx --to parquet -o $W/out/t03.parquet` | pyarrow: `Summary` columns |
| T04 | openpyxl XLSX, `--sheet all` | `iqleb convert $W/openpyxl-book.xlsx --sheet all --to parquet --output-dir $W/out/t04` | three files, `Second` values |
| T05 | CSV `--all-strings` → Parquet | `iqleb convert $W/text_ids.csv --all-strings --to parquet -o $W/out/t05.parquet` | pyarrow: `02134`, `000042`, `b,"c"`, `d\ne`, null `qty` |
| T10 | openpyxl XLSX, sheet list | `iqleb inspect $W/openpyxl-book.xlsx --list-sheets` | `Lookup` hidden, `Second` listed |

#### Workbooks written by Iqleb

| ID | Route | Command | Independent reader |
|---|---|---|---|
| W-XLSX-1 | Parquet (from L-XLSX-1) → XLSX | `iqleb convert $W/out/lo-xlsx-summary.parquet --to xlsx -o $W/out/iq-summary.xlsx` | LibreOffice: the manifest values, booleans shown `TRUE`/`FALSE`, date-times `2024-01-15 10:30:05` |
| W-ODS-1 | Parquet (from L-XLSX-1) → ODS | `iqleb convert $W/out/lo-xlsx-summary.parquet --to ods -o $W/out/iq-summary.ods` | LibreOffice: as W-XLSX-1 |

LibreOffice writes a `TRUE`/`FALSE` cell as `t="b"` only when the cell has a boolean number format. Without one it writes the number 1 or 0, which Iqleb reads as a number, as the file says. This is not a defect.

## Independent libraries in both directions

`scripts/corpus/check-tables.py` checks both directions:

1. It makes a table of awkward values, converts it to every table output, including `delimited-text` with `;`, and reads each output back with a library that shares no code with Iqleb.
2. It converts files that other programs wrote and compares the values.

SQLite, Stata, SAS transport, dBASE, XML, ORC and Avro are checked as inputs only, because Iqleb writes none of them.

The script holds a list of known differences. It exits 1 on a difference that is not on the list, and on a listed one that no longer differs. All values are invented, and nothing is committed.

```sh
cargo build -p iqleb-cli --locked
python3 -I scripts/corpus/check-tables.py target/debug/iqleb < /dev/null
```

It needs `soffice` and the Python packages pyarrow, duckdb, pandas, openpyxl, odfpy, msgpack, cbor2, pymongo (for `bson`), pyreadstat, pyshp and fastavro.

### Results of 2026-12-24

| Item | Value |
| --- | --- |
| Build | Debug build |
| Readers and writers (odfpy reads through pandas) | pyarrow 27.0.0, DuckDB 2.0.1, pandas 3.1.2, openpyxl 3.1.5, odfpy 1.4.1, msgpack 1.2.4, cbor2 6.3.0, pymongo 4.20.3, LibreOffice 24.2.7.2, Python 3.13.18 (with its `sqlite3` and ElementTree), pyreadstat 1.3.9, pyshp 3.2.0, fastavro 1.14.0 |
| Outputs checked | Arrow IPC, Parquet, CSV, TSV, PSV, JSON, JSON Lines, MessagePack, BSON, CBOR, XLSX, ODS, delimited text |
| Inputs checked | Parquet, CSV, TSV, gzipped CSV and JSON from DuckDB; Parquet, Feather, XLSX, ODS, JSON and Stata from pandas; SQLite, Stata, SAS transport version 5, dBASE, XML, ORC and Avro from the other libraries; MessagePack, BSON, CBOR, JSON Lines and PSV from msgpack, pymongo, cbor2 and Python |
| Result | 43 checks, no unlisted difference, one listed difference: BSON truncates microseconds |

The BSON difference remains, because a BSON datetime holds milliseconds. The measured build truncates with no note. Iqleb reports the loss with a [`timestampPrecision` note](../reference/formats/binary-json.md), and `--fail-on-loss` refuses the conversion.

### Accepted differences

The script accepts these differences as the behavior of the reader:

- openpyxl returns OOXML `_xHHHH_` escapes undecoded, so the script decodes them.
- LibreOffice reads a carriage return and line feed pair as one line feed, and a lone carriage return in an `.ods` cell as a line feed. openpyxl and pandas check them exactly.
- LibreOffice is compared to about 15 significant digits and to the second.
- The pandas `.ods` reader drops the `<text:tab/>` element that the file holds. LibreOffice reads the tab.

It accepts these as documented projections of Iqleb or limits of the format:

- XLSX holds [integers of more than 15 digits](../reference/formats/tabular/spreadsheet-output.md#long-numbers-and-codes-as-text) as text and decimals as doubles. Its timestamps are within a millisecond in openpyxl.
- An empty string and a null read back the same from CSV, TSV, PSV, XLSX and ODS. The CSV, TSV, PSV and XLSX conversions [say so in a note](../reference/formats/tabular/delimited.md#empty-strings-and-nulls). [ODS stores the two differently](../reference/formats/tabular/spreadsheet-output.md#ods-nulls-and-empty-rows), and its conversion raises no note.
- XML element text is trimmed ([XML tables](../reference/formats/tabular/xml.md)).
- A SAS transport file records no encoding, so non-ASCII text needs `--input-encoding`. The dBASE file that pyshp writes declares none either.
- A decimal from CSV or JSON becomes a number without its trailing zeros ([delimited text](../reference/formats/tabular/delimited.md)).

ODS output refuses a cell that holds a control character XML cannot carry, with a sentence that names the column.

## Spreadsheet workbooks

`scripts/corpus/check-spreadsheets.py` checks workbooks in these steps:

1. It writes a workbook with openpyxl, has LibreOffice save it as `.xlsx`, `.xls` and `.ods`, and compares what Iqleb reads from each, sheet by sheet.
2. It converts the first sheet of each file to XLSX, ODS and CSV, skipping the file's own format, and reads the output with openpyxl or pandas. The value column of that sheet mixes kinds, so Iqleb writes it as text.
3. It converts a second workbook with whole number, decimal, boolean, date and timestamp columns, to check the value types in XLSX and ODS output.
4. It reads 2000 timestamps in the 1900 and 1904 date systems, including a `.xls` written by xlwt.
5. It reads one date serial from `.xls` and from `.xlsx`, and expects the same whole second from both.

All values are invented, and nothing is committed.

```sh
cargo build --release -p iqleb-cli --locked
python3 -I scripts/corpus/check-spreadsheets.py target/release/iqleb < /dev/null
```

It needs `soffice` and the Python packages openpyxl, xlwt, pandas and odfpy. pandas must be 3.1 or later: 3.0.5 drops the line breaks inside an ODS cell when it reads the file, and LibreOffice shows them in the same file.

### Results of 2026-12-30

| Item | Value |
| --- | --- |
| Build | Release build |
| Programs | LibreOffice 24.2.7.2, openpyxl 3.1.5, xlwt 1.3.0, pandas 3.1.2 with odfpy 1.4.1, Python 3.13.18 |
| Outputs checked | XLSX, ODS, CSV |
| Inputs checked | XLSX, XLS, ODS |
| Result | 29 checks, no difference |

### Accepted behavior

The script accepts this behavior, documented in [spreadsheets](../reference/formats/tabular/spreadsheets.md):

- A formula error reads as null.
- In an `.ods` column that holds a duration of a day or more, that duration and every time read as ISO 8601 durations.
- A number shown with a zero-padding format reads as that text from `.xlsx` and `.ods`, and as the number from `.xls`.

## Not covered

| What | Why |
|---|---|
| Excel as producer of XLSX and CSV fixtures | Needs Microsoft Excel |
| Excel reading Iqleb's XLSX | Needs Microsoft Excel |
| Packaged Windows app compared with the command line, including its data-loss notes and the saved preference to read all delimited columns as text | Needs the installed app on Windows |
| A release-candidate binary | None of these runs used one |
| pandas as producer in the producer-file check | Not installed there. pyarrow writes the files pandas would delegate to, and the other two checks use pandas |
| XLSB | None of the programs in the workbook check writes it |
| XLS and XLSB output | Iqleb writes neither |

## Tests

`core/tests/producer_interop.rs` locks the committed LibreOffice `.xlsx`, `.ods` and `.csv` and the pyarrow `.parquet` and LZ4 `.feather` to their converted values on every test run.
