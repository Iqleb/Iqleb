# Producer interoperability fixtures

Synthetic files written by LibreOffice and pyarrow, and the hand-written source of the LibreOffice files, read by `core/tests/producer_interop.rs`. The run record, commands and results are in [`docs/engineering/tabular-interop.md`](../../../../docs/engineering/tabular-interop.md).

`.gitattributes` keeps every file byte-exact, because the CSV holds a line break inside a quoted cell.

| File | Producer | Steps | sha256 |
| --- | --- | --- | --- |
| `book.fods` | hand-written flat ODS | source of the three LibreOffice files | `31f45e6b2ca039e2ca919c7cc14187fe608f6874f99863500f7f201ec55a3fa7` |
| `libreoffice-24.2.xlsx` | LibreOffice 24.2.7.2 | `soffice --headless --convert-to 'xlsx:Calc MS Excel 2007 XML' book.fods` | `b571d9d9926dbbeb9a4f0340cf1e8f0b8d263164f41f7ed5024d4f17b6ece360` |
| `libreoffice-24.2.ods` | LibreOffice 24.2.7.2 | `soffice --headless --convert-to ods book.fods` | `b31a44349d3fbf9f7cf0895d55b52da3e5ef616bce74f7e088283683b7ea34d1` |
| `libreoffice-24.2-summary.csv` | LibreOffice 24.2.7.2 | `soffice --headless --convert-to 'csv:Text - txt - csv (StarCalc):44,34,76,1,,0,true,true,false,false,false,2' book.fods` (UTF-8, sheet 2 = `Summary`, text quoted) | `3719d104877d19dbbde563df2c0768376312c88c2d5a53478b7fadb0d9fdd040` |
| `pyarrow-18.1.0.parquet` | pyarrow 18.1.0 | `python -I generate_pyarrow.py <dir>` (two row groups) | `06896714e7618ea12005225d0520ee5f9362306bfd23b0a84cfa4f85dc285ca5` |
| `pyarrow-18.1.0-lz4.feather` | pyarrow 18.1.0 | same script, Feather V2 default LZ4 | `48b9cbd7c9293a529360cd746c509035fa5a4f720f72c8486b53e9fc1a76968e` |

## Scripts

`check_interop.py` runs every check of the run record against a work directory that holds the committed files and the generated ones. The generated files are made for a run and not committed:

| Script | Files it writes that are not committed |
| --- | --- |
| `generate_pyarrow.py` | `pyarrow-<version>.arrow`, `pyarrow-<version>.arrows` (IPC stream) and `pyarrow-<version>-zstd.feather` |
| `generate_openpyxl.py` | `openpyxl-book.xlsx` and `text_ids.csv` |

## Source values

Workbook sheets, in order: `Lookup` (hidden: `code,label` / `A,alpha`), `Summary`, `Second` (`x,y` / `1,one` / `2,two`).

`Summary`:

| id_text | name | count | ratio | flag | day | stamp | note | amount | empty_col |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `00123` (text) | `علي أحمد` | 123456789012 | 1.5 | TRUE | 2024-01-15 | 2024-01-15 10:30:05 | `line1` newline `line2, "quoted"` | 12.5 shown `12.50` | empty |
| `007` (text) | `Zoë ☃ 日本` | -42 | 0.07 | FALSE | 2024-02-29 | 1999-12-31 23:59:59 | `plain` | 0.07 shown `0.07` | empty |
| `0` (text) | empty | 0 | empty | TRUE | empty | empty | empty | empty | empty |

pyarrow table (`id` int64, `big` int64, `txt` string, `dec` decimal128(10, 2), `ts` timestamp[us], `day` date32, `f` float64, `flag` bool, `cat` dictionary<int32, string>):

| id | big | txt | dec | ts | day | f | flag | cat |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 9007199254740993 | `00123` | 12.50 | 2024-01-15T10:30:05.123456 | 2024-01-01 | 1.5 | true | a |
| 2 | -9223372036854775808 | `` (empty) | 0.07 | null | 2024-02-29 | null | null | b |
| 3 | null | `علي` | null | 1969-12-31T23:59:59 | null | -0.25 | false | a |
