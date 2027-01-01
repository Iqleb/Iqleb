# Tabular formats

This page lists the tabular formats that Iqleb reads and writes, and links to the reference page of each one. It is for users who choose a format and for contributors who need the shared data model.

## Supported formats

| Format | Extensions | Direction | Implementation | Tier |
|---|---|---|---|---|
| [Delimited text](tabular/delimited.md) | `.csv`, `.tsv`, `.psv`, `.txt` | Read and write | Apache Arrow CSV reader and Iqleb's parallel chunk scanner | Stable |
| [JSON](tabular/json.md) | `.json` | Read and write | Arrow JSON builder with two-pass schema discovery | Stable |
| [JSON Lines](tabular/json.md) | `.jsonl`, `.ndjson` | Read and write | Streaming Arrow JSON reader and chunk scanner | Stable |
| [MessagePack, BSON, CBOR](binary-json.md) | `.msgpack`, `.mpk`, `.bson`, `.cbor` | Read and write | Iqleb's own bounded readers and writers | Stable |
| [Parquet](tabular/parquet-arrow.md) | `.parquet` | Read and write | Arrow Parquet reader and writer with bounded buffering | Stable |
| [Arrow IPC / Feather](tabular/parquet-arrow.md) | `.arrow`, `.feather` | Read and write | Arrow IPC file format (Feather V2) | Stable |
| [Excel workbook](tabular/spreadsheets.md) | `.xlsx` | Read and write | Iqleb's own streaming XML reader, Calamine and `rust_xlsxwriter` | Stable |
| [Excel macro-enabled workbook, template and add-in](tabular/spreadsheets.md) | `.xlsm`, `.xltx`, `.xltm`, `.xlam` | Read-only | The `.xlsx` reader | Stable |
| [Legacy Excel workbook](tabular/legacy-excel.md) | `.xls`, `.xlsb` | Read-only | Calamine, which loads the workbook into memory | Stable |
| [OpenDocument spreadsheet](tabular/spreadsheets.md) | `.ods` | Read and write | Calamine with a check of repeated cells before reading, and a streaming writer that writes data only | Stable |
| [Apache Avro](tabular/avro.md) | `.avro` | Read-only | `apache-avro` object-container reader into Arrow | Stable |
| [Apache ORC](tabular/orc.md) | `.orc` | Read-only | `orc-rust` reader into Arrow, behind Iqleb's own bounds checks | Stable |
| [SQLite database](tabular/sqlite.md) | `.db`, `.sqlite`, `.sqlite3` | Read-only | `rusqlite` read-only connection with a type for each cell | Stable |
| [vCard](tabular/vcard.md) | `.vcf`, `.vcard` | Read-only | Iqleb's own bounded line parser; one row per contact | Stable |
| [iCalendar](tabular/vcard.md) | `.ics`, `.ical`, `.icalendar` | Read-only | Iqleb's own bounded line parser; one table per component type, one row per component | Stable |
| [dBase and FoxPro table](tabular/dbf-fixed-width.md#dbase-tables-dbf) | `.dbf` | Read-only | Iqleb's own bounded reader for dBase III, IV and 5 and Visual FoxPro tables, with a memo sidecar beside the table | Stable |
| [Fixed-width text](tabular/dbf-fixed-width.md#fixed-width-text) | `.fwf`, and `.txt` or `.dat` with `--fixed-widths` | Read-only | The delimited-text reader, fed one record per line cut at the declared columns | Stable |
| [Stata data file](tabular/stata-sas.md) | `.dta` | Read-only | Iqleb's own bounded reader for releases 113 to 119 | Stable |
| [SAS transport file](tabular/stata-sas.md#sas-transport-files-xpt) | `.xpt` | Read-only | Iqleb's own bounded reader for transport format version 5; one table per member | Beta |
| [XML records](tabular/xml.md#xml-records-xml) | `.xml` | Read-only | Iqleb's own bounded reader over `quick-xml`, which Iqleb already uses for other formats; one table per record element | Stable |
| [HTML tables](tabular/xml.md#html-tables-html-tables) | None; format name `html-tables` | Read-only | Iqleb's own bounded reader over the `html5ever` document tree of the HTML document reader; one table per `<table>` | Stable |
| [GeoJSON, GPX, KML, KMZ](tabular/geodata.md#geodata-files-geojson-gpx-kml-kmz) | `.geojson` (and `.json` by content), `.gpx`, `.kml`, `.kmz` | Read and write between themselves; read to every tabular output | Iqleb's own bounded readers over `serde_json`, `quick-xml` and `zip`; one `geometry` text column of WKT per feature | Beta |
| [Esri Shapefile](tabular/geodata.md#shapefile-bundles-shp) | `.shp`, with `.shx` and `.dbf` beside it | Read-only | Iqleb's own bounded `.shp` geometry decoder over the DBF reader | Beta |
| [GeoPackage](tabular/geodata.md#geopackage-gpkg) | `.gpkg` | Read-only | Iqleb's own bounded decoder for GeoPackage binary and WKB over the SQLite reader | Beta |

GeoJSON in a `.json` file converts only to Markdown and to the tabular outputs other than `.json`; see [GeoJSON in a `.json` file](tabular/geodata.md#geojson-in-a-json-file).

A Shapefile or GeoPackage converts to every tabular output. It also converts to GeoJSON, GPX, KML and KMZ when its coordinate system is WGS 84.

Tier is the maturity of the listed conversions. It is declared for each route in `core-formats/src/matrix.rs`; see [Beta routes](../beta-routes.md).

Two outputs outside the table are beta routes:

- CSV, TSV, `.xlsx` and its read-only variants, `.xls`, `.xlsb` and `.ods` [print to PDF](tabular/pdf-print.md#printing-a-table-to-pdf-beta).
- Every tabular input except `.txt` converts to a [Markdown table](tabular/markdown-tables.md).

## Intermediate representation: Apache Arrow

Every tabular conversion passes through a stream of Apache Arrow `RecordBatch` values in memory:

1. A reader decodes the source records into typed `RecordBatch` chunks.
2. A writer consumes the stream and does not depend on the input format.

The batches carry the engine's normalized column types, which [Column type policy](tabular/parquet-arrow.md#column-type-policy) lists. The Parquet, Arrow IPC and Avro readers normalize before any writer runs. A Parquet or Arrow IPC output can therefore have a different column type than its source, and the conversion reports each such change. [Avro](tabular/avro.md) describes how Avro binary values map.

Some values are written as text. Nested values become text when the destination has flat cells, such as CSV or `.xlsx`, and an Avro union with more than one non-null branch becomes text in every destination. The page of each format states the fidelity limits of that text. Decimal columns are text too, except in `.xlsx`, where a cell can hold a number; see [Excel decimal columns](tabular/spreadsheet-output.md#excel-decimal-columns).

## Pages

- [Delimited text (CSV, TSV, PSV, TXT) and header rows](tabular/delimited.md)
- [JSON and JSON Lines](tabular/json.md)
- [MessagePack, BSON and CBOR](binary-json.md)
- [Avro](tabular/avro.md)
- [Reading spreadsheets (Excel and ODS)](tabular/spreadsheets.md)
- [Writing Excel and ODS workbooks](tabular/spreadsheet-output.md)
- [Workbook limits and refusals](tabular/workbook-limits.md)
- [Legacy Excel workbooks (`.xls` and `.xlsb`)](tabular/legacy-excel.md)
- [Table splitting for Excel](tabular/table-splitting.md)
- [Parquet and Arrow IPC, the column type policy and conversion memory](tabular/parquet-arrow.md)
- [Parquet and Arrow IPC limits and refusals](tabular/parquet-arrow-limits.md)
- [ORC](tabular/orc.md)
- [Compressed input and output](tabular/compression.md)
- [dBase tables and fixed-width text](tabular/dbf-fixed-width.md)
- [Stata and SAS transport files](tabular/stata-sas.md)
- [XML records and HTML tables](tabular/xml.md)
- [SQLite](tabular/sqlite.md)
- [Geodata files](tabular/geodata.md)
- [vCard and iCalendar](tabular/vcard.md)
- [Printing a table to PDF](tabular/pdf-print.md)
- [Tables as Markdown](tabular/markdown-tables.md)
- [Refusals shared by tabular readers](tabular/refused-inputs.md)
- [Interoperability with LibreOffice and pyarrow files](../../engineering/tabular-interop.md)
