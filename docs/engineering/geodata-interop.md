# Geodata interoperability

This page records how the GeoJSON, GPX, KML, KMZ, Shapefile and GeoPackage routes were checked against GDAL and xmllint, which share no code with Iqleb. The routes are described in [geodata](../reference/formats/tabular/geodata.md).

## Conditions

| Item | Value |
| --- | --- |
| Date | 2026-12-30 |
| System | Linux, Ubuntu 24.04 |
| Iqleb | release build |
| Programs | GDAL 3.8.4 with its Python bindings (MIT), xmllint from libxml2 2.9.14 (MIT), Python 3.12 |
| Schema | GPX 1.1 `gpx.xsd` from topografix.com, SHA-256 `9e4d1988b862edbe556305b130f8f6f1b29864fefd0dc02d5dab04ccdd1f34d6`, not committed |
| Input files | written by GDAL during the run; the [single cases](#single-cases) use short files that the script writes itself. None is committed or taken from a third party |
| Result | 102 checks, no difference |

The input files hold points, lines, polygons with holes, multi-part shapes, Z and M values, and attributes with invented text.

## Run the check

```sh
cargo build --release -p iqleb-cli --locked
curl -sS -o gpx.xsd https://www.topografix.com/GPX/1/1/gpx.xsd
/usr/bin/python3 -I scripts/corpus/check-geodata.py target/release/iqleb --gpx-schema gpx.xsd < /dev/null
```

Use the Python that the system's GDAL bindings were built for. The script exits 1 on any difference.

## Results

### What Iqleb reads

Each file is compared with GDAL's own reading of it.

| Input made by GDAL | Compared | Result |
| --- | --- | --- |
| Shapefile and GeoPackage: point, multipoint, line, polygon, Z, ZM and M layers | every coordinate, exactly; text, integers, a number with decimals and a date | as expected |
| GeoJSON, KML (both GDAL drivers), KMZ | the same, with every geometry type and a feature without geometry | as expected |
| GPX waypoints, routes and tracks | the same | as expected |

- KML multi-part shapes read as collections, as documented.
- Track elevations are compared with the values written, because GDAL's GPX reader gives 2D tracks.

### What Iqleb writes

| Output | Source | Opened by | Result |
| --- | --- | --- | --- |
| GeoJSON, KML | GeoJSON, GeoPackage, Shapefile | GDAL: coordinates and values | as expected |
| KMZ | GeoJSON, GeoPackage, Shapefile | GDAL opens the file, and the `doc.kml` inside it matches | as expected |
| GPX waypoints, routes and tracks | GeoJSON | GDAL: coordinates, elevation and values | as expected |
| GPX with extension columns | GeoJSON | xmllint against GPX 1.1 | as expected |

- In GPX, GDAL clips the large integer to 32 bits. The file holds it in full.
- Iqleb has no writer for Shapefile and GeoPackage.

### Single cases

The script also checks these cases with files of their own. All gave the expected result.

| Case | Expected result |
| --- | --- |
| Spaces around a value and empty strings, written to KML and GPX and read back | kept |
| GPX output of two property names that become the same element name | two elements, and a note that names are changed |
| GPX output with extension columns | validates against GPX 1.1 |
| A GPX track with an empty segment | converts to GeoJSON |
| A large integer beside a fraction in one GeoJSON column | keeps every digit |
| A GPX track whose points carry times, converted without `--table` | a loss note, which `--fail-on-loss` refuses |

## Not checked

QGIS, ArcGIS, Google Earth, GPS devices and systems other than Linux.
