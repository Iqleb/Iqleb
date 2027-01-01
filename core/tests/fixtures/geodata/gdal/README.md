# GDAL Shapefile and GeoPackage fixtures

Shapefiles and GeoPackages saved by GDAL 3.8.4 from the hand-written GeoJSON layers in [`source/`](source/). [`core/tests/geodata/gdal_exports.rs`](../../../geodata/gdal_exports.rs) converts each to CSV and GeoJSON.

The tool is the Ubuntu package `gdal-bin` 3.8.4+dfsg-3ubuntu3; `ogr2ogr --version` prints `GDAL 3.8.4, released 2024/02/08`. No fixture comes from QGIS, whose Ubuntu package pulls in 229 packages.

The `.shp` files and both GeoPackages are also fuzz seeds, as `gdal_*.shp` in `core/fuzz/corpus/shapefile_read/` and `gdal_*.gpkg` in `core/fuzz/corpus/geopackage_read/`.

| File | What it holds |
|---|---|
| `places.shp` | 3 points; `.dbf` text in Windows-1256 (Arabic), `.cpg` `CP1256`, language-driver byte `0x00` |
| `roads.shp` | a one-part and a two-part PolyLine |
| `parcels.shp` | a Polygon with a hole and a two-polygon shape whose first polygon has a hole |
| `peaks.shp` | PointZ, with GDAL's `WGS_1984_3D` `.prj` |
| `nulls.shp` | a row whose text, whole-number and decimal fields are null, which GDAL writes as blanks and asterisks |
| `features.gpkg` | feature tables `places`, `parcels` (MultiPolygon), `peaks` (Point Z, `EPSG:4979`) and `roads` (MultiLineString), each with an R-tree index; `gpkg_ogr_contents`, `gpkg_extensions` and the metadata extension tables |
| `tiles.gpkg` | a 16 by 16 raster tile table `elevation_tiles` beside the `places` feature table |

## Commands

Run from this folder. The `.dbf` header stores the day it was written, so regenerating changes the bytes; the tests compare converted output, not bytes.

```sh
rm -f *.shp *.shx *.dbf *.prj *.cpg *.gpkg
ogr2ogr places.shp source/places.geojson -lco ENCODING=CP1256
ogr2ogr roads.shp source/roads.geojson -nlt MULTILINESTRING
ogr2ogr parcels.shp source/parcels.geojson -nlt MULTIPOLYGON
ogr2ogr peaks.shp source/peaks.geojson
ogr2ogr nulls.shp source/nulls.geojson
ogr2ogr features.gpkg source/places.geojson -nln places -dsco METADATA_TABLES=YES
ogr2ogr -update features.gpkg source/parcels.geojson -nln parcels -nlt MULTIPOLYGON
ogr2ogr -update features.gpkg source/peaks.geojson -nln peaks
ogr2ogr -update features.gpkg source/roads.geojson -nln roads -nlt MULTILINESTRING
gdal_create -of GTiff -outsize 16 16 -bands 3 -burn 200 -burn 120 -burn 40 -a_srs EPSG:4326 -a_ullr 30 32 32 30 tile.tif
gdal_translate -of GPKG -co RASTER_TABLE=elevation_tiles tile.tif tiles.gpkg
rm -f tile.tif
ogr2ogr -update tiles.gpkg source/places.geojson -nln places
for s in places roads parcels peaks nulls; do cp $s.shp ../../../../fuzz/corpus/shapefile_read/gdal_$s.shp; done
cp features.gpkg ../../../../fuzz/corpus/geopackage_read/gdal_features.gpkg
cp tiles.gpkg ../../../../fuzz/corpus/geopackage_read/gdal_tiles.gpkg
```

## Windows-1256 text

GDAL 3.8 writes language-driver byte `0x00` for `ENCODING=CP1256`, so the bundle without its `.cpg` needs `--input-encoding windows-1256`; a test stages it that way.

`ENCODING=LDID/126` writes byte `0x7E` but leaves the text in UTF-8, so its output is not a Windows-1256 fixture and is not kept.

## SHA-256 of the committed files

| File | SHA-256 |
|---|---|
| `places.shp` | `c8220bba46c530f0c40f46e0b660f768ca7aac4ab937a5404269ab60d9ad2be4` |
| `places.shx` | `1adc26997232997d3341beb349e2cfe07d762b0e385de5ee9319dc43c2831f69` |
| `places.dbf` | `f9f9014893824a04cf54397f0ac024d96bc92b9266318b54596c2589850cfa34` |
| `places.cpg` | `e0f2c82972cbf614d1fc8d479857b0ee6401a692601bd3a54363e15c2cbd4158` |
| `roads.shp` | `78186440076f97251a0ffee1026c4651bd7ff2e5b451ba530e3ba4d657a64ec6` |
| `roads.shx` | `5884eafda8f0d1cbcf8f6117de4a314aa3c8d7cea84c31919cb402ba218d81bc` |
| `roads.dbf` | `aa2321bb6962bb77e91cb2cf139fed2536961547f9720898baf4e744ab56d8d6` |
| `parcels.shp` | `cf28db2df9662e9ea0fb49f5abf8aff134fe276c59b3022a0bb3b2387df2bebe` |
| `parcels.shx` | `cac15922158aa8bc41ffd2f53c92b3623d65b4eb17650cfa844cc62fafeeedf4` |
| `parcels.dbf` | `d933cdceb100f8c4edf57d87269dcebb4c6051533354dd9c9b3e0863a4bc14fe` |
| `peaks.shp` | `f324428e0857d121f18eba4864e05fbaf336250b7feca07b7c505970e40beb4c` |
| `peaks.shx` | `7e2cb67822241e7f93dfd8ccac594d677ed5b53c496b390c68b2b3fc58fe317b` |
| `peaks.dbf` | `2e47d2ad77db5db69b80fb15907fa9fe26165b055df900b2df9471f65058c6a0` |
| `peaks.prj` | `1e9466072f0a7ce8e9f954216d3fc4f369984cd30fde12cfae170b60da1df819` |
| `nulls.shp` | `692d41890e7acbe9003a512bd6101f2f1f8c1a19de12a644b381b74b8a836f09` |
| `nulls.shx` | `c41a1a3709909dedf75fa00c3dc4a1204f75055315ee9d410a2e06e271a7f71c` |
| `nulls.dbf` | `3b8efc63123ae45f509c4498c89c1bc20bb4fd193cb332926caeaff3adfbcfd5` |
| other `.prj` | `a02a27b1d1982c8516d83398e85a3c8b1aef1713c13ef4d84d7bde17430c07c4` |
| `features.gpkg` | `0ce7195042da475db56f3f94114dc9935428d1672b9417b7104dd0cc24049037` |
| `tiles.gpkg` | `89ba8af6fa5d4618df15e52ebb9fbfbd445dc3dac31a17f5889c498244a9d3d4` |
