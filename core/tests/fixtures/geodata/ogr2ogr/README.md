# GDAL GeoJSON, GPX, KML and KMZ fixtures

Files saved by GDAL 3.8.4 from the hand-written GeoJSON layers in [`source/`](source/), which hold Arabic place names. [`core/tests/geodata/ogr2ogr_exports.rs`](../../../geodata/ogr2ogr_exports.rs) converts each to CSV and Parquet.

The tool is the Ubuntu package `gdal-bin` 3.8.4+dfsg-3ubuntu3; `ogr2ogr --version` prints `GDAL 3.8.4, released 2024/02/08`. No fixture comes from QGIS, whose Ubuntu package pulls in 229 packages.

| File | Driver | What it holds |
|---|---|---|
| `places.geojson` | GeoJSON | a Point Z, a LineString, a Polygon with a hole and a feature without geometry; whole-number, decimal, boolean and null properties; GDAL's top-level `name` member |
| `places.kml` | KML | the same features in a `Folder` with a `Schema` and `SchemaData`, `Style` elements on the line and polygon, booleans written as `1` and `0` |
| `places.kmz` | LIBKML | the same features in `layers/places.kml`, which the archive's `doc.kml` names by a `NetworkLink`; Iqleb reads the linked layer, with an altitude of 0 on the line and polygon vertices |
| `trip.gpx` | GPX | two waypoints with `ele`, `time`, `desc` and a `pop` extension (`GPX_USE_EXTENSIONS=YES`), a route and a two-segment track, from the three layers that [`source/trip.vrt`](source/trip.vrt) joins |

## Commands

Run from this folder. The KMZ stores the time it was written, so regenerating changes its bytes; the tests compare converted output, not bytes.

```sh
rm -f places.geojson places.kml places.kmz trip.gpx
ogr2ogr places.geojson source/features.geojson -nln places
ogr2ogr -f KML places.kml source/features.geojson -nln places
ogr2ogr -f LIBKML places.kmz source/features.geojson -nln places
ogr2ogr -f GPX trip.gpx source/trip.vrt -dsco GPX_USE_EXTENSIONS=YES
```

## SHA-256 of the committed files

| File | SHA-256 |
|---|---|
| `places.geojson` | `08c76fb4fc277f9771b13510e0355f4a295dcfc2bc72759fade16f6858343361` |
| `places.kml` | `41ebb49b222ba639414e04e838292005e323c6cfc255dda363dc39c34e65e48d` |
| `places.kmz` | `6d6772cc16a22e1f92dc3a1ca0f5f13d5ea1d77433b0d3f4c76ab3b3f7cad931` |
| `trip.gpx` | `ace06fafbbb4260e75d77871f84b73d6dd6ddefbeda6e7f51d9fc962d0a2d721` |
