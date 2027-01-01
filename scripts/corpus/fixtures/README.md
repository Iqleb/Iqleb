# Marker sheet fixtures

These are the [marker sheets](../../../docs/engineering/marker-sheets.md) for Arrow IPC, Parquet, ORC, XLS, Stata, SAS transport, GeoPackage and Shapefile. Other programs write them, so they are committed instead of built at run time. Every value is invented for this repository and carries the repository's license.

| Files | Written by |
| --- | --- |
| `marker.arrow`, `marker-stream.arrow`, `marker-union.arrow`, `marker.parquet`, `marker-int96.parquet`, `marker.orc` | pyarrow 27.0.0 |
| `marker.xls` | openpyxl 3.1.5, saved as XLS by LibreOffice 24.2.7.2 |
| `marker.dta` | pandas 3.1.2 |
| `marker.xpt` | pyreadstat 1.3.9 |
| `marker.gpkg`, `marker.shp`, `marker.shx`, `marker.dbf`, `marker.prj`, `marker.cpg` | GDAL `ogr2ogr` 3.8.4 |

None of those programs writes XLSB, so `../marker-sheets-xlsb.mjs` builds that sheet.

## Rebuild them

Run on Linux, from the repository root, with Python 3.13 and those packages installed:

```sh
python3 -I scripts/corpus/make-marker-fixtures.py < /dev/null
```

A part name (`columnar`, `statistics`, `workbook`, `geodata`) rebuilds only that part.

The bytes differ between runs where the writer stores a time or a random identifier.
