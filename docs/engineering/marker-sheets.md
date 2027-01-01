# Marker sheets

A marker sheet is one small file that uses each construct of its format once. Converting it shows what the reader keeps, what it says it loses and what it loses without saying so. The sheets cover the table formats.

## Run it

```sh
cargo build -p iqleb-cli --locked
node scripts/corpus/marker-sheets.mjs --bin target/debug/iqleb
```

`--keep <dir>` keeps the sheets and their outputs for reading.

The run needs Node 22 or later and no network. On 2026-12-25 the 34 sheets took 0.9 s with a debug build on a Linux cloud machine, after the build.

The run is not part of the per-PR preflight, and no workflow runs it.

## States

The script prints one state for each construct:

| State | Meaning |
| --- | --- |
| right | the cells hold the expected values |
| refused | the sheet declares why it is refused |
| noted | the conversion reports the note kind that the item names |
| documented | the item names a reference page and a phrase that states the behavior |
| silent | none of the above; the item must name its issue |

A noted or documented item can also name the value that the cell reads as, and the column that its note must list. Another value or column makes the item silent.

The script exits 1 on:

- a silent item that names no issue
- an item that names an issue and is not silent
- a refusal that the sheet does not declare
- a sheet that declares a refusal but converts
- a documented phrase that is no longer on its page
- a conversion that panics, ends on a signal or reaches its limit of 60 seconds

On 2026-12-30 no item was silent.

## The construct list

Each sheet names its specification source and lists its constructs, with the cells that each one must produce in JSON Lines. The JSON Lines sheet is converted to JSON instead. All values are invented.

| File in `scripts/corpus/` | Sheets |
| --- | --- |
| `marker-sheets-tables.mjs` | written by hand, built at run time |
| `marker-sheets-bytes.mjs` | the writers of the binary containers that those sheets use |
| `marker-sheets-producers.mjs` | Arrow IPC, Parquet, ORC, XLS, Stata, SAS transport, GeoPackage and Shapefile, in files written by other programs |
| `marker-sheets-xlsb.mjs` | XLSB, built from its specification, because none of those programs writes it |

The files written by other programs are committed with their [producers](../../scripts/corpus/fixtures/README.md).

## Limits

- The XLSB sheet follows one reading of the specification: no spreadsheet program wrote it.
- Each committed file shows what one version of one program writes. The Shapefile, for example, holds a boolean as the number 1, because GDAL 3.8.4 stores it so.
- JSON Lines has no place for column metadata, so a Stata or SAS label shows only as the `labelsLeftOut` note that names its column.
- A workbook formula is checked by its stored result only.
- A sheet shows one spelling of a construct, not every spelling that a producer uses.
- A documented phrase shows that the page still says something, not that it says enough.

Superscript runs and zero-padding number formats are lost from XLS and XLSB. Both are documented limits of those formats.
